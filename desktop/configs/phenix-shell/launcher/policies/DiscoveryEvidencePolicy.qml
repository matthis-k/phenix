import QtQml
import "../" as Launcher
import "../logic/"

QtObject {
    Component.onCompleted: {
        Launcher.PolicyRegistry.registerEvidence("provider-discovery", "own", function(node, query, ctx, args) {
            var discovery = node.meta && node.meta.discovery;
            var raw = ctx.directive ? ctx.directive.raw : query.raw;
            if (!ctx.providerDiscovery || !discovery || discovery.request !== raw) return [];
            var score = Math.max(0,Math.min(0.99,Number(discovery.score || 0)));
            var indexes = (query.tokens || []).map(function(token, index) { return index; });
            // The provider already matched the consumed scope and residual
            // terms; aggregate evidence preserves its calibrated score.
            var effective = indexes.length ? 1 - Math.pow(1-score,1/indexes.length) : score;
            return [Evidence.evidence("provider-discovery",{field:"provider-discovery",text:node.label,nodeId:node.id},
                "provider-match",effective,1,[],"resolved scoped discovery",{tokenIndexes:indexes})];
        });
    }
}
