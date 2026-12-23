//! Per-profile scripting with Rhai (https://rhai.rs).
//!
//! Scripts run on their own thread so `sleep()` and hold-loops never block
//! the engine. A script can define:
//!   fn on_key_down(key) { ... }   // every G13 key press ("G5", "THUMB_LEFT", ...)
//!   fn on_key_up(key) { ... }
//! and any functions that mappings call by name.

use crate::engine::{Output, TrackedSink};
use crate::keycodes::vk_from_name;
use crate::keys::G13Key;
use crate::model::{MediaCommand, MouseButton, MousePos, PosUnit};
use crossbeam_channel::{unbounded, Receiver, Sender};
use rhai::{Dynamic, Engine, EvalAltResult, Scope, AST};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// State the script can read, kept up to date by the runtime.
#[derive(Default)]
pub struct SharedState {
    pub pressed: Mutex<HashSet<G13Key>>,
    pub bank: AtomicUsize,
}

/// What the script reports back (for the activity log).
#[derive(Clone, Debug)]
pub enum ScriptEvent {
    Log(String),
    Error(String),
}

enum Job {
    Call { function: String, key: G13Key },
    Hook { down: bool, key: G13Key },
}

pub struct ScriptHost {
    tx: Option<Sender<Job>>,
    abort: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    has_down: bool,
    has_up: bool,
    functions: Vec<String>,
}

const API_HELP: &str = "\
HOOKS (optional)
  fn on_key_down(key) { }
  fn on_key_up(key) { }
  key: \"G1\"..\"G22\" \"L1\"..\"L4\" \"BD\" \"MR\"
       \"THUMB_LEFT\" \"THUMB_DOWN\" \"STICK_PRESS\"
       \"STICK_UP\" \"STICK_DOWN\"
       \"STICK_LEFT\" \"STICK_RIGHT\"
       \"STICK_UP_LEFT\" \"STICK_UP_RIGHT\"
       \"STICK_DOWN_LEFT\" \"STICK_DOWN_RIGHT\"

