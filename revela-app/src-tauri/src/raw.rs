//! Reading RAW files: embedded JPEG previews, EXIF, sharpness, XMP sidecars.
//! No Tauri here, so it can be tested on its own.
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Bytes read from the start of a file to find metadata and the medium preview.
pub const HEAD: usize = 2 * 1024 * 1024;
pub type Res<T> = Result<T, String>;
pub fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/* ------------------------------------------------------------------ files */

pub const PHOTO_EXT: &[&str] = &[
    "cr3", "cr2", "crw", "dng", "arw", "nef", "nrw", "raf", "orf", "rw2", "jpg", "jpeg",
];



pub fn is_photo(p: &Path) -> bool {
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name.starts_with("._") {
        return false;
    }
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| PHOTO_EXT.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    if depth > 8 {
        return;
    }
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out, depth + 1);
            } else if is_photo(&p) {
                out.push(p);
            }
        }
    }
}

/* ------------------------------------------------------- embedded JPEGs */

#[derive(Clone, Copy, Debug)]
pub struct Jpeg {
    pub off: usize,
    pub len: usize,
    pub w: u32,
    pub h: u32,
}

/// Walks a JPEG's segments from its SOI to its EOI, so thumbnails nested in
/// APP1 are skipped. Lossless JPEG (SOF3, used for raw data) is refused,
/// since no browser can show it.
pub fn parse_jpeg(b: &[u8], start: usize) -> Option<Jpeg> {
    let (mut w, mut h) = (0u32, 0u32);
    let mut p = start + 2;
    'seg: loop {
        if p + 4 > b.len() || b[p] != 0xFF {
            return None;
        }
        let m = b[p + 1];
        if m == 0xFF {
            p += 1;
            continue;
        }
        if m == 0x01 || (0xD0..=0xD7).contains(&m) {
            p += 2;
            continue;
        }
        if m == 0xD8 || m == 0xD9 {
            return None;
        }
        let len = u16::from_be_bytes([b[p + 2], b[p + 3]]) as usize;
        if len < 2 {
            return None;
        }
        match m {
            0xC3 | 0xC7 | 0xCB | 0xCF => return None,
            0xC0 | 0xC1 | 0xC2 | 0xC5 | 0xC6 | 0xC9 | 0xCA | 0xCD | 0xCE if p + 9 < b.len() => {
                h = u16::from_be_bytes([b[p + 5], b[p + 6]]) as u32;
                w = u16::from_be_bytes([b[p + 7], b[p + 8]]) as u32;
            }
            _ => {}
        }
        if m == 0xDA {
            let mut q = p + 2 + len;
            while q + 1 < b.len() {
                if b[q] == 0xFF {
                    let n = b[q + 1];
                    if n == 0xD9 {
                        if w == 0 || h == 0 {
                            return None;
                        }
                        return Some(Jpeg { off: start, len: q + 2 - start, w, h });
                    }
                    if n == 0x00 || n == 0xFF || (0xD0..=0xD7).contains(&n) {
                        q += 1;
                        continue;
                    }
                    // A new marker after the scan (progressive JPEG): keep walking segments.
                    p = q;
                    continue 'seg;
                }
                q += 1;
            }
            return None;
        }
        p += 2 + len;
    }
}

pub fn find_jpegs(b: &[u8]) -> Vec<Jpeg> {
    let mut res = Vec::new();
    let mut i = 0;
    while i + 3 < b.len() {
        if b[i] == 0xFF && b[i + 1] == 0xD8 && b[i + 2] == 0xFF {
            if let Some(j) = parse_jpeg(b, i) {
                res.push(j);
                i = j.off + j.len;
                continue;
            }
        }
        i += 1;
    }
    res
}

/// The medium preview: the smallest JPEG at least 1000 px wide (Canon CR3's
/// 1620 px PRVW), or else the largest one.
pub fn pick_medium(list: &[Jpeg]) -> Option<Jpeg> {
    list.iter()
        .filter(|j| j.w.max(j.h) >= 1000)
        .min_by_key(|j| j.w * j.h)
        .or_else(|| list.iter().max_by_key(|j| j.w * j.h))
        .copied()
}

pub fn read_head(path: &Path, n: usize) -> std::io::Result<Vec<u8>> {
    let f = fs::File::open(path)?;
    let mut buf = Vec::with_capacity(n);
    f.take(n as u64).read_to_end(&mut buf)?;
    Ok(buf)
}

