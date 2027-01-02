//! Ctrl-C while an entry of `zeno repl` runs (decision 166.1).
//!
//! While an entry runs, Ctrl-C sets `PRESSED` instead of ending the
//! process, and the interpreter stops the entry at its next round of a
//! loop or its next call (`Interpreter::tick`), as an error with the
//! line it was on. The REPL goes on. At the prompt Ctrl-C ends the REPL,
//! as it did before: the handler is there only while an entry runs.
//!
//! The two calls are the system's own: `signal` in the C library on
//! Linux, macOS and the BSDs, `SetConsoleCtrlHandler` in kernel32 on
//! Windows. Both are linked into every Rust program already, so Zeno
//! keeps its rule of no crates (the `[dependencies]` of Cargo.toml).

use std::sync::atomic::{AtomicBool, Ordering};

/// Set by Ctrl-C while an entry runs, and cleared when it is seen.
pub static PRESSED: AtomicBool = AtomicBool::new(false);

/// Whether Ctrl-C was pressed since this was last asked.
#[inline]
pub fn pressed() -> bool {
    PRESSED.load(Ordering::Relaxed) && PRESSED.swap(false, Ordering::Relaxed)
}

/// Ctrl-C stops the entry, not the REPL, until this is dropped.
pub struct Listening {
    #[cfg(unix)]
    before: usize,
}

#[cfg(unix)]
mod system {
    use std::ffi::c_int;
    pub const SIGINT: c_int = 2;
    extern "C" {
        pub fn signal(signum: c_int, handler: usize) -> usize;
    }
    /// Only an atomic store: all a signal handler may safely do.
    pub extern "C" fn on_interrupt(_: c_int) {
        super::PRESSED.store(true, super::Ordering::Relaxed);
    }
}

#[cfg(windows)]
mod system {
    pub type Handler = unsafe extern "system" fn(u32) -> i32;
    #[link(name = "kernel32")]
    extern "system" {
        pub fn SetConsoleCtrlHandler(handler: Option<Handler>, add: i32) -> i32;
    }
    /// Ctrl-C (0) is taken; Ctrl-Break, closing the window and the rest
    /// go on to end the process as before.
    pub unsafe extern "system" fn on_interrupt(kind: u32) -> i32 {
        if kind == 0 {
            super::PRESSED.store(true, super::Ordering::Relaxed);
            1
        } else {
            0
        }
    }
}

/// From here until what this gives is dropped, Ctrl-C stops the entry.
pub fn listen() -> Listening {
    PRESSED.store(false, Ordering::Relaxed);
    #[cfg(unix)]
    {
        // SAFETY: `signal` with a handler that only stores to an atomic.
        let before = unsafe { system::signal(system::SIGINT, system::on_interrupt as *const () as usize) };
        Listening { before }
    }
    #[cfg(windows)]
    {
        // SAFETY: the handler only stores to an atomic.
        unsafe { system::SetConsoleCtrlHandler(Some(system::on_interrupt), 1) };
        Listening {}
    }
    #[cfg(not(any(unix, windows)))]
    {
        Listening {}
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        // SAFETY: putting back what `signal` gave, or taking the handler
        // added above off the list.
        #[cfg(unix)]
        unsafe {
            system::signal(system::SIGINT, self.before);
        }
        #[cfg(windows)]
        unsafe {
            system::SetConsoleCtrlHandler(Some(system::on_interrupt), 0);
        }
        PRESSED.store(false, Ordering::Relaxed);
    }
}
