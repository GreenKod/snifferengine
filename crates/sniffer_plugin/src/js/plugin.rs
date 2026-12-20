use crate::UiPlugin;
use crate::dev_err;
use crate::js::HostApiConfig;
use crate::js::engine::{DeadlineGuard, PluginEngine, create_engine};
use crate::js::events::EventPayloadFormat;
use crate::js::register_host_api;
use crate::registry::{ApiMap, BroadcastQueue};
use crate::r#trait::WILDCARD_WIDGET_ID;
use crossbeam_channel::{Sender, unbounded};
use rquickjs::Value;
use sniffer_core::WidgetId;
use sniffer_core::types::Element;
use sniffer_core::ui::data_map::DataMap;
use sniffer_core::ui::event::UiEvent;
use sniffer_core::ui::style_map::StyleMap;
use std::sync::{Arc, Mutex};
use std::thread;

pub use super::preamble::IPC_PREAMBLE;

pub enum PluginMsg {
    Event(UiEvent),
    Tick,
    Broadcast {
        channel: String,
        payload: String,
    },
    ApiCall {
        name: String,
        payload: String,
        responder: Sender<Option<String>>,
    },
    Suspend,
    Resume,
    Unload,
}

/// JavaScript plugins resolve widget IDs at runtime inside `onEvent`, so they
/// subscribe to the wildcard rather than enumerating IDs up front.
const JS_PLUGIN_SUBSCRIPTIONS: [WidgetId; 1] = [WILDCARD_WIDGET_ID];

#[allow(dead_code)]
pub struct JsPlugin {
    pub(crate) msg_tx: Sender<PluginMsg>,
    pub(crate) ui_tree: Arc<Mutex<Option<Arc<Element>>>>,
    pub(crate) has_active_timers: Arc<std::sync::atomic::AtomicBool>,
}

#[allow(clippy::non_send_fields_in_send_ty)]
// SAFETY: QuickJS runs exclusively on the dedicated worker thread owned by
// `JsPlugin`; callers only hold a thread-safe `Sender` and `Arc`-wrapped
// `Mutex`/`AtomicBool` handles.
unsafe impl Send for JsPlugin {}
// SAFETY: All shared fields are `Sync` (`Mutex`, `AtomicBool`); `msg_tx` is only
// sent messages via `&self` after synchronization in `UiPlugin` (or `Sender`
// clone), never exposing the QuickJS runtime across threads.
unsafe impl Sync for JsPlugin {}

pub struct JsPluginConfig {
    pub script_content: String,
    pub plugin_id: String,
    pub is_master: bool,
    pub vault: Arc<sniffer_core::vault::DataVault>,
    pub action_queue: Arc<Mutex<Vec<sniffer_core::types::Action>>>,
    pub api_map: ApiMap,
    pub broadcast_queue: BroadcastQueue,
    pub permissions: Vec<String>,
    pub default_settings: serde_json::Value,
    pub cached_ui: Option<Element>,
    pub cache_path: Option<std::path::PathBuf>,
    pub pkg_registry: Option<Arc<std::sync::RwLock<sniffer_pkg::PackageRegistry>>>,
    pub max_memory_mb: Option<usize>,
}

