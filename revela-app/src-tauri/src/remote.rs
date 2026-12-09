//! The arrivals folder and the phone page.
//!
//! A watcher reads each new photo in the arrivals folder, and a small web
//! server lets the iPhone rate and pick them. No Tauri here: the app passes in
//! a `notify` callback, so this module can be tested on its own.
use crate::raw::{analyze_file, cache_key, clean_seg, is_photo, walk, Analysis};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::Read;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tiny_http::{Header, Request, Response, Server};

const PAGE: &str = include_str!("../../src/remote.html");
const ICON: &[u8] = include_bytes!("../icons/128x128@2x.png");
const SHARE_JS: &str = include_str!("../../src/share.js");
const FONT_DISP: &[u8] = include_bytes!("../../src/fonts/InterTight.woff2");
const FONT_MONO: &[u8] = include_bytes!("../../src/fonts/JetBrainsMono.woff2");

/// The photographer's logo for the share card, PNG or JPEG.
pub fn logo_kind(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else {
        None
    }
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Config {
    pub folder: String,
    pub remote: bool,
    pub port: u16,
    pub pin: String,
    pub keep_awake: bool,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Mark {
    pub rating: i32,
    pub pick: bool,
    pub rej: bool,
    pub done: bool,
    pub color: Option<u8>, // Lightroom label: 0 red, 1 yellow, 2 green, 3 blue, 4 purple
    pub caption: String,
}

#[derive(Serialize, Clone)]
pub struct Photo {
    pub id: String,
    pub path: String,
    pub name: String,
    pub size: u64,
    pub modified: i64,
    pub analysis: Analysis,
    #[serde(flatten)]
    pub mark: Mark,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Stored {
    marks: HashMap<String, Mark>,
    tokens: Vec<String>,
}

#[derive(Default)]
struct State {
    cfg: Config,
    photos: Vec<Photo>,
    stored: Stored,
    version: u64,
    seen: HashMap<String, (u64, i64)>,
    importing: bool,
    last_import: Option<Value>,
    failed_pins: Vec<Instant>,
    server_error: Option<String>,
}

pub type Notify = Box<dyn Fn(&str, Value) + Send + Sync>;

pub struct Hub {
    state: Mutex<State>,
    cache: PathBuf,
    store: PathBuf,
    notify: Notify,
    server: Mutex<Option<(u16, Arc<Server>)>>,
}

fn now_ms(t: std::time::SystemTime) -> i64 {
    t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn random_hex() -> String {
    let mut s = String::new();
    for _ in 0..4 {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(Instant::now().elapsed().as_nanos() ^ std::process::id() as u128);
        s.push_str(&format!("{:016x}", h.finish()));
    }
    s
}

/// A six-digit PIN.
pub fn new_pin() -> String {
    let mut h = RandomState::new().build_hasher();
    h.write_u64(now_ms(std::time::SystemTime::now()) as u64);
    format!("{:06}", h.finish() % 1_000_000)
}

impl Hub {
    pub fn new(cache: PathBuf, store: PathBuf, notify: Notify) -> Arc<Hub> {
        let stored: Stored = fs::read_to_string(&store).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Arc::new(Hub {
            state: Mutex::new(State { stored, ..Default::default() }),
            cache,
            store,
            notify,
            server: Mutex::new(None),
        })
    }

    fn save(&self, st: &State) {
        if let Ok(s) = serde_json::to_string(&st.stored) {
            let tmp = self.store.with_extension("tmp");
            if fs::write(&tmp, s).is_ok() {
                let _ = fs::rename(tmp, &self.store);
            }
        }
    }

    fn changed(&self, st: &mut State, what: &str) {
        st.version += 1;
        (self.notify)("inbox", json!({ "what": what, "version": st.version }));
    }

    /* ------------------------------------------------------------ config */

    pub fn configure(self: &Arc<Self>, cfg: Config) {
        let restart;
        {
            let mut st = self.state.lock().unwrap();
            if st.cfg.folder != cfg.folder {
                st.photos.clear();
                st.seen.clear();
                self.changed(&mut st, "folder");
            }
            restart = st.cfg.remote != cfg.remote || st.cfg.port != cfg.port;
            st.cfg = cfg.clone();
        }
        let running = self.server.lock().unwrap().is_some();
        if restart || (cfg.remote && !running) {
            self.restart_server();
        }
    }

    pub fn config(&self) -> Config {
        self.state.lock().unwrap().cfg.clone()
    }

    pub fn server_error(&self) -> Option<String> {
        self.state.lock().unwrap().server_error.clone()
    }

    /* ----------------------------------------------------------- watcher */

    /// Reads the arrivals folder every few seconds. A file is read once its
    /// size and date have stayed the same for one round, so photos still
    /// being copied or synced are left alone.
    pub fn watch(self: &Arc<Self>) {
        let hub = self.clone();
        std::thread::spawn(move || loop {
            hub.scan_once();
            keep_awake(hub.config().keep_awake && !hub.config().folder.is_empty());
            std::thread::sleep(Duration::from_secs(4));
        });
    }

    pub fn scan_once(&self) {
        let folder = self.config().folder;
        if folder.is_empty() || !Path::new(&folder).is_dir() {
            return;
        }
        let mut files = Vec::new();
        walk(Path::new(&folder), &mut files, 0);
        let present: std::collections::HashSet<String> = files.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        {
            let mut st = self.state.lock().unwrap();
            let before = st.photos.len();
            st.photos.retain(|p| present.contains(&p.path));
            if st.photos.len() != before {
                self.changed(&mut st, "removed");
            }
        }
        let mut fresh = Vec::new();
        for p in files {
            let path = p.to_string_lossy().into_owned();
            let Ok(m) = fs::metadata(&p) else { continue };
            let sig = (m.len(), m.modified().map(now_ms).unwrap_or(0));
            let mut st = self.state.lock().unwrap();
            if st.photos.iter().any(|x| x.path == path) || st.cfg.folder != folder {
                continue;
            }
            let stable = st.seen.get(&path) == Some(&sig) && sig.0 > 0;
            st.seen.insert(path.clone(), sig);
            if stable {
                fresh.push((p, path, sig));
            }
        }
        for (p, path, (size, modified)) in fresh {
            let Ok(analysis) = analyze_file(&self.cache, &path, size, modified) else { continue };
            let mut st = self.state.lock().unwrap();
            if st.cfg.folder != folder || st.photos.iter().any(|x| x.path == path) {
                continue;
            }
            let mark = st.stored.marks.get(&path).cloned().unwrap_or_default();
            st.photos.push(Photo {
                id: cache_key(&path, size, modified),
                name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                path,
                size,
                modified,
                analysis,
                mark,
            });
            st.photos.sort_by(|a, b| sort_key(a).cmp(&sort_key(b)));
            self.changed(&mut st, "added");
        }
    }

    /* ------------------------------------------------------------- marks */

    /// Photos still waiting to be imported.
    pub fn list(&self) -> Vec<Photo> {
        self.state.lock().unwrap().photos.iter().filter(|p| !p.mark.done).cloned().collect()
    }

    pub fn set_mark(&self, key: &str, rating: i32, pick: bool, rej: bool, color: Option<u8>, caption: Option<String>) -> bool {
        let mut st = self.state.lock().unwrap();
        let Some(i) = st.photos.iter().position(|p| p.path == key || p.id == key) else { return false };
        let m = &mut st.photos[i].mark;
        m.rating = rating.clamp(0, 5);
        m.pick = pick;
        m.rej = rej;
        m.color = color.filter(|c| *c < 5);
        if let Some(c) = caption {
            m.caption = c.chars().take(2000).collect();
        }
        let (path, mark) = (st.photos[i].path.clone(), st.photos[i].mark.clone());
        st.stored.marks.insert(path, mark);
        self.save(&st);
        self.changed(&mut st, "mark");
        true
    }

    pub fn set_done(&self, paths: &[String]) {
        let mut st = self.state.lock().unwrap();
        for p in paths {
            if let Some(x) = st.photos.iter_mut().find(|x| &x.path == p) {
                x.mark.done = true;
            }
            st.stored.marks.entry(p.clone()).or_default().done = true;
        }
        self.save(&st);
        self.changed(&mut st, "done");
    }

    pub fn import_finished(&self, summary: Value) {
        let mut st = self.state.lock().unwrap();
        st.importing = false;
        st.last_import = Some(summary);
        self.changed(&mut st, "imported");
    }

    /* ------------------------------------------------------------ server */

    pub fn restart_server(self: &Arc<Self>) {
        if let Some((_, s)) = self.server.lock().unwrap().take() {
            s.unblock();
        }
        let cfg = self.config();
        self.state.lock().unwrap().server_error = None;
        if !cfg.remote {
            return;
        }
        let port = if cfg.port == 0 { 8737 } else { cfg.port };
        match Server::http(("0.0.0.0", port)) {
            Ok(s) => {
                let s = Arc::new(s);
                *self.server.lock().unwrap() = Some((port, s.clone()));
                let hub = self.clone();
                std::thread::spawn(move || {
                    for req in s.incoming_requests() {
                        let hub = hub.clone();
                        std::thread::spawn(move || hub.handle(req));
                    }
                });
            }
            Err(e) => {
                self.state.lock().unwrap().server_error = Some(format!("Não consegui abrir a porta {port}: {e}"));
            }
        }
    }

    fn handle(&self, mut req: Request) {
        let ip = req.remote_addr().map(|a| a.ip());
        if !ip.map(allowed_ip).unwrap_or(false) {
            let _ = req.respond(Response::from_string("teexj.raw: acesso só pela rede de casa ou pelo Tailscale.").with_status_code(403));
            return;
        }
        let url = req.url().to_string();
        let path = url.split('?').next().unwrap_or("").to_string();
        let method = req.method().as_str().to_string();
        let authed = self.authed(&req);
        let res = match (method.as_str(), path.as_str()) {
            ("GET", "/") => html(PAGE),
            ("GET", "/icon.png") => bytes(ICON.to_vec(), "image/png", true),
            ("GET", "/share.js") => text(SHARE_JS, "text/javascript; charset=utf-8"),
            ("GET", "/fonts/InterTight.woff2") => bytes(FONT_DISP.to_vec(), "font/woff2", true),
            ("GET", "/fonts/JetBrainsMono.woff2") => bytes(FONT_MONO.to_vec(), "font/woff2", true),
            ("GET", "/manifest.json") => text(
                r##"{"name":"teexj.raw","short_name":"teexj.raw","display":"standalone","background_color":"#121211","theme_color":"#121211","start_url":"/","icons":[{"src":"/icon.png","sizes":"256x256","type":"image/png"}]}"##,
                "application/manifest+json",
            ),
            ("POST", "/api/login") => self.login(&mut req),
            (_, p) if p.starts_with("/api/") || p.starts_with("/img/") => {
                if !authed {
                    status(401, "PIN em falta")
                } else {
                    self.api(&method, &path, &url, &mut req)
                }
            }
            _ => status(404, "Não existe"),
        };
        let _ = req.respond(res);
    }

    fn authed(&self, req: &Request) -> bool {
        let tokens = self.state.lock().unwrap().stored.tokens.clone();
        req.headers()
            .iter()
            .filter(|h| h.field.equiv("Cookie"))
            .flat_map(|h| h.value.as_str().split(';').map(|s| s.trim().to_string()).collect::<Vec<_>>())
            .any(|c| c.strip_prefix("revela=").map(|t| tokens.iter().any(|x| x == t)).unwrap_or(false))
    }

    fn login(&self, req: &mut Request) -> Resp {
        let body = read_body(req);
        let pin = serde_json::from_str::<Value>(&body).ok().and_then(|v| v["pin"].as_str().map(|s| s.trim().to_string())).unwrap_or_default();
        let mut st = self.state.lock().unwrap();
        st.failed_pins.retain(|t| t.elapsed() < Duration::from_secs(300));
        if st.failed_pins.len() >= 5 {
            return status(429, "Demasiadas tentativas. Espera 5 minutos.");
        }
        if st.cfg.pin.len() < 4 || pin != st.cfg.pin {
            st.failed_pins.push(Instant::now());
            return status(403, "PIN errado");
        }
        let token = random_hex();
        st.stored.tokens.push(token.clone());
        if st.stored.tokens.len() > 10 {
            st.stored.tokens.remove(0);
        }
        self.save(&st);
        json_resp(&json!({"ok": true})).with_header(
            Header::from_bytes(&b"Set-Cookie"[..], format!("revela={token}; Path=/; Max-Age=31536000; HttpOnly; SameSite=Strict").as_bytes()).unwrap(),
        )
    }

    fn api(&self, method: &str, path: &str, url: &str, req: &mut Request) -> Resp {
        match (method, path) {
            ("GET", "/api/upload") | ("POST", "/api/upload") => self.upload(method, url, req),
            ("GET", "/api/logo") => match fs::read(self.logo_path()) {
                Ok(b) => match logo_kind(&b) {
                    Some(ct) => bytes(b, ct, false),
                    None => status(404, "Sem logótipo"),
                },
                Err(_) => status(404, "Sem logótipo"),
            },
            ("POST", "/api/logo") => {
                let mut b = Vec::new();
                let _ = req.as_reader().take(6 * 1024 * 1024 + 1).read_to_end(&mut b);
                if b.len() > 6 * 1024 * 1024 {
                    return status(413, "O logótipo tem de ter menos de 6 MB.");
                }
                if logo_kind(&b).is_none() {
                    return status(415, "O logótipo tem de ser PNG ou JPEG.");
                }
                match fs::write(self.logo_path(), &b) {
                    Ok(_) => {
                        (self.notify)("logo", json!({}));
                        json_resp(&json!({ "ok": true }))
                    }
                    Err(e) => status(500, &format!("Não consegui guardar: {e}")),
                }
            }
            ("DELETE", "/api/logo") => {
                let _ = fs::remove_file(self.logo_path());
                (self.notify)("logo", json!({}));
                json_resp(&json!({ "ok": true }))
            }
            ("GET", "/api/library") => {
                let lib = self.library();
                let events: Vec<Value> = lib["events"].as_array().cloned().unwrap_or_default().into_iter().map(|e| {
                    json!({ "id": e["id"], "name": e["name"], "date": e["date"], "n": e["n"],
                            "cover": e["cover"].as_str().map(|c| !c.is_empty()).unwrap_or(false) })
                }).collect();
                json_resp(&json!({ "events": events, "photos": lib["photos"] }))
            }
            ("GET", p) if p.starts_with("/api/cover/") => {
                let id: i64 = p.trim_start_matches("/api/cover/").parse().unwrap_or(-1);
                let lib = self.library();
                let cover = lib["events"].as_array().and_then(|a| a.iter().find(|e| e["id"].as_i64() == Some(id)))
                    .and_then(|e| e["cover"].as_str()).map(PathBuf::from);
                // only the app's own preview cache is ever served
                match cover.filter(|c| c.starts_with(&self.cache)).and_then(|c| fs::read(c).ok()) {
                    Some(b) => bytes(b, "image/jpeg", true),
                    None => status(404, "Sem capa"),
                }
            }
            ("GET", "/api/state") => {
                let since: u64 = url.split("since=").nth(1).and_then(|s| s.split('&').next()).and_then(|s| s.parse().ok()).unwrap_or(u64::MAX);
                let st = self.state.lock().unwrap();
                if since == st.version {
                    return json_resp(&json!({"version": st.version, "same": true}));
                }
                let list: Vec<&Photo> = st.photos.iter().filter(|p| !p.mark.done).collect();
                let mut sharp: Vec<f64> = list.iter().filter_map(|p| p.analysis.sharp).collect();
                sharp.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let med = sharp.get(sharp.len() / 2).copied().unwrap_or(0.0);
                let photos: Vec<Value> = list
                    .iter()
                    .map(|p| {
                        let m = &p.analysis.meta;
                        let score = p.analysis.sharp.filter(|_| med > 0.0).map(|s| ((s / med) * 50.0).min(100.0).round());
                        json!({
                            "id": p.id, "name": p.name,
                            "date": if m.date.is_empty() { local_key(p.modified) } else { m.date.clone() },
                            "cam": cam_name(&m.make, &m.model), "lens": m.lens, "iso": m.iso, "f": m.f, "ss": m.ss, "fl": m.fl.round(),
                            "score": score, "blur": p.analysis.sharp.map(|s| med > 0.0 && s < med * 0.35).unwrap_or(false),
                            "preview": p.analysis.preview.is_some(),
                            "rating": p.mark.rating, "pick": p.mark.pick, "rej": p.mark.rej,
                            "color": p.mark.color, "caption": p.mark.caption
                        })
                    })
                    .collect();
                json_resp(&json!({
                    "version": st.version, "photos": photos, "folder": !st.cfg.folder.is_empty(),
                    "importing": st.importing, "lastImport": st.last_import
                }))
            }
            ("POST", "/api/mark") => {
                let v: Value = serde_json::from_str(&read_body(req)).unwrap_or(Value::Null);
                let ok = self.set_mark(
                    v["id"].as_str().unwrap_or(""),
                    v["rating"].as_i64().unwrap_or(0) as i32,
                    v["pick"].as_bool().unwrap_or(false),
                    v["rej"].as_bool().unwrap_or(false),
                    v["color"].as_u64().filter(|c| *c < 5).map(|c| c as u8),
                    v["caption"].as_str().map(String::from),
                );
                if ok { json_resp(&json!({"ok": true})) } else { status(404, "Foto já não está na pasta de chegada") }
            }
            ("POST", "/api/import") => {
                let v: Value = serde_json::from_str(&read_body(req)).unwrap_or(Value::Null);
                let name: String = v["name"].as_str().unwrap_or("").chars().take(120).collect();
                let mut st = self.state.lock().unwrap();
                if st.importing {
                    return status(409, "Já está a importar");
                }
                st.importing = true;
                self.changed(&mut st, "importing");
                drop(st);
                (self.notify)("remote-import", json!({ "name": name }));
                json_resp(&json!({"ok": true}))
            }
            ("GET", p) if p.starts_with("/img/") => {
                let mut parts = p.trim_start_matches("/img/").split('/');
                let (id, size) = (parts.next().unwrap_or(""), parts.next().unwrap_or("t"));
                let preview = {
                    let st = self.state.lock().unwrap();
                    st.photos.iter().find(|x| x.id == id).and_then(|x| x.analysis.preview.clone())
                };
                match preview.and_then(|pv| self.sized(&pv, id, size)) {
                    Some(b) => bytes(b, "image/jpeg", true),
                    None => status(404, "Sem imagem"),
                }
            }
            _ => status(404, "Não existe"),
        }
    }

    /// A small copy of the cached preview for the phone: 480 px thumbnails, 1400 px to look at.
    fn sized(&self, preview: &str, id: &str, size: &str) -> Option<Vec<u8>> {
        let (px, q) = if size == "m" { (1400, 78) } else { (480, 70) };
        let out = self.cache.join(format!("{id}-{px}.jpg"));
        if let Ok(b) = fs::read(&out) {
            return Some(b);
        }
        let img = image::open(preview).ok()?.resize(px, px, image::imageops::FilterType::Triangle);
        crate::raw::save_jpeg(&img, &out, q).ok()?;
        fs::read(&out).ok()
    }
}

fn sort_key(p: &Photo) -> (String, String) {
    let d = &p.analysis.meta.date;
    (if d.is_empty() { local_key(p.modified) } else { d.clone() }, p.name.clone())
}

/// Same "YYYY-MM-DDTHH:MM:SS" form as EXIF dates, from a file time (UTC; only used when EXIF has none).
fn local_key(ms: i64) -> String {
    let s = ms / 1000;
    let (days, rem) = (s.div_euclid(86400), s.rem_euclid(86400));
    let (y, m, d) = civil(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

pub fn cam_name(make: &str, model: &str) -> String {
    let mk = make.split(' ').next().unwrap_or("");
    if model.is_empty() {
        return mk.to_string();
    }
    if model.to_lowercase().starts_with(&mk.to_lowercase()) { model.to_string() } else { format!("{mk} {model}").trim().to_string() }
}

/// Only the home network and Tailscale may reach the page.
pub fn allowed_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            v.is_loopback() || v.is_private() || v.is_link_local() || (o[0] == 100 && (64..128).contains(&o[1]))
        }
        IpAddr::V6(v) => {
            if let Some(v4) = v.to_ipv4_mapped() {
                return allowed_ip(IpAddr::V4(v4));
            }
            let s = v.segments();
            v.is_loopback() || (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80
        }
    }
}

fn keep_awake(on: bool) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
        SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
    }
    #[cfg(not(windows))]
    let _ = on;
}

/* ---------------------------------------------------------------- upload */

/// Largest photo the phone may send, and largest piece per request.
const MAX_FILE: u64 = 400 * 1024 * 1024;
const MAX_CHUNK: u64 = 16 * 1024 * 1024;

fn query(url: &str, key: &str) -> Option<String> {
    let q = url.split_once('?')?.1;
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| pct_decode(v))
    })
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Hub {
    /// The PC app's library (events and per-photo stats), saved next to inbox.json.
    pub fn logo_path(&self) -> PathBuf {
        self.store.with_file_name("logo.img")
    }

    fn library(&self) -> Value {
        fs::read_to_string(self.store.with_file_name("library.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| json!({ "events": [], "photos": [] }))
    }

    /// Resumable upload into the arrivals folder. GET says how much of the
    /// file the PC already has; POST appends one piece at that offset. When the
    /// last piece lands the file moves into the folder and the watcher reads it.
    fn upload(&self, method: &str, url: &str, req: &mut Request) -> Resp {
        let folder = self.config().folder;
        if folder.is_empty() || !Path::new(&folder).is_dir() {
            return status(409, "Escolhe a pasta de chegada no PC (Definições).");
        }
        let raw_name = query(url, "name").unwrap_or_default();
        let base = raw_name.rsplit(['/', '\\']).next().unwrap_or("");
        let name = clean_seg(base);
        if name.is_empty() || name.starts_with('.') || !is_photo(Path::new(&name)) {
            return status(415, "Só aceito fotos (JPEG, CR3, CR2…).");
        }
        let size: u64 = query(url, "size").and_then(|s| s.parse().ok()).unwrap_or(0);
        if size == 0 || size > MAX_FILE {
            return status(413, "Tamanho do ficheiro inválido.");
        }
        let folder = PathBuf::from(folder);
        let final_path = folder.join(&name);
        if fs::metadata(&final_path).map(|m| m.len() == size).unwrap_or(false) {
            return json_resp(&json!({ "offset": size, "done": true, "already": true }));
        }
        let parts = folder.join(".revela-envio");
        if let Err(e) = fs::create_dir_all(&parts) {
            return status(500, &format!("Não consegui escrever na pasta de chegada: {e}"));
        }
        let part = parts.join(format!("{name}.{size}.part"));
        let have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if method == "GET" {
            return json_resp(&json!({ "offset": have, "done": false }));
        }
        let offset: u64 = query(url, "offset").and_then(|s| s.parse().ok()).unwrap_or(u64::MAX);
        if offset != have {
            return json_resp(&json!({ "offset": have, "error": "posição errada" })).with_status_code(409);
        }
        let mut buf = Vec::new();
        if let Err(e) = req.as_reader().take(MAX_CHUNK + 1).read_to_end(&mut buf) {
            return status(400, &format!("A ligação caiu a meio: {e}"));
        }
        if buf.is_empty() || buf.len() as u64 > MAX_CHUNK || have + buf.len() as u64 > size {
            return status(400, "Pedaço com tamanho errado.");
        }
        let write = || -> std::io::Result<()> {
            use std::io::Write;
            let mut f = fs::OpenOptions::new().create(true).append(true).open(&part)?;
            f.write_all(&buf)?;
            f.sync_data()
        };
        if let Err(e) = write() {
            return status(500, &format!("Não consegui gravar no PC: {e}"));
        }
        let now = have + buf.len() as u64;
        if now < size {
            return json_resp(&json!({ "offset": now, "done": false }));
        }
        // complete: never overwrite a different photo with the same name
        let (stem, ext) = match name.rsplit_once('.') {
            Some((a, b)) => (a.to_string(), b.to_string()),
            None => (name.clone(), String::new()),
        };
        let mut target = final_path;
        let mut n = 1;
        while target.exists() {
            target = folder.join(format!("{stem}_{n}.{ext}"));
            n += 1;
        }
        if let Err(e) = fs::rename(&part, &target) {
            return status(500, &format!("Não consegui acabar o ficheiro: {e}"));
        }
        json_resp(&json!({ "offset": size, "done": true }))
    }
}

/* ------------------------------------------------------------- responses */

type Resp = Response<std::io::Cursor<Vec<u8>>>;

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap()
}
fn bytes(b: Vec<u8>, ct: &str, cache: bool) -> Resp {
    let r = Response::from_data(b).with_header(header("Content-Type", ct));
    if cache { r.with_header(header("Cache-Control", "private, max-age=604800")) } else { r.with_header(header("Cache-Control", "no-store")) }
}
fn text(s: &str, ct: &str) -> Resp {
    bytes(s.as_bytes().to_vec(), ct, false)
}
fn html(s: &str) -> Resp {
    text(s, "text/html; charset=utf-8")
}
fn json_resp(v: &Value) -> Resp {
    text(&v.to_string(), "application/json")
}
fn status(code: u16, msg: &str) -> Resp {
    json_resp(&json!({ "error": msg })).with_status_code(code)
}
fn read_body(req: &mut Request) -> String {
    let mut s = String::new();
    let _ = req.as_reader().take(64 * 1024).read_to_string(&mut s);
    s
}
