pragma Singleton
import Quickshell
import qs.services
import "InteractionSemantics.js" as Semantics

Singleton {
    readonly property var tracer: Logger.scope("launcher.interactionResolver", { category: "launcher" })
    readonly property var prof: Profiler.scope("launcher.interactionResolver", { category: "launcher" })

    function resolve(target, options) {
        options = options || {};
        tracer.trace("resolve", function() { return { targetId: target?.id || target?.nodeId || "" }; });
        if (!target)
            return emptyResolution();

        var bindings = [];
        var byId = {};
        var chordMap = {};
        var usedActions = {};
        var valueKind = Semantics.valueControlKind(target);

        function register(binding, priority) {
            if (!binding || !binding.id)
                return null;
            if (byId[binding.id]) {
                var existing = byId[binding.id];
                if ((priority || 0) > (existing.priority || 0)) {
                    var oldIndex = bindings.indexOf(existing);
                    if (oldIndex >= 0)
                        bindings.splice(oldIndex, 1);
                    if (existing.chord)
                        delete chordMap[chordKey(existing.chord)];
                    byId[binding.id] = binding;
                    bindings.push(binding);
                } else {
                    return existing;
                }
            } else {
                byId[binding.id] = binding;
                bindings.push(binding);
            }

            binding.priority = priority || 0;
            if (binding.chord) {
                var key = chordKey(binding.chord);
                if (key) {
                    var chordOwner = chordMap[key];
                    if (chordOwner && chordOwner.id !== binding.id) {
                        if ((binding.priority || 0) > (chordOwner.priority || 0)) {
                            chordOwner.chord = null;
                            chordOwner.shortcut = "";
                            chordMap[key] = binding;
                        } else {
                            binding.chord = null;
                            binding.shortcut = "";
                        }
                    } else {
                        chordMap[key] = binding;
                    }
                }
            }
            return binding;
        }

        var recipeResult = RecipeResolver.effectiveRecipe(target, "activate", {});
        var explicitAction = isExplicitActionTarget(target);
        var defaultAction = defaultActionInfo(target);
        var primaryLabel = primaryActionLabel(target, defaultAction, valueKind, explicitAction);
        var primaryDismiss = recipeHasClose(recipeResult) ? "dismiss" : "keep";
        var primaryRecipe = recipeResult;
        if (valueKind === "slider" && !isExplicitActionRecipeTarget(target, recipeResult))
            primaryRecipe = normalizeRecipe([["noop"]]);
        if (valueKind === "switch" && !isExplicitActionRecipeTarget(target, recipeResult))
            primaryRecipe = normalizeRecipe([["toggle-control"]]);
        if (valueKind)
            primaryRecipe = stripClose(primaryRecipe);

        var declaredPrimary = target.interactions && target.interactions.primary;
        var primaryBinding = null;
        if (declaredPrimary) {
            primaryBinding = descriptorToBinding(target, "primary", declaredPrimary, {
                shortcut: "Enter",
                chord: { key: "return", alt: false, ctrl: false, shift: false },
                group: "primary",
                fallbackLabel: primaryLabel
            });
            if (primaryBinding) {
                primaryBinding.id = "primary";
                primaryBinding.group = "primary";
                primaryBinding.indicator = declaredPrimary.indicator !== undefined
                    ? declaredPrimary.indicator === true
                    : valueKind === "switch";
                register(primaryBinding, 100);
            }
        }
        if (!primaryBinding) primaryBinding = register({
            id: "primary",
            label: primaryLabel,
            description: "",
            shortcut: "Enter",
            chord: { key: "return", alt: false, ctrl: false, shift: false },
            recipe: primaryRecipe,
            dismiss: primaryDismiss,
            indicator: valueKind === "switch",
            position: "inline",
            group: "primary",
            kind: valueKind === "slider" ? "control" : valueKind === "switch" ? "control" : "action",
            actionId: defaultAction ? defaultAction.id || "" : "",
            enabled: target.selectable !== false,
            menu: true,
            help: true,
            source: "recipe",
            icon: defaultAction && defaultAction.icon ? defaultAction.icon : ""
        }, 100);

        var secondary = registerSecondary(target, register, usedActions, valueKind);

        register({
            id: "action-menu",
            label: "Actions",
            description: "",
            shortcut: "Alt+Enter",
            chord: { key: "return", alt: true, ctrl: false, shift: false },
            recipe: [],
            dismiss: "keep",
            indicator: false,
            position: "",
            group: "menu",
            kind: "ui",
            uiAction: "toggle-action-menu",
            enabled: true,
            menu: true,
            help: true,
            source: "ui"
        }, 90);

        register({
            id: "help",
            label: "Shortcuts",
            description: "",
            shortcut: "Alt+?",
            chord: { key: "?", alt: true, ctrl: false, shift: false },
            recipe: [],
            dismiss: "keep",
            indicator: false,
            position: "",
            group: "menu",
            kind: "ui",
            uiAction: "toggle-shortcut-help",
            enabled: true,
            menu: true,
            help: true,
            source: "ui"
        }, 90);

        if (valueKind === "slider")
            registerSliderBindings(target, register, primaryBinding);
        else if (valueKind === "switch")
            registerSwitchBindings(target, register, primaryBinding);

        registerDeclaredInteractions(target, register, usedActions, valueKind, secondary);
        registerActionBindings(target, register, usedActions, valueKind, secondary, primaryBinding, primaryRecipe);

        var ordered = bindings.slice();
        for (var oi = 0; oi < ordered.length; oi += 1)
            ordered[oi]._order = oi;
        ordered.sort(function(a, b) {
            var priorityDelta = (b.priority || 0) - (a.priority || 0);
            return priorityDelta !== 0 ? priorityDelta : (a._order || 0) - (b._order || 0);
        });
        var resolution = {
            targetId: target.id || target.nodeId || "",
            valueKind: valueKind,
            bindings: ordered,
            byId: byId,
            primary: byId["primary"] || null,
            secondary: secondary || null,
            indicators: indicatorList(target, ordered),
            menu: menuSectionsFor(target, ordered, "actions"),
            help: menuSectionsFor(target, ordered, "help")
        };
        return resolution;
    }

    function emptyResolution() {
        return {
            targetId: "",
            valueKind: "",
            bindings: [],
            byId: {},
            primary: null,
            secondary: null,
            indicators: [],
            menu: [],
            help: []
        };
    }

    function registerSecondary(target, register, usedActions, valueKind) {
        var interactions = target.interactions || {};
        var declared = interactions.secondary;
        if (declared) {
            var secondary = descriptorToBinding(target, "secondary", declared, {
                shortcut: "Shift+Enter",
                chord: { key: "return", alt: false, ctrl: false, shift: true },
                group: "secondary",
                fallbackLabel: "Secondary Action"
            });
            if (secondary)
                register(secondary, 95);
            return secondary;
        }

        if (target.switchActions && interactions.settings) {
            var settingsSecondary = descriptorToBinding(target, "secondary", interactions.settings, {
                shortcut: "Shift+Enter",
                chord: { key: "return", alt: false, ctrl: false, shift: true },
                group: "secondary",
                fallbackLabel: "Settings"
            });
            if (settingsSecondary) {
                settingsSecondary.id = "secondary";
                register(settingsSecondary, 95);
                return settingsSecondary;
            }
        }

        var actions = target.actions || [];
        var declaredSecondary = actions.find(function(action) {
            return action && !action.default && (action.secondary === true || Semantics.actionRole(action) === "secondary");
        }) || null;
        if (declaredSecondary) {
            var declaredRecipe = RecipeResolver.actionRecipe(target, declaredSecondary);
            var declaredBinding = {
                id: "secondary",
                label: declaredSecondary.label || declaredSecondary.title || "Secondary Action",
                description: "",
                shortcut: declaredSecondary.shortcut ? String(declaredSecondary.shortcut) : "Shift+Enter",
                chord: declaredSecondary.shortcut ? parseChord(declaredSecondary.shortcut,
                    { key: "return", alt: false, ctrl: false, shift: true }) : { key: "return", alt: false, ctrl: false, shift: true },
                recipe: declaredRecipe,
                dismiss: recipeHasClose(declaredRecipe) ? "dismiss" : "keep",
                indicator: false,
                position: "",
                group: "secondary",
                kind: "action",
                actionId: declaredSecondary.id || "",
                enabled: declaredSecondary.enabled !== false,
                menu: true,
                help: true,
                source: "action",
                icon: declaredSecondary.icon || ""
            };
            usedActions[declaredSecondary.id || declaredSecondary.label || ""] = true;
            register(declaredBinding, 95);
            return declaredBinding;
        }
        var newInstance = Semantics.findActionByRole(actions, "new-instance");
        if (newInstance && !newInstance.default) {
            var recipe = RecipeResolver.actionRecipe(target, newInstance);
            var binding = {
                id: "secondary",
                label: newInstance.label || newInstance.title || "New Instance",
                description: "",
                shortcut: "Shift+Enter",
                chord: { key: "return", alt: false, ctrl: false, shift: true },
                recipe: recipe,
                dismiss: recipeHasClose(recipe) ? "dismiss" : "keep",
                indicator: false,
                position: "",
                group: "secondary",
                kind: "action",
                actionId: newInstance.id || "",
                enabled: newInstance.enabled !== false,
                menu: true,
                help: true,
                source: "action",
                icon: newInstance.icon || ""
            };
            usedActions[newInstance.id || newInstance.label || ""] = true;
            register(binding, 95);
            return binding;
        }

        if (valueKind !== "slider" && target.metadata && target.metadata.result !== undefined) {
            var continueRecipe = normalizeRecipe([["edit-query", { from: "metadata.result" }]]);
            var continueBinding = {
                id: "secondary",
                label: "Continue with result",
                description: "",
                shortcut: "Shift+Enter",
                chord: { key: "return", alt: false, ctrl: false, shift: true },
                recipe: continueRecipe,
                dismiss: "keep",
                indicator: false,
                position: "",
                group: "secondary",
                kind: "action",
                role: "continue",
                enabled: true,
                menu: true,
                help: true,
                source: "metadata"
            };
            register(continueBinding, 95);
            return continueBinding;
        }

        var completeRecipe = RecipeResolver.effectiveRecipe(target, "complete", {});
        if (completeRecipe && completeRecipe.length > 0) {
            var completeBinding = {
                id: "secondary",
                label: target.metadata?.completionHint || "Complete",
                description: "",
                shortcut: "Shift+Enter",
                chord: { key: "return", alt: false, ctrl: false, shift: true },
                recipe: stripClose(completeRecipe),
                dismiss: "keep",
                indicator: false,
                position: "",
                group: "secondary",
                kind: "action",
                enabled: target.selectable !== false,
                menu: true,
                help: true,
                source: "recipe"
            };
            register(completeBinding, 80);
            return completeBinding;
        }
        return null;
    }

    function registerSliderBindings(target, register, primaryBinding) {
        var control = target.control;
        var decreaseRecipe = normalizeRecipe([["adjust-control", { delta: -1 }]]);
        var increaseRecipe = normalizeRecipe([["adjust-control", { delta: 1 }]]);
        var offLabel = switchActionLabel(target, "off") || "Decrease";
        var onLabel = switchActionLabel(target, "on") || "Increase";
        register({
            id: "decrease",
            label: offLabel,
            description: "",
            shortcut: "Alt H",
            chord: { key: "h", alt: true, ctrl: false, shift: false },
            recipe: decreaseRecipe,
            dismiss: "keep",
            indicator: true,
            position: "slider-leading",
            group: "control",
            kind: "control",
            role: "decrease",
            enabled: control.enabled !== false,
            menu: true,
            help: true,
            source: "control"
        }, 88);
        register({
            id: "increase",
            label: onLabel,
            description: "",
            shortcut: "Alt L",
            chord: { key: "l", alt: true, ctrl: false, shift: false },
            recipe: increaseRecipe,
            dismiss: "keep",
            indicator: true,
            position: "slider-trailing",
            group: "control",
            kind: "control",
            role: "increase",
            enabled: control.enabled !== false,
            menu: true,
            help: true,
            source: "control"
        }, 88);
        register({
            id: "coarse-decrease",
            label: "Decrease 20",
            description: "",
            shortcut: "Alt+Shift+H",
            chord: { key: "h", alt: true, ctrl: false, shift: true },
            recipe: normalizeRecipe([["adjust-control", { delta: -1, coarse: true }]]),
            dismiss: "keep",
            indicator: false,
            position: "",
            group: "convenience",
            kind: "control",
            role: "decrease",
            enabled: control.enabled !== false,
            menu: true,
            help: true,
            source: "control"
        }, 82);
        register({
            id: "coarse-increase",
            label: "Increase 20",
            description: "",
            shortcut: "Alt+Shift+L",
            chord: { key: "l", alt: true, ctrl: false, shift: true },
            recipe: normalizeRecipe([["adjust-control", { delta: 1, coarse: true }]]),
            dismiss: "keep",
            indicator: false,
            position: "",
            group: "convenience",
            kind: "control",
            role: "increase",
            enabled: control.enabled !== false,
            menu: true,
            help: true,
            source: "control"
        }, 82);
        for (var digit = 0; digit <= 9; digit += 1) {
            var directValue = Semantics.sliderDirectValue(control, digit);
            if (directValue === null)
                continue;
            register({
                id: "set-value:" + digit,
                label: "Set to " + Math.round(directValue),
                description: "",
                shortcut: "Alt+" + digit,
                chord: { key: String(digit), alt: true, ctrl: false, shift: false },
                recipe: normalizeRecipe([["set-control", { value: directValue }]]),
                dismiss: "keep",
                indicator: false,
                position: "",
                group: "convenience",
                kind: "control",
                role: "set",
                enabled: control.enabled !== false,
                menu: false,
                help: false,
                source: "control"
            }, 80);
        }
        if (control.orientation === "vertical") {
            register({
                id: "vertical-decrease",
                label: "Decrease",
                description: "",
                shortcut: "Alt J",
                chord: { key: "j", alt: true, ctrl: false, shift: false },
                recipe: decreaseRecipe,
                dismiss: "keep",
                indicator: false,
                position: "",
                group: "control",
                kind: "control",
                role: "decrease",
                enabled: control.enabled !== false,
                menu: true,
                help: true,
                source: "control"
            }, 78);
            register({
                id: "vertical-increase",
                label: "Increase",
                description: "",
                shortcut: "Alt K",
                chord: { key: "k", alt: true, ctrl: false, shift: false },
                recipe: increaseRecipe,
                dismiss: "keep",
                indicator: false,
                position: "",
                group: "control",
                kind: "control",
                role: "increase",
                enabled: control.enabled !== false,
                menu: true,
                help: true,
                source: "control"
            }, 78);
        }
        if (target.switchActions) {
            var toggleAction = target.switchActions.toggle || target.switchActions.on || target.switchActions.off;
            register({
                id: "mute-toggle",
                label: toggleAction && toggleAction.label ? toggleAction.label : "Toggle",
                description: "",
                shortcut: "Alt M",
                chord: { key: "m", alt: true, ctrl: false, shift: false },
                recipe: normalizeRecipe([["toggle-control"]]),
                dismiss: "keep",
                indicator: false,
                position: "",
                group: "convenience",
                kind: "control",
                role: "toggle",
                actionId: toggleAction ? toggleAction.id || "" : "",
                enabled: target.selectable !== false,
                menu: true,
                help: true,
                source: "control"
            }, 76);
            for (var si = 0; si < ["on", "off"].length; si += 1) {
                var switchRole = ["on", "off"][si];
                var switchAction = target.switchActions[switchRole];
                if (!switchAction)
                    continue;
                register({
                    id: "switch-" + switchRole,
                    label: switchAction.label || switchAction.title || switchRole,
                    description: "",
                    shortcut: switchAction.shortcut || "",
                    chord: parseChord(switchAction.shortcut, null),
                    recipe: normalizeRecipe([["run-action", { action: switchAction.id || switchRole }]]),
                    dismiss: "keep",
                    indicator: false,
                    position: "",
                    group: "context",
                    kind: "action",
                    role: switchRole,
                    actionId: switchAction.id || switchRole,
                    enabled: target.selectable !== false,
                    menu: true,
                    help: true,
                    source: "control"
                }, 75);
            }
        }
    }

    function registerSwitchBindings(target, register, primaryBinding) {
        var support = target.switchActions || {};
        var offAction = support.off || null;
        var onAction = support.on || null;
        var toggleAction = support.toggle || null;
        var offRecipe = normalizeRecipe([["run-action", { prefer: ["off", "disable", "decrease", "left"] }]]);
        var onRecipe = normalizeRecipe([["run-action", { prefer: ["on", "enable", "increase", "right"] }]]);
        register({
            id: "decrease",
            label: offAction && (offAction.label || offAction.title) ? (offAction.label || offAction.title) : "Off",
            description: "",
            shortcut: "Alt H",
            chord: { key: "h", alt: true, ctrl: false, shift: false },
            recipe: offRecipe,
            dismiss: "keep",
            indicator: false,
            position: "",
            group: "control",
            kind: "control",
            role: "off",
            actionId: offAction ? offAction.id || "" : "",
            enabled: target.selectable !== false,
            menu: true,
            help: true,
            source: "control"
        }, 88);
        register({
            id: "increase",
            label: onAction && (onAction.label || onAction.title) ? (onAction.label || onAction.title) : "On",
            description: "",
            shortcut: "Alt L",
            chord: { key: "l", alt: true, ctrl: false, shift: false },
            recipe: onRecipe,
            dismiss: "keep",
            indicator: false,
            position: "",
            group: "control",
            kind: "control",
            role: "on",
            actionId: onAction ? onAction.id || "" : "",
            enabled: target.selectable !== false,
            menu: true,
            help: true,
            source: "control"
        }, 88);
        register({
            id: "coarse-decrease",
            label: offAction && (offAction.label || offAction.title) ? (offAction.label || offAction.title) : "Off",
            description: "",
            shortcut: "Alt+Shift+H",
            chord: { key: "h", alt: true, ctrl: false, shift: true },
            recipe: offRecipe,
            dismiss: "keep",
            indicator: false,
            position: "",
            group: "convenience",
            kind: "control",
            role: "off",
            actionId: offAction ? offAction.id || "" : "",
            enabled: target.selectable !== false,
            menu: true,
            help: true,
            source: "control"
        }, 82);
        register({
            id: "coarse-increase",
            label: onAction && (onAction.label || onAction.title) ? (onAction.label || onAction.title) : "On",
            description: "",
            shortcut: "Alt+Shift+L",
            chord: { key: "l", alt: true, ctrl: false, shift: true },
            recipe: onRecipe,
            dismiss: "keep",
            indicator: false,
            position: "",
            group: "convenience",
            kind: "control",
            role: "on",
            actionId: onAction ? onAction.id || "" : "",
            enabled: target.selectable !== false,
            menu: true,
            help: true,
            source: "control"
        }, 82);
        register({
            id: "mute-toggle",
            label: toggleAction && (toggleAction.label || toggleAction.title) ? (toggleAction.label || toggleAction.title) : "Toggle",
            description: "",
            shortcut: "Alt M",
            chord: { key: "m", alt: true, ctrl: false, shift: false },
            recipe: normalizeRecipe([["toggle-control"]]),
            dismiss: "keep",
            indicator: false,
            position: "",
            group: "convenience",
            kind: "control",
            role: "toggle",
            actionId: toggleAction ? toggleAction.id || "" : "",
            enabled: target.selectable !== false,
            menu: true,
            help: true,
            source: "control"
        }, 76);
    }

    function registerDeclaredInteractions(target, register, usedActions, valueKind, secondary) {
        var interactions = target.interactions || {};
        var keys = Object.keys(interactions);
        for (var i = 0; i < keys.length; i += 1) {
            var key = keys[i];
            if (key === "secondary" || key === "primary" || key === "actions")
                continue;
            var descriptor = interactions[key];
            if (!descriptor || descriptor === true)
                continue;
            if (descriptor.enabled === false)
                continue;
            var binding = descriptorToBinding(target, key, descriptor, {
                group: interactionGroup(key, descriptor),
                fallbackLabel: key
            });
            if (!binding)
                continue;
            if (binding.actionId)
                usedActions[binding.actionId] = true;
            register(binding, 85);
        }
        if (Array.isArray(interactions.actions)) {
            for (var ai = 0; ai < interactions.actions.length; ai += 1) {
                var entry = interactions.actions[ai];
                if (!entry || typeof entry !== "object" || entry.enabled === false)
                    continue;
                var actionKey = entry.id || ("declared-" + ai);
                var descriptorCopy = Object.assign({}, entry);
                descriptorCopy.id = actionKey;
                var actionBinding = descriptorToBinding(target, actionKey, descriptorCopy, {
                    group: entry.group || "action",
                    fallbackLabel: entry.label || actionKey
                });
                if (!actionBinding)
                    continue;
                if (actionBinding.actionId)
                    usedActions[actionBinding.actionId] = true;
                register(actionBinding, 84);
            }
        }
    }

    function descriptorToBinding(target, key, descriptor, options) {
        options = options || {};
        if (!descriptor || typeof descriptor !== "object")
            return null;
        var id = declaredBindingId(key, descriptor);
        var recipe = descriptor.recipe !== undefined
            ? normalizeRecipe(descriptor.recipe)
            : descriptor.command !== undefined
                ? normalizeRecipe([descriptor.command])
                : [];
        if (descriptor.actionId && recipe.length === 0)
            recipe = normalizeRecipe([["run-action", { action: descriptor.actionId }]]);

        var defaultChord = defaultChordForKey(key);
        var chord = parseChord(descriptor.chord || descriptor.shortcut, options.chord || defaultChord);
        var shortcut = descriptor.shortcut
            ? String(descriptor.shortcut)
            : descriptor.chord
                ? chordLabel(parseChord(descriptor.chord, null))
                : options.shortcut || chordLabel(chord);
        var role = descriptor.role || "";
        var dismiss = descriptor.dismiss !== undefined ? descriptor.dismiss
            : descriptor.dismissal !== undefined ? descriptor.dismissal
            : descriptor.keepOpen !== undefined ? (descriptor.keepOpen ? "keep" : "dismiss")
            : "";
        var keep = false;
        if (dismiss === "keep" || dismiss === "keep-open" || dismiss === false || dismiss === "open")
            keep = true;
        else if (dismiss === "dismiss" || dismiss === "close" || dismiss === true)
            keep = false;
        else {
            if (key === "expand" || key === "help" || key === "copy" || key === "copy-extended" ||
                    key === "copy-command" || key === "continue")
                keep = true;
            else if (recipe.some(function(command) { return command && command.kind === "close"; }))
                keep = false;
            else if (key === "settings" || key === "related-resource" || key === "remove" || key === "secondary")
                keep = false;
            else
                keep = true;
        }
        if (keep)
            recipe = stripClose(recipe);
        else if (!recipeHasClose(recipe))
            recipe = recipe.concat(normalizeRecipe([["close"]]));

        var group = descriptor.group || options.group || "context";
        var binding = {
            id: id,
            label: descriptor.label || descriptor.title || options.fallbackLabel || key,
            description: descriptor.description || descriptor.subtitle || "",
            shortcut: shortcut || "",
            chord: chord,
            recipe: recipe,
            dismiss: keep ? "keep" : "dismiss",
            indicator: descriptor.indicator === true,
            position: descriptor.position || "",
            group: group,
            kind: descriptor.kind || "action",
            role: role,
            actionId: descriptor.actionId || "",
            enabled: descriptor.enabled !== false,
            menu: descriptor.menu !== false,
            help: descriptor.help !== false,
            source: descriptor.recipe || descriptor.command ? "declared" : "declaration",
            icon: descriptor.icon || ""
        };
        if (binding.id === "expand" && descriptor.indicator === undefined)
            binding.indicator = false;
        return binding;
    }

    function interactionGroup(key, descriptor) {
        if (descriptor && descriptor.group)
            return descriptor.group;
        if (key === "expand" || key === "copy" || key === "copy-command" || key === "copy-extended" ||
                key === "copy-expression" || key === "copy-path" || key === "continue")
            return "context";
        if (key === "settings" || key === "related-resource" || key === "remove")
            return "context";
        if (key.indexOf("coarse") === 0)
            return "convenience";
        return "control";
    }

    function declaredBindingId(key, descriptor) {
        if (descriptor && descriptor.id)
            return String(descriptor.id);
        if (key === "copy-command")
            return "copy-extended";
        if (key === "copy" || key === "copy-extended" || key === "continue" || key === "expand" ||
                key === "settings" || key === "related-resource" || key === "remove")
            return key;
        if (key === "relatedResource")
            return "related-resource";
        if (key === "actionMenu")
            return "action-menu";
        if (key === "copyResult")
            return "copy";
        if (key === "copyLaunchCommand")
            return "copy-extended";
        return key;
    }

    function defaultChordForKey(key) {
        switch (key) {
        case "settings": return { key: "s", alt: true, ctrl: false, shift: false };
        case "related-resource":
        case "relatedResource": return { key: "o", alt: true, ctrl: false, shift: false };
        case "remove": return { key: "delete", alt: true, ctrl: false, shift: false };
        case "copy": return { key: "c", alt: false, ctrl: true, shift: false };
        case "copy-command":
        case "copy-extended":
        case "copy-extended-result":
        case "copyLaunchCommand": return { key: "c", alt: false, ctrl: true, shift: true };
        case "expand": return { key: "tab", alt: false, ctrl: false, shift: false };
        case "help": return { key: "?", alt: true, ctrl: false, shift: false };
        case "action-menu":
        case "actionMenu": return { key: "return", alt: true, ctrl: false, shift: false };
        case "secondary":
        case "continue": return { key: "return", alt: false, ctrl: false, shift: true };
        case "decrease": return { key: "h", alt: true, ctrl: false, shift: false };
        case "increase": return { key: "l", alt: true, ctrl: false, shift: false };
        case "coarse-decrease": return { key: "h", alt: true, ctrl: false, shift: true };
        case "coarse-increase": return { key: "l", alt: true, ctrl: false, shift: true };
        case "toggle":
        case "mute": return { key: "m", alt: true, ctrl: false, shift: false };
        default: return null;
        }
    }

    function registerActionBindings(target, register, usedActions, valueKind, secondary, primaryBinding, primaryRecipe) {
        var actions = target.actions || [];
        var defaultAction = defaultActionInfo(target);
        var hasSwitch = !!target.switchActions;

        for (var i = 0; i < actions.length; i += 1) {
            var action = actions[i];
            if (!action || !action.id)
                continue;
            if (usedActions[action.id])
                continue;
            if (target.switchActions && (action.id === "toggle" || action.id === "on" || action.id === "off" ||
                    Semantics.actionRole(action) === "toggle" || Semantics.actionRole(action) === "on" ||
                    Semantics.actionRole(action) === "off"))
                continue;

            var role = Semantics.actionRole(action);
            var isDefault = defaultAction && defaultAction.id === action.id;
            var defaultFlag = action.default === true;

            if (role === "copy" && !isDefault) {
                var copyBinding = {
                    id: "copy",
                    label: action.label || action.title || "Copy result",
                    description: "",
                    shortcut: action.shortcut ? String(action.shortcut) : "Ctrl C",
                    chord: action.shortcut ? parseChord(action.shortcut, null) : { key: "c", alt: false, ctrl: true, shift: false },
                    recipe: stripClose(RecipeResolver.actionRecipe(target, action)),
                    dismiss: "keep",
                    indicator: action.indicator !== undefined ? action.indicator === true : true,
                    position: "inline",
                    group: "context",
                    kind: "action",
                    role: "copy",
                    actionId: action.id,
                    enabled: action.enabled !== false,
                    menu: true,
                    help: true,
                    source: "action",
                    icon: action.icon || ""
                };
                usedActions[action.id] = true;
                register(copyBinding, 86);
                continue;
            }

            if (role === "copy" && isDefault) {
                var primaryCopy = {
                    id: "copy",
                    label: action.label || action.title || "Copy result",
                    description: "",
                    shortcut: action.shortcut ? String(action.shortcut) : "Ctrl C",
                    chord: action.shortcut ? parseChord(action.shortcut, null) : { key: "c", alt: false, ctrl: true, shift: false },
                    recipe: stripClose(RecipeResolver.actionRecipe(target, action)),
                    dismiss: "keep",
                    indicator: action.indicator !== undefined ? action.indicator === true : true,
                    position: "inline",
                    group: "context",
                    kind: "action",
                    role: "copy",
                    actionId: action.id,
                    enabled: action.enabled !== false,
                    menu: true,
                    help: true,
                    source: "action",
                    icon: action.icon || ""
                };
                usedActions[action.id] = true;
                register(primaryCopy, 86);
                registerCopyExtendedBindings(target, register, action);
                continue;
            }

            if (role === "new-instance")
                continue;
            if (isDefault && role !== "settings" && role !== "related-resource" && role !== "remove" && role !== "copy-command")
                continue;

            var declaredShortcut = action.shortcut ? parseChord(action.shortcut, null) : null;
            var semanticShortcut = semanticChordForRole(role);
            var chord = declaredShortcut || semanticShortcut;
            var recipe = RecipeResolver.actionRecipe(target, action);
            var binding = {
                id: "action:" + action.id,
                label: action.label || action.title || action.id,
                description: action.description || "",
                shortcut: action.shortcut ? String(action.shortcut) : chordLabel(semanticShortcut),
                chord: chord,
                recipe: recipe,
                dismiss: recipeHasClose(recipe) ? "dismiss" : "keep",
                indicator: action.indicator === true,
                position: "",
                group: Semantics.actionKeepsOpen(action) ? "convenience" : "context",
                kind: "action",
                role: role,
                actionId: action.id,
                enabled: action.enabled !== false,
                menu: true,
                help: true,
                source: "action",
                icon: action.icon || ""
            };
            usedActions[action.id] = true;
            register(binding, role === "settings" || role === "related-resource" || role === "remove" ? 84 : 72);
        }

        if (valueKind === "slider" && target.metadata && target.metadata.result !== undefined) {
            register({
                id: "continue",
                label: "Continue with result",
                description: "",
                shortcut: "Shift+Enter",
                chord: { key: "return", alt: false, ctrl: false, shift: true },
                recipe: normalizeRecipe([["edit-query", { from: "metadata.result" }]]),
                dismiss: "keep",
                indicator: false,
                position: "",
                group: "secondary",
                kind: "action",
                role: "continue",
                enabled: true,
                menu: true,
                help: true,
                source: "metadata"
            }, 94);
        }
    }

    function registerCopyExtendedBindings(target, register, action) {
        var metadata = target.metadata || {};
        if (metadata.expression !== undefined && metadata.result !== undefined) {
            register({
                id: "copy-extended",
                label: "Copy expression and result",
                description: "",
                shortcut: "Ctrl+Shift+C",
                chord: { key: "c", alt: false, ctrl: true, shift: true },
                recipe: normalizeRecipe([["backend-action", { actionId: "copy-expression-result" }]]),
                dismiss: "keep",
                indicator: false,
                position: "",
                group: "convenience",
                kind: "action",
                role: "copy-extended",
                actionId: "copy-expression-result",
                enabled: true,
                menu: true,
                help: true,
                source: "metadata"
            }, 84);
        }
    }

    function semanticChordForRole(role) {
        switch (role) {
        case "settings": return { key: "s", alt: true, ctrl: false, shift: false };
        case "related-resource": return { key: "o", alt: true, ctrl: false, shift: false };
        case "remove": return { key: "delete", alt: true, ctrl: false, shift: false };
        case "copy-command": return { key: "c", alt: false, ctrl: true, shift: true };
        default: return null;
        }
    }

    function isExplicitActionTarget(target) {
        return !!(target && target.projection && target.projection.explicitAction);
    }

    function isExplicitActionRecipeTarget(target, recipe) {
        if (isExplicitActionTarget(target))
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
        if (first.kind === "edit-query")
            return true;
        return false;
    }

    function defaultActionInfo(target) {
        var actions = target.actions || [];
        for (var i = 0; i < actions.length; i += 1) {
            if (actions[i] && (actions[i].default === true || (target.defaultAction && target.defaultAction.id === actions[i].id)))
                return actions[i];
        }
        if (target.defaultAction && target.defaultAction.id) {
            for (var j = 0; j < actions.length; j += 1) {
                if (actions[j] && actions[j].id === target.defaultAction.id)
                    return actions[j];
            }
            return { id: target.defaultAction.id, label: target.defaultAction.label || "", default: true };
        }
        return actions.length > 0 ? actions[0] : null;
    }

    function primaryActionLabel(target, defaultAction, valueKind, explicitAction) {
        if (valueKind === "slider")
            return "Confirm";
        if (target.metadata && target.metadata.actionHint)
            return String(target.metadata.actionHint);
        if (target.metadata && target.metadata.statusHint)
            return String(target.metadata.statusHint);
        if (valueKind === "switch") {
            if (defaultAction && (explicitAction || (defaultAction.label && defaultAction.label !== "Toggle")))
                return defaultAction.label || defaultAction.title || "Toggle";
            return "Toggle";
        }
        if (defaultAction && (defaultAction.label || defaultAction.title))
            return defaultAction.label || defaultAction.title;
        if (target.defaultAction && target.defaultAction.label)
            return target.defaultAction.label;
        if (RecipeResolver.hasReplaceQuery && RecipeResolver.hasReplaceQuery(target))
            return "Browse";
        return target.selectable === false ? "" : "Open";
    }

    function registerActionBindingFor(target, actionOrId, options) {
        options = options || {};
        var action = actionOrId;
        if (typeof actionOrId === "string") {
            var actions = target ? target.actions || [] : [];
            action = actions.find(function(item) { return item && item.id === actionOrId; }) || null;
            if (!action && target && target.switchActions) {
                var switchMap = target.switchActions;
                if (switchMap[actionOrId])
                    action = switchMap[actionOrId];
            }
        }
        if (!action || !target)
            return null;
        var resolution = resolve(target, options);
        if (action.id && resolution.byId["action:" + action.id] && options.preferId !== false)
            return resolution.byId["action:" + action.id];
        if (action.id && resolution.byId[action.id])
            return resolution.byId[action.id];
        var role = Semantics.actionRole(action);
        if (role === "settings" && resolution.byId["settings"])
            return resolution.byId["settings"];
        if (role === "related-resource" && resolution.byId["related-resource"])
            return resolution.byId["related-resource"];
        if (role === "remove" && resolution.byId["remove"])
            return resolution.byId["remove"];
        if (role === "copy" && resolution.byId["copy"])
            return resolution.byId["copy"];
        if (Semantics.actionRole(action) === "toggle" && resolution.byId["mute-toggle"])
            return resolution.byId["mute-toggle"];
        var recipe = RecipeResolver.actionRecipe(target, action);
        return {
            id: options.id || ("action:" + (action.id || action.label || "")),
            label: action.label || action.title || action.id || "",
            description: "",
            shortcut: action.shortcut ? String(action.shortcut) : "",
            chord: action.shortcut ? parseChord(action.shortcut, null) : null,
            recipe: recipe,
            dismiss: recipeHasClose(recipe) ? "dismiss" : "keep",
            indicator: false,
            position: "",
            group: "context",
            kind: "action",
            role: role,
            actionId: action.id || "",
            enabled: action.enabled !== false,
            menu: true,
            help: true,
            source: "action",
            icon: action.icon || ""
        };
    }

    function bindingById(target, id, options) {
        var resolution = resolve(target, options);
        if (resolution.byId[id])
            return resolution.byId[id];
        if (typeof id === "string" && id.indexOf("action:") === 0)
            return registerActionBindingFor(target, id.slice(7), options);
        return null;
    }

    function bindingForChord(target, chord, options) {
        var resolution = resolve(target, options);
        var wanted = chordKey(chord);
        if (!wanted)
            return null;
        for (var i = 0; i < resolution.bindings.length; i += 1) {
            var binding = resolution.bindings[i];
            if (binding && binding.enabled !== false && binding.chord && chordKey(binding.chord) === wanted)
                return binding;
        }
        return null;
    }

    function contextBinding(target, keyName, modifiers, options) {
        modifiers = modifiers || 0;
        var key = normalizedKeyName(keyName, modifiers);
        if (!key)
            return null;
        var chord = {
            key: key,
            alt: !!(modifiers & Qt.AltModifier),
            ctrl: !!(modifiers & Qt.ControlModifier),
            shift: !!(modifiers & Qt.ShiftModifier)
        };
        if (key === "?")
            chord.shift = false;
        return bindingForChord(target, chord, options);
    }

    function normalizedKeyName(keyName, modifiers) {
        var key = String(keyName || "").toLowerCase();
        if ((key === "/" || key === "slash") && (modifiers & Qt.ShiftModifier))
            return "?";
        if (key === "question" || key === "questionmark")
            return "?";
        if (key === "enter" || key === "return")
            return "return";
        if (key === "del" || key === "delete")
            return "delete";
        if (key === "space")
            return "space";
        if (key.length === 1)
            return key;
        return "";
    }

    function parseChord(spec, defaults) {
        if (spec === undefined || spec === null || spec === "")
            return defaults || null;
        if (typeof spec === "object") {
            var obj = {
                key: normalizedKeyName(spec.key || "", 0),
                alt: spec.alt === true || spec.altModifier === true,
                ctrl: spec.ctrl === true || spec.control === true || spec.ctrlModifier === true,
                shift: spec.shift === true || spec.shiftModifier === true
            };
            if (obj.key === "?")
                obj.shift = false;
            return obj.key ? obj : (defaults || null);
        }
        var parts = String(spec).split("+").map(function(part) { return part.trim().toLowerCase(); })
            .filter(function(part) { return part.length > 0; });
        var chord = { key: "", alt: false, ctrl: false, shift: false };
        for (var i = 0; i < parts.length; i += 1) {
            var part = parts[i];
            if (part === "alt" || part === "option")
                chord.alt = true;
            else if (part === "ctrl" || part === "control")
                chord.ctrl = true;
            else if (part === "shift")
                chord.shift = true;
            else if (part === "enter" || part === "return")
                chord.key = "return";
            else if (part === "delete" || part === "del")
                chord.key = "delete";
            else if (part === "tab")
                chord.key = "tab";
            else
                chord.key = normalizedKeyName(part, 0);
        }
        if (!chord.key)
            return defaults || null;
        if (chord.key === "?" || (chord.key === "/" && chord.shift)) {
            chord.key = "?";
            chord.shift = false;
        }
        return chord;
    }

    function chordKey(chord) {
        if (!chord || !chord.key)
            return "";
        var parts = [];
        if (chord.ctrl) parts.push("ctrl");
        if (chord.alt) parts.push("alt");
        if (chord.shift && chord.key !== "?") parts.push("shift");
        parts.push(String(chord.key).toLowerCase());
        return parts.join("+");
    }

    function chordLabel(chord) {
        if (!chord || !chord.key)
            return "";
        var parts = [];
        if (chord.ctrl) parts.push("Ctrl");
        if (chord.alt) parts.push("Alt");
        if (chord.shift && chord.key !== "?") parts.push("Shift");
        if (chord.key === "?")
            parts.push("?");
        else if (chord.key === "return")
            parts.push("Enter");
        else if (chord.key === "delete")
            parts.push("Delete");
        else if (chord.key === "tab")
            parts.push("Tab");
        else
            parts.push(String(chord.key).toUpperCase());
        return parts.join("+");
    }

    function indicatorList(target, bindings) {
        var list = [];
        for (var i = 0; i < bindings.length; i += 1) {
            var binding = bindings[i];
            if (!binding || !binding.indicator || binding.enabled === false)
                continue;
            if (!indicatorEligible(target, binding))
                continue;
            list.push({
                id: binding.id,
                label: binding.label,
                shortcut: binding.shortcut,
                chord: binding.chord,
                position: binding.position || "inline",
                role: binding.role || "",
                kind: binding.kind || ""
            });
        }
        list.sort(function(a, b) {
            var order = { "slider-leading": 0, "inline": 1, "slider-trailing": 2 };
            return (order[a.position] === undefined ? 1 : order[a.position]) - (order[b.position] === undefined ? 1 : order[b.position]);
        });
        return list;
    }

    function indicatorEligible(target, binding) {
        if (!binding)
            return false;
        if (binding.id === "primary")
            return !!target.switchActions && !(target.control && target.control.kind === "slider");
        if (binding.id === "decrease" || binding.id === "increase")
            return !!target.control && target.control.kind === "slider";
        if (binding.id === "copy")
            return Semantics.actionRole({ id: binding.actionId, label: binding.label }) === "copy";
        if (binding.id === "expand")
            return true;
        return false;
    }

    function indicators(target, options) {
        return resolve(target, options).indicators;
    }

    function menuSectionsFor(target, bindings, mode) {
        var sections = [];
        var main = [], controls = [], actions = [], context = [], convenience = [], navigation = [];
        for (var i = 0; i < (bindings || []).length; i += 1) {
            var binding = bindings[i];
            if (!binding || binding.enabled === false)
                continue;
            if (mode === "actions") {
                if (binding.menu === false)
                    continue;
                if (binding.id === "help")
                    continue;
            } else {
                if (binding.help === false)
                    continue;
            }
            if (binding.id === "action-menu")
                continue;
            var row = {
                id: binding.id,
                label: binding.label || binding.id,
                description: binding.description || "",
                shortcut: binding.shortcut || "",
                enabled: binding.enabled !== false,
                icon: binding.icon || ""
            };
            if (binding.group === "primary")
                main.push(row);
            else if (binding.group === "secondary")
                main.push(row);
            else if (binding.group === "control")
                controls.push(row);
            else if (binding.group === "convenience")
                convenience.push(row);
            else if (binding.group === "menu")
                context.push(row);
            else
                actions.push(row);
        }
        if (mode === "help") {
            var digitRow = null;
            for (var di = 0; di < (bindings || []).length; di += 1) {
                if (bindings[di] && bindings[di].id === "set-value:0")
                    digitRow = { id: "help:digits", label: "Set value (0–90%)", description: "", shortcut: "Alt+0–9", enabled: false };
            }
            if (digitRow)
                convenience.push(digitRow);
            navigation.push({ id: "help:nav", label: "Move selection", description: "", shortcut: "Up/Down · Ctrl H/J/K/L", enabled: false });
            navigation.push({ id: "help:edit", label: "Edit query", description: "", shortcut: "Ctrl A/V/X/Z/W", enabled: false });
            navigation.push({ id: "help:escape", label: "Back, then dismiss", description: "", shortcut: "Esc", enabled: false });
            navigation.push({ id: "help:tab", label: "Expand or navigate", description: "", shortcut: "Tab / Shift+Tab", enabled: false });
            navigation.push({ id: "help:menu", label: "Contextual actions", description: "", shortcut: "Alt+Enter", enabled: false });
            navigation.push({ id: "help:shortcuts", label: "This shortcut list", description: "", shortcut: "Alt+?", enabled: false });
            if (target && target.interactions && target.interactions.expand && target.interactions.expand.indicator === true)
                navigation.push({ id: "help:expand", label: "Expand actions", description: "", shortcut: "Tab", enabled: false });
        }
        function push(title, rows) {
            if (rows.length > 0)
                sections.push({ title: title, rows: rows });
        }
        if (mode === "actions") {
            push("Main", main);
            push("Controls", controls);
            push("Actions", actions);
            push("Related", context);
            push("More", convenience);
        } else {
            push("Main actions", main);
            push("Controls", controls);
            push("Actions", actions);
            push("Related", context);
            push("Convenience", convenience);
            push("Keyboard", navigation);
        }
        return sections;
    }

    function recipeHasClose(recipe) {
        for (var i = 0; i < (recipe || []).length; i += 1) {
            if (recipe[i] && recipe[i].kind === "close")
                return true;
        }
        return false;
    }

    function stripClose(recipe) {
        return (recipe || []).filter(function(command) { return command && command.kind !== "close"; });
    }

    function normalizeRecipe(recipe) {
        return CommandSpec.normalizeRecipe(recipe);
    }

    function switchActionLabel(target, role) {
        var map = target && target.switchActions;
        if (!map || !map[role])
            return "";
        return map[role].label || map[role].title || "";
    }

    function resolveLegacy(target, options) {
        return RecipeResolver.effectiveInteractions(target, options);
    }

    function hasInteraction(target, key) {
        if (!target) return false;
        var interactions = RecipeResolver.effectiveInteractions(target);
        return interactions && interactions[key] !== undefined;
    }

    function recipeFor(target, key) {
        if (!target) return null;
        var interactions = RecipeResolver.effectiveInteractions(target);
        if (!interactions || !interactions[key])
            return null;
        return interactions[key].recipe || null;
    }

    function labelFor(target, key) {
        if (!target) return "";
        var interactions = RecipeResolver.effectiveInteractions(target);
        if (!interactions || !interactions[key])
            return "";
        return interactions[key].label || "";
    }

    function availableKeys(target) {
        if (!target) return [];
        var interactions = RecipeResolver.effectiveInteractions(target);
        if (!interactions) return [];
        return Object.keys(interactions);
    }
}
