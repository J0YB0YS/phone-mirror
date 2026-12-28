// pm-iphone: receives an iPhone's screen (AirPlay "Screen Mirroring") and shows it in a window.
// Copyright (C) 2026 J0YB0YS. GPL-3.0-or-later. Uses UxPlay's protocol code and parts of SynqX (see ../README.md).
//
// Started by Phone Mirror. It talks over pipes, one line each:
//   out (JSON): ready, client, video, pin, volume, stall, disconnected, needhevc, closed, geom, stats, error
//   in:         ontop 0|1, fullscreen 0|1, borderless 0|1, audio 0|1, title TEXT, cfg SIZE FPS, stop, quit
#![windows_subsystem = "windows"]

mod gfx;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use airplay::{Bridge, Event, Link, Restarts};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThread, SetPriorityClass, SetThreadPriority, HIGH_PRIORITY_CLASS, THREAD_PRIORITY_HIGHEST};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_WAKE: u32 = WM_APP + 1;
const TIMER: usize = 1;

enum Msg { Ev(u32, Event), Line(String), Eof }

struct Shared { q: Mutex<VecDeque<Msg>>, posted: AtomicBool, hwnd: isize, audio: AtomicBool }
impl Shared {
    fn push(&self, m: Msg) {
        self.q.lock().unwrap_or_else(|e| e.into_inner()).push_back(m);
        // one wake-up is enough for everything that is waiting
        if !self.posted.swap(true, Ordering::SeqCst) {
            unsafe { let _ = PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_WAKE, WPARAM(0), LPARAM(0)); }
        }
    }
}

struct Opts {
    name: String, data: PathBuf, title: String, size: u32, fps: u32, audio: bool,
    x: Option<i32>, y: Option<i32>, w: i32, h: i32, ontop: bool, full: bool, borderless: bool,
    #[cfg(feature = "demo")] demo: Option<PathBuf>,
}

struct App {
    o: Opts,
    sh: Arc<Shared>,
    hwnd: HWND,
    gfx: Option<gfx::Gfx>,
    dec: Option<decoder::Decoder>,
    dec_failed: bool,
    rec: decoder::Recovery,
    player: audio::Player,
    bridge: Option<Bridge>,
    gen: u32,
    restarts: Restarts,
    restart_at: Option<Instant>,
    h265: bool,
    hevc_broken: bool,
    stream: (bool, u32, u32),
    video: (u32, u32),
    link: &'static str,
    connected: bool,
    shown: bool,
    full: bool,
    saved: RECT,
    pending_cfg: bool,
    // measuring
    frames: u32, bytes: u64, drops: u32, since: Instant, last_arrival: u64, max_gap: f32, late: f32, first_at: Option<Instant>,
}

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

// ---------- talking to Phone Mirror ----------
fn js(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), c if (c as u32) < 32 => o.push(' '), c => o.push(c) }
    }
    o.push('"');
    o
}
fn say(ev: &str, rest: &str) {
    let line = if rest.is_empty() { format!("{{\"ev\":\"{ev}\"}}\n") } else { format!("{{\"ev\":\"{ev}\",{rest}}}\n") };
    let mut o = std::io::stdout().lock();
    let _ = o.write_all(line.as_bytes());
    let _ = o.flush();
}
static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);
fn log(s: &str) {
    if let Ok(mut l) = LOG.lock() { if let Some(f) = l.as_mut() { let _ = writeln!(f, "[{:9.3}] {s}", qpc() as f64 / 1e9 % 100000.0); } }
}
fn qpc() -> u64 {
    let (mut c, mut f) = (0i64, 0i64);
    unsafe { let _ = QueryPerformanceCounter(&mut c); let _ = QueryPerformanceFrequency(&mut f); }
    let f = f.max(1);
    (c / f) as u64 * 1_000_000_000 + (c % f) as u64 * 1_000_000_000 / f as u64
}

/// Notes anything that holds the picture up
fn slow(what: &str, t: Instant) {
    let ms = t.elapsed().as_secs_f32() * 1000.0;
    if ms > 40.0 { log(&format!("slow: {what} took {ms:.0} ms")); }
}

