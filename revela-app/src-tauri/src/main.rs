// Revela: importar, escolher e organizar fotos RAW (uso pessoal).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use base64::Engine;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

mod raw;
mod remote;
use remote::Hub;
use std::sync::Arc;
use raw::{analyze_file, walk, cache_key, err, find_jpegs, orient, save_jpeg, xmp, clean_seg, Meta2, Analysis, Res};

#[derive(Serialize)]
struct Listed {
    path: String,
    name: String,
    size: u64,
    modified: i64,
}

fn millis(t: std::time::SystemTime) -> i64 {
    t.duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[tauri::command]
async fn list_photos(dir: String) -> Res<Vec<Listed>> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut v = Vec::new();
        walk(Path::new(&dir), &mut v, 0);
        let mut out: Vec<Listed> = v
            .into_iter()
            .filter_map(|p| {
                let m = fs::metadata(&p).ok()?;
                Some(Listed {
                    name: p.file_name()?.to_string_lossy().into_owned(),
                    size: m.len(),
                    modified: m.modified().map(millis).unwrap_or(0),
                    path: p.to_string_lossy().into_owned(),
                })
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    })
    .await
    .map_err(err)
}

fn cache_dir(app: &AppHandle) -> Res<PathBuf> {
    let d = app.path().app_cache_dir().map_err(err)?.join("previews");
    fs::create_dir_all(&d).map_err(err)?;
    Ok(d)
}

#[tauri::command]
async fn analyze(app: AppHandle, path: String, size: u64, modified: i64) -> Res<Analysis> {
    let dir = cache_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || analyze_file(&dir, &path, size, modified))
        .await
        .map_err(err)?
}

/// Full-size embedded JPEG, for comparing and the full-screen view.
#[tauri::command]
async fn full_preview(app: AppHandle, path: String, size: u64, modified: i64, rot: u32) -> Res<Option<String>> {
    let dir = cache_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let dest = dir.join(format!("{}-full.jpg", cache_key(&path, size, modified)));
        if dest.exists() {
            return Ok(Some(dest.to_string_lossy().into_owned()));
        }
        let buf = fs::read(&path).map_err(err)?;
        let Some(j) = find_jpegs(&buf).into_iter().max_by_key(|j| j.w * j.h) else { return Ok(None) };
        let bytes = &buf[j.off..j.off + j.len];
        if rot <= 1 {
            fs::write(&dest, bytes).map_err(err)?;
        } else {
            let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg).map_err(err)?;
            save_jpeg(&orient(img, rot), &dest, 92)?;
        }
        Ok(Some(dest.to_string_lossy().into_owned()))
    })
    .await
    .map_err(err)?
}

/// Cached previews as data URLs, so the share image's canvas stays exportable.
#[tauri::command]
async fn preview_data_url(app: AppHandle, path: String) -> Res<String> {
    let dir = cache_dir(&app)?;
    let p = PathBuf::from(&path);
    if !p.starts_with(&dir) {
        return Err("caminho fora da cache".into());
    }
    let b = fs::read(p).map_err(err)?;
    Ok(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
}

/* ---------------------------------------------------------------- import */

#[derive(Deserialize)]
struct Item {
    path: String,
    name: String,
    date: String, // YYYY-MM-DD...
    #[serde(default)]
    dir: String, // folder below the destination, segments split by \ or /
    #[serde(default)]
    file: String, // new file name without extension; empty keeps the original
    #[serde(default)]
    meta: Meta2,
}

#[derive(Serialize, Clone)]
struct Progress {
    done: usize,
    total: usize,
    name: String,
}

#[derive(Serialize)]
struct ImportResult {
    copied: usize,
    skipped: usize,
    errors: Vec<String>,
    folders: Vec<String>,
}

fn folder_for(it: &Item, dest: &Path) -> Res<PathBuf> {
    let mut folder = dest.to_path_buf();
    let segs: Vec<String> = it.dir.split(['\\', '/']).map(clean_seg).filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        let d = &it.date;
        if d.len() < 10 {
            return Err(format!("{}: data desconhecida", it.name));
        }
        folder = folder.join(&d[0..4]).join(format!("{}-{}-{}", &d[8..10], &d[5..7], &d[0..4]));
    } else {
        for s in segs {
            folder.push(s);
        }
    }
    Ok(folder)
}

