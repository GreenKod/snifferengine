#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(not(target_os = "android"))]

//! Behavioral QuickJS tests for `framework/{style,dsl,channels,system}.js`.
//!
//! These modules are bundled into `framework/sniffer_ui.js` and loaded into
//! every plugin runtime. Previously they only had syntax/eval smoke checks;
//! these tests verify their actual return shapes, option normalizations,
//! channel fan-out / isolation, and host-function fallback behavior.

use rquickjs::{Context, Runtime};

const SNIFFER_UI_JS: &str = include_str!("../../../framework/sniffer_ui.js");

const FULL_HOST_STUBS: &str = r#"
    globalThis.__calls = [];
    globalThis.__vault = {};
    globalThis.__files = {};
    globalThis.__apps_json = '[{"name":"Calc","package_name":"com.example.calc"}]';

    globalThis.host_screen_width = function () { return 1000; };
    globalThis.host_screen_height = function () { return 500; };
    globalThis.host_log = function (msg) {
        globalThis.__calls.push({ fn: "host_log", msg: String(msg) });
    };
    globalThis.host_launch_app = function (pkg) {
        globalThis.__calls.push({ fn: "host_launch_app", pkg: pkg });
    };
    globalThis.host_request_default_launcher = function () {
        globalThis.__calls.push({ fn: "host_request_default_launcher" });
    };
    globalThis.host_focus_input = function (id) {
        globalThis.__calls.push({ fn: "host_focus_input", id: id });
    };
    globalThis.host_blur_input = function () {
        globalThis.__calls.push({ fn: "host_blur_input" });
    };
    globalThis.host_get_application_list = function () {
        return globalThis.__apps_json;
    };
    globalThis.host_set_ui_fast = function () {};

    globalThis.host_vault_get = function (k) {
        return Object.prototype.hasOwnProperty.call(globalThis.__vault, k)
            ? globalThis.__vault[k]
            : null;
    };
    globalThis.host_vault_set = function (k, v) {
        globalThis.__vault[k] = v;
        return true;
    };
    globalThis.host_vault_delete = function (k) {
        if (Object.prototype.hasOwnProperty.call(globalThis.__vault, k)) {
            delete globalThis.__vault[k];
            return true;
        }
        return false;
    };
    globalThis.host_vault_query_apps = function (paramsJson) {
        globalThis.__calls.push({ fn: "host_vault_query_apps", paramsJson: paramsJson });
        return JSON.stringify({
            apps: [{ name: "Calc", package_name: "com.example.calc" }],
            total_count: 1,
            page: 0,
            total_pages: 1,
        });
    };
    globalThis.host_vault_keys = function (prefix) {
        return JSON.stringify(
            Object.keys(globalThis.__vault).filter(function (k) {
                return k.indexOf(prefix) === 0;
            }).sort()
        );
    };
    globalThis.host_vault_save_file = function (name, b64) {
        globalThis.__files[name] = b64;
        return "vault://" + name;
    };
    globalThis.host_vault_read_file = function (name) {
        return Object.prototype.hasOwnProperty.call(globalThis.__files, name)
            ? globalThis.__files[name]
            : null;
    };
    globalThis.host_vault_delete_file = function (name) {
        if (Object.prototype.hasOwnProperty.call(globalThis.__files, name)) {
            delete globalThis.__files[name];
            return true;
        }
        return false;
    };
    globalThis.host_vault_list_files = function () {
        return JSON.stringify(Object.keys(globalThis.__files).sort());
    };
"#;

fn eval_with_stubs(script: &str) -> serde_json::Value {
    let runtime = Runtime::new().expect("create QuickJS runtime");
    let context = Context::full(&runtime).expect("create QuickJS context");

    let json: String = context.with(|ctx| {
        ctx.eval::<(), _>(FULL_HOST_STUBS.as_bytes())
            .expect("install host stubs");
        ctx.eval::<(), _>(SNIFFER_UI_JS.as_bytes())
            .expect("evaluate framework/sniffer_ui.js");
        let wrapped = format!("JSON.stringify((function () {{ {script} }})())");
        ctx.eval::<String, _>(wrapped.as_bytes())
            .expect("evaluate test script")
    });

    serde_json::from_str(&json).expect("parse JSON test result")
}

