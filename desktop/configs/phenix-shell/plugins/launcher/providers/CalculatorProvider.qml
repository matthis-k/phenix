pragma ComponentBehavior: Bound
import QtQml
import "Arithmetic.js" as MathExpr

// Produces v1 candidates. The provider has no clipboard or global UI access.
QtObject {
    readonly property int version: 1
    readonly property string providerId: "phenix.calculator"
    readonly property string scope: "@calc"

    function search(request) {
        const expression = (request.text || "").trim();
        if (!expression || expression.length > 512
            || (request.explicitlyScoped === false && !MathExpr.looksLikeMath(expression)))
            return [];

        try {
            const evaluated = MathExpr.evaluate(expression, true);
            const complete = typeof evaluated === "number";
            const result = complete ? MathExpr.formatResult(evaluated) : evaluated.text;
            return [{
                id: complete ? "result" : "preview",
                kind: complete ? "result" : "heading",
                title: result,
                subtitle: complete ? "" : evaluated.hasHole
                    ? qsTr("Add the missing value") : qsTr("Close the parentheses"),
                icon: "accessories-calculator-symbolic",
                evidence: (request.tokens || []).map((_, index) => ({ token: index, quality: "exact" })),
                defaultAction: complete ? "copy" : "",
                actions: complete ? [
                    { id: "copy", label: qsTr("Copy result"), verb: "copy-text", target: result },
                    { id: "copy-expression", label: qsTr("Copy expression"), verb: "copy-text", target: expression }
                ] : [],
                expression: expression,
                closingCount: complete ? 0 : evaluated.closingCount
            }];
        } catch (_) {
            return []; // Invalid syntax is normal during live typing.
        }
    }

    function copyValue(actionId, metadata) {
        if (actionId === "copy") return metadata.result;
        if (actionId === "copy-expression") return metadata.expression;
        if (actionId === "copy-expression-result")
            return metadata.expression + " = " + metadata.result;
        return undefined;
    }

    function evaluate(expression, allowIncomplete) {
        return MathExpr.evaluate(expression, allowIncomplete);
    }

    function formatResult(value) {
        return MathExpr.formatResult(value);
    }
}
