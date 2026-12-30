//! Opens the real app, so it needs a desktop session.
#![cfg(windows)]

use std::{
    process::{Child, Command, ExitStatus},
    thread::sleep,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
            WM_CLOSE,
        },
    },
    core::BOOL,
};

const TIMEOUT: Duration = Duration::from_secs(30);

/// The app, closed by force if the test ends before it does.
struct App(Child);

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl App {
    fn exit_status(&mut self) -> Option<ExitStatus> {
        self.0.try_wait().expect("the app can be waited for")
    }
}

#[test]
fn the_window_opens_and_closing_it_ends_the_app() {
    // Without its own folder, the test would use the library and the key of whoever runs it.
    let data = tempfile::tempdir().expect("a temporary folder can be created");
    let mut app = App(Command::new(env!("CARGO_BIN_EXE_completoad"))
        .env("COMPLETOAD_DATA_DIR", data.path())
        .spawn()
        .expect("the app starts"));

    let window = wait_for("a visible window titled Completoad", || {
        if let Some(status) = app.exit_status() {
            panic!("the app ended before opening a window: {status}");
        }
        visible_windows(app.0.id())
            .into_iter()
            .find(|window| title(*window) == "Completoad")
    });

    // SAFETY: Posting a message is sound even if the window is already gone.
    unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }
        .expect("the window accepts messages");

    let status = wait_for("the app to end", || app.exit_status());
    assert!(status.success(), "{status}");
    assert!(data.path().join("library.db").is_file());
}

fn wait_for<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(start.elapsed() < TIMEOUT, "timed out waiting for {what}");
        sleep(Duration::from_millis(50));
    }
}

fn visible_windows(process_id: u32) -> Vec<HWND> {
    unsafe extern "system" fn collect(window: HWND, windows: LPARAM) -> BOOL {
        // SAFETY: `windows` is the vector passed to `EnumWindows` below, which outlives the call.
        unsafe { (*(windows.0 as *mut Vec<HWND>)).push(window) };
        true.into()
    }

    let mut windows = Vec::new();
    // SAFETY: `collect` only runs during this call and takes the vector it is given.
    unsafe { EnumWindows(Some(collect), LPARAM(&raw mut windows as isize)) }
        .expect("the windows can be listed");

    windows.retain(|window| {
        let mut owner = 0;
        // SAFETY: Both calls only read, and accept a window that is already gone.
        unsafe {
            GetWindowThreadProcessId(*window, Some(&raw mut owner));
            owner == process_id && IsWindowVisible(*window).as_bool()
        }
    });
    windows
}

fn title(window: HWND) -> String {
    let mut buffer = [0; 256];
    // SAFETY: The buffer is valid for the whole call.
    let length = unsafe { GetWindowTextW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length as usize])
}
