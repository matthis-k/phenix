pragma Singleton
import Quickshell
import qs.services
import "InteractionSemantics.js" as Semantics

Singleton {
    readonly property var tracer: Logger.scope("launcher.recipeResolver", { category: "launcher" })
    readonly property var prof: Profiler.scope("launcher.recipeResolver", { category: "launcher" })

    function effectiveRecipe(target, slotName, options) {
        options = options || {};

        if (!target) {
            tracer.trace("effectiveRecipe", function() { return { slotName: slotName, hasTarget: false }; });
            return [];
        }
        tracer.trace("effectiveRecipe", function() { return { targetId: target.id || target.nodeId || "", slotName: slotName }; });

        if (slotName === "activate")
            return resolveActivate(target, options);
        if (slotName === "complete")
            return resolveComplete(target, options);

        return [];
    }

    function effectiveInteractions(target, options) {
        options = options || {};

        if (!target) {
            tracer.trace("effectiveInteractions", function() { return { hasTarget: false }; });
            return {};
        }
        tracer.trace("effectiveInteractions", function() { return { targetId: target.id || target.nodeId || "" }; });

        var merged = {};
        var builtins = buildDefaultInteractions(target, options);
        mergeInteractions(merged, builtins);

        var parentOverrides = options.parentInteractions || {};
        mergeInteractions(merged, parentOverrides);

        var nodeOverrides = target.interactions;
        if (nodeOverrides && typeof nodeOverrides === "object")
            mergeInteractions(merged, nodeOverrides);

        return merged;
    }

    function resolveActivate(target, options) {
        var recipe = target.recipes && target.recipes.activate
            ? normalizeRecipeArray(target.recipes.activate)
            : null;

        if (target.control && target.control.kind === "slider") {
            if (isExplicitActionRecipe(target, recipe))
                return sanitizeRecipe(target, recipe);
            return normalizeRecipeArray([["noop"]]);
        }

        if (target.switchActions) {
            if (isExplicitActionRecipe(target, recipe))
                return sanitizeRecipe(target, recipe);
            return normalizeRecipeArray([["toggle-control"]]);
        }

        if (recipe && recipe.length > 0)
            return sanitizeRecipe(target, recipe);

        if (hasReplaceQuery(target))
            return normalizeRecipeArray([["edit-query", { mode: "replace", from: "metadata.replaceQuery" }]]);

        if (hasDefaultExecutableAction(target))
            return normalizeRecipeArray([["run-action", { action: "default" }], ["close"]]);

        return normalizeRecipeArray([["noop"]]);
    }

    function isExplicitActionRecipe(target, recipe) {
        if (target && target.projection && target.projection.explicitAction)
            return true;
        if (!recipe || recipe.length === 0)
            return false;
        var first = recipe[0];
        if (!first)
            return false;
        if (first.kind === "run-action" || first.kind === "activate") {
            var actionId = first.args ? (first.args.action || "") : "";
            return !!actionId && actionId !== "default" && actionId !== "toggle";
        }
        if (first.kind === "adjust-control" || first.kind === "set-control" ||
                first.kind === "toggle-control" || first.kind === "noop")
            return false;
        return true;
    }

    function sanitizeRecipe(target, recipe) {
        var normalized = normalizeRecipeArray(recipe || []);
        if (!target || !(target.control && target.control.kind === "slider") && !target.switchActions)
            return normalized;
        return normalized.filter(function(command) { return !command || command.kind !== "close"; });
    }

    function resolveComplete(target, options) {
        if (target.recipes && target.recipes.complete)
            return normalizeRecipeArray(target.recipes.complete);

        // Tab writes this text, while Enter still runs the row's action.
        if (target.metadata && target.metadata.completion)
            return normalizeRecipeArray([["edit-query", { mode: "replace", from: "metadata.completion" }]]);

        if (hasReplaceQuery(target))
            return normalizeRecipeArray([["edit-query", { mode: "replace", from: "metadata.replaceQuery" }]]);

        if (target.filterable)
            return normalizeRecipeArray([["edit-query", { mode: "replace", from: "metadata.replaceQuery" }]]);

        return [];
    }

    function actionRecipe(target, action) {
        if (!target || !action)
            return [];
        var recipe = null;
        if (action.recipe)
            recipe = normalizeRecipeArray(action.recipe);
        else if (action.command)
            recipe = normalizeRecipeArray([action.command]);
        else if (action.id)
            recipe = normalizeRecipeArray([["run-action", { action: action.id }]]);
        else
            recipe = [];

        if (Semantics.actionKeepsOpen(action))
            return recipe.filter(function(command) { return command && command.kind !== "close"; });
        if (!recipe.some(function(command) { return command && command.kind === "close"; }))
            recipe = recipe.concat([{ kind: "close", args: {} }]);
        return recipe;
    }

    function buildDefaultInteractions(target, options) {
        var out = {};
        var hasSlider = target.control && target.control.kind === "slider";
        var hasSwitch = !!target.switchActions;

        if (hasSlider) {
            out["h"] = {
                label: "Decrease",
                role: "decrease",
                recipe: normalizeRecipeArray([["adjust-control", { delta: -1 }]]),
                dismiss: "keep",
                indicator: true,
                shortcut: "Alt H"
            };
            out["l"] = {
                label: "Increase",
                role: "increase",
                recipe: normalizeRecipeArray([["adjust-control", { delta: 1 }]]),
                dismiss: "keep",
                indicator: true,
                shortcut: "Alt L"
            };
        }

        if (hasSwitch && !hasSlider) {
            out["h"] = {
                label: "Off",
                role: "off",
                recipe: normalizeRecipeArray([["run-action", { prefer: ["off", "disable", "decrease", "left"] }]]),
                dismiss: "keep",
                indicator: false,
                shortcut: "Alt H"
            };
            out["l"] = {
                label: "On",
                role: "on",
                recipe: normalizeRecipeArray([["run-action", { prefer: ["on", "enable", "increase", "right"] }]]),
                dismiss: "keep",
                indicator: false,
                shortcut: "Alt L"
            };
        }

        if (hasSwitch) {
            out["m"] = {
                label: "Toggle",
                role: "toggle",
                recipe: normalizeRecipeArray([["toggle-control"]]),
                dismiss: "keep",
                indicator: false,
                shortcut: "Alt M"
            };
        }

        var actions = target.actions || [];
        for (var i = 0; i < actions.length; i += 1) {
            var action = actions[i];
            var id = action.id || "";

            if (!out["h"] && (id === "off" || id === "disable" || id === "decrease" || id === "left"))
                out["h"] = actionInteraction(action, keyLabel("h"), normalizeRecipeArray([["run-action", { action: id }]]));
            else if (!out["l"] && (id === "on" || id === "enable" || id === "increase" || id === "right"))
                out["l"] = actionInteraction(action, keyLabel("l"), normalizeRecipeArray([["run-action", { action: id }]]));
            else if (!out["m"] && (id === "toggle" || id === "mute" || id === "toggle-mute"))
                out["m"] = actionInteraction(action, keyLabel("m"), normalizeRecipeArray([["run-action", { action: id }]]));
        }

        return out;
    }

    function actionInteraction(action, fallbackLabel, recipe) {
        return {
            label: action.label || action.title || fallbackLabel,
            role: action.role || "",
            recipe: recipe,
            dismiss: Semantics.actionKeepsOpen(action) ? "keep" : "dismiss",
            indicator: action.indicator === true,
            shortcut: action.shortcut || ""
        };
    }

    function keyLabel(key) {
        return key === "h" ? "Alt H" : key === "l" ? "Alt L" : key.toUpperCase();
    }

    function mergeInteractions(base, overrides) {
        if (!overrides) return;
        for (var key in overrides) {
            if (!Object.prototype.hasOwnProperty.call(overrides, key))
                continue;
            var val = overrides[key];
            if (val === false || val === null) {
                delete base[key];
            } else if (val && typeof val === "object") {
                var entry = {
                    label: val.label || key.toUpperCase(),
                    recipe: normalizeRecipeArray(val.recipe !== undefined ? val.recipe
                        : (val.command ? [val.command] : [])),
                    dismiss: val.dismiss !== undefined ? val.dismiss
                        : (val.dismissal !== undefined ? val.dismissal
                        : (val.keepOpen !== undefined ? (val.keepOpen ? "keep" : "dismiss") : undefined)),
                    indicator: val.indicator === true,
                    shortcut: val.shortcut ? String(val.shortcut) : "",
                    role: val.role || "",
                    actionId: val.actionId || "",
                    enabled: val.enabled !== false
                };
                if (entry.dismiss === undefined)
                    delete entry.dismiss;
                base[key] = entry;
            }
        }
    }

    function normalizeRecipeArray(recipe) {
        return CommandSpec.normalizeRecipe(recipe);
    }

    function hasReplaceQuery(target) {
        return !!replaceQueryValue(target);
    }

    function replaceQueryValue(target) {
        if (!target) return "";
        if (target.metadata && target.metadata.replaceQuery) return target.metadata.replaceQuery;
        if (target.defaultAction && target.defaultAction.payload && target.defaultAction.payload.replaceQuery) return target.defaultAction.payload.replaceQuery;
        if (target.metadata && target.metadata.action && target.metadata.action.replaceQuery) return target.metadata.action.replaceQuery;
        if (target.metadata && target.metadata.action && target.metadata.action.payload && target.metadata.action.payload.replaceQuery) return target.metadata.action.payload.replaceQuery;
        var actions = target.actions || [];
        for (var i = 0; i < actions.length; i += 1) {
            if (actions[i] && actions[i].default && actions[i].payload && actions[i].payload.replaceQuery)
                return actions[i].payload.replaceQuery;
        }
        return "";
    }

    function hasDefaultExecutableAction(target) {
        if (target.canExecuteNow || target.executable)
            return true;
        var actions = target.actions || [];
        for (var i = 0; i < actions.length; i += 1) {
            if (actions[i].default) return true;
        }
        return actions.length > 0;
    }
}
