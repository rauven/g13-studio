//! Turns G13 key presses into timed output according to a [`Mapping`].
//!
//! The engine is time-driven but never sleeps: callers pass `now`, call
//! [`Engine::tick`] at [`Engine::next_deadline`], and the engine emits output
//! through a [`TrackedSink`]. That keeps it deterministic and testable.

use crate::gamepad::{PadInput, PadKind};
use crate::keycodes::vk_from_name;
use crate::keys::G13Key;
use crate::model::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A primitive output event.
#[derive(Clone, Debug, PartialEq)]
pub enum Output {
    KeyDown(u16),
    KeyUp(u16),
    /// Unicode character down/up (layout-independent typing).
    CharDown(char),
    CharUp(char),
    MouseMove(MousePos),
    /// Move the pointer from where it is, in pixels; right and down positive.
    MouseMoveBy(i32, i32),
    MouseDown(MouseButton),
    MouseUp(MouseButton),
    Wheel(i32),
    /// Make sure this gamepad is plugged in, so games find it before a key is pressed.
    PadPlug(PadKind),
    PadDown(PadInput),
    PadUp(PadInput),
    /// Move a gamepad stick, x and y from -1 to 1; right and up positive.
    PadStick { right: bool, x: f32, y: f32 },
    Launch { path: String, args: String },
    /// Call a function in the profile script.
    Script { function: String, key: G13Key },
    /// Does nothing (used for pure waits).
    Nop,
}

impl Output {
    /// For a "down" event, the matching "up" event.
    fn release_for(&self) -> Option<Output> {
        match self {
            Output::KeyDown(vk) => Some(Output::KeyUp(*vk)),
            Output::CharDown(c) => Some(Output::CharUp(*c)),
            Output::MouseDown(b) => Some(Output::MouseUp(*b)),
            Output::PadDown(i) => Some(Output::PadUp(*i)),
            _ => None,
        }
    }
    fn releases(&self, held: &Output) -> bool {
        held.release_for().as_ref() == Some(self)
    }
}

/// Where output goes (implemented per platform).
pub trait Sink: Send + Sync {
    fn emit(&self, out: &Output) -> Result<(), String>;
}

/// Wraps a sink and remembers everything currently held down, so it can all
/// be released on cancel, profile switch, disconnect or exit. Shared by the
/// engine and the script thread.
pub struct TrackedSink {
    inner: Arc<dyn Sink>,
    held: Mutex<Vec<Output>>,
    errors: Mutex<Vec<String>>,
    /// The last error and when it was reported.
    last_error: Mutex<Option<(String, Instant)>>,
}

impl TrackedSink {
    pub fn new(inner: Arc<dyn Sink>) -> Self {
        TrackedSink { inner, held: Mutex::new(Vec::new()), errors: Mutex::new(Vec::new()), last_error: Mutex::new(None) }
    }

    pub fn emit(&self, out: &Output) {
        {
            let mut held = self.held.lock().unwrap();
            if out.release_for().is_some() {
                if !held.contains(out) {
                    held.push(out.clone());
                }
            } else {
                held.retain(|h| !out.releases(h));
            }
        }
        if let Err(e) = self.inner.emit(out) {
            // A moving stick sends a hundred outputs a second: don't repeat its error each time.
            let mut last = self.last_error.lock().unwrap();
            if last.as_ref().is_some_and(|(l, at)| *l == e && at.elapsed() < Duration::from_secs(2)) {
                return;
            }
            *last = Some((e.clone(), Instant::now()));
            let mut errs = self.errors.lock().unwrap();
            if errs.len() < 50 {
                errs.push(e);
            }
        }
    }

    pub fn release_all(&self) {
        let held: Vec<Output> = std::mem::take(&mut *self.held.lock().unwrap());
        for h in held.iter().rev() {
            if let Some(up) = h.release_for() {
                let _ = self.inner.emit(&up);
            }
        }
    }

    pub fn take_errors(&self) -> Vec<String> {
        std::mem::take(&mut *self.errors.lock().unwrap())
    }

    pub fn held_count(&self) -> usize {
        self.held.lock().unwrap().len()
    }
}

