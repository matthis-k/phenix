import Quickshell
import qs.services
import "../providers/WebProvider.js" as WebProvider

LauncherBackendBase {
    id: root

    // Injected by the visible launcher to acquire an activation token.
    property var launchApplication: (command, desktopId) => Quickshell.execDetached({ command: command })

    readonly property var tracer: Logger.scope("backend.webSearch", { category: "backend" })
    readonly property var prof: Profiler.scope("backend.webSearch", { category: "backend" })

    category: qsTr("Web Search")

    backendId: "web"
    name: qsTr("Web Search")
    helpDescription: qsTr("Search the web in the default browser")
    helpIcon: "internet-web-browser"
    helpPrefixes: ["@web"]
    priority: 20
    maxResults: 1
    routes: [
        { prefix: "@web", priority: 20, combine: "exclusive", afterEmpty: "fallthrough" },
        { priority: 0, combine: "shared", afterEmpty: "fallthrough" }
    ]

    function rootNode(query, context) {
        if (root.isEmptyScope(query, context)) return root.hintRoot(qsTr("Type something to search the web for"), context);
        return root.backendRootDto(root.resultNodes(query, context));
    }

    function resultNodes(query, context) {
        const directive = context?.directive;
        const explicitlyScoped = directive?.active === true && (directive.backendIds || []).includes(root.backendId);
        const intent = WebProvider.interpret(query?.raw, explicitlyScoped);
        if (!intent) return [];

        const queryTokens = (query?.tokens || []).map(token => token.raw);
        const open = intent.mode === "address";
        const explicit = intent.mode === "explicit-web";
        const action = open ? { query: intent.query, mode: "address" } : { query: intent.query };

        return [root.node({
            id: (open ? "address:" : "web:") + intent.query,
            kind: "desktop-action", label: intent.query,
            subtitle: open ? qsTr("Open address in browser") : qsTr("Search Web"),
            icon: root.helpIcon, aliases: ["web", "search", "browser"],
            keywords: ["web", "search", "browser", intent.query],
            behavior: { tokenPolicy: { tokens: queryTokens, weight: 1.0 } },
            actionList: [root.action(open ? "open-address" : "search", open ? qsTr("Open address") : qsTr("Search"), action)],
            semanticTerms: [{ triggers: ["search", "web", "browser"], matches: ["search", "web", "browser"], field: "semantic", score: 0.74, weight: 0.34 }],
            meta: open || explicit ? { openAddress: open, explicitWebIntent: explicit } : {}
        })];
    }

    function activate(result, action) {
        tracer.info("activate", function() { return { resultId: result ? result.id : null, testMode: TestMode.isActive }; });
        if (TestMode.isActive)
            return;

        const metadata = result ? result.metadata || {} : {};
        const cmdAction = metadata.action || {};
        const searchQuery = metadata.query || cmdAction.query || (action && action.payload && action.payload.query) || "";
        if (!searchQuery)
            return;

        // Open a URI using the system association, not raw text in a chosen browser binary.
        const mode = action?.payload?.mode === "address" ? "address" : "search";
        const url = WebProvider.launchUrl({ mode, query: searchQuery });
        if (!url) return false;
        root.launchApplication(["phenix-graphical-launch", "phenix-desktop-launch", "--open", url], "");
    }
}