/* ---------------------------------------------------------------- EXIF */

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Meta {
    pub make: String,
    pub model: String,
    pub lens: String,
    pub iso: u32,
    pub f: f64,
    pub ss: f64,
    pub fl: f64,
    pub date: String,
    pub orient: u32,
}

pub fn ex_num(v: &exif::Value) -> Option<f64> {
    use exif::Value::*;
    match v {
        Rational(r) if !r.is_empty() => Some(r[0].to_f64()),
        SRational(r) if !r.is_empty() => Some(r[0].to_f64()),
        Short(s) if !s.is_empty() => Some(s[0] as f64),
        Long(s) if !s.is_empty() => Some(s[0] as f64),
        _ => None,
    }
}

pub fn ex_text(v: &exif::Value) -> Option<String> {
    if let exif::Value::Ascii(a) = v {
        let s = a.first().map(|s| String::from_utf8_lossy(s).trim_matches('\0').trim().to_string())?;
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    } else {
        None
    }
}

pub fn apply_fields(ex: &exif::Exif, m: &mut Meta) {
    for f in ex.fields() {
        if f.ifd_num != exif::In::PRIMARY {
            continue;
        }
        let v = &f.value;
        match f.tag.number() {
            0x010F if m.make.is_empty() => m.make = ex_text(v).unwrap_or_default(),
            0x0110 if m.model.is_empty() => m.model = ex_text(v).unwrap_or_default(),
            0xA434 if m.lens.is_empty() => m.lens = ex_text(v).unwrap_or_default(),
            0x8827 if m.iso == 0 => m.iso = ex_num(v).unwrap_or(0.0) as u32,
            0x829D if m.f == 0.0 => m.f = ex_num(v).unwrap_or(0.0),
            0x829A if m.ss == 0.0 => m.ss = ex_num(v).unwrap_or(0.0),
            0x920A if m.fl == 0.0 => m.fl = ex_num(v).unwrap_or(0.0),
            0x0112 if m.orient == 0 => m.orient = ex_num(v).unwrap_or(1.0) as u32,
            0x9003 if m.date.is_empty() => {
                // "2026:12:04 09:12:33" -> "2026-12-04T09:12:33"
                if let Some(t) = ex_text(v) {
                    if t.len() >= 19 {
                        m.date = format!("{}-{}-{}T{}", &t[0..4], &t[5..7], &t[8..10], &t[11..19]);
                    }
                }
            }
            _ => {}
        }
    }
}

pub fn read_tiff(buf: Vec<u8>, m: &mut Meta) {
    let r = exif::Reader::new()
        .continue_on_error(true)
        .read_raw(buf)
        .or_else(|e| e.distill_partial_result(|_| {}));
    if let Ok(ex) = r {
        apply_fields(&ex, m);
    }
}

pub fn read_jpeg_exif(buf: &[u8], m: &mut Meta) {
    let mut c = std::io::Cursor::new(buf);
    let r = exif::Reader::new()
        .continue_on_error(true)
        .read_from_container(&mut c)
        .or_else(|e| e.distill_partial_result(|_| {}));
    if let Ok(ex) = r {
        apply_fields(&ex, m);
    }
}

/// Canon CR3 keeps its EXIF as TIFF blobs in the CMT1 (IFD0) and CMT2 (Exif IFD) boxes.
pub fn read_cr3(buf: &[u8], m: &mut Meta) {
    for tag in [b"CMT1", b"CMT2"] {
        if let Some(pos) = buf.windows(4).position(|w| w == tag) {
            if pos < 4 {
                continue;
            }
            let size = u32::from_be_bytes([buf[pos - 4], buf[pos - 3], buf[pos - 2], buf[pos - 1]]) as usize;
            let end = (pos - 4).saturating_add(size).min(buf.len());
            if end > pos + 4 {
                read_tiff(buf[pos + 4..end].to_vec(), m);
            }
        }
    }
    if m.lens.is_empty() {
        // Canon's MakerNote (CMT3) always names the lens, tag 0x0095.
        if let Some(pos) = buf.windows(4).position(|w| w == b"CMT3").filter(|p| *p >= 4) {
            let size = u32::from_be_bytes([buf[pos - 4], buf[pos - 3], buf[pos - 2], buf[pos - 1]]) as usize;
            let end = (pos - 4).saturating_add(size).min(buf.len());
            if end > pos + 4 {
                m.lens = canon_lens(&buf[pos + 4..end]).unwrap_or_default();
            }
        }
    }
}

