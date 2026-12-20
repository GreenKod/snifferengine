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

#[test]
fn structural_option_detects_in_place_array_mutation() {
    let script = format!(
        "{}\nSnifferUI.getState().items.push(1);\nSnifferUI.setState({{}}, {{ structural: true }});",
        start_with("{ items: [] }")
    );
    assert_eq!(render_count(&script), 2);
}

#[test]
fn structural_option_detects_deep_nested_object_mutation() {
    let script = format!(
        "{}\nSnifferUI.getState().nested.user.name = \"bob\";\nSnifferUI.setState({{}}, {{ structural: true }});",
        start_with("{ nested: { user: { name: \"alice\" } } }")
    );
    assert_eq!(render_count(&script), 2);
}

#[test]
fn structural_option_skips_render_when_nested_state_is_unchanged() {
    let script = format!(
        "{}\nSnifferUI.setState({{}}, {{ structural: true }});\nSnifferUI.setState({{}}, {{ structural: true }});",
        start_with("{ nested: { user: { name: \"alice\", tags: [\"a\", \"b\"] } } }")
    );
    assert_eq!(render_count(&script), 1);
}

#[test]
fn structural_option_skips_second_render_after_detected_mutation() {
    let script = format!(
        "{}\nSnifferUI.getState().items.push(1);\nSnifferUI.setState({{}}, {{ structural: true }});\nSnifferUI.setState({{}}, {{ structural: true }});",
        start_with("{ items: [] }")
    );
    assert_eq!(render_count(&script), 2);
}

#[test]
fn structural_option_is_opt_in_default_remains_shallow() {
    let script = format!(
        "{}\nSnifferUI.getState().items.push(1);\nSnifferUI.setState({{}});\nSnifferUI.setState({{}}, {{ structural: false }});\nSnifferUI.setState({{}}, {{ structural: true }});",
        start_with("{ items: [] }")
    );
    assert_eq!(render_count(&script), 2);
}

#[test]
fn structural_option_conservatively_rerenders_when_depth_cap_exceeded() {
    let script = r#"
        var deep = { leaf: 1 };
        for (var i = 0; i < 12; i++) {
            deep = { next: deep };
        }
        SnifferUI.start(function () {
            return { Container: { id: "root", style: {}, children: [] } };
        }, { deep: deep });
        SnifferUI.setState({}, { structural: true });
    "#;
    assert_eq!(render_count(script), 2);
}

#[test]
fn structural_option_conservatively_rerenders_when_node_cap_exceeded() {
    let script = r#"
        var big = [];
        for (var i = 0; i < 1500; i++) {
            big.push(i);
        }
        SnifferUI.start(function () {
            return { Container: { id: "root", style: {}, children: [] } };
        }, { big: big });
        SnifferUI.setState({}, { structural: true });
    "#;
    assert_eq!(render_count(script), 2);
}

#[test]
fn structural_option_handles_circular_references_safely() {
    let script = r#"
        var node = { label: "a" };
        node.self = node;
        SnifferUI.start(function () {
            return { Container: { id: "root", style: {}, children: [] } };
        }, { node: node });
        SnifferUI.setState({}, { structural: true });
        SnifferUI.getState().node.label = "b";
        SnifferUI.setState({}, { structural: true });
    "#;
    assert_eq!(render_count(script), 2);
}

#[test]
fn structural_option_after_shallow_render_does_not_miss_mutation() {
    let script = format!(
        "{}\nSnifferUI.setState({{ count: 1 }});\nSnifferUI.getState().items.push(9);\nSnifferUI.setState({{}}, {{ structural: true }});",
        start_with("{ count: 0, items: [] }")
    );
    assert_eq!(render_count(&script), 3);
}

#[test]
fn micro_benchmark_shallow_default_stays_faster_than_structural() {
    let runtime = Runtime::new().expect("create QuickJS runtime");
    let context = Context::full(&runtime).expect("create QuickJS context");

    let (shallow_elapsed, structural_elapsed, renders) = context.with(|ctx| {
        ctx.eval::<(), _>(STUB_HOST.as_bytes())
            .expect("install host stub");
        ctx.eval::<(), _>(CORE_JS.as_bytes())
            .expect("evaluate framework/core.js");
        ctx.eval::<(), _>(
            br#"
            var items = Array.from({ length: 200 }, function (_, i) {
                return { id: i, label: "item_" + i, pinned: false };
            });
            SnifferUI.start(function () {
                return { Container: { id: "root", style: {}, children: [] } };
            }, { items: items });
            for (var w = 0; w < 50; w++) {
                SnifferUI.setState({});
                SnifferUI.setState({}, { structural: true });
            }
            "#,
        )
        .expect("setup benchmark state");

        let iterations = 2_000;

        let t0 = std::time::Instant::now();
        ctx.eval::<(), _>(
            format!(
                "for (var i = 0; i < {iterations}; i++) {{ SnifferUI.setState({{}}); }}"
            )
            .as_bytes(),
        )
        .expect("run shallow benchmark");
        let shallow_elapsed = t0.elapsed();

        let t1 = std::time::Instant::now();
        ctx.eval::<(), _>(
            format!(
                "for (var i = 0; i < {iterations}; i++) {{ SnifferUI.setState({{}}, {{ structural: true }}); }}"
            )
            .as_bytes(),
        )
        .expect("run structural benchmark");
        let structural_elapsed = t1.elapsed();

        let renders = ctx
            .eval::<i32, _>(b"globalThis.__render_count")
            .expect("read render count");

        (shallow_elapsed, structural_elapsed, renders)
    });

    let shallow_us = shallow_elapsed.as_secs_f64() * 1_000_000.0 / 2_000.0;
    let structural_us = structural_elapsed.as_secs_f64() * 1_000_000.0 / 2_000.0;
    println!(
        "[bench] setState no-op (200 nested items, 2000 iters): shallow={shallow_us:.2} us/call, structural={structural_us:.2} us/call"
    );

    assert_eq!(renders, 1, "no-op setState calls must not trigger renders");
    assert!(
        shallow_elapsed < structural_elapsed,
        "shallow default ({shallow_elapsed:?}) must stay faster than structural ({structural_elapsed:?})"
    );
}
