use winapi::shared::dxgi::*;
use winapi::shared::dxgi1_2::*;
use winapi::shared::dxgiformat::*;
use winapi::shared::windef::*;
use winapi::shared::minwindef::*;
use winapi::shared::ntdef::HRESULT;
use winapi::um::d3d11::*;
use winapi::um::d3dcommon::*;
use winapi::um::wingdi::*;
use winapi::um::winuser::*;
use winapi::Interface;
use std::ptr;
use std::mem;

#[derive(Clone, Debug)]
pub struct MonitorInfo {
    pub index: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub is_primary: bool,
    pub rect: (i32, i32, i32, i32),
}

pub struct GdiFallbackCapture {
    width: u32,
    height: u32,
    buffer: Vec<u8>,
    bmi: BITMAPINFO,
}

impl GdiFallbackCapture {
    pub fn new() -> Self {
        let width = unsafe { GetSystemMetrics(SM_CXSCREEN) } as u32;
        let height = unsafe { GetSystemMetrics(SM_CYSCREEN) } as u32;

        let mut bmi: BITMAPINFO = unsafe { mem::zeroed() };
        bmi.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = width as i32;
        bmi.bmiHeader.biHeight = -(height as i32);
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        let buffer = vec![0u8; (width * height * 4) as usize];
        Self { width, height, buffer, bmi }
    }

    pub fn capture(&mut self) -> Option<&[u8]> {
        unsafe {
            let screen_dc = GetDC(ptr::null_mut());
            if screen_dc.is_null() { return None; }
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_null() { ReleaseDC(ptr::null_mut(), screen_dc); return None; }
            let bmp = CreateCompatibleBitmap(screen_dc, self.width as i32, self.height as i32);
            if bmp.is_null() { DeleteDC(mem_dc); ReleaseDC(ptr::null_mut(), screen_dc); return None; }
            let old_bmp = SelectObject(mem_dc, bmp as *mut _);
            BitBlt(mem_dc, 0, 0, self.width as i32, self.height as i32, screen_dc, 0, 0, SRCCOPY);
            GetDIBits(mem_dc, bmp, 0, self.height, self.buffer.as_mut_ptr() as *mut _, &mut self.bmi, DIB_RGB_COLORS);
            SelectObject(mem_dc, old_bmp);
            DeleteObject(bmp as *mut _);
            DeleteDC(mem_dc);
            ReleaseDC(ptr::null_mut(), screen_dc);
            Some(&self.buffer)
        }
    }

    pub fn width(&self) -> u32 { self.width }
    pub fn height(&self) -> u32 { self.height }
}

pub struct D3dDevice {
    pub device: *mut ID3D11Device,
    pub context: *mut ID3D11DeviceContext,
}

impl D3dDevice {
    pub fn new() -> Result<Self, HRESULT> {
        unsafe {
            let mut device: *mut ID3D11Device = ptr::null_mut();
            let mut context: *mut ID3D11DeviceContext = ptr::null_mut();
            let feature_levels = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1];

            let hr = D3D11CreateDevice(
                ptr::null_mut(),
                winapi::um::d3dcommon::D3D_DRIVER_TYPE_HARDWARE,
                ptr::null_mut(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                feature_levels.as_ptr(),
                feature_levels.len() as u32,
                D3D11_SDK_VERSION,
                &mut device,
                ptr::null_mut(),
                &mut context,
            );

            if hr != 0 { return Err(hr); }
            Ok(Self { device, context })
        }
    }
}

impl Drop for D3dDevice {
    fn drop(&mut self) {
        unsafe {
            if !self.device.is_null() { (*self.device).Release(); }
            if !self.context.is_null() { (*self.context).Release(); }
        }
    }
}

pub struct DxgiCapture {
    duplication: *mut IDXGIOutputDuplication,
    staging: *mut ID3D11Texture2D,
    device: D3dDevice,
    width: u32,
    height: u32,
    buffer: Vec<u8>,
}

