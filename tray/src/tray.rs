//! StatusNotifierItem tray. Menu clicks are queued to one worker, because a
//! Bluetooth exchange takes seconds and must not block the menu.

use std::fs::File;
use std::process::Command;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use bmap::device_management::PairedHost;
use bmap::{BmapError, BmapResult};
use ksni::blocking::TrayMethods;
use ksni::menu::{CheckmarkItem, MenuItem, RadioGroup, RadioItem, StandardItem, SubMenu};

use crate::badge::{battery_icon, crossed};
use crate::headset::{self, labels, manager, session, Dev, State, MODES, SIDETONE};

const REFRESH: Duration = Duration::from_secs(30);

pub(crate) enum Action {
    Refresh,
    Toggle(PairedHost),
    Solo,
    Mode(&'static str),
    Sidetone(&'static str),
    Multipoint(bool),
    /// Equalizer band (0 bass, 1 mid, 2 treble) and its new value.
    Band(usize, i8),
    Prompts(bool),
}

struct BoseTray {
    state: Option<State>,
    queue: Sender<Action>,
}

impl BoseTray {
    fn send(&self, a: Action) {
        let _ = self.queue.send(a);
    }
}

fn radio(
    title: &str,
    options: &'static [&'static str],
    current: Option<&str>,
    action: fn(&'static str) -> Action,
) -> MenuItem<BoseTray> {
    let selected = current.and_then(|c| options.iter().position(|o| *o == c));
    SubMenu {
        label: format!("{title}: {}", current.unwrap_or("?")),
        submenu: vec![RadioGroup {
            selected: selected.unwrap_or(usize::MAX),
            select: Box::new(move |t: &mut BoseTray, i| t.send(action(options[i]))),
            options: options.iter().map(|o| RadioItem { label: o.to_string(), ..Default::default() }).collect(),
        }
        .into()],
        ..Default::default()
    }
    .into()
}

fn item(label: impl Into<String>, activate: impl Fn(&mut BoseTray) + Send + 'static) -> MenuItem<BoseTray> {
    StandardItem { label: label.into(), activate: Box::new(activate), ..Default::default() }.into()
}

fn text(label: impl Into<String>) -> MenuItem<BoseTray> {
    StandardItem { label: label.into(), enabled: false, ..Default::default() }.into()
}

/// A single underscore marks an access key in menu labels.
fn escape(s: &str) -> String {
    s.replace('_', "__")
}

impl ksni::Tray for BoseTray {
    fn id(&self) -> String {
        "bose-tray".into()
    }

    fn icon_name(&self) -> String {
        // a name would take precedence over the battery pixmap
        match self.state.as_ref().and_then(|s| s.battery) {
            Some(_) => String::new(),
            None => "audio-headphones".into(),
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.state.as_ref().and_then(|s| s.battery).map(battery_icon).into_iter().collect()
    }

    fn title(&self) -> String {
        "Bose headset".into()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let title = match &self.state {
            Some(s) => format!("{} · battery {} %", s.name, s.battery.map_or("?".into(), |b| b.to_string())),
            None => "Bose: not connected".into(),
        };
        ksni::ToolTip { title, ..Default::default() }
    }

    /// Left click.
    fn activate(&mut self, _x: i32, _y: i32) {
        open_settings();
        self.send(Action::Refresh);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let mut m = Vec::new();
        match &self.state {
            None => m.push(text("No Bose headset connected")),
            Some(s) => {
                m.push(text(escape(&self.tool_tip().title)));
                m.push(MenuItem::Separator);
                for (h, label) in s.hosts.iter().zip(labels(&s.hosts)) {
                    let host = h.clone();
                    let suffix = if h.this_host { " (this computer)" } else { "" };
                    m.push(
                        CheckmarkItem {
                            label: escape(&format!("{label}{suffix}")),
                            checked: h.connected,
                            enabled: !h.this_host,
                            activate: Box::new(move |t: &mut Self| t.send(Action::Toggle(host.clone()))),
                            ..Default::default()
                        }
                        .into(),
                    );
                }
                m.push(item("Only this computer", |t| t.send(Action::Solo)));
                m.push(MenuItem::Separator);
                m.push(radio("Mode", &MODES, s.mode.as_deref(), Action::Mode));
                m.push(radio("Sidetone", &SIDETONE, s.sidetone.as_deref(), Action::Sidetone));
                if let Some(on) = s.multipoint {
                    m.push(
                        CheckmarkItem {
                            label: "Multipoint".into(),
                            checked: on,
                            activate: Box::new(move |t: &mut Self| t.send(Action::Multipoint(!on))),
                            ..Default::default()
                        }
                        .into(),
                    );
                }
            }
        }
        m.push(MenuItem::Separator);
        m.push(item("Settings…", |_| open_settings()));
        m.push(item("Refresh", |t| t.send(Action::Refresh)));
        m.push(item("Quit", |_| std::process::exit(0)));
        m
    }
}

fn open_settings() {
    let child = std::env::current_exe().and_then(|exe| Command::new(exe).arg("settings").spawn());
    match child {
        Ok(mut c) => drop(std::thread::spawn(move || c.wait())),
        Err(e) => notify(&format!("settings window: {e}")),
    }
}

/// Returns a message for the user when something did not work.
pub(crate) fn perform(dev: &Dev, action: &Action) -> BmapResult<Option<String>> {
    let message = match action {
        Action::Refresh => None,
        Action::Toggle(h) => {
            let ok = if h.connected { manager(dev).disconnect(h.mac)? } else { manager(dev).connect(h.mac)? };
            (!ok).then(|| format!("{}: did not {}", h.name, if h.connected { "disconnect" } else { "connect" }))
        }
        Action::Solo => {
            let (_, failed) = manager(dev).solo()?;
            (!failed.is_empty()).then(|| format!("{} host(s) stayed connected", failed.len()))
        }
        Action::Mode(m) => dev.set_mode(m, false).map(|_| None)?,
        Action::Sidetone(l) => dev.set_sidetone(l).map(|_| None)?,
        Action::Multipoint(on) => dev.set_multipoint(*on).map(|_| None)?,
        Action::Band(band, value) => {
            // the library writes all three bands, so keep the other two
            let mut v: Vec<i8> = dev.eq()?.iter().map(|b| b.current).collect();
            if v.len() != 3 || *band >= 3 {
                return Ok(Some("unexpected equalizer reply".into()));
            }
            v[*band] = *value;
            dev.set_eq(v[0], v[1], v[2]).map(|_| None)?
        }
        Action::Prompts(on) => dev.set_prompts(*on).map(|_| None)?,
    };
    Ok(message)
}

fn notify(message: &str) {
    let _ = Command::new("notify-send").args(["--icon=audio-headphones", "Bose", message]).status();
}

pub fn run() -> BmapResult<()> {
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let single = File::create(format!("{dir}/bose-tray.lock"))
        .map_err(|e| BmapError::Connection(format!("lock file: {e}")))?;
    if single.try_lock().is_err() {
        return Ok(()); // already running
    }
    let (queue, actions) = mpsc::channel();
    let tray = BoseTray { state: None, queue };
    let handle = tray.spawn().map_err(|e| BmapError::Connection(format!("tray: {e}")))?;
    let mut next = Action::Refresh;
    let mut last_level = None;
    loop {
        let result = session(|dev| {
            match perform(dev, &next) {
                Ok(Some(m)) => notify(&m),
                Ok(None) => {}
                Err(e) => notify(&e.to_string()),
            }
            headset::state(dev)
        });
        if let Err(e) = &result {
            if !matches!(next, Action::Refresh) {
                notify(&e.to_string());
            }
        }
        if let Some(level) = result.as_ref().ok().and_then(|s| s.battery) {
            if crossed(last_level, level).is_some() {
                notify(&format!("Headset battery {level} % - charge it"));
            }
            last_level = Some(level);
        }
        if handle.update(|t| t.state = result.ok()).is_none() {
            return Ok(());
        }
        next = match actions.recv_timeout(REFRESH) {
            Ok(a) => a,
            Err(mpsc::RecvTimeoutError::Timeout) => Action::Refresh,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
        };
    }
}
