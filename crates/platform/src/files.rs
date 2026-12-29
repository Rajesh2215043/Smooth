//! Finding files through the index Windows already keeps. Nothing is indexed here.
use windows::core::*;
use windows::Storage::Search::*;
use windows::Storage::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub name: String,
    pub path: String,
    pub folder: bool,
}

/// Files and folders under the user's profile whose name contains every word of `query`.
pub fn search(query: &str, max: usize) -> Result<Vec<Hit>> {
    let Some(home) = home() else { return Ok(vec![]) };
    let mut out = names(query).and_then(|f| find(&home, &f, max).ok()).unwrap_or_default();
    if out.len() < max {
        scan_fallback(&home, query, max, &mut out);
    }
    Ok(out)
}
/// The same everywhere else, for those who let Windows index more than their own folders. A disk it does not index has
/// nothing to say, and says so at once.
pub fn elsewhere(query: &str, max: usize) -> Vec<Hit> {
    let Some((home, names)) = home().zip(names(query)) else { return vec![] };
    let filter = format!("{names} AND NOT System.ItemPathDisplay:~<\"{home}\\\"");
    let mut out = vec![];
    for disk in crate::stats::fixed() {
        if out.len() < max {
            out.extend(find(&format!("{disk}:\\"), &filter, max - out.len()).unwrap_or_default());
        }
    }
    out
}

/// What programs keep for themselves, build caches, and shortcuts to apps, which are found as apps.
const OF_NO_USE: [&str; 7] = [r"\AppData\", r"\Start Menu\", r"\.cargo\", r"\node_modules\", r"\.git\", r"\target\", r"\build\app\intermediates\"];

fn home() -> Option<String> {
    std::env::var("USERPROFILE").ok().filter(|h| !h.is_empty())
}
/// The question to the index: every word somewhere in the name.
fn names(query: &str) -> Option<String> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.replace(['"', '*', '(', ')', ':'], "")).filter(|w| !w.is_empty()).collect();
    (!words.is_empty()).then(|| words.iter().map(|w| format!("System.FileName:~=\"{w}\"")).collect::<Vec<_>>().join(" AND "))
}
fn find(dir: &str, filter: &str, max: usize) -> Result<Vec<Hit>> {
    let o = QueryOptions::new()?;
    o.SetFolderDepth(FolderDepth::Deep)?;
    o.SetIndexerOption(IndexerOption::OnlyUseIndexer)?;
    o.SetUserSearchFilter(&HSTRING::from(filter))?;
    let sort = o.SortOrder()?;
    sort.Clear()?;
    sort.Append(&SortEntry { PropertyName: h!("System.DateModified").clone(), AscendingOrder: false })?;
    let dir = StorageFolder::GetFolderFromPathAsync(&HSTRING::from(dir))?.join()?;
    let items = dir.CreateItemQueryWithOptions(&o)?.GetItemsAsync(0, max as u32)?.join()?;
    Ok(items
        .into_iter()
        .filter_map(|i| Some(Hit { name: i.Name().ok()?.to_string(), path: i.Path().ok()?.to_string(), folder: i.IsOfType(StorageItemTypes::Folder).unwrap_or(false) }))
        .filter(|h| !h.path.is_empty() && !OF_NO_USE.iter().any(|p| h.path.contains(p)))
        .collect())
}

/// Fast fallback when Windows Search indexing is disabled or misses user folders.
fn scan_fallback(home: &str, query: &str, max: usize, out: &mut Vec<Hit>) {
    use std::path::{Path, PathBuf};
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return;
    }
    const ROOTS: [&str; 6] = ["Desktop", "Documents", "Downloads", "Pictures", "Videos", "Music"];
    const SKIP: [&str; 12] = [
        ".git",
        "node_modules",
        "target",
        "build",
        "$RECYCLE.BIN",
        "AppData",
        "Windows",
        "Program Files",
        "Program Files (x86)",
        "ProgramData",
        "System Volume Information",
        "Users",
    ];
    let mut stack: Vec<(PathBuf, u8)> = ROOTS.iter().map(|r| (Path::new(home).join(r), 0)).filter(|(p, _)| p.is_dir()).collect();
    for disk in crate::stats::fixed() {
        let root = PathBuf::from(format!("{disk}:\\"));
        if let Ok(entries) = std::fs::read_dir(&root) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') || name.starts_with('$') || SKIP.iter().any(|s| name.eq_ignore_ascii_case(s)) {
                    continue;
                }
                let p = e.path();
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    let lower = name.to_lowercase();
                    let full = p.to_string_lossy().into_owned();
                    if words.iter().all(|w| lower.contains(w)) && !out.iter().any(|h| h.path.eq_ignore_ascii_case(&full)) {
                        out.push(Hit { name, path: full, folder: true });
                    }
                    stack.push((p, 1));
                }
            }
        }
    }
    let mut visited = 0usize;
    while let Some((dir, depth)) = stack.pop() {
        if out.len() >= max || visited >= 4000 {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            visited += 1;
            if out.len() >= max || visited >= 4000 {
                break;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') && name != ".env" {
                continue;
            }
            let folder = entry.file_type().is_ok_and(|t| t.is_dir());
            if folder && SKIP.iter().any(|s| name.eq_ignore_ascii_case(s)) {
                continue;
            }
            let lower = name.to_lowercase();
            let full = path.to_string_lossy().into_owned();
            if words.iter().all(|w| lower.contains(w)) && !out.iter().any(|h| h.path.eq_ignore_ascii_case(&full)) {
                out.push(Hit { name, path: full, folder });
            }
            if folder && depth < 4 {
                stack.push((path, depth + 1));
            }
        }
    }
    let q = query.trim().to_lowercase();
    out.sort_by_key(|h| (!h.name.eq_ignore_ascii_case(&q), !h.folder));
}
