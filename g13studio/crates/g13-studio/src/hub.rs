//! Background "hub": owns the device and runtime threads, watches which app
//! is active to pick the profile, and keeps [`Live`] state for the UI.

use crossbeam_channel::{select, tick, unbounded, Receiver, Sender};
use eframe::egui;
use g13_core::keys::G13Key;
use g13_core::model::{Profile, Settings};
use g13_core::runtime::{Command, Notice, Runtime};
use g13_core::store::{choose_profile, ActiveReason};
use g13_platform::device::{Device, DeviceCommand, DeviceEvent};
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
    Info,
    Key,
    Error,
}

#[derive(Clone)]
pub struct LogLine {
    pub time: String,
    pub kind: LogKind,
    pub text: String,
}

/// State the UI reads every frame.
pub struct Live {
    pub connected: bool,
    pub pressed: HashSet<G13Key>,
    pub stick: (u8, u8),
    pub stick_center: Option<(u8, u8)>,
    pub bank: usize,
    pub active: Option<Uuid>,
    pub reason: ActiveReason,
    pub lcore_running: bool,
    /// False while macOS blocks sending keys, until the user allows the app.
    pub output_allowed: bool,
    /// See [`g13_platform::gamepad_problem`].
    pub gamepad_problem: Option<(&'static str, Option<&'static str>)>,
    pub log: VecDeque<LogLine>,
}

impl Live {
    pub fn log(&mut self, kind: LogKind, text: impl Into<String>) {
        self.log.push_back(LogLine { time: g13_platform::local_time(), kind, text: text.into() });
        while self.log.len() > 400 {
            self.log.pop_front();
        }
    }
}

/// Data shared between the UI and the hub.
pub struct Shared {
    pub profiles: RwLock<Vec<Profile>>,
    pub settings: RwLock<Settings>,
    /// Bumped by the UI after every edit so the hub reloads the profile.
    pub version: AtomicU64,
    /// True while the UI records keys; output stays paused.
    pub recording: std::sync::atomic::AtomicBool,
    pub live: Mutex<Live>,
    pub runtime_tx: Sender<Command>,
    pub device_tx: Sender<DeviceCommand>,
    hub_tx: Sender<HubMsg>,
    hub: Mutex<Option<JoinHandle<()>>>,
}

enum HubMsg {
    Shutdown,
}

impl Shared {
    pub fn log(&self, kind: LogKind, text: impl Into<String>) {
        self.live.lock().unwrap().log(kind, text);
    }

    pub fn bump(&self) {
        self.version.fetch_add(1, Ordering::SeqCst);
    }

    /// Stop the hub, runtime (releasing held keys) and device.
    pub fn shutdown(&self) {
        let _ = self.hub_tx.send(HubMsg::Shutdown);
        if let Some(h) = self.hub.lock().unwrap().take() {
            let _ = h.join();
        }
    }
}

pub fn start(profiles: Vec<Profile>, settings: Settings, ctx: egui::Context) -> Arc<Shared> {
    let (dev_tx, dev_rx) = unbounded::<DeviceEvent>();
    let device = Device::start(move |e| {
        let _ = dev_tx.send(e);
    });
    let runtime = Runtime::start(g13_platform::output_sink());
    runtime.send(Command::SetOutput(settings.output_enabled));
    let (hub_tx, hub_rx) = unbounded();
    let shared = Arc::new(Shared {
        profiles: RwLock::new(profiles),
        settings: RwLock::new(settings),
        version: AtomicU64::new(1),
        recording: std::sync::atomic::AtomicBool::new(false),
        live: Mutex::new(Live {
            connected: false,
            pressed: HashSet::new(),
            stick: (128, 128),
            stick_center: None,
            bank: 0,
            active: None,
            reason: ActiveReason::Manual,
            lcore_running: false,
            output_allowed: true,
            gamepad_problem: None,
            log: VecDeque::new(),
        }),
        runtime_tx: runtime.commands.clone(),
        device_tx: device.commands.clone(),
        hub_tx,
        hub: Mutex::new(None),
    });
    let s2 = shared.clone();
    let handle = std::thread::Builder::new()
        .name("g13-hub".into())
        .spawn(move || hub(s2, device, runtime, dev_rx, hub_rx, ctx))
        .expect("spawn hub");
    *shared.hub.lock().unwrap() = Some(handle);
    shared
}

fn bank_color(shared: &Shared, active: Option<Uuid>, bank: usize) -> [u8; 3] {
    let profiles = shared.profiles.read().unwrap();
    active
        .and_then(|id| profiles.iter().find(|p| p.id == id))
        .map_or([255, 255, 255], |p| p.colors[bank.min(2)])
}

fn profile_name(shared: &Shared, id: Uuid) -> String {
    shared.profiles.read().unwrap().iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_default()
}

