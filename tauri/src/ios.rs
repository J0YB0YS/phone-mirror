// iPhone and iPad: the picture comes through AirPlay ("Screen Mirroring" on the iPhone), over the USB cable or Wi-Fi.
// The receiving is done by a separate program (iphone\pm-iphone.exe, its own source and licence are in /iphone).
// This file only finds the iPhone on USB, starts that program, and passes settings and events back and forth.
use super::*;
use std::io::{BufRead, BufReader, Write};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::NetworkManagement::IpHelper::{GetIpAddrTable, MIB_IPADDRROW_XP, MIB_IPADDRTABLE};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

#[derive(Default)]
pub struct State {
    input: Option<std::process::ChildStdin>,
    gen: u32,
    pub ready: bool,
    pub client: Option<String>,
    pub usb: bool,
    pub cable: bool,
    pub fw: bool,
    fw_job: bool,
    fw_at: Option<std::time::Instant>,
    pin: String,
    link: String,
    need_hevc: bool,
    once: bool,
    started: Option<std::time::Instant>,
    fails: u32,
}

pub fn is_ios(serial: &str) -> bool { serial.starts_with("ios:") }
fn dir() -> PathBuf { exe_dir().join("iphone") }
fn exe() -> PathBuf { dir().join("pm-iphone.exe") }
fn receiver() -> PathBuf { dir().join("airplay-bridge.exe") }

pub fn json_of(a: &App) -> Value {
    let i = &a.ios;
    json!({ "have": exe().exists(), "ready": i.ready, "usb": i.usb, "cable": i.cable, "fw": i.fw, "fwJob": i.fw_job, "pin": i.pin, "link": i.link, "needHevc": i.need_hevc })
}
fn phones(a: &App) -> Vec<String> { order(a).into_iter().filter(|s| is_ios(s)).collect() }

// ---------- finding it ----------
/// (id, "iPhone" or "iPad") of everything from Apple that is plugged in and can mirror
fn on_usb() -> Vec<(String, &'static str)> {
    unsafe {
        let filter = HSTRING::from("USB");
        let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
        let mut n = 0u32;
        if CM_Get_Device_ID_List_SizeW(&mut n, &filter, flags) != CR_SUCCESS { return vec![]; }
        let mut buf = vec![0u16; n as usize + 512];
        if CM_Get_Device_ID_ListW(&filter, &mut buf, flags) != CR_SUCCESS { return vec![]; }
        buf.split(|c| *c == 0).filter(|s| !s.is_empty()).filter_map(|s| {
            let s = String::from_utf16_lossy(s).to_uppercase();
            let mut p = s.split('\\').skip(1);
            let (hw, id) = (p.next()?, p.next()?);
            let kind = match hw { "VID_05AC&PID_12A8" => "iPhone", "VID_05AC&PID_12AB" => "iPad", _ => return None };
            Some((id.to_string(), kind))
        }).collect()
    }
}
/// The network over the cable is up (Personal Hotspot always uses 172.20.10.x)
fn cable_up() -> bool {
    unsafe {
        let mut size = 0u32;
        let _ = GetIpAddrTable(None, &mut size, false);
        if size == 0 { return false; }
        let mut buf = vec![0u64; size as usize / 8 + 2];
        let t = buf.as_mut_ptr() as *mut MIB_IPADDRTABLE;
        if GetIpAddrTable(Some(t), &mut size, false) != 0 { return false; }
        let rows = std::slice::from_raw_parts((*t).table.as_ptr() as *const MIB_IPADDRROW_XP, (*t).dwNumEntries as usize);
        rows.iter().any(|r| { let b = r.dwAddr.to_le_bytes(); b[0] == 172 && b[1] == 20 && b[2] == 10 && b[3] < 16 })
    }
}

