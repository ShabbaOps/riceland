use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const REPO_LATEST_API: &str = "https://api.github.com/repos/ShabbaOps/riceland/releases/latest";

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn parse_semver(tag: &str) -> Option<(u32, u32, u32)> {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let core = clean.split('-').next().unwrap_or(clean);
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

fn is_dev_build_path() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.to_str().map(|s| s.to_lowercase()))
        .is_some_and(|s| s.contains("\\target\\debug\\") || s.contains("\\target\\release\\"))
}

pub fn start_auto_updater(enabled: Arc<AtomicBool>) {
    if is_dev_build_path() {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        loop {
            if enabled.load(Ordering::Relaxed) {
                let _ = check_and_apply_update();
            }
            std::thread::sleep(Duration::from_secs(4 * 60 * 60));
        }
    });
}

pub fn check_and_apply_update() -> Result<bool, String> {
    let cur =
        parse_semver(current_version()).ok_or_else(|| "invalid current version".to_string())?;
    let script = format!(
        "$ProgressPreference = 'SilentlyContinue'; \
         $hdr = @{{ 'User-Agent' = 'Riceland-Updater' }}; \
         $rel = Invoke-RestMethod -Uri '{REPO_LATEST_API}' -Headers $hdr -TimeoutSec 15; \
         $tag = [string]$rel.tag_name; \
         $setup = $rel.assets | Where-Object {{ $_.name -like 'Riceland-*-Setup-x64.exe' }} | Select-Object -First 1; \
         $sums = $rel.assets | Where-Object {{ $_.name -eq 'SHA256SUMS.txt' }} | Select-Object -First 1; \
         if ($setup -and $sums) {{ Write-Output \"$tag|$($setup.name)|$($setup.browser_download_url)|$($sums.browser_download_url)\" }}"
    );

    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("updater query failed: {e}"))?;

    if !out.status.success() {
        return Ok(false);
    }

    let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let mut parts = line.split('|');
    let tag = parts.next().unwrap_or("").trim();
    let setup_name = parts.next().unwrap_or("").trim();
    let setup_url = parts.next().unwrap_or("").trim();
    let sums_url = parts.next().unwrap_or("").trim();

    if tag.is_empty() || setup_name.is_empty() || setup_url.is_empty() || sums_url.is_empty() {
        return Ok(false);
    }
    if !setup_url.starts_with("https://github.com/ShabbaOps/riceland/releases/")
        || !sums_url.starts_with("https://github.com/ShabbaOps/riceland/releases/")
    {
        return Ok(false);
    }
    let Some(latest) = parse_semver(tag) else {
        return Ok(false);
    };
    if latest <= cur {
        return Ok(false);
    }

    let install_script = format!(
        "$ErrorActionPreference = 'Stop'; \
         $ProgressPreference = 'SilentlyContinue'; \
         $dir = Join-Path $env:TEMP 'RicelandUpdate'; \
         New-Item -ItemType Directory -Force -Path $dir | Out-Null; \
         $setupPath = Join-Path $dir '{setup_name}'; \
         $sumsPath = Join-Path $dir 'SHA256SUMS.txt'; \
         $hdr = @{{ 'User-Agent' = 'Riceland-Updater' }}; \
         Invoke-WebRequest -Uri '{setup_url}' -Headers $hdr -OutFile $setupPath -TimeoutSec 120; \
         Invoke-WebRequest -Uri '{sums_url}' -Headers $hdr -OutFile $sumsPath -TimeoutSec 30; \
         $expected = (Get-Content $sumsPath | Where-Object {{ $_ -like '* {setup_name}' }} | Select-Object -First 1).Split(' ')[0].Trim().ToLowerInvariant(); \
         $actual = (Get-FileHash -Path $setupPath -Algorithm SHA256).Hash.ToLowerInvariant(); \
         if (-not $expected -or $actual -ne $expected) {{ Remove-Item -Force -ErrorAction SilentlyContinue $setupPath; throw 'SHA256 mismatch'; }} \
         Start-Process -FilePath $setupPath -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-'"
    );

    let install_out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &install_script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("updater install failed: {e}"))?;

    Ok(install_out.status.success())
}
