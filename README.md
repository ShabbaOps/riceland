# Riceland

Lightweight native Rust dock & desktop shell for Windows 11.

## Features

- Full-screen work area with auto-hidden native Windows taskbar (multi-monitor)
- Smooth hover-expand bottom dock with matte themes (Catppuccin Mocha, Tokyo Night, Antigravity Dark, Rosé Pine, Nord, Gruvbox)
- Built-in Start Menu (Win32 + Store apps), Unified Control & Notification Center + Calendar, Custom System Tray, AI Usage Limits, Cover-backed Music Widget + Card, and optional Audio Wave Visualizer
- Ultra-low RAM (~15–25 MB native Win32 + Software Direct2D; Settings GUI exits completely when closed)

## Download

Grab the latest Windows installer (`Riceland-*-Setup-x64.exe`) or portable ZIP from [Releases](https://github.com/ShabbaOps/riceland/releases).

## Build from Source

Requires [Rust](https://rustup.rs/) and [Node.js](https://nodejs.org/).

```powershell
# Build settings frontend
cd crates/riceland-settings
npm install
npm run build
cd ../..

# Build release binaries
cargo build --release --workspace

# Run Riceland
.\target\release\riceland.exe
```

## Shortcuts

- **`Ctrl + Alt + Space`** — Toggle Start Menu
- **`Ctrl + Alt + Shift + R`** — Toggle dock On/Off (restores native taskbar)
- **Right-click dock** — Toggle Music Widget / Audio Wave Bars, open Settings, Restart, or Quit

## Emergency Taskbar Restore

```powershell
.\target\release\riceland.exe --restore-taskbar
```
