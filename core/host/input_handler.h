#pragma once
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <Windows.h>
#include <Xinput.h>
#include "../common/protocol.h"
#include <mutex>

#pragma comment(lib, "xinput.lib")

namespace ge {

class InputHandler {
public:
    InputHandler();

    void set_permissions(PermFlag perms);
    PermFlag get_permissions() const;
    bool has_permission(PermFlag flag) const;

    void handle_mouse(const InputMouseMsg& msg);
    void handle_key(const InputKeyMsg& msg);
    void handle_gamepad(const InputGamepadMsg& msg);

    void set_screen_size(uint32_t w, uint32_t h);

private:
    PermFlag permissions_ = PermFlag::None;
    uint32_t screen_w_ = 1920;
    uint32_t screen_h_ = 1080;
    mutable std::mutex mutex_;
};

} // namespace ge
