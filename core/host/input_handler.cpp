#include "input_handler.h"
#include <iostream>

namespace ge {

InputHandler::InputHandler() {}

void InputHandler::set_permissions(PermFlag perms) {
    std::lock_guard<std::mutex> lock(mutex_);
    permissions_ = perms;
}

PermFlag InputHandler::get_permissions() const {
    std::lock_guard<std::mutex> lock(mutex_);
    return permissions_;
}

bool InputHandler::has_permission(PermFlag flag) const {
    std::lock_guard<std::mutex> lock(mutex_);
    return has_perm(permissions_, flag);
}

void InputHandler::handle_mouse(const InputMouseMsg& msg) {
    if (!has_permission(PermFlag::Mouse)) return;

    INPUT input{};
    input.type = INPUT_MOUSE;

    // Absolute positioning using normalized coordinates
    // msg.abs_x and msg.abs_y are in host screen coordinates
    if (msg.abs_x >= 0 && msg.abs_y >= 0 && screen_w_ > 0 && screen_h_ > 0) {
        input.mi.dx = (LONG)((msg.abs_x * 65535.0) / screen_w_);
        input.mi.dy = (LONG)((msg.abs_y * 65535.0) / screen_h_);
        input.mi.dwFlags = MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE;
    } else {
        input.mi.dx = msg.dx;
        input.mi.dy = msg.dy;
        input.mi.dwFlags = MOUSEEVENTF_MOVE;
    }

    // Button states
    static uint32_t prev_buttons = 0;
    uint32_t changed = prev_buttons ^ msg.buttons;

    if (changed & 1) { // Left button
        if (msg.buttons & 1) input.mi.dwFlags |= MOUSEEVENTF_LEFTDOWN;
        else input.mi.dwFlags |= MOUSEEVENTF_LEFTUP;
    }
    if (changed & 2) { // Right button
        if (msg.buttons & 2) input.mi.dwFlags |= MOUSEEVENTF_RIGHTDOWN;
        else input.mi.dwFlags |= MOUSEEVENTF_RIGHTUP;
    }
    if (changed & 4) { // Middle button
        if (msg.buttons & 4) input.mi.dwFlags |= MOUSEEVENTF_MIDDLEDOWN;
        else input.mi.dwFlags |= MOUSEEVENTF_MIDDLEUP;
    }
    prev_buttons = msg.buttons;

    // Scroll wheel
    if (msg.wheel != 0) {
        input.mi.mouseData = msg.wheel;
        input.mi.dwFlags |= MOUSEEVENTF_WHEEL;
    }

    SendInput(1, &input, sizeof(INPUT));
}

void InputHandler::handle_key(const InputKeyMsg& msg) {
    if (!has_permission(PermFlag::Keyboard)) return;

    INPUT input{};
    input.type = INPUT_KEYBOARD;
    input.ki.wVk = msg.vk_code;
    input.ki.dwFlags = msg.key_down ? 0 : KEYEVENTF_KEYUP;
    if (msg.is_extended) {
        input.ki.dwFlags |= KEYEVENTF_EXTENDEDKEY;
    }

    SendInput(1, &input, sizeof(INPUT));
}

void InputHandler::handle_gamepad(const InputGamepadMsg& msg) {
    if (!has_permission(PermFlag::Gamepad)) return;

    // Use XInput to set gamepad state (requires ViGEm for virtual gamepad)
    // For now, translate to XInput-compatible format
    // This requires a virtual gamepad driver like ViGEmBus

    // TODO: Implement with ViGEmBus virtual gamepad
    // For now, log the input
    static int log_count = 0;
    if (log_count++ < 10) {
        std::cout << "[INPUT] Gamepad " << (int)msg.pad_id
                  << " buttons=0x" << std::hex << msg.buttons << std::dec
                  << " lx=" << msg.left_thumb_x << " ly=" << msg.left_thumb_y << "\n";
    }
}

void InputHandler::set_screen_size(uint32_t w, uint32_t h) {
    screen_w_ = w;
    screen_h_ = h;
}

} // namespace ge