/// Called with every look at the connected phones: adds the iPhones to the list
pub fn poll(now: &mut HashMap<String, Dev>) {
    let usb = on_usb();
    let cable = !usb.is_empty() && cable_up();
    let (known, need) = {
        let a = app();
        let fresh = a.ios.fw && a.ios.fw_at.map(|t| t.elapsed() < Duration::from_secs(60)).unwrap_or(false);
        (a.ios.fw, !fresh && (!usb.is_empty() || !phones(&a).is_empty()))
    };
    let fw = if need { firewall_ok() } else { known };
    let mut a = app();
    if need { a.ios.fw_at = Some(std::time::Instant::now()); }
    let mut save = false;
    for (id, kind) in &usb {
        let list = phones(&a);
        let has = |s: &String, v: &str| a.cfg["phones"][s]["usbId"].as_str() == Some(v);
        let key = list.iter().find(|s| has(s, id)).cloned().or_else(|| {
            // added over Wi-Fi before, now with the cable: it's the same one
            let free: Vec<&String> = list.iter().filter(|s| a.cfg["phones"][*s]["usbId"].is_null()).collect();
            if free.len() == 1 { Some(free[0].clone()) } else { None }
        });
        let key = match key {
            Some(k) => { if a.cfg["phones"][&k]["usbId"].is_null() { a.cfg["phones"][&k]["usbId"] = json!(id); save = true; } k }
            None => format!("ios:{id}"),
        };
        now.insert(key, Dev { state: "on".into(), model: kind.to_string(), name: kind.to_string() });
    }
    if let Some(c) = a.ios.client.clone() { now.entry(c).or_insert(Dev { state: "on".into(), model: "iPhone".into(), name: "iPhone".into() }); }
    if save { save_cfg(&a); }
    let changed = (a.ios.usb, a.ios.cable, a.ios.fw) != (!usb.is_empty(), cable, fw);
    a.ios.usb = !usb.is_empty(); a.ios.cable = cable; a.ios.fw = fw;
    drop(a);
    ensure();
    if changed { push(); }
}

// ---------- Windows Firewall: the iPhone must be allowed to reach the receiver ----------
fn firewall_ok() -> bool {
    let path = receiver().to_string_lossy().to_lowercase();
    let hk = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
    let base = "SYSTEM\\CurrentControlSet\\Services\\SharedAccess\\Parameters\\FirewallPolicy";
    let off = |p: &str| hk.open_subkey(format!("{base}\\{p}")).and_then(|k| k.get_value::<u32, _>("EnableFirewall")).map(|v| v == 0).unwrap_or(false);
    if off("StandardProfile") && off("PublicProfile") { return true; }
    let Ok(k) = hk.open_subkey(format!("{base}\\FirewallRules")) else { return true };
    let mut ok = false;
    for (_, v) in k.enum_values().flatten() {
        let v = v.to_string().to_lowercase();
        if !v.contains(&path) || !v.contains("|dir=in|") || !v.contains("active=true") { continue; }
        if v.contains("action=block") { return false; }
        if v.contains("action=allow") { ok = true; }
    }
    ok
}
/// Asks Windows (one admin question) to let the local network reach only this one program
pub fn allow_firewall() {
    { let mut a = app(); if a.ios.fw_job { return; } a.ios.fw_job = true; }
    push();
    thread::spawn(|| {
        unsafe {
            let mut b = [0u16; 260];
            let n = GetSystemDirectoryW(Some(&mut b)) as usize;
            let sys = if n > 0 && n < b.len() { String::from_utf16_lossy(&b[..n]) } else { "C:\\Windows\\System32".into() };
            let p = receiver().to_string_lossy().to_string();
            let net = format!("{sys}\\netsh.exe advfirewall firewall");
            let args = format!("/c {net} delete rule name=all program=\"{p}\" & {net} add rule name=\"Phone Mirror (iPhone)\" dir=in action=allow program=\"{p}\" enable=yes profile=any remoteip=LocalSubnet");
            ShellExecuteW(None, &HSTRING::from("runas"), &HSTRING::from(format!("{sys}\\cmd.exe")), &HSTRING::from(args), PCWSTR::null(), SW_HIDE);
        }
        for _ in 0..20 { thread::sleep(Duration::from_millis(500)); if firewall_ok() { break; } }
        { let mut a = app(); a.ios.fw = firewall_ok(); a.ios.fw_job = false; }
        ensure();
        push();
    });
}

// ---------- the receiver program ----------
fn send(a: &mut App, line: &str) {
    if let Some(i) = a.ios.input.as_mut() { if writeln!(i, "{line}").and_then(|_| i.flush()).is_err() { a.ios.input = None; } }
}
fn cfg_line(p: &Value) -> String { format!("cfg {} {}", num(&p["settings"]["size"], 0), num(&p["settings"]["fps"], 60)) }
fn num(v: &Value, d: i64) -> i64 { s_of(v).parse().unwrap_or(d) }

