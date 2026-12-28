// Phone Mirror: shows phone screens (or an Android phone's camera) on Windows. Rust + Tauri, uses scrcpy; iPhone: see ios.rs.
#![windows_subsystem = "windows"]

mod ios;
mod win;
mod updsig;

use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const UPDATE_URL: &str = "https://pm.readkuru.com/latest.json";
const APP_ID: &str = "dev.hooman.phonemirror";
const NO_WINDOW: u32 = 0x0800_0000;

struct Proc { pid: u32, mode: String, args: Vec<String>, killed: bool, vcam: bool, port: u16, zoom: i32, rot: i64 }

#[derive(Clone)]
struct Dev { state: String, model: String, name: String }

#[derive(Default)]
struct Upd { ready: Option<String>, file: Option<PathBuf>, busy: bool, installing: bool }

struct App {
    cfg: Value,
    devices: HashMap<String, Dev>,
    procs: HashMap<String, Proc>,
    restart_to: HashMap<String, String>,
    last_error: HashMap<String, String>,
    first_poll: bool,
    notified_new: HashSet<String>,
    cam_busy: HashSet<String>,
    last_geom: HashMap<String, Value>,
    upd: Upd,
    vcam_job: String,
    vcam_retries: HashMap<String, u32>,
    quitting: bool,
    ios: ios::State,
}

static APP: OnceLock<Mutex<App>> = OnceLock::new();
static HANDLE: OnceLock<AppHandle> = OnceLock::new();
static TRAY: OnceLock<TrayIcon> = OnceLock::new();

fn app() -> std::sync::MutexGuard<'static, App> { APP.get().unwrap().lock().unwrap_or_else(|e| e.into_inner()) }
fn handle() -> &'static AppHandle { HANDLE.get().unwrap() }

// ---------- paths ----------
fn exe_dir() -> PathBuf { std::env::current_exe().unwrap().parent().unwrap().to_path_buf() }
fn scr_dir() -> PathBuf { exe_dir().join("scrcpy") }
fn adb_path() -> PathBuf { scr_dir().join("adb.exe") }
fn scrcpy_path() -> PathBuf { scr_dir().join("scrcpy.exe") }
fn data_dir() -> PathBuf { PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Phone Mirror") }
fn local_dir() -> PathBuf { PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("Phone Mirror Data") }
fn cfg_path() -> PathBuf { data_dir().join("config.json") }
fn vcam_dir() -> PathBuf { local_dir().join("vcam") }
fn vcam_exe() -> Option<PathBuf> {
    for p in [exe_dir().join("vcam").join("vcam.exe"), vcam_dir().join("vcam.exe")] { if p.exists() { return Some(p); } }
    None
}

fn hidden(p: impl AsRef<std::ffi::OsStr>) -> Command { let mut c = Command::new(p); c.creation_flags(NO_WINDOW); c }
fn adb(args: &[&str]) -> String {
    match hidden(adb_path()).args(args).stdin(Stdio::null()).output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
        _ => String::new(),
    }
}

// ---------- texts for notifications and the tray ----------
fn tr(key: &str, a: &str) -> String {
    let fa = app().cfg["lang"] == "fa";
    let s = match (key, fa) {
        ("connected", false) => format!("{a} connected"), ("connected", true) => format!("{a} وصل شد"),
        ("tapToShow", false) => "Click here to show it.".into(), ("tapToShow", true) => "برای نمایش، اینجا رو بزن.".into(),
        ("showing", false) => "It's showing now.".into(), ("showing", true) => "داره نمایش داده میشه.".into(),
        ("newPhone", false) => "New phone connected".into(), ("newPhone", true) => "گوشی جدید وصل شد".into(),
        ("newPhoneBody", false) => format!("{a}. Click here to save it."), ("newPhoneBody", true) => format!("{a}، برای ذخیره کردنش اینجا رو بزن."),
        ("allow", false) => "Tap \"Allow\" on the phone screen.".into(), ("allow", true) => "روی صفحه گوشی گزینه Allow رو بزن.".into(),
        ("phone", false) => "Phone".into(), ("phone", true) => "گوشی".into(),
        ("show", false) => format!("Show {a}"), ("show", true) => format!("نمایش {a}"),
        ("close", false) => format!("Close {a}"), ("close", true) => format!("بستن {a}"),
        ("none", false) => "No phone connected".into(), ("none", true) => "هیچ گوشی‌ای وصل نیست".into(),
        ("open", false) => "Open Phone Mirror".into(), ("open", true) => "باز کردن برنامه".into(),
        ("quit", false) => "Quit".into(), ("quit", true) => "خروج".into(),
        ("stillOpen", false) => "Phone Mirror is still running".into(), ("stillOpen", true) => "Phone Mirror هنوز بازه".into(),
        ("stillOpenBody", false) => "It waits next to the Windows clock for your phone. To close it fully, right-click its icon and choose Quit.".into(),
        ("stillOpenBody", true) => "برنامه کنار ساعت ویندوز منتظر وصل شدن گوشیه. برای بستن کامل، روی آیکونش راست‌کلیک کن و خروج رو بزن.".into(),
        ("updated", false) => format!("Phone Mirror updated to {a}"), ("updated", true) => format!("Phone Mirror به نسخه {a} آپدیت شد"),
        ("updatedBody", false) => "New features are ready.".into(), ("updatedBody", true) => "قابلیت‌های جدید آماده‌ست.".into(),
        ("closed", false) => format!("The mirror closed (code {a})."), ("closed", true) => format!("نمایش بسته شد (کد {a})."),
        ("noVcam", false) => "Virtual camera needs OBS Studio (free) installed once: obsproject.com".into(),
        ("noVcam", true) => "دوربین مجازی به OBS Studio (رایگان) نیاز داره، یه بار نصبش کن: obsproject.com".into(),
        ("iosPin", false) => format!("PIN for the iPhone: {a}"), ("iosPin", true) => format!("کد برای آیفون: {a}"),
        ("iosPinBody", false) => "Type it on the iPhone. Only needed the first time.".into(), ("iosPinBody", true) => "روی آیفون بزنش. فقط بار اول لازمه.".into(),
        ("iosHow", false) => "On the iPhone: Control Center, Screen Mirroring, Phone Mirror.".into(),
        ("iosHow", true) => "روی آیفون: Control Center، بعد Screen Mirroring، بعد Phone Mirror.".into(),
        _ => key.into(),
    };
    s
}

fn notify(title: String, body: String, on_click: Option<Box<dyn Fn() + Send + Sync + 'static>>) {
    if app().cfg["notify"] == false { return; }
    thread::spawn(move || {
        let mut t = tauri_winrt_notification::Toast::new(APP_ID).title(&title).text1(&body);
        if let Some(f) = on_click {
            t = t.on_activated(move |_| { f(); Ok(()) });
        }
        let _ = t.show();
    });
}

