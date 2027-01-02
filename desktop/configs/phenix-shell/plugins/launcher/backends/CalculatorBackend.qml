import QtQml
import Quickshell
import qs.services
import "../logic/EvaluationProfiles.js" as EvalProfiles
import "../providers" as Providers

LauncherBackendBase {
    id: root

    readonly property var tracer: Logger.scope("backend.calculator", { category: "backend" })
    readonly property var prof: Profiler.scope("backend.calculator", { category: "backend" })

    property string category: qsTr("Calculator")

    backendId: "calculator"
    name: qsTr("Calculator")
    helpDescription: qsTr("Evaluate math expressions")
    helpIcon: "accessories-calculator-symbolic"
    helpPrefixes: ["@calc", "@calculator", "="]
    priority: 100
    maxResults: 1
    routes: [
        { prefix: "@calc", priority: 100, combine: "exclusive", afterEmpty: "fallthrough" },
        { prefix: "@calculator", priority: 100, combine: "exclusive", afterEmpty: "fallthrough" },
        { prefix: "=", priority: 100, combine: "exclusive", afterEmpty: "fallthrough" },
        { priority: 0, combine: "shared", afterEmpty: "stop" }
    ]

    property Providers.CalculatorProvider provider: Providers.CalculatorProvider {}
    property var copyText: value => Quickshell.execDetached({ command: ["wl-copy", value] })

    function evaluate(expression, allowIncomplete) {
        return provider.evaluate(expression, allowIncomplete);
    }

    function formatResult(value) {
        return provider.formatResult(value);
    }

    function rootNode(query, context) {
        return root.backendRootDto(resultNodes(query, context), {
            behavior: { requestBoundResults: true, providerDiscovery: true }
        });
    }

    // Temporary compatibility adapter: keep legacy ranking, row IDs, and
    // action payloads intact until all providers share one arbiter.
    function resultNodes(query, context) {
        const explicitlyScoped = !!(context && context.directive && context.directive.active
            && (context.directive.backendIds || []).includes(root.backendId));
        if (explicitlyScoped && !query?.raw?.trim()) return [root.node({
            id: "calculator:hint", kind: "status", label: qsTr("Type a calculation"), icon: root.helpIcon,
            behavior: { selectable: false }, evaluationProfile: EvalProfiles.calculatorProfile(),
            meta: { discovery: { request: context.directive.raw, score: 0.99 } }
        })];
        if (!query) return [];
        const terms = (query.tokens || []).map(token => token.normalized).filter(Boolean);
        const candidates = provider.search({ text: query.raw, tokens: terms, explicitlyScoped: explicitlyScoped });
        return candidates.map(function(candidate) {
            const complete = candidate.kind !== "heading";
            const result = candidate.title;
            const expression = candidate.expression;
            return root.node({
                id: complete ? "calculator:result:" + expression : "calculator:preview",
                kind: complete ? "calculator-result" : "status",
                label: result,
                subtitle: candidate.subtitle,
                behavior: { selectable: complete },
                keywords: [expression],
                aliases: terms,
                icon: candidate.icon,
                actionList: candidate.actions.map(function(action) {
                    return root.action(action.id, action.label, { expression: expression, result: result, actionId: action.id });
                }),
                evaluationProfile: EvalProfiles.calculatorProfile(),
                meta: Object.assign({
                    computedFor: query.raw,
                    discovery: { request: context?.directive?.raw ?? query.raw, score: 0.99 }
                }, complete ? { expression: expression, result: result }
                    : { calculatorPreview: true, closingCount: candidate.closingCount })
            });
        });
    }

    function activate(result, action) {
        const metadata = result.metadata || {};
        const value = provider.copyValue(action?.id, metadata);
        if (typeof value === "string") {
            root.copyText(value);
            return true;
        }
        return false;
    }
}