/// Copies one file to `folder`, verified. Returns (already there, final path).
fn put(src: &Path, src_len: u64, folder: &Path, stem: &str, ext: &str, label: &str) -> Res<(bool, PathBuf)> {
    fs::create_dir_all(folder).map_err(|e| format!("{label}: não consegui criar {} ({e})", folder.display()))?;
    let name = |n: usize| if n == 0 { format!("{stem}.{ext}") } else { format!("{stem}_{n}.{ext}") };
    let mut n = 0;
    let mut target = folder.join(name(0));
    while target.exists() {
        if fs::metadata(&target).map(|m| m.len()).unwrap_or(0) == src_len {
            return Ok((true, target)); // the same photo was already imported
        }
        n += 1;
        target = folder.join(name(n));
    }
    fs::copy(src, &target).map_err(|e| format!("{label}: {e}"))?;
    if fs::metadata(&target).map(|m| m.len()).unwrap_or(0) != src_len {
        let _ = fs::remove_file(&target);
        return Err(format!("{label}: a cópia ficou incompleta em {}", folder.display()));
    }
    Ok((false, target))
}

fn import_one(it: &Item, dest: &Path, backup: Option<&Path>, mv: bool) -> Res<(bool, PathBuf)> {
    let src = Path::new(&it.path);
    let src_len = fs::metadata(src).map_err(|e| format!("{}: {e}", it.name))?.len();
    let orig = Path::new(&it.name);
    let ext = orig.extension().and_then(|s| s.to_str()).unwrap_or("").to_string();
    let stem = Some(clean_seg(&it.file)).filter(|s| !s.is_empty()).unwrap_or_else(|| orig.file_stem().and_then(|s| s.to_str()).unwrap_or("foto").to_string());
    let folder = folder_for(it, dest)?;
    let is_jpeg = ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg");
    let side = if is_jpeg { None } else { Some(xmp(&it.meta)) };
    let (skipped, target) = put(src, src_len, &folder, &stem, &ext, &it.name)?;
    if let Some(x) = &side {
        fs::write(target.with_extension("xmp"), x).map_err(|e| format!("{}: .xmp ({e})", it.name))?;
    }
    if let Some(b) = backup {
        let bf = folder_for(it, b)?;
        let (_, bt) = put(src, src_len, &bf, &stem, &ext, &format!("{} (cópia de segurança)", it.name))?;
        if let Some(x) = &side {
            fs::write(bt.with_extension("xmp"), x).map_err(|e| format!("{} (cópia de segurança): .xmp ({e})", it.name))?;
        }
    }
    if mv && !skipped {
        fs::remove_file(src).map_err(|e| format!("{}: copiada mas não apagada do cartão ({e})", it.name))?;
    }
    Ok((skipped, folder))
}

#[tauri::command]
async fn import_photos(app: AppHandle, items: Vec<Item>, dest: String, backup: Option<String>, mode: String) -> Res<ImportResult> {
    tauri::async_runtime::spawn_blocking(move || {
        let dest = PathBuf::from(dest);
        let backup = backup.filter(|b| !b.trim().is_empty()).map(PathBuf::from);
        let mv = mode == "move";
        let total = items.len();
        let mut r = ImportResult { copied: 0, skipped: 0, errors: vec![], folders: vec![] };
        for (i, it) in items.iter().enumerate() {
            let _ = app.emit("import-progress", Progress { done: i, total, name: it.name.clone() });
            match import_one(it, &dest, backup.as_deref(), mv) {
                Ok((skipped, folder)) => {
                    if skipped { r.skipped += 1 } else { r.copied += 1 }
                    let f = folder.to_string_lossy().into_owned();
                    if !r.folders.contains(&f) {
                        r.folders.push(f);
                    }
                }
                Err(e) => r.errors.push(e),
            }
        }
        let _ = app.emit("import-progress", Progress { done: total, total, name: String::new() });
        r
    })
    .await
    .map_err(err)
}

/* ------------------------------------------------------------ the card */

#[derive(Default)]
struct Cards(Mutex<Vec<Card>>);

#[derive(Serialize, Clone, PartialEq)]
struct Card {
    root: String,
    dcim: String,
    count: usize,
}

