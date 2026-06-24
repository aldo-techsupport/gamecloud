use winapi::um::winuser::*;
use winapi::um::wingdi::*;
use winapi::um::libloaderapi::GetModuleHandleA;
use winapi::um::xinput::{XINPUT_STATE, XInputGetState};
use winapi::shared::windef::*;
use winapi::shared::minwindef::*;
use std::sync::Mutex;
use gaming_enjoy::common::protocol::*;
use gaming_enjoy::common::network::Network;

pub struct InputCapture {
    host_w: u32,
    host_h: u32,
    wnd_w: u32,
    wnd_h: u32,
    prev_x: i32,
    prev_y: i32,
    prev_buttons: u32,
}

impl InputCapture {
    pub fn new(host_w: u32, host_h: u32) -> Self {
        Self {
            host_w,
            host_h,
            wnd_w: 800,
            wnd_h: 600,
            prev_x: 0,
            prev_y: 0,
            prev_buttons: 0,
        }
    }

    pub fn poll_and_send(&mut self, net: &Network, hwnd: HWND) {
        unsafe {
            let mut pt: POINT = std::mem::zeroed();
            GetCursorPos(&mut pt);
            ScreenToClient(hwnd, &mut pt);

            let abs_x = if self.wnd_w > 0 {
                (pt.x as f64 / self.wnd_w as f64 * self.host_w as f64) as i32
            } else { 0 };
            let abs_y = if self.wnd_h > 0 {
                (pt.y as f64 / self.wnd_h as f64 * self.host_h as f64) as i32
            } else { 0 };

            let dx = pt.x - self.prev_x;
            let dy = pt.y - self.prev_y;
            self.prev_x = pt.x;
            self.prev_y = pt.y;

            let mut buttons: u32 = 0;
            if GetAsyncKeyState(VK_LBUTTON) as u16 & 0x8000 != 0 { buttons |= 1; }
            if GetAsyncKeyState(VK_RBUTTON) as u16 & 0x8000 != 0 { buttons |= 2; }
            if GetAsyncKeyState(VK_MBUTTON) as u16 & 0x8000 != 0 { buttons |= 4; }

            if dx != 0 || dy != 0 || buttons != self.prev_buttons {
                let msg = InputMouseMsg { dx, dy, abs_x, abs_y, buttons, wheel: 0 };
                let _ = net.send_msg(MsgType::InputMouse, struct_to_bytes(&msg));
                self.prev_buttons = buttons;
            }
        }
    }

    pub fn poll_gamepad(&self, net: &Network) {
        unsafe {
            let mut state: XINPUT_STATE = std::mem::zeroed();
            if XInputGetState(0, &mut state) == 0 {
                let pad = InputGamepadMsg {
                    pad_id: 0,
                    buttons: state.Gamepad.wButtons,
                    left_thumb_x: state.Gamepad.sThumbLX,
                    left_thumb_y: state.Gamepad.sThumbLY,
                    right_thumb_x: state.Gamepad.sThumbRX,
                    right_thumb_y: state.Gamepad.sThumbRY,
                    left_trigger: state.Gamepad.bLeftTrigger,
                    right_trigger: state.Gamepad.bRightTrigger,
                };
                let _ = net.send_msg(MsgType::InputGamepad, struct_to_bytes(&pad));
            }
        }
    }
}
