use winapi::um::winuser::*;
use winapi::um::wingdi::*;
use winapi::um::libloaderapi::GetModuleHandleA;
use winapi::shared::windef::*;
use winapi::shared::minwindef::*;
use std::sync::Mutex;

pub struct Viewer {
    hwnd: HWND,
    frame_data: Mutex<Option<(Vec<u8>, u32, u32)>>,
    running: Mutex<bool>,
    wnd_w: i32,
    wnd_h: i32,
    fps_counter: Mutex<u64>,
    fps_display: Mutex<f64>,
    fps_timer: Mutex<std::time::Instant>,
}

static mut VIEWER: Option<*mut Viewer> = None;

impl Viewer {
    pub fn new(title: &str, width: u32, height: u32) -> Option<Self> {
        unsafe {
            let instance = GetModuleHandleA(std::ptr::null());
            let class_name = b"GamingEnjoy\0";
            let mut wc: WNDCLASSEXA = std::mem::zeroed();
            wc.cbSize = std::mem::size_of::<WNDCLASSEXA>() as u32;
            wc.style = CS_HREDRAW | CS_VREDRAW;
            wc.lpfnWndProc = Some(wnd_proc);
            wc.hInstance = instance;
            wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
            wc.hbrBackground = (COLOR_WINDOWFRAME + 1) as HBRUSH;
            wc.lpszClassName = class_name.as_ptr() as *const i8;
            RegisterClassExA(&wc);

            let mut rc = RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 };
            AdjustWindowRect(&mut rc as *mut _, WS_OVERLAPPEDWINDOW, FALSE);

            let title_c = format!("{}\0", title);
            let hwnd = CreateWindowExA(
                0,
                class_name.as_ptr() as *const i8,
                title_c.as_ptr() as *const i8,
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT, CW_USEDEFAULT,
                rc.right - rc.left, rc.bottom - rc.top,
                std::ptr::null_mut(), std::ptr::null_mut(),
                instance, std::ptr::null_mut(),
            );

            if hwnd.is_null() { return None; }
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);

            let v = Box::new(Self {
                hwnd,
                frame_data: Mutex::new(None),
                running: Mutex::new(true),
                wnd_w: rc.right - rc.left,
                wnd_h: rc.bottom - rc.top,
                fps_counter: Mutex::new(0),
                fps_display: Mutex::new(0.0),
                fps_timer: Mutex::new(std::time::Instant::now()),
            });
            let v = Box::into_raw(v);
            VIEWER = Some(v);
            Some(std::ptr::read(v))
        }
    }

    pub fn update_frame(&self, data: &[u8], width: u32, height: u32) {
        let mut frame = self.frame_data.lock().unwrap();
        *frame = Some((data.to_vec(), width, height));

        let mut counter = self.fps_counter.lock().unwrap();
        *counter += 1;
        let mut timer = self.fps_timer.lock().unwrap();
        let elapsed = timer.elapsed().as_secs_f64();
        if elapsed >= 1.0 {
            let mut display = self.fps_display.lock().unwrap();
            *display = *counter as f64 / elapsed;
            *counter = 0;
            *timer = std::time::Instant::now();
        }

        unsafe { InvalidateRect(self.hwnd, std::ptr::null_mut(), FALSE); }
    }

    pub fn process_messages(&self) -> bool {
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageA(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT { return false; }
                TranslateMessage(&msg);
                DispatchMessageA(&msg);
            }
        }
        *self.running.lock().unwrap()
    }

    pub fn is_running(&self) -> bool { *self.running.lock().unwrap() }
    pub fn hwnd(&self) -> HWND { self.hwnd }

    pub fn fps(&self) -> f64 { *self.fps_display.lock().unwrap() }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let v = match VIEWER { Some(p) => &*p, None => return DefWindowProcA(hwnd, msg, wparam, lparam) };
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let frame = v.frame_data.lock().unwrap();
            if let Some((ref data, w, h)) = *frame {
                let mut bmi: BITMAPINFO = std::mem::zeroed();
                bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                bmi.bmiHeader.biWidth = w as i32;
                bmi.bmiHeader.biHeight = -(h as i32);
                bmi.bmiHeader.biPlanes = 1;
                bmi.bmiHeader.biBitCount = 32;
                bmi.bmiHeader.biCompression = BI_RGB;
                let mut rc: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut rc);
                SetStretchBltMode(hdc, HALFTONE as i32);
                StretchDIBits(hdc, 0, 0, rc.right, rc.bottom, 0, 0, w as i32, h as i32,
                    data.as_ptr() as *const _, &bmi, DIB_RGB_COLORS, SRCCOPY);

                let fps = *v.fps_display.lock().unwrap();
                let fps_text = format!("FPS: {:.1}\0", fps);
                SetBkMode(hdc, TRANSPARENT as i32);
                SetTextColor(hdc, 0x0000FF00);
                TextOutA(hdc, 8, 8, fps_text.as_ptr() as *const i8, fps_text.len() as i32);
            } else {
                let mut rc: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut rc);
                FillRect(hdc, &rc, (COLOR_WINDOWFRAME + 1) as HBRUSH);
                let text = b"Waiting for stream...\0";
                SetBkMode(hdc, TRANSPARENT as i32);
                SetTextColor(hdc, 0x00FFFFFF);
                DrawTextA(hdc, text.as_ptr() as *const i8, -1, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
            EndPaint(hwnd, &mut ps);
            0
        }
        WM_DESTROY => {
            if let Some(v) = VIEWER { *(*v).running.lock().unwrap() = false; }
            PostQuitMessage(0);
            0
        }
        WM_SIZE => {
            if let Some(v) = VIEWER {
                (*v).wnd_w = LOWORD(lparam as u32) as i32;
                (*v).wnd_h = HIWORD(lparam as u32) as i32;
            }
            0
        }
        _ => DefWindowProcA(hwnd, msg, wparam, lparam),
    }
}