impl JsPlugin {
    pub fn new(config: JsPluginConfig) -> Result<Self, String> {
        let (msg_tx, msg_rx) = unbounded::<PluginMsg>();
        let ui_tree = Arc::new(Mutex::new(config.cached_ui.map(Arc::new)));
        let ui_tree_worker = ui_tree.clone();
        let has_active_timers = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let has_active_timers_worker = Arc::clone(&has_active_timers);

        let initial_granted: Vec<String> = if config.is_master {
            config.permissions.clone()
        } else {
            config
                .permissions
                .iter()
                .filter(|p| crate::js::permission_manager::is_baseline_permission(p))
                .cloned()
                .collect()
        };

        let granted_permissions = Arc::new(Mutex::new(initial_granted));
        let permissions_clone = config.permissions.clone();

        let script_content = config.script_content;
        let plugin_id = config.plugin_id;
        let is_master = config.is_master;
        let vault = config.vault;
        let action_queue = config.action_queue;
        let api_map = config.api_map;
        let broadcast_queue = config.broadcast_queue;
        let default_settings = config.default_settings;
        let cache_path = config.cache_path;
        let pkg_registry = config.pkg_registry;
        let max_memory_mb = config.max_memory_mb;
        let msg_tx_worker = msg_tx.clone();

        thread::spawn(move || {
            let memory_limit_bytes = max_memory_mb.map(|mb| mb * 1024 * 1024);
            let engine = match create_engine(memory_limit_bytes) {
                Ok(res) => res,
                Err(e) => {
                    dev_err!("QuickJS worker engine error: {e}");
                    return;
                }
            };
            let PluginEngine {
                runtime,
                context,
                deadline_ms,
            } = engine;

            let init_res = context.with(|ctx| {
                register_host_api(
                    &ctx,
                    HostApiConfig {
                        plugin_id: plugin_id.clone(),
                        is_master,
                        msg_tx: msg_tx_worker,
                        vault,
                        ui_tree: ui_tree_worker,
                        action_queue,
                        api_map,
                        broadcast_queue,
                        plugin_permissions: permissions_clone,
                        granted_permissions,
                        default_settings,
                        cache_path: cache_path.clone(),
                        pkg_registry,
                        has_active_timers: has_active_timers_worker,
                    },
                )?;

                if let Err(e) = ctx.eval::<Value, _>(IPC_PREAMBLE.as_bytes()) {
                    if let Some(exc) = ctx.catch().as_exception() {
                        let msg = exc.message().unwrap_or_default();
                        let stack = exc.stack().unwrap_or_default();
                        return Err(format!("IPC_PREAMBLE error: {msg}\n{stack}"));
                    }
                    return Err(format!("IPC_PREAMBLE error: {e}"));
                }

                // Arm watchdog for initial script evaluation (2000 ms allowance)
                let _guard = DeadlineGuard::arm_with_timeout(&deadline_ms, 2000);
                if let Err(e) = ctx.eval::<Value, _>(script_content.as_bytes()) {
                    if let Some(exc) = ctx.catch().as_exception() {
                        let msg = exc.message().unwrap_or_default();
                        let stack = exc.stack().unwrap_or_default();
                        if msg.to_lowercase().contains("interrupted") {
                            crate::logger::error(
                                &plugin_id,
                                "Security Watchdog: script evaluation exceeded 2000ms deadline and was interrupted.",
                            );
                        } else {
                            crate::logger::error(
                                &plugin_id,
                                &format!("Script eval error: {msg} | {stack}"),
                            );
                        }
                        if let Some(ref dir) = cache_path {
                            let _ = std::fs::write(
                                dir.join(format!("{plugin_id}.js")),
                                &script_content,
                            );
                        }
                        return Err(format!("Script eval error in plugin: {msg}\n{stack}"));
                    }
                    crate::logger::error(&plugin_id, &format!("Script eval error: {e}"));
                    return Err(format!("Script eval error in plugin: {e}"));
                }

                Ok::<(), String>(())
            });

            if let Err(e) = init_res {
                dev_err!("QuickJS init worker error: {e}");
                return;
            }

            // Cache _onTimerTick function reference to avoid string hash table lookup on every tick.
            let timer_tick_fn: Option<rquickjs::Persistent<rquickjs::Function<'static>>> = context
                .with(|ctx| {
                    ctx.globals()
                        .get::<_, rquickjs::Function>("_onTimerTick")
                        .ok()
                        .map(|f| rquickjs::Persistent::save(&ctx, f))
                });

            // Cache the `onEvent` handler as well: resolving it by name in the global
            // object costs a hash-table lookup for every UI event. If it is not defined
            // at init time we retry lazily, so plugins that install it later still work.
            let mut on_event_fn: Option<rquickjs::Persistent<rquickjs::Function<'static>>> =
                context.with(|ctx| {
                    ctx.globals()
                        .get::<_, rquickjs::Function>("onEvent")
                        .ok()
                        .map(|f| rquickjs::Persistent::save(&ctx, f))
                });

            // Pick the event payload format once: object-aware handlers (the framework
            // dispatcher, or plugins that opt in) skip the JSON string round-trip.
            let mut payload_format =
                context.with(|ctx| crate::js::events::detect_payload_format(&ctx));

            let mut gc_count = 0u32;
            let mut is_suspended = false;
            while let Ok(msg) = msg_rx.recv() {
                match msg {
                    PluginMsg::Event(event) => {
                        if on_event_fn.is_none() {
                            on_event_fn = context.with(|ctx| {
                                ctx.globals()
                                    .get::<_, rquickjs::Function>("onEvent")
                                    .ok()
                                    .map(|f| rquickjs::Persistent::save(&ctx, f))
                            });
                            if on_event_fn.is_some() {
                                // The handler was installed after script evaluation, so
                                // re-resolve the bridge format for the late binding.
                                payload_format = context
                                    .with(|ctx| crate::js::events::detect_payload_format(&ctx));
                            }
                        }
                        if let Some(ref on_event_fn) = on_event_fn {
                            let _guard = DeadlineGuard::arm(&deadline_ms);
                            crate::js::events::log_dispatch(&event, &plugin_id);
                            context.with(|ctx| {
                                if let Ok(handler) = on_event_fn.clone().restore(&ctx) {
                                    let res: Result<rquickjs::Value, _> = match payload_format {
                                        EventPayloadFormat::Object => {
                                            match crate::js::events::build_ui_event_object(
                                                &ctx, &event,
                                            ) {
                                                Ok(payload) => handler.call((payload,)),
                                                Err(err) => {
                                                    // Object construction should not fail;
                                                    // degrade to the legacy contract
                                                    // instead of dropping the event.
                                                    dev_err!(
                                                        "Fast event bridge unavailable, falling back to JSON: {err}"
                                                    );
                                                    let payload = crate::js::events::serialize_ui_event_to_json(&event);
                                                    handler.call((payload,))
                                                }
                                            }
                                        }
                                        EventPayloadFormat::JsonString => {
                                            let payload =
                                                crate::js::events::serialize_ui_event_to_json(
                                                    &event,
                                                );
                                            handler.call((payload,))
                                        }
                                    };
                                    if let Err(e) = res {
                                        let caught = ctx.catch();
                                        let exc = caught.as_exception();
                                        let msg =
                                            exc.as_ref().and_then(|x| x.message()).unwrap_or_default();
                                        let stack =
                                            exc.as_ref().and_then(|x| x.stack()).unwrap_or_default();
                                        if msg.to_lowercase().contains("interrupted") {
                                            crate::logger::error(
                                                &plugin_id,
                                                "Security Watchdog: onEvent exceeded 500ms deadline and was interrupted.",
                                            );
                                        } else {
                                            let err_msg = if !msg.is_empty() {
                                                format!("{msg}\n{stack}")
                                            } else {
                                                e.to_string()
                                            };
                                            crate::logger::error(
                                                &plugin_id,
                                                &format!("onEvent error: {err_msg}"),
                                            );
                                        }
                                    }
                                }
                            });
                        }
                    }
                    PluginMsg::Tick => {
                        if !is_suspended {
                            gc_count += 1;
                            if gc_count >= 300 {
                                gc_count = 0;
                                runtime.run_gc();
                            }
                            if let Some(ref timer_fn) = timer_tick_fn {
                                let _guard = DeadlineGuard::arm(&deadline_ms);
                                context.with(|ctx| {
                                    if let Ok(handler) = timer_fn.clone().restore(&ctx) {
                                        if let Err(e) = handler.call::<_, ()>(()) {
                                            let caught = ctx.catch();
                                            let exc = caught.as_exception();
                                            let msg = exc.as_ref().and_then(|x| x.message()).unwrap_or_default();
                                            if msg.to_lowercase().contains("interrupted") {
                                                crate::logger::error(
                                                    &plugin_id,
                                                    "Security Watchdog: _onTimerTick exceeded 500ms deadline and was interrupted.",
                                                );
                                            } else if !msg.is_empty() {
                                                crate::logger::error(&plugin_id, &format!("_onTimerTick error: {msg}"));
                                            } else {
                                                crate::logger::error(&plugin_id, &format!("_onTimerTick error: {e}"));
                                            }
                                        }
                                    }
                                });
                            }
                        }
                    }
                    PluginMsg::Broadcast { channel, payload } => {
                        let _guard = DeadlineGuard::arm(&deadline_ms);
                        context.with(|ctx| {
                            if let Ok(handler) = ctx
                                .globals()
                                .get::<_, rquickjs::Function>("_dispatchBroadcast")
                                && let Err(e) = handler.call::<_, ()>((channel, payload))
                            {
                                let caught = ctx.catch();
                                let exc = caught.as_exception();
                                let msg = exc.as_ref().and_then(|x| x.message()).unwrap_or_default();
                                if msg.to_lowercase().contains("interrupted") {
                                    crate::logger::error(
                                        &plugin_id,
                                        "Security Watchdog: _dispatchBroadcast exceeded 500ms deadline and was interrupted.",
                                    );
                                } else if !msg.is_empty() {
                                    crate::logger::error(&plugin_id, &format!("_dispatchBroadcast error: {msg}"));
                                } else {
                                    crate::logger::error(&plugin_id, &format!("_dispatchBroadcast error: {e}"));
                                }
                            }
                        });
                    }
                    PluginMsg::ApiCall {
                        name,
                        payload,
                        responder,
                    } => {
                        let mut result: Option<String> = None;
                        let _guard = DeadlineGuard::arm(&deadline_ms);
                        context.with(|ctx| {
                            if let Ok(handler) = ctx
                                .globals()
                                .get::<_, rquickjs::Function>(obfstr::obfstr!("_handleApiCall"))
                            {
                                match handler.call::<_, rquickjs::Value>((name, payload)) {
                                    Ok(ret) if ret.is_string() => {
                                        result = ret.as_string().and_then(|s| s.to_string().ok());
                                    }
                                    Ok(_) => {}
                                    Err(e) => {
                                        let caught = ctx.catch();
                                        let exc = caught.as_exception();
                                        let msg = exc.as_ref().and_then(|x| x.message()).unwrap_or_default();
                                        if msg.to_lowercase().contains("interrupted") {
                                            crate::logger::error(
                                                &plugin_id,
                                                "Security Watchdog: _handleApiCall exceeded 500ms deadline and was interrupted.",
                                            );
                                        } else if !msg.is_empty() {
                                            crate::logger::error(&plugin_id, &format!("_handleApiCall error: {msg}"));
                                        } else {
                                            crate::logger::error(&plugin_id, &format!("_handleApiCall error: {e}"));
                                        }
                                    }
                                }
                            }
                        });
                        let _ = responder.send(result);
                    }
                    PluginMsg::Suspend => {
                        is_suspended = true;
                        runtime.run_gc();
                    }
                    PluginMsg::Resume => {
                        is_suspended = false;
                    }
                    PluginMsg::Unload => {
                        crate::logger::flush();
                        // Persist any debounced cache write right away so shutdown
                        // cannot lose the final UI state to the debounce timer.
                        if let Some(ref path) = cache_path {
                            crate::js::bindings_ui::flush_cache_write_now(path);
                        }
                        runtime.run_gc();
                        break;
                    }
                }
            }
        });

        Ok(Self {
            msg_tx,
            ui_tree,
            has_active_timers,
        })
    }

