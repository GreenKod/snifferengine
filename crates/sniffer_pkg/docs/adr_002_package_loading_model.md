# ADR 002: Package Loading Model — Static Built-ins and C ABI Dynamic Services

**Status:** Accepted (2026-12-01, implemented in Plan 0003)
**Date:** 2026-12-01
**Area:** `crates/sniffer_pkg`, `crates/sniffer_platform_*`, `crates/sniffer_engine`, `packages/*`
**Relates to:** [ADR 001](adr_001_c_abi_package_contract.md), Plan 0003 (Engine Review Remediation)

---

## 1. Context

### 1.1 What the code actually does today

`sniffer_pkg` currently exposes **two package-loading mechanisms at once**, and only one of them runs in production:

| Mechanism | Intended use | Actual state |
| --- | --- | --- |
| Statically linked packages (`pkg_scroll`, `pkg_perfmon` compiled into the platform crate) | always available | **This is what both platforms use.** `sniffer_platform_desktop/src/app/state.rs:146-152`, `sniffer_platform_android/src/app/state.rs:139-145`. |
| Runtime dynamic loading (`dynamic` feature + `PackageDiscovery`) | load `.so`/`.dll` packages from disk | **Dead in production.** No crate enables `sniffer_pkg/dynamic`; `PackageDiscovery` and `load_manifest_into_registry` are referenced only from tests. |

The public documentation still advertises runtime native packages as a shipped capability (`README.md:20`, `README.md:49`).

### 1.2 Three concrete defects that force a decision

1. **The dynamic path is not merely unused — it is unsafe.**
   `load_manifest_into_registry` tries the C ABI loader first for services and only then falls back to the legacy Rust-ABI loader (`crates/sniffer_pkg/src/discovery/loader.rs`). The packages export the legacy symbol (`sniffer_pkg_create`) returning `*mut Box<dyn LauncherPackage>` (`packages/perf_monitor/src/lib.rs:161`), but the C ABI loader interprets that pointer as `*mut SnifferPackageDescriptorV1` and dereferences it — reading a descriptor (tens of bytes) out of a 16-byte `Box<dyn>` allocation. That is an out-of-bounds, type-confused read. It survives only because the magic check fails and the fallback runs.

2. **The legacy path is Rust-ABI, not C ABI.**
   `type ServiceCreateFn = unsafe extern "C" fn() -> *mut Box<dyn LauncherPackage>` (`crates/sniffer_pkg/src/loader/dylib.rs:18`). A `Box<dyn Trait>` fat pointer depends on the `rustc` version, flags, and target; passing it across a shared-library boundary is exactly what ADR 001 was written to eliminate.

3. **The v1 vtable cannot express a widget.**
   `SnifferPackageVTableV1` only has `init`, `update`, `trim_memory`, `method_call`, and `destroy` (`crates/sniffer_pkg/src/package/c_abi/types.rs:73-103`). There is no render callback, because rendering needs the host `Renderer` and Taffy layout-adjacent geometry. Correspondingly, `CApiPackageAdapter` implements `LauncherPackage` only, never `WidgetPackage`. Dynamic **widgets** are therefore not representable under ABI v1.

### 1.3 Additional defects addressed by the same decision

- `CApiPackageAdapter::new` leaks `package_id` with `Box::leak` on every load (`crates/sniffer_pkg/src/package/c_abi/adapter.rs:43`) and hardcodes `PackageKind::Service` (`:49`).
- `PackageMeta.id` is `&'static str` (`crates/sniffer_pkg/src/package/mod.rs:54`) for hot-path reasons, which is what invited the leak.

---

## 2. Decision

Adopt a **two-tier package model with one trait surface and one dynamic contract**:

1. **Tier 1 — Built-in packages (static).**
   `pkg_scroll` and `pkg_perfmon` are compiled into the host and registered directly. This is the default and the only path for **widgets** today. It remains supported on every platform.

2. **Tier 2 — External packages (dynamic, services only).**
   Native shared libraries are loaded at runtime through the ADR 001 C ABI v1 descriptor (`sniffer_package_v1_create`). Under ABI v1 this path supports **services only**, because the vtable has no render hook. Dynamic widgets wait for a future vtable v2.

