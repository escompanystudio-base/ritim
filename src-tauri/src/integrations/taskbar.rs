//! Görev çubuğu küçük resim düğmeleri ve ilerleme çubuğu ("taskbar-mediacontrol" eklentisi).

use crate::page;
use crate::state::{AppState, Change, PlayerState};
use std::time::{Duration, Instant};
use tauri::window::{ProgressBarState, ProgressBarStatus};
use tauri::{AppHandle, Manager};

#[cfg(windows)]
mod imp {
    use crate::page;
    use serde_json::Value;
    use std::cell::RefCell;
    use std::sync::OnceLock;
    use tauri::AppHandle;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{
        DefSubclassProc, ITaskbarList3, SetWindowSubclass, TaskbarList, THBF_DISMISSONCLICK,
        THBF_ENABLED, THBF_HIDDEN, THBN_CLICKED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, HICON, LR_DEFAULTCOLOR, WM_COMMAND};

    static APP: OnceLock<AppHandle> = OnceLock::new();

    const ICON_PLAY: &[u8] = include_bytes!("../../icons/thumb/play.png");
    const ICON_PAUSE: &[u8] = include_bytes!("../../icons/thumb/pause.png");
    const ICON_NEXT: &[u8] = include_bytes!("../../icons/thumb/next.png");
    const ICON_PREV: &[u8] = include_bytes!("../../icons/thumb/prev.png");
    const ICON_LIKE: &[u8] = include_bytes!("../../icons/thumb/like.png");
    const ICON_DISLIKE: &[u8] = include_bytes!("../../icons/thumb/dislike.png");

    struct Icons {
        play: HICON,
        pause: HICON,
        next: HICON,
        prev: HICON,
        like: HICON,
        dislike: HICON,
    }

    struct Bar {
        list: ITaskbarList3,
        hwnd: HWND,
        icons: Icons,
        added: bool,
    }

    thread_local! {
        static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
    }

    fn icon(png: &[u8]) -> HICON {
        // CreateIconFromResourceEx PNG verisini doğrudan kabul eder (Vista+).
        unsafe { CreateIconFromResourceEx(png, true, 0x0003_0000, 32, 32, LR_DEFAULTCOLOR).unwrap_or_default() }
    }

    fn tip(s: &str) -> [u16; 260] {
        let mut out = [0u16; 260];
        for (i, c) in s.encode_utf16().take(259).enumerate() {
            out[i] = c;
        }
        out
    }

    fn buttons(b: &Bar, paused: bool, likes: bool, liked: bool, enabled: bool) -> [THUMBBUTTON; 5] {
        let mk = |id: u32, icon: HICON, t: &str, visible: bool| THUMBBUTTON {
            dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
            iId: id,
            iBitmap: 0,
            hIcon: icon,
            szTip: tip(t),
            dwFlags: if visible && enabled { THBF_ENABLED | THBF_DISMISSONCLICK } else { THBF_HIDDEN },
        };
        [
            mk(1, b.icons.prev, "Önceki", true),
            mk(2, if paused { b.icons.play } else { b.icons.pause }, if paused { "Oynat" } else { "Duraklat" }, true),
            mk(3, b.icons.next, "Sonraki", true),
            mk(4, b.icons.like, if liked { "Beğeniyi kaldır" } else { "Beğen" }, likes),
            mk(5, b.icons.dislike, "Beğenme", likes),
        ]
    }