// ---------- window helpers ----------
fn client_on_screen(h: HWND) -> Option<RECT> {
    unsafe {
        if IsIconic(h).as_bool() { return None; }
        let mut r = RECT::default();
        GetClientRect(h, &mut r).ok()?;
        let mut p = POINT::default();
        if !ClientToScreen(h, &mut p).as_bool() { return None; }
        Some(RECT { left: p.x, top: p.y, right: p.x + r.right, bottom: p.y + r.bottom })
    }
}
fn frame_of(h: HWND, client: RECT) -> RECT {
    let mut r = client;
    unsafe {
        let st = WINDOW_STYLE(GetWindowLongPtrW(h, GWL_STYLE) as u32);
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        let _ = AdjustWindowRectExForDpi(&mut r, st, false, ex, GetDpiForWindow(h));
    }
    r
}
fn monitor(r: &RECT) -> (RECT, RECT) {
    unsafe {
        let m = MonitorFromRect(r, MONITOR_DEFAULTTONEAREST);
        let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut i);
        (i.rcMonitor, i.rcWork)
    }
}

impl App {
    fn style(&self) -> WINDOW_STYLE {
        if self.full || self.o.borderless { WS_POPUP | WS_CLIPCHILDREN | WS_MINIMIZEBOX } else { WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN }
    }
    fn apply_style(&self) {
        unsafe {
            let vis = GetWindowLongPtrW(self.hwnd, GWL_STYLE) as u32 & (WS_VISIBLE.0 | WS_MINIMIZE.0);
            SetWindowLongPtrW(self.hwnd, GWL_STYLE, (self.style().0 | vis) as isize);
        }
    }
    fn move_client(&self, c: RECT) {
        let r = frame_of(self.hwnd, c);
        unsafe { let _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED); }
    }
    /// Window size for a picture: same length of the long side as before, same middle, never bigger than the monitor
    fn fit(&self, old: RECT, vw: u32, vh: u32) -> RECT {
        let (_, work) = monitor(&old);
        let f = frame_of(self.hwnd, old);
        let (bw, bh) = ((f.right - f.left) - (old.right - old.left), (f.bottom - f.top) - (old.bottom - old.top));
        let (maxw, maxh) = ((work.right - work.left - bw).max(100) as f32, (work.bottom - work.top - bh).max(100) as f32);
        let long = (old.right - old.left).max(old.bottom - old.top) as f32;
        let (vw, vh) = (vw as f32, vh as f32);
        let k = (long / vw.max(vh)).min(maxw / vw).min(maxh / vh);
        let (w, h) = ((vw * k).round() as i32, (vh * k).round() as i32);
        let (cx, cy) = ((old.left + old.right) / 2, (old.top + old.bottom) / 2);
        let (top, left) = (old.top - f.top, old.left - f.left);
        let x = (cx - w / 2).clamp(work.left + left, (work.right - w - (bw - left)).max(work.left + left));
        let y = (cy - h / 2).clamp(work.top + top, (work.bottom - h - (bh - top)).max(work.top + top));
        RECT { left: x, top: y, right: x + w, bottom: y + h }
    }
    fn start_rect(&self) -> RECT {
        let (w, h) = (self.o.w, self.o.h);
        if let (Some(x), Some(y), true) = (self.o.x, self.o.y, w > 50 && h > 50) {
            let r = RECT { left: x, top: y, right: x + w, bottom: y + h };
            // the monitor it was on may be gone
            unsafe { if !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() { return r; } }
        }
        let (_, work) = unsafe {
            let m = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(m, &mut i);
            (i.rcMonitor, i.rcWork)
        };
        let side = (work.bottom - work.top) * 85 / 100;
        let (cx, cy) = ((work.left + work.right) / 2, (work.top + work.bottom) / 2);
        RECT { left: cx - side / 4, top: cy - side / 2, right: cx + side / 4, bottom: cy + side / 2 }
    }
    fn show(&mut self) {
        if self.shown { return; }
        self.shown = true;
        let full = self.o.full;
        self.full = false;
        self.apply_style();
        let r = self.fit(self.start_rect(), self.video.0, self.video.1);
        self.saved = r;
        self.move_client(r);
        unsafe {
            let z = if self.o.ontop { HWND_TOPMOST } else { HWND_NOTOPMOST };
            let _ = SetWindowPos(self.hwnd, Some(z), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        if full { self.fullscreen(true); }
        self.draw();
        unsafe { let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE); let _ = BringWindowToTop(self.hwnd); let _ = SetForegroundWindow(self.hwnd); }
    }
    fn hide(&mut self) {
        if !self.shown { return; }
        self.tell_geom();
        self.shown = false;
        unsafe { let _ = ShowWindow(self.hwnd, SW_HIDE); }
        if let Some(g) = self.gfx.as_mut() { g.clear_frame(); }
    }
    fn tell_geom(&mut self) {
        let r = if self.full { Some(self.saved) } else { client_on_screen(self.hwnd) };
        if let Some(r) = r {
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            if w > 50 && h > 50 {
                self.o.x = Some(r.left); self.o.y = Some(r.top); self.o.w = w; self.o.h = h;
                say("geom", &format!("\"x\":{},\"y\":{},\"w\":{w},\"h\":{h}", r.left, r.top));
            }
        }
    }
    fn fullscreen(&mut self, on: bool) {
        if on == self.full { return; }
        if on {
            if let Some(r) = client_on_screen(self.hwnd) { self.saved = r; }
            self.full = true;
            self.apply_style();
            let (m, _) = monitor(&self.saved);
            unsafe { let _ = SetWindowPos(self.hwnd, None, m.left, m.top, m.right - m.left, m.bottom - m.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED); }
        } else {
            self.full = false;
            self.apply_style();
            let r = self.fit(self.saved, self.video.0.max(1), self.video.1.max(1));
            self.move_client(r);
        }
        self.draw();
    }
    fn set_title(&self) {
        let t: Vec<u16> = self.o.title.encode_utf16().chain([0]).collect();
        unsafe { let _ = SetWindowTextW(self.hwnd, PCWSTR(t.as_ptr())); }
    }
    fn draw(&mut self) {
        let mut r = RECT::default();
        unsafe { let _ = GetClientRect(self.hwnd, &mut r); }
        let lost = match self.gfx.as_mut() {
            Some(g) => { let e = g.draw(r.right as u32, r.bottom as u32); if let Err(e) = &e { log(&format!("draw: {e}")); } e.is_err() && g.lost() }
            None => false,
        };
        if lost { self.new_gfx(); }
    }
    /// The graphics card is only used while an iPhone is there (waiting costs almost no memory)
    fn need_gfx(&mut self) { if self.gfx.is_none() { self.make_gfx(); } }
    fn new_gfx(&mut self) { log("graphics card was reset, starting over"); self.make_gfx(); }
    fn make_gfx(&mut self) {
        self.dec = None;
        self.gfx = None;
        self.gfx = unsafe { gfx::Gfx::new(self.hwnd) }.map_err(|e| log(&format!("gfx: {e}"))).ok();
    }

    // ---------- the receiver ----------
    fn start_bridge(&mut self) {
        self.restart_at = None;
        self.bridge = None;
        self.gen += 1;
        #[cfg(feature = "demo")]
        if let Some(f) = self.o.demo.clone() { demo(f, self.sh.clone(), self.gen); return; }
        let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_default();
        self.h265 = !self.hevc_broken && decoder::hevc_available();
        let size = match self.o.size { 0 => 2160, n => n.clamp(640, 2160) };
        let opts = airplay::Options {
            bridge: dir.join("airplay-bridge.exe"), name: self.o.name.clone(), data_dir: self.o.data.clone(), pin: true,
            size: (size, size), fps: self.o.fps.clamp(30, 120), h265: self.h265, debug: false, dll_dirs: vec![],
        };
        let lf = std::fs::File::create(self.o.data.join("airplay.log")).ok();
        let (sh, sh2, gen, player) = (self.sh.clone(), self.sh.clone(), self.gen, self.player.clone());
        match Bridge::start(&opts, lf, move |e| sh.push(Msg::Ev(gen, e)), move |pcm| if sh2.audio.load(Ordering::Relaxed) { player.push(pcm) }) {
            Ok(b) => { self.bridge = Some(b); self.restarts.started(Instant::now()); log(&format!("receiver started: {size} px, {} fps, H.265 {}", opts.fps, self.h265)); }
            Err(e) => {
                log(&format!("receiver: {e}"));
                say("error", &format!("\"text\":{}", js(&e.to_string())));
                self.restart_at = Some(Instant::now() + self.restarts.failed(Instant::now()));
            }
        }
        self.pending_cfg = false;
    }
    fn ended(&mut self) {
        if self.connected { log("iPhone disconnected"); }
        self.connected = false;
        self.hide();
        self.dec = None;
        self.gfx = None;
        self.dec_failed = false;
        self.rec.clear();
        self.player.flush();
        self.video = (0, 0);
        say("disconnected", "");
        if self.pending_cfg { self.start_bridge(); }
    }
    fn end_session(&mut self) {
        // AirPlay has no "stop" from this side: the receiver goes away for a moment, the iPhone ends the mirroring
        self.ended();
        self.start_bridge();
    }

    fn event(&mut self, ev: Event, newest: &mut bool) {
        match ev {
            Event::Ready(n) => { log("ready"); say("ready", &format!("\"name\":{}", js(&n))) }
            Event::Link(l) => {
                self.link = match l { Link::Usb => "usb", Link::Network => "wifi", Link::Unplugged => "unplugged" };
                log(&format!("connection: {}", self.link));
            }
            Event::Client { model, name, device_id } => {
                log(&format!("client {model} over {}", self.link));
                self.connected = true;
                self.need_gfx();
                self.first_at = Some(Instant::now());
                say("client", &format!("\"model\":{},\"name\":{},\"id\":{},\"link\":\"{}\"", js(&model), js(&name), js(&device_id), self.link));
            }
            Event::Codec { h265, width, height } => {
                log(&format!("video: {} {width}x{height}", if h265 { "H.265" } else { "H.264" }));
                self.stream = (h265, width as u32, height as u32);
                self.need_gfx();
                self.dec_failed = false;
                self.dec = None;
                self.rec.clear();
                say("video", &format!("\"w\":{width},\"h\":{height},\"h265\":{h265}"));
            }
            Event::Video { arrival_ns, data, .. } => {
                if self.last_arrival != 0 && arrival_ns > self.last_arrival { self.max_gap = self.max_gap.max((arrival_ns - self.last_arrival) as f32 / 1e6); }
                self.last_arrival = arrival_ns;
                self.bytes += data.len() as u64;
                if let Some(f) = self.decode(&data) {
                    self.frames += 1;
                    if *newest { self.drops += 1; }
                    *newest = true;
                    let late = qpc().saturating_sub(arrival_ns) as f32 / 1e6;
                    if late < 5000.0 { self.late = self.late.max(late); }
                    if let Some(g) = self.gfx.as_mut() { if let Err(e) = g.set_frame(&f) { log(&format!("frame: {e}")); } }
                    if self.video != (f.width, f.height) { self.resized(f.width, f.height); }
                }
            }
            Event::Volume(v) => { self.player.set_volume(v); }
            Event::Pin(p) => { log("PIN asked"); say("pin", &format!("\"pin\":{}", js(&p))); }
            Event::Stall(on) => { log(&format!("stall {on}")); say("stall", &format!("\"on\":{on}")); }
            Event::NeedH265 => {
                log("the iPhone only sends H.265");
                if self.hevc_broken || !decoder::hevc_available() { say("needhevc", ""); }
                self.ended();
                self.restart_at = Some(Instant::now() + Duration::from_millis(500));
                self.bridge = None;
            }
            Event::Reset => { self.dec = None; self.rec.clear(); self.last_arrival = 0; }
            Event::Disconnected => self.ended(),
            Event::Exited(why) => {
                log(&format!("receiver ended: {why}"));
                self.bridge = None;
                self.ended();
                if self.restart_at.is_none() { self.restart_at = Some(Instant::now() + self.restarts.failed(Instant::now())); }
            }
            Event::Connected | Event::Notice(_) => {}
        }
    }
    fn decode(&mut self, data: &[u8]) -> Option<decoder::Frame> {
        if self.dec.is_none() {
            if self.dec_failed { return None; }
            let d3d = self.gfx.as_ref()?.d3d.clone();
            match decoder::Decoder::new(&d3d, self.stream.0, (self.stream.1, self.stream.2)) {
                Ok(d) => { log(&format!("decoder ready, on the graphics card: {}", d.hardware())); self.dec = Some(d); }
                Err(e) => {
                    log(&format!("decoder: {e}"));
                    self.dec_failed = true;
                    if self.stream.0 { self.hevc_broken = true; say("needhevc", ""); }
                    return None;
                }
            }
        }
        let data = self.rec.prepare(data, self.stream.0);
        let t = Instant::now();
        let r = self.dec.as_mut()?.decode(&data);
        slow("decode", t);
        match r {
            Ok(Some(f)) => { self.rec.frame(); Some(f) }
            Ok(None) => None,
            Err(e) => {
                if self.gfx.as_ref().is_some_and(|g| g.lost()) { self.new_gfx(); return None; }
                log(&format!("decode: {e}"));
                if self.rec.error(Instant::now()) { self.dec = None; }
                None
            }
        }
    }
    fn resized(&mut self, w: u32, h: u32) {
        self.video = (w, h);
        log(&format!("picture {w}x{h}"));
        if let Some(t) = self.first_at.take() { log(&format!("first picture after {} ms", t.elapsed().as_millis())); }
        if !self.shown { let t = Instant::now(); self.show(); slow("show", t); return; }
        if self.full { return; }
        if let Some(r) = client_on_screen(self.hwnd) { let n = self.fit(r, w, h); self.move_client(n); }
    }
    fn line(&mut self, l: &str) {
        let (k, v) = l.trim_end().split_once(' ').unwrap_or((l.trim_end(), ""));
        let on = v == "1";
        match k {
            "ontop" => {
                self.o.ontop = on;
                unsafe { let _ = SetWindowPos(self.hwnd, Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
            }
            "fullscreen" => { self.o.full = on; if self.shown { self.fullscreen(on); } }
            "borderless" => {
                self.o.borderless = on;
                if self.shown && !self.full { if let Some(r) = client_on_screen(self.hwnd) { self.apply_style(); self.move_client(r); self.draw(); } }
            }
            "audio" => { self.sh.audio.store(on, Ordering::Relaxed); if !on { self.player.flush(); } }
            "title" => { self.o.title = v.to_string(); self.set_title(); }
            "cfg" => {
                let mut it = v.split(' ').filter_map(|x| x.parse::<u32>().ok());
                if let (Some(s), Some(f)) = (it.next(), it.next()) {
                    if (s, f) != (self.o.size, self.o.fps) {
                        self.o.size = s; self.o.fps = f;
                        // size and frame rate are agreed when the iPhone connects
                        if self.connected { self.pending_cfg = true; } else { self.start_bridge(); }
                    }
                }
            }
            "stop" => if self.connected { self.end_session() },
            "quit" => self.quit(),
            _ => {}
        }
    }
    fn quit(&mut self) {
        self.hide();
        self.bridge = None;
        unsafe { PostQuitMessage(0); }
    }
    fn tick(&mut self) {
        if self.restart_at.is_some_and(|t| Instant::now() >= t) { self.start_bridge(); }
        let s = self.since.elapsed().as_secs_f32();
        if s >= 5.0 {
            if self.frames > 0 {
                let fps = self.frames as f32 / s;
                log(&format!("{fps:.1} fps, {:.1} Mbit/s, longest gap {:.0} ms, slowest picture {:.1} ms, replaced {}", self.bytes as f32 * 8e-6 / s, self.max_gap, self.late, self.drops));
                say("stats", &format!("\"fps\":{fps:.1},\"gap\":{:.0},\"late\":{:.1}", self.max_gap, self.late));
            }
            self.frames = 0; self.bytes = 0; self.drops = 0; self.max_gap = 0.0; self.late = 0.0; self.since = Instant::now();
        }
    }
    fn wake(&mut self) {
        self.sh.posted.store(false, Ordering::SeqCst);
        let mut newest = false;
        loop {
            let m = self.sh.q.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
            match m {
                Some(Msg::Ev(g, e)) => if g == self.gen { self.event(e, &mut newest) },
                Some(Msg::Line(l)) => self.line(&l),
                Some(Msg::Eof) => { self.quit(); break; }
                None => break,
            }
        }
        if newest && self.shown { let t = Instant::now(); self.draw(); slow("draw", t); }
    }
}

// Window messages can arrive while the app is already busy moving its own window: then it is left alone
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_WAKE => {
            if with(|a| a.wake()).is_none() { let _ = PostMessageW(Some(h), WM_WAKE, WPARAM(0), LPARAM(0)); }
            return LRESULT(0);
        }
        WM_TIMER => { with(|a| a.tick()); return LRESULT(0); }
        WM_SIZE => { with(|a| if a.shown { a.draw() }); return LRESULT(0); }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => { let _ = ValidateRect(Some(h), None); with(|a| if a.shown { a.draw() }); return LRESULT(0); }
        WM_EXITSIZEMOVE => { with(|a| if a.shown && !a.full { a.tell_geom() }); return LRESULT(0); }
        WM_SIZING => {
            // keep the phone's shape while dragging an edge
            let r = &mut *(l.0 as *mut RECT);
            let v = with(|a| a.video).unwrap_or((0, 0));
            if v.0 > 0 && v.1 > 0 {
                let z = frame_of(h, RECT::default());
                let (bw, bh) = (z.right - z.left, z.bottom - z.top);
                let ratio = v.0 as f32 / v.1 as f32;
                let (cw, ch) = ((r.right - r.left - bw).max(80), (r.bottom - r.top - bh).max(80));
                let e = w.0 as u32;
                if e == WMSZ_TOP || e == WMSZ_BOTTOM {
                    r.right = r.left + bw + (ch as f32 * ratio).round() as i32;
                } else {
                    let nh = bh + (cw as f32 / ratio).round() as i32;
                    if matches!(e, WMSZ_TOPLEFT | WMSZ_TOPRIGHT) { r.top = r.bottom - nh; } else { r.bottom = r.top + nh; }
                }
            }
            return LRESULT(1);
        }
        WM_NCHITTEST => {
            // without a border, any place in the picture moves the window
            if with(|a| a.o.borderless && !a.full).unwrap_or(false) { return LRESULT(HTCAPTION as isize); }
        }
        WM_LBUTTONDBLCLK => { with(|a| { let f = !a.full; a.fullscreen(f) }); return LRESULT(0); }
        WM_NCLBUTTONDBLCLK if with(|a| a.o.borderless).unwrap_or(false) => { with(|a| { let f = !a.full; a.fullscreen(f) }); return LRESULT(0); }
        WM_KEYDOWN => {
            let k = VIRTUAL_KEY(w.0 as u16);
            if k == VK_F11 { with(|a| { let f = !a.full; a.fullscreen(f) }); }
            if k == VK_ESCAPE { with(|a| a.fullscreen(false)); }
            return LRESULT(0);
        }
        WM_CLOSE => { with(|a| { say("closed", ""); a.end_session(); }); return LRESULT(0); }
        WM_DESTROY => { PostQuitMessage(0); return LRESULT(0); }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

fn parse() -> Opts {
    let a: Vec<String> = std::env::args_os().skip(1).map(|s| s.to_string_lossy().into_owned()).collect();
    let get = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let num = |k: &str| get(k).and_then(|v| v.parse::<i32>().ok());
    let has = |k: &str| a.iter().any(|x| x == k);
    Opts {
        name: get("--name").unwrap_or("Phone Mirror".into()), data: get("--data").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("pm-iphone")),
        title: get("--title").unwrap_or("iPhone".into()), size: num("--size").unwrap_or(0).max(0) as u32, fps: num("--fps").unwrap_or(60).max(30) as u32,
        audio: !has("--no-audio"), x: num("--x"), y: num("--y"), w: num("--w").unwrap_or(0), h: num("--h").unwrap_or(0),
        ontop: has("--ontop"), full: has("--fullscreen"), borderless: has("--borderless"),
        #[cfg(feature = "demo")] demo: get("--demo").map(PathBuf::from),
    }
}

fn main() -> Result<()> {
    let o = parse();
    let _ = std::fs::create_dir_all(&o.data);
    *LOG.lock().unwrap() = std::fs::File::create(o.data.join("viewer.log")).ok();
    decoder::startup()?;
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("PhoneMirrorIPhone");
        let icon = LoadIconW(Some(inst), PCWSTR(1 as _)).unwrap_or_default();
        let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(wndproc), hInstance: inst, hIcon: icon, hCursor: LoadCursorW(None, IDC_ARROW)?, hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), lpszClassName: class, ..Default::default() };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("iPhone"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, 100, 100, 400, 800, None, None, Some(inst), None)?;
        let dark = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as *const _, 4);
        let sh = Arc::new(Shared { q: Mutex::new(VecDeque::new()), posted: AtomicBool::new(false), hwnd: hwnd.0 as isize, audio: AtomicBool::new(o.audio) });
        let s2 = sh.clone();
        std::thread::spawn(move || {
            for l in std::io::stdin().lock().lines() { match l { Ok(l) => s2.push(Msg::Line(l)), Err(_) => break } }
            s2.push(Msg::Eof); // Phone Mirror is gone
        });
        let mut app = App {
            o, sh, hwnd, gfx: None, dec: None, dec_failed: false, rec: Default::default(), player: audio::Player::start(), bridge: None, gen: 0,
            restarts: Default::default(), restart_at: None, h265: true, hevc_broken: false, stream: (true, 0, 0), video: (0, 0), link: "wifi",
            connected: false, shown: false, full: false, saved: RECT::default(), pending_cfg: false,
            frames: 0, bytes: 0, drops: 0, since: Instant::now(), last_arrival: 0, max_gap: 0.0, late: 0.0, first_at: None,
        };
        app.set_title();
        app.start_bridge();
        APP.with(|a| *a.borrow_mut() = Some(app));
        SetTimer(Some(hwnd), TIMER, 250, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        APP.with(|a| *a.borrow_mut() = None);
    }
    Ok(())
}

