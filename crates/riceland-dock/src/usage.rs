use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Utc};
use riceland_core::UsageBudgetsConfig;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

use crate::dock_window::{post_to_controller, WM_APP_WIDGETS_UPDATED};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolUsage {
    pub label: String,
    pub pct_5h: u8,
    pub pct_7d: u8,
    pub reset_5h: String,
    pub reset_7d: String,
}

#[derive(Clone)]
struct CachedFileStats {
    mtime: SystemTime,
    len: u64,
    timestamps: Vec<DateTime<Utc>>,
}

pub fn start_usage_poller(
    shared: Arc<Mutex<Vec<ToolUsage>>>,
    budgets: Arc<Mutex<UsageBudgetsConfig>>,
) {
    std::thread::spawn(move || {
        let mut cache: HashMap<PathBuf, CachedFileStats> = HashMap::new();
        loop {
            let cfg = budgets.lock().map(|g| g.clone()).unwrap_or_default();
            let next = collect_running_tool_usage(&cfg, &mut cache);
            let changed = if let Ok(mut guard) = shared.lock() {
                if *guard != next {
                    *guard = next;
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if changed {
                post_to_controller(WM_APP_WIDGETS_UPDATED);
            }
            std::thread::sleep(Duration::from_secs(20));
        }
    });
}

fn running_process_names() -> HashSet<String> {
    let mut set = HashSet::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return set;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
                set.insert(name);
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    set
}

fn collect_running_tool_usage(
    budgets: &UsageBudgetsConfig,
    cache: &mut HashMap<PathBuf, CachedFileStats>,
) -> Vec<ToolUsage> {
    let procs = running_process_names();
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let home_path = PathBuf::from(&home);
    let now = Utc::now();
    let cutoff_5h = now - chrono::Duration::hours(5);
    let cutoff_7d = now - chrono::Duration::days(7);

    let mut out = Vec::new();

    // 1) Antigravity (left column)
    if procs.iter().any(|p| p.contains("antigravity")) {
        let agy_dir = home_path.join(".gemini").join("antigravity").join("brain");
        let ts_list = collect_antigravity_timestamps(&agy_dir, cutoff_7d, cache);
        out.push(build_tool_usage(
            "Antigravity",
            &ts_list,
            now,
            cutoff_5h,
            cutoff_7d,
            budgets.antigravity_5h_limit,
            budgets.antigravity_7d_limit,
        ));
    }

    // 2) Claude (right column)
    if procs.iter().any(|p| p.contains("claude")) {
        let claude_dir = home_path.join(".claude").join("projects");
        let ts_list = collect_claude_timestamps(&claude_dir, cutoff_7d, cache);
        out.push(build_tool_usage(
            "Claude",
            &ts_list,
            now,
            cutoff_5h,
            cutoff_7d,
            budgets.claude_5h_limit,
            budgets.claude_7d_limit,
        ));
    }

    // 3) Codex (if running)
    if procs.iter().any(|p| p.contains("codex")) {
        let codex_base = home_path.join(".codex");
        if let Some((p5, p7, r5, r7)) = read_codex_rate_limits(&codex_base, now) {
            out.push(ToolUsage {
                label: "Codex".into(),
                pct_5h: p5,
                pct_7d: p7,
                reset_5h: r5,
                reset_7d: r7,
            });
        } else {
            let ts_list = collect_claude_timestamps(&codex_base.join("sessions"), cutoff_7d, cache);
            out.push(build_tool_usage(
                "Codex",
                &ts_list,
                now,
                cutoff_5h,
                cutoff_7d,
                budgets.codex_5h_limit,
                budgets.codex_7d_limit,
            ));
        }
    }

    out
}

fn build_tool_usage(
    label: &str,
    timestamps: &[DateTime<Utc>],
    now: DateTime<Utc>,
    cutoff_5h: DateTime<Utc>,
    cutoff_7d: DateTime<Utc>,
    limit_5h: u32,
    limit_7d: u32,
) -> ToolUsage {
    let mut c5 = 0u32;
    let mut c7 = 0u32;
    let mut oldest_5h: Option<DateTime<Utc>> = None;
    let mut oldest_7d: Option<DateTime<Utc>> = None;

    for &ts in timestamps {
        if ts >= cutoff_7d {
            c7 += 1;
            oldest_7d = Some(match oldest_7d {
                Some(o) => o.min(ts),
                None => ts,
            });
            if ts >= cutoff_5h {
                c5 += 1;
                oldest_5h = Some(match oldest_5h {
                    Some(o) => o.min(ts),
                    None => ts,
                });
            }
        }
    }

    let reset_5h = match oldest_5h {
        Some(o) => format_reset_remaining((o + chrono::Duration::hours(5)) - now),
        None => "Idle".into(),
    };
    let reset_7d = match oldest_7d {
        Some(o) => format_reset_remaining((o + chrono::Duration::days(7)) - now),
        None => "Idle".into(),
    };

    ToolUsage {
        label: label.to_string(),
        pct_5h: to_pct(c5, limit_5h),
        pct_7d: to_pct(c7, limit_7d),
        reset_5h,
        reset_7d,
    }
}

fn format_reset_remaining(rem: chrono::Duration) -> String {
    let secs = rem.num_seconds().max(0);
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;
    if days > 0 {
        format!("Resets in {}d {}h", days, hours)
    } else if hours > 0 {
        format!("Resets in {}h {}m", hours, mins)
    } else {
        format!("Resets in {}m", mins.max(1))
    }
}

fn to_pct(count: u32, limit: u32) -> u8 {
    if limit == 0 {
        return 0;
    }
    ((count as f32 / limit as f32) * 100.0).round().clamp(0.0, 100.0) as u8
}

/// Scans Antigravity brain transcripts for MODEL PLANNER_RESPONSE steps using cached streaming I/O.
fn collect_antigravity_timestamps(
    brain_dir: &Path,
    cutoff_7d: DateTime<Utc>,
    cache: &mut HashMap<PathBuf, CachedFileStats>,
) -> Vec<DateTime<Utc>> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(brain_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let tx = entry
            .path()
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        let Ok(meta) = fs::metadata(&tx) else {
            continue;
        };
        let Ok(mtime) = meta.modified() else {
            continue;
        };
        let dt: DateTime<Utc> = mtime.into();
        if dt < cutoff_7d {
            continue;
        }
        let len = meta.len();
        if let Some(cached) = cache.get(&tx) {
            if cached.mtime == mtime && cached.len == len {
                out.extend_from_slice(&cached.timestamps);
                continue;
            }
        }
        let parsed = parse_antigravity_transcript(&tx);
        out.extend_from_slice(&parsed);
        cache.insert(
            tx,
            CachedFileStats {
                mtime,
                len,
                timestamps: parsed,
            },
        );
    }
    out
}

fn parse_antigravity_transcript(path: &Path) -> Vec<DateTime<Utc>> {
    let mut list = Vec::new();
    let Ok(file) = File::open(path) else {
        return list;
    };
    let reader = BufReader::with_capacity(16 * 1024, file);
    for line in reader.lines().map_while(Result::ok) {
        if line.contains("\"PLANNER_RESPONSE\"") {
            if let Some(ts) = extract_json_str_timestamp(&line, "\"created_at\":\"") {
                list.push(ts);
            }
        }
    }
    list
}

/// Scans Claude/Codex project JSONL logs deduplicating by assistant message ID, using cached streaming I/O.
fn collect_claude_timestamps(
    root: &Path,
    cutoff_7d: DateTime<Utc>,
    cache: &mut HashMap<PathBuf, CachedFileStats>,
) -> Vec<DateTime<Utc>> {
    let mut out = Vec::new();
    walk_jsonl_files(root, cutoff_7d, &mut |file, mtime, len| {
        if let Some(cached) = cache.get(file) {
            if cached.mtime == mtime && cached.len == len {
                out.extend_from_slice(&cached.timestamps);
                return;
            }
        }
        let parsed = parse_claude_jsonl(file);
        out.extend_from_slice(&parsed);
        cache.insert(
            file.to_path_buf(),
            CachedFileStats {
                mtime,
                len,
                timestamps: parsed,
            },
        );
    });
    out
}

fn parse_claude_jsonl(path: &Path) -> Vec<DateTime<Utc>> {
    let mut list = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let Ok(file) = File::open(path) else {
        return list;
    };
    let fallback_ts: Option<DateTime<Utc>> = fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(Into::into);
    let reader = BufReader::with_capacity(16 * 1024, file);
    for line in reader.lines().map_while(Result::ok) {
        if !line.contains("\"type\":\"assistant\"") {
            continue;
        }
        if let Some(id) = extract_json_str(&line, "\"id\":\"msg_") {
            if !seen_ids.insert(id) {
                continue;
            }
        }
        if let Some(ts) = extract_json_str_timestamp(&line, "\"timestamp\":\"")
            .or_else(|| extract_json_str_timestamp(&line, "\"created_at\":\""))
            .or(fallback_ts)
        {
            list.push(ts);
        }
    }
    list
}

fn walk_jsonl_files(
    dir: &Path,
    cutoff_7d: DateTime<Utc>,
    cb: &mut dyn FnMut(&Path, SystemTime, u64),
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_jsonl_files(&path, cutoff_7d, cb);
        } else if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
            if let Ok(meta) = entry.metadata() {
                if let Ok(mtime) = meta.modified() {
                    let dt: DateTime<Utc> = mtime.into();
                    if dt >= cutoff_7d {
                        cb(&path, mtime, meta.len());
                    }
                }
            }
        }
    }
}

