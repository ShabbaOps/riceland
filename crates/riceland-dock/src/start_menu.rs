use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CLASSES_ROOT,
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetKnownFolderItem,
    KF_FLAG_DEFAULT, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};

use crate::windows_tracker::launch_app;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartEntryKind {
    App,
    WindowsSetting,
}

#[derive(Debug, Clone)]
pub struct StartAppEntry {
    pub name: String,
    pub name_lower: String,
    pub lnk_path: String,
    pub icon_path: Option<String>,
    pub kind: StartEntryKind,
    pub keywords: Vec<String>,
    pub subtitle: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Settings,
    PowerMenu,
    Lock,
    Sleep,
    Restart,
    Shutdown,
}

fn feature(name: &str, target: &str, subtitle: &str, keywords: &[&str]) -> StartAppEntry {
    let mut kw: Vec<String> = keywords.iter().map(|s| s.to_lowercase()).collect();
    kw.push(name.to_lowercase());
    StartAppEntry {
        name: name.to_string(),
        name_lower: name.to_lowercase(),
        lnk_path: target.to_string(),
        icon_path: None,
        kind: StartEntryKind::WindowsSetting,
        keywords: kw,
        subtitle: Some(subtitle.to_string()),
    }
}

pub fn windows_feature_entries() -> Vec<StartAppEntry> {
    vec![
        feature(
            "Display settings",
            "ms-settings:display",
            "Windows Settings",
            &[
                "display",
                "screen",
                "monitor",
                "monitors",
                "resolution",
                "refresh rate",
                "hdr",
                "scale",
                "scaling",
                "multiple displays",
                "dual monitor",
                "orientation",
            ],
        ),
        feature(
            "Add or remove programs",
            "ms-settings:appsfeatures",
            "Windows Settings",
            &[
                "add or remove programs",
                "installed apps",
                "uninstall",
                "remove program",
                "programs and features",
                "apps & features",
                "apps and features",
            ],
        ),
        feature(
            "Sound settings",
            "ms-settings:sound",
            "Windows Settings",
            &[
                "sound",
                "audio",
                "volume",
                "speakers",
                "headphones",
                "microphone",
                "input",
                "output",
                "mixer",
            ],
        ),
        feature(
            "Bluetooth & devices",
            "ms-settings:bluetooth",
            "Windows Settings",
            &[
                "bluetooth",
                "devices",
                "pair",
                "wireless",
                "mouse",
                "keyboard",
                "controller",
            ],
        ),
        feature(
            "Wi-Fi settings",
            "ms-settings:network-wifi",
            "Windows Settings",
            &["wifi", "wi-fi", "wireless", "network", "internet"],
        ),
        feature(
            "Network & internet",
            "ms-settings:network",
            "Windows Settings",
            &[
                "network", "internet", "ethernet", "vpn", "proxy", "adapter", "hotspot",
            ],
        ),
        feature(
            "Power & battery",
            "ms-settings:powersleep",
            "Windows Settings",
            &[
                "power",
                "sleep",
                "battery",
                "hibernate",
                "screen timeout",
                "energy",
                "power plan",
            ],
        ),
        feature(
            "Storage settings",
            "ms-settings:storagesense",
            "Windows Settings",
            &[
                "storage",
                "disk space",
                "cleanup",
                "temporary files",
                "drives",
                "free space",
            ],
        ),
        feature(
            "Windows Update",
            "ms-settings:windowsupdate",
            "Windows Settings",
            &[
                "windows update",
                "update",
                "updates",
                "check for updates",
                "patch",
            ],
        ),
        feature(
            "Personalization",
            "ms-settings:personalization",
            "Windows Settings",
            &[
                "personalization",
                "wallpaper",
                "background",
                "themes",
                "colors",
                "dark mode",
                "lock screen",
            ],
        ),
        feature(
            "Taskbar settings",
            "ms-settings:taskbar",
            "Windows Settings",
            &["taskbar", "system tray", "notification area"],
        ),
        feature(
            "Default apps",
            "ms-settings:defaultapps",
            "Windows Settings",
            &["default apps", "default browser", "file associations"],
        ),
        feature(
            "Startup apps",
            "ms-settings:startupapps",
            "Windows Settings",
            &["startup", "startup apps", "autostart", "boot"],
        ),
        feature(
            "Notifications settings",
            "ms-settings:notifications",
            "Windows Settings",
            &["notifications", "focus", "do not disturb", "alerts"],
        ),
        feature(
            "Night light",
            "ms-settings:nightlight",
            "Windows Settings",
            &["night light", "blue light", "warm screen"],
        ),
        feature(
            "Privacy & security",
            "ms-settings:privacy",
            "Windows Settings",
            &["privacy", "permissions", "camera", "location", "security"],
        ),
        feature(
            "Windows Security",
            "windowsdefender:",
            "Windows Feature",
            &[
                "windows security",
                "defender",
                "antivirus",
                "virus",
                "firewall",
            ],
        ),
        feature(
            "Date & time",
            "ms-settings:dateandtime",
            "Windows Settings",
            &["date", "time", "clock", "timezone", "time zone"],
        ),
        feature(
            "Language & region",
            "ms-settings:regionlanguage",
            "Windows Settings",
            &["language", "region", "keyboard layout", "locale"],
        ),
        feature(
            "Accounts",
            "ms-settings:yourinfo",
            "Windows Settings",
            &[
                "accounts",
                "user",
                "sign in",
                "password",
                "pin",
                "windows hello",
            ],
        ),
        feature(
            "Gaming & Game Mode",
            "ms-settings:gaming-gamemode",
            "Windows Settings",
            &["gaming", "game mode", "xbox", "game bar", "captures"],
        ),
        feature(
            "Accessibility",
            "ms-settings:easeofaccess",
            "Windows Settings",
            &[
                "accessibility",
                "ease of access",
                "magnifier",
                "narrator",
                "captions",
            ],
        ),
        feature(
            "Printers & scanners",
            "ms-settings:printers",
            "Windows Settings",
            &["printers", "scanners", "print"],
        ),
        feature(
            "Mouse settings",
            "ms-settings:mousetouchpad",
            "Windows Settings",
            &["mouse", "pointer", "cursor", "touchpad", "scroll"],
        ),
        feature(
            "About this PC",
            "ms-settings:about",
            "Windows Settings",
            &[
                "about",
                "system info",
                "pc name",
                "specs",
                "ram",
                "processor",
                "windows version",
            ],
        ),
        feature(
            "Windows Settings",
            "ms-settings:",
            "Windows Settings",
            &["settings", "windows settings", "preferences"],
        ),
        feature(
            "Control Panel",
            "control.exe",
            "Windows Feature",
            &["control panel", "classic settings", "uninstall a program"],
        ),
        feature(
            "Task Manager",
            "taskmgr.exe",
            "Windows Feature",
            &[
                "task manager",
                "processes",
                "performance",
                "cpu",
                "memory",
                "gpu",
            ],
        ),
        feature(
            "Device Manager",
            "devmgmt.msc",
            "Windows Feature",
            &["device manager", "drivers", "hardware", "usb", "devices"],
        ),
        feature(
            "Disk Management",
            "diskmgmt.msc",
            "Windows Feature",
            &[
                "disk management",
                "partitions",
                "format",
                "volumes",
                "create and format",
            ],
        ),
        feature(
            "Services",
            "services.msc",
            "Windows Feature",
            &["services", "background services", "windows services"],
        ),
        feature(
            "Environment Variables",
            "rundll32.exe sysdm.cpl,EditEnvironmentVariables",
            "Windows Feature",
            &[
                "environment variables",
                "edit the system environment variables",
                "path",
                "env vars",
            ],
        ),
        feature(
            "Registry Editor",
            "regedit.exe",
            "Windows Feature",
            &["registry editor", "regedit", "registry"],
        ),
        feature(
            "Event Viewer",
            "eventvwr.msc",
            "Windows Feature",
            &["event viewer", "event logs", "crash logs", "system logs"],
        ),
        feature(
            "Resource Monitor",
            "resmon.exe",
            "Windows Feature",
            &["resource monitor", "network monitor", "disk activity"],
        ),
        feature(
            "System Information",
            "msinfo32.exe",
            "Windows Feature",
            &["system information", "msinfo32", "bios", "motherboard"],
        ),
        feature(
            "Command Prompt",
            "cmd.exe",
            "Windows Feature",
            &["command prompt", "cmd", "console"],
        ),
    ]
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
    collect_playnite_games(&mut seen, &mut apps);

    for feat in windows_feature_entries() {
        if seen.insert(format!("__win__:{}", feat.name_lower)) {
            apps.push(feat);
        }
    }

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
                    icon_path: None,
                    kind: StartEntryKind::App,
                    keywords: Vec::new(),
                    subtitle: None,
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
                        icon_path: None,
                        kind: StartEntryKind::App,
                        keywords: Vec::new(),
                        subtitle: None,
                    });
                }
            }
            fetched = 0;
        }
    }
}

