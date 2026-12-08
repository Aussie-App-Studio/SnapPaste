# SnapPaste

A tiny (~4 MB), native Windows 11 Rust utility that automatically puts new photos and screenshots from your phone onto your PC clipboard — ready to `Ctrl+V` straight into Antigravity (or any app) within seconds.

**Free. Open source (GPLv3). No ads, no accounts, no tracking, no internet access, and no extra app on your phone.**

## Download

- **Direct Portable Download:** [Latest GitHub Release (`SnapPaste.exe`)](https://github.com/Aussie-App-Studio/SnapPaste/releases/latest) — download and double-click `SnapPaste.exe` (no installer required).
- **Privacy Policy:** [aussie-app-studio.github.io/SnapPaste/privacy-policy.html](https://aussie-app-studio.github.io/SnapPaste/privacy-policy.html)

---

## How It Works

SnapPaste watches your existing Windows 11 **Phone Link / Cross Device** folder (`DCIM\Camera` and `DCIM\Screenshots`) in the background. When you take a photo or screenshot on your phone while Antigravity is open and you're actively at your PC:

1. SnapPaste detects the new photo wirelessly (via Windows Cross Device).
2. Auto-rotates portrait photos using EXIF orientation and optionally resizes them (`2048px` default for crisp OCR + fast pasting).
3. Copies the image to your Windows clipboard and shows a brief **"Photo ready to paste"** notification.
4. Clears the clipboard automatically after your first paste (or after 60 seconds) so you never accidentally paste it twice.

---

## Features

- **Zero extra phone apps:** Uses Windows 11's built-in Link to Windows / Cross Device file sync — nothing to install on your phone.
- **Smart activation:** Only runs when `Antigravity.exe` is open, Windows is unlocked, and you've recently used your mouse/keyboard. Never triggers while you're away or off Wi-Fi.
- **EXIF auto-rotation:** Portrait phone photos automatically rotate upright before copying.
- **Fast OCR-friendly resizing:** Choose between **2048px** (recommended for crisp OCR + fast paste), **1920px**, or **Original** full resolution.
- **Clear after first paste:** Uses native Win32 delayed clipboard rendering (`WM_RENDERFORMAT`) to automatically clear the clipboard right after you paste once — with a **Copy Again** button in the UI if you ever want it a second time.
- **Mute duplicate Windows popups:** One-click toggle to mute Windows' duplicate *"New photo — via Mobile devices"* toast while keeping calls, messages, and other Phone Link notifications untouched.
- **Ultra-lightweight two-mode architecture:** Single standalone Rust `.exe` (~4 MB). The background tray daemon uses ~0% CPU and **0 MB of UI/GPU memory** when closed — clicking the tray icon spawns the settings window on demand and exits cleanly when closed.

---

## Building from Source

Requires Rust (`cargo` / `rustc`) on Windows 10/11:

```powershell
git clone https://github.com/Aussie-App-Studio/SnapPaste.git
cd SnapPaste
cargo build --release
```

The standalone binary is built at `target\release\snappaste.exe`.

---

## Privacy & Transparency

SnapPaste makes **zero network requests** and collects **no data of any kind**. Everything runs strictly locally on your PC, and settings are stored in `%APPDATA%\SnapPaste\config.json`.

See [docs/privacy-policy.html](docs/privacy-policy.html) for the full privacy policy.

---

## License

Licensed under the **GNU General Public License v3.0 (GPLv3)**. Any modified or redistributed versions must remain open source under the same license.
