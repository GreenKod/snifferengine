#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Isolated integration test binary for `sniffer_plugin::js::host_bridge`.
//!
//! Kept in its own test binary because `HOST_BRIDGE` is a process-wide static.

use sniffer_core::types::AppInfo;
use sniffer_plugin::js::host_bridge::{
    HostPlatformBridge, get_application_list, launch_app, open_default_home_picker,
    request_permissions, set_host_bridge, wake,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct DefaultBridge;
impl HostPlatformBridge for DefaultBridge {}

struct RecordingBridge {
    launches: Arc<std::sync::Mutex<Vec<(String, String)>>>,
    picker_calls: Arc<AtomicUsize>,
    wake_calls: Arc<AtomicUsize>,
}

impl HostPlatformBridge for RecordingBridge {
    fn get_application_list(&self, _caller_id: &str) -> Result<Vec<AppInfo>, String> {
        Ok(vec![AppInfo {
            name: "Notes".to_string(),
            package_name: "com.example.notes".to_string(),
        }])
    }

    fn launch_app(&self, caller_id: &str, package_name: &str) -> Result<(), String> {
        self.launches
            .lock()
            .unwrap()
            .push((caller_id.to_string(), package_name.to_string()));
        Ok(())
    }

    fn open_default_home_picker(&self, _caller_id: &str) -> Result<(), String> {
        self.picker_calls.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn request_permissions(
        &self,
        _caller_id: &str,
        perms: &[String],
    ) -> Result<Vec<String>, String> {
        Ok(perms.to_vec())
    }

    fn wake(&self) {
        self.wake_calls.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn host_bridge_unset_defaults_and_custom_bridge_forwarding() {
    // 1. Before any bridge is installed, every function returns its default.
    assert!(get_application_list("caller").unwrap().is_empty());
    assert!(launch_app("caller", "com.example.app").is_ok());
    assert!(open_default_home_picker("caller").is_ok());
    assert!(
        request_permissions("caller", &["perm.A".to_string()])
            .unwrap()
            .is_empty()
    );
    wake();

    // 2. Trait default methods succeed when a minimal bridge is installed.
    set_host_bridge(Box::new(DefaultBridge));
    assert!(get_application_list("caller").unwrap().is_empty());
    assert!(launch_app("caller", "com.example.app").is_ok());
    assert!(open_default_home_picker("caller").is_ok());
    assert!(
        request_permissions("caller", &["perm.A".to_string()])
            .unwrap()
            .is_empty()
    );
    wake();

    // 3. Custom bridge receives forwarded calls and returns its payloads.
    let launches = Arc::new(std::sync::Mutex::new(Vec::new()));
    let picker_calls = Arc::new(AtomicUsize::new(0));
    let wake_calls = Arc::new(AtomicUsize::new(0));
    set_host_bridge(Box::new(RecordingBridge {
        launches: Arc::clone(&launches),
        picker_calls: Arc::clone(&picker_calls),
        wake_calls: Arc::clone(&wake_calls),
    }));

    let apps = get_application_list("c1").unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].package_name, "com.example.notes");

    launch_app("c1", "com.example.notes").unwrap();
    assert_eq!(
        *launches.lock().unwrap(),
        vec![("c1".to_string(), "com.example.notes".to_string())]
    );

    open_default_home_picker("c1").unwrap();
    assert_eq!(picker_calls.load(Ordering::SeqCst), 1);

    let granted = request_permissions("c1", &["perm.READ".to_string()]).unwrap();
    assert_eq!(granted, vec!["perm.READ".to_string()]);

    wake();
    assert_eq!(wake_calls.load(Ordering::SeqCst), 1);
}