// ---------- settings file ----------
fn default_settings() -> Value {
    json!({ "audio": "pc", "size": "0", "fps": "60", "screenOff": true, "stayAwake": true, "powerOffOnClose": false,
            "viewOnly": false, "onTop": false, "fullscreen": false, "borderless": false, "h265": false })
}
fn default_cam() -> Value {
    json!({ "facing": "back", "zoom": "1", "ar": "16:9", "res": "max", "fps": "max", "mic": false, "torch": false,
            "stayAwake": true, "dim": false, "onTop": false, "fullscreen": false, "borderless": false, "output": "window", "rot": 0, "mirrorFront": true, "mirrorBack": false })
}
fn merge(base: Value, over: &Value) -> Value {
    let mut b = base;
    if let (Some(bm), Some(om)) = (b.as_object_mut(), over.as_object()) { for (k, v) in om { bm.insert(k.clone(), v.clone()); } }
    b
}
fn load_cfg() -> Value {
    let mut c: Value = std::fs::read_to_string(cfg_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(json!({}));
    if !c.is_object() { c = json!({}); }
    let o = c.as_object_mut().unwrap();
    if !o.get("phones").map(|v| v.is_object()).unwrap_or(false) { o.insert("phones".into(), json!({})); }
    if !o.get("ignored").map(|v| v.is_array()).unwrap_or(false) { o.insert("ignored".into(), json!([])); }
    o.entry("notify").or_insert(json!(true));
    o.entry("startup").or_insert(json!(false));
    o.entry("lang").or_insert(json!("en"));
    let serials: Vec<String> = o["phones"].as_object().unwrap().keys().cloned().collect();
    for s in &serials {
        let p = o.get_mut("phones").unwrap().get_mut(s).unwrap();
        let st = merge(default_settings(), &p["settings"]);
        let cam = merge(default_cam(), &p["cam"]);
        p["settings"] = st; p["cam"] = cam;
    }
    let mut order: Vec<String> = o.get("order").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    order.retain(|s| serials.contains(s));
    for s in &serials { if !order.contains(s) { order.push(s.clone()); } }
    o.insert("order".into(), json!(order));
    c
}
fn save_cfg(a: &App) {
    let _ = std::fs::create_dir_all(data_dir());
    let _ = std::fs::write(cfg_path(), serde_json::to_string_pretty(&a.cfg).unwrap_or_default());
}
fn phone<'a>(a: &'a mut App, s: &str) -> Option<&'a mut Value> { a.cfg["phones"].get_mut(s) }
fn order(a: &App) -> Vec<String> { a.cfg["order"].as_array().map(|v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() }
fn ignored(a: &App) -> Vec<String> { a.cfg["ignored"].as_array().map(|v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() }
fn s_of(v: &Value) -> String { match v { Value::String(s) => s.clone(), Value::Null => String::new(), o => o.to_string() } }

fn obs_vcam_installed() -> bool {
    let k = winreg::RegKey::predef(winreg::enums::HKEY_CLASSES_ROOT);
    k.open_subkey("CLSID\\{A3FCE0F5-3493-419F-958A-ABA1250EC20B}").is_ok()
}

fn state_of(a: &App) -> Value {
    let mut list = order(a);
    let live = |s: &String| if a.procs.contains_key(s) || a.ios.client.as_ref() == Some(s) { 0 } else if a.devices.contains_key(s) { 1 } else { 2 };
    let ord = order(a);
    list.sort_by_key(|s| (live(s), ord.iter().position(|x| x == s).unwrap_or(999)));
    let phones: Vec<Value> = list.iter().filter_map(|s| {
        let p = &a.cfg["phones"][s];
        if p.is_null() { return None; }
        let pr = a.procs.get(s);
        let ios_on = a.ios.client.as_ref() == Some(s);
        Some(json!({
            "kind": if ios::is_ios(s) { "ios" } else { "android" },
            "serial": s, "name": p["name"], "model": p["model"], "autoMirror": p["autoMirror"].as_bool().unwrap_or(false),
            "settings": p["settings"], "cam": p["cam"], "cams": p["cams"], "tab": p["tab"].as_str().unwrap_or("screen"),
            "status": a.devices.get(s).map(|d| d.state.clone()).unwrap_or("off".into()),
            "running": pr.is_some() || ios_on, "mode": if ios_on { Some("screen".to_string()) } else { pr.map(|x| x.mode.clone()) }, "vcamOn": pr.map(|x| x.vcam).unwrap_or(false),
            "error": a.last_error.get(s).cloned().unwrap_or_default()
        }))
    }).collect();
    let ign = ignored(a);
    let fresh: Vec<Value> = a.devices.iter().filter(|(s, _)| a.cfg["phones"].get(*s).is_none() && !ign.contains(s))
        .map(|(s, d)| json!({ "serial": s, "name": if d.name.is_empty() { d.model.clone() } else { d.name.clone() }, "model": d.model, "status": d.state })).collect();
    let ignored_v: Vec<Value> = ign.iter().map(|s| json!({
        "serial": s,
        "name": a.cfg["ignoredNames"][s].as_str().map(String::from).or_else(|| a.devices.get(s).map(|d| if d.name.is_empty() { d.model.clone() } else { d.name.clone() })).unwrap_or(s.clone()),
        "status": a.devices.get(s).map(|d| d.state.clone()).unwrap_or("off".into())
    })).collect();
    json!({ "phones": phones, "fresh": fresh, "ignored": ignored_v, "notify": a.cfg["notify"], "startup": a.cfg["startup"],
            "guideShown": a.cfg["guideShown"].as_bool().unwrap_or(false), "lang": a.cfg["lang"], "version": VERSION,
            "camBusy": a.cam_busy.iter().collect::<Vec<_>>(), "vcamReady": vcam_exe().is_some(), "vcamJob": a.vcam_job,
            "obsCam": obs_vcam_installed(), "ios": ios::json_of(a) })
}

fn push() {
    let st = state_of(&app());
    let _ = handle().emit("state", st);
    update_tray();
}

// ---------- watching for phones ----------
fn poll_once() {
    let out = adb(&["devices", "-l"]);
    let mut now: HashMap<String, Dev> = HashMap::new();
    for line in out.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 2 { continue; }
        let st = match parts[1] { "device" => "on", "unauthorized" => "unauth", _ => continue };
        let model = parts.iter().find_map(|p| p.strip_prefix("model:")).unwrap_or(parts[0]).replace('_', "-");
        now.insert(parts[0].to_string(), Dev { state: st.into(), model, name: String::new() });
    }
    ios::poll(&mut now);
    // keep names we already know, ask the phone for new ones (outside the lock)
    let (prev, first) = { let a = app(); (a.devices.clone(), a.first_poll) };
    for (s, d) in now.iter_mut() {
        if let Some(p) = prev.get(s) { d.name = p.name.clone(); }
        if d.state == "on" && d.name.is_empty() {
            let n = adb(&["-s", s, "shell", "settings", "get", "global", "device_name"]).trim().to_string();
            d.name = if n.is_empty() || n == "null" { d.model.clone() } else { n };
        }
    }
    let mut changed = prev.len() != now.len();
    let mut connected: Vec<(String, Dev)> = vec![];
    let mut unauth: Vec<String> = vec![];
    for (s, d) in &now {
        let before = prev.get(s);
        if before.map(|b| b.state != d.state).unwrap_or(true) { changed = true; }
        if d.state == "on" && before.map(|b| b.state != "on").unwrap_or(true) && !first { connected.push((s.clone(), d.clone())); }
        if d.state == "unauth" && before.map(|b| b.state != "unauth").unwrap_or(true) && !first { unauth.push(s.clone()); }
    }
    {
        let mut a = app();
        for (s, d) in &now {
            if let Some(p) = phone(&mut a, s) {
                let m = s_of(&p["model"]);
                if !ios::is_ios(s) && m.len() < 8 && !d.model.is_empty() && d.model != *s { p["model"] = json!(d.model); }
            }
        }
        a.devices = now;
        a.first_poll = false;
    }
    for s in unauth {
        let known = app().cfg["phones"][&s]["name"].as_str().map(String::from);
        let n = match known { Some(n) => n, None => tr("phone", "") };
        notify(tr("connected", &n), tr("allow", ""), None);
    }
    for (s, d) in connected { on_connected(&s, &d); }
    if changed { push(); }
}

fn on_connected(serial: &str, d: &Dev) {
    let (p, ign, notified) = { let a = app(); (a.cfg["phones"][serial].clone(), ignored(&a), a.notified_new.contains(serial)) };
    let s = serial.to_string();
    if !p.is_null() {
        let mode = if p["tab"] == "camera" { "camera" } else { "screen" }.to_string();
        let name = s_of(&p["name"]);
        if ios::is_ios(serial) {
            if app().ios.client.as_deref() != Some(serial) { notify(tr("connected", &name), tr("iosHow", ""), Some(Box::new(show_win))); }
        } else if p["autoMirror"] == true {
            start_mirror(&s, &mode);
            notify(tr("connected", &name), tr("showing", ""), Some(Box::new(show_win)));
        } else {
            notify(tr("connected", &name), tr("tapToShow", ""), Some(Box::new(move || start_mirror(&s, &mode))));
        }
    } else if !ign.contains(&s) && !notified {
        app().notified_new.insert(s.clone());
        let n = if d.name.is_empty() { d.model.clone() } else { d.name.clone() };
        notify(tr("newPhone", ""), tr("newPhoneBody", &n), Some(Box::new(show_win)));
    }
}

// ---------- the phone's cameras: ids, lenses (zoom range), video sizes, fps ----------
fn list_cameras(serial: String) {
    if ios::is_ios(&serial) { return; }
    {
        let mut a = app();
        if a.cam_busy.contains(&serial) || a.devices.get(&serial).map(|d| d.state != "on").unwrap_or(true) { return; }
        a.cam_busy.insert(serial.clone());
    }
    push();
    thread::spawn(move || {
        let out = hidden(scrcpy_path()).current_dir(scr_dir()).args(["-s", &serial, "--list-camera-sizes"]).stdin(Stdio::null()).output();
        let text = out.map(|o| format!("{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))).unwrap_or_default();
        let mut cams: Vec<Value> = vec![];
        let mut high = false;
        for line in text.lines() {
            let l = line.trim();
            if let Some(rest) = l.strip_prefix("--camera-id=") {
                high = false;
                let id = rest.split_whitespace().next().unwrap_or("0").to_string();
                let inner = l.split_once('(').map(|x| x.1).unwrap_or("").trim_end_matches(')');
                let facing = inner.split(',').next().unwrap_or("back").trim().to_string();
                let wh = inner.split(',').nth(1).unwrap_or("").trim().to_string();
                let (w, h) = wh.split_once('x').map(|(a, b)| (a.parse::<u32>().unwrap_or(0), b.parse::<u32>().unwrap_or(0))).unwrap_or((0, 0));
                let fps: Vec<u32> = inner.split_once("fps={").map(|x| x.1.split('}').next().unwrap_or("")).unwrap_or("")
                    .split(',').filter_map(|v| v.trim().parse().ok()).collect();
                let (zmin, zmax) = inner.split_once("zoom-range=[").map(|x| {
                    let mut it = x.1.split(']').next().unwrap_or("").split(',').map(|v| v.trim().parse::<f64>().unwrap_or(1.0));
                    (it.next().unwrap_or(1.0), it.next().unwrap_or(1.0))
                }).unwrap_or((1.0, 1.0));
                cams.push(json!({ "id": id, "facing": facing, "w": w, "h": h, "fps": fps, "zmin": zmin, "zmax": zmax, "sizes": [] }));
            } else if l.starts_with("High speed") {
                high = true;
            } else if let Some(sz) = l.strip_prefix("- ") {
                if high { continue; }
                if let (Some(c), Some((w, h))) = (cams.last_mut(), sz.split_once('x')) {
                    let (w, h) = (w.trim().parse::<u32>().unwrap_or(0), h.split_whitespace().next().unwrap_or("0").parse::<u32>().unwrap_or(0));
                    let arr = c["sizes"].as_array_mut().unwrap();
                    let v = json!([w, h]);
                    if w > 0 && !arr.contains(&v) { arr.push(v); }
                }
            }
        }
        {
            let mut a = app();
            a.cam_busy.remove(&serial);
            if !cams.is_empty() { if let Some(p) = phone(&mut a, &serial) { p["cams"] = json!(cams); } save_cfg(&a); }
        }
        push();
    });
}

// ---------- choosing camera, size, fps ----------
fn pick_cam(cams: &Value, facing: &str) -> Option<Value> {
    let mut c: Vec<Value> = cams.as_array()?.iter().filter(|x| x["facing"] == facing).cloned().collect();
    let f = |v: &Value, k: &str| v[k].as_f64().unwrap_or(1.0);
    c.sort_by(|a, b| f(a, "zmin").partial_cmp(&f(b, "zmin")).unwrap()
        .then((f(b, "zmax") - f(b, "zmin")).partial_cmp(&(f(a, "zmax") - f(a, "zmin"))).unwrap())
        .then(s_of(&a["id"]).cmp(&s_of(&b["id"]))));
    c.into_iter().next()
}
fn ar_value(ar: &str, cam: &Value) -> f64 {
    match ar { "4:3" => 4.0 / 3.0, "1:1" => 1.0, "full" => cam["w"].as_f64().unwrap_or(4.0) / cam["h"].as_f64().unwrap_or(3.0).max(1.0), _ => 16.0 / 9.0 }
}
fn choose_size(cam: &Value, ar: &str, res: &str) -> Option<(u64, u64)> {
    let sizes: Vec<(u64, u64)> = cam["sizes"].as_array()?.iter().filter_map(|v| Some((v[0].as_u64()?, v[1].as_u64()?))).collect();
    let target = ar_value(ar, cam);
    let fits: Vec<(u64, u64)> = sizes.into_iter().filter(|(w, h)| ((*w as f64 / *h as f64) - target).abs() < 0.03).collect();
    if res != "max" {
        if let Some((w, h)) = res.split_once('x') {
            let want = (w.parse().unwrap_or(0), h.parse().unwrap_or(0));
            if fits.contains(&want) { return Some(want); }
        }
    }
    fits.into_iter().max_by_key(|(w, h)| w * h)
}
fn choose_fps(cam: &Value, fps: &str) -> u64 {
    let list: Vec<u64> = cam["fps"].as_array().map(|a| a.iter().filter_map(|v| v.as_u64()).filter(|v| *v <= 60).collect()).unwrap_or_default();
    if fps != "max" { if let Ok(v) = fps.parse::<u64>() { if list.is_empty() || list.contains(&v) { return v; } } }
    list.into_iter().max().unwrap_or(30)
}
fn zoom_step(z: f64) -> i32 { (z.max(0.01).ln() / 1.0625f64.ln()).round() as i32 }

struct CamPlan { id: Option<String>, size: Option<(u64, u64)>, ar: String, fps: u64, zoom: f64, big: bool }
fn cam_plan(p: &Value) -> CamPlan {
    let c = &p["cam"];
    let facing = c["facing"].as_str().unwrap_or("back");
    let cam = pick_cam(&p["cams"], facing);
    let (id, size, fps, zoom) = match &cam {
        Some(cm) => {
            let size = choose_size(cm, c["ar"].as_str().unwrap_or("16:9"), c["res"].as_str().unwrap_or("max"));
            let z: f64 = s_of(&c["zoom"]).parse().unwrap_or(1.0);
            let z = if z >= cm["zmin"].as_f64().unwrap_or(1.0) - 0.001 && z <= cm["zmax"].as_f64().unwrap_or(1.0) + 0.001 { z } else { 1.0 };
            (Some(s_of(&cm["id"])), size, choose_fps(cm, c["fps"].as_str().unwrap_or("max")), z)
        }
        None => (None, None, s_of(&c["fps"]).parse().unwrap_or(30), 1.0),
    };
    let big = size.map(|(w, h)| w * h > 1920 * 1080).unwrap_or(false);
    let ar = match c["ar"].as_str().unwrap_or("16:9") { "full" => "sensor".to_string(), x => x.to_string() };
    CamPlan { id, size, ar, fps, zoom, big }
}

// selfie camera mirrored by default (like the phone's own camera app), back camera not; each can be changed
fn mirrored(c: &Value) -> bool {
    if c["facing"] == "front" { c["mirrorFront"] != false } else { c["mirrorBack"] == true }
}

fn geom_args(g: &Value) -> Vec<String> {
    if !g.is_object() { return vec![]; }
    vec!["--window-x".into(), s_of(&g["x"]), "--window-y".into(), s_of(&g["y"]), "--window-width".into(), s_of(&g["w"]), "--window-height".into(), s_of(&g["h"])]
}

fn build_args(a: &mut App, serial: &str, mode: &str) -> Vec<String> {
    let p = a.cfg["phones"][serial].clone();
    let name = p["name"].as_str().map(String::from).or_else(|| a.devices.get(serial).map(|d| d.name.clone())).unwrap_or(serial.into());
    let mut v: Vec<String> = vec!["-s".into(), serial.into()];
    if mode == "camera" {
        let c = &p["cam"];
        let plan = cam_plan(&p);
        v.extend(["--window-title".into(), format!("{name} (Camera)"), "--video-source=camera".into()]);
        let rot = c["rot"].as_i64().unwrap_or(0).rem_euclid(360);
        if mirrored(c) { v.push(format!("--display-orientation=flip{rot}")); } else if rot != 0 { v.push(format!("--display-orientation={rot}")); }
        match &plan.id { Some(id) => v.push(format!("--camera-id={id}")), None => v.push(format!("--camera-facing={}", c["facing"].as_str().unwrap_or("back"))) }
        match plan.size { Some((w, h)) => v.push(format!("--camera-size={w}x{h}")), None => v.push(format!("--camera-ar={}", plan.ar)) }
        v.push(format!("--camera-fps={}", plan.fps));
        if (plan.zoom - 1.0).abs() > 0.001 { v.push(format!("--camera-zoom={}", plan.zoom)); }
        if plan.big { v.extend(["--video-codec=h265".into(), "--video-bit-rate=24M".into()]); } else { v.push("--video-bit-rate=12M".into()); }
        if c["mic"] == true { v.push("--audio-source=mic".into()); } else { v.push("--no-audio".into()); }
        if c["torch"] == true && c["facing"] == "back" { v.push("--camera-torch".into()); }
        if c["stayAwake"] == true { v.push("--stay-awake".into()); }
        let key = format!("{serial}:camera");
        let g = a.last_geom.remove(&key).unwrap_or(p["camGeom"].clone());
        if c["fullscreen"] != true { v.extend(geom_args(&g)); }
        if c["onTop"] == true { v.push("--always-on-top".into()); }
        if c["fullscreen"] == true { v.push("--fullscreen".into()); }
        if c["borderless"] == true { v.push("--window-borderless".into()); }
        return v;
    }
    let s = &p["settings"];
    v.extend(["--window-title".into(), name, "--max-fps".into(), s_of(&s["fps"])]);
    if s_of(&s["size"]) != "0" { v.extend(["--max-size".into(), s_of(&s["size"])]); }
    if s["audio"] == "phone" { v.push("--no-audio".into()); }
    if s["audio"] == "both" { v.push("--audio-dup".into()); }
    if s["viewOnly"] == true { v.push("--no-control".into()); } else {
        if s["screenOff"] == true { v.push("--turn-screen-off".into()); }
        if s["stayAwake"] == true { v.push("--stay-awake".into()); }
        if s["powerOffOnClose"] == true { v.push("--power-off-on-close".into()); }
    }
    let key = format!("{serial}:screen");
    let g = a.last_geom.remove(&key).unwrap_or(p["geom"].clone());
    if s["fullscreen"] != true { v.extend(geom_args(&g)); }
    if s["onTop"] == true { v.push("--always-on-top".into()); }
    if s["fullscreen"] == true { v.push("--fullscreen".into()); }
    if s["borderless"] == true { v.push("--window-borderless".into()); }
    if s["h265"] == true { v.push("--video-codec=h265".into()); }
    v
}

fn vcam_args(p: &Value, serial: &str, port: u16) -> Vec<String> {
    let c = &p["cam"];
    let plan = cam_plan(p);
    let mut v = vec!["--adb".into(), adb_path().to_string_lossy().to_string(), "--server".into(), scr_dir().join("scrcpy-server").to_string_lossy().to_string(),
        "--serial".into(), serial.to_string(), "--fps".into(), plan.fps.to_string(), "--cmd-port".into(), port.to_string(),
        "--codec".into(), if plan.big { "h265".into() } else { "h264".into() }, "--bitrate".into(), if plan.big { "24000000".into() } else { "12000000".into() },
        "--stay-awake".into(), if c["stayAwake"] == true { "1".into() } else { "0".into() },
        "--torch".into(), if c["torch"] == true && c["facing"] == "back" { "1".into() } else { "0".into() }];
    v.extend(["--rot".into(), c["rot"].as_i64().unwrap_or(0).rem_euclid(360).to_string()]);
    v.extend(["--mirror".into(), if mirrored(c) { "1".into() } else { "0".into() }]);
    match &plan.id { Some(id) => v.extend(["--camera-id".into(), id.clone()]), None => v.extend(["--facing".into(), s_of(&c["facing"])]) }
    match plan.size { Some((w, h)) => v.extend(["--size".into(), format!("{w}x{h}")]), None => v.extend(["--ar".into(), plan.ar.clone()]) }
    if (plan.zoom - 1.0).abs() > 0.001 { v.extend(["--zoom".into(), plan.zoom.to_string()]); }
    v
}

// ---------- phone screen dimmed while its camera is in use (Android stops the camera if the screen turns off) ----------
fn dim_on(serial: &str) {
    if app().cfg["phones"][serial]["savedBright"].is_object() { return; }
    let b = adb(&["-s", serial, "shell", "settings", "get", "system", "screen_brightness"]).trim().to_string();
    let m = adb(&["-s", serial, "shell", "settings", "get", "system", "screen_brightness_mode"]).trim().to_string();
    if b.is_empty() || !b.chars().all(|c| c.is_ascii_digit()) { return; }
    { let mut a = app(); if let Some(p) = phone(&mut a, serial) { p["savedBright"] = json!({ "b": b, "m": if m.is_empty() { "0".into() } else { m } }); } save_cfg(&a); }
    adb(&["-s", serial, "shell", "settings", "put", "system", "screen_brightness_mode", "0"]);
    adb(&["-s", serial, "shell", "settings", "put", "system", "screen_brightness", "1"]);
}
fn dim_off(serial: &str) {
    let sb = app().cfg["phones"][serial]["savedBright"].clone();
    if !sb.is_object() { return; }
    adb(&["-s", serial, "shell", "settings", "put", "system", "screen_brightness", &s_of(&sb["b"])]);
    adb(&["-s", serial, "shell", "settings", "put", "system", "screen_brightness_mode", &s_of(&sb["m"])]);
    let mut a = app();
    if let Some(p) = phone(&mut a, serial) { if let Some(o) = p.as_object_mut() { o.remove("savedBright"); } }
    save_cfg(&a);
}

// ---------- showing a phone ----------
fn start_mirror(serial: &str, mode: &str) {
    if ios::is_ios(serial) { ios::start(serial); return; }
    let mode = if mode == "camera" { "camera" } else { "screen" };
    let serial = serial.to_string();
    let (args, exe, vcam, port, zoom, dim, rot) = {
        let mut a = app();
        if let Some(pr) = a.procs.get(&serial) {
            if pr.mode == mode { return; }
            drop(a);
            switch_to(serial, mode.to_string());
            return;
        }
        if a.devices.get(&serial).map(|d| d.state != "on").unwrap_or(true) { return; }
        if let Some(p) = phone(&mut a, &serial) { p["tab"] = json!(mode); }
        save_cfg(&a);
        a.last_error.remove(&serial);
        let p = a.cfg["phones"][&serial].clone();
        let vcam = mode == "camera" && p["cam"]["output"] == "virtual";
        let port = 27100 + (std::process::id() as u16 % 50) * 10 + (a.procs.len() as u16);
        let zoom = zoom_step(cam_plan(&p).zoom);
        let rot = p["cam"]["rot"].as_i64().unwrap_or(0).rem_euclid(360);
        if vcam {
            match vcam_exe() {
                Some(e) => (vcam_args(&p, &serial, port), e, true, port, zoom, p["cam"]["dim"] == true, rot),
                None => { return; }
            }
        } else {
            (build_args(&mut a, &serial, mode), scrcpy_path(), false, 0, zoom, mode == "camera" && p["cam"]["dim"] == true, rot)
        }
    };
    let mut cmd = hidden(&exe);
    cmd.current_dir(scr_dir()).args(&args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => { app().last_error.insert(serial.clone(), e.to_string()); push(); return; }
    };
    let pid = child.id();
    app().procs.insert(serial.clone(), Proc { pid, mode: mode.into(), args: args.clone(), killed: false, vcam, port, zoom, rot });
    if dim { let s = serial.clone(); thread::spawn(move || dim_on(&s)); }
    let log = Arc::new(Mutex::new(String::new()));
    for pipe in [child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>), child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>)].into_iter().flatten() {
        let log = log.clone();
        thread::spawn(move || {
            let mut pipe = pipe; let mut buf = [0u8; 4096];
            while let Ok(n) = pipe.read(&mut buf) {
                if n == 0 { break; }
                let mut l = log.lock().unwrap();
                l.push_str(&String::from_utf8_lossy(&buf[..n]));
                if l.len() > 20000 { let cut = l.len() - 8000; let keep = l[cut..].to_string(); *l = keep; }
            }
        });
    }
    let mode_s = mode.to_string();
    thread::spawn(move || {
        let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
        thread::sleep(Duration::from_millis(100));
        let text = log.lock().unwrap().clone();
        let (next, killed) = {
            let mut a = app();
            let killed = a.procs.get(&serial).map(|p| p.pid == pid && p.killed).unwrap_or(true);
            if a.procs.get(&serial).map(|p| p.pid == pid).unwrap_or(false) { a.procs.remove(&serial); }
            (a.restart_to.remove(&serial), killed)
        };
        // the virtual camera ended by itself (crash, cable): start it again while the phone is still connected
        let next = if next.is_none() && vcam && !killed && code != 4 && !text.contains("NOVCAM") {
            let tries = { let mut a = app(); let t = a.vcam_retries.entry(serial.clone()).or_insert(0); *t += 1; *t };
            if tries <= 5 { thread::sleep(Duration::from_secs(2)); Some("camera".to_string()) } else { None }
        } else { next };
        if mode_s == "camera" && next.as_deref() != Some("camera") { dim_off(&serial); }
        if let Some(n) = next {
            thread::sleep(Duration::from_millis(250));
            start_mirror(&serial, &n);
        } else if code != 0 && !killed {
            let msg = if text.contains("NOVCAM") { tr("noVcam", "") } else {
                text.lines().filter(|l| l.contains("ERROR")).last().map(|l| l.split_once("ERROR").map(|x| x.1.trim_start_matches(':').trim().to_string()).unwrap_or_default())
                    .filter(|m| !m.is_empty()).unwrap_or(tr("closed", &code.to_string()))
            };
            app().last_error.insert(serial.clone(), msg);
        }
        push();
        thread::sleep(Duration::from_millis(1500));
        maybe_apply_update();
    });
    push();
}

fn remember_geom(serial: &str) -> Option<Value> {
    let (pid, mode, full, vcam) = {
        let a = app();
        let pr = a.procs.get(serial)?;
        let p = &a.cfg["phones"][serial];
        let full = if pr.mode == "camera" { p["cam"]["fullscreen"] == true } else { p["settings"]["fullscreen"] == true };
        (pr.pid, pr.mode.clone(), full, pr.vcam)
    };
    if full || vcam { return None; }
    let (x, y, w, h) = win::client_rect(pid)?;
    let g = json!({ "x": x, "y": y, "w": w, "h": h });
    let mut a = app();
    if let Some(p) = phone(&mut a, serial) { p[if mode == "camera" { "camGeom" } else { "geom" }] = g.clone(); }
    save_cfg(&a);
    Some(g)
}

fn stop_mirror(serial: &str) {
    if ios::is_ios(serial) { ios::stop(serial); return; }
    remember_geom(serial);
    let (pid, args, mode, s, vcam, port) = {
        let mut a = app();
        let s = a.cfg["phones"][serial]["settings"].clone();
        match a.procs.get_mut(serial) { Some(p) => { p.killed = true; (p.pid, p.args.clone(), p.mode.clone(), s, p.vcam, p.port) } None => return }
    };
    end_proc(serial, pid, vcam, port);
    if mode == "screen" && s["viewOnly"] != true {
        let had = args.iter().any(|x| x == "--power-off-on-close");
        let ser = serial.to_string();
        if s["powerOffOnClose"] == true && !had { thread::spawn(move || { thread::sleep(Duration::from_millis(800)); adb(&["-s", &ser, "shell", "input", "keyevent", "223"]); }); }
        else if s["powerOffOnClose"] != true && had { thread::spawn(move || { thread::sleep(Duration::from_millis(1500)); adb(&["-s", &ser, "shell", "input", "keyevent", "224"]); }); }
    }
}

// restart with new settings, in the same place on the monitor
fn switch_to(serial: String, mode: String) {
    thread::spawn(move || {
        let g = remember_geom(&serial);
        let mut a = app();
        let Some(pr) = a.procs.get_mut(&serial) else { return };
        let same = pr.mode == mode;
        pr.killed = true;
        let (pid, vcam, port) = (pr.pid, pr.vcam, pr.port);
        if let (Some(g), true) = (g, same) { a.last_geom.insert(format!("{serial}:{mode}"), g); }
        a.restart_to.insert(serial.clone(), mode);
        drop(a);
        end_proc(&serial, pid, vcam, port);
    });
}

// the virtual camera is asked to close itself (so the "OBS Virtual Camera" device is released cleanly)
fn end_proc(serial: &str, pid: u32, vcam: bool, port: u16) {
    if vcam {
        udp(port, "quit");
        for _ in 0..30 {
            thread::sleep(Duration::from_millis(100));
            if app().procs.get(serial).map(|p| p.pid != pid).unwrap_or(true) { return; }
        }
    }
    win::kill(pid);
}

fn udp(port: u16, msg: &str) {
    if let Ok(s) = std::net::UdpSocket::bind("127.0.0.1:0") { let _ = s.send_to(msg.as_bytes(), ("127.0.0.1", port)); }
}

static RESTART_GEN: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
fn restart_soon(serial: String) {
    let gens = RESTART_GEN.get_or_init(|| Mutex::new(HashMap::new()));
    let g = { let mut m = gens.lock().unwrap(); let e = m.entry(serial.clone()).or_insert(0); *e += 1; *e };
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        if gens.lock().unwrap().get(&serial) != Some(&g) { return; }
        let mode = match app().procs.get(&serial) { Some(p) => p.mode.clone(), None => return };
        switch_to(serial, mode);
    });
}

