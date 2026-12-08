//! DeviceManagement (block 4): list, connect and disconnect the headset's paired hosts.
//!
//! NOTES.md records the packet layouts and the device they were checked on.
//! Removing a pairing ([4.3]) is deliberately not implemented.

use std::time::Duration;

use crate::error::{BmapError, BmapResult};
use crate::protocol::{bmap_packet, parse_all_responses, Operator};
use crate::transport::Transport;

const BLOCK: u8 = 4;
const CONNECT: u8 = 1;
const DISCONNECT: u8 = 2;
const LIST: u8 = 4;
const INFO: u8 = 5;

const FLAG_CONNECTED: u8 = 0x01;
const FLAG_THIS_HOST: u8 = 0x02;

/// A host the headset is paired with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedHost {
    pub mac: [u8; 6],
    pub name: String,
    pub connected: bool,
    pub this_host: bool,
}

/// Twelve hex digits, with or without colons.
pub fn parse_mac(text: &str) -> BmapResult<[u8; 6]> {
    let hex = text.replace(':', "");
    let bad = || BmapError::InvalidArg(format!("not a Bluetooth address: {}", text));
    if hex.len() != 12 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad());
    }
    let mut mac = [0u8; 6];
    for (i, byte) in mac.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|_| bad())?;
    }
    Ok(mac)
}

pub fn format_mac(mac: &[u8; 6]) -> String {
    mac.map(|b| format!("{:02X}", b)).join(":")
}

/// [4.4] STATUS: one leading byte, then one 6-byte address per paired host.
pub fn parse_list(payload: &[u8]) -> Vec<[u8; 6]> {
    payload
        .get(1..)
        .unwrap_or(&[])
        .chunks_exact(6)
        .map(|c| [c[0], c[1], c[2], c[3], c[4], c[5]])
        .collect()
}

/// [4.5] STATUS: address(6), flags(1), 2 bytes of unknown meaning, name.
pub fn parse_info(payload: &[u8]) -> BmapResult<PairedHost> {
    if payload.len() < 9 {
        return Err(BmapError::Device { message: "short device info reply".into(), code: 0 });
    }
    let mut mac = [0u8; 6];
    mac.copy_from_slice(&payload[..6]);
    Ok(PairedHost {
        mac,
        name: String::from_utf8_lossy(&payload[9..]).trim_end_matches('\0').to_string(),
        connected: payload[6] & FLAG_CONNECTED != 0,
        this_host: payload[6] & FLAG_THIS_HOST != 0,
    })
}

/// Works on an already connected BMAP transport.
pub struct DeviceManager<'a, T: Transport> {
    transport: &'a T,
    pause: Duration,
}

impl<'a, T: Transport> DeviceManager<'a, T> {
    pub fn new(transport: &'a T) -> Self {
        Self { transport, pause: Duration::from_secs(1) }
    }

    fn get(&self, func: u8, payload: &[u8]) -> BmapResult<Vec<u8>> {
        let packet = bmap_packet(BLOCK, func, Operator::Get, payload);
        for _ in 0..3 {
            let data = match self.transport.send_recv_drain(&packet) {
                Ok(d) => d,
                Err(BmapError::Timeout(_)) => continue,
                Err(e) => return Err(e),
            };
            if let Some(r) = parse_all_responses(&data)
                .into_iter()
                .find(|r| r.fblock == BLOCK && r.func == func && r.op == Operator::Status)
            {
                return Ok(r.payload);
            }
        }
        Err(BmapError::Timeout(format!("no answer to [{}.{}]", BLOCK, func)))
    }

    fn host(&self, mac: [u8; 6]) -> BmapResult<PairedHost> {
        parse_info(&self.get(INFO, &mac)?)
    }

    pub fn hosts(&self) -> BmapResult<Vec<PairedHost>> {
        parse_list(&self.get(LIST, &[])?).into_iter().map(|m| self.host(m)).collect()
    }

    fn switch(&self, func: u8, payload: &[u8], mac: [u8; 6], connected: bool, polls: u32) -> BmapResult<bool> {
        let packet = bmap_packet(BLOCK, func, Operator::Start, payload);
        match self.transport.send_recv_drain(&packet) {
            Ok(_) | Err(BmapError::Timeout(_)) => {} // the state below decides
            Err(e) => return Err(e),
        }
        for _ in 0..polls {
            if self.host(mac)?.connected == connected {
                return Ok(true);
            }
            std::thread::sleep(self.pause);
        }
        Ok(false)
    }

    pub fn connect(&self, mac: [u8; 6]) -> BmapResult<bool> {
        let mut payload = vec![0u8];
        payload.extend_from_slice(&mac);
        self.switch(CONNECT, &payload, mac, true, 12)
    }

    pub fn disconnect(&self, mac: [u8; 6]) -> BmapResult<bool> {
        if self.host(mac)?.this_host {
            return Err(BmapError::InvalidArg("refusing to disconnect this computer".into()));
        }
        self.switch(DISCONNECT, &mac, mac, false, 8)
    }