impl DxgiCapture {
    pub fn new(monitor_idx: u32) -> Result<Self, String> {
        unsafe {
            let device = D3dDevice::new().map_err(|h| format!("D3D11 device: 0x{:x}", h))?;

            let mut dxgi_device: *mut IDXGIDevice = ptr::null_mut();
            let hr = (*device.device).QueryInterface(
                &IDXGIDevice::uuidof(),
                &mut dxgi_device as *mut *mut _ as *mut *mut _,
            );
            if hr != 0 { return Err(format!("IDXGIDevice: 0x{:x}", hr)); }

            let mut adapter: *mut IDXGIAdapter = ptr::null_mut();
            let hr = (*dxgi_device).GetParent(
                &IDXGIAdapter::uuidof(),
                &mut adapter as *mut *mut _ as *mut *mut _,
            );
            (*dxgi_device).Release();
            if hr != 0 { return Err(format!("IDXGIAdapter: 0x{:x}", hr)); }

            let mut output_idx = 0u32;
            let mut target_output: *mut IDXGIOutput = ptr::null_mut();
            loop {
                let mut output: *mut IDXGIOutput = ptr::null_mut();
                let hr = (*adapter).EnumOutputs(output_idx, &mut output);
                if hr != 0 { break; }
                if output_idx == monitor_idx {
                    target_output = output;
                    break;
                }
                (*output).Release();
                output_idx += 1;
            }
            (*adapter).Release();

            if target_output.is_null() {
                return Err("Monitor not found".into());
            }

            let mut output_desc: DXGI_OUTPUT_DESC = mem::zeroed();
            (*target_output).GetDesc(&mut output_desc);
            let width = (output_desc.DesktopCoordinates.right - output_desc.DesktopCoordinates.left) as u32;
            let height = (output_desc.DesktopCoordinates.bottom - output_desc.DesktopCoordinates.top) as u32;

            let mut output1: *mut IDXGIOutput1 = ptr::null_mut();
            let hr = (*target_output).QueryInterface(
                &IDXGIOutput1::uuidof(),
                &mut output1 as *mut *mut _ as *mut *mut _,
            );
            (*target_output).Release();
            if hr != 0 { return Err(format!("IDXGIOutput1: 0x{:x}", hr)); }

            let mut duplication: *mut IDXGIOutputDuplication = ptr::null_mut();
            let hr = (*output1).DuplicateOutput(device.device as *mut _, &mut duplication);
            (*output1).Release();
            if hr != 0 { return Err(format!("DuplicateOutput: 0x{:x}", hr)); }

            let mut tex_desc: D3D11_TEXTURE2D_DESC = mem::zeroed();
            tex_desc.Width = width;
            tex_desc.Height = height;
            tex_desc.MipLevels = 1;
            tex_desc.ArraySize = 1;
            tex_desc.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
            tex_desc.SampleDesc.Count = 1;
            tex_desc.Usage = D3D11_USAGE_STAGING;
            tex_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;

            let mut staging: *mut ID3D11Texture2D = ptr::null_mut();
            let hr = (*device.device).CreateTexture2D(
                &tex_desc, ptr::null_mut(), &mut staging,
            );
            if hr != 0 { return Err(format!("CreateTexture2D: 0x{:x}", hr)); }

            let buffer = vec![0u8; (width * height * 4) as usize];

            Ok(Self { duplication, staging, device, width, height, buffer })
        }
    }

    pub fn capture(&mut self) -> Option<&[u8]> {
        unsafe {
            let mut frame_info: DXGI_OUTDUPL_FRAME_INFO = mem::zeroed();
            let mut resource: *mut IDXGIResource = ptr::null_mut();

            let hr = (*self.duplication).AcquireNextFrame(0, &mut frame_info, &mut resource);
            if hr != 0 { return None; }

            let mut texture: *mut ID3D11Texture2D = ptr::null_mut();
            let hr = (*resource).QueryInterface(
                &ID3D11Texture2D::uuidof(),
                &mut texture as *mut *mut _ as *mut *mut _,
            );
            (*resource).Release();
            if hr != 0 {
                let _ = (*self.duplication).ReleaseFrame();
                return None;
            }

            (*self.device.context).CopyResource(
                self.staging as *mut _,
                texture as *mut _,
            );
            (*texture).Release();
            let _ = (*self.duplication).ReleaseFrame();

            let mut mapped: D3D11_MAPPED_SUBRESOURCE = mem::zeroed();
            let hr = (*self.device.context).Map(
                self.staging as *mut _,
                0,
                D3D11_MAP_READ,
                0,
                &mut mapped,
            );
            if hr != 0 { return None; }

            let src = std::slice::from_raw_parts(
                mapped.pData as *const u8,
                (self.height * mapped.RowPitch) as usize,
            );

            let dst_pitch = (self.width * 4) as usize;
            for y in 0..self.height as usize {
                let src_row = &src[y * mapped.RowPitch as usize..];
                let dst_row = &mut self.buffer[y * dst_pitch..(y + 1) * dst_pitch];
                dst_row.copy_from_slice(&src_row[..dst_pitch]);
            }

            (*self.device.context).Unmap(self.staging as *mut _, 0);
            Some(&self.buffer)
        }
    }

    pub fn width(&self) -> u32 { self.width }
    pub fn height(&self) -> u32 { self.height }
}