// settings that change without restarting (no black flash, window stays put)
static LIVE_LOCK: Mutex<()> = Mutex::new(());
fn apply_live(serial: String, which: String, key: String, val: Value) {
    thread::spawn(move || {
        let _g = LIVE_LOCK.lock().unwrap();
        let (pid, mode, vcam, port, cur_zoom, view_only, cur_rot) = {
            let a = app();
            let Some(p) = a.procs.get(&serial) else { return };
            (p.pid, p.mode.clone(), p.vcam, p.port, p.zoom, a.cfg["phones"][&serial]["settings"]["viewOnly"] == true, p.rot)
        };
        if mode != which { return; }
        let on = val == true;
        match key.as_str() {
            "onTop" => win::topmost(pid, on),
            "fullscreen" => { if on { remember_geom(&serial); } win::keys(pid, 0x46, false, 1); }
            "screenOff" => if !view_only { win::keys(pid, 0x4F, !on, 1) },
            "torch" => if vcam { udp(port, if on { "torch 1" } else { "torch 0" }) } else { win::keys(pid, 0x54, !on, 1) },
            "stayAwake" => { adb(&["-s", &serial, "shell", "svc", "power", "stayon", if on { "usb" } else { "false" }]); }
            "dim" => if on { dim_on(&serial) } else { dim_off(&serial) },
            "mirrorFront" | "mirrorBack" => {
                // only flips if this is the camera being shown (Alt+Shift+Left flips the picture)
                let facing = s_of(&app().cfg["phones"][&serial]["cam"]["facing"]);
                if (key == "mirrorFront") == (facing == "front") { win::keys(pid, 0x25, true, 1); }
            }
            "rot" => {
                let target = val.as_i64().unwrap_or(0).rem_euclid(360);
                let steps = ((target - cur_rot).rem_euclid(360) / 90) as u32;
                match steps { 1 => win::keys(pid, 0x27, false, 1), 2 => win::keys(pid, 0x27, false, 2), 3 => win::keys(pid, 0x25, false, 1), _ => {} }
                if let Some(p) = app().procs.get_mut(&serial) { p.rot = target; }
            }
            "zoom" => {
                let target = zoom_step(s_of(&val).parse().unwrap_or(1.0));
                let n = target - cur_zoom;
                if n != 0 {
                    if vcam { udp(port, &format!("zoom {n}")); } else { win::keys(pid, if n > 0 { 0x26 } else { 0x28 }, false, n.unsigned_abs()); }
                    if let Some(p) = app().procs.get_mut(&serial) { p.zoom = target; }
                }
            }
            _ => {}
        }
        if let Some(w) = handle().get_webview_window("main") { if w.is_visible().unwrap_or(false) { let _ = w.set_focus(); } }
    });
}