fn read_playnite_uri_exe_dir() -> (Option<PathBuf>, Option<String>) {
    let reg_paths = [
        (
            HKEY_CURRENT_USER,
            r"Software\Classes\playnite\shell\open\command",
        ),
        (HKEY_CLASSES_ROOT, r"playnite\shell\open\command"),
    ];
    for (hive, subkey) in reg_paths {
        let wide: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(hive, PCWSTR(wide.as_ptr()), 0, KEY_READ, &mut hkey).is_ok() {
                let raw = read_reg_string(hkey, "");
                let _ = RegCloseKey(hkey);
                if let Some(cmd) = raw {
                    let (exe, _) = parse_uninstall_command(&cmd);
                    if !exe.is_empty() {
                        let p = PathBuf::from(&exe);
                        if let Some(parent) = p.parent() {
                            return (Some(parent.to_path_buf()), Some(exe));
                        }
                    }
                }
            }
        }
    }
    (None, None)
}

fn resolve_playnite_db_from_dir(base_dir: &Path) -> Option<PathBuf> {
    let cfg_path = base_dir.join("config.json");
    if let Ok(text) = fs::read_to_string(&cfg_path) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(db) = val.get("DatabasePath").and_then(|v| v.as_str()) {
                let trimmed = db.trim();
                if !trimmed.is_empty() {
                    let p = PathBuf::from(trimmed);
                    let resolved = if p.is_absolute() { p } else { base_dir.join(p) };
                    if resolved.join("games").is_dir() {
                        return Some(resolved);
                    }
                }
            }
        }
    }
    let default_lib = base_dir.join("library");
    if default_lib.join("games").is_dir() {
        return Some(default_lib);
    }
    None
}

