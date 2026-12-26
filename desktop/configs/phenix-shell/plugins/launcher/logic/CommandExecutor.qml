import QtQml
import qs.services
import "InteractionSemantics.js" as Semantics

// Executes the finite launcher command algebra against narrow injected ports.
QtObject {
    id: root

    required property var runtime
    required property var controlPort
    required property var serviceCommands
    property var legacyIntentExecutor: null

    readonly property var tracer: Logger.scope("launcher.commandExecutor", { category: "launcher" })
    readonly property var prof: Profiler.scope("launcher.commandExecutor", { category: "launcher" })

    function execute(rawCommand, target) {
        var command;
        try {
            command = CommandSpec.normalize(rawCommand);
        } catch (error) {
            root.tracer.error("parseFailed", function() { return { error: String(error) }; });
            return outcome(false, false, "invalid-command");
        }

        root.tracer.trace("execute", function() {
            return {
                kind: command.kind,
                targetId: target && (target.id || target.nodeId) || ""
            };
        });

        switch (command.kind) {
        case "activate":
            return activate(target, command.args);
        case "close":
            return outcome(true, true, "");
        case "edit-query":
            return editQuery(target, command.args);
        case "adjust-control":
            return adjustControl(target, command.args);
        case "set-control":
            return setControl(target, command.args);
        case "toggle-control":
            return activate(target, { action: "default" });
        case "backend-action":
            return backendAction(target, command.args);
        case "run-service":
            return runService(target, command.args);
        case "noop":
            return outcome(true, false, "");
        default:
            return outcome(false, false, "unsupported-command");
        }
    }

    function executeRecipe(recipe, target) {
        var commands;
        try {
            commands = CommandSpec.normalizeRecipe(recipe);
        } catch (error) {
            root.tracer.error("recipeParseFailed", function() { return { error: String(error) }; });
            return outcome(false, false, "invalid-recipe");
        }

        for (var i = 0; i < commands.length; i += 1) {
            var result = root.execute(commands[i], target);
            if (!result.success)
                return outcome(false, false, result.error || "command-failed");
            if (result.close)
                return outcome(true, true, "");
        }
        return outcome(true, false, "");
    }

    function activate(target, args) {
        if (!target)
            return outcome(false, false, "missing-target");

        var action = resolveAction(target, args || {});
        if (!action)
            return outcome(false, false, "missing-action");

        if (!canActivate(target, action))
            return outcome(false, false, "activation-blocked");

        try {
            if (String(target.source || "").indexOf("provider:") === 0) {
                var dispatched = root.runtime.dispatchProviderAction(target, action);
                return outcome(dispatched, false, dispatched ? "" : "provider-action-rejected");
            }
            if (action.intent) {
                if (!root.legacyIntentExecutor)
                    return outcome(false, false, "missing-legacy-intent-port");
                var intentResult = root.legacyIntentExecutor.applyIntent(target, action.intent);
                return outcome(intentResult !== false, false, intentResult === false ? "legacy-intent-failed" : "");
            }

            var result;
            var payload = action.payload || {};
            if (payload.service) {
                var serviceSuccess = root.serviceCommands.execute(payload);
                result = outcome(serviceSuccess, false, serviceSuccess ? "" : "service-command-failed");
            } else {
                var backend = root.runtime.backendFor(target.source || target.backendId);
                if (!backend)
                    return outcome(false, false, "backend-not-found");
                var backendSuccess = backend.activate(target, action);
                if (backendSuccess === false)
                    return outcome(false, false, "backend-activation-unsupported");
                result = outcome(true, false, "");
            }

            if (result.success && target.switchActions && typeof root.runtime.refreshSwitchResult === "function")
                root.runtime.refreshSwitchResult(target, action);
            return result;
        } catch (error) {
            root.tracer.error("activationFailed", function() {
                return {
                    targetId: target.id || target.nodeId || "",
                    actionId: action.id || "",
                    error: String(error)
                };
            });
            return outcome(false, false, String(error));
        }
    }

    function backendAction(target, args) {
        if (!target)
            return outcome(false, false, "missing-target");
        var actionId = String((args && args.actionId) || (args && args.action) || "");
        if (!actionId)
            return outcome(false, false, "missing-action");
        var action = {
            id: actionId,
            label: (args && args.label) || actionId,
            payload: (args && args.payload) || null
        };
        try {
            if (String(target.source || "").indexOf("provider:") === 0) {
                var dispatched = root.runtime.dispatchProviderAction(target, action);
                return outcome(dispatched, false, dispatched ? "" : "provider-action-rejected");
            }
            var backend = root.runtime.backendFor(target.source || target.backendId);
            if (!backend)
                return outcome(false, false, "backend-not-found");
            var activated = backend.activate(target, action);
            return outcome(activated !== false, false, activated !== false ? "" : "backend-activation-unsupported");
        } catch (error) {
            root.tracer.error("backendActionFailed", function() {
                return { targetId: target.id || target.nodeId || "", actionId: actionId, error: String(error) };
            });
            return outcome(false, false, String(error));
        }
    }

    function runService(target, args) {
        if (!args)
            return outcome(false, false, "missing-service-command");
        var payload = args.payload && typeof args.payload === "object" ? args.payload : args;
        if (!payload.service)
            return outcome(false, false, "missing-service-command");
        var success = root.serviceCommands.execute(payload);
        return outcome(success === true, false, success === true ? "" : "service-command-failed");
    }

    function editQuery(target, args) {
        var text = "";
        if (args.mode === "append") {
            var suffix = args.text !== undefined ? args.text : (args.value !== undefined ? args.value : " ");
            text = String(root.runtime.query || "") + String(suffix);
        } else if (args.from === "metadata.replaceQuery" && target && target.metadata) {
            text = target.metadata.replaceQuery || "";
        } else if (typeof args.from === "string" && args.from.indexOf("metadata.") === 0) {
            var field = args.from.slice("metadata.".length);
            if (target && target.metadata && target.metadata[field] !== undefined)
                text = String(target.metadata[field]);
        } else if (args.value !== undefined) {
            text = String(args.value);
        } else if (args.text !== undefined) {
            text = String(args.text);
        }

        if (!text || !root.runtime.replaceQuery(text))
            return outcome(false, false, "missing-query-replacement");
        return outcome(true, false, "");
    }

    function adjustControl(target, args) {
        args = args || {};
        var delta = Number(args.delta || 0);
        if (!target || !isFinite(delta) || delta === 0)
            return outcome(false, false, "invalid-adjustment");

        var control = target.control;
        if (control && control.kind === "slider") {
            var stepOverride = args.coarse ? 20 : (args.step !== undefined ? Number(args.step) : undefined);
            if (stepOverride !== undefined && (!isFinite(stepOverride) || stepOverride <= 0))
                return outcome(false, false, "invalid-step");
            var adjustment = root.controlPort.adjust(control, delta, stepOverride);
            var success = adjustment === true || !!(adjustment && adjustment.success);
            var value = adjustment && adjustment.value !== undefined ? adjustment.value : null;
            if (success && value !== null && value !== undefined && isFinite(Number(value))
                    && typeof root.runtime.refreshControlResult === "function")
                root.runtime.refreshControlResult(target, Number(value));
            return outcome(success, false, success ? "" : "control-command-failed");
        }

        if (target.switchActions) {
            var preferred = delta < 0
                ? ["off", "disable", "decrement", "decrease", "left"]
                : ["on", "enable", "increment", "increase", "right"];
            var action = null;
            for (var i = 0; i < preferred.length; i += 1) {
                action = actionById(target, preferred[i]);
                if (action)
                    break;
            }
            if (!action)
                return outcome(false, false, "missing-action");
            return root.activate(target, { action: action.id });
        }

        return outcome(false, false, "missing-control");
    }

    function setControl(target, args) {
        args = args || {};
        var value = Number(args.value);
        if (!target || !isFinite(value))
            return outcome(false, false, "invalid-value");

        var control = target.control;
        if (control && control.kind === "slider") {
            var clamped = Semantics.clampSliderValue(control, value);
            if (clamped === null)
                return outcome(false, false, "invalid-value");
            var success = root.controlPort.setValue(control, clamped);
            if (success && typeof root.runtime.refreshControlResult === "function")
                root.runtime.refreshControlResult(target, clamped);
            return outcome(success === true, false, success === true ? "" : "control-command-failed");
        }

        if (target.switchActions) {
            var actionId = value !== 0 ? "on" : "off";
            var action = actionById(target, actionId);
            if (!action)
                return outcome(false, false, "missing-action");
            return root.activate(target, { action: action.id });
        }

        return outcome(false, false, "missing-control");
    }

    function resolveAction(target, args) {
        var providerRow = String(target.source || "").indexOf("provider:") === 0;
        if (args.action && args.action !== "default")
            return actionById(target, args.action);

        if (providerRow) {
            var providerActions = target.actions || [];
            for (var pa = 0; pa < providerActions.length; pa += 1) {
                if (providerActions[pa] && providerActions[pa].default)
                    return providerActions[pa];
            }
            return null;
        }

        var preferred = args.prefer || [];
        if (preferred.length > 0) {
            for (var i = 0; i < preferred.length; i += 1) {
                var preferredAction = actionById(target, preferred[i]);
                if (preferredAction)
                    return preferredAction;
            }
            return null;
        }

        if (target.switchActions) {
            if (target.projection && target.projection.explicitAction && target.defaultAction &&
                    target.defaultAction.id && target.defaultAction.id !== "toggle") {
                var explicitAction = actionById(target, target.defaultAction.id);
                if (explicitAction)
                    return explicitAction;
            }
            var toggleAction = resolveSwitchToggleAction(target);
            if (toggleAction)
                return toggleAction;
        }

        var actions = target.actions || [];
        for (var ai = 0; ai < actions.length; ai += 1) {
            if (actions[ai] && actions[ai].default)
                return actions[ai];
        }
        return actions.length > 0 ? actions[0] : null;
    }

    function resolveSwitchToggleAction(target) {
        var switchActions = target && target.switchActions || null;
        if (!switchActions)
            return null;
        if (switchActions.toggle)
            return switchActions.toggle;
        if (target.switchState === true && switchActions.off)
            return switchActions.off;
        if (target.switchState !== true && switchActions.on)
            return switchActions.on;
        return null;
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

    function canActivate(target, action) {
        var risk = target.risk || action.risk || {};
        var node = {
            id: target.id || target.nodeId || "",
            label: target.title || target.label || "",
            risk: risk,
            dangerous: !!(target.dangerous || action.dangerous)
        };
        return ActivationGate.canActivate(
            node,
            action,
            root.runtime.activationContext(),
            root.runtime.query,
            root.runtime.confirmationSatisfied
        );
    }

    function outcome(success, close, error) {
        return {
            success: success === true,
            close: close === true,
            error: error || ""
        };
    }
}
