#pragma once
#include <cstdint>
#include <cstring>
#include <vector>

namespace ge {

constexpr uint32_t PROTOCOL_MAGIC = 0x47453031; // "GE01"
constexpr uint16_t MAX_FRAGMENT_SIZE = 1200;
constexpr uint16_t DEFAULT_PORT = 27015;

enum class MsgType : uint8_t {
    Handshake       = 1,
    HandshakeAck    = 2,
    Disconnect      = 3,
    KeepAlive       = 4,
    FrameStart      = 10,
    FrameData       = 11,
    FrameAck        = 12,
    InputMouse      = 20,
    InputKey        = 21,
    InputGamepad    = 22,
    PermRequest     = 30,
    PermResponse    = 31,
    PermUpdate      = 32,
};

enum class PermFlag : uint32_t {
    None        = 0,
    Mouse       = 1 << 0,
    Keyboard    = 1 << 1,
    Gamepad     = 1 << 2,
    Clipboard   = 1 << 3,
    All         = Mouse | Keyboard | Gamepad | Clipboard,
};

inline PermFlag operator|(PermFlag a, PermFlag b) {
    return static_cast<PermFlag>(static_cast<uint32_t>(a) | static_cast<uint32_t>(b));
}
inline PermFlag operator&(PermFlag a, PermFlag b) {
    return static_cast<PermFlag>(static_cast<uint32_t>(a) & static_cast<uint32_t>(b));
}
inline bool has_perm(PermFlag perms, PermFlag flag) {
    return (static_cast<uint32_t>(perms) & static_cast<uint32_t>(flag)) != 0;
}

#pragma pack(push, 1)

struct MsgHeader {
    uint32_t magic;
    MsgType  type;
    uint32_t sequence;
    uint32_t payload_size;
};

struct HandshakeMsg {
    char     app_name[32];
    uint32_t version;
    char     hostname[64];
    uint32_t screen_width;
    uint32_t screen_height;
    uint32_t fps_cap;
};

struct HandshakeAckMsg {
    bool     accepted;
    uint32_t session_id;
    PermFlag granted_perms;
    char     reject_reason[64];
};

struct FrameStartMsg {
    uint32_t frame_id;
    uint32_t width;
    uint32_t height;
    uint32_t total_size;
    uint32_t total_fragments;
    uint8_t  pixel_format; // 0=BGRA, 1=RGB, 2=JPEG
};

struct FrameDataMsg {
    uint32_t frame_id;
    uint16_t fragment_idx;
    uint16_t total_fragments;
    uint32_t data_size;
    // followed by data_size bytes
};

struct FrameAckMsg {
    uint32_t frame_id;
};

struct InputMouseMsg {
    int32_t  dx;
    int32_t  dy;
    int32_t  abs_x;
    int32_t  abs_y;
    uint32_t buttons;    // bit0=left, bit1=right, bit2=middle
    int16_t  wheel;
};

struct InputKeyMsg {
    uint16_t vk_code;
    bool     key_down;
    bool     is_extended;
};

struct InputGamepadMsg {
    uint8_t  pad_id;
    uint16_t buttons;
    int16_t  left_thumb_x;
    int16_t  left_thumb_y;
    int16_t  right_thumb_x;
    int16_t  right_thumb_y;
    uint8_t  left_trigger;
    uint8_t  right_trigger;
};

struct PermRequestMsg {
    PermFlag requested;
};

struct PermResponseMsg {
    PermFlag granted;
};

struct PermUpdateMsg {
    PermFlag new_perms;
};

struct KeepAliveMsg {
    uint64_t timestamp_us;
};

struct DisconnectMsg {
    uint32_t reason;
    char message[64];
};

#pragma pack(pop)

inline MsgHeader make_header(MsgType type, uint32_t seq, uint32_t payload_size) {
    MsgHeader h;
    h.magic = PROTOCOL_MAGIC;
    h.type = type;
    h.sequence = seq;
    h.payload_size = payload_size;
    return h;
}

inline bool validate_header(const MsgHeader& h) {
    return h.magic == PROTOCOL_MAGIC && h.payload_size <= 65536;
}

struct FrameFragment {
    uint32_t frame_id;
    uint16_t index;
    std::vector<uint8_t> data;
};

} // namespace ge
