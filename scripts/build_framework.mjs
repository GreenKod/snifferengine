#!/usr/bin/env node
// =============================================================================
// SnifferUI framework bundle builder
// =============================================================================
// `framework/sniffer_ui.js` is a generated bundle. Edit the modular sources and
// run this script to regenerate it; CI fails when the committed bundle drifts.
//
// Usage:
//     node scripts/build_framework.mjs          # regenerate
//     node scripts/build_framework.mjs --check  # fail if the bundle is stale
//     node scripts/build_framework.mjs --out <file>  # write elsewhere (gate)
// =============================================================================

import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), "..");
const frameworkDir = join(repoRoot, "framework");

// Order matters: `core.js` defines `SnifferUI`, then the channel/style helper
// shims, then the DSL builders and the system helpers that consume them.
const sources = ["core.js", "channels.js", "style.js", "dsl.js", "system.js"];

const banner = `// =============================================================================
// GENERATED FILE — do not edit directly.
// Sources: ${sources.map((name) => `framework/${name}`).join(", ")}
// Regenerate with: node scripts/build_framework.mjs
// =============================================================================

`;

let bundle = banner;
for (const name of sources) {
  const text = readFileSync(join(frameworkDir, name), "utf8");
  bundle += text.endsWith("\n") ? text : `${text}\n`;
}

const outFlag = process.argv.indexOf("--out");
const explicitOut = outFlag !== -1 ? process.argv[outFlag + 1] : null;
const target = explicitOut
  ? resolve(explicitOut)
  : join(frameworkDir, "sniffer_ui.js");

if (process.argv.includes("--check")) {
  let current = "";
  try {
    current = readFileSync(target, "utf8");
  } catch {
    // A missing bundle is drift too.
  }
  if (current !== bundle) {
    console.error(
      "framework/sniffer_ui.js is out of date. Run: node scripts/build_framework.mjs",
    );
    process.exit(1);
  }
  console.log("framework/sniffer_ui.js is up to date.");
} else {
  writeFileSync(target, bundle, "utf8");
  if (explicitOut) {
    console.log(`Generated ${target} from ${sources.length} sources.`);
  } else {
    console.log(`Generated framework/sniffer_ui.js from ${sources.length} sources.`);
  }
}
