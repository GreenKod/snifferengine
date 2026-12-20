#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(not(target_os = "android"))]

//! QuickJS integration tests for `bindings_vault` and `bindings_app::ipc`.

use crossbeam_channel::unbounded;
use rquickjs::{Context, Runtime};
use sniffer_core::types::AppInfo;
use sniffer_core::vault::DataVault;
use sniffer_plugin::js::PluginMsg;
use sniffer_plugin::js::bindings_app::ipc::register_ipc_bindings;
use sniffer_plugin::js::bindings_vault::register_vault_bindings;
use sniffer_plugin::registry::{ApiMap, BroadcastQueue};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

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
fn vault_bindings_cover_kv_apps_query_and_base64_file_io() {
    let dir = TempDir::new("sniffer_vault_bindings");
    let vault = Arc::new(DataVault::new(Some(dir.0.clone())));
    let apps = vec![AppInfo {
        name: "Calculator".to_string(),
        package_name: "com.example.calc".to_string(),
    }];
    vault
        .set(
            "system.apps",
            &serde_json::to_string(&apps).expect("serialize apps"),
            "system",
        )
        .expect("seed apps");

    let runtime = Runtime::new().expect("create runtime");
    let context = Context::full(&runtime).expect("create context");

    let json: String = context.with(|ctx| {
        let globals = ctx.globals();
        register_vault_bindings(&ctx, &globals, "test.plugin".to_string(), Arc::clone(&vault))
            .expect("register vault bindings");

        ctx.eval::<String, _>(
            br#"JSON.stringify((function () {
                const setOk = host_vault_set("k1", '"hello"');
                const getHit = host_vault_get("k1");
                const keysAll = JSON.parse(host_vault_keys(""));
                const keysPrefix = JSON.parse(host_vault_keys("plugin.test.plugin."));
                const delHit = host_vault_delete("k1");
                const delMiss = host_vault_delete("k1");

                const queryHit = JSON.parse(host_vault_query_apps(JSON.stringify({ search: "calc" })));
                const queryBad = JSON.parse(host_vault_query_apps("{not-json"));

                // "hello" in base64 is "aGVsbG8="
                const rawUri = host_vault_save_file("raw.txt", "aGVsbG8=");
                const dataUri = host_vault_save_file("uri.txt", "data:text/plain;base64,aGVsbG8=");
                const badUri = host_vault_save_file("bad.txt", "%%%invalid%%%");
                const readBack = host_vault_read_file("raw.txt");
                const readUri = host_vault_read_file("uri.txt");
                const readMiss = host_vault_read_file("missing.txt");
                const files = JSON.parse(host_vault_list_files()).sort();
                const delFile = host_vault_delete_file("raw.txt");
                const delFileMiss = host_vault_delete_file("raw.txt");

                return {
                    setOk,
                    getHit,
                    keysAll,
                    keysPrefix,
                    delHit,
                    delMiss,
                    queryHit,
                    queryBad,
                    rawUri,
                    dataUri,
                    badUri,
                    readBack,
                    readUri,
                    readMiss,
                    files,
                    delFile,
                    delFileMiss,
                };
            })())"#,
        )
        .expect("eval vault script")
    });

    let v: serde_json::Value = serde_json::from_str(&json).expect("parse json");
    assert_eq!(v["setOk"], true);
    assert_eq!(v["getHit"], "\"hello\"");
    assert!(
        v["keysAll"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k == "plugin.test.plugin.k1")
    );
    assert_eq!(
        v["keysPrefix"],
        serde_json::json!(["plugin.test.plugin.k1"])
    );
    assert_eq!(v["delHit"], true);
    assert_eq!(v["delMiss"], false);
    assert_eq!(v["queryHit"]["total_count"], 1);
    assert_eq!(v["queryBad"]["total_count"], 1);
    assert_eq!(v["rawUri"], "vault://raw.txt");
    assert_eq!(v["dataUri"], "vault://uri.txt");
    assert_eq!(v["badUri"], "");
    assert_eq!(v["readBack"], "aGVsbG8=");
    assert_eq!(v["readUri"], "aGVsbG8=");
    assert!(v["readMiss"].is_null());
    assert_eq!(v["files"], serde_json::json!(["raw.txt", "uri.txt"]));
    assert_eq!(v["delFile"], true);
    assert_eq!(v["delFileMiss"], false);
}