/// Tag 0x0095 (LensModel, ASCII) from a little- or big-endian TIFF-style IFD.
fn canon_lens(t: &[u8]) -> Option<String> {
    if t.len() < 8 {
        return None;
    }
    let le = &t[0..2] == b"II";
    let u16_at = |o: usize| t.get(o..o + 2).map(|b| if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) });
    let u32_at = |o: usize| t.get(o..o + 4).map(|b| if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) });
    let ifd = u32_at(4)? as usize;
    let n = u16_at(ifd)? as usize;
    for i in 0..n.min(500) {
        let e = ifd + 2 + i * 12;
        if u16_at(e)? != 0x0095 || u16_at(e + 2)? != 2 {
            continue;
        }
        let count = u32_at(e + 4)? as usize;
        let data = if count <= 4 { t.get(e + 8..e + 8 + count)? } else { let o = u32_at(e + 8)? as usize; t.get(o..o.checked_add(count)?)? };
        let s: String = String::from_utf8_lossy(data).trim_end_matches('\0').trim().to_string();
        return Some(s).filter(|s| !s.is_empty() && s != "----");
    }
    None
}

pub fn read_meta(buf: &[u8], jpegs: &[Jpeg]) -> Meta {
    let mut m = Meta::default();
    if buf.len() > 12 && &buf[4..8] == b"ftyp" {
        read_cr3(buf, &mut m);
    } else if buf.starts_with(b"II*\0") || buf.starts_with(b"MM\0*") {
        read_tiff(buf.to_vec(), &mut m);
    } else if buf.starts_with(&[0xFF, 0xD8]) {
        read_jpeg_exif(buf, &mut m);
    }
    if m.model.is_empty() {
        // e.g. Fujifilm RAF: the EXIF lives in the embedded JPEG.
        for j in jpegs {
            read_jpeg_exif(&buf[j.off..j.off + j.len], &mut m);
            if !m.model.is_empty() {
                break;
            }
        }
    }
    if m.orient == 0 {
        m.orient = 1;
    }
    m
}

/* ------------------------------------------------- previews & sharpness */

pub fn orient(img: image::DynamicImage, o: u32) -> image::DynamicImage {
    match o {
        3 => img.rotate180(),
        6 => img.rotate90(),
        8 => img.rotate270(),
        _ => img,
    }
}

/// Variance of the Laplacian on a 480 px grey copy: low means soft or shaken.
pub fn sharpness(img: &image::DynamicImage) -> f64 {
    let small = img.resize(480, 480, image::imageops::FilterType::Triangle).to_luma8();
    let (w, h) = (small.width() as usize, small.height() as usize);
    if w < 3 || h < 3 {
        return 0.0;
    }
    let g = small.as_raw();
    let (mut s, mut s2, mut n) = (0f64, 0f64, 0f64);
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            let l = 4.0 * g[i] as f64 - g[i - 1] as f64 - g[i + 1] as f64 - g[i - w] as f64 - g[i + w] as f64;
            s += l;
            s2 += l * l;
            n += 1.0;
        }
    }
    let mean = s / n;
    s2 / n - mean * mean
}

pub fn save_jpeg(img: &image::DynamicImage, path: &Path, q: u8) -> Res<()> {
    let f = fs::File::create(path).map_err(err)?;
    let mut w = std::io::BufWriter::new(f);
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut w, q);
    img.to_rgb8().write_with_encoder(enc).map_err(err)
}

