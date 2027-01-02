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
        { prefix: "@file", priority: 60, combine: "exclusive", afterEmpty: "stop" },
        { prefix: "@files", priority: 60, combine: "exclusive", afterEmpty: "stop" },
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
        return path ? root.folderResults(path, rawQuery) : root.emptySearch(rawQuery);
    }

    // "@file" before anything to look for.
    function emptySearch(rawQuery) {
        const discovery = { request: rawQuery, score: 0.99 };
        return root.backendRootDto([root.nodeDto({
            id: "file:search-hint", kind: "status", icon: root.helpIcon,
            label: qsTr("Type a file name, or ~/ to browse"), behavior: { selectable: false },
            evaluationProfile: EvalProfiles.leafProfile({ strategies: [], evidence: ["provider-discovery"] }), meta: { discovery }
        })], { behavior: { providerDiscovery: true } });
    }

    function cancelSearch(query, generation) {
        root.stopCommand();
        root.stopListing();
    }

    function resultsAsync(query, callback) {
        root.notes = {};
        root.revealed = "";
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
        root.shownEntries = root.pageSize;
        root.startListing(query, path, listing => callback({ op: "reset", items: [], partial: !listing.complete }));
        return true;
    }

    function startListing(query, path, onUpdated) {
        const next = root.listingComponent.createObject(root, { query, folder: path.folder, filter: path.filter });
        next.updated.connect(() => { if (root.listing === next) onUpdated(next); });
        root.listing = next;
        next.start();
    }

    function refresh() { root.controller.searchRequested(root.controller.query, root.controller.generation); }

    function showMore() {
        root.shownEntries += 2 * root.pageSize;
        root.refresh();
    }

    // The folder changed. The names that are already shown stay until the new
    // ones are there.
    function reload() {
        const query = root.listing?.query || "";
        const path = FileIntent.browse(query, root.searchRoot);
        root.stopListing();
        if (path && query === root.controller.query) root.startListing(query, path, () => root.refresh());
        root.refresh();
    }

    // What an action did, by path, until the text changes: { text, undo }.
    property var notes: ({})
    // A path that was just made here, which shows even in a long folder.
    property string revealed: ""
    property string cutUri: ""
    property Component operationComponent: Component { FileOperation {} }

    function note(path, text, undo) {
        root.notes = Object.assign({}, root.notes, { [path]: { text, undo: undo || null } });
        root.refresh();
    }

    // Run one of file-actions.sh. A problem shows at the path, or as a
    // notification if the launcher has moved on.
    function run(path, args, done) {
        const query = root.controller.query;
        root.operationComponent.createObject(root, {
            args,
            onDone: (output, problem) => {
                const here = root.controller.query === query;
                if (problem && here) root.note(path, problem);
                else if (problem) Quickshell.execDetached({ command: ["notify-send", "--app-name", root.name, root.displayPath(path), problem] });
                else done(output, here);
            }
        });
    }

    function reveal(path) {
        root.revealed = path;
        root.controller.navigation?.expectSelection("row:file:" + path);
        root.reload();
    }

    function details(text) {
        const [size, modified, access, owner, more] = text.split("\t");
        const when = new Date(Number(modified) * 1000).toLocaleString(Qt.locale(), Locale.ShortFormat);
        const what = access.startsWith("l") ? qsTr("Link to %1").arg(more)
            : access.startsWith("d") ? (more === "1" ? qsTr("1 item") : qsTr("%1 items").arg(more))
            : Qt.locale().formattedDataSize(Number(size));
        return [what, when, access.slice(1) + " " + owner].join(" · ");
    }

    function uri(path) { return "file://" + path.split("/").map(encodeURIComponent).join("/"); }

    function putOnClipboard(path, cut) {
        root.cutUri = cut ? root.uri(path) : "";
        Quickshell.execDetached({ command: ["wl-copy", "--type", "text/uri-list", root.uri(path) + "\r\n"] });
        root.note(path, cut ? qsTr("Cut, ready to paste") : qsTr("Copied, ready to paste"));
    }

    // False if the action is not one of these.
    function changeFile(id, path, payload) {
        const folder = path.slice(0, path.lastIndexOf("/") + 1);
        if (id === "copy-file" || id === "cut-file") {
            root.putOnClipboard(path, id === "cut-file");
        } else if (id === "delete-file") {
            root.run(path, ["trash", path], (record, here) => {
                if (here) root.note(path, qsTr("In the trash"), record ? ["restore", record, path] : null);
            });
        } else if (id === "undo-file") {
            root.run(path, root.notes[path].undo, (output, here) => {
                if (!here) return;
                root.notes = Object.assign({}, root.notes, { [path]: undefined });
                root.reload();
            });
        } else if (id === "rename-file") {
            const target = folder + payload.answer;
            if (target === path) return true;
            root.run(path, ["rename", path, payload.answer], (output, here) => {
                if (!here) return;
                // A search does not run again, so its row says what happened.
                if (root.listing) root.reveal(target);
                else root.note(path, qsTr("Renamed to “%1”").arg(payload.answer), ["rename", target, path.slice(folder.length)]);
            });
        } else if (id === "new-folder") {
            root.run(path, ["new-folder", path, payload.answer], (output, here) => {
                if (here) root.controller.queryReplacementRequested(payload.typed + payload.answer + "/");
            });
        } else if (id === "paste-files") {
            root.note(path, qsTr("Pasting…"));
            root.run(path, ["paste", path, root.cutUri], (name, here) => {
                if (!here) return;
                root.note(path, "");
                root.reveal(path + name);
            });
        } else if (id === "file-details") {
            root.run(path, ["details", path], (output, here) => { if (here) root.note(path, root.details(output)); });
        } else {
            return false;
        }
        return true;
    }

    // An action with an icon stands in the strip of the selected row.
    function stripAction(id, label, icon, path, options) {
        const action = root.actionDto(id, label, { path, actionId: id });
        action.icon = icon;
        action.strip = true;
        if (id !== "open") action.dismiss = "keep";
        return Object.assign(action, options);
    }

    function openAction(path) { return root.stripAction("open", qsTr("Open", "action: open file"), "document-open-symbolic", path); }

    function fileActions(path, label, isFolder) {
        const act = root.stripAction;
        const undo = root.notes[path]?.undo;
        if (undo) return [act("undo-file", qsTr("Undo"), "edit-undo-symbolic", path)];
        const stem = isFolder ? -1 : label.lastIndexOf(".");
        return [
            root.openAction(path),
            act("copy-file", qsTr("Copy"), "edit-copy-symbolic", path, { role: "copy-file", shortcut: "Alt+C" }),
            act("cut-file", qsTr("Cut"), "edit-cut-symbolic", path, { shortcut: "Alt+X" }),
            act("rename-file", qsTr("Rename"), "document-edit-symbolic", path,
                { shortcut: "Alt+R", ask: { text: label, selected: stem > 0 ? stem : label.length } }),
            act("delete-file", qsTr("Delete"), "user-trash-symbolic", path, { destructive: true }),
            act("file-details", qsTr("Details"), "dialog-information-symbolic", path, { shortcut: "Alt+I" }),
            ...(isFolder ? [] : [root.actionDto("open-folder", qsTr("Open Folder"), { path: path, actionId: "open-folder" })]),
            root.actionDto("copy-path", qsTr("Copy Path"), { path: path, actionId: "copy-path" })
        ];
    }

    function currentFolderActions(path) {
        const act = root.stripAction;
        const create = act("new-folder", qsTr("New folder"), "folder-new-symbolic", path.folder,
            { shortcut: "Alt+N", ask: { text: "", hint: qsTr("Name of the new folder") } });
        create.payload.typed = path.typed;
        return [
            Object.assign(root.openAction(path.folder), { default: true }),
            act("paste-files", qsTr("Paste"), "edit-paste-symbolic", path.folder, { shortcut: "Alt+V" }),
            create,
            act("file-details", qsTr("Details"), "dialog-information-symbolic", path.folder, { shortcut: "Alt+I" })
        ];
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
        const shown = entries.slice(0, root.shownEntries);
        const made = root.revealed ? entries.find(entry => path.folder + entry.name === root.revealed) : null;
        if (made && !shown.includes(made)) shown[shown.length - 1] = made;
        const children = shown.map((entry, index) => {
            const node = root.nodeForPath(path.folder + entry.name, index, entry.name, "", entry.isFolder ? "folder" : "", entry.isFolder);
            // Enter opens; Tab writes the path, which goes into a folder.
            node.meta.completion = path.typed + entry.name + (entry.isFolder ? "/" : "");
            if (entry.isFolder) node.meta.completionHint = qsTr("Go into folder");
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
        const note = root.notes[path.folder]?.text || "";
        const group = root.discoveryGroupDto(rawQuery, "file:folder:" + path.folder,
            root.displayPath(path.folder.replace(/(.)\/$/, "$1")), children, 0.99, null, "folder-open",
            { maxChildren: children.length, subtitle: note, showSubtitle: !!note,
                meta: { path: path.folder, partial: !current?.complete } });
        // With a filter, Enter is meant for the first match, not the folder.
        if (!path.filter) group.actionList = root.currentFolderActions(path);
        return root.backendRootDto([group], { behavior: { providerDiscovery: true } });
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
            subtitle: root.notes[path]?.text || (subtitle ?? displayPath(path)),
            icon: icon || iconForPath(path),
            path: path,
            keywords: [path, label],
            showWhenQueryEmpty: true,
            usageCount: Math.max(0, root.maxResults - index),
            lastUsedDaysAgo: 9999,
            actionList: root.fileActions(path, label, !!isDir),
            meta: { path: path, showSubtitle: !!root.notes[path]?.text }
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
        if (action && root.changeFile(action.id, action.payload?.path || result?.metadata?.path, action.payload)) return;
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
            const folder = path.slice(0, path.lastIndexOf("/")) || "/";
            root.launchApplication(["phenix-graphical-launch", "phenix-desktop-launch", "--open", folder], "");
        } else if (action.id === "copy-path") {
            Quickshell.execDetached({ command: ["wl-copy", path] });
        }
    }
}
