//! The runtime thread: turns raw G13 reports into key events, applies the
//! active profile through the [`Engine`], drives scripts, and reports what
//! happens back to the UI.

use crate::engine::{Engine, Output, Sink, TrackedSink};
use crate::keys::{deflection, G13Key, InputState, StickTracker};
use crate::model::{Action, Profile, StickMode};
use crate::script::{ScriptEvent, ScriptHost, SharedState};
use crossbeam_channel::{select, unbounded, Receiver, Sender};
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub enum Command {
    /// A decoded report from the device.
    Input(InputState),
    /// Device connected / disconnected.
    DeviceConnected(bool),
    /// Switch to (or reload) this profile.
    SetProfile(Arc<Profile>),
    /// Master output switch.
    SetOutput(bool),
    /// Release everything (e.g. while recording in the UI).
    ReleaseAll,
    Shutdown,
}

#[derive(Clone, Debug)]
pub enum Notice {
    KeyChanged { key: G13Key, down: bool },
    /// What a key press sent, for the activity log.
    Fired { key: G13Key, summary: String },
    Stick { x: u8, y: u8, center: Option<(u8, u8)> },
    BankChanged(usize),
    Log(String),
    Error(String),
}

/// Sink handed to the engine: routes script calls to the script host and
/// everything else to the platform sink.
struct Router {
    platform: Arc<dyn Sink>,
    scripts: crossbeam_channel::Sender<(String, G13Key)>,
}

impl Sink for Router {
    fn emit(&self, out: &Output) -> Result<(), String> {
        match out {
            Output::Script { function, key } => {
                let _ = self.scripts.send((function.clone(), *key));
                Ok(())
            }
            o => self.platform.emit(o),
        }
    }
}

