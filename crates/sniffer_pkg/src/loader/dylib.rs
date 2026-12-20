#[cfg(feature = "dynamic")]
use std::path::Path;

/// The only entry-point symbol a C ABI v1 package may export.
///
/// ADR 002 fixes this symbol: there is no Rust-ABI fallback and no
/// manifest-controlled symbol lookup, so a library that does not speak the
/// versioned descriptor contract is rejected before any function pointer runs.
#[cfg(feature = "dynamic")]
pub const SNIFFER_PKG_V1_CREATE_SYMBOL: &[u8] = b"sniffer_package_v1_create\0";

/// RAII guard that keeps a dynamically loaded library alive.
#[cfg(feature = "dynamic")]
pub struct DynamicHandle {
    _lib: libloading::Library,
}

#[cfg(feature = "dynamic")]
impl std::fmt::Debug for DynamicHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DynamicHandle").finish_non_exhaustive()
    }
}

#[cfg(feature = "dynamic")]
type PackageCreateV1Fn = unsafe extern "C" fn() -> *mut crate::package::SnifferPackageDescriptorV1;

/// Load a package implementing the C ABI v1 contract from a shared library.
///
/// Only `sniffer_package_v1_create` is accepted. The descriptor header is
/// validated by [`CApiPackageAdapter`][crate::package::CApiPackageAdapter]
/// before any lifecycle call is made.
///
/// `kind` comes from the manifest; C ABI v1 only hosts
/// [`PackageKind::Service`][crate::package::PackageKind::Service].
///
/// # Safety
/// Caller guarantees that `path` points to a valid dynamic library.
#[cfg(feature = "dynamic")]
pub unsafe fn load_c_abi_package(
    path: &Path,
    kind: crate::package::PackageKind,
) -> Result<
    (
        std::sync::Arc<dyn crate::package::LauncherPackage>,
        DynamicHandle,
    ),
    crate::error::PackageError,
> {
    use crate::error::PackageError;

    let lib = unsafe { libloading::Library::new(path) }?;

    // Scope the symbol borrow so `lib` can be moved into `DynamicHandle`.
    let descriptor_ptr = {
        let create: libloading::Symbol<PackageCreateV1Fn> =
            unsafe { lib.get(SNIFFER_PKG_V1_CREATE_SYMBOL) }.map_err(|e| {
                PackageError::DynLoad(format!(
                    "missing C ABI v1 entry point 'sniffer_package_v1_create': {e}"
                ))
            })?;
        unsafe { create() }
    };

    if descriptor_ptr.is_null() {
        return Err(PackageError::DynLoad(
            "sniffer_package_v1_create returned a null descriptor".to_string(),
        ));
    }

    // The descriptor is a POD snapshot; the guest keeps ownership of both the
    // allocation and the opaque instance behind it.
    let descriptor = unsafe { *descriptor_ptr };
    let adapter = crate::package::CApiPackageAdapter::new(descriptor, kind)?;
    let arc: std::sync::Arc<dyn crate::package::LauncherPackage> = std::sync::Arc::new(adapter);

    Ok((arc, DynamicHandle { _lib: lib }))
}
