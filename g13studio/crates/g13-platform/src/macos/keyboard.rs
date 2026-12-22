//! The current keyboard layout. The system's layout functions may only be called on
//! the main thread, but keys are sent from others, so the main thread keeps a copy here
//! and renews it when the user switches layout.

use super::keymap::KeyMap;
use objc2::MainThreadMarker;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{LazyLock, RwLock};

type CFRef = *const c_void;
type NotificationCallback = extern "C" fn(CFRef, *const c_void, CFRef, *const c_void, CFRef);

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: CFRef;
    static kTISNotifySelectedKeyboardInputSourceChanged: CFRef;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> CFRef;
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> CFRef;
    fn TISGetInputSourceProperty(source: CFRef, key: CFRef) -> CFRef;
    fn LMGetKbdType() -> u8;
    fn KBGetLayoutType(keyboard_type: i16) -> u32;
    fn UCKeyTranslate(layout: *const c_void, key: u16, action: u16, modifiers: u32, keyboard_type: u32,
                      options: u32, dead_key_state: *mut u32, max: usize, len: *mut usize, out: *mut u16) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataGetBytePtr(data: CFRef) -> *const u8;
    fn CFRelease(cf: CFRef);
    fn CFNotificationCenterGetDistributedCenter() -> CFRef;
    fn CFNotificationCenterAddObserver(center: CFRef, observer: *const c_void, callback: NotificationCallback,
                                       name: CFRef, object: *const c_void, suspension: isize);
}

struct Layout {
    map: KeyMap,
    /// What the current layout prints on each key, by Mac key code.
    labels: HashMap<u16, char>,
}

static LAYOUT: LazyLock<RwLock<Layout>> =
    LazyLock::new(|| RwLock::new(Layout { map: KeyMap::us(), labels: HashMap::new() }));

/// Characters each key types without modifiers. Takes ownership of `source`.
unsafe fn read_layout(source: CFRef, keyboard: u8) -> HashMap<u16, char> {
    const DISPLAY: u16 = 3;
    const NO_DEAD_KEYS: u32 = 1;
    let mut out = HashMap::new();
    if source.is_null() {
        return out;
    }
    unsafe {
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        if !data.is_null() {
            let layout = CFDataGetBytePtr(data) as *const c_void;
            for code in 0..0x33u16 {
                let (mut dead, mut len, mut buf) = (0u32, 0usize, [0u16; 4]);
                let err = UCKeyTranslate(layout, code, DISPLAY, 0, keyboard as u32, NO_DEAD_KEYS, &mut dead,
                                         buf.len(), &mut len, buf.as_mut_ptr());
                if err != 0 {
                    continue;
                }
                if let Some(Ok(c)) = char::decode_utf16(buf[..len.min(buf.len())].iter().copied()).next() {
                    if !c.is_control() && !c.is_whitespace() {
                        out.insert(code, c);
                    }
                }
            }
        }
        CFRelease(source);
    }
    out
}

fn refresh(_main: MainThreadMarker) {
    const ISO: u32 = u32::from_be_bytes(*b"ISO ");
    let layout = unsafe {
        let keyboard = LMGetKbdType();
        // Letters come from the layout that types Latin letters, so mappings also work
        // while e.g. a Greek or Russian layout is active.
        let latin = read_layout(TISCopyCurrentASCIICapableKeyboardLayoutInputSource(), keyboard);
        let labels = read_layout(TISCopyCurrentKeyboardLayoutInputSource(), keyboard);
        let iso = KBGetLayoutType(keyboard as i16) == ISO;
        Layout { map: KeyMap::new(iso, |code| latin.get(&code).copied()), labels }
    };
    *LAYOUT.write().unwrap() = layout;
}

/// Read the layout now and whenever it changes.
pub fn watch(main: MainThreadMarker) {
    extern "C" fn changed(_: CFRef, _: *const c_void, _: CFRef, _: *const c_void, _: CFRef) {
        if let Some(main) = MainThreadMarker::new() {
            refresh(main);
        }
    }
    const DELIVER_IMMEDIATELY: isize = 4; // also while another app is in front
    static OBSERVER: u8 = 0;
    refresh(main);
    unsafe {
        CFNotificationCenterAddObserver(CFNotificationCenterGetDistributedCenter(), &raw const OBSERVER as *const c_void,
            changed, kTISNotifySelectedKeyboardInputSourceChanged, std::ptr::null(), DELIVER_IMMEDIATELY);
    }
}

pub fn code(vk: u16) -> Option<u16> {
    LAYOUT.read().unwrap().map.code(vk)
}

pub fn vk_for_scancode(sc: u16) -> Option<u16> {
    LAYOUT.read().unwrap().map.vk_for_scancode(sc)
}

/// The character the current layout prints for a key, upper case.
pub fn layout_label(vk: u16) -> Option<String> {
    let l = LAYOUT.read().unwrap();
    let c = l.map.code(vk).and_then(|code| l.labels.get(&code))?;
    Some(c.to_uppercase().collect())
}
