import QtQml
import "../ProviderContract.js" as Contract

// Optional sample. The consumer, not a result row, grants and validates verbs.
QtObject {
    readonly property int version: 1
    readonly property string providerId: "example.projects"
    readonly property string scope: "@project"
    readonly property var contributionPoints: ["project.actions"]
    required property var projects

    function search(request) {
        return projects.map(function(project) {
            const evidence = Contract.fieldEvidence(request.tokens, project.name);
            const id = project.id;
            return {
                id: id, title: project.name, subtitle: project.subtitle || "",
                icon: "folder-symbolic", evidence: evidence,
                contributionPoint: "project.actions", contributionTarget: id,
                action: { verb: "open", target: id, label: qsTr("Open project") },
                children: [
                    { id: id + ".terminal", title: qsTr("Open in Terminal"), icon: "utilities-terminal",
                        action: { verb: "terminal", target: id } },
                    { id: id + ".copy", title: qsTr("Copy Path"), icon: "edit-copy",
                        action: { verb: "copy-path", target: id } }
                ]
            };
        });
    }
}