3. **The Rust-ABI dynamic loader is abolished.**
   `load_service_dylib*`, `load_widget_dylib*`, `ServiceCreateFn`, and `WidgetCreateFn` are removed. There must be exactly one dynamic contract: ADR 001.

4. **The manifest is authoritative for package kind.**
   A dynamic package that declares `kind = "widget"` is rejected by the v1 loader with a clear error instead of being silently treated as a service. `CApiPackageAdapter` takes an explicit `PackageKind` (and validates it) rather than hardcoding it.

5. **Feature policy.**
   `dynamic` is enabled by `sniffer_platform_desktop` and forwarded by `sniffer_engine`. It stays **off by default on Android** until a follow-up implements loading from `nativeLibraryDir` with the same path-containment and SHA-256 checks. Android continues to ship Tier 1 only.

6. **Documentation states this model exactly.**
   The README no longer claims general `.so`/`.dll` extensibility; it documents static built-ins and desktop dynamic services, and marks dynamic widgets as future work.

---

## 3. Specification

### 3.1 Tier definitions

| Tier | Artifact | Loaded by | Kinds | Platforms |
| --- | --- | --- | --- | --- |
| 1 | Rust crate compiled into the host | `PackageRegistry::register_service` / `register_widget` | service, widget | all |
| 2 | `cdylib` + `PackageManifest.toml` | `PackageDiscovery` → `load_manifest_into_registry` | service (v1) | desktop (default), Android (future) |

Both tiers ultimately produce `Arc<dyn LauncherPackage>` / `Arc<dyn WidgetPackage>` in the same `PackageRegistry`. The registry and the rest of the engine must not care which tier a package came from.

### 3.2 One dynamic contract

- Export symbol: `sniffer_package_v1_create() -> *mut SnifferPackageDescriptorV1` (ADR 001 §3.1).
- Header handshake (`SNIF`, `abi_version == 1`) is checked **before** any vtable pointer is called.
- `destroy` is always invoked by the host through the vtable; the host never deallocates a guest pointer.
- A package compiled as `cdylib` MUST NOT export Rust trait objects. `pkg_scroll` drops its `sniffer_widget_create` / `pkg_create_widget` exports; `pkg_perfmon` replaces its `*mut Box<dyn LauncherPackage>` export with a descriptor export.

### 3.3 Kind authority and adapter construction

- `ManifestPackageKind` is the source of truth for a dynamic package.
- `CApiPackageAdapter::new(descriptor, kind)`:
  - rejects `Widget` and `Hybrid` with `PackageError::DynLoad("widget packages require C ABI v2")`;
  - stores the manifest kind in `PackageMeta`.
- Package IDs are interned once per unique string (`OnceLock<Mutex<HashSet<&'static str>>>`) so repeated load cycles do not grow memory. `PackageMeta.id` stays `&'static str`.
- The ABI header's `reserved` byte stays `0` in v1. It is **not** used for kind; if a standalone (manifest-less) loader is ever needed, that requires a v2 header, not a reinterpretation of a reserved field.

### 3.4 Discovery and search paths

- Dynamic packages are discovered only under an explicit trusted root configured by the host.
- Existing ADR 001 §4 rules apply unchanged: SHA-256 verification when declared, canonical-path containment, and rejection of world-writable directories.
- Android, when implemented, uses the application's private `nativeLibraryDir` and the same integrity checks.

### 3.5 What is explicitly out of scope for ABI v1

- Dynamic GPU widgets (needs a render callback or an offscreen texture contract).
- Hot-reload of a package mid-frame (unload must remain a quiescent-point operation).
- Cross-language packages that are not built against `repr(C)` types.

---

## 4. Consequences

### Positive

- The public claim matches the code; there is one loading model to reason about and test.
- Removes the undefined-behaviour type confusion in the C-ABI-first loader attempt.
- Removes an unstable Rust-ABI boundary while keeping the designed extensibility for services.
- `PackageKind` is accurate; widget-specific registry behaviour cannot be silently applied to a service.
- Static built-ins keep Android shipping without a new runtime risk.

