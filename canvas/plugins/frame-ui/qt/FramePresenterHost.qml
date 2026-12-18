pragma ComponentBehavior: Bound
import QtQuick

// Trusted profile entries named frames.* are independent contributions.
// A frame plugin can add a provider or menu action without shell changes.
Item {
    id: host
    required property var registrations
    required property var services
    required property var chrome
    property int contributorRevision: 0
    property Component panel: null

    readonly property var slots: {
        const profile = registrations || {}
        return Object.keys(profile).filter(key => key.startsWith("frames.") || key.startsWith("context.")).sort()
            .map(key => ({slot:key, component:profile[key].component}))
    }
    readonly property var presenters: {
        contributorRevision
        const ready = []
        for (let n=0; n<contributors.count; ++n) {
            const delegate = contributors.itemAt(n)
            if (delegate?.item)
                ready.push({item:delegate.item, slot:delegate.modelData.slot})
        }
        return ready
    }
    readonly property var actions: presenters.reduce((all,p) =>
        all.concat((p.item.actions || []).map(action => Object.assign({},action,{slot:p.slot}))), [])
        .sort((a,b)=>(a.order??100)-(b.order??100))
    readonly property Component notebookResources:presenters.find(p=>p.item.notebookResources)?.item.notebookResources ?? null
    Connections {
        target:host.services
        ignoreUnknownSignals:true
        function onFrontendPointTapped(tool,point){
            for(const p of host.presenters)
                if(typeof p.item.pointTapped==="function"&&p.item.pointTapped(tool,point))break
        }
    }
    function insertionSections(slot) {
        const choices=actions.filter(a=>a.slot===slot&&a.contextLabel).map(a=>({
            label:a.contextLabel,frameAction:"create",slot:a.slot,action:a.id
        }))
        return clipboardSections().concat(choices.length ? [{menu:{title:qsTr("Insert here"),choices}}] : [])
    }
    readonly property var indexTypes:presenters.reduce((all,p)=>all.concat(p.item.indexTypes||[]),[])
    readonly property bool dialogVisible: presenters.some(p => p.item.dialogVisible)
    readonly property bool hasContextActions: indexTypes.length>0 || actions.some(a=>a.contextLabel) || presenters.some(p => typeof p.item.contextSections === "function" || typeof p.item.clipboardChoices === "function" || typeof p.item.plainTextChoice === "function")

    function contextSections(at,selected,allowCreation) {
        const base=presenters.reduce((all,p) => all.concat(
            typeof p.item.contextSections === "function" ? p.item.contextSections() : []), [])
        if(typeof services.contextPlacement!=="function")return base
        const hit=services.contextPlacement(at,selected)
        const type=indexTypes.find(t=>t.id===hit.type)
        if(type){
            const name=hit.name||type.label
            const choice=(label,action)=>({label,frameAction:action,frame:Object.assign({portable:type.portable!==false},hit),name})
            const choices=presenters.reduce((all,p)=>all.concat(typeof p.item.frameContextChoices==="function"
                ? p.item.frameContextChoices(hit).map(c=>Object.assign(choice(c.label,c.id),{slot:p.slot})) : []),[])
            if(hit.scope)choices.push(hit.inside
                ?choice(qsTr("Back to page"),"leave"):choice(qsTr("Edit inside"),"enter"))
            choices.push(choice(qsTr("Rename…"),"rename"))
            if(!hit.attached)choices.push(choice(qsTr("Duplicate"),"duplicate"))
            choices.push(choice(qsTr("Delete…"),"delete"))
            return base.concat([{menu:{title:name,choices}}])
        }
        if(!selected&&!hit.occupied&&!hit.has_selection&&hit.layer&&allowCreation){
            const choices=actions.filter(a=>a.contextLabel).map(a=>({
                label:a.contextLabel,frameAction:"create",slot:a.slot,action:a.id
            }))
            if(choices.length)return base.concat([{menu:{title:qsTr("Insert"),choices}}])
        }
        return base
    }
    function invokeFrameContext(row,point) {
        if(row.frameAction==="create")return invokeAction(row.slot,row.action,chrome.viewArea,point)
        const hit=row.frame
        if(hit.context!==services.extensionContextKey())return
        if(row.slot){
            const target=presenters.find(p=>p.slot===row.slot)
            if(typeof target?.item.invokeFrameContext==="function")
                target.item.invokeFrameContext(row.frameAction,hit)
            return
        }
        const apply=(name)=>services.managePlacement(hit.context,hit.id,row.frameAction,name||"")
        if(row.frameAction==="rename"){
            chrome.requestAction(qsTr("Rename frame"),row.name,"",apply)
        }else if(row.frameAction==="delete"){
            chrome.requestAction(qsTr("Delete frame"),null,hit.scope
                ? qsTr("Delete %1 and its layers?").arg(row.name)
                : qsTr("Delete %1?").arg(row.name),apply)
        }else{
            const result=apply(row.frameAction==="duplicate"?qsTr("%1 copy").arg(row.name.slice(0,82)):"")
            if(!result.ok)chrome.notice(result.error)
        }
    }
    function releaseClipboardSnapshot() { ClipboardSnapshot.clearImage() }
    function clipboardSections() {
        const choices=clipboardChoices(ClipboardSnapshot.read())
        return choices.length ? [{menu:{title:qsTr("Clipboard"), choices}}] : []
    }
    function clipboardChoices(snapshot) {
        const choices = []
        let plainText = snapshot.fileText || snapshot.text || (snapshot.hasUrls&&/^https?:\/\//i.test(snapshot.url.toString()) ? snapshot.url.toString() : "")
        for (const p of presenters) {
            if (typeof p.item.clipboardChoices !== "function") continue
            const result = p.item.clipboardChoices(snapshot) || {}
            if (result.plainText) plainText = result.plainText
            for (const row of result.choices || [])
                choices.push(Object.assign({},row,{clipboardSlot:p.slot}))
        }
        if (plainText.trim()) {
            for (const p of presenters) {
                if (typeof p.item.plainTextChoice !== "function") continue
                const row = p.item.plainTextChoice(plainText)
                if (row) choices.push(Object.assign({},row,{clipboardSlot:p.slot}))
            }
        }
        return choices
    }
    // Consumers choose a destination independently of the detected formats.
    // Providers can declare saveable sources without making their commands
    // serializable or introducing another detector.
    function resourceChoices(snapshot) {
        const detected=snapshot ?? ClipboardSnapshot.read()
        const entries=clipboardChoices(detected).reduce((out,row)=>row.resource ? out.concat([row.resource]) : out,[])
        for(const p of presenters)
            if(typeof p.item.additionalResources==="function")
                entries.push(...p.item.additionalResources(detected))
        return entries
    }
    function resourceTextType(text) {
        return resourceChoices({text,hasUrls:false,hasImage:false,fileMime:"",fileText:""})
            .find(row=>row.kind==="text")
    }
    function resourceFormat(mime) {
        for(const p of presenters) {
            const format=(p.item.resourceFormats||[]).find(entry=>entry.mime===mime)
            if(format)return {format,slot:p.slot}
        }
        return null
    }
    function invokeResourceText(mime,source,at) {
        const owner=resourceFormat(mime)
        if(!owner)return false
        const input=owner.format.input(source)
        return !!input&&invokeClipboard(owner.slot,input,at).ok
    }
    function invokeClipboard(slot,input,point) {
        const target = presenters.find(p => p.slot === slot)
        return typeof target?.item.invokeClipboard === "function"
            ? target.item.invokeClipboard(input,point) : {ok:false}
    }
    function invokeAction(slot,id,area,point) {
        const target = presenters.find(p => p.slot === slot)
        return !!target && typeof target.item.invokeAction === "function" &&
            target.item.invokeAction(id,area,point) === true
    }
    function invokeContext(tool,input,point) {
        for (const p of presenters) {
            if (typeof p.item.invokeContext === "function" && p.item.invokeContext(tool,input,point) === true)
                return true
        }
        return false
    }
    function destinationLabel(entry) {
        for(const p of presenters) {
            if(typeof p.item.destinationLabel !== "function")continue
            const label=p.item.destinationLabel(entry)
            if(label)return label
        }
        return ""
    }
    function resolveDestination(provider,schema,target,area,checkOnly) {
        for(const p of presenters) {
            if(typeof p.item.resolveDestination === "function" &&
                    p.item.resolveDestination(provider,schema,target,area,checkOnly) === true)
                return true
        }
        return false
    }
    function interceptsSceneInput(point) { return placements.interceptsSceneInput(point) }
    onSlotsChanged: panel = null

    Repeater {
        id: contributors
        model: host.slots
        onItemAdded: host.contributorRevision++
        onItemRemoved: host.contributorRevision++
        delegate: Loader {
            id: contributor
            anchors.fill: host
            required property var modelData
            Component.onCompleted: setSource(modelData.component, {services: host.services, chrome: host.chrome})
            onItemChanged: host.contributorRevision++
        }
    }
    FramePlacementLayer {
        id: placements
        anchors.fill: parent
        providers: host.presenters.reduce((all,p) => all.concat(p.item.providers || []), [])
        documentToItem: host.services.documentToItem
    }
}
