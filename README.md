# Riceland

Lightweight native Rust gesture bar and dock for Windows 11.

## Features

* Native DirectComposition GPU dock with smooth hover expansion and fullscreen app detection across multiple displays
* Separate themes, colors, sizing, and opacity controls for the collapsed bar and the expanded dock
* Drag icons directly on the dock to reorder open or pinned apps, and scroll anywhere on the dock to adjust volume
* Start Menu for Win32, Store, and game shortcuts, plus Control Center, Notifications, Calendar, System Tray, AI Usage, Music controls, and per display Audio Wave Bars
* Riceland Studio glass customization window with live preview, contextual dock menus, and automatic updates

## Download

Get the latest Windows installer (`Riceland-*-Setup-x64.exe`) or portable ZIP from [Releases](https://github.com/ShabbaOps/riceland/releases).

## Build from Source

Requires [Rust](https://rustup.rs/) and [Node.js](https://nodejs.org/).

```powershell
cd crates/riceland-settings
npm install
npm run build
cd ../..

cargo build --release --workspace
.\target\release\riceland.exe
```

## Controls

* **`Win` or `Ctrl + Alt + Space`**: Open Start Menu
* **`Ctrl + Alt + Shift + R`**: Toggle Riceland on or off and restore the Windows taskbar
* **Scroll on expanded dock**: Show and adjust the volume bar
* **Right click dock items**: Open contextual actions for apps, Start, Music, Clock, Tray, or Riceland Studio

## Restore Windows Taskbar

```powershell
.\target\release\riceland.exe --restore-taskbar
```

## Privacy and Updates

* Riceland reads local Windows notifications, live audio output levels for wave bars, local Claude, Codex, and Antigravity usage logs, app shortcuts, and system tray metadata strictly on your PC. None of this data is recorded or sent anywhere.
* The only network requests Riceland makes are to GitHub (`github.com/ShabbaOps/riceland`) to check for and download releases.
* Automatic updates are enabled by default and install silently after verifying the installer SHA256 checksum. You can turn them off at any time in Riceland Studio under Settings, or by setting `"auto_update": false` in `%APPDATA%\Riceland\config.json`.

## Licenses

Riceland is licensed under the MIT License ([LICENSE](LICENSE)). Third party open source credits, license texts, and MPL 2.0 source links are listed in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