fn parse_playnite_game_entry(
    raw_json: &str,
    fallback_id: &str,
    files_dir: &Path,
    playnite_exe: Option<&str>,
) -> Option<StartAppEntry> {
    let val: serde_json::Value = serde_json::from_str(raw_json).ok()?;
    let installed = val
        .get("IsInstalled")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let hidden = val.get("Hidden").and_then(|v| v.as_bool()).unwrap_or(false);
    if !installed || hidden {
        return None;
    }
    let name = val.get("Name").and_then(|v| v.as_str())?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let id = val
        .get("Id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_id)
        .to_string();
    if id.is_empty() {
        return None;
    }

    let resolve_media = |field: &str| -> Option<String> {
        let rel = val.get(field).and_then(|v| v.as_str())?.trim();
        if rel.is_empty() || rel.starts_with("http://") || rel.starts_with("https://") {
            return None;
        }
        let p = PathBuf::from(rel);
        let full = if p.is_absolute() {
            p
        } else {
            files_dir.join(p)
        };
        full.is_file().then(|| full.to_string_lossy().to_string())
    };

    let icon_path = resolve_media("Icon")
        .or_else(|| resolve_media("CoverImage"))
        .or_else(|| playnite_exe.map(str::to_string));

    let lower = name.to_lowercase();
    Some(StartAppEntry {
        name,
        name_lower: lower.clone(),
        lnk_path: format!("playnite://playnite/start/{id}"),
        icon_path,
        kind: StartEntryKind::App,
        keywords: vec!["playnite".into(), "game".into(), lower],
        subtitle: Some("Playnite Game".into()),
    })
}

fn collect_playnite_games(seen: &mut HashSet<String>, out: &mut Vec<StartAppEntry>) {
    let mut base_dirs: Vec<PathBuf> = Vec::new();
    let (uri_dir, uri_exe) = read_playnite_uri_exe_dir();
    if let Some(d) = uri_dir {
        base_dirs.push(d);
    }
    if let Ok(ad) = std::env::var("APPDATA") {
        base_dirs.push(PathBuf::from(ad).join("Playnite"));
    }
    if let Ok(lad) = std::env::var("LOCALAPPDATA") {
        base_dirs.push(PathBuf::from(lad).join("Playnite"));
    }

    let mut lib_dirs: Vec<PathBuf> = Vec::new();
    for base in base_dirs {
        if let Some(lib) = resolve_playnite_db_from_dir(&base) {
            if !lib_dirs.iter().any(|existing| {
                existing
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&lib.to_string_lossy())
            }) {
                lib_dirs.push(lib);
            }
        }
    }

    for lib_dir in lib_dirs {
        let games_dir = lib_dir.join("games");
        let files_dir = lib_dir.join("files");
        let Ok(entries) = fs::read_dir(&games_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .extension()
                .and_then(|e| e.to_str())
                .is_none_or(|e| !e.eq_ignore_ascii_case("json"))
            {
                continue;
            }
            let fallback_id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(game) =
                parse_playnite_game_entry(&text, &fallback_id, &files_dir, uri_exe.as_deref())
            {
                if seen.insert(game.name_lower.clone()) {
                    out.push(game);
                }
            }
        }
    }
}

