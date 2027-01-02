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

    Timer {
        id: searchDeadline
        property var expire: null
        interval: 10000
        onTriggered: {
            var expireCallback = expire;
            expire = null;
            if (expireCallback)
                expireCallback();
        }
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
    property string searchError: ""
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

    function queriesShareResults(previous, next) {
        return !!previous && hasUserQuery(next)
            && (next.startsWith(previous) || previous.startsWith(next));
    }

    function failureRow(message, stage) {
        var detail = String(message || qsTr("The launcher could not evaluate this query"));
        return {
            id: "launcher:search-error",
            nodeId: "launcher:search-error",
            source: "launcher",
            backendId: "launcher",
            kind: "status",
            title: qsTr("Search unavailable"),
            label: qsTr("Search unavailable"),
            subtitle: detail,
            icon: "dialog-error-symbolic",
            iconColor: null,
            depth: 0,
            placement: "standalone",
            score: 0,
            ownScore: 0,
            ownVisible: true,
            visible: true,
            selectable: false,
            executable: false,
            hasAction: false,
            canExecuteNow: false,
            expandable: false,
            alwaysExpanded: false,
            actions: [],
            children: [],
            breadcrumbs: [],
            breadcrumbText: "",
            enter: { type: "noop" },
            shiftEnter: { type: "noop" },
            metadata: { searchError: true, stage: stage || "" }
        };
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
            if (typeof state.backend.cancelAsyncSearch === "function") {
                try {
                    state.backend.cancelAsyncSearch(state.pending, state.generation || 0);
                } catch (error) {
                    tracer.warn("cancelAsyncBackendFailed", function() {
                        return { key: key, backendId: state.backend.backendId || "", error: String(error) };
                    });
                }
            }
        }
    }

    function clearSearchState() {
        searchTimer.stop();
        searchDeadline.stop();
        searchDeadline.expire = null;
        providerSnapshot = null;
        searchError = "";
        cancelPendingAsyncSearches();
        resultsClearRequested();
        if (controller)
            controller.clearSearchOutputState();
    }

    function updateQuery(text) {
        tracer.trace("updateQuery", function() { return { textLen: (text || "").length, revision: queryRevision + 1 }; });
        searchTimer.stop();
        searchDeadline.stop();
        searchDeadline.expire = null;
        providerSnapshot = null;
        searchError = "";
        var nextQuery = text || "";
        var previousResultsQuery = controller && controller.resultsQuery ? String(controller.resultsQuery) : "";
        queryRevision += 1;
        generation += 1;
        query = nextQuery;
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

        if (previousResultsQuery && !queriesShareResults(previousResultsQuery, query)) {
            tracer.debug("updateQuery", function() {
                return { action: "clear-unrelated-results", previousResultsQuery: previousResultsQuery, query: query };
            });
            resultsClearRequested();
            if (controller)
                controller.clearSearchOutputState();
        }

        searchTimer.restart();
    }

    function reset() {
        tracer.info("reset", function() { return { wasQuery: query, wasLoading: loading }; });
        query = "";
        searchError = "";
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

        function publishFailure(stage, error) {
            if (!isCurrent())
                return;
            searchDeadline.stop();
            searchDeadline.expire = null;
            var message = error && error.message ? error.message : String(error || "");
            tracer.error("searchFailed", function() { return { stage: stage, query: text, error: message }; });
            root.loading = false;
            root.searchError = message || "search-failed";
            var queryInfo = null;
            try { queryInfo = Tokenize.tokenize(text); }
            catch (_) { queryInfo = { raw: text, tokens: [], isEmpty: false, lastTokenEmpty: false }; }
            var output = {
                rows: [failureRow(message, stage)],
                query: queryInfo,
                queryRevision: revision,
                error: { code: "search-failed", stage: stage, message: message },
                directive: {
                    active: false, raw: text, searchRaw: text, prefix: "",
                    label: "All", tags: [], kinds: [], backendIds: []
                }
            };
            try {
                root.searchCompleted(text, requestGeneration, revision, output);
                if (!isCurrent())
                    return;
                root.resultsAvailable(text, requestGeneration, revision, output.rows, output);
            } catch (publishError) {
                tracer.error("publishFailureFailed", function() { return { error: String(publishError) }; });
            }
        }

        root.stopProviderSearch();
        root.providerSnapshot = null;
        var backendPorts = BackendContract.adaptAll(root.backends || []);
        var providerRoute = null;
        try {
            providerRoute = Contract.matchScope(root.providerExtensions, backendPorts, text, root.reservedProviderScopes);
        } catch (error) {
            tracer.warn("providerScopeFailed", function() { return { error: String(error) }; });
        }
        if (providerRoute) {
            try {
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
                try {
                    var snapshot = null;
                    try {
                        snapshot = Contract.search(providerRoute, ++root.providerSerial, response, maxResults);
                    } catch (error) {
                        tracer.warn("providerSearchFailed", function() { return { error: String(error) }; });
                        snapshot = { rows: [], actions: {}, scope: providerRoute.scope,
                            nonce: root.providerSerial, registration: providerRoute.registration,
                            error: "provider-failed", incomplete: false };
                    }
                    if (!isCurrent()) return;
                    root.searchError = snapshot.error || "";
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
                } catch (error) {
                    publishFailure("providerPublish", error);
                }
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
            } catch (error) {
                publishFailure("provider", error);
            }
            return;
        }
        try {
            triggerAsyncBackends(text, requestGeneration, backendPorts);
            if (!isCurrent())
                return;
            searchStarted(text, requestGeneration, revision);
            if (!isCurrent())
                return;
            searchDeadline.expire = function() {
                if (!isCurrent())
                    return;
                publishFailure("timeout", new Error(qsTr("Search timed out")));
                root.asyncGeneration += 1;
                if (hasPendingAsyncBackends()) {
                    cancelPendingAsyncSearches();
                    refreshLoading();
                }
            };
            searchDeadline.start();
            Engine.searchAsync(backendPorts, text, stateForSearch(), searchOptions(), isCurrent,
                function(output) {
                    if (!output || !isCurrent())
                        return;
                    searchDeadline.stop();
                    searchDeadline.expire = null;
                    try {
                        output.queryRevision = revision;
                        root.searchError = output.error
                            ? (output.error.message || output.error.code || "search-failed") : "";
                        root.searchCompleted(text, requestGeneration, revision, output);
                        // A completion listener may synchronously amend the query.
                        if (!isCurrent())
                            return;
                        root.resultsAvailable(text, requestGeneration, revision,
                            output.rows.slice(0, maxResults), output);
                    } catch (error) {
                        publishFailure("publishResults", error);
                    }
                }
            );
        } catch (error) {
            publishFailure("search", error);
        }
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
        try {
            if (Contract.matchScope(root.providerExtensions, backendPorts, text, root.reservedProviderScopes))
                return;
        } catch (error) {
            tracer.warn("providerScopeFailed", function() { return { error: String(error) }; });
        }
        var route = RoutingTree.routeQuery(root.routingTree, text);
        var directive = route && route.endpoints && route.endpoints.length > 0
            ? Engine.buildDirectiveFromRoute(text, route, backendPorts)
            : Tokenize.parseDirective(text, backendPorts);
        var parsedQuery = Tokenize.tokenize(directive.searchRaw || "");

        for (let i = 0; i < backendPorts.length; i += 1) {
            let backend = backendPorts[i];
            if (!backend.enabled || !backend.asyncCapable)
                continue;
            let participates = false;
            try {
                participates = backend.shouldParticipate(text, directive, parsedQuery);
            } catch (error) {
                tracer.warn("asyncBackendParticipationFailed", function() {
                    return { backendId: backend.backendId || "", error: String(error) };
                });
                continue;
            }
            if (!participates)
                continue;
            if (directive.active && directive.backendIds.indexOf(backend.backendId) < 0)
                continue;

            let key = backend.backendId;
            let state = asyncBackendQueries[key] || {};
            if (state.ready === text || state.pending === text)
                continue;

            try {
                if (!beginAsyncBackendSearch(backend, key, text, currentGeneration))
                    continue;
                backend.searchAsync(text, function(newResults) {
                    receiveAsyncBackendResults(backend, key, text, currentGeneration, newResults || []);
                });
            } catch (error) {
                failAsyncBackend(backend, key, text, currentGeneration, error);
            }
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
        state.error = "";
        asyncBackendQueries[key] = state;
        try {
            backend.beginAsyncSearch(text);
        } catch (error) {
            state.pending = "";
            state.ready = text;
            state.error = error && error.message ? error.message : String(error);
            asyncBackendQueries[key] = state;
            tracer.warn("beginAsyncBackendFailed", function() {
                return { key: key, backendId: backend.backendId || "", error: state.error };
            });
            refreshLoading();
            return false;
        }
        refreshLoading();
        return true;
    }

    function failAsyncBackend(backend, key, text, requestGeneration, error) {
        var state = asyncBackendQueries[key];
        if (!state || state.backend !== backend || state.generation !== requestGeneration)
            return;
        state.pending = "";
        state.ready = text || "";
        state.error = error && error.message ? error.message : String(error);
        asyncBackendQueries[key] = state;
        tracer.warn("asyncBackendFailed", function() {
            return { key: key, backendId: backend.backendId || "", error: state.error };
        });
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
        // A partial update is shown while the backend keeps searching.
        const partial = !!update && update.partial === true;
        state.pending = partial ? text : "";
        state.ready = partial ? "" : text;
        state.backend = backend;
        state.generation = requestGeneration;
        asyncBackendQueries[key] = state;
        try {
            backend.finishAsyncSearch(text, update || []);
        } catch (error) {
            state.error = error && error.message ? error.message : String(error);
            asyncBackendQueries[key] = state;
            tracer.warn("finishAsyncBackendFailed", function() {
                return { key: key, backendId: backend.backendId || "", error: state.error };
            });
        }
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
