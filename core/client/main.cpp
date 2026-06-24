#include "../common/protocol.h"
#include "../common/network.h"
#include "viewer.h"
#include "input_capture.h"
#include <iostream>
#include <thread>
#include <chrono>
#include <atomic>
#include <map>

using namespace ge;

static std::atomic<bool> g_running{true};
static Network g_net;
static Viewer g_viewer;
static InputCapture g_input;

static uint32_t g_host_width = 0;
static uint32_t g_host_height = 0;
static std::string g_host_name;

// Frame reassembly
struct PendingFrame {
    uint32_t frame_id;
    uint32_t width;
    uint32_t height;
    uint32_t total_size;
    uint32_t total_fragments;
    uint8_t pixel_format;
    std::vector<uint8_t> data;
    std::vector<bool> received_frags;
    uint32_t received_count = 0;
};

static std::map<uint32_t, PendingFrame> g_pending_frames;

void print_banner() {
    std::cout << R"(
  ╔═══════════════════════════════════════╗
  ║      Gaming Enjoy - Client Mode       ║
  ║   LAN Remote Desktop & Game Stream    ║
  ╚═══════════════════════════════════════╝
)" << "\n";
}

void send_input(MsgType type, const void* data, uint32_t size) {
    g_net.send(type, 0, data, size);
}

void handle_message(const MsgHeader& header, const uint8_t* payload) {
    switch (header.type) {
    case MsgType::HandshakeAck: {
        HandshakeAckMsg ack;
        memcpy(&ack, payload, sizeof(ack));
        if (ack.accepted) {
            std::cout << "[CLIENT] Connected! Session ID: " << ack.session_id << "\n";
            std::cout << "[CLIENT] Granted permissions: "
                      << (has_perm(ack.granted_perms, PermFlag::Mouse) ? "Mouse " : "")
                      << (has_perm(ack.granted_perms, PermFlag::Keyboard) ? "Keyboard " : "")
                      << (has_perm(ack.granted_perms, PermFlag::Gamepad) ? "Gamepad " : "")
                      << "\n\n";
            g_net.set_connected(true);
        } else {
            std::cerr << "[CLIENT] Connection rejected: " << ack.reject_reason << "\n";
            g_running = false;
        }
        break;
    }
    case MsgType::FrameStart: {
        FrameStartMsg fs;
        memcpy(&fs, payload, sizeof(fs));

        PendingFrame frame;
        frame.frame_id = fs.frame_id;
        frame.width = fs.width;
        frame.height = fs.height;
        frame.total_size = fs.total_size;
        frame.total_fragments = fs.total_fragments;
        frame.pixel_format = fs.pixel_format;
        frame.data.resize(fs.total_size);
        frame.received_frags.resize(fs.total_fragments, false);

        g_pending_frames[fs.frame_id] = std::move(frame);
        break;
    }
    case MsgType::FrameData: {
        FrameDataMsg fdm;
        memcpy(&fdm, payload, sizeof(fdm));

        auto it = g_pending_frames.find(fdm.frame_id);
        if (it == g_pending_frames.end()) break;

        PendingFrame& frame = it->second;
        if (fdm.fragment_idx >= frame.total_fragments) break;

        const uint8_t* frag_data = payload + sizeof(FrameDataMsg);
        uint32_t offset = fdm.fragment_idx * MAX_FRAGMENT_SIZE;
        if (offset + fdm.data_size <= frame.total_size) {
            memcpy(frame.data.data() + offset, frag_data, fdm.data_size);
        }

        if (!frame.received_frags[fdm.fragment_idx]) {
            frame.received_frags[fdm.fragment_idx] = true;
            frame.received_count++;
        }

        // Check if frame is complete
        if (frame.received_count >= frame.total_fragments) {
            g_host_width = frame.width;
            g_host_height = frame.height;
            g_input.set_host_screen(frame.width, frame.height);

            // Update viewer
            g_viewer.update_frame(frame.data.data(), frame.width, frame.height);

            // Send ACK
            FrameAckMsg ack{};
            ack.frame_id = frame.frame_id;
            g_net.send(MsgType::FrameAck, 0, &ack, sizeof(ack));

            // Clean up old frames
            g_pending_frames.erase(it);
        }
        break;
    }
    case MsgType::Disconnect: {
        std::cout << "[CLIENT] Host disconnected\n";
        g_running = false;
        break;
    }
    case MsgType::KeepAlive: {
        // Echo back
        KeepAliveMsg ka;
        memcpy(&ka, payload, sizeof(ka));
        g_net.send(MsgType::KeepAlive, 0, &ka, sizeof(ka));
        break;
    }
    case MsgType::PermResponse: {
        PermResponseMsg resp;
        memcpy(&resp, payload, sizeof(resp));
        std::cout << "[CLIENT] Permissions granted\n";
        break;
    }
    default:
        break;
    }
}

