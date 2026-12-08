use crate::config::{load_config, load_state, save_config, save_state};
use crate::win_util::{build_dib_hglobal, clear_clipboard_if_unchanged, to_wide};
use image::DynamicImage;
use std::process::Command;
use std::ptr;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, LoadIconW, PostQuitMessage, RegisterClassW, SendMessageW,
    SetForegroundWindow, TrackPopupMenu, TranslateMessage, CW_USEDEFAULT, IDI_APPLICATION,
    MF_STRING, MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN, WINDOW_EX_STYLE, WM_APP, WM_COMMAND,
    WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP, WM_RENDERFORMAT, WNDCLASSW,
    WS_OVERLAPPEDWINDOW,
};

const CF_DIB: u32 = 8;
const WM_TRAY: u32 = WM_APP + 1;
const WM_SET_DELAYED_CLIP: u32 = WM_APP + 2;
const ID_OPEN: usize = 1001;
const ID_PAUSE: usize = 1002;
const ID_PAUSE_15: usize = 1004;
const ID_EXIT: usize = 1003;

static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);

struct DelayedClip {
    img: DynamicImage,
    set_at: Instant,
    clear_after_paste: bool,
    seq: u32,
}

fn delayed_clip_store() -> &'static Mutex<Option<DelayedClip>> {
    static STORE: OnceLock<Mutex<Option<DelayedClip>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(None))
}

pub fn set_delayed_clipboard_image(img: DynamicImage, clear_after_paste: bool) -> Result<u32, String> {
    let raw = TRAY_HWND.load(Ordering::Relaxed);
    if raw == 0 {
        return Err("Tray window not ready".to_string());
    }
    {
        let mut guard = delayed_clip_store().lock().map_err(|e| e.to_string())?;
        *guard = Some(DelayedClip {
            img,
            set_at: Instant::now(),
            clear_after_paste,
            seq: 0,
        });
    }
    let hwnd = HWND(raw as *mut _);
    unsafe {
        let seq = SendMessageW(hwnd, WM_SET_DELAYED_CLIP, WPARAM(0), LPARAM(0)).0 as u32;
        if seq == 0 {
            Err("Failed to set delayed clipboard".to_string())
        } else {
            Ok(seq)
        }
    }
}

fn copy_wide_into(dst: &mut [u16], s: &str) {
    let wide = to_wide(s);
    let len = wide.len().min(dst.len());
    dst[..len].copy_from_slice(&wide[..len]);
    if let Some(last) = dst.last_mut() {
        *last = 0;
    }
}

pub fn show_balloon(title: &str, body: &str) {
    let raw = TRAY_HWND.load(Ordering::Relaxed);
    if raw == 0 {
        return;
    }
    let hwnd = HWND(raw as *mut _);
    unsafe {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_INFO,
            dwInfoFlags: NIIF_INFO,
            ..Default::default()
        };
        copy_wide_into(&mut nid.szInfoTitle, title);
        copy_wide_into(&mut nid.szInfo, body);
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn spawn_ui_process() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe).arg("--ui").spawn();
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            match ev {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    spawn_ui_process();
                }
                WM_RBUTTONUP => {
                    if let Ok(menu) = CreatePopupMenu() {
                        let cfg = load_config();
                        let open_txt = to_wide("Open SnapPaste");
                        let pause_txt = to_wide(if cfg.paused || cfg.paused_until_epoch.is_some() {
                            "Resume"
                        } else {
                            "Pause"
                        });
                        let pause15_txt = to_wide("Pause for 15 min");
                        let exit_txt = to_wide("Exit");

                        let _ = AppendMenuW(menu, MF_STRING, ID_OPEN, PCWSTR(open_txt.as_ptr()));
                        let _ = AppendMenuW(menu, MF_STRING, ID_PAUSE, PCWSTR(pause_txt.as_ptr()));
                        let _ = AppendMenuW(
                            menu,
                            MF_STRING,
                            ID_PAUSE_15,
                            PCWSTR(pause15_txt.as_ptr()),
                        );
                        let _ = AppendMenuW(menu, MF_STRING, ID_EXIT, PCWSTR(exit_txt.as_ptr()));

                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let _ = SetForegroundWindow(hwnd);
                        let _ = TrackPopupMenu(
                            menu,
                            TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                            pt.x,
                            pt.y,
                            0,
                            hwnd,
                            None,
                        );
                        let _ = DestroyMenu(menu);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            match id {
                ID_OPEN => spawn_ui_process(),
                ID_PAUSE => {
                    let mut cfg = load_config();
                    if cfg.paused || cfg.paused_until_epoch.is_some() {
                        cfg.paused = false;
                        cfg.paused_until_epoch = None;
                    } else {
                        cfg.paused = true;
                    }
                    let _ = save_config(&cfg);
                }
                ID_PAUSE_15 => {
                    let mut cfg = load_config();
                    let until = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs() + 15 * 60)
                        .unwrap_or(0);
                    cfg.paused = false;
                    cfg.paused_until_epoch = Some(until);
                    let _ = save_config(&cfg);
                }
                ID_EXIT => {
                    PostQuitMessage(0);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_SET_DELAYED_CLIP => {
            if OpenClipboard(hwnd).is_ok() {
                let _ = EmptyClipboard();
                let _ = SetClipboardData(CF_DIB, HANDLE(ptr::null_mut()));
                let _ = CloseClipboard();
                let seq = GetClipboardSequenceNumber();
                if let Ok(mut guard) = delayed_clip_store().lock() {
                    if let Some(dc) = guard.as_mut() {
                        dc.seq = seq;
                        dc.set_at = Instant::now();
                    }
                }
                return LRESULT(seq as isize);
            }
            LRESULT(0)
        }
        WM_RENDERFORMAT => {
            if wparam.0 as u32 == CF_DIB {
                let mut should_clear: Option<u32> = None;
                if let Ok(guard) = delayed_clip_store().lock() {
                    if let Some(dc) = guard.as_ref() {
                        if let Ok(hmem) = build_dib_hglobal(&dc.img) {
                            let _ = SetClipboardData(CF_DIB, HANDLE(hmem.0));
                        }
                        // Ignore immediate Win+V Clipboard History peek (< 350 ms)
                        if dc.clear_after_paste && dc.set_at.elapsed() >= Duration::from_millis(350)
                        {
                            should_clear = Some(dc.seq);
                        }
                    }
                }
                if let Some(seq) = should_clear {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(350));
                        if clear_clipboard_if_unchanged(seq) {
                            let mut st = load_state();
                            st.clipboard_active = false;
                            save_state(&st);
                        }
                    });
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run_tray_loop() {
    unsafe {
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let class_name = to_wide("SnapPasteTrayClass");

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(class_name.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            None,
            None,
            hinstance,
            Some(ptr::null()),
        )
        .expect("Failed to create tray window");

        TRAY_HWND.store(hwnd.0 as isize, Ordering::Relaxed);

        let icon = LoadIconW(hinstance, PCWSTR(1 as *const u16))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .unwrap_or_default();
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: icon,
            ..Default::default()
        };
        copy_wide_into(&mut nid.szTip, "SnapPaste — Phone Photo to Clipboard");
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        TRAY_HWND.store(0, Ordering::Relaxed);
    }
}