#[derive(Clone, Debug)]
struct Step {
    out: Output,
    delay_ms: u32,
}

struct Task {
    src: G13Key,
    steps: Vec<Step>,
    idx: usize,
    /// None = repeat until cancelled.
    reps_left: Option<u32>,
    gap_ms: u32,
    cycle_start: Instant,
    next: Instant,
    cancel_on_release: bool,
    jitter: Jitter,
    downs: Vec<Output>,
}

/// Small deterministic PRNG (xorshift64*), enough for timing jitter.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn range(&mut self, lo: i32, hi: i32) -> i32 {
        let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        let span = (hi as i64 - lo as i64 + 1) as u64;
        lo + (self.next() % span) as i32
    }
}

pub struct Engine {
    sink: Arc<TrackedSink>,
    tasks: Vec<Task>,
    /// Releases to send when a mirrored (held) mapping's key goes up.
    mirrors: HashMap<G13Key, Vec<Output>>,
    rng: Rng,
}

const TAP_MS: u32 = 20;
/// Shortest allowed repeat cycle (press + gap) in milliseconds.
pub const MIN_CYCLE_MS: u32 = 10;

impl Engine {
    pub fn new(sink: Arc<TrackedSink>, seed: u64) -> Self {
        Engine { sink, tasks: Vec::new(), mirrors: HashMap::new(), rng: Rng(seed | 1) }
    }

    pub fn sink(&self) -> &Arc<TrackedSink> {
        &self.sink
    }

    pub fn is_running(&self, key: G13Key) -> bool {
        self.tasks.iter().any(|t| t.src == key) || self.mirrors.contains_key(&key)
    }

    pub fn press(&mut self, key: G13Key, m: &Mapping, now: Instant) {
        if self.is_running(key) {
            return; // still busy with the previous press
        }
        match &m.trigger {
            Trigger::Once { stop_on_release } => {
                if let Some((downs, ups)) = mirror_outputs(&m.action) {
                    for d in &downs {
                        self.sink.emit(d);
                    }
                    self.mirrors.insert(key, ups);
                } else {
                    let steps = expand(&m.action, key, None);
                    self.spawn(key, steps, Some(1), 0, *stop_on_release, &m.jitter, now);
                }
            }
            Trigger::Repeat { count, press_ms, gap_ms, stop_on_release } => {
                let steps = expand(&m.action, key, Some(*press_ms));
                self.spawn(key, steps, Some((*count).max(1)), *gap_ms, *stop_on_release, &m.jitter, now);
            }
            Trigger::WhileHeld { press_ms, gap_ms } => {
                let steps = expand(&m.action, key, Some(*press_ms));
                self.spawn(key, steps, None, *gap_ms, true, &m.jitter, now);
            }
        }
        self.tick(now);
    }

    pub fn release(&mut self, key: G13Key, now: Instant) {
        if let Some(ups) = self.mirrors.remove(&key) {
            for u in &ups {
                self.sink.emit(u);
            }
        }
        let mut i = 0;
        while i < self.tasks.len() {
            if self.tasks[i].src == key && self.tasks[i].cancel_on_release {
                let t = self.tasks.remove(i);
                self.undo(&t);
            } else {
                i += 1;
            }
        }
        self.tick(now);
    }

    /// Stop everything and release all held output.
    pub fn cancel_all(&mut self) {
        for (_, ups) in self.mirrors.drain() {
            for u in &ups {
                self.sink.emit(u);
            }
        }
        for t in std::mem::take(&mut self.tasks) {
            self.undo(&t);
        }
        self.sink.release_all();
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.tasks.iter().map(|t| t.next).min()
    }

