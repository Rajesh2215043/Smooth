//! Active downloads from browsers, Steam, and torrent clients, polled in the background.
use crate::{sqlite::Db, util, Post};
use std::collections::HashMap;
use std::ffi::CStr;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ, REG_VALUE_TYPE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadSource {
    Browser,
    Steam,
    Torrent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DownloadItem {
    pub id: String,
    pub name: String,
    pub app: String,
    pub source: DownloadSource,
    pub received: u64,
    pub total: u64,
    pub speed: f64,
    pub path: Option<String>,
}

impl DownloadItem {
    pub fn fraction(&self) -> f32 {
        if self.total > 0 {
            (self.received as f32 / self.total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

pub fn start(post: Post<Vec<DownloadItem>>) {
    util::thread("downloads", move || {
        let mut prev: HashMap<String, (u64, Instant)> = HashMap::new();
        let mut ema: HashMap<String, f64> = HashMap::new();
        let mut last: Vec<DownloadItem> = Vec::new();
        loop {
            let now = Instant::now();
            let mut items = collect_all();
            for item in &mut items {
                if item.speed <= 0.0 {
                    if let Some(&(old_bytes, old_at)) = prev.get(&item.id) {
                        let dt = now.duration_since(old_at).as_secs_f64();
                        if dt >= 0.3 && item.received >= old_bytes {
                            let inst = (item.received - old_bytes) as f64 / dt;
                            let smoothed = match ema.get(&item.id) {
                                Some(&old) => 0.45 * inst + 0.55 * old,
                                None => inst,
                            };
                            item.speed = smoothed;
                            ema.insert(item.id.clone(), smoothed);
                            prev.insert(item.id.clone(), (item.received, now));
                        } else if let Some(&old) = ema.get(&item.id) {
                            item.speed = old;
                        }
                    } else {
                        prev.insert(item.id.clone(), (item.received, now));
                    }
                } else {
                    prev.insert(item.id.clone(), (item.received, now));
                    ema.insert(item.id.clone(), item.speed);
                }
            }
            prev.retain(|k, _| items.iter().any(|i| &i.id == k));
            ema.retain(|k, _| items.iter().any(|i| &i.id == k));

            if items != last {
                last = items.clone();
                post(items.clone());
            }
            let sleep_ms = if items.is_empty() { 3000 } else { 1200 };
            std::thread::sleep(Duration::from_millis(sleep_ms));
        }
    });
}

fn collect_all() -> Vec<DownloadItem> {
    let mut out = Vec::new();
    scan_browsers(&mut out);
    scan_steam(&mut out);
    scan_torrents(&mut out);
    out
}

fn downloads_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("Downloads")).filter(|p| p.is_dir())
}

fn read_chromium_history(app: &str, hist: &Path, known: &mut HashMap<String, (String, String, u64, u64)>) {
    let tmp_dir = std::env::temp_dir().join("smooth_dl_hist");
    let _ = std::fs::create_dir_all(&tmp_dir);
    let safe_app = app.replace(' ', "_");
    let tmp_db = tmp_dir.join(format!("{safe_app}_History.db"));
    if std::fs::copy(hist, &tmp_db).is_err() {
        return;
    }
    for suffix in ["-wal", "-shm"] {
        let src = PathBuf::from(format!("{}{}", hist.to_string_lossy(), suffix));
        let dst = PathBuf::from(format!("{}{}", tmp_db.to_string_lossy(), suffix));
        if src.is_file() {
            let _ = std::fs::copy(&src, &dst);
        } else {
            let _ = std::fs::remove_file(&dst);
        }
    }
    const SQL: &CStr = c"SELECT current_path, target_path, received_bytes, total_bytes FROM downloads WHERE state = 0";
    if let Some(db) = Db::open(&tmp_db) {
        if let Some(rows) = db.rows(SQL, 0) {
            for row in rows {
                if row.len() >= 4 {
                    let cur = row[0].replace('/', "\\");
                    let tgt = row[1].replace('/', "\\");
                    let rec = row[2].parse::<u64>().unwrap_or(0);
                    let tot = row[3].parse::<u64>().unwrap_or(0);
                    let name = Path::new(&tgt)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| tgt.clone());
                    known.insert(cur.to_ascii_lowercase(), (app.to_owned(), name, rec, tot));
                }
            }
        }
    }
}

fn scan_browsers(out: &mut Vec<DownloadItem>) {
    let mut known: HashMap<String, (String, String, u64, u64)> = HashMap::new();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let base = Path::new(&local);
        let roots = [
            ("Edge", base.join(r"Microsoft\Edge\User Data")),
            ("Chrome", base.join(r"Google\Chrome\User Data")),
            ("Brave", base.join(r"BraveSoftware\Brave-Browser\User Data")),
            ("Vivaldi", base.join(r"Vivaldi\User Data")),
        ];
        for (app, user_data) in roots {
            if !user_data.is_dir() {
                continue;
            }
            if let Ok(dirs) = std::fs::read_dir(&user_data) {
                for entry in dirs.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name == "Default" || name.starts_with("Profile ") {
                        let hist = entry.path().join("History");
                        if hist.is_file() {
                            read_chromium_history(app, &hist, &mut known);
                        }
                    }
                }
            }
        }
    }

    let Some(dir) = downloads_dir() else { return };
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()) else {
            continue;
        };
        if !matches!(ext.as_str(), "crdownload" | "part" | "opdownload" | "download") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if let Ok(mod_t) = meta.modified() {
            if now.duration_since(mod_t).unwrap_or(Duration::ZERO) > Duration::from_secs(15 * 60) {
                continue;
            }
        }
        let full = path.to_string_lossy().into_owned();
        let key = full.to_ascii_lowercase();
        let fallback_name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Download".to_owned());
        let (app, name, received, total) = if let Some((a, n, r, t)) = known.remove(&key) {
            (a, n, meta.len().max(r), t)
        } else {
            let app = match ext.as_str() {
                "part" => "Firefox",
                "opdownload" => "Opera",
                _ => "Browser",
            };
            (app.to_owned(), fallback_name, meta.len(), 0)
        };
        out.push(DownloadItem {
            id: format!("browser:{key}"),
            name,
            app,
            source: DownloadSource::Browser,
            received,
            total,
            speed: 0.0,
            path: Some(full),
        });
    }
}