fn change_settings(serial: &str, which: &str, patch: Value) {
    let key = if which == "camera" { "cam" } else { "settings" };
    let (changed, live_mode) = {
        let mut a = app();
        let Some(p) = phone(&mut a, serial) else { return };
        let before = p[key].clone();
        if let (Some(t), Some(pm)) = (p[key].as_object_mut(), patch.as_object()) { for (k, v) in pm { t.insert(k.clone(), v.clone()); } }
        let after = p[key].clone();
        save_cfg(&a);
        if ios::is_ios(serial) { drop(a); ios::settings_changed(serial); push(); return; }
        let changed: Vec<(String, Value)> = patch.as_object().map(|m| m.keys().filter(|k| before[*k] != after[*k]).map(|k| (k.clone(), after[k].clone())).collect()).unwrap_or_default();
        (changed, a.procs.get(serial).map(|p| if p.vcam { "vcam".to_string() } else { p.mode.clone() }))
    };
    let is_vcam = live_mode.as_deref() == Some("vcam");
    if is_vcam && which == "camera" && !changed.is_empty() {
        // the virtual camera never closes for a setting: small things go straight to the phone,
        // the rest (other camera, size, rotation, mirror) restart only the phone side
        let quick = ["torch", "stayAwake", "dim", "zoom", "onTop", "fullscreen", "borderless", "mic"];
        if changed.iter().any(|(k, _)| k == "output") { restart_soon(serial.to_string()); }
        else if changed.iter().all(|(k, _)| quick.contains(&k.as_str())) {
            for (k, v) in changed { apply_live(serial.to_string(), "camera".into(), k, v); }
        } else {
            let (port, p) = { let a = app(); (a.procs.get(serial).map(|x| x.port).unwrap_or(0), a.cfg["phones"][serial].clone()) };
            let args = vcam_args(&p, serial, port);
            udp(port, &format!("cfg {}", serde_json::to_string(&args).unwrap_or_default()));
            if let Some(pr) = app().procs.get_mut(serial) { pr.zoom = zoom_step(cam_plan(&p).zoom); }
        }
        push();
        return;
    }
    let live_mode = if is_vcam { Some("camera".to_string()) } else { live_mode };
    if live_mode.as_deref() == Some(which) && !changed.is_empty() {
        let live: &[&str] = if which == "camera" { &["torch", "stayAwake", "dim", "onTop", "fullscreen", "zoom", "rot", "mirrorFront", "mirrorBack"] } else { &["screenOff", "stayAwake", "powerOffOnClose", "onTop", "fullscreen"] };
        if changed.iter().all(|(k, _)| live.contains(&k.as_str())) {
            for (k, v) in changed { if k != "powerOffOnClose" { apply_live(serial.to_string(), which.to_string(), k, v); } }
        } else { restart_soon(serial.to_string()); }
    }
    push();
}

