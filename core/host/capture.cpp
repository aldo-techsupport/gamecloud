#include "capture.h"
#include <iostream>

namespace ge {

ScreenCapture::ScreenCapture() {}

ScreenCapture::~ScreenCapture() {
    shutdown();
}

bool ScreenCapture::init(int adapter_idx, int output_idx) {
    HRESULT hr;

    // Create D3D11 device
    D3D_FEATURE_LEVEL feature_levels[] = { D3D_FEATURE_LEVEL_11_0 };
    D3D_FEATURE_LEVEL feature_level;

    hr = D3D11CreateDevice(
        nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr,
        0, feature_levels, 1, D3D11_SDK_VERSION,
        &device_, &feature_level, &context_);
    if (FAILED(hr)) {
        std::cerr << "[CAPTURE] Failed to create D3D11 device: 0x" << std::hex << hr << "\n";
        return false;
    }

    // Get DXGI device
    IDXGIDevice* dxgi_device = nullptr;
    hr = device_->QueryInterface(__uuidof(IDXGIDevice), (void**)&dxgi_device);
    if (FAILED(hr)) {
        std::cerr << "[CAPTURE] Failed to get DXGI device\n";
        return false;
    }

    // Get adapter
    IDXGIAdapter* adapter = nullptr;
    hr = dxgi_device->GetAdapter(&adapter);
    dxgi_device->Release();
    if (FAILED(hr)) {
        std::cerr << "[CAPTURE] Failed to get DXGI adapter\n";
        return false;
    }

    // Enumerate adapters to find the requested one
    IDXGIFactory1* factory = nullptr;
    CreateDXGIFactory1(__uuidof(IDXGIFactory1), (void**)&factory);

    IDXGIAdapter1* target_adapter = nullptr;
    for (UINT i = 0; factory->EnumAdapters1(i, &target_adapter) != DXGI_ERROR_NOT_FOUND; i++) {
        if (i == (UINT)adapter_idx) break;
        target_adapter->Release();
        target_adapter = nullptr;
    }
    if (factory) factory->Release();
    if (!target_adapter) {
        target_adapter = (IDXGIAdapter1*)adapter;
    } else {
        adapter->Release();
    }

    // Get output
    IDXGIOutput* output = nullptr;
    hr = target_adapter->EnumOutputs(output_idx, &output);
    target_adapter->Release();
    if (FAILED(hr)) {
        std::cerr << "[CAPTURE] Failed to get output " << output_idx << "\n";
        return false;
    }

    IDXGIOutput1* output1 = nullptr;
    hr = output->QueryInterface(__uuidof(IDXGIOutput1), (void**)&output1);
    output->Release();
    if (FAILED(hr)) {
        std::cerr << "[CAPTURE] Failed to get IDXGIOutput1\n";
        return false;
    }

    // Create output duplication
    hr = output1->DuplicateOutput(device_, &duplication_);
    output1->Release();
    if (FAILED(hr)) {
        std::cerr << "[CAPTURE] DuplicateOutput failed: 0x" << std::hex << hr;
        if (hr == DXGI_ERROR_NOT_CURRENTLY_AVAILABLE) {
            std::cerr << " (too many duplications active)";
        }
        std::cerr << "\n";
        return false;
    }

    // Get output desc for dimensions
    DXGI_OUTPUT_DESC desc;
    duplication_->GetDesc(&desc);
    width_ = desc.DesktopCoordinates.right - desc.DesktopCoordinates.left;
    height_ = desc.DesktopCoordinates.bottom - desc.DesktopCoordinates.top;

    // Create staging texture for CPU read
    D3D11_TEXTURE2D_DESC tex_desc{};
    tex_desc.Width = width_;
    tex_desc.Height = height_;
    tex_desc.MipLevels = 1;
    tex_desc.ArraySize = 1;
    tex_desc.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
    tex_desc.SampleDesc.Count = 1;
    tex_desc.Usage = D3D11_USAGE_STAGING;
    tex_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;

    hr = device_->CreateTexture2D(&tex_desc, nullptr, &staging_texture_);
    if (FAILED(hr)) {
        std::cerr << "[CAPTURE] Failed to create staging texture\n";
        return false;
    }

    frame_buffer_.resize(width_ * height_ * 4);
    std::cout << "[CAPTURE] Initialized: " << width_ << "x" << height_ << "\n";
    return true;
}

void ScreenCapture::shutdown() {
    if (frame_mapped_) release_frame();
    if (staging_texture_) { staging_texture_->Release(); staging_texture_ = nullptr; }
    if (duplication_) { duplication_->Release(); duplication_ = nullptr; }
    if (context_) { context_->Release(); context_ = nullptr; }
    if (device_) { device_->Release(); device_ = nullptr; }
}

bool ScreenCapture::acquire_frame(CapturedFrame& out_frame) {
    if (!duplication_) return false;

    if (frame_mapped_) release_frame();

    DXGI_OUTDUPL_FRAME_INFO frame_info;
    IDXGIResource* resource = nullptr;

    // Try to acquire with 1ms timeout for low latency
    LARGE_INTEGER timeout;
    timeout.QuadPart = -10000; // 1ms in 100ns units (negative = relative)
    HRESULT hr = duplication_->AcquireNextFrame(0, &frame_info, &resource);

    if (hr == DXGI_ERROR_WAIT_TIMEOUT) {
        return false; // No new frame
    }
    if (FAILED(hr)) {
        return false;
    }

    // Get the texture
    ID3D11Texture2D* texture = nullptr;
    hr = resource->QueryInterface(__uuidof(ID3D11Texture2D), (void**)&texture);
    resource->Release();
    if (FAILED(hr)) {
        duplication_->ReleaseFrame();
        return false;
    }

    // Copy to staging texture
    context_->CopyResource(staging_texture_, texture);
    texture->Release();

    // Map staging texture
    D3D11_MAPPED_SUBRESOURCE mapped;
    hr = context_->Map(staging_texture_, 0, D3D11_MAP_READ, 0, &mapped);
    if (FAILED(hr)) {
        duplication_->ReleaseFrame();
        return false;
    }

    frame_mapped_ = true;

    // Copy to our buffer (handle pitch difference)
    const uint8_t* src = (const uint8_t*)mapped.pData;
    uint8_t* dst = frame_buffer_.data();

    for (uint32_t y = 0; y < height_; y++) {
        memcpy(dst + y * width_ * 4, src + y * mapped.RowPitch, width_ * 4);
    }

    // Get timestamp
    LARGE_INTEGER freq, now;
    QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&now);
    uint64_t timestamp_us = (now.QuadPart * 1000000) / freq.QuadPart;

    out_frame.data = frame_buffer_.data();
    out_frame.width = width_;
    out_frame.height = height_;
    out_frame.stride = width_ * 4;
    out_frame.timestamp_us = timestamp_us;

    return true;
}

void ScreenCapture::release_frame() {
    if (frame_mapped_ && staging_texture_) {
        context_->Unmap(staging_texture_, 0);
        frame_mapped_ = false;
    }
    if (duplication_) {
        duplication_->ReleaseFrame();
    }
}

} // namespace ge