fn read_hkcu_string(subkey: &str, value: &str) -> Option<String> {
    let sub: Vec<u16> = subkey.encode_utf16().chain(Some(0)).collect();
    let val: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    let mut hkey = HKEY::default();
    let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), Some(0), KEY_READ, &mut hkey) };
    if rc.is_err() {
        return None;
    }
    let mut kind = REG_VALUE_TYPE::default();
    let mut buf = [0u16; 512];
    let mut bytes = (buf.len() * 2) as u32;
    let rc2 = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(val.as_ptr()),
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut bytes),
        )
    };
    unsafe { let _ = RegCloseKey(hkey); }
    if rc2.is_err() || kind != REG_SZ {
        return None;
    }
    let len = (bytes as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..len]);
    Some(s.trim_end_matches('\0').to_owned())
}

fn vdf_value(line: &str, key: &str) -> Option<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    let mut esc = false;
    for ch in line.chars() {
        if esc {
            cur.push(ch);
            esc = false;
        } else if ch == '\\' && in_q {
            esc = true;
        } else if ch == '"' {
            if in_q {
                parts.push(std::mem::take(&mut cur));
                in_q = false;
            } else {
                in_q = true;
            }
        } else if in_q {
            cur.push(ch);
        }
    }
    if parts.len() >= 2 && parts[0].eq_ignore_ascii_case(key) {
        Some(parts[1].clone())
    } else {
        None
    }
}