// ---------- window + tray ----------
fn show_win() {
    if let Some(w) = handle().get_webview_window("main") { let _ = w.unminimize(); let _ = w.show(); let _ = w.set_focus(); return; }
    make_window();
}
// The window only exists while it's open: closed to the tray, the app uses just a few MB of memory.
fn make_window() {
    let h = handle().clone();
    let h2 = h.clone();
    let _ = h.run_on_main_thread(move || {
        if h2.get_webview_window("main").is_some() { return; }
        let Ok(w) = tauri::WebviewWindowBuilder::new(&h2, "main", tauri::WebviewUrl::App("index.html".into()))
            .title("Phone Mirror").inner_size(920.0, 680.0).min_inner_size(800.0, 580.0).decorations(false).center()
            .background_color(tauri::window::Color(14, 16, 20, 255)).visible(true).focused(true).build() else { return };
        let w2 = w.clone();
        w.on_window_event(move |e| match e {
            WindowEvent::CloseRequested { api, .. } => {
                if app().quitting { return; }
                api.prevent_close();
                let _ = w2.destroy();
                let first = { let mut a = app(); let f = a.cfg["trayHintShown"] != true; if f { a.cfg["trayHintShown"] = json!(true); save_cfg(&a); } f };
                if first { notify(tr("stillOpen", ""), tr("stillOpenBody", ""), None); }
                thread::spawn(|| { thread::sleep(Duration::from_secs(3)); maybe_apply_update(); });
            }
            WindowEvent::Focused(false) => { thread::spawn(|| { thread::sleep(Duration::from_secs(3)); maybe_apply_update(); }); }
            _ => {}
        });
    });
}
fn update_tray() {
    let Some(tray) = TRAY.get() else { return };
    let h = handle();
    let (items, any_running) = {
        let a = app();
        let mut items: Vec<(String, String, bool)> = vec![];
        for s in order(&a) {
            let Some(d) = a.devices.get(&s) else { continue };
            let name = s_of(&a.cfg["phones"][&s]["name"]);
            items.push((format!("t:{s}"), if a.procs.contains_key(&s) || a.ios.client.as_ref() == Some(&s) { format!("close|{name}") } else { format!("show|{name}") }, d.state == "on"));
        }
        (items, !a.procs.is_empty() || a.ios.client.is_some())
    };
    let Ok(menu) = Menu::new(h) else { return };
    if items.is_empty() { if let Ok(i) = MenuItem::with_id(h, "none", tr("none", ""), false, None::<&str>) { let _ = menu.append(&i); } }
    for (id, label, enabled) in items {
        let (k, n) = label.split_once('|').unwrap();
        if let Ok(i) = MenuItem::with_id(h, id, tr(k, n), enabled, None::<&str>) { let _ = menu.append(&i); }
    }
    if let Ok(sep) = PredefinedMenuItem::separator(h) { let _ = menu.append(&sep); }
    if let Ok(i) = MenuItem::with_id(h, "open", tr("open", ""), true, None::<&str>) { let _ = menu.append(&i); }
    if let Ok(i) = MenuItem::with_id(h, "quit", tr("quit", ""), true, None::<&str>) { let _ = menu.append(&i); }
    let _ = tray.set_menu(Some(menu));
    let _ = tray.set_tooltip(Some(if any_running { "Phone Mirror: on" } else { "Phone Mirror" }));
}
fn quit_app() {
    let pids: Vec<(String, u32, bool, u16)> = { let mut a = app(); a.quitting = true; a.procs.iter_mut().map(|(s, p)| { p.killed = true; (s.clone(), p.pid, p.vcam, p.port) }).collect() };
    ios::quit();
    for (s, pid, vcam, port) in pids { if vcam { udp(port, "quit"); } win::kill(pid); dim_off(&s); }
    let ready = { let mut a = app(); if a.upd.ready.is_some() && !a.upd.installing { a.upd.installing = true; true } else { false } };
    if ready { install_update(false, true); }
    handle().exit(0);
}

