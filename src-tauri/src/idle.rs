//! How long nobody has touched the keyboard or mouse, anywhere on the computer.
//! Only the time since the last input is read, never what was typed.

/// Whether this system can tell. Debug builds can be told by a test.
pub fn supported() -> bool {
    cfg!(any(windows, debug_assertions))
}

#[cfg(windows)]
pub fn seconds() -> Option<i64> {
    #[repr(C)]
    struct LastInput {
        size: u32,
        time: u32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetLastInputInfo(info: *mut LastInput) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTickCount() -> u32;
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHQueryUserNotificationState(state: *mut i32) -> i32;
    }
    let mut info = LastInput { size: std::mem::size_of::<LastInput>() as u32, time: 0 };
    let mut state = 0;
    // SAFETY: both calls only fill in the values passed to them.
    let (known, now, asked) = unsafe { (GetLastInputInfo(&mut info), GetTickCount(), SHQueryUserNotificationState(&mut state)) };
    // 2 to 4: a full-screen app or a presentation. Watching one is not being away.
    if asked == 0 && (2..=4).contains(&state) {
        return Some(0);
    }
    // The tick count starts again at zero every 49 days.
    (known != 0).then(|| i64::from(now.wrapping_sub(info.time) / 1000))
}

#[cfg(not(windows))]
pub fn seconds() -> Option<i64> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::fs::read_to_string(std::env::var_os("STINT_TEST_IDLE")?).ok()?.trim().parse().ok()
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn windows_reports_idle_time() {
        assert!(super::seconds().is_some_and(|s| s >= 0));
    }
}
