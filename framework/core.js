// =============================================================================
// SnifferUI — Generic Declarative UI Framework for SnifferEngine
// =============================================================================

const SnifferUI = (function () {
    let _renderFn = null;
    let _state = {};
    let _lastState = null;
    let _lastJson = null;
    let _lastStructuralHash = null;
    let _eventHandlers = {};
    let _dismissHandlers = {};

    const STRUCTURAL_MAX_DEPTH = 8;
    const STRUCTURAL_MAX_NODES = 1024;

    function _structuralHash(root) {
        let h1 = 0x811c9dc5;
        let h2 = 0x9e3779b9;
        let visited = 0;
        const stack = [];

        function mixByte(b) {
            h1 ^= b & 0xff;
            h1 = Math.imul(h1, 0x01000193);
            h2 ^= (b + 0x9e) & 0xff;
            h2 = Math.imul(h2, 0x85ebca6b);
        }

        function mixStr(str) {
            for (let i = 0; i < str.length; i++) {
                const c = str.charCodeAt(i);
                mixByte(c);
                if (c > 0xff) mixByte(c >>> 8);
            }
        }

        function hashValue(val, depth) {
            visited += 1;
            if (visited > STRUCTURAL_MAX_NODES) return false;

            if (val === null) {
                mixStr("N;");
                return true;
            }
            const t = typeof val;
            if (t === "undefined") {
                mixStr("U;");
                return true;
            }
            if (t === "boolean") {
                mixStr(val ? "B1;" : "B0;");
                return true;
            }
            if (t === "number") {
                if (Object.is(val, -0)) {
                    mixStr("D:-0;");
                } else {
                    mixStr("D:" + String(val) + ";");
                }
                return true;
            }
            if (t === "string") {
                mixStr("S" + val.length + ":" + val + ";");
                return true;
            }
            if (t === "bigint") {
                mixStr("I:" + String(val) + ";");
                return true;
            }
            if (t === "symbol") {
                mixStr("Y:" + String(val) + ";");
                return true;
            }
            if (t === "function") {
                mixStr("F;");
                return true;
            }

            if (depth >= STRUCTURAL_MAX_DEPTH) return false;

            const cycleIdx = stack.indexOf(val);
            if (cycleIdx !== -1) {
                mixStr("C:" + cycleIdx + ";");
                return true;
            }

            if (val instanceof Date) {
                mixStr("T:" + String(val.getTime()) + ";");
                return true;
            }

            stack.push(val);
            try {
                if (Array.isArray(val)) {
                    mixStr("A[" + val.length + ":");
                    for (let i = 0; i < val.length; i++) {
                        if (!hashValue(val[i], depth + 1)) return false;
                    }
                    mixStr("];");
                    return true;
                }

                const keys = Object.keys(val).sort();
                mixStr("O{");
                for (let i = 0; i < keys.length; i++) {
                    const key = keys[i];
                    let prop;
                    try {
                        prop = val[key];
                    } catch (e) {
                        continue;
                    }
                    if (typeof prop === "function") continue;
                    mixStr(key.length + ":" + key + "=");
                    if (!hashValue(prop, depth + 1)) return false;
                }
                mixStr("};");
                return true;
            } finally {
                stack.pop();
            }
        }

        if (!hashValue(root, 0)) return null;
        return (h1 >>> 0).toString(16) + ":" + (h2 >>> 0).toString(16);
    }

    function _snapshotState(state) {
        if (!state || typeof state !== "object") return {};
        const snapshot = {};
        for (const key in state) {
            try {
                const val = state[key];
                if (typeof val !== "function") {
                    snapshot[key] = val;
                }
            } catch (e) {}
        }
        return snapshot;
    }

    // Top-level-only comparison: nested objects and arrays are compared by
    // reference. Mutating one in place keeps the same reference and therefore
    // does NOT trigger a render; call `SnifferUI.forceUpdate(true)` after such
    // a mutation, replace the container value, or opt into bounded structural
    // comparison with `SnifferUI.setState(patch, { structural: true })`.
    function _shallowEqual(stateA, stateB) {
        if (stateA === stateB) return true;
        if (!stateA || !stateB || typeof stateA !== "object" || typeof stateB !== "object") {
            return false;
        }
        const keysA = Object.keys(stateA);
        const keysB = Object.keys(stateB);
        if (keysA.length !== keysB.length) return false;
        for (let i = 0; i < keysA.length; i++) {
            const key = keysA[i];
            if (!Object.prototype.hasOwnProperty.call(stateB, key) || stateA[key] !== stateB[key]) {
                return false;
            }
        }
        return true;
    }

    function _commit(force, structural) {
        if (!_renderFn) return;

        const currentSnapshot = _snapshotState(_state);
        let currentStructuralHash = null;
        let hasComputedStructuralHash = false;

        if (!force && _lastState !== null) {
            if (structural) {
                currentStructuralHash = _structuralHash(currentSnapshot);
                hasComputedStructuralHash = true;
                if (
                    currentStructuralHash !== null &&
                    _lastStructuralHash !== null &&
                    currentStructuralHash === _lastStructuralHash
                ) {
                    return;
                }
            } else if (_shallowEqual(currentSnapshot, _lastState)) {
                return;
            }
        }

        const ui = _renderFn(_state);

        if (structural && !hasComputedStructuralHash) {
            currentStructuralHash = _structuralHash(currentSnapshot);
        }

        if (typeof host_set_ui_fast === "function") {
            _lastState = currentSnapshot;
            _lastJson = null;
            _lastStructuralHash = structural ? currentStructuralHash : null;
            host_set_ui_fast(ui);
            return;
        }

        const json = JSON.stringify(ui);

        if (!force && json === _lastJson) {
            _lastState = currentSnapshot;
            _lastStructuralHash = structural ? currentStructuralHash : null;
            return;
        }

        _lastState = currentSnapshot;
        _lastJson = json;
        _lastStructuralHash = structural ? currentStructuralHash : null;
        host_set_ui(json);
    }

    function _matchId(idStr, targets) {
        if (!idStr) return false;
        const list = Array.isArray(targets) ? targets : [targets];
        for (let i = 0; i < list.length; i++) {
            const t = list[i];
            if (idStr === t) return true;
            if (typeof host_hash === "function" && idStr === String(host_hash(t))) return true;
        }
        return false;
    }

    return {
        start(renderFn, initialState) {
            _renderFn  = renderFn;
            _state     = initialState !== undefined && initialState !== null ? initialState : {};
            _lastState = null;
            _lastJson  = null;
            _lastStructuralHash = null;
            _commit(true, true);
        },

        getState() {
            return _state;
        },

        setState(patch, options) {
            if (patch && typeof patch === "object") {
                Object.assign(_state, patch);
            }
            const structural = Boolean(options && options.structural === true);
            _commit(false, structural);
        },

        forceUpdate(force) {
            _commit(force === true, false);
        },

        matchId(idStr, targets) {
            return _matchId(idStr, targets);
        },

        on(eventType, targetOrHandler, maybeHandler) {
            if (!eventType) return;
            let handler = null;
            if (typeof targetOrHandler === "function") {
                handler = targetOrHandler;
            } else if (targetOrHandler && typeof maybeHandler === "function") {
                handler = function (e) {
                    if (_matchId(e && e.id, targetOrHandler)) {
                        return maybeHandler(e);
                    }
                    return false;
                };
            }
            if (!handler) return;
            if (!_eventHandlers[eventType]) {
                _eventHandlers[eventType] = [];
            }
            _eventHandlers[eventType].push(handler);
        },

        onBack(handler) {
            this.on("Back", handler);
        },

        onDismiss(actionOrHandler, maybeHandler) {
            if (typeof actionOrHandler === "function") {
                this.on("ScrollDismiss", actionOrHandler);
            } else if (typeof actionOrHandler === "string" && typeof maybeHandler === "function") {
                if (!_dismissHandlers[actionOrHandler]) {
                    _dismissHandlers[actionOrHandler] = [];
                }
                _dismissHandlers[actionOrHandler].push(maybeHandler);
            }
        },

        dispatchEvent(eventOrJson) {
            const e = typeof eventOrJson === "string" ? JSON.parse(eventOrJson) : eventOrJson;
            if (!e || !e.type) return false;

            if (e.type === "ScrollDismiss" && e.action && _dismissHandlers[e.action]) {
                const actionList = _dismissHandlers[e.action];
                for (let i = 0; i < actionList.length; i++) {
                    if (actionList[i](e) === true) return true;
                }
            }

            const handlers = _eventHandlers[e.type];
            if (handlers) {
                for (let i = 0; i < handlers.length; i++) {
                    if (handlers[i](e) === true) return true;
                }
            }

            if (e.type === "Back" && _state && typeof _state.onBack === "function") {
                if (_state.onBack(e) === true) return true;
            }

            if (e.type === "WindowResized") {
                _commit(true, false);
                return true;
            }

            return false;
        },
    };
})();

if (typeof globalThis.onEvent !== "function") {
    globalThis.onEvent = function (eventJsonString) {
        SnifferUI.dispatchEvent(eventJsonString);
        return "[]";
    };
    // Native host hint: this dispatcher already accepts structured event objects,
    // so the host can use the zero-JSON fast event bridge. Plugins that install
    // their own `onEvent` keep receiving JSON strings unless they declare
    // `globalThis.__snifferEventFormat = "object"` themselves.
    globalThis.__snifferDefaultOnEvent = globalThis.onEvent;
}
