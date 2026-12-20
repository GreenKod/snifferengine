#![allow(clippy::unwrap_used, clippy::expect_used)]

//! File storage and KV persistence tests for `sniffer_core::vault::DataVault`.

use sniffer_core::vault::DataVault;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("{prefix}_{}_{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn vault_file_crud_and_path_traversal_sanitization() {
    let dir = TempDir::new("sniffer_vault_files");
    let vault = DataVault::new(Some(dir.0.clone()));

    // Initially empty.
    assert!(vault.list_files("p1").is_empty());
    assert!(vault.read_file("missing.bin", "p1").is_none());
    assert_eq!(vault.delete_file("missing.bin", "p1"), Ok(false));

    // Path traversal components are stripped to just the file name.
    let uri = vault
        .save_file("../../escape/asset.bin", b"payload-123", "p1")
        .expect("save file");
    assert_eq!(uri, "vault://asset.bin");

    // Empty / directory-only paths are rejected.
    assert!(vault.save_file("/", b"x", "p1").is_err());
    assert!(vault.delete_file("/", "p1").is_err());

    // Read, list, resolve URI, and isolation across plugin IDs.
    assert_eq!(
        vault.read_file("asset.bin", "p1").as_deref(),
        Some(b"payload-123".as_slice())
    );
    assert!(vault.read_file("asset.bin", "p2").is_none());
    assert_eq!(vault.list_files("p1"), vec!["asset.bin".to_string()]);
    assert!(vault.list_files("p2").is_empty());

    let resolved = vault
        .resolve_vault_file_path("vault://asset.bin", "p1")
        .expect("resolve existing vault file");
    assert!(resolved.ends_with("asset.bin"));
    assert!(
        vault
            .resolve_vault_file_path("vault://nope.bin", "p1")
            .is_none()
    );
    assert!(
        vault
            .resolve_vault_file_path("http://asset.bin", "p1")
            .is_none()
    );

    // Delete removes file and subsequent delete returns Ok(false).
    assert_eq!(vault.delete_file("asset.bin", "p1"), Ok(true));
    assert_eq!(vault.delete_file("asset.bin", "p1"), Ok(false));
    assert!(vault.list_files("p1").is_empty());
}

#[test]
fn vault_file_operations_without_cache_dir_fail_cleanly() {
    let vault = DataVault::new(None);
    assert!(vault.save_file("a.bin", b"1", "p1").is_err());
    assert!(vault.read_file("a.bin", "p1").is_none());
    assert!(vault.delete_file("a.bin", "p1").is_err());
    assert!(vault.list_files("p1").is_empty());
    assert!(
        vault
            .resolve_vault_file_path("vault://a.bin", "p1")
            .is_none()
    );
}

#[test]
fn vault_kv_persistence_roundtrips_across_instances() {
    let dir = TempDir::new("sniffer_vault_persist");

    {
        let vault = DataVault::new(Some(dir.0.clone()));
        vault.set("theme", "\"dark\"", "p1").expect("set theme");
        vault.set("count", "42", "p1").expect("set count");
    }

    let reloaded = DataVault::new(Some(dir.0.clone()));
    assert_eq!(reloaded.get("theme", "p1").as_deref(), Some("\"dark\""));
    assert_eq!(reloaded.get("count", "p1").as_deref(), Some("42"));
    assert!(reloaded.get("theme", "other").is_none());
}
