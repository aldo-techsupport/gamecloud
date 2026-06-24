#include "input_capture.h"
#include <iostream>

namespace ge {

InputCapture::InputCapture() {}

InputCapture::~InputCapture() {
    stop();
}

void InputCapture::start(HWND target_hwnd, uint32_t host_w, uint32_t host_h) {
    hwnd_ = target_hwnd;
    host_w_ = host_w;
    host_h_ = host_h;
    running_ = true;
    gamepad_thread_ = std::thread(&InputCapture::gamepad_poll_loop, this);
}

void InputCapture::stop() {
    running_ = false;
    if (gamepad_thread_.joinable()) {
        gamepad_thread_.join();
    }
}

void InputCapture::handle_wnd_message(UINT msg, WPARAM wParam, LPARAM lParam) {
    if (!send_cb_) return;

    switch (msg) {
    case WM_MOUSEMOVE:
    case WM_LBUTTONDOWN: case WM_LBUTTONUP:
    case WM_RBUTTONDOWN: case WM_RBUTTONUP:
    case WM_MBUTTONDOWN: case WM_MBUTTONUP:
    case WM_MOUSEWHEEL: {
        InputMouseMsg mouse{};
        mouse.dx = 0;
        mouse.dy = 0;

        // Get client coordinates
        POINT pt;
        GetCursorPos(&pt);
        ScreenToClient(hwnd_, &pt);

        // Map to host screen coordinates
        if (wnd_w_ > 0 && wnd_h_ > 0 && host_w_ > 0 && host_h_ > 0) {
            mouse.abs_x = (int32_t)((float)pt.x / wnd_w_ * host_w_);
            mouse.abs_y = (int32_t)((float)pt.y / wnd_h_ * host_h_);
        }

        // Button states
        mouse.buttons = 0;
        if (GetAsyncKeyState(VK_LBUTTON) & 0x8000) mouse.buttons |= 1;
        if (GetAsyncKeyState(VK_RBUTTON) & 0x8000) mouse.buttons |= 2;
        if (GetAsyncKeyState(VK_MBUTTON) & 0x8000) mouse.buttons |= 4;

        // Scroll wheel
        if (msg == WM_MOUSEWHEEL) {
            mouse.wheel = GET_WHEEL_DELTA_WPARAM(wParam);
        }

        send_cb_(MsgType::InputMouse, &mouse, sizeof(mouse));
        break;
    }
    case WM_KEYDOWN: case WM_KEYUP:
    case WM_SYSKEYDOWN: case WM_SYSKEYUP: {
        InputKeyMsg key{};
        key.vk_code = (uint16_t)wParam;
        key.key_down = (msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN);
        key.is_extended = (lParam & (1 << 24)) != 0;

        send_cb_(MsgType::InputKey, &key, sizeof(key));
        break;
    }
    }
}

void InputCapture::gamepad_poll_loop() {
    XINPUT_STATE state{};
    XINPUT_STATE prev_state{};
    bool was_connected = false;

    while (running_) {
        DWORD result = XInputGetState(0, &state);
        bool is_connected = (result == ERROR_SUCCESS);

        if (is_connected && send_cb_) {
            // Check if state changed
            bool changed = (state.Gamepad.wButtons != prev_state.Gamepad.wButtons ||
                          state.Gamepad.bLeftTrigger != prev_state.Gamepad.bLeftTrigger ||
                          state.Gamepad.bRightTrigger != prev_state.Gamepad.bRightTrigger ||
                          abs(state.Gamepad.sThumbLX - prev_state.Gamepad.sThumbLX) > 2000 ||
                          abs(state.Gamepad.sThumbLY - prev_state.Gamepad.sThumbLY) > 2000 ||
                          abs(state.Gamepad.sThumbRX - prev_state.Gamepad.sThumbRX) > 2000 ||
                          abs(state.Gamepad.sThumbRY - prev_state.Gamepad.sThumbRY) > 2000);

            if (changed) {
                InputGamepadMsg pad{};
                pad.pad_id = 0;
                pad.buttons = state.Gamepad.wButtons;
                pad.left_thumb_x = state.Gamepad.sThumbLX;
                pad.left_thumb_y = state.Gamepad.sThumbLY;
                pad.right_thumb_x = state.Gamepad.sThumbRX;
                pad.right_thumb_y = state.Gamepad.sThumbRY;
                pad.left_trigger = state.Gamepad.bLeftTrigger;
                pad.right_trigger = state.Gamepad.bRightTrigger;

                send_cb_(MsgType::InputGamepad, &pad, sizeof(pad));
                prev_state = state;
            }
        }

        if (is_connected && !was_connected) {
            std::cout << "[INPUT] Gamepad connected\n";
        }
        if (!is_connected && was_connected) {
            std::cout << "[INPUT] Gamepad disconnected\n";
        }
        was_connected = is_connected;

        Sleep(4); // ~250Hz polling for gamepad
    }
}

} // namespace ge
