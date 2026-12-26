//! Coming and going: the icon in the corner of the taskbar, hiding instead of closing, and what a second start of the
//! app asks of the first.
use crate::live::home;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, SystemTime};

/// The main window, as Windows knows it.
#[cfg(windows)]
static WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static HIDDEN: AtomicBool = AtomicBool::new(false);
pub static QUIT: AtomicBool = AtomicBool::new(false);

fn note(n: &str) -> std::path::PathBuf { home().join(format!("please-{n}")) }
/// Ask the copy that is already running for something. `false` if nobody answers.
pub fn ask(n: &str) -> bool {
    if !home().exists() || std::fs::write(note(n), "").is_err() { return false }
    for _ in 0..60 { std::thread::sleep(Duration::from_millis(50)); if !note(n).exists() { return true } }
    let _ = std::fs::remove_file(note(n));
    false
}
/// Listen for such requests.
pub fn listen(ctx: eframe::egui::Context) {
    for n in ["show", "quit"] { let _ = std::fs::remove_file(note(n)); }
    std::thread::spawn(move || {
        let mut quit_at: Option<SystemTime> = None;
        loop {
            std::thread::sleep(Duration::from_millis(200));
            if std::fs::remove_file(note("show")).is_ok() { show(); ctx.request_repaint() }
            if note("quit").exists() && quit_at.is_none() { quit_at = Some(SystemTime::now()); QUIT.store(true, Relaxed); show(); ctx.request_repaint() }
            // A window that does not answer has saved everything a moment ago anyway.
            if quit_at.is_some_and(|t| t.elapsed().is_ok_and(|e| e > Duration::from_millis(1500))) { let _ = std::fs::remove_file(note("quit")); std::process::exit(0) }
        }
    });
}
pub fn left() { let _ = std::fs::remove_file(note("quit")); }

/// Something arrived while the window is hidden, where it cannot make a sound itself.
pub fn nudge() {
    static BELL: std::sync::OnceLock<crate::audio::Audio> = std::sync::OnceLock::new();
    if HIDDEN.load(Relaxed) { BELL.get_or_init(Default::default).chime(&[(523.3, 0.0), (659.3, 0.12)], 0.8) }
}

/// The main window for other parts that draw into it.
#[cfg(windows)]
pub fn window_number() -> isize { WINDOW.load(Relaxed) }

#[cfg(windows)]
mod sys {
    use super::*;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow};
    fn window() -> Option<HWND> { let w = WINDOW.load(Relaxed); (w != 0).then_some(HWND(w as *mut _)) }
    pub fn know(cc: &eframe::CreationContext<'_>) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(h) = cc.window_handle() && let RawWindowHandle::Win32(w) = h.as_raw() { WINDOW.store(w.hwnd.get(), Relaxed) }
    }
    pub fn show() { if let Some(w) = window() { HIDDEN.store(false, Relaxed); unsafe { let _ = ShowWindow(w, if IsIconic(w).as_bool() { SW_RESTORE } else { SW_SHOW }); let _ = SetForegroundWindow(w); } } }
    pub fn hide() -> bool { let Some(w) = window() else { return false }; HIDDEN.store(true, Relaxed); unsafe { let _ = ShowWindow(w, SW_HIDE); } true }

    /// The keyboard belongs to our own drawing. The jukebox's player is a window inside ours that takes it when it opens
    /// or is clicked, and nobody has it once that window goes.
    pub fn keep_keys() {
        use windows::Win32::UI::{Input::KeyboardAndMouse::{GetFocus, SetFocus}, WindowsAndMessaging::GetForegroundWindow};
        if let Some(w) = window() { unsafe { if GetForegroundWindow() == w && GetFocus() != w { let _ = SetFocus(Some(w)); } } }
    }

    /// The icon by the clock. Keep what this returns for as long as it should be there.
    pub fn tray(ctx: &eframe::egui::Context) -> Option<tray_icon::TrayIcon> {
        use tray_icon::menu::{Menu, MenuEvent, MenuItem};
        use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
        let i = crate::art::app_icon();
        let icon = Icon::from_rgba(i.rgba.clone(), i.width, i.height).ok()?;
        let (open, quit) = (MenuItem::new("Open Porchlight", true, None), MenuItem::new("Quit", true, None));
        let menu = Menu::new();
        menu.append(&open).ok()?;
        menu.append(&quit).ok()?;
        let (o, q) = (open.id().clone(), quit.id().clone());
        let (c1, c2) = (ctx.clone(), ctx.clone());
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| { if e.id == o { show() } if e.id == q { QUIT.store(true, Relaxed); show() } c1.request_repaint() }));
        TrayIconEvent::set_event_handler(Some(move |e| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { show(); c2.request_repaint() }));
        TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_tooltip("Porchlight").with_icon(icon).build().ok()
    }
}
#[cfg(not(windows))]
mod sys {
    pub fn know(_: &eframe::CreationContext<'_>) {}
    pub fn show() {}
    pub fn keep_keys() {}
    pub fn hide() -> bool { false }
}
pub use sys::*;