int main(int argc, char* argv[]) {
    print_banner();

    std::string host_ip;
    uint16_t port = DEFAULT_PORT;

    for (int i = 1; i < argc; i++) {
        std::string arg = argv[i];
        if (arg == "--host" && i + 1 < argc) host_ip = argv[++i];
        else if (arg == "--port" && i + 1 < argc) port = (uint16_t)atoi(argv[++i]);
    }

    if (host_ip.empty()) {
        std::cout << "Enter host IP address: ";
        std::getline(std::cin, host_ip);
    }

    if (host_ip.empty()) {
        std::cerr << "[CLIENT] No host IP specified\n";
        return 1;
    }

    // Init network
    if (!g_net.init()) {
        std::cerr << "[CLIENT] Failed to initialize network\n";
        return 1;
    }
    if (!g_net.bind(0)) { // Bind to any port
        std::cerr << "[CLIENT] Failed to bind\n";
        return 1;
    }

    g_net.set_target(host_ip, port);

    std::cout << "[CLIENT] Connecting to " << host_ip << ":" << port << "...\n";

    // Start receiving
    g_net.start_receive(handle_message);

    // Send handshake
    if (!g_net.connect_to(host_ip, port)) {
        std::cerr << "[CLIENT] Failed to send handshake\n";
        return 1;
    }

    // Wait for connection
    auto connect_start = std::chrono::steady_clock::now();
    while (!g_net.is_connected() && g_running) {
        auto elapsed = std::chrono::steady_clock::now() - connect_start;
        if (std::chrono::duration_cast<std::chrono::seconds>(elapsed).count() > 10) {
            std::cerr << "[CLIENT] Connection timeout\n";
            g_running = false;
            break;
        }
        Sleep(100);
    }

    if (!g_running) {
        g_net.shutdown();
        return 1;
    }

    // Wait for first frame to get dimensions
    std::cout << "[CLIENT] Waiting for stream...\n";
    while (g_host_width == 0 && g_running) {
        Sleep(100);
    }

    if (!g_running) {
        g_net.shutdown();
        return 1;
    }

    // Create viewer window
    if (!g_viewer.create_window("Gaming Enjoy - " + host_ip, g_host_width, g_host_height)) {
        std::cerr << "[CLIENT] Failed to create window\n";
        g_running = false;
    }

    // Setup input capture
    g_input.set_window_size(g_viewer.window_width(), g_viewer.window_height());
    g_input.set_send_callback(send_input);
    g_input.start(g_viewer.hwnd(), g_host_width, g_host_height);

    g_viewer.set_input_callback([&](UINT msg, WPARAM wParam, LPARAM lParam) {
        g_input.handle_wnd_message(msg, wParam, lParam);
    });

    std::cout << "[CLIENT] Streaming started! Close the window to disconnect.\n\n";

    // Main loop
    while (g_running && g_viewer.is_running()) {
        g_viewer.process_messages();

        // Keep alive
        static auto last_ka = std::chrono::steady_clock::now();
        auto now = std::chrono::steady_clock::now();
        if (std::chrono::duration_cast<std::chrono::seconds>(now - last_ka).count() >= 3) {
            KeepAliveMsg ka{};
            ka.timestamp_us = std::chrono::duration_cast<std::chrono::microseconds>(
                now.time_since_epoch()).count();
            g_net.send(MsgType::KeepAlive, 0, &ka, sizeof(ka));
            last_ka = now;
        }

        Sleep(1);
    }

    // Disconnect
    DisconnectMsg disconnect{};
    g_net.send(MsgType::Disconnect, 0, &disconnect, sizeof(disconnect));

    g_input.stop();
    g_net.shutdown();

    std::cout << "[CLIENT] Disconnected.\n";
    return 0;
}
