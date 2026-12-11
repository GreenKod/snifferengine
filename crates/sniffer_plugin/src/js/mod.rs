pub mod bindings_app;
pub mod bindings_pkg;
pub mod bindings_ui;
pub mod bindings_vault;
pub mod engine;
pub mod events;
pub mod host_bridge;
pub mod permission_manager;
pub mod plugin;
pub mod preamble;

use crate::registry::{ApiMap, BroadcastQueue};
use crossbeam_channel::Sender;
use obfstr::obfstr;
use sniffer_core::types::Element;
use sniffer_core::vault::DataVault;
use std::sync::{Arc, Mutex, RwLock};

pub use plugin::{IPC_PREAMBLE, JsPlugin, JsPluginConfig, PluginMsg};

/// Registers one host function, reporting the bound name when creation or
/// registration fails.
///
/// Callers propagate the error so plugin init aborts with one actionable
/// message instead of panicking the worker thread inside QuickJS.
macro_rules! register_host_fn {
    ($ctx:expr, $globals:expr, $name:expr, $func:expr $(,)?) => {{
        let host_fn_name = $name.to_string();
        let host_fn = rquickjs::Function::new($ctx.clone(), $func)
            .map_err(|e| format!("host function '{host_fn_name}' could not be created: {e}"))?;
        $globals
            .set(host_fn_name.as_str(), host_fn)
            .map_err(|e| format!("host function '{host_fn_name}' could not be registered: {e}"))?;
    }};
}
pub(crate) use register_host_fn;

/// Configuration bundle passed to `register_host_api`.
pub struct HostApiConfig {
    pub plugin_id: String,
    pub is_master: bool,
    pub msg_tx: Sender<PluginMsg>,
    pub vault: Arc<DataVault>,
    pub ui_tree: Arc<Mutex<Option<Arc<Element>>>>,
    pub action_queue: Arc<Mutex<Vec<sniffer_core::types::Action>>>,
    pub api_map: ApiMap,
    pub broadcast_queue: BroadcastQueue,
    pub plugin_permissions: Vec<String>,
    pub granted_permissions: Arc<Mutex<Vec<String>>>,
    pub default_settings: serde_json::Value,
    pub cache_path: Option<std::path::PathBuf>,
    pub pkg_registry: Option<Arc<RwLock<sniffer_pkg::PackageRegistry>>>,
    pub has_active_timers: Arc<std::sync::atomic::AtomicBool>,
}

