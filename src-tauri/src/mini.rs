//! The corner widget: the main window itself, shrunk and kept on top. A second
//! window would load the interface twice.

use crate::db::Db;
#[cfg(windows)]
use tauri::window::Color;
use tauri::{LogicalSize, PhysicalPosition, PhysicalRect, PhysicalSize, WebviewWindow};

const BAR: LogicalSize<f64> = LogicalSize::new(208.0, 276.0);
const MARGIN: f64 = 12.0;
/// `--paper` in tokens.css.
#[cfg(windows)]
const PAPER: Color = Color(0xed, 0xf1, 0xee, 0xff);
#[cfg(windows)]
const CLEAR: Color = Color(0, 0, 0, 0);
const SPOT: &str = "mini_spot";

/// What the full window looked like, to bring it back the same.
pub struct Full {
    position: Option<PhysicalPosition<i32>>,
    size: PhysicalSize<u32>,
    maximized: bool,
}

/// The spot the user dragged the widget to, if all of it is still on a screen.
/// Otherwise the bottom right corner of this one.
fn place(saved: Option<(i32, i32)>, bar: PhysicalSize<u32>, areas: &[PhysicalRect<i32, u32>], here: PhysicalRect<i32, u32>, margin: i32) -> PhysicalPosition<i32> {
    let (w, h) = (bar.width as i32, bar.height as i32);
    let inside = |a: &PhysicalRect<i32, u32>, x: i32, y: i32| {
        x >= a.position.x
            && y >= a.position.y
            && x + w <= a.position.x + a.size.width as i32
            && y + h <= a.position.y + a.size.height as i32
    };
    if let Some((x, y)) = saved.filter(|&(x, y)| areas.iter().any(|a| inside(a, x, y))) {
        return PhysicalPosition::new(x, y);
    }
    PhysicalPosition::new(
        (here.position.x + here.size.width as i32 - w - margin).max(here.position.x),
        (here.position.y + here.size.height as i32 - h - margin).max(here.position.y),
    )
}

fn saved_spot(db: &Db) -> Option<(i32, i32)> {
    let text = db.setting(SPOT).ok()??;
    let (x, y) = text.split_once(',')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

/// `zoom` is the zoom of the page, which the widget has to grow with.
pub fn shrink(w: &WebviewWindow, db: &Db, zoom: f64) -> tauri::Result<Full> {
    let maximized = w.is_maximized()?;
    if maximized {
        w.unmaximize()?;
    }
    let full = Full { position: w.outer_position().ok(), size: w.inner_size()?, maximized };
    if let Err(e) = resize_to_bar(w, db, zoom) {
        let _ = restore(w, &full);
        return Err(e);
    }
    Ok(full)
}

fn resize_to_bar(w: &WebviewWindow, db: &Db, zoom: f64) -> tauri::Result<()> {
    let monitor = w.current_monitor()?.or(w.primary_monitor()?);
    let scale = monitor.as_ref().map_or(1.0, |m| m.scale_factor());
    let zoom = if zoom.is_finite() { zoom.clamp(1.0, 3.0) } else { 1.0 };
    let bar = LogicalSize::new(BAR.width * zoom, BAR.height * zoom);
    w.set_min_size(Some(bar))?;
    w.set_decorations(false)?;
    w.set_always_on_top(true)?;
    fix_size(w, Some(bar))?;
    w.set_size(bar)?;
    if let Some(m) = monitor {
        let areas: Vec<_> = w.available_monitors()?.iter().map(|m| *m.work_area()).collect();
        w.set_position(place(saved_spot(db), bar.to_physical(scale), &areas, *m.work_area(), (MARGIN * scale) as i32))?;
    }
    Ok(())
}

/// Makes the widget see-through. On Windows 11 the system blurs what is behind it
/// and rounds its corners. False where it can't: there the page draws a solid
/// widget with its own corners. The full window is never see-through.
#[cfg(windows)]
pub fn glass(w: &WebviewWindow, on: bool) -> bool {
    use std::ffi::c_void;
    #[repr(C)]
    struct BlurBehind {
        flags: u32,
        enable: i32,
        region: *mut c_void,
        on_maximized: i32,
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(window: *mut c_void, attribute: u32, value: *const i32, size: u32) -> i32;
        fn DwmEnableBlurBehindWindow(window: *mut c_void, blur: *const BlurBehind) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> *mut c_void;
        fn DeleteObject(object: *mut c_void) -> i32;
    }
    const CORNERS: u32 = 33;
    const BACKDROP: u32 = 38;
    let Ok(window) = w.hwnd() else { return false };
    // SAFETY: the window exists, both attributes take one 32 bit value, and the
    // region is only needed during the call. An empty one means see-through, not blurred.
    unsafe {
        let region = CreateRectRgn(0, 0, -1, -1);
        DwmEnableBlurBehindWindow(window.0, &BlurBehind { flags: 3, enable: on.into(), region, on_maximized: 0 });
        DeleteObject(region);
    }
    hide_scroll_corner(window.0, on);
    let set = |attribute, value: i32| unsafe { DwmSetWindowAttribute(window.0, attribute, &value, 4) == 0 };
    // Acrylic and round corners, or nothing and the system's own choice.
    let (backdrop, corners) = if on { (3, 2) } else { (1, 0) };
    let done = set(BACKDROP, backdrop) && set(CORNERS, corners);
    // Elsewhere the system's shadow is a square around the round widget.
    let _ = w.set_shadow(done || !on);
    let _ = w.set_background_color(Some(if on { CLEAR } else { PAPER }));
    done
}

/// WebView2 has a window behind the page with room for scroll bars it never shows.
/// Windows paints the corner between them white, which would shine through.
#[cfg(windows)]
fn hide_scroll_corner(window: *mut std::ffi::c_void, hide: bool) {
    use std::ffi::c_void;
    type Each = unsafe extern "system" fn(*mut c_void, isize) -> i32;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumChildWindows(parent: *mut c_void, each: Each, hide: isize) -> i32;
        fn GetClassNameW(window: *mut c_void, name: *mut u16, max: i32) -> i32;
        fn GetWindowLongW(window: *mut c_void, index: i32) -> i32;
        fn SetWindowLongW(window: *mut c_void, index: i32, value: i32) -> i32;
        fn SetWindowPos(window: *mut c_void, after: *mut c_void, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
        fn RedrawWindow(window: *mut c_void, area: *const c_void, region: *mut c_void, flags: u32) -> i32;
    }
    unsafe extern "system" fn each(window: *mut c_void, hide: isize) -> i32 {
        const STYLE: i32 = -16;
        const SCROLL_BARS: i32 = 0x0030_0000;
        let mut name = [0u16; 64];
        // SAFETY: the window comes from EnumChildWindows and `name` holds 64 characters.
        unsafe {
            let length = GetClassNameW(window, name.as_mut_ptr(), 64).max(0) as usize;
            if String::from_utf16_lossy(&name[..length]) == "Chrome_RenderWidgetHostHWND" {
                let style = GetWindowLongW(window, STYLE);
                SetWindowLongW(window, STYLE, if hide != 0 { style & !SCROLL_BARS } else { style | SCROLL_BARS });
                // Only the frame changed: not size, place, order or focus.
                SetWindowPos(window, std::ptr::null_mut(), 0, 0, 0, 0, 0x37);
            }
        }
        1
    }
    // SAFETY: `each` matches the expected signature; redrawing erases a corner already painted.
    unsafe {
        EnumChildWindows(window, each, hide.into());
        RedrawWindow(window, std::ptr::null(), std::ptr::null_mut(), 0x85);
    }
}

#[cfg(not(windows))]
pub fn glass(_: &WebviewWindow, _: bool) -> bool {
    false
}

/// Windows turns glass solid when another program is in use, which for the
/// widget is nearly always. This has the frame drawn as if it were in use.
#[cfg(windows)]
pub fn stay_clear(w: &WebviewWindow) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn DefWindowProcW(window: *mut std::ffi::c_void, message: u32, w: usize, l: isize) -> isize;
    }
    const WM_NCACTIVATE: u32 = 0x86;
    if let Ok(window) = w.hwnd() {
        // SAFETY: the window exists and this runs on the thread it belongs to.
        unsafe { DefWindowProcW(window.0, WM_NCACTIVATE, 1, 0) };
    }
}

