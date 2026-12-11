#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(not(target_os = "android"))]

//! Regression tests for the `SnifferUI` shallow state contract.
//!
//! `setState` compares top-level values only: replacing an object/array
//! re-renders, mutating one in place does not, and `forceUpdate(true)` is the
//! documented escape hatch. These tests pin the contract down in QuickJS.

use rquickjs::{Context, Runtime};

const CORE_JS: &str = include_str!("../../../framework/core.js");

const STUB_HOST: &str = r"
    globalThis.__render_count = 0;
    globalThis.host_set_ui_fast = function (_ui) {
        globalThis.__render_count += 1;
    };
";

fn render_count(script: &str) -> i32 {
    let runtime = Runtime::new().expect("create QuickJS runtime");
    let context = Context::full(&runtime).expect("create QuickJS context");

    context.with(|ctx| {
        ctx.eval::<(), _>(STUB_HOST.as_bytes())
            .expect("install host stub");
        ctx.eval::<(), _>(CORE_JS.as_bytes())
            .expect("evaluate framework/core.js");
        ctx.eval::<(), _>(script.as_bytes())
            .expect("evaluate test script");
        ctx.eval::<i32, _>(b"globalThis.__render_count")
            .expect("read render count")
    })
}

const START: &str = r#"
    SnifferUI.start(function (state) {
        return { Container: { id: "root", style: {}, children: [] } };
    }, STATE);
"#;

fn start_with(state: &str) -> String {
    START.replace("STATE", state)
}

#[test]
fn primitive_change_rerenders() {
    let script = format!(
        "{}\nSnifferUI.setState({{ count: 1 }});",
        start_with("{ count: 0 }")
    );
    assert_eq!(render_count(&script), 2);
}

#[test]
fn identical_primitive_does_not_rerender() {
    let script = format!(
        "{}\nSnifferUI.setState({{ count: 0 }});",
        start_with("{ count: 0 }")
    );
    assert_eq!(render_count(&script), 1);
}

#[test]
fn replacing_a_top_level_object_rerenders() {
    let script = format!(
        "{}\nSnifferUI.setState({{ items: [1, 2, 3] }});",
        start_with("{ items: [] }")
    );
    assert_eq!(render_count(&script), 2);
}

#[test]
fn in_place_nested_mutation_does_not_rerender() {
    let script = format!(
        "{}\nSnifferUI.getState().items.push(1);\nSnifferUI.setState({{}});",
        start_with("{ items: [] }")
    );
    assert_eq!(render_count(&script), 1);
}

#[test]
fn force_update_renders_after_in_place_mutation() {
    let script = format!(
        "{}\nSnifferUI.getState().items.push(1);\nSnifferUI.forceUpdate(true);",
        start_with("{ items: [] }")
    );
    assert_eq!(render_count(&script), 2);
}
