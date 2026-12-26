import Quickshell.Io
import qs.kernel
import qs.utils

ShellPlugin {
    id: root

    surface: LiveLauncher {
        required property ScreenHost host
        screen: host.screen
        shellScreenState: host.surfaces.dashboard ?? null
    }

    // The launcher on the focused screen, or on any screen for debugging.
    function current() {
        return Shell.anySurface(pluginId);
    }

    // An argument is JSON options or the text to search for.
    function parsed(arg) {
        try {
            return JSON.parse(arg);
        } catch (e) {
            return arg;
        }
    }

    function toggle(...options) {
        const launcher = Shell.focusedSurface(pluginId);
        if (launcher?.visible) launcher.close();
        else launcher?.open(...options);
    }

    IpcHandler {
        target: IpcTargets.name("launcher")
        function open() {
            Shell.focusedSurface(root.pluginId)?.open();
        }
        function openWith(arg: string) {
            Shell.focusedSurface(root.pluginId)?.open(root.parsed(arg));
        }
        function close() {
            Shell.focusedSurface(root.pluginId)?.close();
        }
        function toggle() {
            root.toggle();
        }
        function toggleWith(arg: string) {
            root.toggle(root.parsed(arg));
        }

        // Semantic interaction IPC — drives launcher state via semantic actions, not key events
        function state(arg: string): string {
            const launcher = root.current();
            const includeVisual = String(arg || "").toLowerCase() === "visual"
                || String(arg || "").toLowerCase() === "true"
                || String(arg || "").toLowerCase() === "1";
            return launcher
                ? launcher.interactionStateJson(includeVisual)
                : root.launcherError("state", "no_launcher", "No launcher instance available");
        }
        function visualState(): string {
            const launcher = root.current();
            return launcher
                ? launcher.interactionStateJson(true)
                : root.launcherError("visualState", "no_launcher", "No launcher instance available");
        }
        function interact(action: string, arg: string): string {
            const launcher = root.current();
            return launcher
                ? launcher.interact(action, arg || "")
                : root.launcherError(action, "no_launcher", "No launcher instance available");
        }
        function interactJson(payload: string): string {
            const launcher = root.current();
            return launcher
                ? launcher.interactJson(payload || "{}")
                : root.launcherError("interactJson", "no_launcher", "No launcher instance available");
        }
        // Convenience wrappers — route through interactJson for consistency
        function setQuery(query: string): string {
            const launcher = root.current();
            return launcher
                ? launcher.interactJson(JSON.stringify({ action: "setQuery", query: query }))
                : root.launcherError("setQuery", "no_launcher", "No launcher instance available");
        }
        function typeText(text: string): string {
            const launcher = root.current();
            return launcher
                ? launcher.interactJson(JSON.stringify({ action: "typeText", text: text }))
                : root.launcherError("typeText", "no_launcher", "No launcher instance available");
        }
        function backspace(count: string): string {
            const launcher = root.current();
            return launcher
                ? launcher.interactJson(JSON.stringify({ action: "backspace", count: Number(count || 1) }))
                : root.launcherError("backspace", "no_launcher", "No launcher instance available");
        }
        function moveSelection(delta: string): string {
            const launcher = root.current();
            return launcher
                ? launcher.interactJson(JSON.stringify({ action: "moveSelection", delta: Number(delta || 0) }))
                : root.launcherError("moveSelection", "no_launcher", "No launcher instance available");
        }
        function expandSelected(): string {
            const launcher = root.current();
            return launcher
                ? launcher.interactJson(JSON.stringify({ action: "expandSelected" }))
                : root.launcherError("expandSelected", "no_launcher", "No launcher instance available");
        }
        function collapseSelected(): string {
            const launcher = root.current();
            return launcher
                ? launcher.interactJson(JSON.stringify({ action: "collapseSelected" }))
                : root.launcherError("collapseSelected", "no_launcher", "No launcher instance available");
        }
        function activateSelected(arg: string): string {
            let payload = { action: "activateSelected" };
            try { if (arg) payload = Object.assign(payload, JSON.parse(arg)); } catch (e) {}
            const launcher = root.current();
            return launcher
                ? launcher.interactJson(JSON.stringify(payload))
                : root.launcherError("activateSelected", "no_launcher", "No launcher instance available");
        }
    }

    IpcHandler {
        target: IpcTargets.name("query")
        function pipeline(query: string): string {
            return root.current()?.queryPipeline(query) ?? "{}";
        }
        function policies(query: string): string {
            return root.current()?.queryPolicies(query) ?? "{}";
        }
        function benchmark(arg: string): string {
            return root.current()?.debugBenchmark(arg) ?? "{}";
        }
        function benchmarkV2(arg: string): string {
            return root.current()?.debugBenchmarkV2(arg) ?? "{}";
        }
        function cases(): string {
            return root.current()?.queryCases() ?? "{}";
        }
        function runCases(): string {
            return root.current()?.queryRunCases() ?? "{}";
        }
        function visual(query: string): string {
            return root.current()?.queryVisual(query) ?? "{}";
        }
        function visualState(): string {
            return root.current()?.queryVisualState() ?? "{}";
        }
        function visualApply(query: string): string {
            return root.current()?.queryVisualApply(query) ?? "{}";
        }
        function visualDebug(enabled: string): string {
            return root.current()?.queryVisualDebug(enabled) ?? "{}";
        }

        // Debug V2 IPC endpoints (canonical Evaluation-based)
        function debugOverview(args: string): string {
            return root.current()?.debugOverview(args) ?? "{}";
        }
        function debugInspect(args: string): string {
            return root.current()?.debugInspect(args) ?? "{}";
        }
        function debugPolicies(args: string): string {
            return root.current()?.debugPolicies(args) ?? "{}";
        }
        function debugFind(args: string): string {
            return root.current()?.debugFind(args) ?? "{}";
        }
        function debugAction(args: string): string {
            return root.current()?.debugAction(args) ?? "{}";
        }
        function debugStats(args: string): string {
            return root.current()?.debugStats(args) ?? "{}";
        }
        function debugRaw(args: string): string {
            return root.current()?.debugRaw(args) ?? "{}";
        }
    }

    function launcherError(action, code, message) {
        return JSON.stringify({
            version: 1, type: "launcherInteraction", ok: false,
            action: action || "", before: null, after: null,
            result: null,
            error: { code: code, message: message }
        });
    }
}
