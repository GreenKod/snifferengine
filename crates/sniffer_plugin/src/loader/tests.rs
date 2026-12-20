use crate::loader::{PluginLoader, PluginManifest};
use std::collections::HashMap;

#[test]
fn validate_manifest_accepts_basic_plugin_manifest() {
    let manifest = PluginManifest {
        id: "com.example.plugin".to_string(),
        name: "Example Plugin".to_string(),
        version: "1.0.0".to_string(),
        main: "main.js".to_string(),
        scripts: vec![],
        is_master: false,
        preload: vec![],
        permissions: vec![
            "android.permission.CAMERA".to_string(),
            "shared_view.provider".to_string(),
        ],
        default_settings: serde_json::Value::Null,
        checksums: HashMap::new(),
        max_memory_mb: Some(16),
    };

    let issues = PluginLoader::validate_manifest(&manifest);
    assert!(issues.is_empty());
}

#[test]
fn test_load_all_plugins_from_disk() {
    let mut registry = crate::PluginRegistry::default();
    let queue = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let plugins_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.plugins");
    let loader = PluginLoader::new(plugins_dir.to_str().unwrap_or(".plugins"));
    loader.register_all(&mut registry, &queue);
}

/// Framework sources in bundle order; the generated bundle is evaluated too.
const FRAMEWORK_SOURCES: &[&str] = &["core.js", "channels.js", "style.js", "dsl.js", "system.js"];
const FRAMEWORK_BUNDLE: &str = "sniffer_ui.js";

fn framework_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../framework")
        .join(name)
}

/// Evaluates one framework file in `ctx`, panicking with the QuickJS message
/// and stack if it throws. Panics happen outside `ctx.with` so no Rust panic
/// unwinds through the QuickJS C boundary.
fn eval_framework_source(ctx: &rquickjs::Context, name: &str) {
    let path = framework_path(name);
    let code = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));

    let error = ctx.with(|c| match c.eval::<rquickjs::Value, _>(code.as_bytes()) {
        Ok(_) => None,
        Err(e) => {
            let caught = c.catch();
            let exc = caught.as_exception();
            let msg = exc.as_ref().and_then(|x| x.message()).unwrap_or_default();
            let stack = exc.as_ref().and_then(|x| x.stack()).unwrap_or_default();
            Some(format!("{msg}\n{stack}\n{e}"))
        }
    });

    if let Some(error) = error {
        panic!("File {} failed: {error}", path.display());
    }
}

#[test]
fn test_eval_each_framework_file_in_a_fresh_quickjs_context() {
    let files = FRAMEWORK_SOURCES
        .iter()
        .copied()
        .chain(std::iter::once(FRAMEWORK_BUNDLE));

    for name in files {
        let rt = rquickjs::Runtime::new().expect("create QuickJS runtime");
        let ctx = rquickjs::Context::full(&rt).expect("create QuickJS context");
        eval_framework_source(&ctx, name);
    }
}

#[test]
fn test_eval_framework_sources_in_bundle_order() {
    let rt = rquickjs::Runtime::new().expect("create QuickJS runtime");
    let ctx = rquickjs::Context::full(&rt).expect("create QuickJS context");

    for &name in FRAMEWORK_SOURCES {
        eval_framework_source(&ctx, name);
    }
}

#[test]
fn validate_manifest_rejects_malicious_path_traversal() {
    let manifest = PluginManifest {
        id: "com.example.evil".to_string(),
        name: "Evil Plugin".to_string(),
        version: "1.0.0".to_string(),
        main: "../../etc/passwd.js".to_string(),
        scripts: vec!["../secret.js".to_string()],
        is_master: false,
        preload: vec!["../../outside.js".to_string()],
        permissions: vec!["plugin.permission.UI".to_string()],
        default_settings: serde_json::Value::Null,
        checksums: HashMap::new(),
        max_memory_mb: None,
    };

    let issues = PluginLoader::validate_manifest(&manifest);
    assert!(!issues.is_empty(), "Path traversal must be rejected");
    assert!(
        issues
            .iter()
            .any(|i| i.contains("traversal") || i.contains("invalid"))
    );
}

#[test]
fn validate_manifest_rejects_invalid_id_and_semver() {
    let manifest = PluginManifest {
        id: "invalid_id_no_dot".to_string(),
        name: "Bad ID Plugin".to_string(),
        version: "not_a_semver".to_string(),
        main: "main.js".to_string(),
        scripts: vec![],
        is_master: false,
        preload: vec![],
        permissions: vec!["plugin.permission.UI".to_string()],
        default_settings: serde_json::Value::Null,
        checksums: HashMap::new(),
        max_memory_mb: None,
    };

    let issues = PluginLoader::validate_manifest(&manifest);
    assert!(!issues.is_empty());
    assert!(issues.iter().any(|i| i.contains("id")));
    assert!(issues.iter().any(|i| i.contains("version")));
}

#[test]
fn validate_manifest_rejects_duplicate_and_bad_permissions() {
    let manifest = PluginManifest {
        id: "com.example.permtest".to_string(),
        name: "Perm Test".to_string(),
        version: "1.0.0".to_string(),
        main: "main.js".to_string(),
        scripts: vec![],
        is_master: false,
        preload: vec![],
        permissions: vec![
            "plugin.permission.UI".to_string(),
            "plugin.permission.UI".to_string(),
            "badperm".to_string(),
        ],
        default_settings: serde_json::Value::Null,
        checksums: HashMap::new(),
        max_memory_mb: None,
    };

    let issues = PluginLoader::validate_manifest(&manifest);
    assert!(!issues.is_empty());
    assert!(issues.iter().any(|i| i.contains("duplicate")));
    assert!(issues.iter().any(|i| i.contains("namespace")));
}

#[test]
fn validate_manifest_rejects_non_object_default_settings() {
    let manifest = PluginManifest {
        id: "com.example.settingstest".to_string(),
        name: "Settings Test".to_string(),
        version: "1.0.0".to_string(),
        main: "main.js".to_string(),
        scripts: vec![],
        is_master: false,
        preload: vec![],
        permissions: vec!["plugin.permission.UI".to_string()],
        default_settings: serde_json::json!([1, 2, 3]),
        checksums: HashMap::new(),
        max_memory_mb: None,
    };

    let issues = PluginLoader::validate_manifest(&manifest);
    assert!(!issues.is_empty());
    assert!(issues.iter().any(|i| i.contains("defaultSettings")));
}

#[test]
fn validate_manifest_checksums_and_memory_bounds() {
    let mut bad_checksums = HashMap::new();
    bad_checksums.insert("main.js".to_string(), "not_a_valid_hex_hash".to_string());

    let manifest = PluginManifest {
        id: "com.example.bounds".to_string(),
        name: "Bounds Test".to_string(),
        version: "1.0.0".to_string(),
        main: "main.js".to_string(),
        scripts: vec![],
        is_master: false,
        preload: vec![],
        permissions: vec!["plugin.permission.UI".to_string()],
        default_settings: serde_json::Value::Null,
        checksums: bad_checksums,
        max_memory_mb: Some(128), // exceeds 64 MiB ceiling
    };

    let issues = PluginLoader::validate_manifest(&manifest);
    assert!(!issues.is_empty());
    assert!(issues.iter().any(|i| i.contains("checksum hash format")));
    assert!(issues.iter().any(|i| i.contains("maxMemoryMb")));
}