    /// Disconnect every other host. Returns (disconnected, failed).
    pub fn solo(&self) -> BmapResult<(Vec<PairedHost>, Vec<PairedHost>)> {
        let (mut done, mut failed) = (Vec::new(), Vec::new());
        for h in self.hosts()?.into_iter().filter(|h| h.connected && !h.this_host) {
            if self.disconnect(h.mac)? {
                done.push(h);
            } else {
                failed.push(h);
            }
        }
        Ok((done, failed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const ME: [u8; 6] = [2, 0, 0, 0, 0, 1];
    const PHONE: [u8; 6] = [2, 0, 0, 0, 0, 2];

    struct FakeHeadset {
        flags: RefCell<[([u8; 6], u8); 2]>,
        sent: RefCell<Vec<Vec<u8>>>,
        timeouts: std::cell::Cell<u32>,
        obeys: bool,
    }

    impl FakeHeadset {
        fn new() -> Self {
            Self { flags: RefCell::new([(ME, 0x03), (PHONE, 0x01)]), sent: RefCell::new(Vec::new()), timeouts: Default::default(), obeys: true }
        }
    }

    impl Transport for FakeHeadset {
        fn send_recv(&self, p: &[u8]) -> BmapResult<Vec<u8>> {
            self.sent.borrow_mut().push(p.to_vec());
            if self.timeouts.get() > 0 {
                self.timeouts.set(self.timeouts.get() - 1);
                return Err(BmapError::Timeout("fake".into()));
            }
            let (func, op, body) = (p[1], p[2], &p[4..]);
            let mut reply = Vec::new();
            if op == 1 && func == LIST {
                reply.push(3);
                self.flags.borrow().iter().for_each(|(m, _)| reply.extend_from_slice(m));
            } else if op == 1 && func == INFO {
                let flags = self.flags.borrow().iter().find(|(m, _)| m == body).unwrap().1;
                reply.extend_from_slice(body);
                reply.extend_from_slice(&[flags, 2, 3]);
                reply.extend_from_slice(b"host");
            } else {
                let mac = &body[body.len() - 6..];
                for (m, f) in self.flags.borrow_mut().iter_mut() {
                    if m == mac && self.obeys {
                        *f = if func == CONNECT { 1 } else { 0 };
                    }
                }
                return Ok(vec![BLOCK, func, 7, 0]);
            }
            let mut out = vec![BLOCK, func, 3, reply.len() as u8];
            out.extend(reply);
            Ok(out)
        }

        fn send_recv_drain(&self, p: &[u8]) -> BmapResult<Vec<u8>> {
            self.send_recv(p)
        }
    }

    #[test]
    fn parsers() {
        let mut list = vec![3];
        list.extend_from_slice(&ME);
        list.extend_from_slice(&PHONE);
        assert_eq!(parse_list(&list), vec![ME, PHONE]);
        assert!(parse_list(&[]).is_empty());
        let h = parse_info(&[2, 0, 0, 0, 0, 2, 1, 2, 3, b'p']).unwrap();
        assert!(h.connected && !h.this_host && h.name == "p");
        assert!(parse_info(&PHONE).is_err());
    }

    #[test]
    fn solo_disconnects_others_only_and_connect_restores() {
        let t = FakeHeadset::new();
        let m = DeviceManager::new(&t);
        let (done, failed) = m.solo().unwrap();
        assert_eq!(done.iter().map(|h| h.mac).collect::<Vec<_>>(), vec![PHONE]);
        assert!(failed.is_empty());
        let mut off = vec![4, 2, 5, 6];
        off.extend_from_slice(&PHONE);
        assert!(t.sent.borrow().contains(&off));
        assert!(m.connect(PHONE).unwrap());
        let mut on = vec![4, 1, 5, 7, 0];
        on.extend_from_slice(&PHONE);
        assert!(t.sent.borrow().contains(&on));
    }

    #[test]
    fn never_disconnects_this_computer_or_removes_a_pairing() {
        let t = FakeHeadset::new();
        let m = DeviceManager::new(&t);
        assert!(m.disconnect(ME).is_err());
        m.solo().unwrap();
        assert!(!t.sent.borrow().iter().any(|p| p[1] == 3));
    }

    #[test]
    fn mac_text() {
        assert_eq!(parse_mac("02:00:00:00:00:02").unwrap(), PHONE);
        assert_eq!(parse_mac("020000000002").unwrap(), PHONE);
        assert_eq!(format_mac(&[2, 0xab, 0, 0, 0, 0x0c]), "02:AB:00:00:00:0C");
        for bad in ["02:00:00:00:00", "02:00:00:00:00:02:03", "02:00:00:00:00:0g", "02 00 00 00 00 02", ""] {
            assert!(matches!(parse_mac(bad), Err(BmapError::InvalidArg(_))), "{}", bad);
        }
    }

    #[test]
    fn reports_a_host_that_does_not_change() {
        let mut t = FakeHeadset::new();
        t.obeys = false;
        let mut m = DeviceManager::new(&t);
        m.pause = Duration::ZERO;
        assert!(!m.disconnect(PHONE).unwrap());
        let (done, failed) = m.solo().unwrap();
        assert!(done.is_empty());
        assert_eq!(failed.len(), 1);
    }

    #[test]
    fn retries_a_get_three_times() {
        let t = FakeHeadset::new();
        t.timeouts.set(2);
        assert_eq!(DeviceManager::new(&t).hosts().unwrap().len(), 2);
        let silent = FakeHeadset::new();
        silent.timeouts.set(3);
        assert!(matches!(DeviceManager::new(&silent).hosts(), Err(BmapError::Timeout(_))));
        assert_eq!(silent.sent.borrow().len(), 3);
    }
}
