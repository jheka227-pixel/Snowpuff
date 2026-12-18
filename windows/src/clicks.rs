//! Ctrl-clicks on the wallpaper, for throwing snowballs into its picture, and on the snow, for building snowmen: a
//! low-level mouse hook on a thread of its own, set only while a fight is on or snowmen can be built, and taken away
//! when neither is. It hands each Ctrl-click on the desktop of a display with a
//! fight to the snow's loop and keeps it from the desktop, which would otherwise select the icons under it; every other
//! click goes on untouched. The hook must answer at once, or Windows takes it away.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};

use windows::Win32::Foundation::{HANDLE, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentThreadId, SetEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_SHIFT, VK_MENU};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GA_ROOT, GetAncestor, GetMessageW, HC_ACTION, MSG, MSLLHOOKSTRUCT, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, WH_MOUSE_LL, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_QUIT, WindowFromPoint,
};

use crate::log;
use crate::tracker::class_name;

/// The displays a fight is on, in physical pixels on the shared desktop: the hook takes clicks over these alone.
static FIGHTING: Mutex<Vec<RECT>> = Mutex::new(Vec::new());
/// The click taken, whose button's release is kept from the desktop too.
static HELD: AtomicBool = AtomicBool::new(false);
/// The event that wakes the snow's loop.
static WAKE: AtomicIsize = AtomicIsize::new(0);
/// The hook's thread while it is set, to be told to take it away.
static THREAD: AtomicU32 = AtomicU32::new(0);
/// Clicks taken, in physical pixels on the shared desktop, for the snow's loop to throw.
static TAKEN: Mutex<Vec<(i32, i32)>> = Mutex::new(Vec::new());
/// Where the snow lies deep enough for a snowman, and where snowmen stand, in physical pixels (fork addition).
static SNOW: Mutex<Vec<RECT>> = Mutex::new(Vec::new());
/// Ctrl-clicks taken on the snow, for the snow's loop to build snowmen with.
static BUILT: Mutex<Vec<(i32, i32)>> = Mutex::new(Vec::new());
/// Where prank sausages stand, in physical pixels; Ctrl+Alt-clicks on them, and Ctrl+Alt-clicks on a fight's desktop
/// that send one.
static SAUSAGES: Mutex<Vec<RECT>> = Mutex::new(Vec::new());
static SAUSAGE_HITS: Mutex<Vec<(i32, i32)>> = Mutex::new(Vec::new());
/// Fork: Shift+Ctrl-clicks on a fight's desktop, for super snowballs; where magic gifts lie, and Ctrl-clicks on them.
static SUPERS: Mutex<Vec<(i32, i32)>> = Mutex::new(Vec::new());
static GIFTS: Mutex<Vec<RECT>> = Mutex::new(Vec::new());
static GIFT_HITS: Mutex<Vec<(i32, i32)>> = Mutex::new(Vec::new());
/// Fork: where built snowmen stand, and Ctrl+Shift-clicks on them that knock them over.
static STANDING: Mutex<Vec<RECT>> = Mutex::new(Vec::new());
static KNOCKS: Mutex<Vec<(i32, i32)>> = Mutex::new(Vec::new());

/// Where built snowmen stand now, in physical pixels (fork addition).
pub fn set_standing(standing: Vec<RECT>) {
    if let Ok(mut areas) = STANDING.lock() {
        *areas = standing;
    }
}

/// The Ctrl+Shift-clicks on standing snowmen taken since this was last asked.
pub fn take_knocks() -> Vec<(i32, i32)> {
    KNOCKS.lock().map(|mut taken| std::mem::take(&mut *taken)).unwrap_or_default()
}

fn over_standing(point: POINT) -> bool {
    STANDING.lock().is_ok_and(|areas| areas.iter().any(|a| point.x >= a.left && point.x < a.right && point.y >= a.top && point.y < a.bottom))
}

/// Where magic gifts lie now, in physical pixels (fork addition).
pub fn set_gifts(gifts: Vec<RECT>) {
    if let Ok(mut areas) = GIFTS.lock() {
        *areas = gifts;
    }
}

/// The Shift+Ctrl-clicks for super snowballs taken since this was last asked.
pub fn take_supers() -> Vec<(i32, i32)> {
    SUPERS.lock().map(|mut taken| std::mem::take(&mut *taken)).unwrap_or_default()
}

/// The Ctrl-clicks on magic gifts taken since this was last asked.
pub fn take_gift_hits() -> Vec<(i32, i32)> {
    GIFT_HITS.lock().map(|mut taken| std::mem::take(&mut *taken)).unwrap_or_default()
}

fn over_gift(point: POINT) -> bool {
    GIFTS.lock().is_ok_and(|areas| areas.iter().any(|a| point.x >= a.left && point.x < a.right && point.y >= a.top && point.y < a.bottom))
}
static PRANKS: Mutex<Vec<(i32, i32)>> = Mutex::new(Vec::new());

