import QtCore
import QtQml
import Quickshell
import qs.services
import "../logic/"
import "../logic/EvaluationProfiles.js" as EvalProfiles
import "../providers/FileIntent.js" as FileIntent

ProcessBackendBase {
    id: root

    // Injected by the visible launcher to acquire an activation token.
    property var launchApplication: (command, desktopId) => Quickshell.execDetached({ command: command })

    readonly property var tracer: Logger.scope("backend.files", { category: "backend" })
    readonly property var prof: Profiler.scope("backend.files", { category: "backend" })

    property string searchRoot: StandardPaths.writableLocation(StandardPaths.HomeLocation).toString().replace("file://", "")
    property var applicationEntries: []
    readonly property var exactAppNames: (applicationEntries || []).map(entry => String(entry.name || "").toLowerCase())

    category: qsTr("Files")

    backendId: "files"
    name: qsTr("Files")
    helpDescription: qsTr("Search files from home")
    helpIcon: "folder"
    helpPrefixes: ["@file", "@files"]
    priority: 60
    maxResults: 5
    routes: [
        { pattern: "^@files?\\s+(.*)", priority: 60, combine: "exclusive", afterEmpty: "stop" },
        { pattern: "^~?/(.*)", priority: 60, combine: "exclusive", afterEmpty: "stop" }
    ]

    function shouldParticipate(rawQuery, directive, query) {
        const raw = String(rawQuery || "").trim();

        if (directive && directive.active)
            return (directive.backendIds || []).includes(root.backendId);
        return !!FileIntent.request(raw, root.searchRoot, root.exactAppNames)
            || !!FileIntent.browse(raw, root.searchRoot);
    }

    function rootNode(query, context) {
        const rawQuery = context && context.directive && context.directive.active ? context.directive.raw : (query ? query.raw : "");
        if (!shouldParticipate(rawQuery, context ? context.directive : null, query))
            return null;

        const intent = FileIntent.request(rawQuery, root.searchRoot, root.exactAppNames);
        if (intent && root.listing?.query !== rawQuery)
            return root.intentResults(intent, rawQuery);
        const path = FileIntent.browse(rawQuery, root.searchRoot);
        return path ? root.folderResults(path, rawQuery) : null;
    }

    function cancelSearch(query, generation) {
        root.stopCommand();
        root.stopListing();
    }

    function resultsAsync(query, callback) {
        root.stopListing();
        const intent = FileIntent.request(query, root.searchRoot, root.exactAppNames);
        if (!intent) {
            root.stopCommand();
            if (!root.listFolder(query, callback)) callback({ op: "reset", items: [] });
            return;
        }
        root.runCommand(query, update => {
            // "~/My Documents" can also be a path with a space, when there is
            // no folder ~/My to search in.
            if (intent.mode === "directory" && update.error === "search-failed" && root.listFolder(query, callback)) return;
            callback(update);
        });
    }

    property FolderListing listing: null
    property var lastListed: null
    // Drawing a row costs far more than reading a name, so a folder starts with
    // about what fits on the screen and grows on request.
    readonly property int pageSize: 12
    property int shownEntries: pageSize
    property Component listingComponent: Component { FolderListing {} }

    function stopListing() {
        if (!root.listing) return;
        // Shown until the next listing has something, so typing does not flicker.
        if (root.listing.entries.length) root.lastListed = { folder: root.listing.folder, entries: root.listing.entries };
        root.listing.destroy();
        root.listing = null;
    }

    function listFolder(query, callback) {
        const path = FileIntent.browse(query, root.searchRoot);
        if (!path) return false;
        const next = root.listingComponent.createObject(root, { query, folder: path.folder, filter: path.filter });
        next.updated.connect(() => {
            if (root.listing === next) callback({ op: "reset", items: [], partial: !next.complete });
        });
        root.listing = next;
        root.shownEntries = root.pageSize;
        next.start();
        return true;
    }

    function showMore() {
        root.shownEntries += 2 * root.pageSize;
        root.controller.searchRequested(root.controller.query, root.controller.generation);
    }

    function folderResults(path, rawQuery) {
        const current = root.listing?.query === rawQuery ? root.listing : null;
        const started = !!current && (current.complete || current.entries.length > 0);
        const entries = started ? current.entries
            : root.lastListed?.folder === path.folder
                ? root.lastListed.entries.filter(entry => entry.key.includes(path.filter.toLowerCase())) : [];
        const profile = EvalProfiles.leafProfile({ strategies: [], evidence: ["provider-discovery"] });
        const found = (node, index) => {
            node.evaluationProfile = profile;
            node.match.evaluationProfile = profile;
            node.meta.discovery = { request: rawQuery, score: 0.98 - index * 0.001 };
            return node;
        };
        const children = entries.slice(0, root.shownEntries).map((entry, index) => {
            const node = root.nodeForPath(path.folder + entry.name, index, entry.name, "", entry.isFolder ? "folder" : "", entry.isFolder);
            // Enter goes into a folder; its actions open it in the file manager.
            if (entry.isFolder) {
                node.meta.replaceQuery = path.typed + entry.name + "/";
                node.meta.actionHint = qsTr("Browse");
            }
            return found(node, index);
        });
        const status = (id, label, options) => children.push(found(root.nodeDto(Object.assign(
            { id, label, kind: "status", icon: root.helpIcon }, options)), children.length));
        if (started && current.complete && !children.length) {
            status("file:folder-status", current.failed ? qsTr("This folder can't be read")
                : path.filter ? qsTr("Nothing here matches “%1”").arg(path.filter)
                : current.hiddenCount ? qsTr("Only hidden files. Type a dot to see them.") : qsTr("This folder is empty"),
                { behavior: { selectable: false } });
        } else if (started && current.complete && current.matchCount > children.length) {
            const next = entries[children.length];
            const label = qsTr("%1 more").arg(current.matchCount - children.length);
            const more = root.actionDto("show-more", qsTr("Show more"), { actionId: "show-more" });
            more.dismiss = "keep";
            // It has the key of the entry that will take its place, so that
            // entry is selected once the list has grown.
            if (next) status("file:" + path.folder + next.name, label, { actionList: [more] });
            else status("file:folder-status", qsTr("%1. Type a name to find them.").arg(label), { behavior: { selectable: false } });
        }
        // With a filter, Enter is meant for the first match, not the folder.
        const open = path.filter ? null
            : root.actionDto("open", qsTr("Open", "action: open file"), { path: path.folder, actionId: "open" });
        if (open) open.default = true;
        return root.backendRootDto([root.discoveryGroupDto(rawQuery, "file:folder:" + path.folder,
            root.displayPath(path.folder.replace(/(.)\/$/, "$1")), children, 0.99, open, "folder-open",
            { maxChildren: children.length, meta: { path: path.folder, partial: !current?.complete } })], { behavior: { providerDiscovery: true } });
    }

    function pendingExactFileCheck(rawQuery) {
        return root.pendingCompositeQuery === rawQuery
            && FileIntent.request(rawQuery, root.searchRoot, root.exactAppNames)?.mode === "exact";
    }

    function intentResults(request, rawQuery) {
        const ready = root.compositeQuery === rawQuery;
        const exact = request.mode === "exact";
        const discovery = { request: rawQuery, score: 0.99 };
        const profile = EvalProfiles.leafProfile({ strategies: [], evidence: ["provider-discovery"] });
        const files = ready ? root.compositeResults.filter(file => {
            const path = file.metadata?.path || "";
            return path.startsWith(request.folder.replace(/\/$/, "") + "/")
                && (!exact || FileIntent.exactFilename(path, request.term));
        }) : [];
        const children = files.map((file, index) => {
            const node = root.nodeForPath(file.metadata.path, index, file.title, file.subtitle, file.icon);
            node.evaluationProfile = profile;
            node.match.evaluationProfile = profile;
            node.meta.discovery = discovery;
            node.meta.exactFileName = exact;
            node.meta.explicitSelection = exact && files.length > 1;
            return node;
        });
        if (!exact && ready && !children.length) {
            children.push(root.nodeDto({
                id: "file:search-status", kind: "status",
                label: root.streamError ? qsTr("File search unavailable") : qsTr("No files found"),
                icon: root.helpIcon, behavior: { selectable: false }, evaluationProfile: profile,
                meta: { discovery }
            }));
        }
        return root.backendRootDto(children, { behavior: { providerDiscovery: true } });
    }

    // ProcessBackend must keep scope and anchor text until the per-request
    // command builder has read it.
    function queryText(text) { return text || ""; }

    function nodeForPath(path, index, title, subtitle, icon, isDir) {
        const parts = path.split("/");
        const label = title || parts[parts.length - 1] || path;
        var opts = {
            id: "file:" + path,
            kind: isDir ? "directory-result" : "file-result",
            label: label,
            subtitle: subtitle ?? displayPath(path),
            icon: icon || iconForPath(path),
            path: path,
            keywords: [path, label],
            showWhenQueryEmpty: true,
            usageCount: Math.max(0, root.maxResults - index),
            lastUsedDaysAgo: 9999,
            actionList: [
                ...(isDir ? [] : [root.actionDto("open", qsTr("Open", "action: open file"), { path: path, actionId: "open" })]),
                root.actionDto("open-folder", qsTr("Open Folder"), { path: path, actionId: "open-folder" }),
                root.actionDto("copy-path", qsTr("Copy Path"), { path: path, actionId: "copy-path" })
            ],
            meta: { path: path, isFolder: isDir === true }
        };
        return root.nodeDto(opts);
    }

    function buildCommand(queryText) {
        const intent = FileIntent.request(queryText, root.searchRoot, root.exactAppNames);
        return FileIntent.command(intent, root.maxResults);
    }

    function parseOutput(text, queryText) {
        const paths = (text || "").split("\0").filter(path => path.startsWith("/"));
        return paths.slice(0, root.maxResults).map((path, index) => resultForPath(path, index));
    }

    function displayPath(path) {
        const home = StandardPaths.writableLocation(StandardPaths.HomeLocation).toString().replace("file://", "");
        if (path === home)
            return "~";
        return path.indexOf(home + "/") === 0 ? "~" + path.slice(home.length) : path;
    }

    function iconForPath(path) {
        if (/\.nix$/.test(path))
            return "text-x-nix";
        if (/\.(png|jpe?g|webp|svg)$/.test(path))
            return "image-x-generic";
        if (/\.(mp4|mkv|webm)$/.test(path))
            return "video-x-generic";
        if (/\.(mp3|flac|ogg|wav)$/.test(path))
            return "audio-x-generic";
        return "text-x-generic";
    }

    function resultForPath(path, index) {
        const parts = path.split("/");
        const title = parts[parts.length - 1] || path;

        return {
            id: "file:" + path,
            title: title,
            subtitle: displayPath(path),
            icon: iconForPath(path),
            metadata: { path: path }
        };
    }

    function activate(result, action) {
        tracer.info("activate", function() { return { path: result?.metadata?.path || action?.payload?.path, actionId: action?.id }; });
        if (action?.id === "show-more") {
            root.showMore();
            return;
        }
        if (TestMode.isActive) {
            print("FILES BACKEND: test mode, skipping file activation");
            return;
        }
        const payload = action && action.payload ? action.payload : null;
        const metadata = result ? result.metadata || {} : {};
        if (!result || !(metadata.path || payload && payload.path))
            return;

        const path = metadata.path || payload.path;
        if (!action || action.id === "open") {
            root.launchApplication(["phenix-graphical-launch", "phenix-desktop-launch", "--open", path], "");
        } else if (action.id === "open-folder") {
            const folder = metadata.isFolder ? path : path.slice(0, path.lastIndexOf("/")) || "/";
            root.launchApplication(["phenix-graphical-launch", "phenix-desktop-launch", "--open", folder], "");
        } else if (action.id === "copy-path") {
            Quickshell.execDetached({ command: ["wl-copy", path] });
        }
    }
}
