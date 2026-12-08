//! One short session with the headset. The channel is opened per operation so
//! other programs (and the phone app) can use it in between.

use std::fs::File;
use std::time::Duration;

use bmap::device_management::{DeviceManager, PairedHost};
use bmap::transport::RfcommTransport;
use bmap::{BmapConnection, BmapResult};

pub type Dev = BmapConnection<RfcommTransport>;

pub const MODES: [&str; 3] = ["quiet", "aware", "immersion"];
pub const SIDETONE: [&str; 4] = ["off", "low", "medium", "high"];

#[derive(Debug, Clone)]
pub struct State {
    pub name: String,
    pub battery: Option<u8>,
    pub mode: Option<String>,
    pub sidetone: Option<String>,
    pub multipoint: Option<bool>,
    pub hosts: Vec<PairedHost>,
}

/// Run `f` with an open connection; one process at a time.
pub fn session<R>(f: impl FnOnce(&Dev) -> BmapResult<R>) -> BmapResult<R> {
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let lock = File::create(format!("{dir}/bose-headset.lock")).ok();
    if let Some(l) = &lock {
        let _ = l.lock();
    }
    let dev = bmap::connect(None, None)?;
    let _ = dev.firmware(); // the first request after opening often goes unanswered
    std::thread::sleep(Duration::from_millis(300));
    f(&dev)
}

pub fn manager(dev: &Dev) -> DeviceManager<'_, RfcommTransport> {
    DeviceManager::new(dev.transport())
}

pub fn state(dev: &Dev) -> BmapResult<State> {
    let mut hosts = manager(dev).hosts()?;
    hosts.sort_by_key(|h| (!h.this_host, !h.connected, h.name.clone()));
    Ok(State {
        name: dev.name().map(|n| n.trim().to_string()).unwrap_or_else(|_| "Bose".into()),
        battery: dev.battery().ok(),
        mode: dev.mode().ok(),
        sidetone: dev.sidetone().ok().map(str::to_string),
        multipoint: dev.multipoint().ok(),
        hosts,
    })
}

/// Names, with the end of the address added where two hosts share a name.
pub fn labels(hosts: &[PairedHost]) -> Vec<String> {
    hosts
        .iter()
        .map(|h| {
            if hosts.iter().filter(|o| o.name == h.name).count() == 1 {
                h.name.clone()
            } else {
                format!("{} ({:02X}:{:02X})", h.name, h.mac[4], h.mac[5])
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_disambiguate_equal_names() {
        let host = |last: u8, name: &str| PairedHost { mac: [0, 0, 0, 0, 0xAB, last], name: name.into(), connected: false, this_host: false };
        let hosts = [host(1, "phone"), host(2, "phone"), host(3, "laptop")];
        assert_eq!(labels(&hosts), ["phone (AB:01)", "phone (AB:02)", "laptop"]);
    }
}
