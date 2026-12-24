---
name: host-bridge-and-js-bindings
description: >-
  Adds or updates host platform capabilities across HostPlatformBridge,
  permission_manager capability gating, QuickJS bindings, encrypted JS preamble
  scripts, Desktop and Android implementations, and SnifferUI helpers. Use when
  exposing a new native/OS operation to JavaScript plugins or changing host
  authorization rules.
---

# Host Bridge & QuickJS Bindings

All host-platform operations exposed to QuickJS plugins cross strict authorization and sandboxing boundaries. Follow every step below so capabilities stay secure, consistent across Desktop and Android, and registered in codegen.

## 1. End-to-End Checklist

1. **Trait boundary (`crates/sniffer_plugin/src/js/host_bridge.rs`):**
   - Add the method to `HostPlatformBridge` (every platform method **must** accept `caller_id: &str`).
   - Provide a safe default no-op/empty implementation only when appropriate, plus a matching module-level dispatch helper.
2. **Permission gating (`crates/sniffer_plugin/src/js/permission_manager.rs`):**
   - Reuse or define the capability constant (`PERM_*`).
   - Gate sensitive operations with `permission_granted` / `has_launch_permission` before calling the bridge.
   - Distinguish baseline permissions (`is_baseline_permission`) from explicit grants, and restrict administrative host operations to master plugins (`is_master == true`).
3. **QuickJS binding registration:**
   - Wire the Rust host function into the right module:
     - `crates/sniffer_plugin/src/js/bindings_app/` (`apps.rs`, `ipc.rs`, `mod.rs`)
     - `crates/sniffer_plugin/src/js/bindings_vault.rs`
     - `crates/sniffer_plugin/src/js/bindings_pkg.rs`
     - `crates/sniffer_plugin/src/js/bindings_ui.rs`
   - Do not bypass watchdog deadlines or memory quotas (`maxMemoryMb`).
4. **Encrypted JS preamble (if adding low-level runtime shims):**
   - Edit files in `crates/sniffer_plugin/src/js/preamble/` (`ipc.js`, `vault.js`, `system.js`, `timers.js`, `shared_view.js`).
   - If creating a **new** preamble file, register it in `preamble_files` inside [`crates/sniffer_plugin/build.rs`](../../../crates/sniffer_plugin/build.rs). Unlisted files are silently excluded from XOR-encrypted `OUT_DIR/encrypted_assets.rs` (`IPC_PREAMBLE_JS`).
5. **Platform implementations:**
   - **Desktop:** implement on `DesktopHostBridge` in [`crates/sniffer_platform_desktop/src/lib.rs`](../../../crates/sniffer_platform_desktop/src/lib.rs) (safe simulator/mock behavior).
   - **Android:** implement in `crates/sniffer_platform_android/src/app/bridge.rs` and `crates/sniffer_platform_android/src/jni/bridge/`. Remember these are `#[cfg(target_os = "android")]` — verify with the `android-cross-platform` skill.
6. **Framework JS API (if plugin-facing):**
   - Expose wrapper in `framework/system.js`, update `framework/types.d.ts`, and regenerate `framework/sniffer_ui.js` (follow the `sniffer-ui-framework` skill).
7. **Update `ARCHITECTURE.md`:** if new permission semantics, preamble files, or bindings are added (Doc-Sync rule).

## 2. Verification

```bash
bash scripts/purity_gate.sh
bash scripts/framework_gate.sh
cargo test --locked -p sniffer_plugin --test host_bridge_tests
cargo test --locked -p sniffer_plugin --test bindings_integration_tests
cargo test --locked -p sniffer_plugin --test manifest_validation_tests
cargo test --locked -p sniffer_plugin --test event_bridge_tests
cargo test --locked -p sniffer_engine --test generic_app_integration_tests
```

If Android bridge code changed, also run the `cargo-ndk` checks from the `android-cross-platform` skill.

## 3. Security Pitfalls

- **Missing `caller_id` or unchecked permission:** Every privileged host call must attribute the caller and check manifest-declared + runtime-granted permissions.
- **Host-app leakage:** Never hardcode launcher-specific plugin names, package IDs, or IPC channels in `sniffer_plugin` or `framework/`.
- **Silent preamble omission:** Creating a `.js` file under `crates/sniffer_plugin/src/js/preamble/` without adding it to `preamble_files` in `crates/sniffer_plugin/build.rs` causes it to never load at runtime.