fn set_startup(on: bool) {
    let hk = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    if let Ok((k, _)) = hk.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run") {
        if on { let _ = k.set_value("Phone Mirror", &format!("\"{}\" --hidden", std::env::current_exe().unwrap().display())); }
        else { let _ = k.delete_value("Phone Mirror"); }
    }
}

// ---------- automatic updates ----------
fn newer(a: &str, b: &str) -> bool {
    let p = |s: &str| s.split('.').map(|x| x.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    let (x, y) = (p(a), p(b));
    for i in 0..3 { let (m, n) = (*x.get(i).unwrap_or(&0), *y.get(i).unwrap_or(&0)); if m != n { return m > n; } }
    false
}
fn get_text(url: &str) -> Option<String> { ureq::get(url).timeout(Duration::from_secs(20)).call().ok()?.into_string().ok() }
// latest.json is only trusted if latest.sig is a valid signature of its exact bytes (see updsig.rs)
fn get_manifest() -> Option<Value> {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let body = get_text(&format!("{UPDATE_URL}?t={t}"))?;
    let sig = get_text(&format!("{}/latest.sig?t={t}", base_url()))?;
    if !updsig::verify(body.as_bytes(), &sig) { return None; }
    serde_json::from_str(&body).ok()
}
fn get_bytes(url: &str) -> Option<Vec<u8>> {
    let r = ureq::get(url).timeout(Duration::from_secs(600)).call().ok()?;
    let mut v = vec![]; r.into_reader().read_to_end(&mut v).ok()?; Some(v)
}
fn sha256(b: &[u8]) -> String { use sha2::Digest; sha2::Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect() }
fn base_url() -> String { UPDATE_URL.rsplit_once('/').unwrap().0.to_string() }

fn check_update() {
    { let a = app(); if a.upd.busy { return; } if a.upd.ready.is_some() { drop(a); maybe_apply_update(); return; } }
    app().upd.busy = true;
    let r = (|| -> Option<()> {
        let j = get_manifest()?;
        // the virtual camera part updates by itself too, if it's installed
        if vcam_dir().join("vcam.exe").exists() {
            let have = std::fs::read_to_string(vcam_dir().join("version.txt")).unwrap_or_default();
            if let Some(v) = j["vcam"]["version"].as_str() { if have.trim() != v { install_vcam(false); } }
        }
        let ver = j["version"].as_str()?;
        if !newer(ver, VERSION) { return None; }
        let data = get_bytes(&format!("{}/{}", base_url(), j["setup"].as_str()?))?;
        if sha256(&data) != j["sha256"].as_str()?.to_lowercase() { return None; }
        let f = std::env::temp_dir().join(format!("PhoneMirror-Setup-{ver}.exe"));
        std::fs::write(&f, data).ok()?;
        let mut a = app(); a.upd.ready = Some(ver.into()); a.upd.file = Some(f);
        Some(())
    })();
    app().upd.busy = false;
    if r.is_some() { maybe_apply_update(); }
}
fn maybe_apply_update() {
    let win_busy = handle().get_webview_window("main").map(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false)).unwrap_or(false);
    let hidden = !handle().get_webview_window("main").map(|w| w.is_visible().unwrap_or(false)).unwrap_or(false);
    {
        let mut a = app();
        if a.upd.ready.is_none() || a.quitting || a.upd.installing || !a.procs.is_empty() || a.ios.client.is_some() || win_busy { return; }
        a.upd.installing = true;
    }
    ios::quit();
    install_update(true, hidden);
    handle().exit(0);
}
fn install_update(relaunch: bool, hidden_start: bool) {
    let Some(file) = app().upd.file.clone() else { return };
    let exe = std::env::current_exe().unwrap();
    let pid = std::process::id();
    let script = std::env::temp_dir().join("phonemirror-update.cmd");
    let lines = [
        "@echo off".to_string(),
        ":wait".into(),
        format!("tasklist /FI \"PID eq {pid}\" 2>nul | find \"{pid}\" >nul && (ping -n 2 127.0.0.1 >nul & goto wait)"),
        format!("\"{}\" kill-server >nul 2>&1", adb_path().display()),
        format!("\"{}\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOCANCEL", file.display()),
        if relaunch { format!("start \"\" \"{}\" --updated {}", exe.display(), if hidden_start { "--hidden" } else { "" }) } else { String::new() },
        format!("del \"{}\" >nul 2>&1", file.display()),
        "(goto) 2>nul & del \"%~f0\"".into(),
    ];
    let _ = std::fs::write(&script, lines.join("\r\n"));
    // run the installer in its own process that outlives the app (breaking away from any job the app was started in)
    let s = script.to_string_lossy().to_string();
    let ok = Command::new("cmd.exe").args(["/c", &s]).creation_flags(NO_WINDOW | 0x0000_0200 | 0x0100_0000).spawn().is_ok();
    if !ok { let _ = Command::new("cmd.exe").args(["/c", &s]).creation_flags(NO_WINDOW | 0x0000_0200).spawn(); }
    thread::sleep(Duration::from_millis(300));
}

