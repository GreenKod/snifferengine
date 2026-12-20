use super::types::{SnifferPackageDescriptorV1, SnifferSlice};
use crate::error::PackageError;
use crate::package::{LauncherPackage, MemoryTrimLevel, PackageKind, PackageMeta};
use sniffer_core::vault::DataVault;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Process-wide interner for package IDs.
///
/// [`PackageMeta::id`] is a `&'static str` so metadata lookups stay
/// allocation-free on the render hot path. Interning guarantees each unique
/// package ID is leaked exactly **once**, no matter how many times a package is
/// loaded or reloaded — the previous `Box::leak` leaked on every load.
static PACKAGE_ID_INTERNER: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();

fn intern_package_id(id: &str) -> &'static str {
    let interner = PACKAGE_ID_INTERNER.get_or_init(|| Mutex::new(HashMap::new()));
    // Recover from a poisoned mutex: the map is still structurally valid, and
    // returning a dangling static would be far worse than continuing.
    let mut guard = interner
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(&existing) = guard.get(id) {
        return existing;
    }
    let interned: &'static str = Box::leak(id.to_string().into_boxed_str());
    guard.insert(id.to_string(), interned);
    interned
}

/// Safe RAII wrapper for dynamic libraries loaded through the C ABI v1 contract.
///
/// Ensures memory isolation by invoking `vtable.destroy(instance)` in the
/// guest library's memory space when the package is unloaded/dropped.
///
/// ABI v1 models **services only** — its vtable has no render hook, so widget
/// descriptors are rejected. Dynamic widgets require a future ABI v2.
pub struct CApiPackageAdapter {
    descriptor: SnifferPackageDescriptorV1,
    meta: PackageMeta,
}

// SAFETY: The ADR 001 C ABI v1 contract requires guest packages to be safe to
// hold and invoke behind `Arc<dyn LauncherPackage>` across host threads; the
// host also ensures `destroy` only runs in `Drop` with exclusive `&mut self`.
unsafe impl Send for CApiPackageAdapter {}
// SAFETY: Shared calls (`on_update`, `on_memory_trim`, `query_service`) only
// forward read-only references and thread-safe guest handles per ADR 001.
unsafe impl Sync for CApiPackageAdapter {}

impl CApiPackageAdapter {
    /// Constructs an adapter after verifying descriptor compatibility and validity.
    ///
    /// `kind` comes from the package manifest (ADR 002 makes the manifest the
    /// authoritative source). Only [`PackageKind::Service`] is accepted under
    /// C ABI v1.
    ///
    /// # Errors
    /// Returns [`PackageError::DynLoad`] or [`PackageError::Init`] if the descriptor
    /// is invalid, incompatible, or describes a kind v1 cannot host.
    pub fn new(
        descriptor: SnifferPackageDescriptorV1,
        kind: PackageKind,
    ) -> Result<Self, PackageError> {
        if !descriptor.header.is_compatible() {
            return Err(PackageError::DynLoad(format!(
                "Incompatible package header: magic={:?}, abi_version={}",
                descriptor.header.magic, descriptor.header.abi_version
            )));
        }

        if descriptor.instance.is_null() {
            return Err(PackageError::DynLoad(
                "Package returned null instance pointer".to_string(),
            ));
        }

        // SAFETY: `descriptor.header` passed compatibility validation; the guest
        // keeps `package_id` bytes valid for the lifetime of the loaded library.
        let pkg_id = unsafe { descriptor.header.package_id.as_str() }
            .ok_or_else(|| PackageError::DynLoad("Invalid UTF-8 in package_id".to_string()))?;

        if kind != PackageKind::Service {
            return Err(PackageError::DynLoad(format!(
                "package '{pkg_id}' declared kind {kind:?}; C ABI v1 supports services only (widgets require ABI v2)"
            )));
        }

        let meta = PackageMeta {
            id: intern_package_id(pkg_id),
            version: (
                descriptor.header.version_major,
                descriptor.header.version_minor,
                descriptor.header.version_patch,
            ),
            kind,
        };

        Ok(Self { descriptor, meta })
    }

    /// Access the underlying raw descriptor.
    #[must_use]
    pub const fn descriptor(&self) -> &SnifferPackageDescriptorV1 {
        &self.descriptor
    }
}

impl Drop for CApiPackageAdapter {
    fn drop(&mut self) {
        if !self.descriptor.instance.is_null() {
            // SAFETY: `instance` is non-null and owned exclusively by this adapter;
            // nulling it out afterward prevents double destruction.
            unsafe {
                (self.descriptor.vtable.destroy)(self.descriptor.instance);
            }
            self.descriptor.instance = std::ptr::null_mut();
        }
    }
}

impl LauncherPackage for CApiPackageAdapter {
    fn meta(&self) -> &PackageMeta {
        &self.meta
    }

    fn on_init(&mut self, _vault: Arc<DataVault>) -> Result<(), PackageError> {
        // SAFETY: Header and non-null `instance` were validated in `new`; `&mut self`
        // ensures exclusive access during initialization.
        let code = unsafe { (self.descriptor.vtable.init)(self.descriptor.instance) };
        if code == 0 {
            Ok(())
        } else {
            Err(PackageError::Init(format!(
                "C ABI init failed with exit code {code}"
            )))
        }
    }

    fn on_update(&self, _vault: &DataVault, dt_secs: f32) {
        // SAFETY: `instance` remains valid until `Drop` (which holds `&mut self`)
        // and the guest library remains loaded via `DynamicHandle`.
        unsafe {
            (self.descriptor.vtable.update)(self.descriptor.instance, dt_secs);
        }
    }

    fn on_memory_trim(&self, level: MemoryTrimLevel) {
        let lvl_u32 = match level {
            MemoryTrimLevel::Moderate => 0,
            MemoryTrimLevel::Critical => 1,
            MemoryTrimLevel::Emergency => 2,
        };
        // SAFETY: `instance` remains valid until `Drop` and `lvl_u32` is in `0..=2`
        // per the ADR 001 v1 contract.
        unsafe {
            (self.descriptor.vtable.trim_memory)(self.descriptor.instance, lvl_u32);
        }
    }

    fn on_unload(&mut self) {}

    fn query_service(&self, method: &str, payload: &str) -> Result<String, PackageError> {
        let method_slice = SnifferSlice::from_str(method);
        let payload_slice = SnifferSlice::from_str(payload);
        let mut buf = vec![0u8; 8192];
        let mut out_len = 0usize;

        // SAFETY: `method_slice` and `payload_slice` borrow live UTF-8 strings for
        // the duration of the call; `buf` provides `buf.len()` writable bytes and
        // `out_len` is a valid aligned local pointer.
        let code = unsafe {
            (self.descriptor.vtable.method_call)(
                self.descriptor.instance,
                method_slice,
                payload_slice,
                buf.as_mut_ptr(),
                buf.len(),
                &raw mut out_len,
            )
        };

        if code == 0 {
            let res_bytes = &buf[..out_len.min(buf.len())];
            String::from_utf8(res_bytes.to_vec()).map_err(|e| {
                PackageError::Poisoned(format!("invalid UTF-8 in method response: {e}"))
            })
        } else {
            Err(PackageError::UnsupportedMethod(format!(
                "method '{method}' failed with code {code}"
            )))
        }
    }
}
