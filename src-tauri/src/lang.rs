//! Stint speaks English and German. The interface has its own texts; these are
//! the messages that start in Rust.

use std::sync::atomic::{AtomicBool, Ordering};

static GERMAN: AtomicBool = AtomicBool::new(false);

pub fn set_german(on: bool) {
    GERMAN.store(on, Ordering::Relaxed);
}

pub fn german() -> bool {
    GERMAN.load(Ordering::Relaxed)
}

/// `t!("English {name}", "Deutsch {name}")` formats whichever is in use.
#[macro_export]
macro_rules! t {
    ($en:literal, $de:literal) => {
        if $crate::lang::german() { format!($de) } else { format!($en) }
    };
}
