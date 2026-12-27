import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Hyprland
import Quickshell.Wayland
import qs.animations as Animations
import qs.services
import "delegates" as Delegates
import "visual" as Visual
import "logic" as State
import "../../services/domains" as Model
import Phenix.Style as UI
import "logic/KeybindPresets.js" as KeybindPresets

PanelWindow {
    id: root

    readonly property var tracer: Logger.scope("launcher", { category: "launcher" })
    readonly property var prof: Profiler.scope("launcher", { category: "launcher" })

    property alias query: launchState.query
    readonly property alias input: content.inputField
    readonly property alias resultsFrame: content.resultsViewport
    readonly property alias resultsList: content.resultItems
    property var shellScreenState: null
    required property Model.FeatureSet features
    // What plugins put in the slot "launcher.actions", see DesktopActionsBackend.
    property var actionExtensions: []
    required property Model.DashboardNavigation dashboardNavigation
    required property QtObject sessionCommands
    required property var applicationEntries
    signal applicationRequested(var command, string desktopId)
    readonly property alias controller: launchState.controller
    property alias backendSet: launchState.backendSet
    property alias backendSets: launchState.backendSets
    property alias backends: launchState.backends
    property alias providerExtensions: launchState.providerExtensions
    property Component resultDelegate: defaultResultDelegate
    property bool showSubtitles: true
    property bool showActionHint: true
    property bool showEvidence: false
    property int maxResultsPerBackend: 5
    property int visibleResultRows: 12
    property int rowHeight: 56
    property int iconSize: 32
    property bool launcherRevealed: false
    property bool closing: false
    property var lastExecutedAction: null

    // Capture only after the transient launcher has unmapped. A reopen
    // cancels the queued request instead of capturing an opened launcher.
    property var pendingScreenshot: null

    function queueScreenshot(command) {
        if (!root.visible || root.closing || root.pendingScreenshot)
            return false;
        root.pendingScreenshot = command.slice();
        root.close();
        return true;
    }

    Timer {
        id: screenshotDelay
        interval: 50
        onTriggered: {
            const command = root.pendingScreenshot;
            root.pendingScreenshot = null;
            if (command && !root.visible)
                Quickshell.execDetached({ command });
        }
    }

    function open(arg) {
        tracer.info("open", function() { return { arg: arg, wasVisible: root.visible }; });
        screenshotDelay.stop();
        pendingScreenshot = null;
        launchState.useBackends(arg);
        closeTimer.stop();
        closing = false;
        launcherRevealed = false;
        coordinatorAdapter.resetTransientState();
        visible = true;
        if (Config.behaviour.animation.enabled)
            Qt.callLater(function() {
                if (root.visible && !root.closing)
                    root.launcherRevealed = true;
            });
        else
            launcherRevealed = true;
        focusGrab.active = true;
        input.forceActiveFocus();
    }

    function close() {
        tracer.info("close", function() { return { visible: root.visible, closing: root.closing }; });
        if (!root.visible && !closing)
            return;
        if (closing)
            return;

        closing = true;
        focusGrab.active = false;
        launcherRevealed = false;
        if (Config.behaviour.animation.enabled)
            closeTimer.restart();
        else
            finishClose();
    }

    function finishClose() {
        tracer.info("finishClose", function() { return {}; });
        closeTimer.stop();
        visible = false;
        closing = false;
        controller.reset();
        input.text = "";
        if (pendingScreenshot)
            screenshotDelay.restart();
    }

    function queryPipeline(text) {
        return controller.queryPipeline(text || "");
    }

    function queryPolicies(text) {
        return controller.queryPolicies(text || "");
    }

    function debugBenchmark(arg) {
        return controller.debugBenchmark(arg || "");
    }

    function debugBenchmarkV2(arg) {
        return controller.debugBenchmarkV2(arg || "");
    }

    function queryCases() {
        return controller.queryCases();
    }

    function queryRunCases() {
        return controller.queryRunCases();
    }

    function queryVisual(text) {
        return JSON.stringify({
            version: 1,
            type: "visual",
            preview: controller.debugVisualRows(text || ""),
            current: coordinatorAdapter.debugState(root.visualMetrics())
        });
    }

    function debugOverview(args) {
        return controller.debugOverview(args || "");
    }
    function debugInspect(args) {
        return controller.debugInspect(args || "");
    }
    function debugPolicies(args) {
        return controller.debugPolicies(args || "");
    }
    function debugFind(args) {
        return controller.debugFind(args || "");
    }
    function debugAction(args) {
        return controller.debugAction(args || "");
    }
    function debugStats(args) {
        return controller.debugStats(args || "");
    }
    function debugRaw(args) {
        return controller.debugRaw(args || "");
    }

    function queryVisualState() {
        return JSON.stringify({
            version: 1,
            type: "visualState",
            current: coordinatorAdapter.debugState(root.visualMetrics())
        });
    }

    function queryVisualApply(text) {
        const preview = controller.debugApplyQuery(text || "");
        return JSON.stringify({
            version: 1,
            type: "visualApply",
            preview: preview,
            current: coordinatorAdapter.debugState(root.visualMetrics())
        });
    }

    // ── helpers ──────────────────────────────────────────

    function interactionEnvelope(action, ok, before, result, error, includeVisual) {
        return JSON.stringify({
            version: 1,
            type: "launcherInteraction",
            ok: !!ok,
            action: action || "",
            before: before || null,
            after: root.interactionState(!!includeVisual),
            result: result === undefined ? null : result,
            error: error || null
        });
    }

    function interactionError(action, before, code, message, includeVisual) {
        return root.interactionEnvelope(action, false, before, null, { code: code, message: message }, includeVisual);
    }

    function parseInteractionArg(arg) {
        if (arg === undefined || arg === null || arg === "")
            return {};
        if (typeof arg === "object")
            return arg;
        const text = String(arg).trim();
        if (text.length === 0)
            return {};
        try {
            return JSON.parse(text);
        } catch (e) {
            return { _parseError: String(e), raw: String(arg) };
        }
    }

    // ── query/input helpers ─────────────────────────────

    function setLauncherQuery(text) {
        tracer.debug("setLauncherQuery", function() { return { textLen: String(text || "").length }; });
        const next = String(text || "");
        input.text = next;
        if (next.trim().length === 0)
            controller.reset();
        else
            controller.updateQuery(next);
        if (root.visible) {
            input.forceActiveFocus();
            input.cursorPosition = input.text.length;
        }
        return {
            query: controller.query || "",
            inputText: input.text || "",
            queryRevision: controller.queryRevision,
            generation: controller.generation
        };
    }

    function appendLauncherText(text) {
        return root.setLauncherQuery((input.text || "") + String(text || ""));
    }

    function backspaceLauncherText(count) {
        const n = Math.max(1, Number(count || 1));
        const current = input.text || "";
        return root.setLauncherQuery(current.slice(0, Math.max(0, current.length - n)));
    }

    function clearLauncherQuery() {
        input.text = "";
        controller.reset();
        if (root.visible)
            input.forceActiveFocus();
        return { query: controller.query || "", inputText: input.text || "" };
    }

    // ── core semantic methods (shared by keyboard and IPC) ──

    function normalizeInteractionKey(key) {
        const k = String(key || "").toLowerCase();
        if (k === "space" || k === "spc")
            return "space";
        if (k === "del")
            return "delete";
        if (k === "enter")
            return "return";
        if (k === "question" || k === "questionmark")
            return "?";
        if (k.length === 1)
            return k;
        if (["delete", "backspace", "return", "tab", "space"].indexOf(k) >= 0)
            return k;
        return "";
    }

    function activateSelectedCore(shiftPressed) {
        return controller.actions.activateSelectedFromInteraction(!!shiftPressed);
    }

    function altInteractCore(keyName, qtKey, modifiers) {
        const normalized = root.normalizeInteractionKey(keyName);
        if (!normalized)
            return { close: false, success: false, reason: "empty_key" };

        if (controller.actions && typeof controller.actions.dispatchContextKey === "function") {
            const mods = modifiers === undefined || modifiers === null ? undefined : Number(modifiers);
            const result = controller.actions.dispatchContextKey(normalized, mods, qtKey);
            return result === undefined
                ? { close: false, success: false, mode: "contract" }
                : Object.assign({ mode: "contract" }, result);
        }

        const recipeResult = controller.actions.runInteractionForKey(normalized);
        return recipeResult === undefined
            ? { close: false, success: false, mode: "recipe" }
            : Object.assign({ mode: "recipe" }, recipeResult);
    }

    // ── semantic wrapper facades ────────────────────────

    function expandSelectedSemantic() {
        let result = null;
        if (controller.navigation.isInTree())
            result = controller.navigation.treeExpandSelected();
        else
            result = controller.navigation.toggleExpandResultTree();
        return {
            result: result === undefined ? null : result,
            selectedIndex: controller.selectedIndex,
            activeNodeKey: controller.activeNodeKey || "",
            inTree: controller.navigation.isInTree(),
            currentTreeKey: controller.currentTreeKey || ""
        };
    }

    function collapseSelectedSemantic() {
        let result = null;
        if (controller.navigation.isInTree())
            result = controller.navigation.treeCollapseSelected();
        else
            result = controller.navigation.toggleCollapseResultTree();
        return {
            result: result === undefined ? null : result,
            selectedIndex: controller.selectedIndex,
            activeNodeKey: controller.activeNodeKey || "",
            inTree: controller.navigation.isInTree(),
            currentTreeKey: controller.currentTreeKey || ""
        };
    }

    function toggleSelectedExpansionSemantic() {
        if (controller.navigation.isInTree()) {
            const current = controller.findTreeRowData(controller.currentTreeKey);
            if (current && current.children && current.children.length > 0)
                return root.expandSelectedSemantic();
            return root.collapseSelectedSemantic();
        }
        const row = controller.selectedResult();
        if (!row)
            return { changed: false, reason: "no_selected_row" };
        if (row.children && row.children.length > 0)
            return root.expandSelectedSemantic();
        return { changed: false, reason: "selected_row_not_expandable" };
    }

    function activateSelectedSemantic(shiftPressed) {
        const target = controller.actions.selectedActionTarget();
        if (root.shouldDryRunAction(target)) {
            root.lastExecutedAction = target ? {
                key: target.nodeId || target.id || "",
                title: target.title || "",
                timestamp: Date.now(),
                testMode: true,
                dryRun: true
            } : null;
            return {
                mode: "activate",
                closeRequested: false,
                close: false,
                result: { ok: true, dryRun: true, close: false, closeRequested: false, actionId: target ? (target.id || target.nodeId || "") : "", reason: "PHENIX_SHELL_TEST_MODE" }
            };
        }
        const result = root.activateSelectedCore(!!shiftPressed);
        root.lastExecutedAction = target ? {
            key: target.nodeId || target.id || "",
            title: target.title || "",
            timestamp: Date.now(),
            testMode: Quickshell.env("PHENIX_SHELL_TEST_MODE") === "1"
        } : null;
        root.applyActivationClose(result);
        return {
            mode: shiftPressed ? "shift-activate" : "activate",
            closeRequested: result ? !!result.closeRequested : false,
            close: result ? result.close !== false : false,
            result: result === undefined ? null : result
        };
    }

    function altInteractSemantic(key, qtKey, modifiers) {
        const normalized = root.normalizeInteractionKey(key);
        if (!normalized)
            return { changed: false, reason: "empty_key" };

        const target = controller.actions.selectedActionTarget();
        const result = root.altInteractCore(normalized, qtKey, modifiers);

        return {
            key: normalized,
            qtKey: qtKey === undefined ? null : qtKey,
            modifiers: modifiers === undefined ? null : modifiers,
            targetId: target ? target.id || target.nodeId || "" : "",
            targetKind: target ? target.kind || "" : "",
            result: result === undefined ? null : result
        };
    }

    function setVisualDebugSemantic(enabled) {
        const value = String(enabled === undefined ? "" : enabled).toLowerCase();
        transitionCoordinator.debugEnabled =
            enabled === true ||
            value === "1" || value === "true" || value === "on" || value === "yes";
        return { debugEnabled: transitionCoordinator.debugEnabled };
    }

    function setControlByKey_Semantic(key, value) {
        const success = controller.actions.setControlByKey(key, value);
        return { key: key || "", value: value, success: !!success };
    }

    function toggleByKey_Semantic(key) {
        const success = controller.actions.toggleByKey(key);
        return { key: key || "", success: !!success };
    }

    function adjustByKey_Semantic(key, delta, coarse) {
        const success = controller.actions.adjustByKey(key, delta, coarse);
        return { key: key || "", delta: delta, coarse: !!coarse, success: !!success };
    }

    // ── visual debug (refactored to use semantic helper) ──

    function queryVisualDebug(arg) {
        root.setVisualDebugSemantic(arg);
        return root.queryVisualState();
    }

    function applyActivationClose(result) {
        if (result && result.close !== false && result.closeRequested)
            root.close();
    }

    // ── interaction state ────────────────────────────────

    function shouldDryRunAction(actionOrRecipe) {
        if (Quickshell.env("PHENIX_SHELL_TEST_MODE") !== "1")
            return false;
        return actionOrRecipe && (
            actionOrRecipe.risk === "destructive" ||
            actionOrRecipe.requiresConfirmation ||
            actionOrRecipe.service === "session" ||
            actionOrRecipe.op === "shutdown" ||
            actionOrRecipe.op === "reboot" ||
            actionOrRecipe.op === "logout"
        );
    }

    function interactionState(includeVisual) {
        const state = {
            version: 1,
            type: "launcherInteractionState",
            visible: root.visible,
            closing: root.closing,
            revealed: root.launcherRevealed,
            query: controller.query || "",
            inputText: input.text || "",
            generation: controller.generation,
            queryRevision: controller.queryRevision,
            loading: controller.loading,
            searchError: controller.searchError || "",
            modelBusy: controller.searchPending,
            lastExecutedAction: root.lastExecutedAction,
            resultsCount: controller.results ? controller.results.length : 0,
            selectedIndex: controller.selectedIndex,
            selectedKey: controller.activeNodeKey || null,
            expandedKeys: controller.navigation ? Object.keys(controller.navigation.expandedNodeIds || {}) : [],
            selectedActionIndex: controller.selectedActionIndex,
            activeNodeKey: controller.activeNodeKey || "",
            inTree: controller.navigation.isInTree(),
            currentTreeKey: controller.currentTreeKey || "",
            treeVisualRow: controller.treeVisualRow,
            actionMenuOpen: controller.actions ? !!controller.actions.actionMenuOpen : false,
            actionMenuMode: controller.actions ? controller.actions.actionMenuMode || "" : "",
            actionMenuSelectedId: controller.actions ? controller.actions.actionMenuSelectedId || "" : "",
            testMode: Quickshell.env("PHENIX_SHELL_TEST_MODE") === "1",
            testInstanceId: Quickshell.env("PHENIX_SHELL_TEST_INSTANCE_ID") || "",
            ipcNamespace: Quickshell.env("PHENIX_SHELL_IPC_NAMESPACE") || ""
        };
        if (!!includeVisual) {
            state.rows = root.logicalRows();
            state.visual = root.visualMetrics();
        }
        return state;
    }

    function logicalRows() {
        const results = controller.results || [];
        const navigation = controller.navigation;
        const selectedKey = controller.activeNodeKey || "";
        const collIndices = navigation ? (navigation.collapsedResultIndices || {}) : {};
        const inTree = navigation ? navigation.isInTree() : false;

        // Build lookup from nav targets, preserving display order
        var navTargets = navigation ? (navigation.navigationTargets() || []) : [];
        var navByParentIdx = {};
        var navByKey = {};
        for (var ti = 0; ti < navTargets.length; ti += 1) {
            var t = navTargets[ti];
            var r = t.row || {};
            var key = t.key || r.key || r.id || r.nodeId || "";
            if (!key) continue;
            navByKey[key] = t;
            var pIdx = t.parentIndex !== undefined ? t.parentIndex : ti;
            if (!navByParentIdx[pIdx]) navByParentIdx[pIdx] = [];
            navByParentIdx[pIdx].push(t);
        }

        function rowForNavTarget(t) {
            var row = t.row || {};
            var key = t.key || row.key || row.id || row.nodeId || "";
            var depth = t.depth || t.treeDepth || 0;
            var hasChildren = !!(row.children && row.children.length > 0);
            var isExpanded = inTree
                ? (navigation.expandedNodeIds && navigation.expandedNodeIds[key] === true)
                : (hasChildren && row.alwaysExpanded !== false);
            return {
                key: key,
                title: row.title || row.label || "",
                subtitle: row.subtitle || row.genericName || null,
                backend: row.source || row.backendId || null,
                depth: depth,
                path: row.breadcrumbs || [],
                placement: row.placement || null,
                executable: navigation ? navigation.hasActivation(row) : !!row.executable,
                selectable: true,
                selected: key === selectedKey,
                highlighted: key === selectedKey,
                expanded: isExpanded,
                visible: row.ownVisible !== false,
                breadcrumbText: row.breadcrumbText || null,
                defaultAction: row.defaultAction ? (typeof row.defaultAction === "string" ? row.defaultAction : (row.defaultAction.id || null)) : null
            };
        }

        function rowForResult(r, ri) {
            var rk = r.key || r.id || r.nodeId || "";
            var isSel = rk === selectedKey || (!selectedKey && ri === controller.selectedIndex);
            return {
                key: rk,
                title: r.title || r.label || "",
                subtitle: r.subtitle || r.genericName || null,
                backend: r.source || r.backendId || null,
                depth: r.depth !== undefined ? r.depth : 0,
                path: r.breadcrumbs || [],
                placement: r.placement || null,
                executable: navigation ? navigation.hasActivation(r) : false,
                selectable: false,
                selected: isSel || false,
                highlighted: isSel || false,
                expanded: false,
                visible: r.ownVisible !== false,
                breadcrumbText: r.breadcrumbText || null,
                defaultAction: r.defaultAction ? (typeof r.defaultAction === "string" ? r.defaultAction : (r.defaultAction.id || null)) : null
            };
        }

        // Emit rows in display order: for each top-level result, emit its nav target
        // (if selectable), then its non-selectable entry (if not selectable), then
        // any tree children whose parentIndex matches.
        var rows = [];
        var seenKeys = {};
        for (var ri = 0; ri < results.length; ri += 1) {
            var r = results[ri];
            var rk = r.key || r.id || r.nodeId || "";
            if (!rk) continue;

            var navEntry = navByKey[rk];
            if (navEntry) {
                // Selectable: emit nav target
                var emitted = rowForNavTarget(navEntry);
                rows.push(emitted);
                seenKeys[rk] = true;
            } else {
                // Non-selectable: emit result entry at correct position
                rows.push(rowForResult(r, ri));
                seenKeys[rk] = true;
            }

            // Emit tree children (depth > 0) right after their parent
            var children = navByParentIdx[ri] || [];
            for (var ci = 0; ci < children.length; ci += 1) {
                var child = children[ci];
                var ckey = child.key || "";
                if (!ckey || seenKeys[ckey]) continue;
                var cdepth = child.depth || child.treeDepth || 0;
                if (cdepth === 0) continue; // skip root-level, already emitted
                seenKeys[ckey] = true;
                rows.push(rowForNavTarget(child));
            }
        }

        return rows;
    }

    function interactionStateJson(includeVisual) {
        return JSON.stringify(root.interactionState(!!includeVisual));
    }

    // ── perform interaction (core dispatcher) ────────────

    function performInteraction(action, payload, before, includeVisual) {
        tracer.debug("performInteraction", function() { return { action: action, hasPayload: !!payload }; });
        try {
            let result = null;

            switch (action) {
            case "state":
                return root.interactionEnvelope(action, true, before, root.interactionState(!!includeVisual), null, includeVisual);

            case "open":
                root.open(payload.openArg);
                result = { visible: root.visible };
                break;

            case "close":
                root.close();
                result = { visible: root.visible, closing: root.closing };
                break;

            case "toggle":
                if (root.visible)
                    root.close();
                else
                    root.open(payload.openArg);
                result = { visible: root.visible, closing: root.closing };
                break;

            case "setQuery":
                result = root.setLauncherQuery(payload.query);
                break;

            case "typeText":
                result = root.appendLauncherText(payload.text);
                break;

            case "backspace":
                result = root.backspaceLauncherText(payload.count);
                break;

            case "clearQuery":
                result = root.clearLauncherQuery();
                break;

            case "reset":
                input.text = "";
                controller.reset();
                result = { query: controller.query || "", inputText: input.text || "" };
                break;

            case "moveSelection":
                controller.navigation.moveSelection(Number(payload.delta || 0));
                result = { selectedIndex: controller.selectedIndex, activeNodeKey: controller.activeNodeKey || "" };
                break;

            case "expandSelected":
                result = root.expandSelectedSemantic();
                break;

            case "collapseSelected":
                result = root.collapseSelectedSemantic();
                break;

            case "toggleSelectedExpansion":
                result = root.toggleSelectedExpansionSemantic();
                break;

            case "completeSelected":
                result = controller.actions.runRecipeSlot("complete");
                break;

            case "activateSelected":
                result = root.activateSelectedSemantic(!!payload.shift);
                break;

            case "altInteract":
                result = root.altInteractSemantic(
                    String(payload.key || ""),
                    payload.qtKey === undefined ? undefined : Number(payload.qtKey),
                    payload.modifiers === undefined ? undefined : Number(payload.modifiers)
                );
                break;

            case "copySelected":
                result = controller.actions.copySelected(!!payload.extended);
                break;

            case "contextKey":
                result = controller.actions.dispatchContextKey(
                    String(payload.key || ""),
                    payload.modifiers === undefined ? undefined : Number(payload.modifiers),
                    payload.qtKey === undefined ? undefined : Number(payload.qtKey)
                );
                break;

            case "tab":
                result = controller.actions.contextualTab(!!payload.backward);
                break;

            case "toggleActionMenu":
                result = { open: controller.actions.toggleActionMenu(payload.mode || "actions") };
                break;

            case "closeActionMenu":
                result = { closed: controller.actions.closeActionMenu() };
                break;

            case "activateMenuItem":
                result = controller.actions.activateMenuItem(payload.id || "");
                break;

            case "setControl":
                result = root.setControlByKey_Semantic(payload.key || controller.activeNodeKey, Number(payload.value));
                break;

            case "toggleControl":
                result = root.toggleByKey_Semantic(payload.key || controller.activeNodeKey);
                break;

            case "adjustControl":
                result = root.adjustByKey_Semantic(
                    payload.key || controller.activeNodeKey,
                    Number(payload.delta || 0),
                    !!payload.coarse
                );
                break;

            case "visualDebug":
                result = root.setVisualDebugSemantic(payload.enabled);
                break;

            default:
                return root.interactionError(action, before, "unknown_action",
                    "Unknown launcher interaction action: " + action);
            }

            return root.interactionEnvelope(action, true, before, result, null, includeVisual);
        } catch (e) {
            return root.interactionError(action, before, "exception", String(e), includeVisual);
        }
    }

    // ── IPC entry points ─────────────────────────────────

    function interact(action, arg) {
        const payload = root.parseInteractionArg(arg);
        payload.action = String(action || payload.action || "");
        const includeVisual = !!payload.visual;
        const before = root.interactionState(includeVisual);
        if (payload._parseError)
            return root.interactionError(payload.action || "parse", before, "invalid_json", payload._parseError, includeVisual);
        return root.performInteraction(payload.action, payload, before, includeVisual);
    }

    function interactJson(payloadStr) {
        const payload = root.parseInteractionArg(payloadStr);
        const includeVisual = !!payload.visual;
        const before = root.interactionState(includeVisual);
        if (payload._parseError)
            return root.interactionError("parse", before, "invalid_json", payload._parseError, includeVisual);
        const action = String(payload.action || "");
        return root.performInteraction(action, payload, before, includeVisual);
    }

    anchors {
        top: true
        left: true
        right: true
        bottom: true
    }

    visible: false
    focusable: true
    color: "transparent"

    Timer {
        id: closeTimer

        interval: Config.motion.medium
        repeat: false
        onTriggered: root.finishClose()
    }

    Component.onCompleted: {
        if (WlrLayershell)
            WlrLayershell.layer = WlrLayer.Overlay;
        controller.resultView = resultViewAdapter;
    }

    QtObject {
        id: resultViewAdapter

        function itemAt(index) {
            return resultsList.itemAtIndex(index);
        }
    }

    Visual.LauncherCoordinatorAdapter {
        id: coordinatorAdapter
        controller: root.controller
        coordinator: transitionCoordinator
    }

    Animations.TransitionListCoordinator {
        id: transitionCoordinator
        rowSpacing: Config.spacing.itemStack
    }

    function visualContextKey() {
        return (root.backends || []).map(function(backend) {
            return backend ? backend.backendId || "" : "";
        }).join("|");
    }

    function applyVisualSnapshot() {
        coordinatorAdapter.applySnapshot({
            inputText: controller.query,
            contextKey: root.visualContextKey(),
            reason: "query"
        });
    }

    function visualMetrics() {
        const items = [];
        if (resultsList) {
            for (let i = 0; i < transitionCoordinator.model.count; i += 1) {
                const row = transitionCoordinator.model.get(i);
                const delegate = resultsList.itemAtIndex(row.rank);
                items.push({
                    modelIndex: i,
                    key: row.key,
                    rank: row.rank,
                    targetRank: row.targetRank,
                    phase: row.phase,
                    x: delegate ? delegate.x : 0,
                    y: delegate ? delegate.y : row.targetY,
                    targetY: row.targetY,
                    width: delegate ? delegate.width : 0,
                    height: delegate ? delegate.height : row.visualHeight,
                    targetHeight: row.targetHeight,
                    measuredHeight: row.measuredHeight,
                    opacity: delegate ? delegate.opacity : row.targetOpacity,
                    scale: delegate ? delegate.scale : row.targetScale,
                    reveal: delegate ? (row.targetHeight > 0 ? delegate.height / row.targetHeight : 0) : 0
                });
            }
        }

        const cardGeom = card ? { x: card.x, y: card.y, width: card.width, height: card.height } : {};
        const inputGeom = input ? { x: input.x, y: input.y, width: input.width, height: input.height } : {};
        const frameGeom = resultsFrame ? { x: resultsFrame.x, y: resultsFrame.y, width: resultsFrame.width, height: resultsFrame.height, targetHeight: resultsFrame.targetHeight } : {};
        const listGeom = resultsList ? { x: resultsList.x, y: resultsList.y, width: resultsList.width, height: resultsList.height, contentHeight: resultsList.contentHeight, contentY: resultsList.contentY } : {};

        return {
            query: controller.query || "",
            resultsCount: controller.results.length,
            selectedIndex: controller.selectedIndex,
            card: cardGeom,
            input: inputGeom,
            resultsFrame: frameGeom,
            resultsList: listGeom,
            items: items
        };
    }

    HyprlandFocusGrab {
        id: focusGrab
        windows: [root]
        onCleared: {
            if (root.visible)
                root.close();
        }
    }

    LauncherState {
        id: launchState
        features: root.features
        actionExtensions: root.actionExtensions
        dashboardNavigation: root.dashboardNavigation
        sessionCommands: root.sessionCommands
        applicationEntries: root.applicationEntries
        shellScreenState: root.shellScreenState
        presented: root.visible && !root.closing
        maxResults: root.visibleResultRows
        maxResultsPerBackend: root.maxResultsPerBackend
        runScreenshot: command => root.queueScreenshot(command)
        onApplicationRequested: (command, desktopId) => root.applicationRequested(command, desktopId)
    }

    Connections {
        target: root.controller
        function onQueryReplacementRequested(text) {
            input.text = text;
            input.forceActiveFocus();
            input.cursorPosition = input.text.length;
        }
    }

    Connections {
        target: root.controller.actions
        function onDismissRequested() { root.close(); }
    }

    State.LauncherKeyRouter {
        id: keyboard
        controller: root.controller
        onClearRequested: root.clearLauncherQuery()
        onCloseRequested: root.close()
        onActivateRequested: alternate => root.applyActivationClose(root.activateSelectedCore(alternate))
        onContextInteractionRequested: (key, qtKey, modifiers) => root.altInteractCore(key, qtKey, modifiers)
        onActionMenuRequested: root.controller.actions.toggleActionMenu("actions")
        onCopyRequested: extended => root.controller.actions.copySelected(extended)
    }

    MouseArea {
        anchors.fill: parent
        onClicked: root.close()
    }

    UI.Surface {
        id: card
        objectName: "launcherWindowSurface"
        contentInset: Config.spacing.launcherInset
        // Search and root results share one radius, capped by the search
        // field's fixed height, not by the number or height of results.
        readonly property real resultRadius: Math.min(Config.styling.shapeRadius, content.searchHeight / 2)
        property real revealOffset: root.launcherRevealed ? 0 : -Config.spacing.sm
        readonly property real restingTop: Math.max(Config.spacing.xxl, root.height * 0.16)

        width: Math.min(640, Math.max(360, root.width * 0.42))
        height: content.implicitHeight + contentInset * 2
        opacity: root.launcherRevealed ? 1 : 0
        anchors.top: parent.top
        anchors.topMargin: restingTop + revealOffset
        anchors.horizontalCenter: parent.horizontalCenter
        color: Config.controlTones.window
        border.color: Config.styling.bg4
        border.width: 1
        radius: resultRadius > 0 ? resultRadius + contentInset : 0
        clip: true

        Animations.PanelBehavior on opacity {
        }

        Animations.PanelBehavior on revealOffset {
        }

        Visual.LauncherContents {
            id: content
            enabled: root.visible && !root.closing
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: card.contentInset
            cornerSurface: card
            controller: root.controller
            resultTransitions: transitionCoordinator
            resultDelegate: root.resultDelegate
            rowHeight: root.rowHeight
            iconSize: root.iconSize
            visibleResultRows: root.visibleResultRows
            maximumHeight: root.height - card.restingTop - 2 * card.contentInset - Config.spacing.xxl
            inputFocused: root.visible && !root.closing
            showSubtitles: root.showSubtitles
            showActionHint: root.showActionHint
            showEvidence: root.showEvidence
            onInputKey: (event, hasSelection) => { if (keyboard.handle(event, input.length, hasSelection)) event.accepted = true; }
            onQueryEdited: text => controller.updateQuery(text)
            onSnapshotRequested: root.applyVisualSnapshot()
            onCloseRequested: root.close()
        }
    }

    Component {
        id: defaultResultDelegate
        Delegates.DefaultResultDelegate {
            cornerOf: card
            extensions: root.actionExtensions
        }
    }
}