fn hub(shared: Arc<Shared>, device: Device, runtime: Runtime, dev_rx: Receiver<DeviceEvent>,
       hub_rx: Receiver<HubMsg>, ctx: egui::Context) {
    let watch = tick(Duration::from_millis(400));
    let mut running: Vec<String> = Vec::new();
    let mut last_running = Instant::now() - Duration::from_secs(60);
    let mut last_lcore = Instant::now() - Duration::from_secs(60);
    let mut sent_version = 0u64;
    let mut sent_active: Option<Uuid> = None;
    let mut last_bank_sent: Option<(Uuid, usize, [u8; 3], String)> = None;
    let notices = runtime.notices.clone();

    loop {
        select! {
            recv(hub_rx) -> _ => break,
            recv(dev_rx) -> ev => match ev {
                Ok(DeviceEvent::Input(s)) => runtime.send(Command::Input(s)),
                Ok(DeviceEvent::Connected(on)) => {
                    runtime.send(Command::DeviceConnected(on));
                    let mut live = shared.live.lock().unwrap();
                    live.connected = on;
                    live.log(LogKind::Info, if on { "G13 connected" } else { "G13 disconnected" });
                    if !on {
                        live.pressed.clear();
                    }
                    drop(live);
                    last_bank_sent = None;
                    ctx.request_repaint();
                }
                Ok(DeviceEvent::Error(e)) => shared.log(LogKind::Error, e),
                Err(_) => break,
            },
            recv(notices) -> n => {
                let Ok(n) = n else { break };
                let mut live = shared.live.lock().unwrap();
                match n {
                    Notice::KeyChanged { key, down } => {
                        if down { live.pressed.insert(key); } else { live.pressed.remove(&key); }
                    }
                    Notice::Fired { key, summary } => live.log(LogKind::Key, format!("{key}: {summary}")),
                    Notice::Stick { x, y, center } => {
                        live.stick = (x, y);
                        live.stick_center = center;
                    }
                    Notice::BankChanged(b) => {
                        if live.bank != b {
                            live.log(LogKind::Info, format!("Bank M{}", b + 1));
                        }
                        live.bank = b;
                        // Update LEDs right away rather than on the next watch tick.
                        if let Some(id) = live.active {
                            let color = bank_color(&shared, Some(id), b);
                            let title = profile_name(&shared, id);
                            device.send(DeviceCommand::SetBank { color, bank: b, title: title.clone() });
                            last_bank_sent = Some((id, b, color, title));
                        }
                    }
                    Notice::Log(s) => live.log(LogKind::Info, s),
                    Notice::Error(s) => live.log(LogKind::Error, s),
                }
                drop(live);
                ctx.request_repaint();
            },
            recv(watch) -> _ => {
                if last_running.elapsed() >= Duration::from_secs(2) {
                    running = g13_platform::running_exes();
                    last_running = Instant::now();
                    let allowed = g13_platform::output_allowed();
                    let gamepad_problem = g13_platform::gamepad_problem();
                    let mut live = shared.live.lock().unwrap();
                    if live.output_allowed != allowed || live.gamepad_problem != gamepad_problem {
                        live.output_allowed = allowed;
                        live.gamepad_problem = gamepad_problem;
                        ctx.request_repaint();
                    }
                }
                if last_lcore.elapsed() >= Duration::from_secs(5) {
                    let on = running.iter().any(|p| {
                        let p = p.to_lowercase();
                        p.ends_with("lcore.exe") || p.ends_with("/lcore.app")
                    });
                    let mut live = shared.live.lock().unwrap();
                    if live.lcore_running != on {
                        live.lcore_running = on;
                        ctx.request_repaint();
                    }
                    last_lcore = Instant::now();
                }
                let fg = g13_platform::foreground_exe();
                let (active, reason) = {
                    let profiles = shared.profiles.read().unwrap();
                    let settings = shared.settings.read().unwrap();
                    choose_profile(&profiles, &settings, fg.as_deref(), &running)
                };
                let version = shared.version.load(Ordering::SeqCst);
                if active != sent_active || version != sent_version {
                    if active != sent_active {
                        let name = active.and_then(|id| {
                            shared.profiles.read().unwrap().iter().find(|p| p.id == id).map(|p| p.name.clone())
                        });
                        if let Some(name) = name {
                            shared.log(LogKind::Info, format!("Profile: {name}"));
                        }
                    }
                    if let Some(p) = active.and_then(|id| {
                        shared.profiles.read().unwrap().iter().find(|p| p.id == id).cloned()
                    }) {
                        runtime.send(Command::SetProfile(Arc::new(p)));
                    }
                    let output = shared.settings.read().unwrap().output_enabled
                        && !shared.recording.load(Ordering::Relaxed);
                    runtime.send(Command::SetOutput(output));
                    sent_active = active;
                    sent_version = version;
                    ctx.request_repaint();
                }
                {
                    let mut live = shared.live.lock().unwrap();
                    if live.active != active || live.reason != reason {
                        live.active = active;
                        live.reason = reason;
                        ctx.request_repaint();
                    }
                }
                // Keep backlight and M-LED in step with the active profile/bank.
                let bank = shared.live.lock().unwrap().bank;
                if let Some(id) = active {
                    let color = bank_color(&shared, active, bank);
                    let title = profile_name(&shared, id);
                    let state = Some((id, bank, color, title.clone()));
                    if last_bank_sent != state {
                        device.send(DeviceCommand::SetBank { color, bank, title });
                        last_bank_sent = state;
                    }
                }
            },
        }
    }
    drop(runtime); // releases held keys, stops scripts
    drop(device);
}