    /// Returns `true` if this plugin currently has active registered timers.
    #[must_use]
    pub fn has_active_timers(&self) -> bool {
        self.has_active_timers
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Sets whether this plugin currently has active registered timers.
    pub fn set_has_active_timers(&self, active: bool) {
        self.has_active_timers
            .store(active, std::sync::atomic::Ordering::Relaxed);
    }
}

impl UiPlugin for JsPlugin {
    fn subscriptions(&self) -> &[WidgetId] {
        &JS_PLUGIN_SUBSCRIPTIONS
    }

    fn build_ui(&self) -> Option<Arc<Element>> {
        if let Ok(lock) = self.ui_tree.lock() {
            // Share the published tree: the platform owns the handle, and the
            // plugin swaps the `Arc` (never mutates it) on the next `set_ui`.
            return lock.as_ref().cloned();
        }
        None
    }

    fn on_event(
        &self,
        event: &UiEvent,
        _styles: &StyleMap,
        _data: &DataMap,
        _actions: &Arc<Mutex<Vec<sniffer_core::types::Action>>>,
    ) {
        let _ = self.msg_tx.send(PluginMsg::Event(event.clone()));
    }

    fn on_tick(&self) {
        if self
            .has_active_timers
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            let _ = self.msg_tx.send(PluginMsg::Tick);
        }
    }