fn eval_without_host_fns(script: &str) -> serde_json::Value {
    let runtime = Runtime::new().expect("create QuickJS runtime");
    let context = Context::full(&runtime).expect("create QuickJS context");

    let json: String = context.with(|ctx| {
        ctx.eval::<(), _>(SNIFFER_UI_JS.as_bytes())
            .expect("evaluate framework/sniffer_ui.js without host fns");
        let wrapped = format!("JSON.stringify((function () {{ {script} }})())");
        ctx.eval::<String, _>(wrapped.as_bytes())
            .expect("evaluate fallback test script")
    });

    serde_json::from_str(&json).expect("parse JSON fallback result")
}

#[test]
fn style_color_dimension_and_viewport_helpers() {
    let res = eval_with_stubs(
        r##"
        return {
            hex3: hex("#f0a"),
            hex6: hex("#112233"),
            hex8: hex("#80112233"),
            hexNoHash: hex("00ff00"),
            hexAlias: hexToColor("#112233"),
            hexInvalid: hex("not-hex"),
            pxVal: px(24),
            pctVal: pct(50),
            padAll: pad(8),
            padXYVal: padXY(4, 12),
            padTRBLVal: padTRBL(1, 2, 3, 4),
            vwVal: vw(10),
            vhVal: vh(20),
            vminVal: vmin(10),
            vmaxVal: vmax(10),
            hasThemeTokens: (
                typeof Theme.colors.accent === "number" &&
                Theme.spacing.md === 16 &&
                Theme.radius.lg === 16
            ),
        };
        "##,
    );

    assert_eq!(res["hex3"], 0xFFFF_00AAu32);
    assert_eq!(res["hex6"], 0xFF11_2233u32);
    assert_eq!(res["hex8"], 0x8011_2233u32);
    assert_eq!(res["hexNoHash"], 0xFF00_FF00u32);
    assert_eq!(res["hexAlias"], 0xFF11_2233u32);
    assert_eq!(res["hexInvalid"], 0);
    assert_eq!(res["pxVal"], serde_json::json!({ "Pixels": 24 }));
    assert_eq!(res["pctVal"], serde_json::json!({ "Percent": 50 }));
    assert_eq!(
        res["padAll"],
        serde_json::json!({ "top": 8, "bottom": 8, "left": 8, "right": 8 })
    );
    assert_eq!(
        res["padXYVal"],
        serde_json::json!({ "top": 4, "bottom": 4, "left": 12, "right": 12 })
    );
    assert_eq!(
        res["padTRBLVal"],
        serde_json::json!({ "top": 1, "right": 2, "bottom": 3, "left": 4 })
    );
    assert_eq!(res["vwVal"], 100);
    assert_eq!(res["vhVal"], 100);
    assert_eq!(res["vminVal"], 50);
    assert_eq!(res["vmaxVal"], 100);
    assert_eq!(res["hasThemeTokens"], true);
}

#[test]
fn style_theme_system_integration_and_change_subscription() {
    let res = eval_with_stubs(
        r##"
        const initial = Theme.getSystemTheme();
        const initialDark = Theme.isDarkMode();

        Vault.set("system.theme", {
            is_dark: false,
            mode: "light",
            accent_color: "#0000FF",
            bg_color: "#FFFFFF",
            text_color: "#000000",
            card_bg: "#F1F5F9"
        });
        const updated = Theme.getSystemTheme();
        const updatedDark = Theme.isDarkMode();

        let received = null;
        Theme.onSystemThemeChange(function (t) { received = t; });
        globalThis.onBroadcast("vault.changed:system.theme", { mode: "dark", is_dark: true });

        return { initial, initialDark, updated, updatedDark, received };
        "##,
    );

    assert_eq!(res["initial"]["mode"], "dark");
    assert_eq!(res["initialDark"], true);
    assert_eq!(res["updated"]["mode"], "light");
    assert_eq!(res["updatedDark"], false);
    assert_eq!(res["received"]["mode"], "dark");
    assert_eq!(res["received"]["is_dark"], true);
}

