#ifndef FRAME_NATIVE_H
#define FRAME_NATIVE_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/*
 * FRAME native C ABI, version 1.
 *
 * Ownership rules:
 * - frame_native_backend_name() returns a pointer to a static string owned by
 *   the library. The caller must not free it; it stays valid for the process
 *   lifetime.
 * - frame_native_context_create() returns an owned opaque handle or NULL on
 *   failure (for example, an ABI version mismatch). Exactly one owner is
 *   responsible for passing the handle to frame_native_context_destroy() once.
 * - A destroyed or NULL handle must not be used again.
 * - No pointer returned by this ABI refers to Rust-allocated memory.
 * - C++ exceptions must never cross this boundary. Functions return error
 *   values (NULL or a zero version) instead.
 */
#define FRAME_NATIVE_ABI_VERSION 1U

typedef struct FrameNativeContext FrameNativeContext;

uint32_t frame_native_abi_version(void);
const char *frame_native_backend_name(void);
FrameNativeContext *frame_native_context_create(uint32_t abi_version);
uint32_t frame_native_context_abi_version(const FrameNativeContext *context);
void frame_native_context_destroy(FrameNativeContext *context);

#ifdef __cplusplus
}
#endif

#endif /* FRAME_NATIVE_H */