#[cfg(windows)]
fn scan_cards() -> Vec<Card> {
    let mut out = vec![];
    for l in b'D'..=b'Z' {
        let root = format!("{}:\\", l as char);
        let dcim = PathBuf::from(&root).join("DCIM");
        if dcim.is_dir() {
            let mut v = vec![];
            walk(&dcim, &mut v, 0);
            out.push(Card { root, dcim: dcim.to_string_lossy().into_owned(), count: v.len() });
        }
    }
    out
}

#[cfg(not(windows))]
fn scan_cards() -> Vec<Card> {
    vec![]
}

fn watch_cards(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last: Vec<String> = vec![];
        loop {
            let now = scan_cards();
            let roots: Vec<String> = now.iter().map(|c| c.root.clone()).collect();
            if roots != last {
                last = roots;
                if let Some(s) = app.try_state::<Cards>() {
                    *s.0.lock().unwrap() = now.clone();
                }
                let _ = app.emit("cards", now);
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

#[tauri::command]
fn cards(state: State<Cards>) -> Vec<Card> {
    state.0.lock().unwrap().clone()
}

#[tauri::command]
async fn eject(root: String) -> Res<()> {
    let letter = root.chars().next().filter(|c| c.is_ascii_alphabetic()).ok_or("unidade inválida")?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let script = format!("(New-Object -ComObject Shell.Application).Namespace(17).ParseName('{letter}:').InvokeVerb('Eject')");
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(0x0800_0000)
            .status()
            .map_err(err)?;
        std::thread::sleep(Duration::from_millis(1500));
        if PathBuf::from(format!("{letter}:\\DCIM")).exists() {
            return Err("O Windows não ejetou o cartão (pode haver um ficheiro aberto).".into());
        }
    }
    #[cfg(not(windows))]
    let _ = letter;
    Ok(())
}

/* ------------------------------------------- dialogs, storage, explorer */

#[tauri::command]
async fn pick_folder(app: AppHandle, title: String) -> Option<String> {
    app.dialog().file().set_title(title).blocking_pick_folder().map(|p| p.to_string())
}

#[tauri::command]
async fn save_png(app: AppHandle, data_url: String, name: String) -> Res<bool> {
    let Some(path) = app.dialog().file().set_title("Guardar imagem").set_file_name(&name).add_filter("PNG", &["png"]).blocking_save_file() else {
        return Ok(false);
    };
    let b64 = data_url.split(',').nth(1).ok_or("imagem inválida")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(err)?;
    fs::write(path.to_string(), bytes).map_err(err)?;
    Ok(true)
}

fn store_path(app: &AppHandle, name: &str) -> Res<PathBuf> {
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("nome inválido".into());
    }
    let d = app.path().app_data_dir().map_err(err)?;
    fs::create_dir_all(&d).map_err(err)?;
    Ok(d.join(format!("{name}.json")))
}

#[tauri::command]
fn load_json(app: AppHandle, name: String) -> Res<Option<String>> {
    Ok(fs::read_to_string(store_path(&app, &name)?).ok())
}

#[tauri::command]
fn save_json(app: AppHandle, name: String, data: String) -> Res<()> {
    let p = store_path(&app, &name)?;
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, data).map_err(err)?;
    fs::rename(tmp, p).map_err(err)
}

#[tauri::command]
async fn pick_logo(app: AppHandle, hub: State<'_, Arc<Hub>>) -> Res<bool> {
    let picked = app.dialog().file().set_title("Escolhe o teu logótipo (PNG com fundo transparente fica melhor)").add_filter("Imagem", &["png", "jpg", "jpeg"]).blocking_pick_file();
    let Some(p) = picked.and_then(|f| f.into_path().ok()) else { return Ok(false) };
    let b = fs::read(&p).map_err(err)?;
    if b.len() > 6 * 1024 * 1024 {
        return Err("O logótipo tem de ter menos de 6 MB.".into());
    }
    if remote::logo_kind(&b).is_none() {
        return Err("O logótipo tem de ser PNG ou JPEG.".into());
    }
    fs::write(hub.logo_path(), b).map_err(err)?;
    Ok(true)
}

#[tauri::command]
fn clear_logo(hub: State<Arc<Hub>>) {
    let _ = fs::remove_file(hub.logo_path());
}

