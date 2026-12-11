#![allow(clippy::unwrap_used, clippy::expect_used)]
//! End-to-end C ABI v1 dynamic service load (ADR 001 / ADR 002).
//!
//! The test is skipped when the `pkg_perfmon` cdylib has not been built. To
//! exercise it locally:
//!
//! ```bash
//! cargo build -p pkg_perfmon
//! cargo test -p sniffer_pkg --features dynamic --test dynamic_load
//! ```
//!
//! `SNIFFER_TEST_PKG_SO` can point at a specific shared library instead.

#![cfg(feature = "dynamic")]

use sniffer_core::vault::DataVault;
use sniffer_pkg::{PackageDiscovery, PackageRegistry};
use std::path::PathBuf;
use std::sync::Arc;

fn find_pkg_perfmon_dylib() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("SNIFFER_TEST_PKG_SO") {
        let path = PathBuf::from(path);
        return path.is_file().then_some(path);
    }

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace = manifest_dir.parent()?.parent()?;
    let file_name = if cfg!(target_os = "windows") {
        format!("pkg_perfmon.{}", std::env::consts::DLL_EXTENSION)
    } else {
        format!("libpkg_perfmon.{}", std::env::consts::DLL_EXTENSION)
    };

    [
        workspace.join("target/debug").join(&file_name),
        workspace.join("target/release").join(&file_name),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

#[test]
fn loads_perfmon_service_through_discovery() {
    let Some(dylib) = find_pkg_perfmon_dylib() else {
        eprintln!("skipping: pkg_perfmon cdylib not built; run `cargo build -p pkg_perfmon` first");
        return;
    };

    let root = std::env::temp_dir().join(format!("sniffer_dyn_pkg_{}", std::process::id()));
    let pkg_dir = root.join("perf_monitor");
    std::fs::create_dir_all(&pkg_dir).expect("create temp package dir");
    let lib_name = dylib.file_name().expect("dylib file name");
    std::fs::copy(&dylib, pkg_dir.join(lib_name)).expect("copy dylib");

    std::fs::write(
        pkg_dir.join("PackageManifest.toml"),
        r#"[package]
id = "com.sniffer.perf"
name = "System Performance Monitor"
version = "0.1.0"
kind = "service"

[entry]
symbol = "sniffer_package_v1_create"
library_name = "pkg_perfmon"
"#,
    )
    .expect("write manifest");

    let vault = Arc::new(DataVault::new(None));
    let mut registry = PackageRegistry::new(vault);

    let loaded = PackageDiscovery::load_all_from_dir(&root, &mut registry)
        .expect("dynamic service must load through the C ABI");
    assert_eq!(loaded, 1, "exactly one service manifest should load");
    assert_eq!(registry.service_count(), 1);

    let reply = registry
        .query_service("com.sniffer.perf", "getAllMetrics", "{}")
        .expect("getAllMetrics must succeed");
    assert!(reply.contains("\"ok\":true"), "unexpected reply: {reply}");

    registry.unload_all();
    let _ = std::fs::remove_dir_all(&root);
}
