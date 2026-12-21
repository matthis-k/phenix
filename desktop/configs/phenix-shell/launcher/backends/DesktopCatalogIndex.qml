pragma ComponentBehavior: Bound

import QtQml
import QtQml.WorkerScript
import "../logic/" as Logic
import "../logic/DesktopIntent.js" as Intent
import "../logic/SearchPostings.mjs" as Postings
import "../logic/EvaluationProfiles.js" as Profiles

// One published snapshot serves both provider intent and ordinary prefix
// search. Never mutate the tree referenced by an in-flight search.
QtObject {
    id: root

    required property var backend
    required property var entries
    property var current: null
    readonly property int batchBudgetMs: 2
    readonly property int batchNodeLimit: 32
    property var pending: null
    property int revision: 0
    signal published()

    property WorkerScript worker: WorkerScript {
        source: "../worker/DesktopIndex.mjs"
        onMessage: message => root.receive(message)
    }

    onEntriesChanged: {
        ++revision;
        pending = null;
        Qt.callLater(start);
    }

    function start() {
        if (!entries) return;
        const group = backend.appGroup([], entries.length);
        const section = backend.nodeMaterializer.compositeNode(group, []);
        const tree = backend.backendRootDto([section], {
            tags: [backend.backendId], evaluationProfile: Profiles.backendRootProfile()
        });
        const index = Postings.empty();
        index.nodesById = Object.create(null);
        pending = {
            revision, entries, group, section, tree, index,
            nodes: [], catalog: [], indexed: [], byId: new Map()
        };
        sendBatch();
    }

    function prepare(job, node, parentLetters, fields) {
        job.nodes.push(node);
        job.index.nodesById[node.id] = node;
        if (!node.__desktopTerms) {
            node.__desktopLetters = Logic.IndexBuilder.prepareNode(node, parentLetters);
            node.__desktopTerms = Logic.IndexBuilder.searchableFields(node).map(Postings.terms);
        }
        fields.push(node.__desktopTerms);
        for (const child of node.children) prepare(job, child, node.__desktopLetters, fields);
    }

    // Fields, action payloads and profiles can be shared. Parent links and
    // cached evaluation paths must refer to the new tree.
    function copyNode(node, parent) {
        const copy = Object.assign({}, node, { parent, __parentChain: null });
        copy.children = node.children.map(child => copyNode(child, copy));
        return copy;
    }

    function append(job, entry, fields) {
        const signature = JSON.stringify(entry);
        const old = current?.byId.get(entry.id);
        let item;
        if (old && old.signature === signature) {
            item = { signature, intent: old.intent, raw: old.raw, node: copyNode(old.node, job.section) };
        } else {
            const candidate = backend.provider.entryCandidate(entry);
            const raw = backend.entryNode(candidate);
            const node = backend.nodeMaterializer.compositeNode(raw, [job.group]);
            node.parent = job.section;
            item = { signature, intent: Intent.index([candidate])[0], raw, node };
        }
        job.byId.set(entry.id, item);
        job.catalog.push(item.intent.app);
        job.indexed.push(item.intent);
        job.group.children.push(item.raw);
        job.section.children.push(item.node);
        prepare(job, item.node, job.section.__desktopLetters, fields);
    }

    function sendBatch() {
        const job = pending;
        if (!job) return;
        const first = job.nodes.length === 0;
        const fields = [];
        // Yield between batches, even when the worker is idle. Publishing
        // a catalog must never put the entire build on a single keypress.
        const deadline = Date.now() + batchBudgetMs;
        if (first) prepare(job, job.tree, "", fields);
        while (job.catalog.length < job.entries.length) {
            append(job, job.entries[job.catalog.length], fields);
            if (fields.length >= batchNodeLimit || Date.now() >= deadline) break;
        }
        worker.sendMessage({ revision: job.revision, first, fields, last: job.catalog.length === job.entries.length });
    }

    function receive(message) {
        const job = pending;
        if (!job || message.revision !== job.revision) return;
        if (message.error) {
            pending = null;
            console.warn("Desktop index rebuild failed", message.error);
            return;
        }
        if (message.more) {
            sendBatch();
            return;
        }
        for (const [table, key, values] of message.rows)
            job.index[table][key] = table === "termsByLength" ? values : values.map(i => job.nodes[i]);
        if (!message.done) {
            worker.sendMessage({ revision: job.revision });
            return;
        }
        Logic.IndexBuilder.computeDirectiveTagClosure(job.tree);
        job.tree.__searchIndex = job.index;
        pending = null;
        current = { revision: job.revision, tree: job.tree, group: job.group, byId: job.byId, catalog: job.catalog, indexed: job.indexed };
        published();
    }
}