### Negative / trade-offs

- Dynamic widgets are deferred; users who expected runtime widgets get a documented limitation.
- Desktop and Android feature sets diverge (`dynamic` on/off) until the Android follow-up lands.
- `pkg_perfmon` needs a real vtable implementation (state behind an opaque pointer, `method_call` JSON handling), which is more code than the current one-line trait-object export.

### Neutral

- `pkg_scroll` losing its `cdylib` exports is not a regression, because those exports were never safely loadable.

---

## 5. Migration order

This ADR is executed through Plan 0003; it does not introduce a separate track.

1. **Plan 0003 / Stage 1.2** — adapter metadata: interner, explicit/validated kind, reject widgets on v1.
2. **Plan 0003 / Stage 1.4a** — delete the Rust-ABI loaders and the `cdylib` Rust-trait-object exports; stop the C-ABI-first-then-fallback sequence (call the C ABI only).
3. **Plan 0003 / Stage 1.4b** — give `pkg_perfmon` a real ADR 001 descriptor export and prove it loads end-to-end; add a negative test for incompatible magic/version.
4. **Plan 0003 / Stage 1.3** — enable `dynamic` on desktop and wire `PackageDiscovery` at startup behind that feature; keep static built-ins.
5. **Plan 0003 / Stage 1.5** — README and ADR 001 cross-links updated to this model.
6. **Follow-up (not in Plan 0003)** — Android dynamic services from `nativeLibraryDir`, if the product needs them.

Ordering rationale: the adapter and loader changes are prerequisites for any safe dynamic load; the desktop wiring only happens once the loader is trustworthy.

---

## 6. Affected crates and files

| Crate / file | Change |
| --- | --- |
| `crates/sniffer_pkg/src/package/c_abi/adapter.rs` | explicit kind, interner, reject widgets, remove `Box::leak` |
| `crates/sniffer_pkg/src/package/mod.rs` | document the two-tier model on `LauncherPackage` / `WidgetPackage` |
| `crates/sniffer_pkg/src/loader/dylib.rs` | delete Rust-ABI loaders; keep only `load_c_abi_package` |
| `crates/sniffer_pkg/src/discovery/loader.rs` | remove the legacy fallback branch |
| `crates/sniffer_pkg/Cargo.toml` | document `dynamic` as desktop-default, Android-off |
| `crates/sniffer_platform_desktop` | enable `sniffer_pkg/dynamic`, run discovery at startup |
| `crates/sniffer_platform_android` | unchanged in Plan 0003 (Tier 1 only) |
| `crates/sniffer_engine` | forward a `dynamic-packages` feature |
| `packages/perf_monitor` | replace trait-object export with descriptor vtable |
| `packages/scroll_view` | remove `cdylib` Rust-trait-object exports |
| `README.md`, `crates/sniffer_pkg/docs/adr_001_*.md` | align claims, cross-link this ADR |

---

## 7. Alternatives considered

**A. Static-only (remove dynamic loading entirely).**
Simplest and lowest risk, but discards ADR 001, two `PackageManifest.toml` files, and `cdylib` build support. It also removes a differentiator the project has already documented. Rejected as the primary model; retained as the fallback if Stage 1.4 proves too costly.

**B. Dynamic-first for services and widgets.**
Rejected for v1 because the vtable cannot express `WidgetPackage` and because Android packaging/loading is not ready. Would require a vtable v2 plus an offscreen-texture contract before it is honest.

**C. Keep the status quo.**
Rejected: unsafe pointer reinterpretation, unstable Rust ABI across a library boundary, leaking adapter metadata, and documentation that overstates capability.

---

## 8. Sign-off checklist

- [x] Maintainer accepts the two-tier model (static built-ins + desktop dynamic services).
- [x] Maintainer accepts deferring dynamic widgets to C ABI v2.
- [x] Maintainer accepts the manifest as the sole source of `PackageKind`.
- [x] Maintainer accepts Android dynamic loading as a separate follow-up.
- [x] Plan 0003 Stage 1.1 can be marked complete and Stage 1.2 started.
