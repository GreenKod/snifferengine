---
name: native-package-dev
description: >-
  Creates, modifies, and validates static built-in packages (WidgetPackage,
  LauncherPackage) and desktop C ABI v1 dynamic service packages under packages/
  and crates/sniffer_pkg/. Use when working on native packages, PackageManifest.toml,
  C ABI v1 descriptors, or dynamic package discovery and loading.
---

# Native Package Development (ADR 001 & ADR 002)

SnifferEngine uses a **two-tier package model** (see [`adr_001_c_abi_package_contract.md`](../../../crates/sniffer_pkg/docs/adr_001_c_abi_package_contract.md) and [`adr_002_package_loading_model.md`](../../../crates/sniffer_pkg/docs/adr_002_package_loading_model.md)):

| Tier | Kind | Linking | Platforms | Reference |
| --- | --- | --- | --- | --- |
| Tier 1 | Service (`LauncherPackage`) or Widget (`WidgetPackage`) | Static built-in (`register_service` / `register_widget`) | All | [`packages/scroll_view`](../../../packages/scroll_view/src/lib.rs) |
| Tier 2 | **Service only** (`LauncherPackage`) | Dynamic `cdylib` via C ABI v1 (`sniffer_pkg/dynamic`) | Desktop default (`SNIFFER_PACKAGES_DIR`); Android off by default | [`packages/perf_monitor`](../../../packages/perf_monitor/src/c_abi.rs) |

Dynamic **widgets** are **not** supported under C ABI v1 (the v1 vtable has no render hook) and are rejected by the loader.

## 1. C ABI v1 Dynamic Service Contract

Every dynamically loaded `.so` / `.dll` / `.dylib` must:

1. Build as `crate-type = ["rlib", "cdylib"]` in its `Cargo.toml`.
2. Export `extern "C" fn sniffer_package_v1_create() -> *mut SnifferPackageDescriptorV1`.
3. Never export Rust trait objects (`*mut Box<dyn Trait>`) across the shared-library boundary.
4. Populate `SnifferPackageHeader` with:
   - `magic = [0x53, 0x4E, 0x49, 0x46]` (`"SNIF"`),
   - `abi_version = 1`,
   - `package_id: SnifferSlice` (reverse-DNS), semantic version bytes, `reserved = 0`.
5. Implement `SnifferPackageVTableV1` (`init`, `update`, `trim_memory`, `method_call`, `destroy`) using `#[repr(C)]` POD types and borrowed `SnifferSlice` (`ptr`, `len`).
6. **Guest allocator ownership:** Every object allocated by the package must be freed inside `vtable.destroy(ctx)`. The host must never drop or free guest pointers directly.
7. Document every `unsafe` block and `pub unsafe fn` with `// SAFETY:` (`undocumented_unsafe_blocks = "deny"`).

## 2. Manifest & Trusted Discovery

Provide a `PackageManifest.toml` alongside the shared library (see [`packages/perf_monitor/PackageManifest.toml`](../../../packages/perf_monitor/PackageManifest.toml)):
- `[package]`: `id`, `name`, `version`, `kind` (`"service"` for dynamic ABI v1; `"widget"` stays static), `min_engine_version`.
- `[entry]`: `symbol = "sniffer_package_v1_create"`, `library_name = "<crate_lib>"`.
- `[permissions]`: declared system permissions.
- Runtime discovery (`SNIFFER_PACKAGES_DIR`) enforces canonical path containment, non-world-writable directories, and SHA-256 verification when declared.

## 3. Verification

```bash
cargo test --locked -p sniffer_pkg --all-features
cargo test --locked -p pkg_perfmon --all-features
cargo test --locked -p pkg_scroll --all-features
cargo test --locked -p sniffer_plugin --test bridge_pkg_test
cargo check --locked --workspace --no-default-features
```

To test loading a specific compiled shared library with `dynamic_load.rs`:
```bash
cargo build --locked -p pkg_perfmon
SNIFFER_TEST_PKG_SO=target/debug/libpkg_perfmon.so cargo test --locked -p sniffer_pkg --all-features --test dynamic_load
```

(On macOS use `.dylib`, on Windows use `pkg_perfmon.dll`.)

## 4. Pitfalls

- **Wrong `kind` in manifest:** Declaring `kind = "widget"` on a dynamic package fails ABI v1 loading by design.
- **Blocking worker shutdown:** Background threads inside services (like `pkg_perfmon`'s `worker.rs`) should wake immediately via `Condvar` / channel rather than unconditional `thread::sleep`, so `on_unload` / `destroy` never stalls.
- **Global statics in tests:** Use `AtomicBool` (not `static mut`) for mock lifecycle flags in C ABI tests.
- **Workspace updates:** Adding a package crate under `packages/*` is auto-included by `members = [..., "packages/*"]`, and requires updating [`ARCHITECTURE.md`](../../../ARCHITECTURE.md) per the Doc-Sync rule.
