#!/usr/bin/env node
// =============================================================================
// Zero-npm Type Declaration Consistency Gate for SnifferUI Framework
// =============================================================================
// Verifies that framework/types.d.ts stays a pure ambient script declaration
// file and declares every public top-level function, const object, globalThis
// hook, and key object method exported by framework/{core,channels,style,dsl,
// system}.js.

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..");

const DTS_PATH = path.join(repoRoot, "framework", "types.d.ts");
const JS_MODULES = [
    "framework/core.js",
    "framework/channels.js",
    "framework/style.js",
    "framework/dsl.js",
    "framework/system.js",
];

function escapeRegExp(str) {
    return str.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function extractBlock(source, headerRegex) {
    const match = headerRegex.exec(source);
    if (!match) return null;
    const openIdx = source.indexOf("{", match.index);
    if (openIdx === -1) return null;

    let depth = 0;
    for (let i = openIdx; i < source.length; i++) {
        if (source[i] === "{") depth += 1;
        else if (source[i] === "}") {
            depth -= 1;
            if (depth === 0) {
                return source.slice(openIdx + 1, i);
            }
        }
    }
    return null;
}

const dts = fs.readFileSync(DTS_PATH, "utf8");
const errors = [];

// 1. Ambient script invariant: no top-level import/export statements.
for (const [idx, line] of dts.split(/\r?\n/).entries()) {
    if (/^(export|import)\b/.test(line)) {
        errors.push(
            `framework/types.d.ts:${idx + 1}: top-level '${line.split(/\s+/)[0]}' breaks ambient global script declarations`,
        );
    }
}

// 2. Extract public symbols from source JS modules.
const topLevelFunctions = new Set();
const topLevelConsts = new Set();
const globalHooks = new Set();

for (const relPath of JS_MODULES) {
    const fullPath = path.join(repoRoot, relPath);
    const src = fs.readFileSync(fullPath, "utf8");

    for (const m of src.matchAll(/^function\s+([A-Za-z0-9_$]+)\s*\(/gm)) {
        if (!m[1].startsWith("_")) topLevelFunctions.add(m[1]);
    }
    for (const m of src.matchAll(/^const\s+([A-Za-z0-9_$]+)\s*=/gm)) {
        if (!m[1].startsWith("_")) topLevelConsts.add(m[1]);
    }
    for (const m of src.matchAll(/globalThis\.([A-Za-z0-9_$]+)\s*=/g)) {
        const name = m[1];
        if (!name.startsWith("_")) globalHooks.add(name);
    }
}

// 3. Verify top-level declarations exist in framework/types.d.ts.
for (const fn of [...topLevelFunctions].sort()) {
    const re = new RegExp(`^declare\\s+function\\s+${escapeRegExp(fn)}\\b`, "m");
    if (!re.test(dts)) {
        errors.push(`Missing declaration: declare function ${fn}(...)`);
    }
}

for (const name of [...topLevelConsts].sort()) {
    const re = new RegExp(`^declare\\s+const\\s+${escapeRegExp(name)}\\b`, "m");
    if (!re.test(dts)) {
        errors.push(`Missing declaration: declare const ${name}`);
    }
}

for (const name of [...globalHooks].sort()) {
    const re = new RegExp(`^declare\\s+(?:var|function)\\s+${escapeRegExp(name)}\\b`, "m");
    if (!re.test(dts)) {
        errors.push(`Missing global hook declaration: declare var/function ${name}`);
    }
}

// 4. Verify public methods/properties on core singleton objects.
const OBJECT_CONTRACTS = [
    {
        label: "SnifferUI (interface SnifferUIFramework)",
        header: /^interface\s+SnifferUIFramework\s*\{/m,
        members: [
            "start",
            "getState",
            "setState",
            "forceUpdate",
            "matchId",
            "on",
            "onBack",
            "onDismiss",
            "dispatchEvent",
        ],
    },
    {
        label: "Vault (interface NativeVault)",
        header: /^interface\s+NativeVault\s*\{/m,
        members: [
            "get",
            "set",
            "delete",
            "queryApps",
            "keys",
            "subscribe",
            "saveFile",
            "readFile",
            "deleteFile",
            "listFiles",
            "getFileUrl",
        ],
    },
    {
        label: "Theme (declare const Theme)",
        header: /^declare\s+const\s+Theme\s*:\s*\{/m,
        members: [
            "colors",
            "spacing",
            "radius",
            "getSystemTheme",
            "isDarkMode",
            "onSystemThemeChange",
        ],
    },
];

for (const contract of OBJECT_CONTRACTS) {
    const body = extractBlock(dts, contract.header);
    if (body === null) {
        errors.push(`Missing block in framework/types.d.ts: ${contract.label}`);
        continue;
    }
    for (const member of contract.members) {
        const re = new RegExp(`^\\s*${escapeRegExp(member)}\\??\\s*(?:<[^>]*>)?\\s*[:(]`, "m");
        if (!re.test(body)) {
            errors.push(`Missing member '${member}' in ${contract.label}`);
        }
    }
}

if (errors.length > 0) {
    console.error("[FAIL] framework/types.d.ts consistency check failed:");
    for (const err of errors) {
        console.error(`  - ${err}`);
    }
    process.exit(1);
}

console.log(
    `[OK] framework/types.d.ts matches JS exports (${topLevelFunctions.size} functions, ${topLevelConsts.size} consts, ${globalHooks.size} global hooks, 3 object contracts).`,
);
