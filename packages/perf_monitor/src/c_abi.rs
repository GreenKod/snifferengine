//! ADR 001 C ABI v1 export for `pkg_perfmon`.
//!
//! The host loads `sniffer_package_v1_create`, validates the descriptor header,
//! and wraps the opaque instance in
//! [`sniffer_pkg::package::CApiPackageAdapter`]. This module is the guest side
//! of that contract; it never exposes a Rust trait object across the boundary.
//!
//! C ABI v1 models **services only** (ADR 002): the vtable has no render hook,
//! so widgets remain statically linked.

use crate::PerfMonitorPackage;
use sniffer_core::vault::DataVault;
use sniffer_pkg::package::{
    LauncherPackage, MemoryTrimLevel, SNIFFER_PKG_ABI_VERSION_1, SNIFFER_PKG_MAGIC,
    SnifferPackageDescriptorV1, SnifferPackageHeader, SnifferPackageVTableV1, SnifferSlice,
};
use std::ffi::c_void;
use std::sync::Arc;

/// Guest-side state behind the opaque `*mut c_void` the host stores.
struct GuestInstance {
    pkg: PerfMonitorPackage,
    /// The guest owns its own vault: ABI v1 `init` does not receive the host's
    /// `DataVault`. Hosts pull data through `method_call` (`getAllMetrics`,
    /// `getCpuUsage`, …).
    vault: Option<Arc<DataVault>>,
}

impl GuestInstance {
    fn new() -> Self {
        Self {
            pkg: PerfMonitorPackage::new(),
            vault: None,
        }
    }
}

fn map_trim_level(level: u32) -> MemoryTrimLevel {
    match level {
        0 => MemoryTrimLevel::Moderate,
        1 => MemoryTrimLevel::Critical,
        _ => MemoryTrimLevel::Emergency,
    }
}

unsafe extern "C" fn guest_init(ctx: *mut c_void) -> i32 {
    if ctx.is_null() {
        return -1;
    }
    // SAFETY: `ctx` was created by `sniffer_package_v1_create` via `Box::into_raw`
    // and host guarantees exclusive access during `init`.
    let instance = unsafe { &mut *ctx.cast::<GuestInstance>() };
    if instance.vault.is_some() {
        return 0;
    }

    let vault = Arc::new(DataVault::new(None));
    match instance.pkg.on_init(Arc::clone(&vault)) {
        Ok(()) => {
            instance.vault = Some(vault);
            0
        }
        Err(_) => -1,
    }
}

unsafe extern "C" fn guest_update(ctx: *mut c_void, dt_secs: f32) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: `ctx` is a live `GuestInstance` owned by this guest until `guest_destroy`.
    let instance = unsafe { &*ctx.cast::<GuestInstance>() };
    if let Some(vault) = instance.vault.as_ref() {
        instance.pkg.on_update(vault, dt_secs);
    }
}

unsafe extern "C" fn guest_trim_memory(ctx: *mut c_void, level: u32) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: `ctx` is a live `GuestInstance` owned by this guest until `guest_destroy`.
    let instance = unsafe { &*ctx.cast::<GuestInstance>() };
    instance.pkg.on_memory_trim(map_trim_level(level));
}

unsafe extern "C" fn guest_method_call(
    ctx: *mut c_void,
    method: SnifferSlice,
    payload: SnifferSlice,
    out_buf: *mut u8,
    out_cap: usize,
    out_len: *mut usize,
) -> i32 {
    if ctx.is_null() || out_buf.is_null() || out_len.is_null() {
        return -1;
    }

    // SAFETY: `ctx` is a live `GuestInstance` until `guest_destroy`, and host
    // keeps `method`/`payload` slice pointers valid for the duration of the call.
    let instance = unsafe { &*ctx.cast::<GuestInstance>() };
    // SAFETY: Host guarantees `method` points to valid readable bytes for this call.
    let method = unsafe { method.as_str() }.unwrap_or("");
    // SAFETY: Host guarantees `payload` points to valid readable bytes for this call.
    let payload = unsafe { payload.as_str() }.unwrap_or("");

    match instance.pkg.query_service(method, payload) {
        Ok(response) => {
            let bytes = response.as_bytes();
            let copy_len = bytes.len().min(out_cap);
            // SAFETY: `out_buf` and `out_len` are non-null; `copy_len <= out_cap`
            // bounds the write to the host-provided buffer.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, copy_len);
                *out_len = copy_len;
            }
            if copy_len < bytes.len() { -2 } else { 0 }
        }
        Err(_) => -3,
    }
}

unsafe extern "C" fn guest_destroy(ctx: *mut c_void) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: `ctx` came from `Box::into_raw` in `sniffer_package_v1_create`, and
    // the host calls `guest_destroy` at most once with exclusive ownership.
    let mut instance = unsafe { Box::from_raw(ctx.cast::<GuestInstance>()) };
    instance.pkg.on_unload();
    drop(instance);
}

const VTABLE: SnifferPackageVTableV1 = SnifferPackageVTableV1 {
    init: guest_init,
    update: guest_update,
    trim_memory: guest_trim_memory,
    method_call: guest_method_call,
    destroy: guest_destroy,
};

/// ADR 001 v1 entry point.
///
/// The host copies the descriptor and keeps the instance/vtable alive until it
/// calls `destroy`. ABI v1 has no descriptor destructor, so the small
/// descriptor allocation is intentionally leaked once per load; the guest still
/// owns and frees the opaque instance through `destroy`.
#[unsafe(no_mangle)]
pub extern "C" fn sniffer_package_v1_create() -> *mut SnifferPackageDescriptorV1 {
    let instance = Box::into_raw(Box::new(GuestInstance::new())).cast::<c_void>();
    let descriptor = SnifferPackageDescriptorV1 {
        header: SnifferPackageHeader {
            magic: SNIFFER_PKG_MAGIC,
            abi_version: SNIFFER_PKG_ABI_VERSION_1,
            package_id: SnifferSlice::from_str("com.sniffer.perf"),
            version_major: 0,
            version_minor: 1,
            version_patch: 0,
            reserved: 0,
        },
        vtable: VTABLE,
        instance,
    };

    Box::into_raw(Box::new(descriptor))
}