#[tauri::command]
fn logo_data_url(hub: State<Arc<Hub>>) -> Option<String> {
    let b = fs::read(hub.logo_path()).ok()?;
    let ct = remote::logo_kind(&b)?;
    Some(format!("data:{ct};base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
}

#[tauri::command]
fn open_in_explorer(path: String) -> Res<()> {
    #[cfg(windows)]
    std::process::Command::new("explorer").arg(&path).spawn().map_err(err)?;
    #[cfg(not(windows))]
    let _ = path;
    Ok(())
}

/* ------------------------------------------- arrivals folder & iPhone */

#[tauri::command]
fn inbox_configure(hub: State<Arc<Hub>>, cfg: remote::Config) {
    hub.configure(cfg);
}

#[tauri::command]
fn inbox_list(hub: State<Arc<Hub>>) -> Vec<remote::Photo> {
    hub.list()
}

#[tauri::command]
fn inbox_mark(hub: State<Arc<Hub>>, path: String, rating: i32, pick: bool, rej: bool, color: Option<u8>, caption: Option<String>) -> bool {
    hub.set_mark(&path, rating, pick, rej, color, caption)
}

#[tauri::command]
fn inbox_done(hub: State<Arc<Hub>>, paths: Vec<String>) {
    hub.set_done(&paths);
}

#[tauri::command]
fn inbox_import_finished(hub: State<Arc<Hub>>, summary: serde_json::Value) {
    hub.import_finished(summary);
}

#[tauri::command]
fn new_pin() -> String {
    remote::new_pin()
}

#[derive(Serialize)]
struct RemoteInfo {
    running: bool,
    error: Option<String>,
    urls: Vec<String>,
    tailscale: bool,
}

fn tailscale_ip() -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        for exe in ["tailscale", r"C:\Program Files\Tailscale\tailscale.exe"] {
            if let Ok(o) = std::process::Command::new(exe).args(["ip", "-4"]).creation_flags(0x0800_0000).output() {
                let s = String::from_utf8_lossy(&o.stdout).trim().lines().next().unwrap_or("").to_string();
                if s.starts_with("100.") {
                    return Some(s);
                }
            }
        }
    }
    None
}

#[tauri::command]
async fn remote_info(hub: State<'_, Arc<Hub>>) -> Result<RemoteInfo, String> {
    let cfg = hub.config();
    let port = if cfg.port == 0 { 8737 } else { cfg.port };
    let mut urls = vec![];
    let ts = tauri::async_runtime::spawn_blocking(tailscale_ip).await.unwrap_or(None);
    if let Ok(name) = std::env::var("COMPUTERNAME") {
        urls.push(format!("http://{}:{port}", name.to_lowercase()));
    }
    if let Some(ip) = &ts {
        urls.push(format!("http://{ip}:{port}"));
    }
    if let Ok(s) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if s.connect("192.0.2.1:80").is_ok() {
            if let Ok(a) = s.local_addr() {
                urls.push(format!("http://{}:{port}  (só em casa)", a.ip()));
            }
        }
    }
    Ok(RemoteInfo { running: cfg.remote && hub.server_error().is_none(), error: hub.server_error(), urls, tailscale: ts.is_some() })
}

fn main() {
    #[cfg(windows)]
    unsafe {
        // No "insert a disk" pop-ups when an empty card reader is checked.
        use windows_sys::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX};
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Cards::default())
        .setup(|app| {
            watch_cards(app.handle().clone());
            let handle = app.handle().clone();
            let data = app.path().app_data_dir()?;
            fs::create_dir_all(&data)?;
            let cache = app.path().app_cache_dir()?.join("previews");
            fs::create_dir_all(&cache)?;
            let hub = Hub::new(cache, data.join("inbox.json"), Box::new(move |name, payload| {
                let _ = handle.emit(name, payload);
            }));
            hub.watch();
            app.manage(hub);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_photos,
            analyze,
            full_preview,
            preview_data_url,
            import_photos,
            cards,
            eject,
            pick_folder,
            save_png,
            load_json,
            save_json,
            open_in_explorer,
            inbox_configure,
            inbox_list,
            inbox_mark,
            inbox_done,
            inbox_import_finished,
            new_pin,
            remote_info,
            pick_logo,
            clear_logo,
            logo_data_url
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o teexj.raw");
}