#[test]
fn dsl_builders_cover_all_elements_and_overloads() {
    let res = eval_with_stubs(
        r#"
        const child = Label("lbl", 42, { text_size: 16 });
        const container = Container("root", { gap: 4 }, [child]);
        const input = TextInput("inp", "abc", { placeholder: "search", focused: true, style: { width: 100 } });
        const img = Image("img1", "vault://pic.png", { width: 32 });
        const chk = Checkbox("chk", 1, { width: 20 });
        const sld = Slider("sld", 0.5, 0, 1, {});
        const bar = ProgressBar("bar", 75, 100, {});
        const shared = SharedView("sh", "com.example.widget", "header", {}, [child]);

        const scrollPositional = ScrollView("sv1", { scroll_y: 12, style: { height: 200 } }, [child]);
        const scrollOpts = ScrollView({
            id: "sv2",
            scroll_x: 5,
            snap_x: 320,
            children: [child],
            dismiss_config: { direction: "Down", threshold_dp: 120 },
        });
        const scrollPreserved = ScrollView({
            id: "sv3",
            children: [],
            dismiss_config: { direction: "Down", threshold: 80, threshold_dp: 120 },
        });

        const piPositional = PageIndicator("pi1", { page_count: 4, orientation: "Vertical" });
        const piOpts = PageIndicator({ id: "pi2", page_count: 3 });

        const cardSingle = CardWidget({
            id: "c1",
            title: "Title",
            subtitle: "Sub",
            content: Label("body", "hello"),
        });
        const cardArray = CardWidget({
            id: "c2",
            content: [Label("a", "1"), Label("b", "2")],
        });

        return {
            container,
            child,
            input,
            img,
            chk,
            sld,
            bar,
            shared,
            scrollPositional,
            scrollOpts,
            scrollPreserved,
            piPositional,
            piOpts,
            cardSingle,
            cardArray,
        };
        "#,
    );

    assert_eq!(res["container"]["Container"]["id"], "root");
    assert_eq!(res["child"]["Label"]["text"], "42");
    assert_eq!(res["input"]["TextInput"]["placeholder"], "search");
    assert_eq!(res["input"]["TextInput"]["focused"], true);
    assert_eq!(res["img"]["Image"]["src"], "vault://pic.png");
    assert_eq!(res["chk"]["Checkbox"]["checked"], true);
    assert_eq!(res["sld"]["Slider"]["value"], 0.5);
    assert_eq!(res["bar"]["ProgressBar"]["max"], 100);
    assert_eq!(
        res["shared"]["SharedView"]["target_plugin"],
        "com.example.widget"
    );
    assert_eq!(res["shared"]["SharedView"]["slot_name"], "header");

    assert_eq!(res["scrollPositional"]["ScrollView"]["id"], "sv1");
    assert_eq!(res["scrollPositional"]["ScrollView"]["scroll_y"], 12);
    assert_eq!(res["scrollOpts"]["ScrollView"]["id"], "sv2");
    assert_eq!(res["scrollOpts"]["ScrollView"]["snap_x"], 320);
    assert_eq!(
        res["scrollOpts"]["ScrollView"]["dismiss_config"]["threshold"],
        120
    );
    assert_eq!(
        res["scrollPreserved"]["ScrollView"]["dismiss_config"]["threshold"],
        80
    );

    assert_eq!(res["piPositional"]["PageIndicator"]["page_count"], 4);
    assert_eq!(
        res["piPositional"]["PageIndicator"]["orientation"],
        "Vertical"
    );
    assert_eq!(res["piOpts"]["PageIndicator"]["id"], "pi2");
    assert_eq!(res["piOpts"]["PageIndicator"]["orientation"], "Horizontal");

    assert_eq!(
        res["cardSingle"]["Container"]["children"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        res["cardArray"]["Container"]["children"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn channels_fan_out_unsubscribe_and_exception_isolation() {
    let res = eval_with_stubs(
        r#"
        const log = [];
        subscribeChannel("news", function () {
            log.push("first-throws");
            throw new Error("boom");
        });
        subscribeChannel("news", function (data) {
            log.push({ second: data });
        });

        globalThis.onBroadcast("news", { headline: "ok" });
        globalThis.onBroadcast("other", { ignored: true });
        unsubscribeChannel("news");
        globalThis.onBroadcast("news", { headline: "after-unsub" });

        return log;
        "#,
    );

    assert_eq!(
        res,
        serde_json::json!(["first-throws", { "second": { "headline": "ok" } }])
    );
}

#[test]
fn system_helpers_and_vault_roundtrip() {
    let res = eval_with_stubs(
        r#"
        launchApp("com.example.calc");
        launchApp("");
        requestDefaultLauncher();
        focusInput("search-box");
        blurInput();

        const appsValid = getApplicationList();
        globalThis.__apps_json = "{bad-json";
        const appsInvalid = getApplicationList();

        const setOk = Vault.set("pref.lang", { code: "tr" });
        const getHit = Vault.get("pref.lang", null);
        const getMiss = Vault.get("pref.missing", "fallback");
        const keys = Vault.keys("pref.");
        const delHit = Vault.delete("pref.lang");
        const delMiss = Vault.delete("pref.lang");
        const query = Vault.queryApps({ search: "calc" });

        let subPayload = null;
        Vault.subscribe("pref.theme", function (d) { subPayload = d; });
        globalThis.onBroadcast("vault.changed:pref.theme", "dark");

        const saved = Vault.saveFile("note.txt", "aGVsbG8=");
        const readHit = Vault.readFile("note.txt");
        const readMiss = Vault.readFile("absent.txt");
        const files = Vault.listFiles();
        const url = Vault.getFileUrl("vault://note.txt");
        const urlBare = Vault.getFileUrl("note.txt");
        const delFileHit = Vault.deleteFile("note.txt");
        const delFileMiss = Vault.deleteFile("note.txt");

        return {
            calls: globalThis.__calls,
            appsValid,
            appsInvalid,
            setOk,
            getHit,
            getMiss,
            keys,
            delHit,
            delMiss,
            query,
            subPayload,
            saved,
            readHit,
            readMiss,
            files,
            url,
            urlBare,
            delFileHit,
            delFileMiss,
        };
        "#,
    );

    let calls = res["calls"].as_array().unwrap();
    assert_eq!(calls.len(), 5);
    assert_eq!(calls[0]["pkg"], "com.example.calc");
    assert_eq!(calls[1]["fn"], "host_request_default_launcher");
    assert_eq!(calls[2]["id"], "search-box");
    assert_eq!(calls[3]["fn"], "host_blur_input");
    assert_eq!(calls[4]["fn"], "host_vault_query_apps");

    assert_eq!(res["appsValid"].as_array().unwrap().len(), 1);
    assert_eq!(res["appsInvalid"], serde_json::json!([]));
    assert_eq!(res["setOk"], true);
    assert_eq!(res["getHit"], serde_json::json!({ "code": "tr" }));
    assert_eq!(res["getMiss"], "fallback");
    assert_eq!(res["keys"], serde_json::json!(["pref.lang"]));
    assert_eq!(res["delHit"], true);
    assert_eq!(res["delMiss"], false);
    assert_eq!(res["query"]["total_count"], 1);
    assert_eq!(res["subPayload"], "dark");
    assert_eq!(res["saved"], "vault://note.txt");
    assert_eq!(res["readHit"], "aGVsbG8=");
    assert!(res["readMiss"].is_null());
    assert_eq!(res["files"], serde_json::json!(["note.txt"]));
    assert_eq!(res["url"], "vault://note.txt");
    assert_eq!(res["urlBare"], "vault://note.txt");
    assert_eq!(res["delFileHit"], true);
    assert_eq!(res["delFileMiss"], false);
}

#[test]
fn system_and_vault_gracefully_fallback_when_host_fns_absent() {
    let res = eval_without_host_fns(
        r#"
        launchApp("com.example.noop");
        requestDefaultLauncher();
        focusInput("x");
        blurInput();
        return {
            apps: getApplicationList(),
            getDef: Vault.get("k", "d"),
            setRes: Vault.set("k", 1),
            delRes: Vault.delete("k"),
            query: Vault.queryApps({}),
            keys: Vault.keys(""),
            save: Vault.saveFile("a.bin", "AA=="),
            read: Vault.readFile("a.bin"),
            delFile: Vault.deleteFile("a.bin"),
            files: Vault.listFiles(),
        };
        "#,
    );

    assert_eq!(res["apps"], serde_json::json!([]));
    assert_eq!(res["getDef"], "d");
    assert_eq!(res["setRes"], false);
    assert_eq!(res["delRes"], false);
    assert_eq!(
        res["query"],
        serde_json::json!({ "apps": [], "total_count": 0, "page": 0, "total_pages": 1 })
    );
    assert_eq!(res["keys"], serde_json::json!([]));
    assert_eq!(res["save"], "");
    assert!(res["read"].is_null());
    assert_eq!(res["delFile"], false);
    assert_eq!(res["files"], serde_json::json!([]));
}