/// Inject all host-provided global functions into a QuickJS context.
///
/// # Errors
/// Returns a message naming the host function that could not be created or
/// registered, so the plugin worker can abort init cleanly.
pub fn register_host_api(ctx: &rquickjs::Ctx, cfg: HostApiConfig) -> Result<(), String> {
    let HostApiConfig {
        plugin_id,
        is_master,
        msg_tx,
        vault,
        ui_tree,
        action_queue,
        api_map,
        broadcast_queue,
        plugin_permissions,
        granted_permissions,
        default_settings,
        cache_path,
        pkg_registry,
        has_active_timers,
    } = cfg;

    let globals = ctx.globals();

    let hat = Arc::clone(&has_active_timers);
    register_host_fn!(
        ctx,
        &globals,
        obfstr!("host_set_active_timers"),
        move |active: bool| {
            hat.store(active, std::sync::atomic::Ordering::Relaxed);
        }
    );

    // host_get_default_settings
    let default_settings_json =
        serde_json::to_string(&default_settings).unwrap_or_else(|_| "{}".to_string());
    register_host_fn!(
        ctx,
        &globals,
        obfstr!("host_get_default_settings"),
        move || -> String { default_settings_json.clone() }
    );

    let devkit_enabled = cfg!(feature = "devkit");
    register_host_fn!(
        ctx,
        &globals,
        obfstr!("host_is_devkit_enabled"),
        move || -> bool { devkit_enabled }
    );

    // host_log, host_warn, host_error
    let p_id_log = plugin_id.clone();
    register_host_fn!(ctx, &globals, obfstr!("host_log"), move |msg: String| {
        crate::logger::info(&p_id_log, &msg);
    });

    let p_id_warn = plugin_id.clone();
    register_host_fn!(ctx, &globals, obfstr!("host_warn"), move |msg: String| {
        crate::logger::warn(&p_id_warn, &msg);
    });

    let p_id_err = plugin_id.clone();
    register_host_fn!(ctx, &globals, obfstr!("host_error"), move |msg: String| {
        crate::logger::error(&p_id_err, &msg);
    });

    // host_hash
    register_host_fn!(ctx, &globals, obfstr!("host_hash"), |s: String| -> String {
        sniffer_core::ui::widget::fnv1a(s.as_bytes()).to_string()
    });

    // host_screen_width
    register_host_fn!(ctx, &globals, obfstr!("host_screen_width"), || -> f32 {
        f32::from_bits(sniffer_core::types::SCREEN_WIDTH.load(std::sync::atomic::Ordering::Relaxed))
    });

    // host_screen_height
    register_host_fn!(ctx, &globals, obfstr!("host_screen_height"), || -> f32 {
        f32::from_bits(
            sniffer_core::types::SCREEN_HEIGHT.load(std::sync::atomic::Ordering::Relaxed),
        )
    });

    // host_get_local_time
    register_host_fn!(
        ctx,
        &globals,
        obfstr!("host_get_local_time"),
        || -> String {
            let now = chrono::Local::now();
            let json = serde_json::json!({
                "time": now.format("%H:%M:%S").to_string(),
                "date": now.format("%d.%m.%Y").to_string(),
                "hours": now.format("%H").to_string().parse::<u32>().unwrap_or(0),
                "minutes": now.format("%M").to_string().parse::<u32>().unwrap_or(0),
                "seconds": now.format("%S").to_string().parse::<u32>().unwrap_or(0),
                "timestamp": now.timestamp_millis()
            });
            json.to_string()
        }
    );

    // Register UI manipulate bindings
    bindings_ui::register_ui_bindings(
        ctx,
        &globals,
        ui_tree,
        &plugin_permissions,
        granted_permissions.clone(),
        cache_path,
    )?;

    // Register App & IPC bindings
    bindings_app::register_app_bindings(
        ctx,
        &globals,
        plugin_id.clone(),
        is_master,
        msg_tx,
        action_queue,
        api_map,
        broadcast_queue,
        &plugin_permissions,
        granted_permissions,
    )?;

    // Register Native Data Vault bindings
    bindings_vault::register_vault_bindings(ctx, &globals, plugin_id, vault)?;

    // Register Native Hybrid Package & Component bindings (sniffer_pkg)
    bindings_pkg::register_pkg_bindings(ctx, &globals, pkg_registry)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn test_config() -> HostApiConfig {
        let (msg_tx, _msg_rx) = crossbeam_channel::unbounded();
        HostApiConfig {
            plugin_id: "com.example.test".to_string(),
            is_master: false,
            msg_tx,
            vault: Arc::new(DataVault::new(None)),
            ui_tree: Arc::new(Mutex::new(None)),
            action_queue: Arc::new(Mutex::new(Vec::new())),
            api_map: ApiMap::default(),
            broadcast_queue: BroadcastQueue::default(),
            plugin_permissions: Vec::new(),
            granted_permissions: Arc::new(Mutex::new(Vec::new())),
            default_settings: serde_json::Value::Null,
            cache_path: None,
            pkg_registry: None,
            has_active_timers: Arc::new(AtomicBool::new(false)),
        }
    }

    #[test]
    fn registration_failure_returns_an_error_instead_of_panicking() {
        let runtime = rquickjs::Runtime::new().expect("runtime");
        let context = rquickjs::Context::full(&runtime).expect("context");

        context.with(|ctx| {
            // Freeze the global object so binding a new host function fails.
            ctx.eval::<(), _>(b"Object.freeze(globalThis);")
                .expect("freeze global object");

            let err = register_host_api(&ctx, test_config())
                .expect_err("registration must fail on a frozen global object");
            assert!(
                err.contains("host_set_active_timers"),
                "the error must name the failing binding: {err}"
            );
        });
    }
}
