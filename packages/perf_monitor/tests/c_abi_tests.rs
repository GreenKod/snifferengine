#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Direct ADR 001 C ABI v1 guest-side tests for `pkg_perfmon::c_abi`.

use pkg_perfmon::c_abi::sniffer_package_v1_create;
use sniffer_pkg::package::{SNIFFER_PKG_ABI_VERSION_1, SNIFFER_PKG_MAGIC, SnifferSlice};
use std::ptr;

#[test]
fn c_abi_null_guards_do_not_panic_or_dereference() {
    let desc_ptr = sniffer_package_v1_create();
    assert!(!desc_ptr.is_null());

    // SAFETY: `sniffer_package_v1_create` returns a uniquely owned, valid
    // `SnifferPackageDescriptorV1` allocated via `Box::into_raw`.
    let desc = unsafe { Box::from_raw(desc_ptr) };
    let vtable = desc.vtable;

    let empty = SnifferSlice::from_str("");
    let mut buf = [0u8; 64];
    let mut out_len = 0usize;

    // SAFETY: All vtable functions explicitly guard against null `ctx`.
    unsafe {
        assert_eq!((vtable.init)(ptr::null_mut()), -1);
        (vtable.update)(ptr::null_mut(), 0.016);
        (vtable.trim_memory)(ptr::null_mut(), 0);
        assert_eq!(
            (vtable.method_call)(
                ptr::null_mut(),
                empty,
                empty,
                buf.as_mut_ptr(),
                buf.len(),
                &raw mut out_len,
            ),
            -1
        );
        assert_eq!(
            (vtable.method_call)(
                desc.instance,
                empty,
                empty,
                ptr::null_mut(),
                buf.len(),
                &raw mut out_len,
            ),
            -1
        );
        assert_eq!(
            (vtable.method_call)(
                desc.instance,
                empty,
                empty,
                buf.as_mut_ptr(),
                buf.len(),
                ptr::null_mut(),
            ),
            -1
        );
        (vtable.destroy)(ptr::null_mut());
        (vtable.destroy)(desc.instance);
    }
}

#[test]
fn c_abi_lifecycle_queries_truncation_and_unknown_method() {
    let desc_ptr = sniffer_package_v1_create();
    assert!(!desc_ptr.is_null());

    // SAFETY: `sniffer_package_v1_create` returns a uniquely owned, valid
    // `SnifferPackageDescriptorV1` allocated via `Box::into_raw`.
    let desc = unsafe { Box::from_raw(desc_ptr) };
    assert_eq!(desc.header.magic, SNIFFER_PKG_MAGIC);
    assert_eq!(desc.header.abi_version, SNIFFER_PKG_ABI_VERSION_1);

    // SAFETY: `header.package_id` points to a `'static` UTF-8 string slice.
    let pkg_id = unsafe { desc.header.package_id.as_str() }.expect("valid package_id utf8");
    assert_eq!(pkg_id, "com.sniffer.perf");

    let vtable = desc.vtable;
    let instance = desc.instance;

    // SAFETY: `instance` was returned by `sniffer_package_v1_create` and is
    // exclusively owned by this test until `destroy` is called below.
    unsafe {
        assert_eq!((vtable.init)(instance), 0);
        // Second init is idempotent.
        assert_eq!((vtable.init)(instance), 0);

        (vtable.update)(instance, 0.016);
        (vtable.trim_memory)(instance, 0);
        (vtable.trim_memory)(instance, 1);
        (vtable.trim_memory)(instance, 2);

        let method = SnifferSlice::from_str("getAllMetrics");
        let payload = SnifferSlice::from_str("{}");
        let mut buf = vec![0u8; 4096];
        let mut out_len = 0usize;

        let rc = (vtable.method_call)(
            instance,
            method,
            payload,
            buf.as_mut_ptr(),
            buf.len(),
            &raw mut out_len,
        );
        assert_eq!(rc, 0);
        assert!(out_len > 0);
        let json_str = std::str::from_utf8(&buf[..out_len]).expect("valid utf8 metrics");
        let parsed: serde_json::Value = serde_json::from_str(json_str).expect("valid json");
        assert!(parsed.is_object());

        // Truncated buffer returns -2.
        let mut tiny = [0u8; 4];
        let mut tiny_len = 0usize;
        let rc_trunc = (vtable.method_call)(
            instance,
            method,
            payload,
            tiny.as_mut_ptr(),
            tiny.len(),
            &raw mut tiny_len,
        );
        assert_eq!(rc_trunc, -2);
        assert_eq!(tiny_len, 4);

        // Unknown method returns -3.
        let bad_method = SnifferSlice::from_str("nonexistent");
        let rc_unknown = (vtable.method_call)(
            instance,
            bad_method,
            payload,
            buf.as_mut_ptr(),
            buf.len(),
            &raw mut out_len,
        );
        assert_eq!(rc_unknown, -3);

        (vtable.destroy)(instance);
    }
}
