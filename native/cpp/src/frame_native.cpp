#include "frame_native.h"

#include <cstdint>
#include <new>

struct FrameNativeContext {
    uint32_t abi_version;
};

namespace {
constexpr uint32_t kAbiVersion = FRAME_NATIVE_ABI_VERSION;
constexpr const char *kBackendName = "frame-native-cpp/1";
} // namespace

extern "C" {

uint32_t frame_native_abi_version(void) { return kAbiVersion; }

const char *frame_native_backend_name(void) { return kBackendName; }

FrameNativeContext *frame_native_context_create(uint32_t abi_version) {
    if (abi_version != kAbiVersion) {
        return nullptr;
    }
    return new (std::nothrow) FrameNativeContext{abi_version};
}

uint32_t frame_native_context_abi_version(const FrameNativeContext *context) {
    if (context == nullptr) {
        return 0;
    }
    return context->abi_version;
}

void frame_native_context_destroy(FrameNativeContext *context) { delete context; }

} // extern "C"
