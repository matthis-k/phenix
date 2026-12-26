pragma ComponentBehavior: Bound
import QtQml

// Pure intent discovery. Executable bindings are kept in SystemActionCommands.js
// and applied through the launcher command port, not by a result row.
QtObject {
    readonly property int version: 1
    readonly property string providerId: "phenix.system-actions"
    readonly property string scope: "@system"

    readonly property var screenshotChoices: [
        shot("area", ["area", "region"], qsTr("Area"), qsTr("Capture a selected region"), "image-region-symbolic", "primaryAccent"),
        shot("window", ["window"], qsTr("Window"), qsTr("Capture the active window"), "window-symbolic", "secondaryAccent"),
        shot("screen", ["screen", "full", "display"], qsTr("Screen"), qsTr("Capture the whole active display"), "video-display-symbolic", "info"),
        shot("read", ["read", "ocr", "text"], qsTr("Read"), qsTr("Extract text from the clipboard image"), "text-editor-symbolic", "good"),
        shot("annotate", ["annotate", "edit", "satty"], qsTr("Annotate"), qsTr("Annotate the clipboard image"), "image-x-generic-symbolic", "urgent")
    ]

    function shot(id, aliases, title, subtitle, icon, accent) {
        return { id: "screenshot." + id, localId: id, aliases, title, subtitle, icon, accent,
            action: { verb: "screenshot", target: id, label: title } };
    }

    function search(request) {
        // V1 external-style scoped activation has no general confirmation
        // contract yet. Power is only projected through the trusted adapter.
        return (interpret(request) || []).filter(candidate => !candidate.risk);
    }

    function normalize(value) {
        return String(value || "").trim().toLowerCase().replace(/\s+/g, " ");
    }

    function interpret(request) {
        const term = normalize(request.text);
        const evidence = (request.tokens || []).map((_, token) => ({ token, quality: "exact" }));
        function tagged(candidate) { return Object.assign({}, candidate, { evidence }); }

        if (term === "screenshot") {
            if (!request.browse)
                return [tagged(Object.assign({}, screenshotChoices[2], {
                    title: qsTr("Capture the whole screen"), action: { verb: "screenshot", target: "screen", label: qsTr("Capture screen") }
                }))];
            return [tagged({
                id: "screenshot", kind: "heading", title: qsTr("Screenshot"), icon: "camera-photo-symbolic", accent: "secondaryAccent",
                children: screenshotChoices, explicitSelection: true
            })];
        }

        // Declared aliases are explicit leaves, not fuzzy matches on a shell command.
        if (term.startsWith("screenshot ")) {
            const subject = term.slice("screenshot ".length);
            const choice = screenshotChoices.find(item => item.aliases.includes(subject));
            if (choice) return [tagged(choice)];
        }

        if (term === "power off")
            return [tagged({ id: "session.shutdown", title: qsTr("Shut Down"), subtitle: qsTr("Power off this machine"),
                icon: "system-shutdown-symbolic", accent: "critical", exactSystemIntent: true,
                risk: { level: "power", activation: "confirm-and-explicit-prefix" },
                action: { verb: "session", target: "shutdown", label: qsTr("Shut Down") } })];

        return null;
    }
}
