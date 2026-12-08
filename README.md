# SnapPaste

A tiny (~4 MB), native Windows 11 Rust utility that automatically puts new photos and screenshots from your phone onto your PC clipboard — ready to `Ctrl+V` straight into any app within seconds.

**Free. Open source (GPLv3). No ads, no accounts, no tracking, no internet access, and no extra app on your phone.**

![SnapPaste Hero Banner](docs/images/Hero-16x9.jpg)

## Download

- **Direct Portable Download:** [Latest GitHub Release (`SnapPaste.exe`)](https://github.com/Aussie-App-Studio/SnapPaste/releases/latest) — download and double-click `SnapPaste.exe` (no installer required).
- **Privacy Policy:** [aussie-app-studio.github.io/SnapPaste/privacy-policy.html](https://aussie-app-studio.github.io/SnapPaste/privacy-policy.html)

## Quick Setup (1 minute)

1. Link your Android phone to Windows 11 via **Phone Link / Link to Windows**.
2. In Windows **Settings → Bluetooth & devices → Mobile devices → Manage devices**, turn on **Show mobile device in File Explorer**.
3. Run `SnapPaste.exe` — it automatically finds your phone's `DCIM` folder (`Camera` + `Screenshots`) and stays ready in your system tray.

---

## How It Works

SnapPaste watches your existing Windows 11 **Phone Link / Cross Device** folder (`DCIM\Camera` and `DCIM\Screenshots`) in the background. When you take a photo or screenshot on your phone while you're actively at your PC:

1. SnapPaste detects the new photo wirelessly (via Windows Cross Device).
2. Auto-rotates portrait photos using EXIF orientation and optionally resizes them (`2048px` default for crisp OCR + fast pasting).
3. Copies the image to your Windows clipboard and shows a brief **"Photo ready to paste"** notification.
4. Clears the clipboard automatically after your first paste (or after 60 seconds) so you never accidentally paste it twice.

---

## Features

- **Zero extra phone apps:** Uses Windows 11's built-in Link to Windows / Cross Device file sync — nothing to install on your phone.
- **Smart activation:** Works with **any app** while your PC is unlocked and active, or optionally restrict it to a **specific app** (e.g., `Antigravity.exe`, `Code.exe`, `chrome.exe`). Never triggers while you're away or locked.
- **EXIF auto-rotation:** Portrait phone photos automatically rotate upright before copying.
- **Fast OCR-friendly resizing:** Choose between **2048px** (recommended for crisp OCR + fast paste), **1920px**, or **Original** full resolution.
- **Clear after first paste:** Automatically clears the clipboard right after you paste once so you never accidentally paste the photo a second time — with a **Copy Again** button in the UI if you ever want it again.
- **Mute duplicate Windows popups:** One-click toggle to mute Windows' duplicate *"New photo — via Mobile devices"* toast while keeping calls, messages, and other Phone Link notifications untouched.
- **Ultra-lightweight two-mode architecture:** Single standalone Rust `.exe` (~4 MB). The background tray daemon uses ~0% CPU and **0 MB of UI/GPU memory** when closed — clicking the tray icon spawns the settings window on demand and exits cleanly when closed.

---

## Privacy & Transparency

SnapPaste makes **zero network requests** and collects **no data of any kind**. Everything runs strictly locally on your PC, and settings are stored in `%APPDATA%\SnapPaste\config.json`.

See [docs/privacy-policy.html](docs/privacy-policy.html) for the full privacy policy.

---

## License

Licensed under the **GNU General Public License v3.0 (GPLv3)**. Any modified or redistributed versions must remain open source under the same license.
