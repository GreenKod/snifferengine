---
name: sniffer-ui-framework
description: >-
  Edits the SnifferUI declarative JavaScript framework modules, keeps TypeScript
  definitions synchronized with zero npm dependencies, regenerates the committed
  sniffer_ui.js bundle, and runs framework and QuickJS verification gates. Use
  when modifying anything under framework/ or changing the SnifferUI JS API.
---

# SnifferUI Framework Workflow

`framework/sniffer_ui.js` is a **generated bundle**. Never edit it directly.

## 1. Source Architecture & Concatenation Order

[`scripts/build_framework.mjs`](../../../scripts/build_framework.mjs) concatenates the 5 modular sources in this exact order (order matters):

1. `framework/core.js` — `SnifferUI` core runtime, lifecycle, and state management.
2. `framework/channels.js` — IPC channel helper shims.
3. `framework/style.js` — style helper functions.
4. `framework/dsl.js` — declarative AST builder functions (`Container`, `ScrollView`, `Label`, etc.).
5. `framework/system.js` — system/host helper wrappers.

Public TypeScript declarations live in `framework/types.d.ts`. The repository intentionally has **zero npm dependencies** — do not add `package.json`, `node_modules`, or `tsc`.

## 2. State Update Semantics (Do Not Break)

`SnifferUI.setState` is **shallow by default** for performance:
- Re-renders trigger when a top-level value changes by primitive value or reference.
- In-place mutations on nested objects/arrays are intentionally not detected unless the caller replaces the container, calls `SnifferUI.forceUpdate(true)`, or passes `{ structural: true }`.

Preserve this contract when changing `framework/core.js`.

## 3. Step-by-Step Procedure

1. Edit the relevant modular source file(s): `framework/{core,channels,style,dsl,system}.js`.
2. Update `framework/types.d.ts` in the same change whenever exported symbols, method signatures, or option shapes change.
3. Regenerate the committed bundle:
   ```bash
   node scripts/build_framework.mjs
   ```
4. Check for bundle drift and syntax/type consistency:
   ```bash
   bash scripts/framework_gate.sh
   ```
   This proves:
   - every `framework/*.js` parses with `node --check`,
   - two generator runs are byte-identical (deterministic),
   - committed `framework/sniffer_ui.js` matches the generator output,
   - `framework/types.d.ts` matches the exported JS API surface ([`scripts/check_framework_types.mjs`](../../../scripts/check_framework_types.mjs)).
5. Run the QuickJS behavioral test suites:
   ```bash
   cargo test --locked -p sniffer_plugin --test framework_modules_tests
   cargo test --locked -p sniffer_plugin --test framework_state_tests
   ```
6. Run `bash scripts/purity_gate.sh` to verify no host-application tokens entered `framework/`.

## 4. Pitfalls

- **Direct bundle edits:** Any manual change to `framework/sniffer_ui.js` fails `framework_gate.sh` and CI.
- **Unregistered JS exports:** Adding a public helper without updating `framework/types.d.ts` fails `scripts/check_framework_types.mjs`.
- **Purity gate scope:** `scripts/purity_gate.sh` scans **all** files under `framework/` (including comments). Never write markdown notes or banned launcher identifiers there.
- **Preamble JS vs Framework JS:** Low-level runtime shims bundled into Rust via XOR encryption live under `crates/sniffer_plugin/src/js/preamble/`, not `framework/`. Use the `host-bridge-and-js-bindings` skill for those.