    /// Run every step that is due at `now`.
    pub fn tick(&mut self, now: Instant) {
        let mut i = 0;
        while i < self.tasks.len() {
            let mut finished = false;
            {
                let t = &mut self.tasks[i];
                let mut guard = 0;
                while t.next <= now && !finished {
                    guard += 1;
                    if guard > 10_000 {
                        break; // zero-delay infinite loop protection
                    }
                    if t.steps.is_empty() {
                        finished = true;
                        break;
                    }
                    let step = t.steps[t.idx].clone();
                    if step.out.release_for().is_some() {
                        t.downs.push(step.out.clone());
                    } else {
                        t.downs.retain(|d| !step.out.releases(d));
                    }
                    if step.out != Output::Nop {
                        self.sink.emit(&step.out);
                    }
                    let mut delay = jittered(&mut self.rng, &t.jitter, step.delay_ms);
                    t.idx += 1;
                    if t.idx >= t.steps.len() {
                        t.idx = 0;
                        match t.reps_left {
                            Some(1) => finished = true,
                            Some(n) => {
                                t.reps_left = Some(n - 1);
                                delay += jittered(&mut self.rng, &t.jitter, t.gap_ms);
                            }
                            None => delay += jittered(&mut self.rng, &t.jitter, t.gap_ms),
                        }
                    }
                    t.next += Duration::from_millis(delay as u64);
                    if t.idx == 0 && !finished {
                        // A repeat cycle never runs shorter than MIN_CYCLE_MS, even
                        // with zero delays or negative jitter, so output can't flood.
                        let earliest = t.cycle_start + Duration::from_millis(MIN_CYCLE_MS as u64);
                        if t.next < earliest {
                            t.next = earliest;
                        }
                        t.cycle_start = t.next;
                    }
                }
            }
            if finished {
                self.tasks.remove(i);
            } else {
                i += 1;
            }
        }
    }

    fn spawn(&mut self, src: G13Key, steps: Vec<Step>, reps: Option<u32>, gap_ms: u32,
             cancel_on_release: bool, jitter: &Jitter, now: Instant) {
        if steps.is_empty() {
            return;
        }
        self.tasks.push(Task {
            src, steps, idx: 0, reps_left: reps, gap_ms, next: now, cycle_start: now,
            cancel_on_release, jitter: jitter.clone(), downs: Vec::new(),
        });
    }

    fn undo(&self, t: &Task) {
        for d in t.downs.iter().rev() {
            if let Some(up) = d.release_for() {
                self.sink.emit(&up);
            }
        }
    }
}

fn jittered(rng: &mut Rng, j: &Jitter, base: u32) -> u32 {
    if !j.enabled || base == 0 {
        return base;
    }
    (base as i64 + rng.range(j.min_ms, j.max_ms) as i64).max(0) as u32
}

fn key_vks(keys: &[String]) -> Vec<u16> {
    keys.iter().filter_map(|k| vk_from_name(k)).collect()
}

/// Mappings that are "held": keys/combos, gamepad inputs and mouse button clicks. Returns
/// the outputs for press and for release.
fn mirror_outputs(action: &Action) -> Option<(Vec<Output>, Vec<Output>)> {
    match action {
        Action::Keys { keys } => {
            let vks = key_vks(keys);
            let downs: Vec<Output> = vks.iter().map(|v| Output::KeyDown(*v)).collect();
            let ups = vks.iter().rev().map(|v| Output::KeyUp(*v)).collect();
            Some((downs, ups))
        }
        Action::Gamepad { inputs } => {
            Some((inputs.iter().map(|i| Output::PadDown(*i)).collect(), inputs.iter().rev().map(|i| Output::PadUp(*i)).collect()))
        }
        Action::Mouse(MouseAction { move_to, button: Some(b), op: ButtonOp::Click, .. }) => {
            let mut downs = Vec::new();
            if let Some(p) = move_to {
                downs.push(Output::MouseMove(p.clone()));
            }
            downs.push(Output::MouseDown(*b));
            Some((downs, vec![Output::MouseUp(*b)]))
        }
        _ => None,
    }
}

fn char_steps(text: &str, press_ms: u32, gap_ms: u32) -> Vec<Step> {
    let mut steps = Vec::new();
    for c in text.chars() {
        let (down, up) = match c {
            '\r' => continue,
            '\n' => (Output::KeyDown(0x0D), Output::KeyUp(0x0D)),
            '\t' => (Output::KeyDown(0x09), Output::KeyUp(0x09)),
            c => (Output::CharDown(c), Output::CharUp(c)),
        };
        steps.push(Step { out: down, delay_ms: press_ms });
        steps.push(Step { out: up, delay_ms: gap_ms });
    }
    if let Some(last) = steps.last_mut() {
        last.delay_ms = 0;
    }
    steps
}