/// Runs the receiver exactly while it's wanted
pub fn ensure() {
    let mut a = app();
    let list = phones(&a);
    let wanted = !a.quitting && !a.upd.installing && a.ios.fw && !list.is_empty()
        && (a.ios.once || a.ios.client.is_some() || list.iter().any(|s| a.cfg["phones"][s]["autoMirror"] != false));
    if !wanted {
        if a.ios.input.is_some() { send(&mut a, "quit"); a.ios.input = None; a.ios.ready = false; }
        return;
    }
    if a.ios.input.is_some() || !exe().exists() { return; }
    // it ended by itself several times: wait longer before the next try
    if let Some(t) = a.ios.started { if t.elapsed() < Duration::from_secs((a.ios.fails as u64 * 5).min(60)) { return; } }
    let p = a.cfg["phones"][&list[0]].clone();
    let s = &p["settings"];
    let mut v: Vec<String> = vec!["--name".into(), "Phone Mirror".into(), "--data".into(), local_dir().join("iphone").to_string_lossy().to_string(),
        "--title".into(), s_of(&p["name"]), "--size".into(), num(&s["size"], 0).to_string(), "--fps".into(), num(&s["fps"], 60).to_string()];
    if p["geom"].is_object() { for k in ["x", "y", "w", "h"] { v.extend([format!("--{k}"), s_of(&p["geom"][k])]); } }
    if s["audio"] == "phone" { v.push("--no-audio".into()); }
    for (k, f) in [("onTop", "--ontop"), ("fullscreen", "--fullscreen"), ("borderless", "--borderless")] { if s[k] == true { v.push(f.into()); } }
    let mut c = hidden(exe());
    c.current_dir(dir()).args(&v).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let Ok(mut child) = c.spawn() else { a.ios.fails += 1; a.ios.started = Some(std::time::Instant::now()); return };
    a.ios.input = child.stdin.take();
    a.ios.gen += 1;
    a.ios.started = Some(std::time::Instant::now());
    let gen = a.ios.gen;
    let out = child.stdout.take();
    drop(a);
    thread::spawn(move || {
        if let Some(o) = out {
            for l in BufReader::new(o).lines() {
                let Ok(l) = l else { break };
                if let Ok(j) = serde_json::from_str::<Value>(&l) { if app().ios.gen == gen { event(&j); } }
            }
        }
        let _ = child.wait();
        let mut a = app();
        if a.ios.gen != gen { return; }
        let short = a.ios.started.map(|t| t.elapsed() < Duration::from_secs(60)).unwrap_or(true);
        let asked = a.ios.input.is_none();
        a.ios.fails = if short && !asked { a.ios.fails + 1 } else { 0 };
        a.ios.input = None; a.ios.ready = false; a.ios.client = None; a.ios.pin.clear();
        drop(a);
        push();
    });
}

