#pragma once
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <WinSock2.h>
#include <WS2tcpip.h>
#include "protocol.h"
#include <functional>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

#pragma comment(lib, "ws2_32.lib")

namespace ge {

using MessageCallback = std::function<void(const MsgHeader&, const uint8_t* payload)>;

class Network {
public:
    Network();
    ~Network();

    bool init();
    void shutdown();

    bool bind(uint16_t port);
    bool connect_to(const std::string& ip, uint16_t port);
    void set_target(const std::string& ip, uint16_t port);

    bool send(MsgType type, uint32_t seq, const void* payload, uint32_t size);
    bool send_raw(const void* data, uint32_t size);

    bool send_frame_fragment(uint32_t frame_id, uint16_t frag_idx, uint16_t total_frags,
                             const void* data, uint32_t size);

    void start_receive(MessageCallback callback);
    void stop_receive();

    bool is_connected() const { return connected_; }
    void set_connected(bool c) { connected_ = c; }

    std::string local_ip() const;
    std::string target_ip() const { return target_ip_; }

private:
    void receive_loop();

    SOCKET sock_ = INVALID_SOCKET;
    sockaddr_in target_addr_{};
    std::string target_ip_;
    uint16_t target_port_ = 0;
    bool connected_ = false;
    bool running_ = false;
    uint32_t sequence_ = 0;

    std::thread recv_thread_;
    MessageCallback callback_;
    std::mutex send_mutex_;

    static bool wsa_initialized_;
};

} // namespace ge
