#pragma once
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <Windows.h>
#include <Xinput.h>
#include "../common/protocol.h"
#include <functional>
#include <atomic>
#include <thread>

#pragma comment(lib, "xinput.lib")

namespace ge {

class InputCapture {
public:
    using SendCallback = std::function<void(MsgType type, const void* data, uint32_t size)>;

    InputCapture();
    ~InputCapture();

    void start(HWND target_hwnd, uint32_t host_w, uint32_t host_h);
    void stop();

    void set_send_callback(SendCallback cb) { send_cb_ = cb; }
    void set_host_screen(uint32_t w, uint32_t h) { host_w_ = w; host_h_ = h; }
    void set_window_size(uint32_t w, uint32_t h) { wnd_w_ = w; wnd_h_ = h; }

    void handle_wnd_message(UINT msg, WPARAM wParam, LPARAM lParam);

private:
    void gamepad_poll_loop();

    SendCallback send_cb_;
    HWND hwnd_ = nullptr;
    uint32_t host_w_ = 1920;
    uint32_t host_h_ = 1080;
    uint32_t wnd_w_ = 800;
    uint32_t wnd_h_ = 600;

    std::atomic<bool> running_{false};
    std::thread gamepad_thread_;

    uint32_t prev_buttons_ = 0;
};

} // namespace ge