pub fn cache_key(path: &str, size: u64, modified: i64) -> String {
    let mut h = DefaultHasher::new();
    (path, size, modified, 2u8).hash(&mut h); // bump when Meta reading changes
    format!("{:016x}", h.finish())
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Analysis {
    pub meta: Meta,
    pub preview: Option<String>,
    pub sharp: Option<f64>,
}

pub fn analyze_file(dir: &Path, path: &str, size: u64, modified: i64) -> Res<Analysis> {
    let key = cache_key(path, size, modified);
    let json = dir.join(format!("{key}.json"));
    if let Ok(s) = fs::read_to_string(&json) {
        if let Ok(a) = serde_json::from_str::<Analysis>(&s) {
            if a.preview.as_ref().map(|p| Path::new(p).exists()).unwrap_or(true) {
                return Ok(a);
            }
        }
    }
    let p = Path::new(path);
    let mut buf = read_head(p, HEAD).map_err(err)?;
    let mut jpegs = find_jpegs(&buf);
    let meta = read_meta(&buf, &jpegs);
    // CR2 and others: if the head holds no usable preview, read the whole file.
    if pick_medium(&jpegs).map(|j| j.w.max(j.h) < 1000).unwrap_or(true) && (buf.len() as u64) < size {
        buf = fs::read(p).map_err(err)?;
        jpegs = find_jpegs(&buf);
    }
    let mut out = Analysis { meta, preview: None, sharp: None };
    if let Some(j) = pick_medium(&jpegs) {
        if let Ok(img) = image::load_from_memory_with_format(&buf[j.off..j.off + j.len], image::ImageFormat::Jpeg) {
            let img = orient(img, out.meta.orient);
            let img = if img.width().max(img.height()) > 1800 { img.resize(1800, 1800, image::imageops::FilterType::Triangle) } else { img };
            out.sharp = Some(sharpness(&img));
            let dest = dir.join(format!("{key}.jpg"));
            if save_jpeg(&img, &dest, 85).is_ok() {
                out.preview = Some(dest.to_string_lossy().into_owned());
            }
        }
    }
    if let Ok(s) = serde_json::to_string(&out) {
        let _ = fs::write(json, s);
    }
    Ok(out)
}

/// What goes into a sidecar: Lightroom Classic reads all of it on import.
#[derive(Default, Clone, serde::Deserialize)]
#[serde(default)]
pub struct Meta2 {
    pub rating: i32,
    pub label: String,
    pub title: String,
    pub caption: String,
    pub creator: String,
    pub rights: String,
    pub credit: String,
    pub location: String,
    pub city: String,
    pub region: String,
    pub country: String,
    pub keywords: Vec<String>,
}

fn xe(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn xmp(m: &Meta2) -> String {
    let mut attrs = format!("\n   xmp:Rating=\"{}\"", m.rating.clamp(-1, 5));
    let mut add = |k: &str, v: &str| {
        if !v.trim().is_empty() {
            attrs.push_str(&format!("\n   {k}=\"{}\"", xe(v.trim())));
        }
    };
    add("xmp:Label", &m.label);
    add("photoshop:Credit", &m.credit);
    add("photoshop:City", &m.city);
    add("photoshop:State", &m.region);
    add("photoshop:Country", &m.country);
    add("Iptc4xmpCore:Location", &m.location);
    let alt = |tag: &str, v: &str| {
        if v.trim().is_empty() {
            String::new()
        } else {
            format!("\n   <{tag}><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></{tag}>", xe(v.trim()))
        }
    };
    let mut body = String::new();
    body += &alt("dc:title", &m.title);
    body += &alt("dc:description", &m.caption);
    body += &alt("dc:rights", &m.rights);
    if !m.creator.trim().is_empty() {
        body += &format!("\n   <dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>", xe(m.creator.trim()));
    }
    let kw: Vec<String> = m.keywords.iter().map(|k| k.trim()).filter(|k| !k.is_empty()).map(|k| format!("<rdf:li>{}</rdf:li>", xe(k))).collect();
    if !kw.is_empty() {
        body += &format!("\n   <dc:subject><rdf:Bag>{}</rdf:Bag></dc:subject>", kw.join(""));
    }
    if !m.rights.trim().is_empty() {
        attrs.push_str("\n   xmpRights:Marked=\"True\"");
    }
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"teexj.raw\">\n <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n  <rdf:Description rdf:about=\"\"\n   xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"\n   xmlns:dc=\"http://purl.org/dc/elements/1.1/\"\n   xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\"\n   xmlns:xmpRights=\"http://ns.adobe.com/xap/1.0/rights/\"\n   xmlns:Iptc4xmpCore=\"http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/\"{attrs}>{body}\n  </rdf:Description>\n </rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>\n"
    )
}

/// One path segment from user text: no separators, reserved names or trailing dots.
pub fn clean_seg(s: &str) -> String {
    let t: String = s.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '-' } else { c }).collect();
    let t = t.trim().trim_end_matches(['.', ' ']).to_string();
    let up = t.to_ascii_uppercase();
    let stem = up.split('.').next().unwrap_or("");
    if t.is_empty() || t == "." || t == ".." || ["CON", "PRN", "AUX", "NUL"].contains(&stem) || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4) {
        return String::new();
    }
    t.chars().take(150).collect()
}