// the virtual camera part (downloaded only when someone turns it on)
fn install_vcam(user: bool) {
    { let mut a = app(); if a.vcam_job == "downloading" { return; } a.vcam_job = "downloading".into(); }
    push();
    thread::spawn(move || {
        let ok = (|| -> Option<()> {
            let j = get_manifest()?;
            let v = &j["vcam"];
            let mut data: Vec<u8> = vec![];
            for part in v["parts"].as_array()? { data.extend(get_bytes(&format!("{}/{}", base_url(), part.as_str()?))?); }
            if sha256(&data) != v["sha256"].as_str()?.to_lowercase() { return None; }
            let tmp = std::env::temp_dir().join("phonemirror-vcam.zip");
            std::fs::write(&tmp, &data).ok()?;
            let new_dir = local_dir().join("vcam-new");
            let _ = std::fs::remove_dir_all(&new_dir);
            std::fs::create_dir_all(&new_dir).ok()?;
            let st = hidden("tar.exe").args(["-xf", &tmp.to_string_lossy(), "-C", &new_dir.to_string_lossy()]).status().ok()?;
            let _ = std::fs::remove_file(&tmp);
            if !st.success() || !new_dir.join("vcam.exe").exists() { return None; }
            let _ = std::fs::write(new_dir.join("version.txt"), v["version"].as_str().unwrap_or("1"));
            let _ = std::fs::remove_dir_all(vcam_dir());
            // antivirus may still be scanning the new files: try a few times, then move them file by file
            let mut moved = false;
            for _ in 0..20 { if std::fs::rename(&new_dir, vcam_dir()).is_ok() { moved = true; break; } thread::sleep(Duration::from_millis(500)); }
            if !moved {
                let _ = hidden("robocopy").args([new_dir.to_string_lossy().to_string(), vcam_dir().to_string_lossy().to_string(), "/E".into(), "/MOVE".into(), "/R:5".into(), "/W:1".into()]).status();
                if !vcam_dir().join("vcam.exe").exists() { return None; }
            }
            Some(())
        })();
        app().vcam_job = if ok.is_some() { String::new() } else if user { "error".into() } else { String::new() };
        push();
    });
}

