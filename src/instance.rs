use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForSingleObject,
};

static CTX: OnceLock<egui::Context> = OnceLock::new();

/// Returns false when Sweep is already running; that window is brought to the front instead.
pub fn claim() -> bool {
    let name: Vec<u16> = "Local\\sweep-show".encode_utf16().chain(Some(0)).collect();
    let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
    if event.is_null() {
        return true;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            SetEvent(event);
            CloseHandle(event);
        }
        return false;
    }
    // The handle stays open for the life of the process.
    let event = event as usize;
    std::thread::spawn(move || {
        while unsafe { WaitForSingleObject(event as _, INFINITE) } == WAIT_OBJECT_0 {
            if let Some(ctx) = CTX.get() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                ctx.request_repaint();
            }
        }
    });
    true
}

pub fn set_context(ctx: &egui::Context) {
    let _ = CTX.set(ctx.clone());
}