KEYS
  tap(\"A\")   down(\"Ctrl\")   up(\"Ctrl\")
  combo(\"Ctrl+Shift+S\")
  type_text(\"hello\")

MOUSE
  move_to(x, y)        pixels
  move_pct(50, 50)     % of main display
  click(\"Left\")   wheel(-3)
  mouse_down(\"Right\")   mouse_up(\"Right\")

OTHER
  media(\"play\")   next prev stop volup voldown mute
  run(\"C:\\\\Games\\\\app.exe\")
  run(\"app.exe\", \"--args\")
  sleep(100)   is_down(\"G5\")   bank()   random(1, 6)
  log(\"text\")   set_var(\"n\", 1)   get_var(\"n\")";

/// The API reference with example programs for this system.
pub fn api_help() -> String {
    if cfg!(target_os = "macos") {
        API_HELP.replace("C:\\\\Games\\\\app.exe", "/Applications/Notes.app").replace("app.exe", "Notes")
    } else {
        API_HELP.to_string()
    }
}

/// Check a script for syntax errors without running it.
pub fn check(script: &str) -> Result<Vec<String>, String> {
    let engine = Engine::new();
    let ast = engine.compile(script).map_err(|e| e.to_string())?;
    Ok(ast.iter_functions().map(|f| f.name.to_string()).collect())
}

impl ScriptHost {
    /// An inactive host (no script).
    pub fn none() -> Self {
        ScriptHost { tx: None, abort: Arc::new(AtomicBool::new(false)), handle: None,
                     has_down: false, has_up: false, functions: Vec::new() }
    }

    pub fn start(
        script: &str,
        sink: Arc<TrackedSink>,
        state: Arc<SharedState>,
        events: Sender<ScriptEvent>,
    ) -> Result<Self, String> {
        if script.trim().is_empty() {
            return Ok(Self::none());
        }
        let abort = Arc::new(AtomicBool::new(false));
        let engine = build_engine(sink, state, events.clone(), abort.clone());
        let ast = engine.compile(script).map_err(|e| format!("Script error: {e}"))?;
        let functions: Vec<String> = ast.iter_functions().map(|f| f.name.to_string()).collect();
        let has_down = functions.iter().any(|f| f == "on_key_down");
        let has_up = functions.iter().any(|f| f == "on_key_up");
        let (tx, rx) = unbounded();
        let abort2 = abort.clone();
        let handle = std::thread::Builder::new()
            .name("g13-script".into())
            .spawn(move || script_thread(engine, ast, rx, events, abort2))
            .map_err(|e| e.to_string())?;
        Ok(ScriptHost { tx: Some(tx), abort, handle: Some(handle), has_down, has_up, functions })
    }

    pub fn functions(&self) -> &[String] {
        &self.functions
    }

    pub fn call(&self, function: &str, key: G13Key) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Job::Call { function: function.to_string(), key });
        }
    }

    pub fn key_hook(&self, key: G13Key, down: bool) {
        if (down && self.has_down) || (!down && self.has_up) {
            if let Some(tx) = &self.tx {
                let _ = tx.send(Job::Hook { down, key });
            }
        }
    }

    /// Stop any running script code and end the thread.
    pub fn stop(&mut self) {
        self.abort.store(true, Ordering::SeqCst);
        self.tx = None;
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for ScriptHost {
    fn drop(&mut self) {
        self.stop();
    }
}

fn script_thread(engine: Engine, ast: AST, rx: Receiver<Job>, events: Sender<ScriptEvent>,
                 abort: Arc<AtomicBool>) {
    let mut scope = Scope::new();
    // Run top-level statements once (e.g. initial set_var calls).
    if let Err(e) = engine.run_ast_with_scope(&mut scope, &ast) {
        let _ = events.send(ScriptEvent::Error(format!("Script: {e}")));
    }
    for job in rx {
        if abort.load(Ordering::SeqCst) {
            break;
        }
        let (name, key) = match &job {
            Job::Call { function, key } => (function.as_str(), *key),
            Job::Hook { down: true, key } => ("on_key_down", *key),
            Job::Hook { down: false, key } => ("on_key_up", *key),
        };
        let arg = key.script_name().to_string();
        // Functions may take the key name as their one parameter, or nothing.
        let takes_key = ast.iter_functions().any(|f| f.name == name && f.params.len() == 1);
        let r: Result<Dynamic, Box<EvalAltResult>> = if takes_key {
            engine.call_fn(&mut scope, &ast, name, (arg,))
        } else {
            engine.call_fn(&mut scope, &ast, name, ())
        };
        if let Err(e) = r {
            if !abort.load(Ordering::SeqCst) {
                let _ = events.send(ScriptEvent::Error(format!("{name}(): {e}")));
            }
        }
    }
}

fn err(msg: String) -> Box<EvalAltResult> {
    msg.into()
}

fn vk(name: &str) -> Result<u16, Box<EvalAltResult>> {
    vk_from_name(name).ok_or_else(|| err(format!("unknown key \"{name}\"")))
}

fn button(name: &str) -> Result<MouseButton, Box<EvalAltResult>> {
    MouseButton::from_name(name).ok_or_else(|| err(format!("unknown mouse button \"{name}\"")))
}

fn build_engine(sink: Arc<TrackedSink>, state: Arc<SharedState>, events: Sender<ScriptEvent>,
                abort: Arc<AtomicBool>) -> Engine {
    let mut e = Engine::new();
    e.set_max_expr_depths(64, 64);
    let ab = abort.clone();
    e.on_progress(move |_| if ab.load(Ordering::Relaxed) { Some(Dynamic::UNIT) } else { None });
    let ev = events.clone();
    e.on_print(move |s| {
        let _ = ev.send(ScriptEvent::Log(s.to_string()));
    });

    let s = sink.clone();
    e.register_fn("tap", move |k: &str| -> Result<(), Box<EvalAltResult>> {
        let v = vk(k)?;
        s.emit(&Output::KeyDown(v));
        std::thread::sleep(Duration::from_millis(20));
        s.emit(&Output::KeyUp(v));
        Ok(())
    });
    let s = sink.clone();
    e.register_fn("down", move |k: &str| -> Result<(), Box<EvalAltResult>> {
        s.emit(&Output::KeyDown(vk(k)?));
        Ok(())
    });
    let s = sink.clone();
    e.register_fn("up", move |k: &str| -> Result<(), Box<EvalAltResult>> {
        s.emit(&Output::KeyUp(vk(k)?));
        Ok(())
    });
    let s = sink.clone();
    e.register_fn("combo", move |k: &str| -> Result<(), Box<EvalAltResult>> {
        let vks = k.split('+').map(|p| vk(p.trim())).collect::<Result<Vec<_>, _>>()?;
        for v in &vks {
            s.emit(&Output::KeyDown(*v));
        }
        std::thread::sleep(Duration::from_millis(20));
        for v in vks.iter().rev() {
            s.emit(&Output::KeyUp(*v));
        }
        Ok(())
    });
    let s = sink.clone();
    e.register_fn("type_text", move |t: &str| {
        for c in t.chars() {
            match c {
                '\r' => {}
                '\n' => { s.emit(&Output::KeyDown(0x0D)); s.emit(&Output::KeyUp(0x0D)); }
                '\t' => { s.emit(&Output::KeyDown(0x09)); s.emit(&Output::KeyUp(0x09)); }
                c => { s.emit(&Output::CharDown(c)); s.emit(&Output::CharUp(c)); }
            }
        }
    });
    let s = sink.clone();
    e.register_fn("move_to", move |x: i64, y: i64| {
        s.emit(&Output::MouseMove(MousePos { x: x as f32, y: y as f32, unit: PosUnit::Pixels }));
    });
    let s = sink.clone();
    e.register_fn("move_pct", move |x: f64, y: f64| {
        s.emit(&Output::MouseMove(MousePos { x: x as f32, y: y as f32, unit: PosUnit::Percent }));
    });
    let s = sink.clone();
    e.register_fn("move_pct", move |x: i64, y: i64| {
        s.emit(&Output::MouseMove(MousePos { x: x as f32, y: y as f32, unit: PosUnit::Percent }));
    });
    let s = sink.clone();
    e.register_fn("click", move |b: &str| -> Result<(), Box<EvalAltResult>> {
        let b = button(b)?;
        s.emit(&Output::MouseDown(b));
        std::thread::sleep(Duration::from_millis(20));
        s.emit(&Output::MouseUp(b));
        Ok(())
    });
    let s = sink.clone();
    e.register_fn("mouse_down", move |b: &str| -> Result<(), Box<EvalAltResult>> {
        s.emit(&Output::MouseDown(button(b)?));
        Ok(())
    });
    let s = sink.clone();
    e.register_fn("mouse_up", move |b: &str| -> Result<(), Box<EvalAltResult>> {
        s.emit(&Output::MouseUp(button(b)?));
        Ok(())
    });
    let s = sink.clone();
    e.register_fn("wheel", move |n: i64| s.emit(&Output::Wheel(n as i32)));
    let s = sink.clone();
    e.register_fn("media", move |name: &str| -> Result<(), Box<EvalAltResult>> {
        let c = MediaCommand::from_name(name).ok_or_else(|| err(format!("unknown media command \"{name}\"")))?;
        s.emit(&Output::KeyDown(c.vk()));
        s.emit(&Output::KeyUp(c.vk()));
        Ok(())
    });
    let s = sink.clone();
    e.register_fn("run", move |p: &str| s.emit(&Output::Launch { path: p.into(), args: String::new() }));
    let s = sink.clone();
    e.register_fn("run", move |p: &str, a: &str| s.emit(&Output::Launch { path: p.into(), args: a.into() }));

    let ab = abort.clone();
    e.register_fn("sleep", move |ms: i64| {
        let mut left = ms.max(0) as u64;
        while left > 0 && !ab.load(Ordering::Relaxed) {
            let step = left.min(20);
            std::thread::sleep(Duration::from_millis(step));
            left -= step;
        }
    });
    let st = state.clone();
    e.register_fn("is_down", move |k: &str| -> bool {
        G13Key::from_script_name(k).is_some_and(|k| st.pressed.lock().unwrap().contains(&k))
    });
    let st = state.clone();
    e.register_fn("bank", move || (st.bank.load(Ordering::Relaxed) + 1) as i64);
    let seed = Mutex::new(0x9E37_79B9_7F4A_7C15u64 ^ std::process::id() as u64);
    e.register_fn("random", move |lo: i64, hi: i64| -> i64 {
        let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        let mut x = seed.lock().unwrap();
        *x ^= *x << 13;
        *x ^= *x >> 7;
        *x ^= *x << 17;
        lo + (*x % ((hi - lo + 1) as u64)) as i64
    });
    let ev = events.clone();
    e.register_fn("log", move |m: Dynamic| {
        let _ = ev.send(ScriptEvent::Log(m.to_string()));
    });
    let vars: Arc<Mutex<HashMap<String, Dynamic>>> = Default::default();
    let v = vars.clone();
    e.register_fn("set_var", move |k: &str, val: Dynamic| {
        v.lock().unwrap().insert(k.to_string(), val);
    });
    let v = vars.clone();
    e.register_fn("get_var", move |k: &str| -> Dynamic {
        v.lock().unwrap().get(k).cloned().unwrap_or(Dynamic::UNIT)
    });
    e
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Sink;

    #[derive(Default)]
    struct Rec(Mutex<Vec<Output>>);
    impl Sink for Rec {
        fn emit(&self, out: &Output) -> Result<(), String> {
            self.0.lock().unwrap().push(out.clone());
            Ok(())
        }
    }

    #[test]
    fn hooks_and_functions_run() {
        let rec = Arc::new(Rec::default());
        let sink = Arc::new(TrackedSink::new(rec.clone()));
        let (tx, rx) = unbounded();
        let script = r#"
            set_var("n", 0);
            fn on_key_down(key) { if key == "G1" { down("Shift"); } }
            fn on_key_up(key) { if key == "G1" { up("Shift"); log("up"); } }
            fn greet(key) { type_text("hi"); set_var("n", get_var("n") + 1); log(get_var("n")); }
        "#;
        let mut host = ScriptHost::start(script, sink, Arc::default(), tx).unwrap();
        assert!(host.functions().contains(&"greet".to_string()));
        host.key_hook(G13Key::G1, true);
        host.call("greet", G13Key::G2);
        host.key_hook(G13Key::G1, false);
        let log = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let up = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        host.stop();
        assert!(matches!(up, ScriptEvent::Log(ref s) if s == "up"), "{up:?}");
        assert!(matches!(log, ScriptEvent::Log(ref s) if s == "1"), "{log:?}");
        let out = rec.0.lock().unwrap().clone();
        assert_eq!(out, vec![
            Output::KeyDown(0x10),
            Output::CharDown('h'), Output::CharUp('h'), Output::CharDown('i'), Output::CharUp('i'),
            Output::KeyUp(0x10),
        ]);
    }

    #[test]
    fn syntax_errors_are_reported() {
        assert!(check("fn broken( {").is_err());
        assert_eq!(check("fn a(k) { tap(\"A\"); }").unwrap(), vec!["a".to_string()]);
    }

    #[test]
    fn endless_loop_can_be_stopped() {
        let rec = Arc::new(Rec::default());
        let sink = Arc::new(TrackedSink::new(rec));
        let (tx, _rx) = unbounded();
        let mut host = ScriptHost::start("fn spin(k) { loop { sleep(5); } }", sink, Arc::default(), tx).unwrap();
        host.call("spin", G13Key::G1);
        std::thread::sleep(Duration::from_millis(50));
        let t = std::time::Instant::now();
        host.stop();
        assert!(t.elapsed() < Duration::from_secs(2));
    }
}