pub struct Runtime {
    pub commands: Sender<Command>,
    pub notices: Receiver<Notice>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Runtime {
    pub fn start(platform: Arc<dyn Sink>) -> Runtime {
        let (cmd_tx, cmd_rx) = unbounded();
        let (note_tx, note_rx) = unbounded();
        let handle = std::thread::Builder::new()
            .name("g13-runtime".into())
            .spawn(move || run(platform, cmd_rx, note_tx))
            .expect("spawn runtime");
        Runtime { commands: cmd_tx, notices: note_rx, handle: Some(handle) }
    }

    pub fn send(&self, c: Command) {
        let _ = self.commands.send(c);
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Shutdown);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

struct State {
    engine: Engine,
    sink: Arc<TrackedSink>,
    profile: Option<Arc<Profile>>,
    bank: usize,
    output: bool,
    pressed: HashSet<G13Key>,
    stick: StickTracker,
    shared: Arc<SharedState>,
    scripts: ScriptHost,
    script_events: Sender<ScriptEvent>,
    notices: Sender<Notice>,
    last_stick: (u8, u8),
    /// How far the stick is pushed, while it moves the mouse or a gamepad stick.
    push: (f32, f32),
    /// When the stick last moved the mouse; None while it doesn't.
    mouse_at: Option<Instant>,
    /// Parts of pixels still to move.
    mouse_rest: (f32, f32),
}

/// How often the stick moves the mouse.
const MOUSE_TICK: Duration = Duration::from_millis(8);

fn run(platform: Arc<dyn Sink>, commands: Receiver<Command>, notices: Sender<Notice>) {
    let (script_tx, script_rx) = unbounded::<(String, G13Key)>();
    let (sev_tx, sev_rx) = unbounded::<ScriptEvent>();
    let router: Arc<dyn Sink> = Arc::new(Router { platform, scripts: script_tx });
    let sink = Arc::new(TrackedSink::new(router));
    let seed = Instant::now().elapsed().as_nanos() as u64 ^ 0xA5A5_5A5A_1234_5678;
    let mut st = State {
        engine: Engine::new(sink.clone(), seed),
        sink,
        profile: None,
        bank: 0,
        output: true,
        pressed: HashSet::new(),
        stick: StickTracker::default(),
        shared: Arc::new(SharedState::default()),
        scripts: ScriptHost::none(),
        script_events: sev_tx,
        notices,
        last_stick: (0, 0),
        push: (0.0, 0.0),
        mouse_at: None,
        mouse_rest: (0.0, 0.0),
    };

    loop {
        let timeout = st
            .engine
            .next_deadline()
            .map(|d| d.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_millis(250));
        let timeout = if st.mouse_at.is_some() { timeout.min(MOUSE_TICK) } else { timeout };
        select! {
            recv(commands) -> msg => match msg {
                Ok(Command::Shutdown) | Err(_) => break,
                Ok(c) => st.handle(c),
            },
            recv(script_rx) -> msg => if let Ok((f, k)) = msg { st.scripts.call(&f, k); },
            recv(sev_rx) -> msg => if let Ok(ev) = msg {
                let _ = st.notices.send(match ev {
                    ScriptEvent::Log(s) => Notice::Log(format!("script: {s}")),
                    ScriptEvent::Error(s) => Notice::Error(s),
                });
            },
            default(timeout) => {}
        }
        st.engine.tick(Instant::now());
        st.move_mouse(Instant::now());
        for e in st.sink.take_errors() {
            let _ = st.notices.send(Notice::Error(e));
        }
    }
    st.scripts.stop();
    st.push_stick((0.0, 0.0));
    st.engine.cancel_all();
}

impl State {
    fn handle(&mut self, c: Command) {
        match c {
            Command::Input(input) => self.on_input(input),
            Command::DeviceConnected(on) => {
                if !on {
                    self.release_everything();
                }
                self.stick.reset();
            }
            Command::SetProfile(p) => self.set_profile(p),
            Command::SetOutput(on) => {
                self.output = on;
                if !on {
                    self.push_stick((0.0, 0.0));
                    self.engine.cancel_all();
                    self.sink.release_all();
                }
            }
            Command::ReleaseAll => {
                self.push_stick((0.0, 0.0));
                self.engine.cancel_all();
                self.sink.release_all();
            }
            Command::Shutdown => {}
        }
    }

    /// Pass on how far the stick is pushed, as the profile's stick mode says.
    fn push_stick(&mut self, push: (f32, f32)) {
        if push == self.push {
            return;
        }
        self.push = push;
        let right = match self.profile.as_ref().map(|p| p.stick()) {
            Some(StickMode::LeftStick) => false,
            Some(StickMode::RightStick) => true,
            _ => {
                // The mouse: `move_mouse` keeps it going.
                self.mouse_at = if push == (0.0, 0.0) { None } else { self.mouse_at.or(Some(Instant::now())) };
                self.mouse_rest = if push == (0.0, 0.0) { (0.0, 0.0) } else { self.mouse_rest };
                return;
            }
        };
        self.sink.emit(&Output::PadStick { right, x: push.0, y: push.1 });
    }

    /// Move the mouse as far as the stick asks for since the last time.
    fn move_mouse(&mut self, now: Instant) {
        let (Some(last), Some(p)) = (self.mouse_at, &self.profile) else { return };
        let seconds = now.duration_since(last).min(Duration::from_millis(50)).as_secs_f32();
        self.mouse_at = Some(now);
        // Speed rises with the square of the push, for fine aim near the middle.
        let step = p.mouse_speed as f32 * self.push.0.hypot(self.push.1) * seconds;
        self.mouse_rest.0 += self.push.0 * step;
        self.mouse_rest.1 -= self.push.1 * step;
        let (dx, dy) = (self.mouse_rest.0.trunc(), self.mouse_rest.1.trunc());
        if (dx, dy) != (0.0, 0.0) {
            self.mouse_rest.0 -= dx;
            self.mouse_rest.1 -= dy;
            self.sink.emit(&Output::MouseMoveBy(dx as i32, dy as i32));
        }
    }

    fn set_profile(&mut self, p: Arc<Profile>) {
        if self.profile.as_ref().is_some_and(|old| old.stick() != p.stick()) {
            self.push_stick((0.0, 0.0)); // let go of what the old mode was moving
        }
        let same_id = self.profile.as_ref().is_some_and(|old| old.id == p.id);
        let script_changed = self.profile.as_ref().is_none_or(|old| old.script != p.script);
        if script_changed || !same_id {
            // Stop the old script first, then release anything it or the engine held.
            self.scripts.stop();
            self.engine.cancel_all();
            self.sink.release_all();
            self.scripts = match ScriptHost::start(&p.script, self.sink.clone(), self.shared.clone(),
                                                   self.script_events.clone()) {
                Ok(h) => h,
                Err(e) => {
                    let _ = self.notices.send(Notice::Error(e));
                    ScriptHost::none()
                }
            };
        }
        // Plug the gamepad in now: many games only look for one when they start. It stays
        // plugged in when the profile changes, so games don't see it come and go.
        if p.uses_gamepad() {
            self.sink.emit(&Output::PadPlug(p.gamepad));
        }
        self.profile = Some(p);
        let _ = self.notices.send(Notice::BankChanged(self.bank));
    }

    fn release_everything(&mut self) {
        self.push_stick((0.0, 0.0));
        for k in std::mem::take(&mut self.pressed) {
            let _ = self.notices.send(Notice::KeyChanged { key: k, down: false });
        }
        self.shared.pressed.lock().unwrap().clear();
        self.engine.cancel_all();
        self.sink.release_all();
    }

    fn on_input(&mut self, input: InputState) {
        let deadzone = self.profile.as_ref().map_or(50, |p| p.stick_deadzone);
        let eight = self.profile.as_ref().is_some_and(|p| p.stick_sections == 8);
        let mut now_down: HashSet<G13Key> = input.buttons.iter().copied().collect();
        let button = self.stick.update(input.stick_x, input.stick_y, deadzone, eight);
        match self.profile.as_ref().filter(|p| p.stick() != StickMode::Buttons) {
            None => now_down.extend(button),
            Some(p) if self.output => {
                let center = self.stick.center().unwrap_or((128, 128));
                self.push_stick(deflection(input.stick_x, input.stick_y, center, p.deadzone()));
            }
            Some(_) => {}
        }
        let s = (input.stick_x, input.stick_y);
        if s != self.last_stick {
            self.last_stick = s;
            let _ = self.notices.send(Notice::Stick { x: s.0, y: s.1, center: self.stick.center() });
        }
        let pressed: Vec<G13Key> = now_down.difference(&self.pressed).copied().collect();
        let released: Vec<G13Key> = self.pressed.difference(&now_down).copied().collect();
        self.pressed = now_down;
        *self.shared.pressed.lock().unwrap() = self.pressed.clone();
        let now = Instant::now();
        for k in released {
            let _ = self.notices.send(Notice::KeyChanged { key: k, down: false });
            self.engine.release(k, now);
            if self.output {
                self.scripts.key_hook(k, false);
            }
        }
        for k in pressed {
            let _ = self.notices.send(Notice::KeyChanged { key: k, down: true });
            if let Some(b) = k.bank_index() {
                if b != self.bank {
                    self.engine.cancel_all();
                    self.bank = b;
                    self.shared.bank.store(b, Ordering::Relaxed);
                    let _ = self.notices.send(Notice::BankChanged(b));
                }
                continue;
            }
            if !self.output {
                continue;
            }
            self.scripts.key_hook(k, true);
            if let Some(m) = self.profile.as_ref().and_then(|p| p.mapping(self.bank, k)).cloned() {
                if let Action::Script { function } = &m.action {
                    if !self.scripts.functions().iter().any(|f| f == function) {
                        let _ = self.notices.send(Notice::Error(format!(
                            "{k}: script function \"{function}\" not found")));
                        continue;
                    }
                }
                self.engine.press(k, &m, now);
                let _ = self.notices.send(Notice::Fired { key: k, summary: m.action.summary() });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Mapping, Trigger};
    use std::sync::Mutex;

    #[derive(Default)]
    struct Rec(Mutex<Vec<Output>>);
    impl Sink for Rec {
        fn emit(&self, out: &Output) -> Result<(), String> {
            self.0.lock().unwrap().push(out.clone());
            Ok(())
        }
    }
    impl Rec {
        fn take(&self) -> Vec<Output> {
            std::mem::take(&mut *self.0.lock().unwrap())
        }
    }

    fn input(keys: &[G13Key]) -> Command {
        Command::Input(InputState { buttons: keys.to_vec(), stick_x: 128, stick_y: 128, raw_bits: 0 })
    }

    /// Send commands, then wait until the runtime has handled them.
    fn settle(rt: &Runtime) {
        std::thread::sleep(Duration::from_millis(60));
        while rt.notices.try_recv().is_ok() {}
    }

    const A: u16 = 0x41;
    const B: u16 = 0x42;

    fn profile() -> Profile {
        let mut p = Profile::new("test");
        let m = |k: &str| Mapping {
            action: Action::Keys { keys: vec![k.into()] },
            trigger: Trigger::Once { stop_on_release: true },
            ..Default::default()
        };
        p.banks[0].map.insert(G13Key::G1, m("A"));
        p.banks[1].map.insert(G13Key::G1, m("B"));
        p
    }

    #[test]
    fn input_to_output_end_to_end() {
        let rec = Arc::new(Rec::default());
        let rt = Runtime::start(rec.clone());
        rt.send(Command::SetProfile(Arc::new(profile())));
        rt.send(input(&[]));
        settle(&rt);
        rec.take();

        // Press and release G1 in bank M1 -> A down, A up.
        rt.send(input(&[G13Key::G1]));
        settle(&rt);
        assert_eq!(rec.take(), vec![Output::KeyDown(A)]);
        rt.send(input(&[]));
        settle(&rt);
        assert_eq!(rec.take(), vec![Output::KeyUp(A)]);

        // M2 switches bank; G1 now sends B.
        rt.send(input(&[G13Key::M2]));
        rt.send(input(&[]));
        rt.send(input(&[G13Key::G1]));
        settle(&rt);
        assert_eq!(rec.take(), vec![Output::KeyDown(B)]);

        // Pausing output while G1 is held releases B.
        rt.send(Command::SetOutput(false));
        settle(&rt);
        assert_eq!(rec.take(), vec![Output::KeyUp(B)]);

        // While paused, presses send nothing.
        rt.send(input(&[]));
        rt.send(input(&[G13Key::G1]));
        settle(&rt);
        assert!(rec.take().is_empty());

        // Output back on, hold G1, then the device disconnects -> released.
        rt.send(Command::SetOutput(true));
        rt.send(input(&[]));
        rt.send(input(&[G13Key::G1]));
        settle(&rt);
        assert_eq!(rec.take(), vec![Output::KeyDown(B)]);
        rt.send(Command::DeviceConnected(false));
        settle(&rt);
        assert_eq!(rec.take(), vec![Output::KeyUp(B)]);
    }

    #[test]
    fn gamepad_is_plugged_in_only_for_profiles_that_use_it() {
        use crate::gamepad::{PadInput, PadKind};
        let rec = Arc::new(Rec::default());
        let rt = Runtime::start(rec.clone());
        let mut p = profile();
        rt.send(Command::SetProfile(Arc::new(p.clone())));
        settle(&rt);
        assert!(rec.take().is_empty());
        p.gamepad = PadKind::DualShock4;
        p.banks[0].map.insert(G13Key::StickUp, Mapping {
            action: Action::Gamepad { inputs: vec![PadInput::LeftStickUp] },
            ..Default::default()
        });
        rt.send(Command::SetProfile(Arc::new(p)));
        settle(&rt);
        assert_eq!(rec.take(), vec![Output::PadPlug(PadKind::DualShock4)]);
    }

    fn stick(x: u8, y: u8) -> Command {
        Command::Input(InputState { buttons: Vec::new(), stick_x: x, stick_y: y, raw_bits: 0 })
    }

    #[test]
    fn stick_moves_a_gamepad_stick_and_lets_go() {
        let rec = Arc::new(Rec::default());
        let rt = Runtime::start(rec.clone());
        let mut p = profile();
        p.stick_mode = Some(StickMode::RightStick);
        rt.send(Command::SetProfile(Arc::new(p)));
        rt.send(stick(128, 128));
        settle(&rt);
        rec.take();
        rt.send(stick(190, 128));
        rt.send(stick(255, 128));
        rt.send(stick(128, 128));
        settle(&rt);
        let got = rec.take();
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(matches!(got[0], Output::PadStick { right: true, x, y } if x > 0.3 && x < 0.8 && y == 0.0), "{got:?}");
        assert_eq!(got[1..], [Output::PadStick { right: true, x: 1.0, y: 0.0 }, Output::PadStick { right: true, x: 0.0, y: 0.0 }]);
        // Pausing the output, or losing the G13, centres it too.
        rt.send(stick(255, 128));
        rt.send(Command::DeviceConnected(false));
        settle(&rt);
        assert_eq!(rec.take().last(), Some(&Output::PadStick { right: true, x: 0.0, y: 0.0 }));
    }

    #[test]
    fn stick_moves_the_mouse_until_released() {
        let rec = Arc::new(Rec::default());
        let rt = Runtime::start(rec.clone());
        let mut p = profile();
        p.stick_mode = Some(StickMode::Mouse);
        rt.send(Command::SetProfile(Arc::new(p)));
        rt.send(stick(128, 128));
        rt.send(stick(255, 128)); // one report: it must keep moving without more
        std::thread::sleep(Duration::from_millis(300));
        rt.send(stick(128, 128));
        settle(&rt);
        let moved: i32 = rec.take().iter().map(|o| match o {
            Output::MouseMoveBy(x, 0) => *x,
            o => panic!("{o:?}"),
        }).sum();
        assert!((200..=480).contains(&moved), "{moved} pixels in 0.3 s at 1200 per second");
        settle(&rt);
        assert!(rec.take().is_empty(), "still moving after release");
    }

    #[test]
    fn script_keys_released_on_script_change() {
        let rec = Arc::new(Rec::default());
        let rt = Runtime::start(rec.clone());
        let mut p = profile();
        p.script = "fn hold() { down(\"A\"); }".into();
        p.banks[0].map.insert(G13Key::G2, Mapping {
            action: Action::Script { function: "hold".into() },
            ..Default::default()
        });
        rt.send(Command::SetProfile(Arc::new(p.clone())));
        rt.send(input(&[]));
        settle(&rt);
        rt.send(input(&[G13Key::G2]));
        std::thread::sleep(Duration::from_millis(200));
        let notes: Vec<Notice> = rt.notices.try_iter().collect();
        let got = rec.take();
        assert!(got.contains(&Output::KeyDown(A)), "{got:?} {notes:?}");
        p.script.push_str("\n// edited");
        rt.send(Command::SetProfile(Arc::new(p)));
        std::thread::sleep(Duration::from_millis(200));
        settle(&rt);
        assert!(rec.take().contains(&Output::KeyUp(A)), "script-held key not released");
    }
}
