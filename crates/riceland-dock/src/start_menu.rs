use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetKnownFolderItem,
    KF_FLAG_DEFAULT, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};

use crate::windows_tracker::launch_app;

#[derive(Debug, Clone)]
pub struct StartAppEntry {
    pub name: String,
    pub name_lower: String,
    pub lnk_path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Settings,
    Lock,
    Sleep,
    Restart,
    Shutdown,
}

pub fn index_start_menu_apps() -> Vec<StartAppEntry> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut apps: Vec<StartAppEntry> = Vec::new();

    let mut roots = Vec::new();
    if let Ok(pd) = std::env::var("ProgramData") {
        roots.push(PathBuf::from(&pd).join(r"Microsoft\Windows\Start Menu\Programs"));
        roots.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu"));
    }
    if let Ok(ad) = std::env::var("APPDATA") {
        roots.push(PathBuf::from(&ad).join(r"Microsoft\Windows\Start Menu\Programs"));
        roots.push(PathBuf::from(ad).join(r"Microsoft\Windows\Start Menu"));
    }
    for root in roots {
        walk_shortcuts(&root, &mut seen, &mut apps);
    }

    collect_apps_folder(&mut seen, &mut apps);

    apps.sort_by(|a, b| a.name_lower.cmp(&b.name_lower));
    apps
}

fn should_skip_name(lower: &str) -> bool {
    lower.is_empty()
        || lower == "uninstall"
        || lower.starts_with("uninstall ")
        || lower.ends_with(" uninstall")
        || lower.starts_with("remove ")
        || lower.contains("readme")
        || lower.contains("release notes")
        || lower.contains("documentation")
        || lower.contains("on the web")
        || lower.contains("website")
        || lower.contains("license")
        || lower.contains("eula")
        || lower.contains("manual")
        || lower.contains("faq")
        || lower.contains("support center")
        || (lower.ends_with(" help") && lower != "get help")
        || lower.contains("sdk ")
}

fn is_app_protocol_url_file(path: &Path) -> bool {
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed
            .strip_prefix("URL=")
            .or_else(|| trimmed.strip_prefix("url="))
        {
            let target = rest.trim().to_lowercase();
            if target.is_empty()
                || target.starts_with("http://")
                || target.starts_with("https://")
                || target.starts_with("mailto:")
            {
                return false;
            }
            return target.contains("://") || target.ends_with(".exe");
        }
    }
    false
}

fn walk_shortcuts(dir: &Path, seen: &mut HashSet<String>, out: &mut Vec<StartAppEntry>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let folder_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            if folder_name.contains("startup") {
                continue;
            }
            walk_shortcuts(&path, seen, out);
        } else {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            let valid = match ext.as_str() {
                "lnk" => true,
                "url" => is_app_protocol_url_file(&path),
                _ => false,
            };
            if !valid {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let name = stem.trim().to_string();
            let lower = name.to_lowercase();
            if should_skip_name(&lower) {
                continue;
            }
            if seen.insert(lower.clone()) {
                out.push(StartAppEntry {
                    name,
                    name_lower: lower,
                    lnk_path: path.to_string_lossy().to_string(),
                });
            }
        }
    }
}

fn collect_apps_folder(seen: &mut HashSet<String>, out: &mut Vec<StartAppEntry>) {
    unsafe {
        let Ok(folder): windows::core::Result<IShellItem> =
            SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)
        else {
            return;
        };
        let Ok(enumerator): windows::core::Result<IEnumShellItems> =
            folder.BindToHandler(None, &BHID_EnumItems)
        else {
            return;
        };

        let mut batch: [Option<IShellItem>; 1] = [None];
        let mut fetched = 0u32;
        while enumerator.Next(&mut batch, Some(&mut fetched)).is_ok() && fetched > 0 {
            if let Some(item) = batch[0].take() {
                let name = item
                    .GetDisplayName(SIGDN_NORMALDISPLAY)
                    .ok()
                    .and_then(|pw| {
                        let s = pw.to_string().ok();
                        CoTaskMemFree(Some(pw.0 as *const core::ffi::c_void));
                        s
                    })
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                let aumid = item
                    .GetDisplayName(SIGDN_PARENTRELATIVEPARSING)
                    .ok()
                    .and_then(|pw| {
                        let s = pw.to_string().ok();
                        CoTaskMemFree(Some(pw.0 as *const core::ffi::c_void));
                        s
                    })
                    .unwrap_or_default()
                    .trim()
                    .to_string();

                let lower = name.to_lowercase();
                if !aumid.is_empty() && !should_skip_name(&lower) && seen.insert(lower.clone()) {
                    out.push(StartAppEntry {
                        name,
                        name_lower: lower,
                        lnk_path: format!("shell:AppsFolder\\{aumid}"),
                    });
                }
            }
            fetched = 0;
        }
    }
}

pub fn filter_start_apps<'a>(
    apps: &'a [StartAppEntry],
    query: &str,
    pinned_apps: &[String],
) -> Vec<&'a StartAppEntry> {
    let pin_rank = |app: &StartAppEntry| -> Option<usize> {
        pinned_apps.iter().position(|p| {
            p.eq_ignore_ascii_case(&app.lnk_path) || p.eq_ignore_ascii_case(&app.name)
        })
    };

    let q = query.trim().to_lowercase();
    if q.is_empty() {
        let mut all: Vec<&'a StartAppEntry> = apps.iter().collect();
        all.sort_by(|a, b| match (pin_rank(a), pin_rank(b)) {
            (Some(pa), Some(pb)) => pa.cmp(&pb),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.name_lower.cmp(&b.name_lower),
        });
        return all;
    }

    let mut scored: Vec<(u8, &'a StartAppEntry)> = Vec::new();
    for app in apps {
        if app.name_lower.starts_with(&q) {
            scored.push((0, app));
        } else if app.name_lower.contains(&q) {
            scored.push((1, app));
        } else if fuzzy_subsequence(&app.name_lower, &q) {
            scored.push((2, app));
        }
    }
    scored.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| match (pin_rank(a.1), pin_rank(b.1)) {
                (Some(pa), Some(pb)) => pa.cmp(&pb),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            })
            .then_with(|| a.1.name_lower.cmp(&b.1.name_lower))
    });
    scored.into_iter().map(|(_, a)| a).collect()
}

fn fuzzy_subsequence(haystack: &str, needle: &str) -> bool {
    let mut chars = needle.chars();
    let mut cur = match chars.next() {
        Some(c) => c,
        None => return true,
    };
    for h in haystack.chars() {
        if h == cur {
            match chars.next() {
                Some(next) => cur = next,
                None => return true,
            }
        }
    }
    false
}

pub fn launch_start_app(entry: &StartAppEntry) {
    if entry.lnk_path.starts_with("shell:") {
        launch_app("explorer.exe", &entry.lnk_path);
    } else {
        launch_app(&entry.lnk_path, "");
    }
}

pub fn execute_power_action(action: PowerAction) {
    match action {
        PowerAction::Settings => launch_app("ms-settings:", ""),
        PowerAction::Lock => unsafe {
            let _ = LockWorkStation();
        },
        PowerAction::Sleep => {
            let _ = Command::new("rundll32.exe")
                .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                .spawn();
        }
        PowerAction::Restart => {
            let _ = Command::new("shutdown.exe").args(["/r", "/t", "0"]).spawn();
        }
        PowerAction::Shutdown => {
            let _ = Command::new("shutdown.exe").args(["/s", "/t", "0"]).spawn();
        }
    }
}
