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
