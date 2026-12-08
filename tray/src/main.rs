mod badge;
mod headset;
mod settings;
mod tray;

use std::process::ExitCode;

use bmap::device_management::PairedHost;
use bmap::{BmapError, BmapResult};

use headset::{labels, manager, session, Dev, MODES, SIDETONE};

const USAGE: &str = "bose [list]                    hosts, battery and settings
bose solo                      disconnect every other host
bose connect|disconnect NAME   NAME: part of the host name
bose mode quiet|aware|immersion
bose sidetone off|low|medium|high
bose multipoint on|off
bose tray                      tray icon
bose settings                  settings window";

fn find(dev: &Dev, part: &str, connected_first: bool) -> BmapResult<(PairedHost, String)> {
    let hosts = manager(dev).hosts()?;
    let text = labels(&hosts);
    let mut hits: Vec<(PairedHost, String)> = hosts
        .into_iter()
        .zip(text)
        .filter(|(h, t)| !h.this_host && t.to_lowercase().contains(&part.to_lowercase()))
        .collect();
    if connected_first && hits.iter().any(|(h, _)| h.connected) {
        hits.retain(|(h, _)| h.connected);
    }
    if hits.len() == 1 {
        return Ok(hits.remove(0));
    }
    let names: Vec<&str> = hits.iter().map(|(_, t)| t.as_str()).collect();
    Err(BmapError::InvalidArg(format!("'{part}' matches {} hosts: {}", names.len(), names.join(", "))))
}

fn list(dev: &Dev) -> BmapResult<bool> {
    let s = headset::state(dev)?;
    let on = |b: bool| if b { "on" } else { "off" };
    println!(
        "{}  battery {} %  mode {}  sidetone {}  multipoint {}",
        s.name,
        s.battery.map_or("?".into(), |b| b.to_string()),
        s.mode.as_deref().unwrap_or("?"),
        s.sidetone.as_deref().unwrap_or("?"),
        s.multipoint.map_or("?", on),
    );
    for (h, t) in s.hosts.iter().zip(labels(&s.hosts)) {
        println!("  [{}] {t}{}", if h.connected { 'x' } else { ' ' }, if h.this_host { "  (this computer)" } else { "" });
    }
    Ok(true)
}

fn run(args: &[&str]) -> BmapResult<bool> {
    match args {
        [] | ["list"] => session(list),
        ["solo"] => session(|d| {
            let (done, failed) = manager(d).solo()?;
            let names = |v: &[PairedHost]| v.iter().map(|h| h.name.clone()).collect::<Vec<_>>().join(", ");
            println!("disconnected: {}", if done.is_empty() { "nothing else was connected".into() } else { names(&done) });
            if !failed.is_empty() {
                println!("failed: {}", names(&failed));
            }
            Ok(failed.is_empty())
        }),
        [verb @ ("connect" | "disconnect"), part] => session(|d| {
            let connect = *verb == "connect";
            let (host, label) = find(d, part, !connect)?;
            let ok = if connect { manager(d).connect(host.mac)? } else { manager(d).disconnect(host.mac)? };
            println!("{verb} {label}: {}", if ok { "ok" } else { "failed" });
            Ok(ok)
        }),
        ["mode", m] if MODES.contains(m) => session(|d| d.set_mode(m, false).map(|_| true)),
        ["sidetone", l] if SIDETONE.contains(l) => session(|d| d.set_sidetone(l).map(|_| true)),
        ["multipoint", v @ ("on" | "off")] => session(|d| d.set_multipoint(*v == "on").map(|_| true)),
        _ => {
            eprintln!("{USAGE}");
            Ok(false)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["tray"] => tray::run().map(|_| true),
        ["settings"] => settings::run().map(|_| true),
        _ => run(&args),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("bose: {e}");
            ExitCode::FAILURE
        }
    }
}
