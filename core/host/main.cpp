#include "../common/protocol.h"
#include "../common/network.h"
#include "capture.h"
#include "input_handler.h"
#include <iostream>
#include <thread>
#include <chrono>
#include <atomic>
#include <sstream>

using namespace ge;

static std::atomic<bool> g_running{true};
static std::atomic<bool> g_client_connected{false};
static uint32_t g_frame_id = 0;

static Network g_net;
static ScreenCapture g_capture;
static InputHandler g_input;

void print_banner() {
    std::cout << R"(
  ╔═══════════════════════════════════════╗
  ║       Gaming Enjoy - Host Mode        ║
  ║   LAN Remote Desktop & Game Stream    ║
  ╚═══════════════════════════════════════╝
)" << "\n";
}

void handle_message(const MsgHeader& header, const uint8_t* payload) {
    switch (header.type) {
    case MsgType::Handshake: {
        HandshakeMsg hs;
        memcpy(&hs, payload, sizeof(hs));

        std::cout << "[HOST] Client connected: " << hs.hostname
                  << " (" << hs.screen_width << "x" << hs.screen_height << ")\n";

        // Grant all permissions by default for LAN
        PermFlag perms = PermFlag::All;
        g_input.set_permissions(perms);

        HandshakeAckMsg ack{};
        ack.accepted = true;
        ack.session_id = 1;
        ack.granted_perms = perms;

        g_net.send(MsgType::HandshakeAck, 0, &ack, sizeof(ack));
        g_net.set_connected(true);
        g_client_connected = true;
        break;
    }
    case MsgType::Disconnect: {
        std::cout << "[HOST] Client disconnected\n";
        g_client_connected = false;
        g_net.set_connected(false);
        break;
    }
    case MsgType::InputMouse: {
        InputMouseMsg mouse;
        memcpy(&mouse, payload, sizeof(mouse));
        g_input.handle_mouse(mouse);
        break;
    }
    case MsgType::InputKey: {
        InputKeyMsg key;
        memcpy(&key, payload, sizeof(key));
        g_input.handle_key(key);
        break;
    }
    case MsgType::InputGamepad: {
        InputGamepadMsg pad;
        memcpy(&pad, payload, sizeof(pad));
        g_input.handle_gamepad(pad);
        break;
    }
    case MsgType::PermRequest: {
        PermRequestMsg req;
        memcpy(&req, payload, sizeof(req));
        // Auto-grant for LAN
        PermResponseMsg resp{};
        resp.granted = PermFlag::All;
        g_net.send(MsgType::PermResponse, 0, &resp, sizeof(resp));
        std::cout << "[HOST] Permissions granted: all\n";
        break;
    }
    case MsgType::PermUpdate: {
        PermUpdateMsg upd;
        memcpy(&upd, payload, sizeof(upd));
        g_input.set_permissions(upd.new_perms);
        std::cout << "[HOST] Permissions updated\n";
        break;
    }
    case MsgType::KeepAlive: {
        // Echo back
        KeepAliveMsg ka;
        memcpy(&ka, payload, sizeof(ka));
        g_net.send(MsgType::KeepAlive, 0, &ka, sizeof(ka));
        break;
    }
    case MsgType::FrameAck: {
        // Client acknowledged frame
        break;
    }
    default:
        break;
    }
}

