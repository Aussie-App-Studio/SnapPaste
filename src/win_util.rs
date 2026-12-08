use image::DynamicImage;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BI_RGB};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegEnumKeyExW, RegOpenKeyExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_ENUMERATE_SUB_KEYS, KEY_SET_VALUE, REG_DWORD, REG_SZ,
};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, OpenInputDesktop, DESKTOP_ACCESS_FLAGS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

const CF_DIB: u32 = 8;

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn ensure_single_instance() -> Option<HANDLE> {
    let name = to_wide("Local\\SnapPasteDaemonSingleInstance");
    unsafe {
        let handle = CreateMutexW(None, false, PCWSTR(name.as_ptr())).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            return None;
        }
        Some(handle)
    }
}

pub fn is_process_running(target_exe: &str) -> bool {
    let target_lower = target_exe.to_lowercase();
    unsafe {
        let snap = match CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            Ok(h) => h,
            Err(_) => return false,
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
                if name == target_lower {
                    found = true;
                    break;
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

pub fn is_workstation_unlocked() -> bool {
    unsafe {
        // Fails when the secure Winlogon lock screen is active
        match OpenInputDesktop(Default::default(), false, DESKTOP_ACCESS_FLAGS(0x0100)) {
            Ok(hdesk) => {
                let _ = CloseDesktop(hdesk);
                true
            }
            Err(_) => false,
        }
    }
}

pub fn is_user_active(max_idle_secs: u64) -> bool {
    unsafe {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if !GetLastInputInfo(&mut info).as_bool() {
            return true;
        }
        let now = (GetTickCount64() & 0xFFFF_FFFF) as u32;
        let idle_ms = now.wrapping_sub(info.dwTime) as u64;
        idle_ms <= max_idle_secs.saturating_mul(1000)
    }
}

pub fn build_dib_hglobal(img: &DynamicImage) -> Result<HGLOBAL, String> {
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return Err("Empty image".to_string());
    }

    let header_size = std::mem::size_of::<BITMAPINFOHEADER>();
    let pixel_bytes = (width as usize) * (height as usize) * 4;
    let total_size = header_size + pixel_bytes;

    let header = BITMAPINFOHEADER {
        biSize: header_size as u32,
        biWidth: width as i32,
        biHeight: -(height as i32), // top-down DIB
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: pixel_bytes as u32,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };

    unsafe {
        let hmem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, total_size)
            .map_err(|e| format!("GlobalAlloc failed: {e}"))?;
        let ptr = GlobalLock(hmem) as *mut u8;
        if ptr.is_null() {
            return Err("GlobalLock failed".to_string());
        }

        ptr::copy_nonoverlapping(
            &header as *const BITMAPINFOHEADER as *const u8,
            ptr,
            header_size,
        );

        let dst = std::slice::from_raw_parts_mut(ptr.add(header_size), pixel_bytes);
        let src = rgba.as_raw();
        for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = s[3];
        }

        let _ = GlobalUnlock(hmem);
        Ok(hmem)
    }
}

pub fn copy_image_to_clipboard(img: &DynamicImage) -> Result<u32, String> {
    let hmem = build_dib_hglobal(img)?;
    unsafe {
        if OpenClipboard(HWND(ptr::null_mut())).is_err() {
            return Err("OpenClipboard failed".to_string());
        }
        let _ = EmptyClipboard();
        let res = SetClipboardData(CF_DIB, HANDLE(hmem.0));
        let _ = CloseClipboard();

        if res.is_err() {
            return Err("SetClipboardData failed".to_string());
        }

        Ok(GetClipboardSequenceNumber())
    }
}

pub fn clear_clipboard_if_unchanged(expected_seq: u32) -> bool {
    unsafe {
        if GetClipboardSequenceNumber() != expected_seq {
            return false;
        }
        if OpenClipboard(HWND(ptr::null_mut())).is_ok() {
            let _ = EmptyClipboard();
            let _ = CloseClipboard();
            return true;
        }
        false
    }
}

pub fn set_start_with_windows(enable: bool) -> Result<(), String> {
    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let value_name = to_wide("SnapPaste");
    unsafe {
        let mut hkey = HKEY::default();
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
        .ok()
        .map_err(|e| format!("RegOpenKeyExW failed: {e}"))?;

        let result = if enable {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let cmd = format!("\"{}\" --background", exe.to_string_lossy());
            let wide = to_wide(&cmd);
            let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            RegSetValueExW(hkey, PCWSTR(value_name.as_ptr()), 0, REG_SZ, Some(bytes))
                .ok()
                .map_err(|e| format!("RegSetValueExW failed: {e}"))
        } else {
            let _ = RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr()));
            Ok(())
        };

        let _ = RegCloseKey(hkey);
        result
    }
}

/// Mutes or restores Windows' built-in "New photo" toast from CrossDevice/Mobile Devices
/// without affecting calls, messages, or any other Phone Link notifications.
pub fn set_mute_windows_photo_toast(mute: bool) {
    let base_subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings");
    let enabled_name = to_wide("Enabled");
    unsafe {
        let mut parent = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(base_subkey.as_ptr()),
            0,
            KEY_ENUMERATE_SUB_KEYS,
            &mut parent,
        )
        .is_err()
        {
            return;
        }

        let mut index = 0u32;
        let mut buf = [0u16; 512];
        loop {
            let mut len = buf.len() as u32;
            let res = RegEnumKeyExW(
                parent,
                index,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
                None,
                PWSTR::null(),
                None,
                None,
            );
            if res.is_err() {
                break;
            }
            index += 1;
            let name = String::from_utf16_lossy(&buf[..len as usize]);
            if name.contains("CrossDevice") && name.contains("NewPhotoToast") {
                let full = to_wide(&format!(
                    "Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings\\{name}"
                ));
                let mut child = HKEY::default();
                if RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    PCWSTR(full.as_ptr()),
                    0,
                    KEY_SET_VALUE,
                    &mut child,
                )
                .is_ok()
                {
                    if mute {
                        let zero: u32 = 0;
                        let bytes = zero.to_le_bytes();
                        let _ = RegSetValueExW(
                            child,
                            PCWSTR(enabled_name.as_ptr()),
                            0,
                            REG_DWORD,
                            Some(&bytes),
                        );
                    } else {
                        let _ = RegDeleteValueW(child, PCWSTR(enabled_name.as_ptr()));
                    }
                    let _ = RegCloseKey(child);
                }
            }
        }
        let _ = RegCloseKey(parent);
    }
}

#[allow(dead_code)]
pub fn _pwstr_unused(_: PWSTR) {}