/// The displays a fight is on now, telling the snow's loop through `wake`: the hook is set while there are any and taken
/// away once there are none.
/// `snow` is where snowmen can be built, or none while building them is off: the hook stays set while it is on, so it
/// isn't set and taken away again each time a drift comes and goes.
pub fn follow(fighting: Vec<RECT>, snow: Option<Vec<RECT>>, sausages: Vec<RECT>, wake: isize) {
    let on = !fighting.is_empty() || snow.is_some() || !sausages.is_empty();
    if let Ok(mut areas) = SAUSAGES.lock() {
        *areas = sausages;
    }
    let snow = snow.unwrap_or_default();
    if let Ok(mut areas) = FIGHTING.lock() {
        *areas = fighting;
    }
    if let Ok(mut areas) = SNOW.lock() {
        *areas = snow;
    }
    WAKE.store(wake, Ordering::Relaxed);
    let thread = THREAD.load(Ordering::Relaxed);
    if on && thread == 0 {
        start();
    } else if !on && thread != 0 {
        THREAD.store(0, Ordering::Relaxed);
        unsafe {
            let _ = PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

fn start() {
    THREAD.store(u32::MAX, Ordering::Relaxed);
    let _ = std::thread::Builder::new().name("clicks".into()).spawn(|| unsafe {
        THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let hook = match SetWindowsHookExW(WH_MOUSE_LL, Some(hook), Some(instance.into()), 0) {
            Ok(hook) => hook,
            Err(error) => {
                log!("no Ctrl-clicks: {error}");
                THREAD.store(0, Ordering::Relaxed);
                return;
            }
        };
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let _ = UnhookWindowsHookEx(hook);
    });
}

/// The Ctrl-clicks taken since this was last asked.
pub fn take() -> Vec<(i32, i32)> {
    TAKEN.lock().map(|mut taken| std::mem::take(&mut *taken)).unwrap_or_default()
}

/// The Ctrl-clicks on the snow taken since this was last asked.
pub fn take_built() -> Vec<(i32, i32)> {
    BUILT.lock().map(|mut taken| std::mem::take(&mut *taken)).unwrap_or_default()
}

/// Ctrl+Alt-clicks on a fight's desktop since this was last asked: each sends a sausage.
pub fn take_pranks() -> Vec<(i32, i32)> {
    PRANKS.lock().map(|mut taken| std::mem::take(&mut *taken)).unwrap_or_default()
}

/// Ctrl+Alt-clicks on a sausage since this was last asked: each takes it away.
pub fn take_sausage_hits() -> Vec<(i32, i32)> {
    SAUSAGE_HITS.lock().map(|mut taken| std::mem::take(&mut *taken)).unwrap_or_default()
}

fn over_sausage(point: POINT) -> bool {
    SAUSAGES.lock().is_ok_and(|areas| areas.iter().any(|a| point.x >= a.left && point.x < a.right && point.y >= a.top && point.y < a.bottom))
}

/// Takes a click into `queue` and keeps it, and its button's release, from whatever is under it.
fn take_into(queue: &Mutex<Vec<(i32, i32)>>, point: POINT) -> LRESULT {
    if let Ok(mut taken) = queue.lock() {
        taken.push((point.x, point.y));
    }
    unsafe {
        let _ = SetEvent(HANDLE(WAKE.load(Ordering::Relaxed) as _));
    }
    HELD.store(true, Ordering::Relaxed);
    LRESULT(1)
}

/// Whether a point is where a snowman can be built or grown.
fn over_snow(point: POINT) -> bool {
    SNOW.lock().is_ok_and(|areas| areas.iter().any(|a| point.x >= a.left && point.x < a.right && point.y >= a.top && point.y < a.bottom))
}

/// Whether a point is on the desktop of a display a fight is on: its icons, or the wallpaper behind them.
fn fighting_desktop_at(point: POINT) -> bool {
    let over =
        FIGHTING.lock().is_ok_and(|areas| areas.iter().any(|a| point.x >= a.left && point.x < a.right && point.y >= a.top && point.y < a.bottom));
    if !over {
        return false;
    }
    unsafe {
        let window = WindowFromPoint(point);
        if window.is_invalid() {
            return false;
        }
        let root = GetAncestor(window, GA_ROOT);
        [window, root].into_iter().any(|window| matches!(class_name(window).as_str(), "SysListView32" | "SHELLDLL_DefView" | "WorkerW" | "Progman"))
    }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let ctrl = GetAsyncKeyState(VK_CONTROL.0 as i32) < 0;
            let alt = GetAsyncKeyState(VK_MENU.0 as i32) < 0;
            match wparam.0 as u32 {
                WM_LBUTTONDOWN if ctrl && alt && over_sausage(info.pt) => return take_into(&SAUSAGE_HITS, info.pt),
                WM_LBUTTONDOWN if ctrl && alt && fighting_desktop_at(info.pt) => return take_into(&PRANKS, info.pt),
                WM_LBUTTONDOWN if ctrl && over_gift(info.pt) => return take_into(&GIFT_HITS, info.pt),
                WM_LBUTTONDOWN if ctrl && GetAsyncKeyState(VK_SHIFT.0 as i32) < 0 && over_standing(info.pt) => {
                    return take_into(&KNOCKS, info.pt);
                }
                WM_LBUTTONDOWN if ctrl && GetAsyncKeyState(VK_SHIFT.0 as i32) < 0 && fighting_desktop_at(info.pt) => {
                    return take_into(&SUPERS, info.pt);
                }
                WM_LBUTTONDOWN if GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 && over_snow(info.pt) => {
                    if let Ok(mut taken) = BUILT.lock() {
                        taken.push((info.pt.x, info.pt.y));
                    }
                    let _ = SetEvent(HANDLE(WAKE.load(Ordering::Relaxed) as _));
                    HELD.store(true, Ordering::Relaxed);
                    return LRESULT(1);
                }
                WM_LBUTTONDOWN if GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 && fighting_desktop_at(info.pt) => {
                    if let Ok(mut taken) = TAKEN.lock() {
                        taken.push((info.pt.x, info.pt.y));
                    }
                    let _ = SetEvent(HANDLE(WAKE.load(Ordering::Relaxed) as _));
                    HELD.store(true, Ordering::Relaxed);
                    return LRESULT(1);
                }
                WM_LBUTTONUP if HELD.swap(false, Ordering::Relaxed) => return LRESULT(1),
                _ => {}
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }
}