pub fn filter_start_apps<'a>(
    apps: &'a [StartAppEntry],
    query: &str,
    pinned_apps: &[String],
) -> Vec<&'a StartAppEntry> {
    let pin_rank = |app: &StartAppEntry| -> Option<usize> {
        if app.kind != StartEntryKind::App {
            return None;
        }
        pinned_apps.iter().position(|p| {
            p.eq_ignore_ascii_case(&app.lnk_path) || p.eq_ignore_ascii_case(&app.name)
        })
    };

    let q = query.trim().to_lowercase();
    if q.is_empty() {
        let mut all: Vec<&'a StartAppEntry> = apps
            .iter()
            .filter(|a| a.kind == StartEntryKind::App)
            .collect();
        all.sort_by(|a, b| match (pin_rank(a), pin_rank(b)) {
            (Some(pa), Some(pb)) => pa.cmp(&pb),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.name_lower.cmp(&b.name_lower),
        });
        return all;
    }

    let words: Vec<&str> = q.split_whitespace().collect();
    let mut scored: Vec<(u8, &'a StartAppEntry)> = Vec::new();
    for app in apps {
        let rank = if app.name_lower == q || app.keywords.iter().any(|k| k == &q) {
            Some(0)
        } else if app.name_lower.starts_with(&q) || app.keywords.iter().any(|k| k.starts_with(&q)) {
            Some(1)
        } else if app.name_lower.contains(&q)
            || app.keywords.iter().any(|k| k.contains(&q))
            || (words.len() > 1
                && words.iter().all(|w| {
                    app.name_lower.contains(w) || app.keywords.iter().any(|k| k.contains(w))
                }))
        {
            Some(2)
        } else if fuzzy_subsequence(&app.name_lower, &q) {
            Some(3)
        } else {
            None
        };
        if let Some(r) = rank {
            scored.push((r, app));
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
    } else if entry.kind == StartEntryKind::WindowsSetting {
        if let Some((exe, args)) = entry.lnk_path.split_once(' ') {
            launch_app(exe, args);
        } else {
            launch_app(&entry.lnk_path, "");
        }
    } else {
        launch_app(&entry.lnk_path, "");
    }
}

pub fn uninstall_start_app(entry: &StartAppEntry) {
    if entry.kind != StartEntryKind::App {
        return;
    }
    if entry.lnk_path.starts_with("shell:") {
        launch_app("ms-settings:appsfeatures", "");
        return;
    }
    if let Some(uninstall_cmd) = find_uninstall_string(&entry.name) {
        let (exe, args) = parse_uninstall_command(&uninstall_cmd);
        if !exe.is_empty() {
            launch_app(&exe, &args);
            return;
        }
    }
    launch_app("ms-settings:appsfeatures", "");
}

fn parse_uninstall_command(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (String::new(), String::new());
    }
    let (exe, mut args) = if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            (rest[..end].to_string(), rest[end + 1..].trim().to_string())
        } else {
            (rest.to_string(), String::new())
        }
    } else if let Some((head, tail)) = trimmed.split_once(' ') {
        if head.to_lowercase().ends_with(".exe") || head.eq_ignore_ascii_case("msiexec") {
            (head.to_string(), tail.trim().to_string())
        } else if let Some(idx) = trimmed.to_lowercase().find(".exe") {
            let split = idx + 4;
            (
                trimmed[..split].trim().to_string(),
                trimmed[split..].trim().to_string(),
            )
        } else {
            (head.to_string(), tail.trim().to_string())
        }
    } else {
        (trimmed.to_string(), String::new())
    };

    if exe.to_lowercase().ends_with("msiexec.exe") || exe.eq_ignore_ascii_case("msiexec") {
        args = args.replace("/I", "/X").replace("/i", "/X");
    }
    (exe, args)
}

fn read_reg_string(hkey: HKEY, value_name: &str) -> Option<String> {
    let wide_name: Vec<u16> = value_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut val_type = REG_VALUE_TYPE(0);
    let mut size: u32 = 0;
    unsafe {
        if RegQueryValueExW(
            hkey,
            PCWSTR(wide_name.as_ptr()),
            None,
            Some(&mut val_type),
            None,
            Some(&mut size),
        )
        .is_err()
            || size == 0
        {
            return None;
        }
        if val_type != REG_SZ && val_type != REG_EXPAND_SZ {
            return None;
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2)];
        if RegQueryValueExW(
            hkey,
            PCWSTR(wide_name.as_ptr()),
            None,
            Some(&mut val_type),
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut size),
        )
        .is_err()
        {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let text = String::from_utf16_lossy(&buf[..len]).trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }
}

