use std::sync::Arc;
use parking_lot::Mutex;
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
mod platform {
    use winapi::um::winuser::*;
    use winapi::um::winbase::*;
    use winapi::shared::minwindef::*;
    use winapi::shared::windef::*;

    pub fn get_clipboard_text() -> Option<String> {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return None;
            }

            let h = GetClipboardData(CF_UNICODETEXT);
            if h.is_null() {
                CloseClipboard();
                return None;
            }

            let ptr = GlobalLock(h) as *const u16;
            if ptr.is_null() {
                CloseClipboard();
                return None;
            }

            let mut len = 0;
            while *ptr.add(len) != 0 { len += 1; }
            let slice = std::slice::from_raw_parts(ptr, len);
            let text = String::from_utf16_lossy(slice);

            GlobalUnlock(h);
            CloseClipboard();
            Some(text)
        }
    }

    pub fn set_clipboard_text(text: &str) -> bool {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return false;
            }
            EmptyClipboard();

            let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            let size = utf16.len() * 2;
            let h = GlobalAlloc(0x0042, size);
            if h.is_null() {
                CloseClipboard();
                return false;
            }

            let ptr = GlobalLock(h) as *mut u16;
            std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
            GlobalUnlock(h);
            SetClipboardData(CF_UNICODETEXT, h);
            CloseClipboard();
            true
        }
    }
}

pub struct ClipboardSync {
    last_content: Arc<Mutex<String>>,
    last_check: Arc<Mutex<Instant>>,
    check_interval: Duration,
    enabled: Arc<Mutex<bool>>,
}

impl ClipboardSync {
    pub fn new() -> Self {
        Self {
            last_content: Arc::new(Mutex::new(String::new())),
            last_check: Arc::new(Mutex::new(Instant::now() - Duration::from_secs(10))),
            check_interval: Duration::from_millis(500),
            enabled: Arc::new(Mutex::new(true)),
        }
    }

    pub fn has_changed(&self) -> Option<String> {
        if !*self.enabled.lock() { return None; }

        let mut last_check = self.last_check.lock();
        if last_check.elapsed() < self.check_interval {
            return None;
        }
        *last_check = Instant::now();

        let current = platform::get_clipboard_text().unwrap_or_default();
        let mut last = self.last_content.lock();

        if current != *last && !current.is_empty() {
            let content = current.clone();
            *last = current;
            Some(content)
        } else {
            None
        }
    }

    pub fn set_content(&self, text: &str) {
        *self.last_content.lock() = text.to_string();
        platform::set_clipboard_text(text);
    }

    pub fn set_enabled(&self, enabled: bool) {
        *self.enabled.lock() = enabled;
    }
}

impl Clone for ClipboardSync {
    fn clone(&self) -> Self {
        Self {
            last_content: self.last_content.clone(),
            last_check: self.last_check.clone(),
            check_interval: self.check_interval,
            enabled: self.enabled.clone(),
        }
    }
}
