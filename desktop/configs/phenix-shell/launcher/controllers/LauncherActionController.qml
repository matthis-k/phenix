import QtQuick
import QtQml
import qs.services
import "../logic/"
import "../../services/domains" as Model

Item {
    readonly property var tracer: Logger.scope("launcher.actions", { category: "launcher" })
    readonly property var prof: Profiler.scope("launcher.actions", { category: "launcher" })
    id: root

    required property Model.FeatureSet features
    required property QtObject sessionCommands
    property var dashboardCommands: null
    property var runScreenshot: null

    property var controller: null
    // Older rows can remain visible during debounce, but never execute.
    readonly property bool canActOnResults: !!controller && controller.acceptsActions && controller.resultsCurrent

    ActivationConfirmation {
        id: confirmHandler
        controller: root.controller
    }

    Connections {
        target: root.controller
        function onQueryRevisionChanged() { confirmHandler.clear(); }
        function onAcceptsActionsChanged() {
            if (!root.controller.acceptsActions)
                confirmHandler.clear();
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
        brightness: root.features.energy.brightness
        audio: root.features.audio
        power: root.features.energy
    }

    LauncherServiceCommands {
        id: serviceCommands
        brightness: root.features.energy.brightness
        audio: root.features.audio
        power: root.features.energy
        network: root.features.network
        vpn: root.features.network.vpn
        bluetooth: root.features.bluetooth
        notifications: root.features.notifications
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

    ControlInteractionController {
        id: controlHandler
        controller: root.controller
        targetResolver: targetResolver
        commandExecutor: commandExecutor
    }

    ResultActionResolver {
        id: resultActionResolver
        controller: root.controller
        actionController: root
        controlHandler: controlHandler
        commandExecutor: commandExecutor
    }

    function recordSuccessfulAction(target, result) {
        if (!target || !result || result.success === false)
            return;
        LauncherUsage.record(target);
    }

    function _activateSelected(shiftPressed) {
        if (!canActOnResults) return false;
        tracer.info("activateSelected", function() { return { shiftPressed: shiftPressed, inTree: root.controller ? root.controller.isInTree() : false }; });
        if (root.controller && root.controller.isInTree()) {
            if (root.controller.currentTreeKey)
                return targetResolver.activateTreeRowByKey(root.controller.currentTreeKey, null);
            return false;
        }

        var result = root.controller ? root.controller.selectedResult() : null;
        if (!result)
            return false;

        return root.activateWithConfirmation(result, function() {
            return root.executeRecipeSlot(result, shiftPressed ? "complete" : "activate");
        });
    }

    readonly property var activateSelected: prof.fn("activateSelected", _activateSelected)

    function _activateWithConfirmation(target, activationFn) {
        if (!canActOnResults) return false;
        if (!target || typeof activationFn !== "function") {
            tracer.debug("activateWithConfirmation", function() { return { reason: !target ? "no target" : "activationFn not function" }; });
            return false;
        }
        var check = confirmHandler.checkActivation(target);
        if (!check.confirmed) {
            tracer.debug("activateWithConfirmation", function() { return { action: "needsConfirm", targetId: target.id || target.nodeId || "" }; });
            return false;
        }

        tracer.info("activateWithConfirmation", function() { return { targetId: target.id || target.nodeId || "" }; });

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

    function completeSelected() {
        if (!canActOnResults) return false;
        var result = root.controller ? root.controller.selectedResult() : null;
        if (!result) {
            tracer.debug("completeSelected", function() { return { reason: "no result" }; });
            return false;
        }
        tracer.info("completeSelected", function() { return { title: result.title, source: result.source || result.backendId }; });
        return root.executeRecipeSlot(result, "complete");
    }

    function _activateResult(result, action) {
        if (!canActOnResults) return false;
        if (!result || !action) {
            tracer.debug("activateResult", function() { return { reason: !result ? "no result" : "no action" }; });
            return false;
        }

        tracer.info("activateResult", function() { return { resultId: result.id || result.nodeId || "", actionId: action.id || "" }; });
        if (result.metadata && result.metadata.replaceQuery) {
            var editResult = commandExecutor.execute({
                kind: "edit-query",
                args: { from: "metadata.replaceQuery" }
            }, result);
            return editResult.success;
        }

        var confirmationTarget = Object.assign({}, result, {
            risk: action.risk || result.risk,
            dangerous: !!(action.dangerous || result.dangerous)
        });
        return root.activateWithConfirmation(confirmationTarget, function() {
            var commandResult = commandExecutor.execute({
                kind: "activate",
                args: { action: action.id || "default" }
            }, result);
            root.recordSuccessfulAction(result, commandResult);
            return commandResult.success;
        });
    }

    readonly property var activateResult: prof.fn("activateResult", _activateResult)

    function _executeRecipeSlot(target, slotName) {
        if (!canActOnResults) return { close: false, closeRequested: false, success: false, error: "stale-results" };
        if (!target) {
            tracer.debug("executeRecipeSlot", function() { return { reason: "no target" }; });
            return { close: false, success: false, error: "missing-target" };
        }
        var recipe = RecipeResolver.effectiveRecipe(target, slotName || "activate", {});
        var recipeResult = commandExecutor.executeRecipe(recipe, target);
        root.recordSuccessfulAction(target, recipeResult);
        tracer.trace("executeRecipeSlot", function() { return { slot: slotName, targetId: target.id || target.nodeId || "", close: recipeResult.close, success: recipeResult.success }; });
        return recipeResult;
    }

    readonly property var executeRecipeSlot: prof.fn("executeRecipeSlot", _executeRecipeSlot)

    function applyIntent(result, intent) {
        return legacyIntentExecutor.applyIntent(result, intent);
    }

    function activateResultAction(result, actionId) {
        if (!canActOnResults) return false;
        return resultActionResolver.activateResultAction(result, actionId);
    }

    function adjustSelectedValue(delta) {
        if (!canActOnResults) return false;
        return controlHandler.adjustSelectedValue(delta);
    }

    function toggleSelectedMute() {
        if (!canActOnResults) return false;
        return controlHandler.toggleSelectedMute();
    }

    function refreshSwitchResult(result, action) {
        controlHandler.refreshSwitchResult(result, action);
    }

    function activateTreeRowByKey(key, actionId) {
        if (!canActOnResults) return false;
        return targetResolver.activateTreeRowByKey(key, actionId);
    }

    function treeActivateCurrent() {
        if (!canActOnResults) return false;
        return targetResolver.treeActivateCurrent();
    }

    function runRecipe(recipe, target) {
        if (!canActOnResults) return { close: false, closeRequested: false, success: false, error: "stale-results" };
        if (!recipe || !target) {
            tracer.debug("runRecipe", function() { return { reason: !recipe ? "no recipe" : "no target" }; });
            return { close: false, success: false, error: !recipe ? "missing-recipe" : "missing-target" };
        }
        tracer.trace("runRecipe", function() { return { recipeLen: recipe.length, targetId: target.id || target.nodeId || "" }; });
        var result = commandExecutor.executeRecipe(recipe, target);
        root.recordSuccessfulAction(target, result);
        return result;
    }

    function runRecipeSlot(slotName) {
        var target = root.selectedActionTarget();
        if (!target)
            return { close: false, success: false, error: "missing-target" };

        var recipe = root.effectiveRecipeForTarget(target, slotName);
        if (!recipe || recipe.length === 0)
            return { close: false, success: false, error: "missing-recipe" };

        return root.runRecipe(recipe, target);
    }

    function runInteractionForKey(keyName) {
        var target = root.selectedActionTarget();
        if (!target) {
            tracer.debug("runInteractionForKey", function() { return { key: keyName, reason: "no target" }; });
            return { close: false, success: false, error: "missing-target" };
        }

        var interactions = root.effectiveInteractionsForTarget(target);
        if (!interactions || !interactions[keyName]) {
            tracer.debug("runInteractionForKey", function() { return { key: keyName, reason: "no matching interaction" }; });
            return { close: false, success: false, error: "missing-interaction" };
        }

        tracer.info("runInteractionForKey", function() { return { key: keyName, targetId: target.id || target.nodeId || "" }; });
        return root.runRecipe(interactions[keyName].recipe, target);
    }

    function effectiveRecipeForTarget(target, slotName) {
        return RecipeResolver.effectiveRecipe(target, slotName, {
            parentInteractions: target.interactions || {}
        });
    }

    function effectiveInteractionsForTarget(target) {
        return RecipeResolver.effectiveInteractions(target, {
            parentInteractions: null
        });
    }

    function _legacyApplyIntent(result, intent) {
        return root.applyIntent(result, intent);
    }

    function activateSelectedFromInteraction(shiftPressed) {
        if (!canActOnResults) return { close: false, closeRequested: false, success: false, error: "stale-results" };
        if (shiftPressed && root.controller && root.controller.navigation && root.controller.navigation.isInTree())
            return { close: root.controller.navigation.treeToggleSelected(), closeRequested: false };
        return root._handleActivationWithConfirm();
    }

    function _handleActivationWithConfirm() {
        tracer.info("_handleActivationWithConfirm", function() { return {}; });
        if (root.controller && root.controller.isInTree()) {
            if (root.controller.currentTreeKey)
                return { close: targetResolver.activateTreeRowByKey(root.controller.currentTreeKey, null), closeRequested: false };
            return { close: false, success: false };
        }

        var result = root.controller ? root.controller.selectedResult() : null;
        if (!result)
            return { close: false, success: false };

        var activationResult = root.activateWithConfirmation(result, function() {
            var recipeResult = root.runRecipeSlot("activate");
            return { close: recipeResult.close, closeRequested: recipeResult.close, success: recipeResult.success };
        });
        return activationResult || { close: false, closeRequested: false, success: false };
    }

    function selectedActionTarget() {
        return canActOnResults ? targetResolver.selectedActionTarget() : null;
    }
}
