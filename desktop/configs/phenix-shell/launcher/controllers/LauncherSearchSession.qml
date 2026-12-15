import QtQuick
import QtQml
import qs.services
import "../logic/"
import "../logic/RoutingTree.js" as RoutingTree
import "../providers/ProviderContract.js" as Contract

Item {
    readonly property var tracer: Logger.scope("launcher.searchSession", { category: "launcher" })
    readonly property var prof: Profiler.scope("launcher.searchSession", { category: "launcher" })
    id: root

    property var controller: null
    property string query: ""
    property var backends: []
    property var providerExtensions: []
    property var reservedProviderScopes: []
    property var providerSnapshot: null
    property int providerSerial: 0
    property var cancelProviderSearch: null
    property int providerRequest: 0

    Timer {
        id: providerDeadline
        property var expire: null
        interval: 10000
        onTriggered: if (expire) expire()
    }

    function stopProviderSearch() {
        providerDeadline.stop();
        providerDeadline.expire = null;
        providerRequest += 1;
        var cancel = cancelProviderSearch;
        cancelProviderSearch = null;
        if (cancel) {
            // The request is already invalidated even if cancellation throws.
            try { cancel(); } catch (_) {}
        }
    }

    onProviderExtensionsChanged: {
        providerSnapshot = null;
        if (hasUserQuery(query))
            updateQuery(query);
    }

    function dispatchProviderAction(target, action) {
        return Contract.dispatch(providerSnapshot, providerExtensions, target.nodeId,
            target.metadata?.providerNonce, action.id);
    }
    property var routingTree: null
    property int maxResults: 12
    property bool loading: false
    property int generation: 0
    property int asyncGeneration: 0
    property int queryRevision: 0
    property var asyncBackendQueries: ({})

    signal resultsClearRequested()
    signal searchStarted(string text, int generation, int revision)
    signal searchCompleted(string text, int generation, int revision, var output)
    signal resultsAvailable(string text, int generation, int revision, var rows, var output)

    Timer {
        id: searchTimer
        interval: 40
        repeat: false
        onTriggered: root.startSearch(root.query, root.generation, true)
    }

    function hasUserQuery(text) {
        return String(text || "").trim().length > 0;
    }

    function cancelPendingAsyncSearches() {
        var states = asyncBackendQueries || {};
        // Detach first. Some backends can finish synchronously during cancel.
        asyncBackendQueries = {};
        loading = false;
        asyncGeneration += 1;
        stopProviderSearch();
        for (var key in states) {
            var state = states[key];
            if (!state || !state.pending || !state.backend)
                continue;
            if (typeof state.backend.cancelAsyncSearch === "function")
                state.backend.cancelAsyncSearch(state.pending, state.generation || 0);
        }
    }

    function clearSearchState() {
        searchTimer.stop();
        providerSnapshot = null;
        cancelPendingAsyncSearches();
        resultsClearRequested();
        if (controller)
            controller.clearSearchOutputState();
    }

    function updateQuery(text) {
        tracer.trace("updateQuery", function() { return { textLen: (text || "").length, revision: queryRevision + 1 }; });
        searchTimer.stop();
        providerSnapshot = null;
        queryRevision += 1;
        generation += 1;
        query = text || "";
        cancelPendingAsyncSearches();
        if (controller)
            controller.selectedActionIndex = 0;

        if (!hasUserQuery(query)) {
            tracer.debug("updateQuery", function() { return { action: "clear", queryEmpty: true }; });
            resultsClearRequested();
            if (controller)
                controller.clearSearchOutputState();
            return;
        }

        searchTimer.restart();
    }

    function reset() {
        tracer.info("reset", function() { return { wasQuery: query, wasLoading: loading }; });
        query = "";
        generation += 1;
        queryRevision += 1;
        clearSearchState();
    }

    function requestSearch(text, requestGeneration) {
        startSearch(text || "", requestGeneration, false);
    }

    function _startSearch(text, requestGeneration, bumpAsyncGeneration) {
        if (requestGeneration !== root.generation || text !== root.query) {
            tracer.debug("startSearch", function() {
                return {
                    action: "ignored-stale-query",
                    text: text,
                    generation: requestGeneration,
                    currentGeneration: root.generation
                };
            });
            return;
        }
        if (!hasUserQuery(text)) {
            tracer.debug("startSearch", function() { return { action: "ignored-empty-query", generation: requestGeneration }; });
            clearSearchState();
            return;
        }
        tracer.info("startSearch", function() { return { text: text, generation: requestGeneration, bump: bumpAsyncGeneration }; });
        var ag = bumpAsyncGeneration ? (root.asyncGeneration += 1) : root.asyncGeneration;
        var revision = root.queryRevision;
        function isCurrent() {
            return root.generation === requestGeneration
                && root.queryRevision === revision
                && root.asyncGeneration === ag
                && root.query === text
                && root.hasUserQuery(root.query);
        }

        root.stopProviderSearch();
        root.providerSnapshot = null;
        var backendPorts = BackendContract.adaptAll(root.backends || []);
        var providerRoute = Contract.matchScope(root.providerExtensions, backendPorts, text, root.reservedProviderScopes);
        if (providerRoute) {
            searchStarted(text, requestGeneration, revision);
            if (!isCurrent()) return;
            var queryInfo = Tokenize.tokenize(providerRoute.request.text);
            var done = false;
            var providerRequestId = root.providerRequest;
            function publish(response) {
                if (done || !isCurrent() || providerRequestId !== root.providerRequest) return;
                done = true;
                providerDeadline.stop();
                providerDeadline.expire = null;
                root.cancelProviderSearch = null;
                root.loading = false;
                var snapshot = Contract.search(providerRoute, ++root.providerSerial, response, maxResults);
                if (!isCurrent()) return;
                var shownRows = snapshot.rows;
                if (!shownRows.length) {
                    var message = snapshot.error ? qsTr("Provider unavailable") : qsTr("No matching results");
                    shownRows = [{ id: "provider-status", nodeId: "provider-status", kind: "backend-result",
                        title: message, selectable: false, children: [], actions: [] }];
                }
                var output = { rows: shownRows, query: queryInfo, queryRevision: revision, providerError: snapshot.error,
                    directive: { active: true, prefix: providerRoute.scope, raw: text,
                        searchRaw: providerRoute.request.text, backendIds: [] } };
                root.searchCompleted(text, requestGeneration, revision, output);
                if (!isCurrent()) return;
                root.providerSnapshot = snapshot;
                root.resultsAvailable(text, requestGeneration, revision, shownRows, output);
            }
            var registration = providerRoute.registration;
            if (registration && registration.enabled && typeof registration.provider.searchAsync === "function") {
                root.loading = true;
                try {
                    var cancel = registration.provider.searchAsync(providerRoute.request, publish);
                    if (!done && isCurrent() && providerRequestId === root.providerRequest) {
                        root.cancelProviderSearch = typeof cancel === "function" ? cancel : null;
                        providerDeadline.expire = function() {
                            var cancelTimedOut = root.cancelProviderSearch;
                            // Publish timeout before cancel can synchronously reply.
                            publish({ error: "timed-out", nodes: [] });
                            if (cancelTimedOut) {
                                try { cancelTimedOut(); } catch (_) {}
                            }
                        };
                        providerDeadline.start();
                    } else if (!done && typeof cancel === "function") {
                        cancel();
                    }
                } catch (_) {
                    publish({ error: "provider-failed", nodes: [] });
                }
            } else {
                publish(null);
            }
            return;
        }
        triggerAsyncBackends(text, requestGeneration, backendPorts);
        if (!isCurrent())
            return;
        searchStarted(text, requestGeneration, revision);
        if (!isCurrent())
            return;
        Engine.searchAsync(backendPorts, text, stateForSearch(), searchOptions(), isCurrent,
            function(output) {
                if (!output || !isCurrent())
                    return;

                output.queryRevision = revision;
                root.searchCompleted(text, requestGeneration, revision, output);
                // A completion listener may synchronously amend the query.
                if (!isCurrent())
                    return;
                root.resultsAvailable(text, requestGeneration, revision, output.rows.slice(0, maxResults), output);
            }
        );
    }

    readonly property var startSearch: prof.fn("startSearch", _startSearch)

    function stateForSearch() {
        return controller ? controller.stateForSearch() : {};
    }

    function searchOptions() {
        return controller ? controller.searchOptions() : {};
    }

    function _triggerAsyncBackends(text, currentGeneration, providedPorts) {
        if (!hasUserQuery(text)) {
            tracer.trace("triggerAsyncBackends", function() {
                return { action: "ignored-empty-query", generation: currentGeneration };
            });
            return;
        }

        tracer.trace("triggerAsyncBackends", function() { return { text: text, generation: currentGeneration }; });
        var backendPorts = providedPorts || BackendContract.adaptAll(root.backends || []);
        if (Contract.matchScope(root.providerExtensions, backendPorts, text, root.reservedProviderScopes))
            return;
        var route = RoutingTree.routeQuery(root.routingTree, text);
        var directive = route && route.endpoints && route.endpoints.length > 0
            ? Engine.buildDirectiveFromRoute(text, route, backendPorts)
            : Tokenize.parseDirective(text, backendPorts);
        var parsedQuery = Tokenize.tokenize(directive.searchRaw || "");

        for (let i = 0; i < backendPorts.length; i += 1) {
            let backend = backendPorts[i];
            if (!backend.enabled || !backend.asyncCapable)
                continue;
            if (!backend.shouldParticipate(text, directive, parsedQuery))
                continue;
            if (directive.active && directive.backendIds.indexOf(backend.backendId) < 0)
                continue;

            let key = backend.backendId;
            let state = asyncBackendQueries[key] || {};
            if (state.ready === text || state.pending === text)
                continue;

            beginAsyncBackendSearch(backend, key, text, currentGeneration);

            backend.searchAsync(text, function(newResults) {
                receiveAsyncBackendResults(backend, key, text, currentGeneration, newResults || []);
            });
        }
    }

    readonly property var triggerAsyncBackends: prof.fn("triggerAsyncBackends", _triggerAsyncBackends)

    function beginAsyncBackendSearch(backend, key, text, requestGeneration) {
        tracer.debug("beginAsyncBackendSearch", function() { return { key: key, text: text, backend: backend.backendId }; });
        var state = asyncBackendQueries[key] || {};
        state.pending = text;
        state.ready = "";
        state.backend = backend;
        state.generation = requestGeneration ?? root.generation;
        asyncBackendQueries[key] = state;
        backend.beginAsyncSearch(text);
        refreshLoading();
    }

    function receiveAsyncBackendResults(backend, key, text, requestGeneration, update) {
        var state = asyncBackendQueries[key];
        if (requestGeneration !== root.generation || text !== root.query || !hasUserQuery(root.query)
            || state?.pending !== text || state.generation !== requestGeneration || state.backend !== backend) {
            tracer.debug("receiveAsyncBackendResults", function() { return { key: key, text: text, stale: true, requestGeneration: requestGeneration, currentGen: root.generation }; });
            return;
        }

        tracer.info("receiveAsyncBackendResults", function() { return { key: key, text: text, generation: requestGeneration, updateCount: (update || []).length }; });
        state.pending = "";
        state.ready = text;
        state.backend = backend;
        state.generation = requestGeneration;
        asyncBackendQueries[key] = state;
        backend.finishAsyncSearch(text, update || []);
        refreshLoading();
        root.asyncGeneration += 1;
        requestSearch(text, requestGeneration);
    }

    function refreshLoading() {
        loading = hasPendingAsyncBackends();
    }

    function hasPendingAsyncBackends() {
        for (var key in asyncBackendQueries || {}) {
            if (asyncBackendQueries[key] && asyncBackendQueries[key].pending)
                return true;
        }
        return false;
    }
}
