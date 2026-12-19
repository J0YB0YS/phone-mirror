// Small Windows helpers: find a mirror window, read where it is, keep it on top, send it a shortcut key, end a process
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, MapVirtualKeyW, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow,
    SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
};

struct Find { pid: u32, hwnd: Option<HWND> }

unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
    let f = &mut *(l.0 as *mut Find);
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == f.pid && IsWindowVisible(h).as_bool() { f.hwnd = Some(h); return BOOL(0); }
    BOOL(1)
}

pub fn window_of(pid: u32) -> Option<HWND> {
    let mut f = Find { pid, hwnd: None };
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut f as *mut Find as isize)); }
    f.hwnd
}

pub fn client_rect(pid: u32) -> Option<(i32, i32, i32, i32)> {
    let h = window_of(pid)?;
    unsafe {
        if IsIconic(h).as_bool() { return None; }
        let mut r = RECT::default();
        GetClientRect(h, &mut r).ok()?;
        let mut p = POINT { x: 0, y: 0 };
        if !ClientToScreen(h, &mut p).as_bool() { return None; }
        let (w, hh) = (r.right - r.left, r.bottom - r.top);
        if w < 50 || hh < 50 { return None; }
        Some((p.x, p.y, w, hh))
    }
}

pub fn topmost(pid: u32, on: bool) {
    if let Some(h) = window_of(pid) {
        unsafe { let _ = SetWindowPos(h, if on { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
    }
}

fn key(vk: u8, up: bool) {
    // real scan codes, and the "extended" flag for arrow keys (without it Windows sends numpad keys)
    let ext = matches!(vk, 0x21..=0x28 | 0x2D | 0x2E);
    let mut f = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    if ext { f |= KEYEVENTF_EXTENDEDKEY; }
    unsafe {
        let sc = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u8;
        keybd_event(vk, sc, f, 0);
    }
}
fn front(h: HWND) { key(0xA4, false); key(0xA4, true); unsafe { let _ = SetForegroundWindow(h); } }

/// Alt (+Shift) + key, `count` times, sent to the mirror window (scrcpy's own shortcuts), then focus goes back
pub fn keys(pid: u32, vk: u8, shift: bool, count: u32) {
    let Some(h) = window_of(pid) else { return };
    let prev = unsafe { GetForegroundWindow() };
    front(h);
    std::thread::sleep(std::time::Duration::from_millis(120));
    key(0xA4, false);
    if shift { key(0xA0, false); }
    for _ in 0..count.min(80) { key(vk, false); std::thread::sleep(std::time::Duration::from_millis(15)); key(vk, true); std::thread::sleep(std::time::Duration::from_millis(15)); }
    if shift { key(0xA0, true); }
    key(0xA4, true);
    std::thread::sleep(std::time::Duration::from_millis(60));
    if !prev.0.is_null() && prev != h { front(prev); }
}

pub fn kill(pid: u32) {
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_TERMINATE, false, pid) { let _ = TerminateProcess(p, 1); let _ = windows::Win32::Foundation::CloseHandle(p); }
    }
}