fn extract_json_str(line: &str, key: &str) -> Option<String> {
    let start = line.find(key)? + key.len();
    let rest = &line[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn extract_json_str_timestamp(line: &str, key: &str) -> Option<DateTime<Utc>> {
    let raw = extract_json_str(line, key)?;
    DateTime::parse_from_rfc3339(&raw)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

fn read_codex_rate_limits(
    codex_base: &Path,
    now: DateTime<Utc>,
) -> Option<(u8, u8, String, String)> {
    let mut newest: Option<(SystemTime, PathBuf)> = None;
    for sub in ["sessions", "archived_sessions"] {
        find_newest_jsonl(&codex_base.join(sub), &mut newest);
    }
    let (_, path) = newest?;
    let content = fs::read_to_string(path).ok()?;
    for line in content.lines().rev() {
        if line.contains("rate_limits") && line.contains("used_percent") {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                let rl = v
                    .get("payload")
                    .and_then(|p| p.get("rate_limits"))
                    .or_else(|| v.get("rate_limits"));
                if let Some(rl) = rl {
                    let p5 = rl
                        .get("primary")
                        .and_then(|p| p.get("used_percent"))
                        .and_then(|x| x.as_f64())
                        .unwrap_or(0.0)
                        .round()
                        .clamp(0.0, 100.0) as u8;
                    let p7 = rl
                        .get("secondary")
                        .and_then(|p| p.get("used_percent"))
                        .and_then(|x| x.as_f64())
                        .unwrap_or(0.0)
                        .round()
                        .clamp(0.0, 100.0) as u8;
                    let r5 = rl
                        .get("primary")
                        .and_then(|p| p.get("resets_at"))
                        .and_then(|x| x.as_i64())
                        .and_then(|epoch| DateTime::from_timestamp(epoch, 0))
                        .map(|dt| format_reset_remaining(dt - now))
                        .unwrap_or_else(|| "5h window".into());
                    let r7 = rl
                        .get("secondary")
                        .and_then(|p| p.get("resets_at"))
                        .and_then(|x| x.as_i64())
                        .and_then(|epoch| DateTime::from_timestamp(epoch, 0))
                        .map(|dt| format_reset_remaining(dt - now))
                        .unwrap_or_else(|| "Weekly".into());
                    return Some((p5, p7, r5, r7));
                }
            }
        }
    }
    None
}

fn find_newest_jsonl(dir: &Path, best: &mut Option<(SystemTime, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            find_newest_jsonl(&path, best);
        } else if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
            if let Ok(meta) = entry.metadata() {
                if let Ok(modified) = meta.modified() {
                    let replace = match best {
                        None => true,
                        Some((t, _)) => modified > *t,
                    };
                    if replace {
                        *best = Some((modified, path));
                    }
                }
            }
        }
    }
}