fn event(j: &Value) {
    match j["ev"].as_str().unwrap_or("") {
        "ready" => { let mut a = app(); a.ios.ready = true; a.ios.fails = 0; }
        "pin" => {
            let pin = s_of(&j["pin"]);
            app().ios.pin = pin.clone();
            show_win();
            notify(tr("iosPin", &pin), tr("iosPinBody", ""), Some(Box::new(show_win)));
            thread::spawn(move || {
                thread::sleep(Duration::from_secs(120));
                let same = { let mut a = app(); let s = a.ios.pin == pin; if s { a.ios.pin.clear(); } s };
                if same { push(); }
            });
        }
        "client" => {
            let (id, name, model) = (s_of(&j["id"]), s_of(&j["name"]), s_of(&j["model"]));
            let mut a = app();
            let list = phones(&a);
            let is = |s: &String, k: &str, v: &str| a.cfg["phones"][s][k].as_str() == Some(v);
            let key = list.iter().find(|s| is(s, "airId", &id)).or_else(|| list.iter().find(|s| is(s, "airName", &name) && is(s, "model", &model)))
                .or_else(|| list.iter().find(|s| a.cfg["phones"][*s]["airId"].is_null())).cloned();
            let key = key.unwrap_or_else(|| { let k = format!("ios:{id}"); add(&mut a, &k, "iPhone"); k });
            let p = &mut a.cfg["phones"][&key];
            p["airId"] = json!(id); p["airName"] = json!(name); p["model"] = json!(model);
            // a name typed by the user stays
            if ["iPhone", "iPad", ""].contains(&s_of(&p["name"]).as_str()) && !name.is_empty() { p["name"] = json!(name.chars().take(40).collect::<String>()); }
            let p = p.clone();
            save_cfg(&a);
            let on = |b: bool| if b { "1" } else { "0" };
            let s = &p["settings"];
            for l in [format!("title {}", one_line(&p["name"])), format!("ontop {}", on(s["onTop"] == true)), format!("borderless {}", on(s["borderless"] == true)),
                format!("fullscreen {}", on(s["fullscreen"] == true)), format!("audio {}", on(s["audio"] != "phone"))] { send(&mut a, &l); }
            a.ios.client = Some(key); a.ios.link = s_of(&j["link"]); a.ios.pin.clear(); a.ios.need_hevc = false;
        }
        "geom" => {
            let mut a = app();
            let Some(k) = a.ios.client.clone().or_else(|| phones(&a).first().cloned()) else { return };
            if let Some(p) = phone(&mut a, &k) { p["geom"] = json!({ "x": j["x"], "y": j["y"], "w": j["w"], "h": j["h"] }); }
            save_cfg(&a);
            return;
        }
        "disconnected" => {
            { let mut a = app(); a.ios.client = None; a.ios.once = false; a.ios.link.clear(); }
            thread::spawn(|| { thread::sleep(Duration::from_millis(1500)); maybe_apply_update(); });
        }
        "needhevc" => { app().ios.need_hevc = true; show_win(); }
        _ => return,
    }
    push();
}
fn one_line(v: &Value) -> String { s_of(v).replace(['\r', '\n'], " ") }

// ---------- buttons ----------
fn add(a: &mut App, key: &str, kind: &str) {
    a.cfg["phones"][key] = json!({ "name": kind, "model": kind, "autoMirror": true, "settings": default_settings(), "cam": default_cam() });
    if let Some(id) = key.strip_prefix("ios:") { if a.devices.contains_key(key) { a.cfg["phones"][key]["usbId"] = json!(id); } }
    let mut o = order(a); o.retain(|x| x != key); o.insert(0, key.to_string()); a.cfg["order"] = json!(o);
    let mut ig = ignored(a); ig.retain(|x| x != key); a.cfg["ignored"] = json!(ig);
}
pub fn save(key: &str) {
    { let mut a = app(); let kind = a.devices.get(key).map(|d| d.model.clone()).unwrap_or("iPhone".into()); add(&mut a, key, &kind); save_cfg(&a); }
    ensure();
}
/// "Add iPhone" without a cable
pub fn add_wifi() {
    { let mut a = app(); let k = "ios:wifi".to_string(); if a.cfg["phones"].get(&k).is_none() { add(&mut a, &k, "iPhone"); save_cfg(&a); } }
    ensure();
    push();
}
pub fn start(_serial: &str) { app().ios.once = true; ensure(); push(); }
pub fn stop(serial: &str) {
    let mut a = app();
    a.ios.once = false;
    if a.ios.client.as_deref() == Some(serial) { send(&mut a, "stop"); a.ios.client = None; }
    drop(a);
    ensure();
    push();
}
pub fn quit() { let mut a = app(); send(&mut a, "quit"); a.ios.input = None; }
pub fn settings_changed(serial: &str) {
    let mut a = app();
    let p = a.cfg["phones"][serial].clone();
    let s = &p["settings"];
    let live = a.ios.client.as_deref() == Some(serial);
    let on = |b: bool| if b { "1" } else { "0" };
    if live || a.ios.client.is_none() {
        for l in [format!("title {}", one_line(&p["name"])), format!("ontop {}", on(s["onTop"] == true)), format!("borderless {}", on(s["borderless"] == true)),
            format!("fullscreen {}", on(s["fullscreen"] == true)), format!("audio {}", on(s["audio"] != "phone")), cfg_line(&p)] { send(&mut a, &l); }
    }
}
