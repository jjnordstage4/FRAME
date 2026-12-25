//! Safe Rust boundary to FRAME's C++ native component.
//!
//! The C ABI is declared in `native/cpp/include/frame_native.h`. This crate
//! contains every `unsafe` operation at the boundary: the external
//! declarations, pointer checks, and handle lifetime. Callers use only safe
//! Rust types and [`NativeError`] values.

use std::ffi::{c_char, CStr};
use std::ptr::NonNull;

use thiserror::Error;

/// ABI version expected by this Rust wrapper.
///
/// This must match `FRAME_NATIVE_ABI_VERSION` in `frame_native.h`.
pub const FRAME_NATIVE_ABI_VERSION: u32 = 1;

/// Opaque C++ context handle. Its definition exists only in C++.
#[repr(C)]
struct FrameNativeContext {
    _private: [u8; 0],
}

extern "C" {
    fn frame_native_abi_version() -> u32;
    fn frame_native_backend_name() -> *const c_char;
    fn frame_native_context_create(abi_version: u32) -> *mut FrameNativeContext;
    fn frame_native_context_abi_version(context: *const FrameNativeContext) -> u32;
    fn frame_native_context_destroy(context: *mut FrameNativeContext);
}

/// Error returned by the native C ABI boundary.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NativeError {
    /// The C++ component reports a different ABI version.
    #[error("native ABI mismatch: wrapper expects {expected}, component reports {found}")]
    AbiMismatch {
        /// ABI version expected by this wrapper.
        expected: u32,
        /// ABI version reported by the native component.
        found: u32,
    },
    /// The native component returned a null handle.
    #[error("native component returned a null context handle")]
    NullContext,
    /// The native component returned a missing or invalid backend name.
    #[error("native component returned an invalid backend name")]
    InvalidBackendName,
}

/// Return the ABI version reported by the linked C++ component.
#[must_use]
pub fn abi_version() -> u32 {
    // SAFETY: The C function takes no arguments, has no preconditions, and
    // returns a plain integer.
    unsafe { frame_native_abi_version() }
}

/// Return the C++ backend name.
///
/// # Errors
///
/// Returns [`NativeError::InvalidBackendName`] if the component returns a
/// null, empty, or non-UTF-8 string.
pub fn backend_name() -> Result<&'static str, NativeError> {
    // SAFETY: The C function returns a pointer to a static, NUL-terminated
    // string owned by the C++ component. The pointer stays valid for the whole
    // process lifetime and is never freed by Rust.
    let raw = unsafe { frame_native_backend_name() };
    if raw.is_null() {
        return Err(NativeError::InvalidBackendName);
    }
    // SAFETY: `raw` is non-null and points to a NUL-terminated static string.
    let name: &'static CStr = unsafe { CStr::from_ptr(raw) };
    let name = name.to_str().map_err(|_| NativeError::InvalidBackendName)?;
    if name.is_empty() {
        return Err(NativeError::InvalidBackendName);
    }
    Ok(name)
}

/// Owned handle to a C++ native context.
///
/// The handle is not `Clone`. Dropping it calls the C++ destroy function
/// exactly once. Ownership never crosses the boundary: Rust creates the handle
/// and keeps it exclusively.
#[derive(Debug)]
pub struct NativeContext {
    raw: NonNull<FrameNativeContext>,
}

impl NativeContext {
    /// Create a native context after checking the C ABI version.
    ///
    /// # Errors
    ///
    /// Returns [`NativeError::AbiMismatch`] when the component reports an ABI
    /// version other than [`FRAME_NATIVE_ABI_VERSION`], and
    /// [`NativeError::NullContext`] when the C++ component cannot allocate a
    /// context.
    pub fn new() -> Result<Self, NativeError> {
        let found = abi_version();
        if found != FRAME_NATIVE_ABI_VERSION {
            return Err(NativeError::AbiMismatch {
                expected: FRAME_NATIVE_ABI_VERSION,
                found,
            });
        }
        // SAFETY: The ABI version matches. The C function either returns a
        // valid heap pointer owned by the caller or NULL; NULL is checked
        // below before the pointer is stored.
        let raw = unsafe { frame_native_context_create(FRAME_NATIVE_ABI_VERSION) };
        let raw = NonNull::new(raw).ok_or(NativeError::NullContext)?;
        Ok(Self { raw })
    }

    /// Return the ABI version stored in this native context.
    #[must_use]
    pub fn abi_version(&self) -> u32 {
        // SAFETY: `self.raw` is a live handle returned by the C++ create
        // function. It stays valid until `Drop`, and the C function only reads
        // it.
        unsafe { frame_native_context_abi_version(self.raw.as_ptr()) }
    }
}

impl Drop for NativeContext {
    fn drop(&mut self) {
        // SAFETY: `self.raw` was created by `frame_native_context_create` and
        // has not been destroyed. This is the only owner, so the destroy
        // function is called exactly once.
        unsafe { frame_native_context_destroy(self.raw.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_version_matches_wrapper() {
        assert_eq!(abi_version(), FRAME_NATIVE_ABI_VERSION);
    }

    #[test]
    fn backend_name_is_valid() {
        let name = backend_name().expect("backend name must be valid");
        assert_eq!(name, "frame-native-cpp/1");
    }

    #[test]
    fn context_create_use_and_destroy() {
        let context = NativeContext::new().expect("context must be created");
        assert_eq!(context.abi_version(), FRAME_NATIVE_ABI_VERSION);
        drop(context);

        let second = NativeContext::new().expect("second context must be created");
        assert_eq!(second.abi_version(), FRAME_NATIVE_ABI_VERSION);
    }

    #[test]
    fn wrong_abi_version_returns_null() {
        // SAFETY: Calling create with an invalid ABI version is allowed by the
        // C ABI contract and must return NULL without taking ownership.
        let raw = unsafe { frame_native_context_create(FRAME_NATIVE_ABI_VERSION + 1) };
        assert!(raw.is_null());
    }
}