fn scan_steam(out: &mut Vec<DownloadItem>) {
    let Some(steam_path) = read_hkcu_string(r"Software\Valve\Steam", "SteamPath") else {
        return;
    };
    let mut libs = vec![PathBuf::from(&steam_path)];
    let lib_vdf = Path::new(&steam_path).join("steamapps").join("libraryfolders.vdf");
    if let Ok(text) = std::fs::read_to_string(&lib_vdf) {
        for line in text.lines() {
            if let Some(p) = vdf_value(line, "path") {
                let pb = PathBuf::from(p.replace("\\\\", "\\"));
                if !libs.contains(&pb) {
                    libs.push(pb);
                }
            }
        }
    }

    for lib in libs {
        let apps_dir = lib.join("steamapps");
        let Ok(entries) = std::fs::read_dir(&apps_dir) else { continue };
        for entry in entries.flatten() {
            let p = entry.path();
            let Some(fname) = p.file_name().and_then(|n| n.to_str()) else { continue };
            if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&p) else { continue };
            let mut appid = String::new();
            let mut name = String::new();
            let mut flags = 0u32;
            let mut dl = 0u64;
            let mut to_dl = 0u64;
            for line in text.lines() {
                if let Some(v) = vdf_value(line, "appid") {
                    appid = v;
                } else if let Some(v) = vdf_value(line, "name") {
                    name = v;
                } else if let Some(v) = vdf_value(line, "StateFlags") {
                    flags = v.parse().unwrap_or(0);
                } else if let Some(v) = vdf_value(line, "BytesDownloaded") {
                    dl = v.parse().unwrap_or(0);
                } else if let Some(v) = vdf_value(line, "BytesToDownload") {
                    to_dl = v.parse().unwrap_or(0);
                }
            }
            let downloading = to_dl > 0 && dl < to_dl && ((flags & 1024) != 0 || (flags & 2) != 0 || dl > 0);
            if downloading && !name.is_empty() {
                out.push(DownloadItem {
                    id: format!("steam:{appid}"),
                    name,
                    app: "Steam".to_owned(),
                    source: DownloadSource::Steam,
                    received: dl,
                    total: to_dl,
                    speed: 0.0,
                    path: Some(apps_dir.join("downloading").to_string_lossy().into_owned()),
                });
            }
        }
    }
}

fn scan_torrents(out: &mut Vec<DownloadItem>) {
    // qBittorrent WebUI (if enabled on localhost:8080 without auth).
    if let Ok(addr) = "127.0.0.1:8080".parse::<SocketAddr>() {
        if let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(80)) {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(120)));
            let req = b"GET /api/v2/torrents/info?filter=downloading HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n";
            if stream.write_all(req).is_ok() {
                let mut buf = String::new();
                if stream.read_to_string(&mut buf).is_ok() {
                    if let Some((_, body)) = buf.split_once("\r\n\r\n") {
                        if let Ok(serde_json::Value::Array(arr)) = serde_json::from_str::<serde_json::Value>(body) {
                            for v in arr {
                                let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_owned();
                                let hash = v.get("hash").and_then(|x| x.as_str()).unwrap_or(&name).to_owned();
                                let dl = v.get("downloaded").and_then(|x| x.as_u64()).unwrap_or(0);
                                let tot = v.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
                                let spd = v.get("dlspeed").and_then(|x| x.as_f64()).unwrap_or(0.0);
                                let save = v.get("save_path").and_then(|x| x.as_str()).map(str::to_owned);
                                if !name.is_empty() && tot > 0 {
                                    out.push(DownloadItem {
                                        id: format!("qb:{hash}"),
                                        name,
                                        app: "qBittorrent".to_owned(),
                                        source: DownloadSource::Torrent,
                                        received: dl,
                                        total: tot,
                                        speed: spd,
                                        path: save,
                                    });
                                }
                            }
                            return;
                        }
                    }
                }
            }
        }
    }

    // Fallback: partial torrent/aria2 files in Downloads.
    let Some(dir) = downloads_dir() else { return };
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()) else {
            continue;
        };
        if !matches!(ext.as_str(), "!qb" | "aria2") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if let Ok(mod_t) = meta.modified() {
            if now.duration_since(mod_t).unwrap_or(Duration::ZERO) > Duration::from_secs(15 * 60) {
                continue;
            }
        }
        let full = path.to_string_lossy().into_owned();
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Torrent".to_owned());
        out.push(DownloadItem {
            id: format!("torrent:{}", full.to_ascii_lowercase()),
            name,
            app: if ext == "!qb" { "qBittorrent" } else { "Torrent" }.to_owned(),
            source: DownloadSource::Torrent,
            received: meta.len(),
            total: 0,
            speed: 0.0,
            path: Some(full),
        });
    }
}