// Plays a raw H.265/H.264 file as if an iPhone sent it (only in test builds)
#[cfg(feature = "demo")]
fn demo(f: PathBuf, sh: Arc<Shared>, gen: u32) {
    std::thread::spawn(move || {
        let data = std::fs::read(&f).unwrap_or_default();
        let hevc = f.extension().is_some_and(|e| e == "h265");
        let dims = f.file_stem().and_then(|s| s.to_str()).and_then(|s| s.rsplit('_').next()).and_then(|s| s.split_once('x')).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).unwrap_or((320u16, 320u16));
        std::thread::sleep(Duration::from_millis(500));
        sh.push(Msg::Ev(gen, Event::Link(Link::Usb)));
        sh.push(Msg::Ev(gen, Event::Client { model: "iPhone16,2".into(), name: "Demo iPhone".into(), device_id: "00:00:00:00:00:01".into() }));
        sh.push(Msg::Ev(gen, Event::Codec { h265: hevc, width: dims.0, height: dims.1 }));
        let mut cuts = vec![];
        let (mut i, mut pic) = (0, false);
        while i + 6 < data.len() {
            if data[i..i + 3] != [0, 0, 1] { i += 1; continue; }
            let (vcl, first) = if hevc { ((data[i + 3] >> 1) & 0x3f < 32, data[i + 5] & 0x80 != 0) } else { (matches!(data[i + 3] & 0x1f, 1 | 5), data[i + 4] & 0x80 != 0) };
            if cuts.is_empty() || (pic && (!vcl || first)) { cuts.push(if i > 0 && data[i - 1] == 0 { i - 1 } else { i }); pic = false; }
            pic |= vcl;
            i += 3;
        }
        cuts.push(data.len());
        let t0 = Instant::now();
        let mut n = 0u32;
        for _ in 0..200 {
            for c in cuts.windows(2) {
                let due = t0 + Duration::from_nanos(n as u64 * 16_666_667);
                if let Some(d) = due.checked_duration_since(Instant::now()) { std::thread::sleep(d); }
                sh.push(Msg::Ev(gen, Event::Video { arrival_ns: qpc(), remote_ns: 0, data: data[c[0]..c[1]].to_vec() }));
                n += 1;
            }
        }
        sh.push(Msg::Ev(gen, Event::Disconnected));
    });
}
