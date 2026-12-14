//! Which programs are running / in the foreground.

use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetCursorPos, GetForegroundWindow, GetWindow, GetWindowLongW,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, GWL_EXSTYLE,
    GW_OWNER, WS_EX_TOOLWINDOW,
};

fn process_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// File name of a process from the process list, for processes whose full path
/// can't be read (e.g. some protected or elevated ones).
fn process_name(pid: u32) -> Option<String> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return None;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        let mut found = None;
        while ok {
            if e.th32ProcessID == pid {
                let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                found = Some(String::from_utf16_lossy(&e.szExeFile[..end]));
                break;
            }
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
        found
    }
}

fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

/// The program a window belongs to. Store apps run inside ApplicationFrameHost.exe;
/// for those, the real program owns a child window.
fn window_exe(hwnd: HWND) -> Option<String> {
    let pid = window_pid(hwnd);
    let path = process_path(pid).or_else(|| process_name(pid))?;
    if !path.to_lowercase().ends_with("applicationframehost.exe") {
        return Some(path);
    }
    unsafe extern "system" fn child(h: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        let st = unsafe { &mut *(lparam as *mut (u32, u32)) };
        let pid = window_pid(h);
        if pid != st.0 {
            st.1 = pid;
            return 0;
        }
        1
    }
    let mut st = (pid, 0u32);
    unsafe { EnumChildWindows(hwnd, Some(child), &mut st as *mut _ as LPARAM) };
    (st.1 != 0).then(|| process_path(st.1).or_else(|| process_name(st.1))).flatten()
}

/// Full path of the program owning the foreground window.
pub fn foreground_exe() -> Option<String> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    window_exe(hwnd)
}

/// Executable paths of running processes (file name only where the full path
/// isn't readable, e.g. system processes).
pub fn running_exes() -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..end]);
            out.push(process_path(e.th32ProcessID).unwrap_or(name));
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    out
}

/// Visible top-level windows as (title, exe path), for picking an app.
pub fn windowed_apps() -> Vec<(String, String)> {
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        unsafe {
            let out = &mut *(lparam as *mut Vec<(String, String)>);
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            // Skip tool windows, owned pop-ups and windows Windows keeps hidden
            // ("cloaked": suspended Store apps, other virtual desktops' leftovers).
            if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 || !GetWindow(hwnd, GW_OWNER).is_null() {
                return 1;
            }
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut _, 4);
            if cloaked != 0 {
                return 1;
            }
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return 1;
            }
            let mut buf = vec![0u16; len as usize + 1];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
            if let Some(path) = window_exe(hwnd) {
                out.push((title, path));
            }
            1
        }
    }
    let mut out: Vec<(String, String)> = Vec::new();
    unsafe {
        EnumWindows(Some(cb), &mut out as *mut _ as LPARAM);
    }
    let me = std::env::current_exe().ok().map(|p| p.to_string_lossy().to_lowercase());
    out.retain(|(t, p)| !t.trim().is_empty() && Some(p.to_lowercase()) != me && t != "Program Manager");
    out.sort_by_key(|(t, _)| t.to_lowercase());
    out
}

/// Claim the one-instance lock. Returns false if another copy already holds it, after
/// bringing that copy's window (titled `title`) to the front.
pub fn single_instance(title: &str) -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};
    let name: Vec<u16> = "Local\\G13Studio.SingleInstance".encode_utf16().chain([0]).collect();
    // The handle is never closed: the lock lasts as long as this process.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if handle.is_null() || unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
        return true;
    }
    struct Find {
        title: Vec<u16>,
        me: u32,
        found: HWND,
    }
    unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> windows_sys::core::BOOL {
        unsafe {
            let f = &mut *(lp as *mut Find);
            let mut buf = [0u16; 64];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid != f.me && buf[..n.max(0) as usize] == f.title[..] {
                f.found = hwnd;
                return 0;
            }
            1
        }
    }
    let mut f = Find { title: title.encode_utf16().collect(), me: unsafe { GetCurrentProcessId() }, found: std::ptr::null_mut() };
    unsafe {
        EnumWindows(Some(cb), &mut f as *mut _ as LPARAM);
        if !f.found.is_null() {
            if IsIconic(f.found) != 0 {
                ShowWindow(f.found, SW_RESTORE);
            }
            SetForegroundWindow(f.found);
        }
    }
    false
}

/// The character the current keyboard layout prints for a key (unshifted, upper
/// case), e.g. "Ç" for VK_OEM_2 on a Spanish layout. Dead keys give their accent.
pub fn layout_label(vk: u16) -> Option<String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VK_TO_CHAR};
    let v = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_CHAR) } & 0xFFFF;
    let c = char::from_u32(v).filter(|c| *c != '\0' && !c.is_control())?;
    Some(c.to_uppercase().collect())
}

/// The virtual-key code the current keyboard layout gives a physical key (scan code).
pub fn vk_for_scancode(sc: u16) -> Option<u16> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VSC_TO_VK};
    let vk = unsafe { MapVirtualKeyW(sc as u32, MAPVK_VSC_TO_VK) };
    (vk != 0).then_some(vk as u16)
}

/// Local wall-clock time as "HH:MM:SS".
pub fn local_time() -> String {
    let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond)
}

pub fn cursor_pos() -> Option<(i32, i32)> {
    let mut p = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut p) } != 0).then_some((p.x, p.y))
}

pub fn is_running(exe_name: &str) -> bool {
    running_exes().iter().any(|p| {
        p.rsplit(['\\', '/']).next().is_some_and(|n| n.eq_ignore_ascii_case(exe_name))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_running_processes() {
        let all = running_exes();
        assert!(all.len() > 5);
        let me = std::env::current_exe().unwrap();
        let name = me.file_name().unwrap().to_string_lossy().to_string();
        assert!(is_running(&name), "should see itself ({name})");
        assert!(cursor_pos().is_some());
    }
}