#[cfg(not(windows))]
pub fn stay_clear(_: &WebviewWindow) {}

/// GTK ignores new sizes for a window that can't be resized, so Linux gets an
/// upper limit instead.
fn fix_size(w: &WebviewWindow, at: Option<LogicalSize<f64>>) -> tauri::Result<()> {
    if cfg!(target_os = "linux") { w.set_max_size(at) } else { w.set_resizable(at.is_none()) }
}

/// Back to the full window, remembering where the widget was.
pub fn grow(w: &WebviewWindow, db: &Db, full: &Full) -> tauri::Result<()> {
    if let Ok(p) = w.outer_position() {
        let _ = db.set_setting(SPOT, &format!("{},{}", p.x, p.y));
    }
    restore(w, full)
}

fn restore(w: &WebviewWindow, full: &Full) -> tauri::Result<()> {
    glass(w, false);
    fix_size(w, None)?;
    w.set_always_on_top(false)?;
    w.set_decorations(true)?;
    w.set_min_size(Some(LogicalSize::new(360.0, 420.0)))?;
    w.set_size(full.size)?;
    if let Some(p) = full.position {
        w.set_position(p)?;
    }
    if full.maximized {
        w.maximize()?;
    }
    w.set_focus()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: i32, y: i32, width: u32, height: u32) -> PhysicalRect<i32, u32> {
        PhysicalRect { position: PhysicalPosition::new(x, y), size: PhysicalSize::new(width, height) }
    }

    #[test]
    fn the_widget_never_opens_off_screen() {
        let bar = PhysicalSize::new(368, 52);
        let (left, main) = (area(-1920, 0, 1920, 1040), area(0, 0, 1920, 1040));
        let corner = PhysicalPosition::new(1920 - 368 - 12, 1040 - 52 - 12);
        let at = |saved, areas: &[_]| place(saved, bar, areas, main, 12);
        assert_eq!(at(None, &[main]), corner);
        assert_eq!(at(Some((40, 50)), &[main]), PhysicalPosition::new(40, 50));
        assert_eq!(at(Some((-1000, 50)), &[left, main]), PhysicalPosition::new(-1000, 50));
        // That screen was unplugged, or it would hang over an edge.
        assert_eq!(at(Some((-1000, 50)), &[main]), corner);
        assert_eq!(at(Some((1700, 50)), &[main]), corner);
        // Zoomed in on a small screen: the top with the buttons stays reachable.
        assert_eq!(place(None, PhysicalSize::new(624, 828), &[], area(0, 0, 1280, 720), 12), PhysicalPosition::new(644, 0));
    }
}
