use super::adapter::CApiPackageAdapter;
use super::types::{
    SNIFFER_PKG_ABI_VERSION_1, SNIFFER_PKG_MAGIC, SnifferPackageDescriptorV1, SnifferPackageHeader,
    SnifferPackageVTableV1, SnifferSlice,
};
use crate::package::{LauncherPackage, PackageKind};
use sniffer_core::vault::DataVault;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

static MOCK_DESTROYED: AtomicBool = AtomicBool::new(false);
static MOCK_INITIALIZED: AtomicBool = AtomicBool::new(false);

unsafe extern "C" fn mock_init(_ctx: *mut std::ffi::c_void) -> i32 {
    MOCK_INITIALIZED.store(true, Ordering::SeqCst);
    0
}

unsafe extern "C" fn mock_update(_ctx: *mut std::ffi::c_void, _dt: f32) {}
unsafe extern "C" fn mock_trim(_ctx: *mut std::ffi::c_void, _level: u32) {}
unsafe extern "C" fn mock_method(
    _ctx: *mut std::ffi::c_void,
    _method: SnifferSlice,
    _payload: SnifferSlice,
    out_buf: *mut u8,
    out_cap: usize,
    out_len: *mut usize,
) -> i32 {
    let reply = b"{\"status\":\"ok\"}";
    if out_cap >= reply.len() {
        // SAFETY: Test caller passes a writable `out_buf` of at least `out_cap`
        // bytes and a valid `out_len` pointer.
        unsafe {
            std::ptr::copy_nonoverlapping(reply.as_ptr(), out_buf, reply.len());
            *out_len = reply.len();
        }
        0
    } else {
        -1
    }
}

unsafe extern "C" fn mock_destroy(_ctx: *mut std::ffi::c_void) {
    MOCK_DESTROYED.store(true, Ordering::SeqCst);
}

#[test]
fn test_sniffer_slice_from_str() {
    let text = "hello sniffer";
    let slice = SnifferSlice::from_str(text);
    assert_eq!(slice.len, 13);
    // SAFETY: `slice` borrows `text`, which outlives this call.
    unsafe {
        assert_eq!(slice.as_str(), Some("hello sniffer"));
    }
}

#[test]
fn test_header_compatibility() {
    let header = SnifferPackageHeader {
        magic: SNIFFER_PKG_MAGIC,
        abi_version: SNIFFER_PKG_ABI_VERSION_1,
        package_id: SnifferSlice::from_str("com.test.pkg"),
        version_major: 1,
        version_minor: 0,
        version_patch: 0,
        reserved: 0,
    };
    assert!(header.is_compatible());

    let corrupted = SnifferPackageHeader {
        magic: [0, 0, 0, 0],
        ..header
    };
    assert!(!corrupted.is_compatible());
}

#[test]
fn test_c_abi_adapter_lifecycle_and_destroy() {
    let header = SnifferPackageHeader {
        magic: SNIFFER_PKG_MAGIC,
        abi_version: SNIFFER_PKG_ABI_VERSION_1,
        package_id: SnifferSlice::from_str("com.test.adapter"),
        version_major: 1,
        version_minor: 2,
        version_patch: 3,
        reserved: 0,
    };

    let vtable = SnifferPackageVTableV1 {
        init: mock_init,
        update: mock_update,
        trim_memory: mock_trim,
        method_call: mock_method,
        destroy: mock_destroy,
    };

    // Dummy non-null instance pointer
    let dummy_instance = 0x1234 as *mut std::ffi::c_void;
    let descriptor = SnifferPackageDescriptorV1 {
        header,
        vtable,
        instance: dummy_instance,
    };

    MOCK_DESTROYED.store(false, Ordering::SeqCst);
    MOCK_INITIALIZED.store(false, Ordering::SeqCst);

    {
        let mut adapter =
            CApiPackageAdapter::new(descriptor, PackageKind::Service).expect("valid descriptor");
        assert_eq!(adapter.meta().id, "com.test.adapter");
        assert_eq!(adapter.meta().version, (1, 2, 3));

        // Test query
        let res = adapter.query_service("ping", "{}").expect("query ok");
        assert_eq!(res, "{\"status\":\"ok\"}");

        // Test init
        let vault = Arc::new(DataVault::new(None));
        adapter.on_init(vault).expect("init ok");
        assert!(MOCK_INITIALIZED.load(Ordering::SeqCst));
        assert!(!MOCK_DESTROYED.load(Ordering::SeqCst));
    }

    // After dropping adapter, mock_destroy must have been invoked!
    assert!(MOCK_DESTROYED.load(Ordering::SeqCst));
}

