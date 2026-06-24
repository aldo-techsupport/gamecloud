#pragma once
#include <d3d11.h>
#include <dxgi1_2.h>
#include <cstdint>
#include <vector>

#pragma comment(lib, "d3d11.lib")
#pragma comment(lib, "dxgi.lib")

namespace ge {

struct CapturedFrame {
    const uint8_t* data;
    uint32_t width;
    uint32_t height;
    uint32_t stride;
    uint64_t timestamp_us;
};

class ScreenCapture {
public:
    ScreenCapture();
    ~ScreenCapture();

    bool init(int adapter_idx = 0, int output_idx = 0);
    void shutdown();

    bool acquire_frame(CapturedFrame& out_frame);
    void release_frame();

    uint32_t width() const { return width_; }
    uint32_t height() const { return height_; }

private:
    ID3D11Device* device_ = nullptr;
    ID3D11DeviceContext* context_ = nullptr;
    IDXGIOutputDuplication* duplication_ = nullptr;
    ID3D11Texture2D* staging_texture_ = nullptr;

    uint32_t width_ = 0;
    uint32_t height_ = 0;
    bool frame_mapped_ = false;
    std::vector<uint8_t> frame_buffer_;
};

} // namespace ge
