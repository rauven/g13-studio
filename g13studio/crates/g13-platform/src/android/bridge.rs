//! Calls into Bridge.java, which does what only Java code can: USB, Shizuku and files.

use super::linux::Device;
use super::uinput;
use jni::objects::{Global, JByteArray, JClass, JString, JValue};
use jni::sys::{jint, jobject};
use jni::{jni_sig, jni_str, Env, EnvUnowned, JavaVM};
use std::os::fd::IntoRawFd;
use std::sync::OnceLock;

/// Native threads can't look up the app's classes by name, so Java hands its class over.
static BRIDGE: OnceLock<Global<JClass<'static>>> = OnceLock::new();

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_rauven_g13studio_Bridge_init<'l>(mut env: EnvUnowned<'l>, class: JClass<'l>) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let _ = BRIDGE.set(env.new_global_ref(class)?);
        Ok(())
    }).resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// Runs in Shizuku's process: the new device's file descriptor, or a negative error number.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_rauven_g13studio_OutputService_create(_env: *mut jni::sys::JNIEnv, _class: jobject, device: jint) -> jint {
    let Some(device) = Device::ALL.into_iter().find(|d| *d as i32 == device) else { return -libc::EINVAL };
    match uinput::create(device) {
        Ok(file) => file.into_raw_fd(),
        Err(e) => -e.raw_os_error().unwrap_or(libc::EIO),
    }
}

/// Call into Java. None if the app isn't running (tests) or Java threw.
fn java<T>(f: impl FnOnce(&mut Env, &JClass<'static>) -> jni::errors::Result<T>) -> Option<T> {
    let class = BRIDGE.get()?;
    JavaVM::singleton().ok()?.attach_current_thread(|env| f(env, class)).ok()
}

fn bytes(env: &mut Env, value: jni::objects::JObject) -> jni::errors::Result<Option<Vec<u8>>> {
    if value.is_null() {
        return Ok(None);
    }
    let array = env.cast_local::<JByteArray>(value)?;
    env.convert_byte_array(&array).map(Some)
}

fn string(env: &mut Env, value: jni::objects::JObject) -> jni::errors::Result<Option<String>> {
    if value.is_null() {
        return Ok(None);
    }
    env.cast_local::<JString>(value)?.try_to_string(env).map(Some)
}

/// Connect to a plugged-in G13. The first time, Android asks the user.
pub fn usb_open(vendor: u16, product: u16) -> bool {
    java(|env, c| env.call_static_method(c, jni_str!("usbOpen"), jni_sig!("(II)Z"),
        &[JValue::Int(vendor.into()), JValue::Int(product.into())])?.z()) == Some(true)
}

/// The next input report, empty if none came in time; None once disconnected.
pub fn usb_read(timeout_ms: i32) -> Option<Vec<u8>> {
    java(|env, c| {
        let r = env.call_static_method(c, jni_str!("usbRead"), jni_sig!("(I)[B"), &[JValue::Int(timeout_ms)])?.l()?;
        bytes(env, r)
    })?
}

/// Send an output report, or with `feature` a feature report.
pub fn usb_send(report: &[u8], feature: bool) -> bool {
    java(|env, c| {
        let data = env.byte_array_from_slice(report)?;
        env.call_static_method(c, jni_str!("usbSend"), jni_sig!("([BZ)Z"), &[JValue::Object(&data), JValue::Bool(feature)])?.z()
    }) == Some(true)
}

pub fn usb_get_feature(id: u8, length: usize) -> Option<Vec<u8>> {
    java(|env, c| {
        let r = env.call_static_method(c, jni_str!("usbGetFeature"), jni_sig!("(II)[B"),
            &[JValue::Int(id.into()), JValue::Int(length as i32)])?.l()?;
        bytes(env, r)
    })?
}

/// Whether Shizuku is running and has let us in.
pub fn output_ready() -> bool {
    java(|env, c| env.call_static_method(c, jni_str!("outputReady"), jni_sig!("()Z"), &[])?.z()) == Some(true)
}

/// Take the user to whatever step is missing before we can send keys.
pub fn ask_output() {
    java(|env, c| env.call_static_method(c, jni_str!("askOutput"), jni_sig!("()V"), &[])?.v());
}

/// The outer None: no app. The inner string: what went wrong.
fn outcome(error: Option<Option<String>>) -> Result<(), String> {
    match error {
        Some(None) => Ok(()),
        Some(Some(e)) => Err(e),
        None => Err("Android's side of the app isn't running".into()),
    }
}

/// Send input events, creating the device first if needed.
pub fn write(device: Device, events: &[u8]) -> Result<(), String> {
    outcome(java(|env, c| {
        let data = env.byte_array_from_slice(events)?;
        let r = env.call_static_method(c, jni_str!("write"), jni_sig!("(I[B)Ljava/lang/String;"),
            &[JValue::Int(device as i32), JValue::Object(&data)])?.l()?;
        string(env, r)
    }))
}

/// Unplug a device, if it exists.
pub fn close(device: Device) {
    java(|env, c| env.call_static_method(c, jni_str!("close"), jni_sig!("(I)V"), &[JValue::Int(device as i32)])?.v());
}

/// Open apps as (name, package), the one in front first.
pub fn apps() -> Vec<(String, String)> {
    let list = java(|env, c| {
        let r = env.call_static_method(c, jni_str!("apps"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
        string(env, r)
    }).flatten().unwrap_or_default();
    list.lines().filter_map(|l| l.split_once('\t')).map(|(package, name)| (name.into(), package.into())).collect()
}

/// Open an app by package name, or a link.
pub fn launch(target: &str) -> Result<(), String> {
    outcome(java(|env, c| {
        let target = env.new_string(target)?;
        let r = env.call_static_method(c, jni_str!("launch"), jni_sig!("(Ljava/lang/String;)Ljava/lang/String;"),
            &[JValue::Object(&target)])?.l()?;
        string(env, r)
    }))
}

/// Show Android's file picker; the files arrive through [`take_file`].
pub fn pick_files() {
    java(|env, c| env.call_static_method(c, jni_str!("pickFiles"), jni_sig!("()V"), &[])?.v());
}

/// The next file the user picked: its name and content, or why it couldn't be read.
pub fn take_file() -> Option<(String, Result<Vec<u8>, String>)> {
    let (name, data) = java(|env, c| {
        let r = env.call_static_method(c, jni_str!("takeFileName"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
        let Some(name) = string(env, r)? else { return Ok(None) };
        let r = env.call_static_method(c, jni_str!("takeFileData"), jni_sig!("()[B"), &[])?.l()?;
        Ok(Some((name, bytes(env, r)?)))
    })??;
    Some((name, data.ok_or_else(|| "couldn't be read".into())))
}

/// Ask where to save a file, then save it.
pub fn save_file(name: &str, content: &[u8]) {
    java(|env, c| {
        let name = env.new_string(name)?;
        let data = env.byte_array_from_slice(content)?;
        env.call_static_method(c, jni_str!("saveFile"), jni_sig!("(Ljava/lang/String;[B)V"),
            &[JValue::Object(&name), JValue::Object(&data)])?.v()
    });
}