#[test]
fn test_c_abi_adapter_rejects_incompatible_magic_and_version() {
    let bad_header = SnifferPackageHeader {
        magic: *b"BAD!",
        abi_version: 99,
        package_id: SnifferSlice::from_str("com.test.bad"),
        version_major: 1,
        version_minor: 0,
        version_patch: 0,
        reserved: 0,
    };
    let vtable = SnifferPackageVTableV1 {
        init: mock_init,
        update: mock_update,
        trim_memory: mock_trim,
        method_call: mock_method,
        destroy: mock_destroy,
    };
    let descriptor = SnifferPackageDescriptorV1 {
        header: bad_header,
        vtable,
        instance: 0x1234 as *mut std::ffi::c_void,
    };

    let err = CApiPackageAdapter::new(descriptor, PackageKind::Service);
    assert!(err.is_err());
}

unsafe extern "C" fn noop_destroy(_ctx: *mut std::ffi::c_void) {}

/// Builds a valid v1 service descriptor without touching the shared mock state.
fn service_descriptor(package_id: &'static str) -> SnifferPackageDescriptorV1 {
    SnifferPackageDescriptorV1 {
        header: SnifferPackageHeader {
            magic: SNIFFER_PKG_MAGIC,
            abi_version: SNIFFER_PKG_ABI_VERSION_1,
            package_id: SnifferSlice::from_str(package_id),
            version_major: 1,
            version_minor: 0,
            version_patch: 0,
            reserved: 0,
        },
        vtable: SnifferPackageVTableV1 {
            init: mock_init,
            update: mock_update,
            trim_memory: mock_trim,
            method_call: mock_method,
            destroy: noop_destroy,
        },
        instance: 0x1234 as *mut std::ffi::c_void,
    }
}

#[test]
fn test_c_abi_adapter_rejects_widget_and_hybrid_kinds() {
    for kind in [PackageKind::Widget, PackageKind::Hybrid] {
        let err = CApiPackageAdapter::new(service_descriptor("com.test.kind"), kind)
            .err()
            .expect("ABI v1 must reject non-service descriptors");
        let msg = err.to_string();
        assert!(
            msg.contains("services only") && msg.contains("ABI v2"),
            "unexpected rejection message for {kind:?}: {msg}"
        );
    }
}

#[test]
fn test_c_abi_adapter_interns_package_id_across_reloads() {
    let descriptor = service_descriptor("com.test.interned");
    let first = CApiPackageAdapter::new(descriptor, PackageKind::Service)
        .expect("valid service descriptor");
    assert_eq!(first.meta().id, "com.test.interned");
    assert_eq!(first.meta().kind, PackageKind::Service);
    let interned_ptr = first.meta().id.as_ptr();

    // Simulate repeated load/unload cycles of the same package. Before the
    // interner, each cycle leaked a fresh String via Box::leak.
    for _ in 0..64 {
        let adapter = CApiPackageAdapter::new(descriptor, PackageKind::Service)
            .expect("valid service descriptor");
        assert_eq!(
            adapter.meta().id.as_ptr(),
            interned_ptr,
            "repeated loads must reuse the interned package id instead of leaking a new one"
        );
    }
}