    fn has_active_timers(&self) -> bool {
        self.has_active_timers
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    fn on_broadcast(&self, channel: &str, payload_json: &str) {
        let _ = self.msg_tx.send(PluginMsg::Broadcast {
            channel: channel.to_string(),
            payload: payload_json.to_string(),
        });
    }

    fn on_suspend(&self) {
        let _ = self.msg_tx.send(PluginMsg::Suspend);
    }

    fn on_resume(&self) {
        let _ = self.msg_tx.send(PluginMsg::Resume);
    }

    fn on_unload(&self) {
        let _ = self.msg_tx.send(PluginMsg::Unload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_js_plugin_has_active_timers_flag() {
        let (tx, rx) = unbounded();
        let plugin = JsPlugin {
            msg_tx: tx,
            ui_tree: Arc::new(Mutex::new(None)),
            has_active_timers: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };

        // Default state is false -> on_tick should NOT send any message
        assert!(!plugin.has_active_timers());
        assert!(!UiPlugin::has_active_timers(&plugin));
        plugin.on_tick();
        assert!(rx.try_recv().is_err());

        // When updated to true -> on_tick sends PluginMsg::Tick
        plugin.set_has_active_timers(true);
        assert!(plugin.has_active_timers());
        assert!(UiPlugin::has_active_timers(&plugin));
        plugin.on_tick();
        assert!(matches!(rx.try_recv(), Ok(PluginMsg::Tick)));

        // When updated back to false -> on_tick does not send
        plugin.set_has_active_timers(false);
        assert!(!plugin.has_active_timers());
        assert!(!UiPlugin::has_active_timers(&plugin));
        plugin.on_tick();
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn js_plugin_subscribes_to_every_widget_event_via_wildcard() {
        let (tx, _rx) = unbounded();
        let plugin = JsPlugin {
            msg_tx: tx,
            ui_tree: Arc::new(Mutex::new(None)),
            has_active_timers: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };

        assert_eq!(
            UiPlugin::subscriptions(&plugin),
            &[WILDCARD_WIDGET_ID],
            "JS onEvent performs its own routing, so it must receive all scoped events"
        );
    }

    #[test]
    fn build_ui_shares_cached_root_arc_without_deep_cloning() {
        let (tx, _rx) = unbounded();
        let published = Arc::new(Element::Container {
            id: Some("root".to_string()),
            style: sniffer_core::style::Style::default(),
            children: vec![Element::Label {
                id: Some("greeting".to_string()),
                text: "hello".to_string(),
                style: sniffer_core::style::Style::default(),
            }],
        });
        let plugin = JsPlugin {
            msg_tx: tx,
            ui_tree: Arc::new(Mutex::new(Some(Arc::clone(&published)))),
            has_active_timers: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };

        let first = UiPlugin::build_ui(&plugin).expect("cached root must be returned");
        let second = UiPlugin::build_ui(&plugin).expect("cached root must stay shared");

        assert!(
            Arc::ptr_eq(&published, &first),
            "build_ui must return a shared Arc handle, not a deep clone"
        );
        assert!(
            Arc::ptr_eq(&first, &second),
            "repeated build_ui calls without state changes must share the same Arc"
        );
    }
}