// ---------- messages from the window ----------
#[tauri::command] fn get_state() -> Value { state_of(&app()) }
#[tauri::command] fn start(serial: String, mode: String) { app().vcam_retries.remove(&serial); thread::spawn(move || start_mirror(&serial, &mode)); }
#[tauri::command] fn stop(serial: String) {
    thread::spawn(move || stop_mirror(&serial));
}
#[tauri::command] fn set_settings(serial: String, patch: Value) { change_settings(&serial, "screen", patch); }
#[tauri::command] fn set_cam(serial: String, patch: Value) { change_settings(&serial, "camera", patch); }
#[tauri::command] fn cameras(serial: String) { list_cameras(serial); }
#[tauri::command] fn vcam_install() { install_vcam(true); }
#[tauri::command] fn set_phone(serial: String, patch: Value) {
    { let mut a = app();
      let Some(p) = phone(&mut a, &serial) else { return };
      if let Some(n) = patch["name"].as_str() { let n: String = n.trim().chars().take(40).collect(); if !n.is_empty() { p["name"] = json!(n); } }
      if let Some(b) = patch["autoMirror"].as_bool() { p["autoMirror"] = json!(b); }
      if let Some(t) = patch["tab"].as_str() { if t == "screen" || t == "camera" { p["tab"] = json!(t); } }
      save_cfg(&a); }
    if ios::is_ios(&serial) { ios::settings_changed(&serial); ios::ensure(); }
    push();
}
#[tauri::command] fn reorder(list: Vec<String>) {
    { let mut a = app();
      let mut o: Vec<String> = list.into_iter().filter(|s| a.cfg["phones"].get(s).is_some()).collect();
      for s in order(&a) { if !o.contains(&s) { o.push(s); } }
      a.cfg["order"] = json!(o); save_cfg(&a); }
    push();
}
#[tauri::command] fn ios_firewall() { ios::allow_firewall(); }
#[tauri::command] fn ios_add() { ios::add_wifi(); }
#[tauri::command] fn save_phone(serial: String) {
    if ios::is_ios(&serial) { ios::save(&serial); push(); return; }
    { let mut a = app();
      let d = a.devices.get(&serial).cloned().unwrap_or(Dev { state: "off".into(), model: String::new(), name: serial.clone() });
      let name: String = (if d.name.is_empty() { d.model.clone() } else { d.name.clone() }).chars().take(40).collect();
      a.cfg["phones"][&serial] = json!({ "name": name, "model": d.model, "autoMirror": false, "settings": default_settings(), "cam": default_cam() });
      let mut o = order(&a); o.retain(|x| x != &serial); o.insert(0, serial.clone()); a.cfg["order"] = json!(o);
      let mut ig = ignored(&a); ig.retain(|x| x != &serial); a.cfg["ignored"] = json!(ig);
      save_cfg(&a); }
    push();
}
#[tauri::command] fn ignore(serial: String) {
    { let mut a = app();
      let mut ig = ignored(&a); if !ig.contains(&serial) { ig.push(serial.clone()); } a.cfg["ignored"] = json!(ig);
      if let Some(d) = a.devices.get(&serial).cloned() {
          if !a.cfg["ignoredNames"].is_object() { a.cfg["ignoredNames"] = json!({}); }
          a.cfg["ignoredNames"][&serial] = json!(if d.name.is_empty() { d.model } else { d.name });
      }
      save_cfg(&a); }
    push();
}
#[tauri::command] fn unignore(serial: String) {
    { let mut a = app();
      let mut ig = ignored(&a); ig.retain(|x| x != &serial); a.cfg["ignored"] = json!(ig);
      if let Some(m) = a.cfg["ignoredNames"].as_object_mut() { m.remove(&serial); }
      a.notified_new.remove(&serial); save_cfg(&a); }
    push();
}
#[tauri::command] fn remove_phone(serial: String) {
    stop_mirror(&serial);
    { let mut a = app();
      if let Some(m) = a.cfg["phones"].as_object_mut() { m.remove(&serial); }
      let mut o = order(&a); o.retain(|x| x != &serial); a.cfg["order"] = json!(o); save_cfg(&a); }
    if ios::is_ios(&serial) { ios::ensure(); }
    push();
}
#[tauri::command] fn set_global(patch: Value) {
    { let mut a = app();
      if let Some(b) = patch["notify"].as_bool() { a.cfg["notify"] = json!(b); }
      if let Some(b) = patch["startup"].as_bool() { a.cfg["startup"] = json!(b); set_startup(b); }
      save_cfg(&a); }
    push();
}
#[tauri::command] fn set_lang(lang: String) { if lang == "en" || lang == "fa" { { let mut a = app(); a.cfg["lang"] = json!(lang); save_cfg(&a); } push(); } }
#[tauri::command] fn guide_seen() { { let mut a = app(); a.cfg["guideShown"] = json!(true); save_cfg(&a); } push(); }
#[tauri::command] fn win_action(what: String, window: tauri::WebviewWindow) {
    match what.as_str() { "min" => { let _ = window.minimize(); } "close" => { let _ = window.close(); } "drag" => { let _ = window.start_dragging(); } _ => {} }
}
#[tauri::command] async fn wifi(pair: String, code: String, connect: String) -> Value {
    let run = |args: &[&str]| -> String { hidden(adb_path()).args(args).output().map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))).unwrap_or_default() };
    let (pair, code, at) = (pair.trim().to_string(), code.trim().to_string(), connect.trim().to_string());
    if !pair.is_empty() && !code.is_empty() {
        let r = run(&["pair", &pair, &code]);
        if !r.contains("Successfully paired") { return json!({ "ok": false, "key": "wPairFail", "detail": r.trim() }); }
    }
    if !at.is_empty() {
        let r = run(&["connect", &at]);
        let l = r.to_lowercase();
        if !l.contains("connected to") || l.contains("failed") || l.contains("cannot") { return json!({ "ok": false, "key": "wConnFail", "detail": r.trim() }); }
        return json!({ "ok": true, "key": "wOk" });
    }
    json!({ "ok": !pair.is_empty(), "key": if pair.is_empty() { "wNeed" } else { "wPaired" } })
}

fn main() {
    let cfg = load_cfg();
    let startup = cfg["startup"] == true;
    APP.set(Mutex::new(App {
        cfg, devices: HashMap::new(), procs: HashMap::new(), restart_to: HashMap::new(), last_error: HashMap::new(),
        first_poll: true, notified_new: HashSet::new(), cam_busy: HashSet::new(), last_geom: HashMap::new(),
        upd: Upd::default(), vcam_job: String::new(), vcam_retries: HashMap::new(), quitting: false, ios: Default::default(),
    })).ok();
    let hidden_start = std::env::args().any(|a| a == "--hidden");
    let updated = std::env::args().any(|a| a == "--updated");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|_, _, _| show_win()))
        .invoke_handler(tauri::generate_handler![get_state, start, stop, set_settings, set_cam, cameras, vcam_install, set_phone, reorder,
            save_phone, ignore, unignore, remove_phone, set_global, set_lang, guide_seen, win_action, wifi, ios_firewall, ios_add])
        .setup(move |app_| {
            HANDLE.set(app_.handle().clone()).ok();
            if startup { set_startup(true); }
            let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png"))?;
            let tray = TrayIconBuilder::new().icon(icon).tooltip("Phone Mirror").show_menu_on_left_click(false)
                .on_menu_event(|_, e| {
                    let id = e.id().as_ref().to_string();
                    if id == "open" { show_win(); }
                    else if id == "quit" { quit_app(); }
                    else if let Some(s) = id.strip_prefix("t:") {
                        let s = s.to_string();
                        let (running, tab) = { let a = app(); (a.procs.contains_key(&s) || a.ios.client.as_ref() == Some(&s), s_of(&a.cfg["phones"][&s]["tab"])) };
                        thread::spawn(move || if running { stop_mirror(&s) } else { start_mirror(&s, &tab) });
                    }
                })
                .on_tray_icon_event(|_, e| { if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { show_win(); } })
                .build(app_)?;
            TRAY.set(tray).ok();
            if !hidden_start { make_window(); }
            update_tray();
            thread::spawn(|| loop { poll_once(); thread::sleep(Duration::from_millis(1500)); });
            thread::spawn(|| { thread::sleep(Duration::from_secs(15)); loop { check_update(); thread::sleep(Duration::from_secs(2 * 3600)); } });
            // the virtual camera part installs itself in the background
            thread::spawn(|| { thread::sleep(Duration::from_secs(4)); if vcam_exe().is_none() { install_vcam(true); } });
            if updated { thread::spawn(|| { thread::sleep(Duration::from_secs(3)); notify(tr("updated", VERSION), tr("updatedBody", ""), None); }); }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Phone Mirror failed to start")
        .run(|_, e| {
            // closing the window keeps the app running next to the clock; only "Quit" ends it
            if let tauri::RunEvent::ExitRequested { api, code, .. } = e { if code.is_none() { api.prevent_exit(); } }
        });
}
