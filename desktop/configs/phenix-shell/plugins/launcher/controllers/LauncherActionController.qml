import QtQuick
import QtQml
import qs.services
import "../logic/"

Item {
    readonly property var tracer: Logger.scope("launcher.actions", { category: "launcher" })
    readonly property var prof: Profiler.scope("launcher.actions", { category: "launcher" })
    id: root

    property var actionExtensions: []
    required property QtObject sessionCommands
    property var dashboardCommands: null
    property var runScreenshot: null

    property var controller: null
    readonly property bool canActOnResults: !!controller && controller.acceptsActions && controller.resultsCurrent
    property bool actionMenuOpen: false
    property string actionMenuMode: ""
    property string actionMenuSelectedId: ""
    property string actionMenuTargetKey: ""
    property int interactionRevision: 0

    signal dismissRequested()

    // The selected row's actions that have a place in its strip, and the chosen one.
    readonly property var strip: {
        root.controller?.results;
        const target = root.controller?.activeNodeKey ? targetResolver.targetForKey(root.controller.activeNodeKey) : null;
        return (target?.actions || []).filter(action => action.strip);
    }
    readonly property int stripIndex: Math.min(root.controller?.selectedActionIndex ?? 0, Math.max(0, root.strip.length - 1))

    // An action that needs a text first: { key, actionId, text, selected, hint }.
    // The row shows a field for it.
    property var question: null

    function moveInStrip(delta) {
        if (!root.strip.length)
            return false;
        root.controller.selectedActionIndex = Math.max(0, Math.min(root.strip.length - 1, root.stripIndex + delta));
        return true;
    }

    function runStripAction(index) {
        const action = root.strip[index];
        const target = root.selectedActionTarget();
        if (!action || !target)
            return root.outcome(false, false, "missing-action");
        // The row may offer something else afterwards, so nothing stays chosen.
        root.controller.selectedActionIndex = 0;
        return root._activateResultAction(target, action.id);
    }

    function answer(text) {
        const asked = root.question;
        root.question = null;
        const target = asked ? root.targetForKey(asked.key) : null;
        if (!target || !text.trim())
            return root.outcome(false, false, "missing-answer");
        const actions = target.actions.map(action => action.id !== asked.actionId ? action
            : Object.assign({}, action, { ask: null, payload: Object.assign({}, action.payload, { answer: text }) }));
        const answered = Object.assign({}, target, { actions });
        return root.dispatchBinding(answered, root.bindingForAction(answered, asked.actionId, {}));
    }

    readonly property var actionMenuSections: {
        root.interactionRevision;
        root.actionMenuMode;
        if (root.controller) {
            root.controller.activeNodeKey;
            root.controller.selectedIndex;
            root.controller.resultsQuery;
            root.controller.results;
        }
        return root.buildActionMenuSections();
    }

    ActivationConfirmation {
        id: confirmHandler
        controller: root.controller
    }

    Connections {
        target: root.controller
        function onQueryRevisionChanged() { confirmHandler.clear(); root.closeActionMenu(); root.question = null; }
        function onActiveNodeKeyChanged() {
            if (root.question && root.controller.activeNodeKey && root.question.key !== root.controller.activeNodeKey)
                root.question = null;
            if (root.actionMenuOpen && root.actionMenuTargetKey
                    && root.actionMenuTargetKey !== root.controller.activeNodeKey)
                root.closeActionMenu();
        }
        function onAcceptsActionsChanged() {
            if (!root.controller.acceptsActions) {
                confirmHandler.clear();
                root.closeActionMenu();
                root.question = null;
            }
        }
    }

    property alias pendingConfirmId: confirmHandler.pendingConfirmId
    property alias pendingConfirmTimeoutMs: confirmHandler.pendingConfirmTimeoutMs

    SelectedTargetResolver {
        id: targetResolver
        controller: root.controller
    }

    LegacyIntentExecutor {
        id: legacyIntentExecutor
        controller: root.controller
        actionController: root
    }

    LauncherRuntimePort {
        id: runtimePort
        controller: root.controller
    }

    LauncherControlPort {
        id: controlPort
        extensions: root.actionExtensions
    }

    LauncherServiceCommands {
        id: serviceCommands
        extensions: root.actionExtensions
        session: root.sessionCommands
        dashboard: root.dashboardCommands
        runScreenshot: root.runScreenshot
    }

    CommandExecutor {
        id: commandExecutor
        runtime: runtimePort
        controlPort: controlPort
        serviceCommands: serviceCommands
        legacyIntentExecutor: legacyIntentExecutor
    }

    Timer {
        id: refreshTimer
        interval: 40
        repeat: false
        onTriggered: {
            if (!root.controller || !root.controller.acceptsActions)
                return;
            if (typeof root.controller.searchRequested === "function" && root.controller.query)
                root.controller.searchRequested(root.controller.query, root.controller.generation);
        }
    }

    function scheduleRefresh() {
        refreshTimer.restart();
    }

    function selectedActionTarget() {
        return root.canActOnResults ? targetResolver.selectedActionTarget() : null;
    }

    function targetForKey(key) {
        if (!key)
            return null;
        return targetResolver.targetForKey(key);
    }

    function liveTarget(target) {
        if (!target)
            return null;
        if (root.controller && typeof root.controller.rowKey === "function") {
            var key = root.controller.rowKey(target);
            if (key) {
                var live = targetResolver.targetForKey(key);
                if (live)
                    return live;
            }
        }
        return target;
    }

    function actionById(target, actionId) {
        if (!target || !actionId)
            return null;
        if (target.switchActions && target.switchActions[actionId])
            return target.switchActions[actionId];
        var actions = target.actions || [];
        for (var i = 0; i < actions.length; i += 1) {
            if (actions[i] && actions[i].id === actionId)
                return actions[i];
        }
        return null;
    }

    function confirmationTargetFor(target, binding) {
        var action = binding && binding.actionId ? root.actionById(target, binding.actionId) : null;
        if (!action)
            return target;
        return Object.assign({}, target, {
            risk: action.risk || target.risk,
            dangerous: !!(action.dangerous || target.dangerous)
        });
    }

    function recordSuccessfulAction(target, result) {
        if (!target || !result || result.success === false)
            return;
        if (result.bindingKind === "control")
            return;
        if (result.record === false)
            return;
        LauncherUsage.record(target);
    }

    function _activateWithConfirmation(target, activationFn) {
        if (!root.canActOnResults)
            return false;
        if (!target || typeof activationFn !== "function") {
            tracer.debug("activateWithConfirmation", function() { return { reason: !target ? "no target" : "activationFn not function" }; });
            return false;
        }
        var check = confirmHandler.checkActivation(target);
        if (!check.confirmed) {
            tracer.debug("activateWithConfirmation", function() { return { action: "needsConfirm", targetId: target.id || target.nodeId || "" }; });
            return false;
        }
        if (root.controller)
            root.controller.confirmationSatisfied = true;
        try {
            return activationFn();
        } finally {
            if (root.controller)
                root.controller.confirmationSatisfied = false;
        }
    }

    readonly property var activateWithConfirmation: prof.fn("activateWithConfirmation", _activateWithConfirmation)

    function requiresConfirm(activation) {
        return confirmHandler.requiresConfirm(activation);
    }

    function outcome(success, close, error, binding, extra) {
        var out = {
            success: success === true,
            close: close === true,
            closeRequested: close === true,
            error: error || "",
            bindingId: binding ? binding.id || "" : "",
            bindingKind: binding ? binding.kind || "" : "",
            actionId: binding ? binding.actionId || "" : ""
        };
        if (extra) {
            for (var key in extra) {
                if (Object.prototype.hasOwnProperty.call(extra, key))
                    out[key] = extra[key];
            }
        }
        return out;
    }

    function dispatchBinding(target, binding) {
        if (!root.canActOnResults)
            return root.outcome(false, false, "stale-results", binding);
        if (!target || !binding)
            return root.outcome(false, false, "missing-binding", binding);
        if (binding.enabled === false)
            return root.outcome(false, false, "binding-disabled", binding);

        if (binding.kind === "ui")
            return root.handleUiBinding(target, binding);

        const ask = root.actionById(target, binding.actionId)?.ask;
        if (ask) {
            root.question = Object.assign({ key: root.controller.rowKey(target), actionId: binding.actionId }, ask);
            return root.outcome(true, false, "", binding, { record: false });
        }

        var recipe = binding.recipe || [];
        if (!recipe.length)
            return root.outcome(false, false, "missing-recipe", binding);

        tracer.info("dispatchBinding", function() {
            return {
                targetId: target.id || target.nodeId || "",
                bindingId: binding.id || "",
                actionId: binding.actionId || "",
                recipeLength: recipe.length
            };
        });

        var confirmTarget = root.confirmationTargetFor(target, binding);
        var result = root._activateWithConfirmation(confirmTarget, function() {
            var commandResult = commandExecutor.executeRecipe(recipe, target);
            return root.outcome(commandResult.success, commandResult.close, commandResult.error, binding);
        });
        if (result === false)
            return root.outcome(false, false, "confirmation-required", binding, { needsConfirm: true });

        if (result.success && binding.kind !== "control")
            root.recordSuccessfulAction(target, result);
        if (result.success && result.close)
            root.dismissRequested();
        return result;
    }

    function bindingForAction(target, actionId, options) {
        if (!target || !actionId)
            return null;
        options = options || {};
        var resolution = InteractionResolver.resolve(target, options);
        if (resolution.byId[actionId])
            return resolution.byId[actionId];

        var action = root.actionById(target, actionId);
        if (!action && resolution.primary && resolution.primary.actionId === actionId)
            return resolution.primary;
        if (!action) {
            var actions = target.actions || [];
            for (var i = 0; i < actions.length; i += 1) {
                if (actions[i] && actions[i].id === actionId) {
                    action = actions[i];
                    break;
                }
            }
        }
        if (!action)
            return null;
        return InteractionResolver.registerActionBindingFor(target, action, { preferId: false });
    }

    function dispatchBindingById(target, bindingId) {
        if (!target || !bindingId)
            return root.outcome(false, false, "missing-binding");
        var binding = root.bindingForAction(target, bindingId);
        if (!binding)
            return root.outcome(false, false, "missing-interaction");
        return root.dispatchBinding(target, binding);
    }

    function dispatchActionByKey(key, actionId) {
        var target = root.targetForKey(key) || root.selectedActionTarget();
        if (!target)
            return false;
        return root.activateResultAction(target, actionId);
    }

    function activateTarget(target, alternate) {
        if (!root.canActOnResults)
            return root.outcome(false, false, "stale-results");
        if (!target)
            return root.outcome(false, false, "missing-target");
        var resolution = InteractionResolver.resolve(target, {});
        var binding = alternate ? resolution.secondary : resolution.primary;
        if (!binding)
            return root.outcome(false, false, alternate ? "unsupported-secondary" : "unsupported-action");
        return root.dispatchBinding(target, binding);
    }

    function targetIsSelectable(target) {
        if (!target)
            return false;
        if (root.controller && root.controller.navigation &&
                typeof root.controller.navigation.isRowSelectable === "function")
            return root.controller.navigation.isRowSelectable(target);
        return target.selectable !== false;
    }

    function activateByKey(key, alternate) {
        var target = key ? root.targetForKey(key) : root.selectedActionTarget();
        if (key && !root.targetIsSelectable(target))
            return root.outcome(false, false, "unselectable-target");
        return root.activateTarget(target, !!alternate);
    }

    function _activateSelected(shiftPressed) {
        if (!root.canActOnResults)
            return root.outcome(false, false, "stale-results");
        tracer.info("activateSelected", function() {
            return { shiftPressed: shiftPressed, inTree: root.controller ? root.controller.isInTree() : false };
        });
        if (!shiftPressed && root.stripIndex > 0)
            return root.runStripAction(root.stripIndex);
        var target = root.selectedActionTarget();
        return root.activateTarget(target, !!shiftPressed);
    }

    readonly property var activateSelected: prof.fn("activateSelected", _activateSelected)

    function activateSelectedFromInteraction(shiftPressed) {
        if (!root.canActOnResults)
            return root.outcome(false, false, "stale-results");
        return root._activateSelected(shiftPressed);
    }

    function _handleActivationWithConfirm() {
        tracer.info("_handleActivationWithConfirm", function() { return {}; });
        return root.activateSelectedFromInteraction(false);
    }

    function completeSelected() {
        if (!root.canActOnResults)
            return root.outcome(false, false, "stale-results");
        var target = root.selectedActionTarget();
        if (!target)
            return root.outcome(false, false, "missing-target");
        tracer.info("completeSelected", function() { return { title: target.title, source: target.source || target.backendId }; });
        return root.executeRecipeSlot(target, "complete");
    }

    function _activateResult(result, action) {
        if (!root.canActOnResults)
            return false;
        var target = root.liveTarget(result);
        if (!target || !action)
            return false;
        var actionId = typeof action === "string" ? action : action.id || "";
        var outcome = root.activateResultAction(target, actionId);
        return !!(outcome && outcome.success);
    }

    readonly property var activateResult: prof.fn("activateResult", _activateResult)

    function _activateResultAction(result, actionId) {
        if (!root.canActOnResults)
            return root.outcome(false, false, "stale-results");
        var target = root.liveTarget(result);
        if (!target || !actionId)
            return root.outcome(false, false, !target ? "missing-target" : "missing-action");
        var binding = root.bindingForAction(target, actionId, {});
        if (!binding)
            return root.outcome(false, false, "missing-action");
        return root.dispatchBinding(target, binding);
    }

    function activateResultAction(result, actionId) {
        var dispatchResult = root._activateResultAction(result, actionId);
        return !!(dispatchResult && dispatchResult.success);
    }

    function runRecipe(recipe, target) {
        if (!root.canActOnResults)
            return root.outcome(false, false, "stale-results");
        if (!recipe || !target)
            return root.outcome(false, false, !recipe ? "missing-recipe" : "missing-target");
        var binding = {
            id: "recipe",
            label: "",
            kind: "action",
            recipe: CommandSpec.normalizeRecipe(recipe),
            dismiss: "keep",
            source: "recipe"
        };
        return root.dispatchBinding(target, binding);
    }

    function _executeRecipeSlot(target, slotName) {
        if (!root.canActOnResults)
            return root.outcome(false, false, "stale-results");
        if (!target)
            return root.outcome(false, false, "missing-target");
        if (slotName === "activate")
            return root.activateTarget(target, false);
        if (slotName === "secondary")
            return root.activateTarget(target, true);
        var recipe = RecipeResolver.effectiveRecipe(target, slotName || "activate", {});
        if (!recipe || recipe.length === 0)
            return root.outcome(true, false, "");
        var binding = {
            id: slotName || "activate",
            label: "",
            kind: "action",
            recipe: recipe,
            dismiss: "keep",
            source: "recipe"
        };
        return root.dispatchBinding(target, binding);
    }

    readonly property var executeRecipeSlot: prof.fn("executeRecipeSlot", _executeRecipeSlot)

    function runRecipeSlot(slotName) {
        var target = root.selectedActionTarget();
        if (!target)
            return root.outcome(false, false, "missing-target");
        if (slotName === "activate" || slotName === "secondary")
            return root.activateTarget(target, slotName === "secondary");
        var recipe = RecipeResolver.effectiveRecipe(target, slotName, {});
        if (!recipe || recipe.length === 0)
            return root.outcome(false, false, "missing-recipe");
        return root.runRecipe(recipe, target);
    }

    function adjustTargetValue(target, delta, coarse) {
        if (!root.canActOnResults)
            return false;
        if (!target)
            return false;
        var id = delta < 0
            ? (coarse ? "coarse-decrease" : "decrease")
            : (coarse ? "coarse-increase" : "increase");
        var resolution = InteractionResolver.resolve(target, {});
        var binding = resolution.byId[id];
        if (!binding) {
            var control = target.control;
            if (control && control.kind === "slider") {
                binding = {
                    id: id,
                    kind: "control",
                    recipe: CommandSpec.normalizeRecipe([["adjust-control", { delta: delta < 0 ? -1 : 1, coarse: !!coarse }]]),
                    dismiss: "keep"
                };
            } else if (target.switchActions) {
                binding = {
                    id: id,
                    kind: "control",
                    recipe: CommandSpec.normalizeRecipe([["adjust-control", { delta: delta < 0 ? -1 : 1, coarse: !!coarse }]]),
                    dismiss: "keep"
                };
            }
        }
        if (!binding)
            return false;
        var result = root.dispatchBinding(target, binding);
        return !!(result && result.success);
    }

    function adjustSelectedValue(delta, coarse) {
        return root.adjustTargetValue(root.selectedActionTarget(), Number(delta || 0), !!coarse);
    }

    function adjustByKey(key, delta, coarse) {
        return root.adjustTargetValue(root.targetForKey(key), Number(delta || 0), !!coarse);
    }

    function setControlValueForTarget(target, value) {
        if (!root.canActOnResults || !target)
            return false;
        var binding = {
            id: "set-control",
            label: "Set value",
            shortcut: "",
            chord: null,
            recipe: CommandSpec.normalizeRecipe([["set-control", { value: Number(value) }]]),
            dismiss: "keep",
            indicator: false,
            group: "control",
            kind: "control",
            enabled: true,
            source: "pointer"
        };
        var result = root.dispatchBinding(target, binding);
        return !!(result && result.success);
    }

    function setControlByKey(key, value) {
        var target = root.targetForKey(key);
        return root.setControlValueForTarget(target, value);
    }

    function setControlSelected(value) {
        return root.setControlValueForTarget(root.selectedActionTarget(), value);
    }

    function toggleTarget(target) {
        if (!root.canActOnResults || !target)
            return false;
        var resolution = InteractionResolver.resolve(target, {});
        var binding = resolution.byId["mute-toggle"] || resolution.primary;
        if (!binding)
            return false;
        if (target.switchActions && resolution.byId["mute-toggle"] && !target.control) {
            binding = {
                id: "toggle-switch",
                label: "Toggle",
                shortcut: "Enter",
                chord: { key: "return", alt: false, ctrl: false, shift: false },
                recipe: CommandSpec.normalizeRecipe([["toggle-control"]]),
                dismiss: "keep",
                indicator: true,
                group: "primary",
                kind: "control",
                enabled: true,
                source: "pointer"
            };
        }
        var result = root.dispatchBinding(target, binding);
        return !!(result && result.success);
    }

    function toggleByKey(key) {
        return root.toggleTarget(root.targetForKey(key));
    }

    function toggleSelectedMute() {
        return root.toggleTarget(root.selectedActionTarget());
    }

    function toggleSelectedSwitch() {
        return root.toggleSelectedMute();
    }

    function refreshSwitchResult(target, action) {
        if (!root.controller || !target)
            return false;
        var key = typeof root.controller.rowKey === "function" ? root.controller.rowKey(target) : (target.id || target.nodeId || "");
        if (!key)
            return false;
        var declaration = action && action.state !== undefined
            ? action.state
            : action && action.payload && action.payload.state !== undefined
                ? action.payload.state
                : action && action.payload && action.payload.enabled !== undefined
                    ? action.payload.enabled
                    : undefined;
        var previous = target.switchState;
        var next;
        if (declaration === true || declaration === false)
            next = declaration;
        else if (declaration === null || !action || action.id === "toggle" || action.role === "toggle")
            next = !(previous === true);
        else if (action.id === "on" || action.role === "on")
            next = true;
        else if (action.id === "off" || action.role === "off")
            next = false;
        else
            next = previous;
        if (next === undefined || next === null)
            return false;
        var patched = root.controller.navigation && typeof root.controller.navigation.patchRow === "function"
            ? root.controller.navigation.patchRow(key, { switchState: next })
            : false;
        if (!patched)
            return false;
        return true;
    }

    function refreshControlResult(target, value) {
        if (!root.controller || !target || !target.control)
            return false;
        return runtimePort.refreshControlResult(target, value);
    }

    function dispatchContextKey(keyName, modifiers, qtKey) {
        var target = root.selectedActionTarget();
        if (!target)
            return root.outcome(false, false, "missing-target");
        var mods = modifiers;
        if (mods === undefined || mods === null)
            mods = Qt.AltModifier;
        var binding = InteractionResolver.contextBinding(target, keyName, mods, {});
        if (!binding)
            return root.outcome(false, false, "missing-interaction");
        tracer.info("dispatchContextKey", function() {
            return {
                key: keyName,
                qtKey: qtKey === undefined ? null : qtKey,
                targetId: target.id || target.nodeId || "",
                bindingId: binding.id || ""
            };
        });
        return root.dispatchBinding(target, binding);
    }

    function copySelected(extended) {
        var target = root.selectedActionTarget();
        if (!target)
            return root.outcome(false, false, "missing-target");
        var resolution = InteractionResolver.resolve(target, {});
        var binding = extended
            ? (resolution.byId["copy-extended"] || resolution.byId["copy-command"])
            : null;
        if (!extended) {
            binding = resolution.byId["copy"] || resolution.byId["copy-result"];
            if (!binding) {
                var actions = target.actions || [];
                for (var i = 0; i < actions.length; i += 1) {
                    if (actions[i] && actions[i].role === "copy") {
                        binding = InteractionResolver.registerActionBindingFor(target, actions[i], { id: "copy" });
                        break;
                    }
                }
            }
        }
        if (!binding)
            return root.outcome(false, false, "missing-copy");
        return root.dispatchBinding(target, binding);
    }

    function contextualTab(backward) {
        if (!root.canActOnResults)
            return root.outcome(false, false, "stale-results");
        var target = root.selectedActionTarget();
        if (!target)
            return root.outcome(true, false, "");
        if (!backward && target.metadata?.completion)
            return root.runRecipe(RecipeResolver.effectiveRecipe(target, "complete", {}), target);
        if (root.controller && root.controller.navigation) {
            if (backward) {
                if (root.controller.navigation.isInTree()) {
                    var parentIndex = root.controller.selectedIndex;
                    if (parentIndex >= 0 && typeof root.controller.navigation.selectRoot === "function" &&
                            root.controller.navigation.selectRoot(parentIndex))
                        return root.outcome(true, false, "");
                    root.controller.navigation.exitTree();
                    return root.outcome(true, false, "");
                }
                if (target.children && target.children.length > 0 && typeof root.controller.navigation.toggleCollapseResultTree === "function") {
                    root.controller.navigation.toggleCollapseResultTree();
                    return root.outcome(true, false, "");
                }
                root.controller.navigation.moveSelection(-1);
                return root.outcome(true, false, "");
            }
            if (root.controller.navigation.isInTree()) {
                if (typeof root.controller.navigation.treeExpandSelected === "function" &&
                        root.controller.navigation.treeExpandSelected())
                    return root.outcome(true, false, "");
                root.controller.navigation.moveSelection(1);
                return root.outcome(true, false, "");
            }
        }

        // A section that stays open has nothing to expand: go to its first row.
        if (target.alwaysExpanded && target.children && target.children.length > 0 && root.controller?.navigation) {
            root.controller.navigation.moveSelection(1);
            return root.outcome(true, false, "");
        }

        var resolution = InteractionResolver.resolve(target, {});
        var expand = resolution.byId["expand"];
        if (expand) {
            if (expand.kind === "ui")
                return root.openActionMenu("actions") ? root.outcome(true, false, "") : root.outcome(false, false, "missing-expansion");
            return root.dispatchBinding(target, expand);
        }
        if (target.children && target.children.length > 0 && root.controller && root.controller.navigation &&
                typeof root.controller.navigation.toggleExpandResultTree === "function") {
            root.controller.navigation.toggleExpandResultTree();
            return root.outcome(true, false, "");
        }
        if (target.actions && target.actions.length > 1) {
            root.openActionMenu("actions");
            return root.outcome(true, false, "");
        }
        var complete = RecipeResolver.effectiveRecipe(target, "complete", {});
        if (complete && complete.length > 0)
            return root.runRecipe(complete, target);
        if (root.controller && root.controller.navigation)
            root.controller.navigation.moveSelection(backward ? -1 : 1);
        return root.outcome(true, false, "");
    }

    function handleUiBinding(target, binding) {
        if (binding.uiAction === "toggle-action-menu") {
            root.toggleActionMenu("actions");
            return root.outcome(true, false, "", binding);
        }
        if (binding.uiAction === "toggle-shortcut-help") {
            root.toggleActionMenu("help");
            return root.outcome(true, false, "", binding);
        }
        return root.outcome(true, false, "", binding);
    }

    function openActionMenu(mode) {
        var target = root.selectedActionTarget();
        if (!root.canActOnResults || !target)
            return false;
        root.actionMenuMode = mode === "help" ? "help" : "actions";
        root.actionMenuTargetKey = root.controller ? root.controller.rowKey(target) : "";
        root.actionMenuOpen = true;
        root.interactionRevision += 1;
        root.actionMenuSelectedId = root.firstMenuSelectionId();
        return true;
    }

    function closeActionMenu() {
        if (!root.actionMenuOpen)
            return false;
        root.actionMenuOpen = false;
        root.actionMenuMode = "";
        root.actionMenuSelectedId = "";
        root.actionMenuTargetKey = "";
        root.interactionRevision += 1;
        return true;
    }

    function toggleActionMenu(mode) {
        var wanted = mode === "help" ? "help" : "actions";
        if (root.actionMenuOpen && (!mode || root.actionMenuMode === wanted))
            return root.closeActionMenu();
        return root.openActionMenu(wanted);
    }

    function menuTarget() {
        if (root.actionMenuTargetKey)
            return root.targetForKey(root.actionMenuTargetKey) || root.selectedActionTarget();
        return root.selectedActionTarget();
    }

    function buildActionMenuSections() {
        if (!root.actionMenuOpen)
            return [];
        var target = root.menuTarget();
        if (!target)
            return [];
        var resolution = InteractionResolver.resolve(target, {});
        return root.actionMenuMode === "help" ? resolution.help : resolution.menu;
    }

    function menuSelectionRows() {
        var sections = root.actionMenuSections || [];
        var rows = [];
        for (var si = 0; si < sections.length; si += 1) {
            var section = sections[si];
            if (!section || !section.rows)
                continue;
            for (var ri = 0; ri < section.rows.length; ri += 1) {
                var row = section.rows[ri];
                if (row && row.enabled !== false && row.id)
                    rows.push(row);
            }
        }
        return rows;
    }

    function firstMenuSelectionId() {
        var rows = root.menuSelectionRows();
        return rows.length > 0 ? rows[0].id : "";
    }

    function moveActionMenuSelection(delta) {
        if (!root.actionMenuOpen)
            return false;
        var rows = root.menuSelectionRows();
        if (!rows.length)
            return false;
        var index = rows.findIndex(function(row) { return row.id === root.actionMenuSelectedId; });
        var next = index < 0 ? (delta < 0 ? rows.length - 1 : 0) : (index + delta + rows.length) % rows.length;
        root.actionMenuSelectedId = rows[next].id;
        root.interactionRevision += 1;
        return true;
    }

    function activateMenuItem(itemId) {
        var id = itemId || root.actionMenuSelectedId;
        if (!id)
            return root.outcome(false, false, "missing-menu-item");
        var target = root.menuTarget();
        var binding = InteractionResolver.bindingById(target, id, {});
        if (!binding && id !== root.actionMenuSelectedId) {
            root.actionMenuSelectedId = root.firstMenuSelectionId();
            binding = InteractionResolver.bindingById(target, root.actionMenuSelectedId, {});
        }
        if (!binding)
            return root.outcome(false, false, "missing-interaction");
        var result = root.dispatchBinding(target, binding);
        if (result.success && root.actionMenuOpen)
            root.closeActionMenu();
        return result;
    }

    function shortcutHintsFor(target) {
        if (!target)
            return [];
        return InteractionResolver.indicators(target, {});
    }

    function resolveInteractionBindings(target) {
        return InteractionResolver.resolve(target || root.selectedActionTarget(), {});
    }

    function shortcutHintsForKey(key) {
        return root.shortcutHintsFor(root.targetForKey(key));
    }

    function runInteractionForKey(keyName) {
        var target = root.selectedActionTarget();
        if (!target)
            return root.outcome(false, false, "missing-target");
        var binding = InteractionResolver.bindingById(target, keyName, {});
        if (!binding) {
            var interactions = root.effectiveInteractionsForTarget(target);
            if (!interactions || !interactions[keyName])
                return root.outcome(false, false, "missing-interaction");
            return root.runRecipe(interactions[keyName].recipe, target);
        }
        return root.dispatchBinding(target, binding);
    }

    function effectiveRecipeForTarget(target, slotName) {
        return RecipeResolver.effectiveRecipe(target, slotName, {
            parentInteractions: target && target.interactions || {}
        });
    }

    function effectiveInteractionsForTarget(target) {
        return RecipeResolver.effectiveInteractions(target, {
            parentInteractions: null
        });
    }

    function applyIntent(result, intent) {
        return legacyIntentExecutor.applyIntent(result, intent);
    }

    function _legacyApplyIntent(result, intent) {
        return root.applyIntent(result, intent);
    }

    function activateTreeRowByKey(key, actionId) {
        if (!root.canActOnResults)
            return false;
        if (actionId)
            return root.dispatchActionByKey(key, actionId);
        var result = root.activateByKey(key, false);
        return !!(result && result.success);
    }

    function treeActivateCurrent() {
        if (!root.canActOnResults || !root.controller || !root.controller.currentTreeKey)
            return false;
        return root.activateTreeRowByKey(root.controller.currentTreeKey, null);
    }
}
