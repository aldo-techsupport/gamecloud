use winapi::um::wingdi::*;
use winapi::um::winuser::*;
use winapi::shared::windef::*;
use winapi::shared::minwindef::*;

pub struct CapturedFrame {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

pub struct ScreenCapture {
    width: u32,
    height: u32,
    buffer: Vec<u8>,
    bmi: BITMAPINFO,
}

impl ScreenCapture {
    pub fn new() -> Self {
        let width = unsafe { GetSystemMetrics(SM_CXSCREEN) } as u32;
        let height = unsafe { GetSystemMetrics(SM_CYSCREEN) } as u32;

        let mut bmi: BITMAPINFO = unsafe { std::mem::zeroed() };
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = width as i32;
        bmi.bmiHeader.biHeight = -(height as i32); // top-down
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        let buffer_size = (width * height * 4) as usize;
        let buffer = vec![0u8; buffer_size];

        Self { width, height, buffer, bmi }
    }

    pub fn capture(&mut self) -> Option<CapturedFrame> {
        unsafe {
            let screen_dc = GetDC(std::ptr::null_mut());
            if screen_dc.is_null() {
                return None;
            }

            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_null() {
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                return None;
            }

            let bmp = CreateCompatibleBitmap(screen_dc, self.width as i32, self.height as i32);
            if bmp.is_null() {
                DeleteDC(mem_dc);
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                return None;
            }

            let old_bmp = SelectObject(mem_dc, bmp as *mut _);

            // Copy screen to bitmap
            BitBlt(mem_dc, 0, 0, self.width as i32, self.height as i32,
                   screen_dc, 0, 0, SRCCOPY);

            // Read bitmap pixels
            let lines = GetDIBits(mem_dc, bmp, 0, self.height,
                                  self.buffer.as_mut_ptr() as *mut _,
                                  &mut self.bmi, DIB_RGB_COLORS);

            // Cleanup
            SelectObject(mem_dc, old_bmp);
            DeleteObject(bmp as *mut _);
            DeleteDC(mem_dc);
            ReleaseDC(std::ptr::null_mut(), screen_dc);

            if lines > 0 {
                Some(CapturedFrame {
                    data: self.buffer.clone(),
                    width: self.width,
                    height: self.height,
                })
            } else {
                None
            }
        }
    }

    pub fn width(&self) -> u32 { self.width }
    pub fn height(&self) -> u32 { self.height }
}