fn find_uninstall_string(app_name: &str) -> Option<String> {
    let target = app_name.trim().to_lowercase();
    if target.is_empty() {
        return None;
    }
    let hives = [
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_CURRENT_USER,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ];

    let mut best: Option<(u8, String)> = None;
    for (root, subkey) in hives {
        let wide_sub: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
        let mut parent = HKEY::default();
        unsafe {
            if RegOpenKeyExW(root, PCWSTR(wide_sub.as_ptr()), 0, KEY_READ, &mut parent).is_err() {
                continue;
            }
            let mut idx = 0u32;
            loop {
                let mut name_buf = [0u16; 256];
                let mut name_len = name_buf.len() as u32;
                let res = RegEnumKeyExW(
                    parent,
                    idx,
                    PWSTR(name_buf.as_mut_ptr()),
                    &mut name_len,
                    None,
                    PWSTR::null(),
                    None,
                    None,
                );
                if res.is_err() {
                    break;
                }
                idx += 1;
                let mut child = HKEY::default();
                if RegOpenKeyExW(parent, PCWSTR(name_buf.as_ptr()), 0, KEY_READ, &mut child).is_ok()
                {
                    if let (Some(display), Some(uninstall)) = (
                        read_reg_string(child, "DisplayName"),
                        read_reg_string(child, "UninstallString"),
                    ) {
                        let d_lower = display.to_lowercase();
                        let score = if d_lower == target {
                            Some(0)
                        } else if d_lower.starts_with(&target) || target.starts_with(&d_lower) {
                            Some(1)
                        } else if d_lower.contains(&target)
                            || (d_lower.len() >= 4 && target.contains(&d_lower))
                        {
                            Some(2)
                        } else {
                            None
                        };
                        if let Some(s) = score {
                            if best.as_ref().is_none_or(|(bs, _)| s < *bs) {
                                best = Some((s, uninstall));
                            }
                        }
                    }
                    let _ = RegCloseKey(child);
                }
            }
            let _ = RegCloseKey(parent);
        }
        if best.as_ref().is_some_and(|(s, _)| *s == 0) {
            break;
        }
    }
    best.map(|(_, cmd)| cmd)
}

pub fn execute_power_action(action: PowerAction) {
    match action {
        PowerAction::Settings => launch_app("ms-settings:", ""),
        PowerAction::PowerMenu => {}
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_windows_features_and_hides_them_when_empty() {
        let mut entries = windows_feature_entries();
        entries.push(StartAppEntry {
            name: "Discord".into(),
            name_lower: "discord".into(),
            lnk_path: r"C:\Users\me\Discord.lnk".into(),
            icon_path: None,
            kind: StartEntryKind::App,
            keywords: Vec::new(),
            subtitle: None,
        });

        let empty = filter_start_apps(&entries, "", &[]);
        assert_eq!(empty.len(), 1);
        assert_eq!(empty[0].name, "Discord");

        let display = filter_start_apps(&entries, "display", &[]);
        assert!(!display.is_empty());
        assert_eq!(display[0].name, "Display settings");

        let remove = filter_start_apps(&entries, "add or remove programs", &[]);
        assert!(!remove.is_empty());
        assert_eq!(remove[0].name, "Add or remove programs");
    }

    #[test]
    fn parses_quoted_and_msiexec_uninstall_commands() {
        let (exe, args) = parse_uninstall_command(r#""C:\Program Files\App\unins000.exe" /SILENT"#);
        assert_eq!(exe, r"C:\Program Files\App\unins000.exe");
        assert_eq!(args, "/SILENT");

        let (m_exe, m_args) = parse_uninstall_command("MsiExec.exe /I{12345678-ABCD}");
        assert_eq!(m_exe, "MsiExec.exe");
        assert_eq!(m_args, "/X{12345678-ABCD}");
    }

    #[test]
    fn parses_playnite_game_json_entry() {
        let json = r#"{"Id":"abc-123","Name":"Hollow Knight","IsInstalled":true,"Hidden":false}"#;
        let entry = parse_playnite_game_entry(json, "abc-123", Path::new("."), None).expect("game");
        assert_eq!(entry.name, "Hollow Knight");
        assert_eq!(entry.lnk_path, "playnite://playnite/start/abc-123");
        assert_eq!(entry.subtitle.as_deref(), Some("Playnite Game"));

        let uninstalled = r#"{"Id":"def-456","Name":"Uninstalled","IsInstalled":false}"#;
        assert!(parse_playnite_game_entry(uninstalled, "def-456", Path::new("."), None).is_none());
    }
}
