//! Settings window. A process of its own (`bose settings`), so that its event
//! loop and the tray never block each other.

use std::fs::File;
use std::sync::mpsc;

use bmap::{BmapError, BmapResult};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel, Weak};

use crate::headset::{self, labels, session, Dev, State, MODES, SIDETONE};
use crate::tray::{perform, Action};

slint::include_modules!();

/// Values the window shows but the headset does not let us change.
struct Info {
    equalizer: String,
    prompts: String,
    firmware: String,
}

fn info(dev: &Dev) -> Info {
    let unknown = || "?".to_string();
    Info {
        equalizer: dev.eq().map_or_else(
            |_| unknown(),
            |bands| bands.iter().map(|b| format!("{} {:+}", b.name, b.current)).collect::<Vec<_>>().join(", "),
        ),
        prompts: dev
            .prompts()
            .map_or_else(|_| unknown(), |(on, language)| format!("{} ({language})", if on { "on" } else { "off" })),
        firmware: dev.firmware().unwrap_or_else(|_| unknown()),
    }
}

fn names(options: &[&str]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(options.iter().map(|o| SharedString::from(*o)).collect::<Vec<_>>()))
}

fn index(options: &[&str], current: Option<&str>) -> i32 {
    current.and_then(|c| options.iter().position(|o| *o == c)).map_or(-1, |i| i as i32)
}

fn show(ui: &Settings, state: &State, info: Info) {
    let battery = state.battery.map_or("?".into(), |b| b.to_string());
    ui.set_headline(format!("{} · battery {battery} %", state.name).into());
    let hosts: Vec<Host> = state
        .hosts
        .iter()
        .zip(labels(&state.hosts))
        .map(|(h, label)| Host { name: label.into(), connected: h.connected, this_host: h.this_host })
        .collect();
    ui.set_hosts(ModelRc::new(VecModel::from(hosts)));
    ui.set_mode(index(&MODES, state.mode.as_deref()));
    ui.set_sidetone(index(&SIDETONE, state.sidetone.as_deref()));
    ui.set_multipoint(state.multipoint.unwrap_or(false));
    ui.set_equalizer(info.equalizer.into());
    ui.set_prompts(info.prompts.into());
    ui.set_firmware(info.firmware.into());
    ui.set_ready(true);
}

/// Bluetooth takes seconds, so one thread does it while the window stays alive.
fn worker(ui: Weak<Settings>, actions: mpsc::Receiver<Request>, hosts: std::sync::Arc<std::sync::Mutex<Option<State>>>) {
    for request in actions {
        let known = hosts.lock().unwrap().clone();
        let action = match request {
            Request::Do(a) => a,
            Request::Host(i) => match known.and_then(|s| s.hosts.get(i).cloned()) {
                Some(h) => Action::Toggle(h),
                None => Action::Refresh,
            },
        };
        let result = session(|dev| {
            let message = perform(dev, &action).unwrap_or_else(|e| Some(e.to_string()));
            Ok((headset::state(dev)?, info(dev), message))
        });
        let hosts = hosts.clone();
        let _ = ui.upgrade_in_event_loop(move |ui| {
            match result {
                Ok((state, info, message)) => {
                    show(&ui, &state, info);
                    *hosts.lock().unwrap() = Some(state);
                    ui.set_message(message.unwrap_or_default().into());
                }
                Err(e) => {
                    ui.set_headline("No Bose headset connected".into());
                    ui.set_ready(false);
                    ui.set_hosts(ModelRc::default());
                    ui.set_message(e.to_string().into());
                }
            }
            ui.set_busy(false);
        });
    }
}

enum Request {
    Do(Action),
    Host(usize),
}

pub fn run() -> BmapResult<()> {
    let failed = |e: slint::PlatformError| BmapError::Connection(format!("window: {e}"));
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let single = File::create(format!("{dir}/bose-settings.lock"))
        .map_err(|e| BmapError::Connection(format!("lock file: {e}")))?;
    if single.try_lock().is_err() {
        return Ok(()); // already open
    }

    let ui = Settings::new().map_err(failed)?;
    ui.set_modes(names(&MODES));
    ui.set_sidetones(names(&SIDETONE));

    let (queue, requests) = mpsc::channel();
    let state = Default::default();
    let weak = ui.as_weak();
    std::thread::spawn(move || worker(weak, requests, state));

    let weak = ui.as_weak();
    let send = move |request: Request| {
        if let Some(ui) = weak.upgrade() {
            ui.set_busy(true);
        }
        let _ = queue.send(request);
    };
    let s = send.clone();
    ui.on_toggle_host(move |i| s(Request::Host(i as usize)));
    let s = send.clone();
    ui.on_solo(move || s(Request::Do(Action::Solo)));
    let s = send.clone();
    ui.on_set_mode(move |v| {
        if let Some(m) = MODES.iter().find(|m| **m == v.as_str()) {
            s(Request::Do(Action::Mode(m)));
        }
    });
    let s = send.clone();
    ui.on_set_sidetone(move |v| {
        if let Some(l) = SIDETONE.iter().find(|l| **l == v.as_str()) {
            s(Request::Do(Action::Sidetone(l)));
        }
    });
    let s = send.clone();
    ui.on_set_multipoint(move |on| s(Request::Do(Action::Multipoint(on))));
    let s = send.clone();
    ui.on_refresh(move || s(Request::Do(Action::Refresh)));

    send(Request::Do(Action::Refresh));
    ui.run().map_err(failed)
}