    unsafe extern "system" fn subclass_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        if msg == WM_COMMAND && ((wparam.0 >> 16) & 0xffff) as u32 == THBN_CLICKED {
            if let Some(app) = APP.get() {
                let cmd = match wparam.0 & 0xffff {
                    1 => "previous",
                    2 => "playPause",
                    3 => "next",
                    4 => "like",
                    5 => "dislike",
                    _ => "",
                };
                if !cmd.is_empty() {
                    page::command(app, cmd, Value::Null);
                }
            }
            return LRESULT(0);
        }
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    /// Ana iş parçacığında çağrılmalı.
    pub fn init(app: &AppHandle, raw_hwnd: isize) {
        let _ = APP.set(app.clone());
        let hwnd = HWND(raw_hwnd as *mut _);
        unsafe {
            let list: ITaskbarList3 = match CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) {
                Ok(l) => l,
                Err(e) => {
                    log::warn!("Görev çubuğu arayüzü alınamadı: {e}");
                    return;
                }
            };
            let _ = list.HrInit();
            let _ = SetWindowSubclass(hwnd, Some(subclass_proc), 0x5249_5449, 0);
            let icons = Icons {
                play: icon(ICON_PLAY),
                pause: icon(ICON_PAUSE),
                next: icon(ICON_NEXT),
                prev: icon(ICON_PREV),
                like: icon(ICON_LIKE),
                dislike: icon(ICON_DISLIKE),
            };
            BAR.with(|b| *b.borrow_mut() = Some(Bar { list, hwnd, icons, added: false }));
        }
    }

    /// Ana iş parçacığında çağrılmalı.
    pub fn update(paused: bool, likes: bool, liked: bool, enabled: bool) {
        BAR.with(|cell| {
            let mut guard = cell.borrow_mut();
            let Some(bar) = guard.as_mut() else { return };
            let btns = buttons(bar, paused, likes, liked, enabled);
            unsafe {
                if !bar.added {
                    if bar.list.ThumbBarAddButtons(bar.hwnd, &btns).is_ok() {
                        bar.added = true;
                        log::info!("Görev çubuğu düğmeleri eklendi");
                    }
                } else {
                    let _ = bar.list.ThumbBarUpdateButtons(bar.hwnd, &btns);
                }
            }
        });
    }
}

fn set_progress(app: &AppHandle, s: &PlayerState, enabled: bool) {
    let Some(w) = app.get_webview_window(page::MAIN) else { return };
    let state = if enabled && s.has_song && s.duration > 0.0 {
        ProgressBarState {
            status: Some(if s.is_paused { ProgressBarStatus::Paused } else { ProgressBarStatus::Normal }),
            progress: Some(((s.elapsed / s.duration) * 100.0).clamp(0.0, 100.0) as u64),
        }
    } else {
        ProgressBarState { status: Some(ProgressBarStatus::None), progress: None }
    };
    let _ = w.set_progress_bar(state);
}

pub fn start(app: &AppHandle) {
    #[cfg(windows)]
    {
        if let Some(w) = app.get_webview_window(page::MAIN) {
            if let Ok(h) = w.hwnd() {
                let raw = h.0 as isize;
                let app2 = app.clone();
                let _ = app.run_on_main_thread(move || imp::init(&app2, raw));
            }
        }
    }
    let state = app.state::<AppState>();
    let mut events = state.events.subscribe();
    let mut cfg_events = state.config_events.subscribe();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut last_progress = Instant::now() - Duration::from_secs(10);
        let mut last = PlayerState::default();
        loop {
            let refresh_buttons;
            tokio::select! {
                ev = events.recv() => {
                    let ev = match ev {
                        Ok(ev) => ev,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        Err(_) => continue,
                    };
                    refresh_buttons = ev.change != Change::Tick
                        || ev.state.is_paused != last.is_paused;
                    last = ev.state;
                }
                id = cfg_events.recv() => {
                    if !matches!(id.as_deref(), Ok("taskbar-mediacontrol")) { continue; }
                    refresh_buttons = true;
                    last_progress = Instant::now() - Duration::from_secs(10);
                }
            }
            let cfg = app.state::<AppState>().cfg();
            let enabled = cfg.enabled("taskbar-mediacontrol");
            if last_progress.elapsed() >= Duration::from_secs(2) || refresh_buttons {
                last_progress = Instant::now();
                set_progress(&app, &last, enabled && cfg.opt_bool("taskbar-mediacontrol", "progress"));
            }
            #[cfg(windows)]
            if refresh_buttons {
                let paused = last.is_paused || !last.has_song;
                let likes = cfg.opt_bool("taskbar-mediacontrol", "likeButtons");
                let liked = last.like_status == "LIKE";
                let _ = app.run_on_main_thread(move || imp::update(paused, likes, liked, enabled));
            }
        }
    });
}
