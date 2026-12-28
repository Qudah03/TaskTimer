//! The corner bar: the main window itself, shrunk and kept on top. A second
//! window would load the interface twice.

use crate::db::Db;
use tauri::{LogicalSize, PhysicalPosition, PhysicalRect, PhysicalSize, WebviewWindow};

const BAR: LogicalSize<f64> = LogicalSize::new(408.0, 52.0);
const MARGIN: f64 = 12.0;
const SPOT: &str = "mini_spot";

/// What the full window looked like, to bring it back the same.
pub struct Full {
    position: Option<PhysicalPosition<i32>>,
    size: PhysicalSize<u32>,
    maximized: bool,
}

/// The spot the user dragged the bar to, if all of it is still on a screen.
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
        here.position.x + here.size.width as i32 - w - margin,
        here.position.y + here.size.height as i32 - h - margin,
    )
}

fn saved_spot(db: &Db) -> Option<(i32, i32)> {
    let text = db.setting(SPOT).ok()??;
    let (x, y) = text.split_once(',')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

/// `zoom` is the zoom of the page, which the bar has to grow with.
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

/// GTK ignores new sizes for a window that can't be resized, so Linux gets an
/// upper limit instead.
fn fix_size(w: &WebviewWindow, at: Option<LogicalSize<f64>>) -> tauri::Result<()> {
    if cfg!(target_os = "linux") { w.set_max_size(at) } else { w.set_resizable(at.is_none()) }
}

/// Back to the full window, remembering where the bar was.
pub fn grow(w: &WebviewWindow, db: &Db, full: &Full) -> tauri::Result<()> {
    if let Ok(p) = w.outer_position() {
        let _ = db.set_setting(SPOT, &format!("{},{}", p.x, p.y));
    }
    restore(w, full)
}

fn restore(w: &WebviewWindow, full: &Full) -> tauri::Result<()> {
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
    fn the_bar_never_opens_off_screen() {
        let bar = PhysicalSize::new(368, 52);
        let (left, main) = (area(-1920, 0, 1920, 1040), area(0, 0, 1920, 1040));
        let corner = PhysicalPosition::new(1920 - 368 - 12, 1040 - 52 - 12);
        let at = |saved, areas: &[_]| place(saved, bar, areas, main, 12);
        assert_eq!(at(None, &[main]), corner);
        assert_eq!(at(Some((40, 50)), &[main]), PhysicalPosition::new(40, 50));
        assert_eq!(at(Some((-1000, 50)), &[left, main]), PhysicalPosition::new(-1000, 50));
        // That screen was unplugged, or the bar would hang over an edge.
        assert_eq!(at(Some((-1000, 50)), &[main]), corner);
        assert_eq!(at(Some((1700, 50)), &[main]), corner);
    }
}
