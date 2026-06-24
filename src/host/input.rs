use winapi::um::winuser::*;
use winapi::shared::minwindef::*;
use gaming_enjoy::common::protocol::*;

pub struct InputHandler {
    screen_w: u32,
    screen_h: u32,
    permissions: PermFlag,
}

impl InputHandler {
    pub fn new(screen_w: u32, screen_h: u32) -> Self {
        Self { screen_w, screen_h, permissions: PermFlag::ALL }
    }

    pub fn set_permissions(&mut self, perms: PermFlag) {
        self.permissions = perms;
    }

    pub fn handle_mouse(&self, msg: &InputMouseMsg) {
        if !self.permissions.contains(PermFlag::MOUSE) { return; }
        unsafe {
            let mut input: INPUT = std::mem::zeroed();
            input.type_ = INPUT_MOUSE;
            if msg.abs_x >= 0 && msg.abs_y >= 0 && self.screen_w > 0 && self.screen_h > 0 {
                input.u.mi_mut().dx = ((msg.abs_x as f64 * 65535.0) / self.screen_w as f64) as i32;
                input.u.mi_mut().dy = ((msg.abs_y as f64 * 65535.0) / self.screen_h as f64) as i32;
                input.u.mi_mut().dwFlags = MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE;
            } else {
                input.u.mi_mut().dx = msg.dx;
                input.u.mi_mut().dy = msg.dy;
                input.u.mi_mut().dwFlags = MOUSEEVENTF_MOVE;
            }
            SendInput(1, &mut input, std::mem::size_of::<INPUT>() as i32);

            if msg.buttons & 1 != 0 {
                let mut click: INPUT = std::mem::zeroed();
                click.type_ = INPUT_MOUSE;
                click.u.mi_mut().dwFlags = MOUSEEVENTF_LEFTDOWN;
                SendInput(1, &mut click, std::mem::size_of::<INPUT>() as i32);
            }
            if msg.buttons & 2 != 0 {
                let mut click: INPUT = std::mem::zeroed();
                click.type_ = INPUT_MOUSE;
                click.u.mi_mut().dwFlags = MOUSEEVENTF_RIGHTDOWN;
                SendInput(1, &mut click, std::mem::size_of::<INPUT>() as i32);
            }
            if msg.wheel != 0 {
                let mut scroll: INPUT = std::mem::zeroed();
                scroll.type_ = INPUT_MOUSE;
                scroll.u.mi_mut().mouseData = msg.wheel as DWORD;
                scroll.u.mi_mut().dwFlags = MOUSEEVENTF_WHEEL;
                SendInput(1, &mut scroll, std::mem::size_of::<INPUT>() as i32);
            }
        }
    }

    pub fn handle_key(&self, msg: &InputKeyMsg) {
        if !self.permissions.contains(PermFlag::KEYBOARD) { return; }
        unsafe {
            let mut input: INPUT = std::mem::zeroed();
            input.type_ = INPUT_KEYBOARD;
            input.u.ki_mut().wVk = msg.vk_code;
            if !msg.key_down { input.u.ki_mut().dwFlags = KEYEVENTF_KEYUP; }
            if msg.is_extended { input.u.ki_mut().dwFlags |= KEYEVENTF_EXTENDEDKEY; }
            SendInput(1, &mut input, std::mem::size_of::<INPUT>() as i32);
        }
    }

    pub fn handle_gamepad(&self, msg: &InputGamepadMsg) {
        if !self.permissions.contains(PermFlag::GAMEPAD) { return; }
        let buttons = msg.buttons;
        let lx = msg.left_thumb_x;
        let ly = msg.left_thumb_y;
        let rx = msg.right_thumb_x;
        let ry = msg.right_thumb_y;
        let lt = msg.left_trigger;
        let rt = msg.right_trigger;
        log::debug!(
            "Gamepad input: buttons={:#06x} lx={} ly={} rx={} ry={} lt={} rt={}",
            buttons, lx, ly, rx, ry, lt, rt
        );
    }
}
