#pragma once
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <Windows.h>
#include <cstdint>
#include <vector>
#include <mutex>
#include <string>

namespace ge {

class Viewer {
public:
    Viewer();
    ~Viewer();

    bool create_window(const std::string& title, int width, int height);
    void update_frame(const uint8_t* data, uint32_t width, uint32_t height);
    void set_title(const std::string& title);
    void process_messages();
    bool is_running() const { return running_; }
    void close();

    HWND hwnd() const { return hwnd_; }
    int window_width() const { return wnd_w_; }
    int window_height() const { return wnd_h_; }

    using InputCallback = std::function<void(UINT msg, WPARAM wParam, LPARAM lParam)>;
    void set_input_callback(InputCallback cb) { input_cb_ = cb; }

private:
    static LRESULT CALLBACK wnd_proc(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam);

    HWND hwnd_ = nullptr;
    int wnd_w_ = 0;
    int wnd_h_ = 0;
    bool running_ = true;

    std::vector<uint8_t> frame_buffer_;
    uint32_t frame_w_ = 0;
    uint32_t frame_h_ = 0;
    std::mutex frame_mutex_;

    HDC mem_dc_ = nullptr;
    HBITMAP mem_bmp_ = nullptr;

    InputCallback input_cb_;
    static Viewer* instance_;
};

} // namespace ge