#[test]
fn ipc_bindings_enforce_permission_register_call_and_broadcast() {
    let api_map: ApiMap = Arc::new(Mutex::new(std::collections::HashMap::new()));
    let broadcast_queue: BroadcastQueue = Arc::new(Mutex::new(Vec::new()));

    // 1. Without IPC permission, host_register_api is a no-op.
    let (tx_denied, _rx_denied) = unbounded::<PluginMsg>();
    let runtime_denied = Runtime::new().expect("create runtime");
    let context_denied = Context::full(&runtime_denied).expect("create context");
    context_denied.with(|ctx| {
        let globals = ctx.globals();
        register_ipc_bindings(
            &ctx,
            &globals,
            "denied.plugin".to_string(),
            tx_denied,
            Arc::clone(&api_map),
            Arc::clone(&broadcast_queue),
            &[],
            Arc::new(Mutex::new(Vec::new())),
        )
        .expect("register ipc bindings");
        ctx.eval::<(), _>(br#"host_register_api("math.add");"#)
            .expect("call denied host_register_api");
    });
    assert!(api_map.lock().unwrap().is_empty());

    // 2. With IPC permission, register, overwrite, call, unknown call, and broadcast all work.
    let (tx, rx) = unbounded::<PluginMsg>();
    let runtime = Runtime::new().expect("create runtime");
    let context = Context::full(&runtime).expect("create context");
    let perms = vec!["plugin.permission.IPC".to_string()];
    let granted = Arc::new(Mutex::new(perms.clone()));

    context.with(|ctx| {
        let globals = ctx.globals();
        register_ipc_bindings(
            &ctx,
            &globals,
            "owner.plugin".to_string(),
            tx,
            Arc::clone(&api_map),
            Arc::clone(&broadcast_queue),
            &perms,
            granted,
        )
        .expect("register ipc bindings");
        ctx.eval::<(), _>(
            br#"
            host_register_api("math.add");
            host_register_api("math.add");
            host_broadcast("news.feed", '{"ok":true}');
            "#,
        )
        .expect("register api and broadcast");
    });

    assert_eq!(api_map.lock().unwrap().len(), 1);
    assert_eq!(
        *broadcast_queue.lock().unwrap(),
        vec![("news.feed".to_string(), "{\"ok\":true}".to_string())]
    );

    // Invoke the registered API callback on a background thread and respond via rx.
    let api_map_worker = Arc::clone(&api_map);
    let handle = std::thread::spawn(move || {
        let cb = api_map_worker
            .lock()
            .unwrap()
            .get("math.add")
            .unwrap()
            .callback
            .clone();
        cb("{\"a\":2,\"b\":3}".to_string())
    });

    match rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .expect("receive PluginMsg::ApiCall")
    {
        PluginMsg::ApiCall {
            name,
            payload,
            responder,
        } => {
            assert_eq!(name, "math.add");
            assert_eq!(payload, "{\"a\":2,\"b\":3}");
            responder.send(Some("5".to_string())).expect("send reply");
        }
        _ => panic!("unexpected PluginMsg variant"),
    }
    assert_eq!(handle.join().unwrap().as_deref(), Some("5"));

    // Unknown API returns undefined/null via host_call_api.
    let unknown_is_empty: bool = context.with(|ctx| {
        ctx.eval::<bool, _>(br#"host_call_api("unknown.api", "{}") == null"#)
            .expect("call unknown api")
    });
    assert!(unknown_is_empty);

    // Known API invocation through host_call_api returns the responder payload.
    let responder_handle = std::thread::spawn(move || {
        if let Ok(PluginMsg::ApiCall {
            name, responder, ..
        }) = rx.recv_timeout(std::time::Duration::from_secs(2))
        {
            assert_eq!(name, "math.add");
            let _ = responder.send(Some("42".to_string()));
        }
    });
    let known_result: String = context.with(|ctx| {
        ctx.eval::<String, _>(br#"host_call_api("math.add", '{"a":20,"b":22}')"#)
            .expect("call known api")
    });
    responder_handle.join().unwrap();
    assert_eq!(known_result, "42");
}
