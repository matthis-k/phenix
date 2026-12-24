import QtQuick
import QtTest
import "../backends" as Backend
import "../logic" as Logic
import "../policies" as Policies
import "../" as Launcher
import "../logic/RoutingTree.js" as Routes

TestCase {
    name: "CalculatorPreview"
    when: windowShown

    QtObject {
        id: session
        property var routingTree: Routes.makeTree()
    }
    Backend.CalculatorBackend { id: calculator; controller: session }
    Policies.DiscoveryEvidencePolicy {}
    Policies.TokenFlowPolicies {}
    Policies.ExpandRetainPolicies {}
    Policies.VisibleFlagPolicy {}
    Policies.FieldMatchPolicy { policyId: "field-match" }
    Logic.PolicyResolver { id: resolver; catalog: Launcher.PolicyRegistry.catalog }

    function search(text) {
        return Logic.Engine.search(Logic.BackendContract.adaptAll([calculator]), text,
            { expandedNodeIds: {} }, { routingTree: session.routingTree, policyResolver: resolver });
    }

    function test_live_typing() {
        const open = search("(1+");
        compare(open.rows[0].title, "(1 + …)");
        const close = search("(1+5)");
        compare(close.rows[0].title, "6");
        const unfinished = search("(1+5) ×");
        compare(unfinished.rows[0].title, "6 × …");
        compare(unfinished.rows[0].subtitle, "Add the missing value");
        const complete = search("(1+5) × 4");
        compare(complete.rows[0].title, "24");
        compare(complete.rows[0].actions.length, 2);
        compare(complete.rows[0].actions[0].payload.expression, "(1+5) × 4");
        compare(complete.rows[0].actions[0].payload.result, "24");
    }

    function test_keeps_precedence() {
        compare(search("2 + 3 *").rows[0].title, "2 + 3 × …");
        compare(search("2 * 3 +").rows[0].title, "6 + …");
        compare(search("2 + 3 * 4").rows[0].title, "14");
        compare(search("2 * (3+5").rows[0].title, "2 × (8)");
        compare(search("sqrt(3^2").rows[0].title, "sqrt(9)");
        compare(search("2 + sqrt(9)").rows[0].title, "5");
    }

    function test_explicit_and_unscoped_routes() {
        compare(search("= 6").rows[0].title, "6");
        compare(search("= (1 + 5) *").rows[0].title, "6 × …");
        compare(search("@calc (1 + 5) *").rows[0].title, "6 × …");
        compare(search("@calculator 4 ÷ 2").rows[0].title, "2");
        compare(search("6").rows.length, 0);
    }

    function test_uses_themeable_symbolic_icon() {
        compare(calculator.helpIcon, "accessories-calculator-symbolic");
        compare(search("18/4").rows[0].icon, "accessories-calculator-symbolic");
        compare(search("2 +").rows[0].icon, "accessories-calculator-symbolic");
    }

    function test_preview_cannot_activate() {
        const row = search("= 6 +").rows[0];
        compare(row.kind, "status");
        compare(row.selectable, false);
        verify(row.metadata.calculatorPreview);
        compare(row.actions.length, 0);
        verify(!row.canExecuteNow);
        verify(!Logic.Rows.isSelectable(row, {isEmpty: false}));
        compare(row.enter.type, "noop");
        compare(Logic.RecipeResolver.effectiveRecipe(row, "activate", {})[0].kind, "noop");
    }

    function test_invalid_inputs_are_not_previews() {
        for (const text of ["1 + *", "2 + )", "@calc alert(1)", "= 2 + 3hello",
                            "1/0", "1/0 +", "= 1.2.3 +", "wifi connect 123",
                            "= " + "(".repeat(600) + "3"]) {
            compare(search(text).rows.length, 0, text);
        }
    }
}