/// The step sequence for one run of an action. `hold` overrides how long
/// keys/buttons are held (used by repeat triggers).
fn expand(action: &Action, src: G13Key, hold: Option<u32>) -> Vec<Step> {
    let hold_ms = hold.unwrap_or(TAP_MS);
    let s = |out, delay_ms| Step { out, delay_ms };
    match action {
        Action::Keys { keys } => {
            let vks = key_vks(keys);
            let mut steps: Vec<Step> = vks.iter().map(|v| s(Output::KeyDown(*v), 0)).collect();
            if let Some(last) = steps.last_mut() {
                last.delay_ms = hold_ms;
            }
            steps.extend(vks.iter().rev().map(|v| s(Output::KeyUp(*v), 0)));
            steps
        }
        Action::Gamepad { inputs } => {
            let mut steps: Vec<Step> = inputs.iter().map(|i| s(Output::PadDown(*i), 0)).collect();
            if let Some(last) = steps.last_mut() {
                last.delay_ms = hold_ms;
            }
            steps.extend(inputs.iter().rev().map(|i| s(Output::PadUp(*i), 0)));
            steps
        }
        Action::Text { text, press_ms, gap_ms } => char_steps(text, *press_ms, *gap_ms),
        Action::Mouse(m) => {
            let mut steps = Vec::new();
            if let Some(p) = &m.move_to {
                steps.push(s(Output::MouseMove(p.clone()), 0));
            }
            if let Some(b) = m.button {
                match m.op {
                    ButtonOp::Click => {
                        steps.push(s(Output::MouseDown(b), hold.unwrap_or(m.press_ms)));
                        steps.push(s(Output::MouseUp(b), 0));
                    }
                    ButtonOp::Down => steps.push(s(Output::MouseDown(b), 0)),
                    ButtonOp::Up => steps.push(s(Output::MouseUp(b), 0)),
                }
            }
            steps
        }
        Action::Media { command } => {
            vec![s(Output::KeyDown(command.vk()), hold_ms), s(Output::KeyUp(command.vk()), 0)]
        }
        Action::Launch { path, args } => {
            vec![s(Output::Launch { path: path.clone(), args: args.clone() }, 0)]
        }
        Action::Script { function } => {
            vec![s(Output::Script { function: function.clone(), key: src }, 0)]
        }
        Action::Macro { steps } => {
            let mut out = Vec::new();
            for st in steps {
                let d = st.delay_ms;
                match &st.op {
                    StepOp::KeyDown { key } => {
                        if let Some(vk) = vk_from_name(key) {
                            out.push(s(Output::KeyDown(vk), d));
                        }
                    }
                    StepOp::KeyUp { key } => {
                        if let Some(vk) = vk_from_name(key) {
                            out.push(s(Output::KeyUp(vk), d));
                        }
                    }
                    StepOp::KeyTap { key } => {
                        if let Some(vk) = vk_from_name(key) {
                            out.push(s(Output::KeyDown(vk), TAP_MS));
                            out.push(s(Output::KeyUp(vk), d));
                        }
                    }
                    StepOp::Text { text } => {
                        let mut cs = char_steps(text, 0, 0);
                        if let Some(last) = cs.last_mut() {
                            last.delay_ms = d;
                        }
                        out.extend(cs);
                    }
                    StepOp::MouseMove { pos } => out.push(s(Output::MouseMove(pos.clone()), d)),
                    StepOp::MouseDown { button } => out.push(s(Output::MouseDown(*button), d)),
                    StepOp::MouseUp { button } => out.push(s(Output::MouseUp(*button), d)),
                    StepOp::MouseClick { button } => {
                        out.push(s(Output::MouseDown(*button), TAP_MS));
                        out.push(s(Output::MouseUp(*button), d));
                    }
                    StepOp::Wheel { clicks } => out.push(s(Output::Wheel(*clicks), d)),
                    StepOp::Media { command } => {
                        out.push(s(Output::KeyDown(command.vk()), TAP_MS));
                        out.push(s(Output::KeyUp(command.vk()), d));
                    }
                    StepOp::Launch { path, args } => {
                        out.push(s(Output::Launch { path: path.clone(), args: args.clone() }, d))
                    }
                    StepOp::Wait => out.push(s(Output::Nop, d)),
                }
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn setup() -> (Arc<Rec>, Engine, Instant) {
        let rec = Arc::new(Rec::default());
        let sink = Arc::new(TrackedSink::new(rec.clone()));
        (rec, Engine::new(sink, 42), Instant::now())
    }
    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }
    fn keys(k: &[&str]) -> Action {
        Action::Keys { keys: k.iter().map(|s| s.to_string()).collect() }
    }
    use Output::*;

    #[test]
    fn once_combo_is_held_while_key_held() {
        let (rec, mut e, t0) = setup();
        let m = Mapping { action: keys(&["Ctrl", "C"]), ..Default::default() };
        e.press(G13Key::G1, &m, t0);
        assert_eq!(rec.take(), vec![KeyDown(0x11), KeyDown(0x43)]);
        e.tick(ms(t0, 5000));
        assert!(rec.take().is_empty());
        e.release(G13Key::G1, ms(t0, 5000));
        assert_eq!(rec.take(), vec![KeyUp(0x43), KeyUp(0x11)]);
    }

    #[test]
    fn repeat_three_times_even_after_quick_release() {
        let (rec, mut e, t0) = setup();
        let m = Mapping {
            action: keys(&["A"]),
            trigger: Trigger::Repeat { count: 3, press_ms: 100, gap_ms: 200, stop_on_release: false },
            ..Default::default()
        };
        e.press(G13Key::G2, &m, t0);
        e.release(G13Key::G2, ms(t0, 10));
        let mut log = Vec::new();
        for t in (0..=1000).step_by(10) {
            e.tick(ms(t0, t));
            for o in rec.take() {
                log.push((t, o));
            }
        }
        // down at 0, up at 100, down at 300, up at 400, down at 600, up at 700
        let times: Vec<u64> = log.iter().map(|(t, _)| *t).collect();
        assert_eq!(times, vec![0, 100, 300, 400, 600, 700]);
        assert_eq!(log.iter().filter(|(_, o)| *o == KeyDown(0x41)).count(), 3);
        assert!(e.next_deadline().is_none());
    }

    #[test]
    fn repeat_stops_on_release_when_asked_and_releases_key() {
        let (rec, mut e, t0) = setup();
        let m = Mapping {
            action: keys(&["A"]),
            trigger: Trigger::Repeat { count: 10, press_ms: 100, gap_ms: 100, stop_on_release: true },
            ..Default::default()
        };
        e.press(G13Key::G2, &m, t0);
        assert_eq!(rec.take(), vec![KeyDown(0x41)]);
        e.release(G13Key::G2, ms(t0, 50)); // mid-hold
        assert_eq!(rec.take(), vec![KeyUp(0x41)]);
        e.tick(ms(t0, 5000));
        assert!(rec.take().is_empty());
    }

    #[test]
    fn while_held_repeats_until_release() {
        let (rec, mut e, t0) = setup();
        let m = Mapping {
            action: keys(&["Space"]),
            trigger: Trigger::WhileHeld { press_ms: 50, gap_ms: 50 },
            ..Default::default()
        };
        e.press(G13Key::G3, &m, t0);
        for t in (0..=450).step_by(10) {
            e.tick(ms(t0, t));
        }
        e.release(G13Key::G3, ms(t0, 460));
        let out = rec.take();
        let downs = out.iter().filter(|o| **o == KeyDown(0x20)).count();
        let ups = out.iter().filter(|o| **o == KeyUp(0x20)).count();
        assert_eq!(downs, 5); // at 0, 100, 200, 300, 400
        assert_eq!(downs, ups);
        e.tick(ms(t0, 2000));
        assert!(rec.take().is_empty());
    }

    #[test]
    fn text_uses_press_and_gap_timing() {
        let (rec, mut e, t0) = setup();
        let m = Mapping {
            action: Action::Text { text: "añ\n".into(), press_ms: 10, gap_ms: 30 },
            ..Default::default()
        };
        e.press(G13Key::G4, &m, t0);
        assert_eq!(rec.take(), vec![CharDown('a')]);
        e.tick(ms(t0, 10));
        assert_eq!(rec.take(), vec![CharUp('a')]);
        e.tick(ms(t0, 40));
        assert_eq!(rec.take(), vec![CharDown('ñ')]);
        e.tick(ms(t0, 1000));
        assert_eq!(rec.take(), vec![CharUp('ñ'), KeyDown(0x0D), KeyUp(0x0D)]);
    }

    #[test]
    fn jitter_stays_in_range_and_never_negative() {
        let mut rng = Rng(7);
        let j = Jitter { enabled: true, min_ms: -50, max_ms: 50 };
        for _ in 0..2000 {
            let d = jittered(&mut rng, &j, 100);
            assert!((50..=150).contains(&d));
            assert!(jittered(&mut rng, &j, 10) <= 60);
        }
        assert_eq!(jittered(&mut rng, &j, 0), 0);
    }

    #[test]
    fn cancel_all_releases_everything() {
        let (rec, mut e, t0) = setup();
        e.press(G13Key::G1, &Mapping { action: keys(&["Shift"]), ..Default::default() }, t0);
        let macro_m = Mapping {
            action: Action::Macro { steps: vec![
                MacroStep { op: StepOp::KeyDown { key: "W".into() }, delay_ms: 1000 },
                MacroStep { op: StepOp::KeyUp { key: "W".into() }, delay_ms: 0 },
            ]},
            ..Default::default()
        };
        e.press(G13Key::G2, &macro_m, t0);
        rec.take();
        e.cancel_all();
        let out = rec.take();
        assert!(out.contains(&KeyUp(0x10)) && out.contains(&KeyUp(0x57)));
        assert_eq!(e.sink().held_count(), 0);
    }

    #[test]
    fn gamepad_inputs_are_held_repeated_and_released() {
        let (rec, mut e, t0) = setup();
        let action = Action::Gamepad { inputs: vec![PadInput::LeftStickUp, PadInput::LeftStickPress] };
        let held = Mapping { action: action.clone(), ..Default::default() };
        e.press(G13Key::G4, &held, t0);
        assert_eq!(rec.take(), vec![PadDown(PadInput::LeftStickUp), PadDown(PadInput::LeftStickPress)]);
        e.release(G13Key::G4, ms(t0, 500));
        assert_eq!(rec.take(), vec![PadUp(PadInput::LeftStickPress), PadUp(PadInput::LeftStickUp)]);

        let turbo = Mapping { action, trigger: Trigger::WhileHeld { press_ms: 50, gap_ms: 50 }, ..Default::default() };
        e.press(G13Key::G4, &turbo, t0);
        e.tick(ms(t0, 100));
        assert_eq!(rec.take().len(), 6); // down, up, down again
        e.cancel_all();
        assert_eq!(rec.take().len(), 2);
        assert_eq!(e.sink().held_count(), 0);
    }

    #[test]
    fn zero_length_repeat_is_throttled() {
        let (rec, mut e, t0) = setup();
        let m = Mapping {
            action: Action::Launch { path: "x.exe".into(), args: String::new() },
            trigger: Trigger::WhileHeld { press_ms: 0, gap_ms: 0 },
            ..Default::default()
        };
        e.press(G13Key::G1, &m, t0);
        for t in 0..=100 {
            e.tick(ms(t0, t));
        }
        let n = rec.take().len();
        assert!(n <= 11, "{n} launches in 100 ms");
        assert!(e.next_deadline().unwrap() > ms(t0, 100));
    }

    #[test]
    fn mouse_click_once_is_held() {
        let (rec, mut e, t0) = setup();
        let m = Mapping {
            action: Action::Mouse(MouseAction {
                move_to: Some(MousePos { x: 50.0, y: 50.0, unit: PosUnit::Percent }),
                button: Some(MouseButton::Right), op: ButtonOp::Click, press_ms: 30,
            }),
            ..Default::default()
        };
        e.press(G13Key::G5, &m, t0);
        assert_eq!(rec.take().len(), 2);
        e.release(G13Key::G5, ms(t0, 300));
        assert_eq!(rec.take(), vec![MouseUp(MouseButton::Right)]);
    }
}
