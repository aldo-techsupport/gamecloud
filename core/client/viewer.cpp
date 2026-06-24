#include "viewer.h"
#include <iostream>

namespace ge {

Viewer* Viewer::instance_ = nullptr;

Viewer::Viewer() {
    instance_ = this;
}

Viewer::~Viewer() {
    close();
    instance_ = nullptr;
}

bool Viewer::create_window(const std::string& title, int width, int height) {
    WNDCLASSEXA wc{};
    wc.cbSize = sizeof(wc);
    wc.style = CS_HREDRAW | CS_VREDRAW;
    wc.lpfnWndProc = wnd_proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "GamingEnjoyViewer";

    if (!RegisterClassExA(&wc)) {
        std::cerr << "[VIEWER] RegisterClass failed\n";
        return false;
    }

    RECT rc = { 0, 0, width, height };
    AdjustWindowRect(&rc, WS_OVERLAPPEDWINDOW, FALSE);

    hwnd_ = CreateWindowExA(
        0, "GamingEnjoyViewer", title.c_str(),
        WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        CW_USEDEFAULT, CW_USEDEFAULT,
        rc.right - rc.left, rc.bottom - rc.top,
        NULL, NULL, GetModuleHandleA(NULL), NULL);

    if (!hwnd_) {
        std::cerr << "[VIEWER] CreateWindow failed\n";
        return false;
    }

    wnd_w_ = width;
    wnd_h_ = height;

    ShowWindow(hwnd_, SW_SHOW);
    UpdateWindow(hwnd_);

    return true;
}

void Viewer::update_frame(const uint8_t* data, uint32_t width, uint32_t height) {
    std::lock_guard<std::mutex> lock(frame_mutex_);

    frame_w_ = width;
    frame_h_ = height;
    frame_buffer_.resize(width * height * 4);
    memcpy(frame_buffer_.data(), data, width * height * 4);

    // Invalidate window to trigger repaint
    if (hwnd_) {
        InvalidateRect(hwnd_, NULL, FALSE);
    }
}

void Viewer::set_title(const std::string& title) {
    if (hwnd_) {
        SetWindowTextA(hwnd_, title.c_str());
    }
}

void Viewer::process_messages() {
    MSG msg;
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) {
        if (msg.message == WM_QUIT) {
            running_ = false;
            return;
        }
        TranslateMessage(&msg);
        DispatchMessage(&msg);
    }
}

void Viewer::close() {
    running_ = false;
    if (mem_dc_) {
        if (mem_bmp_) SelectObject(mem_dc_, mem_bmp_);
        DeleteDC(mem_dc_);
        mem_dc_ = nullptr;
    }
    if (mem_bmp_) {
        DeleteObject(mem_bmp_);
        mem_bmp_ = nullptr;
    }
    if (hwnd_) {
        DestroyWindow(hwnd_);
        hwnd_ = nullptr;
    }
}

LRESULT CALLBACK Viewer::wnd_proc(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam) {
    if (!instance_) return DefWindowProc(hwnd, msg, wParam, lParam);

    switch (msg) {
    case WM_PAINT: {
        PAINTSTRUCT ps;
        HDC hdc = BeginPaint(hwnd, &ps);

        std::lock_guard<std::mutex> lock(instance_->frame_mutex_);

        if (!instance_->frame_buffer_.empty() && instance_->frame_w_ > 0) {
            BITMAPINFO bmi{};
            bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
            bmi.bmiHeader.biWidth = instance_->frame_w_;
            bmi.bmiHeader.biHeight = -(int)instance_->frame_h_; // top-down
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;

            RECT rc;
            GetClientRect(hwnd, &rc);

            SetStretchBltMode(hdc, HALFTONE);
            StretchDIBits(hdc,
                0, 0, rc.right - rc.left, rc.bottom - rc.top,
                0, 0, instance_->frame_w_, instance_->frame_h_,
                instance_->frame_buffer_.data(),
                &bmi, DIB_RGB_COLORS, SRCCOPY);
        } else {
            RECT rc;
            GetClientRect(hwnd, &rc);
            FillRect(hdc, &rc, (HBRUSH)GetStockObject(BLACK_BRUSH));
            SetBkColor(hdc, RGB(0, 0, 0));
            SetTextColor(hdc, RGB(255, 255, 255));
            DrawTextA(hdc, "Waiting for stream...", -1, &rc,
                     DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }

        EndPaint(hwnd, &ps);
        return 0;
    }
    case WM_DESTROY:
        instance_->running_ = false;
        PostQuitMessage(0);
        return 0;

    // Forward input events
    case WM_MOUSEMOVE:
    case WM_LBUTTONDOWN: case WM_LBUTTONUP:
    case WM_RBUTTONDOWN: case WM_RBUTTONUP:
    case WM_MBUTTONDOWN: case WM_MBUTTONUP:
    case WM_MOUSEWHEEL:
    case WM_KEYDOWN: case WM_KEYUP:
    case WM_SYSKEYDOWN: case WM_SYSKEYUP:
        if (instance_->input_cb_) {
            instance_->input_cb_(msg, wParam, lParam);
        }
        return 0; // Don't process locally

    case WM_SIZE:
        instance_->wnd_w_ = LOWORD(lParam);
        instance_->wnd_h_ = HIWORD(lParam);
        InvalidateRect(hwnd, NULL, FALSE);
        return 0;

    default:
        return DefWindowProc(hwnd, msg, wParam, lParam);
    }
}

} // namespace ge