impl Drop for DxgiCapture {
    fn drop(&mut self) {
        unsafe {
            if !self.duplication.is_null() { (*self.duplication).Release(); }
            if !self.staging.is_null() { (*self.staging).Release(); }
        }
    }
}

pub enum CaptureBackend {
    Dxgi(DxgiCapture),
    Gdi(GdiFallbackCapture),
}

impl CaptureBackend {
    pub fn capture(&mut self) -> Option<&[u8]> {
        match self {
            CaptureBackend::Dxgi(c) => c.capture(),
            CaptureBackend::Gdi(c) => c.capture(),
        }
    }

    pub fn width(&self) -> u32 {
        match self {
            CaptureBackend::Dxgi(c) => c.width(),
            CaptureBackend::Gdi(c) => c.width(),
        }
    }

    pub fn height(&self) -> u32 {
        match self {
            CaptureBackend::Dxgi(c) => c.height(),
            CaptureBackend::Gdi(c) => c.height(),
        }
    }
}

pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    let mut monitors = Vec::new();
    unsafe {
        let mut factory: *mut IDXGIFactory1 = ptr::null_mut();
        let hr = CreateDXGIFactory1(
            &IDXGIFactory1::uuidof(),
            &mut factory as *mut *mut _ as *mut *mut _,
        );
        if hr != 0 { return monitors; }

        let mut adapter_idx = 0u32;
        loop {
            let mut adapter: *mut IDXGIAdapter1 = ptr::null_mut();
            if (*factory).EnumAdapters1(adapter_idx, &mut adapter) != 0 { break; }

            let mut output_idx = 0u32;
            loop {
                let mut output: *mut IDXGIOutput = ptr::null_mut();
                if (*adapter).EnumOutputs(output_idx, &mut output) != 0 { break; }

                let mut desc: DXGI_OUTPUT_DESC = mem::zeroed();
                if (*output).GetDesc(&mut desc) == 0 {
                    let name = String::from_utf16_lossy(
                        &desc.DeviceName[..desc.DeviceName.iter().position(|&c| c == 0).unwrap_or(desc.DeviceName.len())]
                    );
                    let rc = desc.DesktopCoordinates;
                    monitors.push(MonitorInfo {
                        index: monitors.len() as u32,
                        name,
                        width: (rc.right - rc.left) as u32,
                        height: (rc.bottom - rc.top) as u32,
                        is_primary: rc.left == 0 && rc.top == 0,
                        rect: (rc.left, rc.top, rc.right, rc.bottom),
                    });
                }
                (*output).Release();
                output_idx += 1;
            }
            (*adapter).Release();
            adapter_idx += 1;
        }
        (*factory).Release();
    }
    monitors
}

pub struct MultiMonitorCapture {
    captures: Vec<CaptureBackend>,
    active: usize,
}

impl MultiMonitorCapture {
    pub fn new() -> Result<Self, String> {
        let monitors = enumerate_monitors();
        if monitors.is_empty() {
            return Err("No monitors found".into());
        }

        let mut captures = Vec::new();
        for i in 0..monitors.len() {
            match DxgiCapture::new(i as u32) {
                Ok(cap) => {
                    eprintln!("[CAPTURE] DXGI initialized for monitor {} ({}x{})", i, cap.width(), cap.height());
                    captures.push(CaptureBackend::Dxgi(cap));
                }
                Err(e) => {
                    eprintln!("[CAPTURE] DXGI failed for monitor {}: {}. Using GDI fallback.", i, e);
                    captures.push(CaptureBackend::Gdi(GdiFallbackCapture::new()));
                }
            }
        }

        if captures.is_empty() {
            return Err("No capture devices".into());
        }

        let primary = monitors.iter().position(|m| m.is_primary).unwrap_or(0);
        Ok(Self { captures, active: primary })
    }

    pub fn select_monitor(&mut self, index: usize) -> bool {
        if index < self.captures.len() {
            self.active = index;
            true
        } else {
            false
        }
    }

    pub fn capture(&mut self) -> Option<&[u8]> {
        self.captures.get_mut(self.active)?.capture()
    }

    pub fn width(&self) -> u32 {
        self.captures.get(self.active).map_or(0, |c| c.width())
    }

    pub fn height(&self) -> u32 {
        self.captures.get(self.active).map_or(0, |c| c.height())
    }

    pub fn monitor_count(&self) -> usize {
        self.captures.len()
    }

    pub fn active_monitor(&self) -> usize {
        self.active
    }

    pub fn monitors(&self) -> Vec<MonitorInfo> {
        enumerate_monitors()
    }
}