void capture_loop() {
    std::cout << "[HOST] Starting capture loop...\n";

    auto frame_interval = std::chrono::microseconds(16667); // ~60fps
    uint32_t frames_sent = 0;
    auto fps_timer = std::chrono::steady_clock::now();

    while (g_running) {
        if (!g_client_connected) {
            std::this_thread::sleep_for(std::chrono::milliseconds(100));
            continue;
        }

        auto frame_start = std::chrono::steady_clock::now();

        CapturedFrame frame;
        if (g_capture.acquire_frame(frame)) {
            g_frame_id++;

            // Send FrameStart
            FrameStartMsg fs{};
            fs.frame_id = g_frame_id;
            fs.width = frame.width;
            fs.height = frame.height;
            fs.total_size = frame.stride * frame.height;
            fs.total_fragments = (fs.total_size + MAX_FRAGMENT_SIZE - 1) / MAX_FRAGMENT_SIZE;
            fs.pixel_format = 0; // BGRA

            g_net.send(MsgType::FrameStart, g_frame_id, &fs, sizeof(fs));

            // Send frame data in fragments
            const uint8_t* data = frame.data;
            uint32_t remaining = fs.total_size;
            uint16_t frag_idx = 0;

            while (remaining > 0) {
                uint32_t chunk = (remaining < MAX_FRAGMENT_SIZE) ? remaining : MAX_FRAGMENT_SIZE;
                g_net.send_frame_fragment(g_frame_id, frag_idx, fs.total_fragments, data, chunk);
                data += chunk;
                remaining -= chunk;
                frag_idx++;
            }

            g_capture.release_frame();
            frames_sent++;

            // FPS counter
            auto now = std::chrono::steady_clock::now();
            auto elapsed = std::chrono::duration_cast<std::chrono::seconds>(now - fps_timer).count();
            if (elapsed >= 5) {
                double fps = (double)frames_sent / elapsed;
                std::cout << "[HOST] FPS: " << fps
                          << " | Resolution: " << frame.width << "x" << frame.height
                          << "\n";
                frames_sent = 0;
                fps_timer = now;
            }
        }

        // Frame pacing
        auto elapsed = std::chrono::steady_clock::now() - frame_start;
        if (elapsed < frame_interval) {
            std::this_thread::sleep_for(frame_interval - elapsed);
        }
    }
}

void keepalive_loop() {
    while (g_running) {
        if (g_client_connected) {
            KeepAliveMsg ka{};
            auto now = std::chrono::steady_clock::now();
            ka.timestamp_us = std::chrono::duration_cast<std::chrono::microseconds>(
                now.time_since_epoch()).count();
            g_net.send(MsgType::KeepAlive, 0, &ka, sizeof(ka));
        }
        std::this_thread::sleep_for(std::chrono::seconds(2));
    }
}

int main(int argc, char* argv[]) {
    print_banner();

    uint16_t port = DEFAULT_PORT;
    int adapter = 0;
    int output = 0;

    for (int i = 1; i < argc; i++) {
        std::string arg = argv[i];
        if (arg == "--port" && i + 1 < argc) port = (uint16_t)atoi(argv[++i]);
        else if (arg == "--adapter" && i + 1 < argc) adapter = atoi(argv[++i]);
        else if (arg == "--output" && i + 1 < argc) output = atoi(argv[++i]);
    }

    // Init network
    if (!g_net.init()) {
        std::cerr << "[HOST] Failed to initialize network\n";
        return 1;
    }
    if (!g_net.bind(port)) {
        std::cerr << "[HOST] Failed to bind port " << port << "\n";
        return 1;
    }

    std::cout << "[HOST] Listening on port " << port << "\n";
    std::cout << "[HOST] Local IP: " << g_net.local_ip() << "\n";

    // Init capture
    if (!g_capture.init(adapter, output)) {
        std::cerr << "[HOST] Failed to initialize screen capture\n";
        std::cerr << "[HOST] Make sure no other app is capturing the screen\n";
        return 1;
    }

    g_input.set_screen_size(g_capture.width(), g_capture.height());

    std::cout << "[HOST] Screen: " << g_capture.width() << "x" << g_capture.height() << "\n";
    std::cout << "[HOST] Waiting for client connection...\n\n";

    // Start receiving
    g_net.start_receive(handle_message);

    // Start keepalive
    std::thread ka_thread(keepalive_loop);

    // Start capture loop
    std::thread capture_thread(capture_loop);

    // Wait for exit
    std::cout << "[HOST] Press Enter to stop...\n";
    std::cin.get();

    g_running = false;
    capture_thread.join();
    ka_thread.join();

    g_net.shutdown();
    g_capture.shutdown();

    std::cout << "[HOST] Stopped.\n";
    return 0;
}
