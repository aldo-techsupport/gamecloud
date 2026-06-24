#include "network.h"
#include <iostream>
#include <algorithm>

namespace ge {

bool Network::wsa_initialized_ = false;

Network::Network() {}

Network::~Network() {
    shutdown();
}

bool Network::init() {
    if (!wsa_initialized_) {
        WSADATA wsa;
        if (WSAStartup(MAKEWORD(2, 2), &wsa) != 0) {
            std::cerr << "[NET] WSAStartup failed\n";
            return false;
        }
        wsa_initialized_ = true;
    }
    sock_ = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
    if (sock_ == INVALID_SOCKET) {
        std::cerr << "[NET] Socket creation failed\n";
        return false;
    }

    int enable = 1;
    setsockopt(sock_, SOL_SOCKET, SO_REUSEADDR, (const char*)&enable, sizeof(enable));

    // Increase buffer sizes for streaming
    int buf_size = 4 * 1024 * 1024;
    setsockopt(sock_, SOL_SOCKET, SO_RCVBUF, (const char*)&buf_size, sizeof(buf_size));
    setsockopt(sock_, SOL_SOCKET, SO_SNDBUF, (const char*)&buf_size, sizeof(buf_size));

    return true;
}

void Network::shutdown() {
    running_ = false;
    if (recv_thread_.joinable()) {
        recv_thread_.join();
    }
    if (sock_ != INVALID_SOCKET) {
        closesocket(sock_);
        sock_ = INVALID_SOCKET;
    }
    connected_ = false;
}

bool Network::bind(uint16_t port) {
    sockaddr_in addr{};
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = INADDR_ANY;
    addr.sin_port = htons(port);

    if (::bind(sock_, (sockaddr*)&addr, sizeof(addr)) == SOCKET_ERROR) {
        std::cerr << "[NET] Bind failed on port " << port << "\n";
        return false;
    }
    return true;
}

bool Network::connect_to(const std::string& ip, uint16_t port) {
    set_target(ip, port);

    HandshakeMsg hs{};
    strncpy_s(hs.app_name, "GamingEnjoy", sizeof(hs.app_name));
    hs.version = 1;

    char hostname[64]{};
    DWORD hostname_len = sizeof(hostname);
    GetComputerNameA(hostname, &hostname_len);
    strncpy_s(hs.hostname, hostname, sizeof(hs.hostname) - 1);

    DEVMODEA dm{};
    dm.dmSize = sizeof(dm);
    EnumDisplaySettingsA(NULL, ENUM_CURRENT_SETTINGS, &dm);
    hs.screen_width = dm.dmPelsWidth;
    hs.screen_height = dm.dmPelsHeight;
    hs.fps_cap = 60;

    return send(MsgType::Handshake, sequence_++, &hs, sizeof(hs));
}

void Network::set_target(const std::string& ip, uint16_t port) {
    target_ip_ = ip;
    target_port_ = port;
    target_addr_ = {};
    target_addr_.sin_family = AF_INET;
    target_addr_.sin_port = htons(port);
    inet_pton(AF_INET, ip.c_str(), &target_addr_.sin_addr);
}

bool Network::send(MsgType type, uint32_t seq, const void* payload, uint32_t size) {
    std::lock_guard<std::mutex> lock(send_mutex_);

    MsgHeader header = make_header(type, seq, size);

    std::vector<uint8_t> buf(sizeof(MsgHeader) + size);
    memcpy(buf.data(), &header, sizeof(MsgHeader));
    if (size > 0 && payload) {
        buf.data() + sizeof(MsgHeader);
        memcpy(buf.data() + sizeof(MsgHeader), payload, size);
    }

    int sent = sendto(sock_, (const char*)buf.data(), (int)buf.size(), 0,
                      (sockaddr*)&target_addr_, sizeof(target_addr_));
    return sent == (int)buf.size();
}

bool Network::send_raw(const void* data, uint32_t size) {
    std::lock_guard<std::mutex> lock(send_mutex_);
    int sent = sendto(sock_, (const char*)data, (int)size, 0,
                      (sockaddr*)&target_addr_, sizeof(target_addr_));
    return sent == (int)size;
}

bool Network::send_frame_fragment(uint32_t frame_id, uint16_t frag_idx, uint16_t total_frags,
                                   const void* data, uint32_t size) {
    // Build FrameDataMsg + payload in one buffer
    FrameDataMsg fdm{};
    fdm.frame_id = frame_id;
    fdm.fragment_idx = frag_idx;
    fdm.total_fragments = total_frags;
    fdm.data_size = size;

    MsgHeader header = make_header(MsgType::FrameData, sequence_++,
                                   sizeof(FrameDataMsg) + size);

    std::vector<uint8_t> buf(sizeof(MsgHeader) + sizeof(FrameDataMsg) + size);
    memcpy(buf.data(), &header, sizeof(MsgHeader));
    memcpy(buf.data() + sizeof(MsgHeader), &fdm, sizeof(FrameDataMsg));
    if (size > 0 && data) {
        memcpy(buf.data() + sizeof(MsgHeader) + sizeof(FrameDataMsg), data, size);
    }

    std::lock_guard<std::mutex> lock(send_mutex_);
    int sent = sendto(sock_, (const char*)buf.data(), (int)buf.size(), 0,
                      (sockaddr*)&target_addr_, sizeof(target_addr_));
    return sent == (int)buf.size();
}

void Network::start_receive(MessageCallback callback) {
    callback_ = callback;
    running_ = true;
    recv_thread_ = std::thread(&Network::receive_loop, this);
}

void Network::stop_receive() {
    running_ = false;
    if (recv_thread_.joinable()) {
        recv_thread_.join();
    }
}

void Network::receive_loop() {
    uint8_t buffer[65536];
    sockaddr_in from{};
    int from_len = sizeof(from);

    while (running_) {
        int received = recvfrom(sock_, (char*)buffer, sizeof(buffer), 0,
                                (sockaddr*)&from, &from_len);
        if (received <= 0) {
            if (running_) {
                int err = WSAGetLastError();
                if (err == WSAETIMEDOUT) continue;
                // Socket error
            }
            continue;
        }

        if (received < (int)sizeof(MsgHeader)) continue;

        MsgHeader header;
        memcpy(&header, buffer, sizeof(MsgHeader));

        if (!validate_header(header)) continue;

        // Update target if we received from a new source (host mode)
        if (target_ip_.empty()) {
            char ip_str[INET_ADDRSTRLEN];
            inet_ntop(AF_INET, &from.sin_addr, ip_str, sizeof(ip_str));
            target_ip_ = ip_str;
            target_port_ = ntohs(from.sin_port);
            target_addr_ = from;
        }

        const uint8_t* payload = buffer + sizeof(MsgHeader);
        uint32_t payload_len = received - sizeof(MsgHeader);

        if (payload_len < header.payload_size) continue;

        if (callback_) {
            callback_(header, payload);
        }
    }
}

std::string Network::local_ip() const {
    char hostname[256];
    if (gethostname(hostname, sizeof(hostname)) == SOCKET_ERROR) return "0.0.0.0";

    struct addrinfo hints{}, *result = nullptr;
    hints.ai_family = AF_INET;
    hints.ai_socktype = SOCK_DGRAM;

    if (getaddrinfo(hostname, nullptr, &hints, &result) != 0 || !result) return "0.0.0.0";

    char ip[INET_ADDRSTRLEN];
    auto addr = (sockaddr_in*)result->ai_addr;
    inet_ntop(AF_INET, &addr->sin_addr, ip, sizeof(ip));
    freeaddrinfo(result);
    return ip;
}

} // namespace ge
