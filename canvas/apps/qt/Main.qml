import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts
import QtQuick.Dialogs
import QtQuick.Shapes
import Phenix.Canvas 1.0
import Phenix.Ui 1.0 as Ui

ApplicationWindow {
    id: root
    width: 1100
    height: 760
    visible: true
    title: "Phenix Canvas"
    // Shared Material-inspired roles for custom drawing chrome. Paper
    // and document/brush colors are deliberately independent of UI colors.
    readonly property color uiPrimary: "#27486c"
    readonly property color uiOnSurface: "#293747"
    readonly property color uiOnSurfaceVariant: "#526173"
    readonly property color uiSurface: "#ffffff"
    readonly property color uiContainer: "#f2f4f7"
    readonly property color uiSelected: "#dbe8f4"
    readonly property color uiOutline: "#d5dbe2"
    readonly property color uiFocus: "#456b92"
    readonly property color uiIndicator: "#61788f"
    readonly property color uiIndicatorTrack: "#f0f3f6"
    readonly property int touchTarget:48
    readonly property int compactRailWidth:touchTarget+4
    // Compact app-icon-style variant tiles: square icon area and a
    // small caption below, with the entire tile as one gesture target.
    readonly property int familyTileWidth:64
    readonly property int familyTileHeight:76
    readonly property int familyRailWidth:familyTileWidth+4
    // Android gesture exclusion belongs to the platform adapter, not layout.
    readonly property int panelRadius:16
    property string toolGroup: "All"
    // The root is permanent; branch visibility never deactivates a tool.
    property string openDockBranch: ""
    property var dockBranches: ({})
    property bool dockActivating: false
    property bool directDockAccess: false
    function dockMembers(t) { return related(t).filter(x=>x.gesture) }
    function dockKey(t) {
        return t && t.id ? (t.gesture && t.group && dockMembers(t).length>1 ? "group:"+t.group.id : "tool:"+t.id) : ""
    }
    function branchState(key) { return dockBranches[key] || ({family:false,settings:false,tool:""}) }
    readonly property var visibleBranch: directDockAccess ? ({family:false,settings:true,tool:branchState(openDockBranch).tool}) : branchState(openDockBranch)
    // A continuous swipe previews a family without activating a tool or
    // overwriting its saved subtree. Only release can commit a selection.
    property string dockPreviewBranch:""
    property string dockPreviewTarget:""
    property bool dockPreviewExplored:false
    property bool dockPointerActive:false
    readonly property bool familyVisible: dockPreviewBranch!=="" || (openDockBranch!=="" && visibleBranch.family)
    readonly property bool settingsVisible: dockPreviewBranch==="" && openDockBranch!=="" && visibleBranch.settings && visibleBranch.tool===canvas.tool && !!activeToolDescriptor.menu
    readonly property var familyMembers: {
        let representative=dockTools().find(t=>dockKey(t)===(dockPreviewBranch||openDockBranch))
        return representative?dockMembers(representative):[]
    }
    function beginDockPreview(t) {
        if(dockMembers(t).length<=1)return false
        dockPreviewBranch=dockKey(t)
        dockPreviewTarget=""
        dockPreviewExplored=false
        return true
    }
    function updateDockPreview(scenePoint,parallel) {
        if(!dockPreviewBranch)return false
        if(Math.abs(parallel)>=14)dockPreviewExplored=true
        let local=familyRail.mapFromItem(root.contentItem,scenePoint.x,scenePoint.y)
        let beyond=dockX>0.5?local.x<0:local.x>=familyRail.width
        // Resolve the row from the current parallel coordinate, even when
        // sparse pointer events jump directly across the child rail. The
        // near-side gutter is also navigable after an intentional turn.
        let row=null
        if(local.y>=0&&local.y<familyRail.height){
            for(let child of familyTools.children){
                if(!child.visible||!child.modelData)continue
                let p=child.mapFromItem(root.contentItem,scenePoint.x,scenePoint.y)
                if(p.y>=0&&p.y<child.height){row=child.modelData;break}
            }
        }
        if(beyond){
            // A plain root swipe opens only the family. An explored
            // crossing uses the current row, not a stale highlighted row.
            let target=row&&(dockPreviewExplored||dockPreviewTarget===row.id)?row:null
            if(target&&target.menu){
                let key=dockPreviewBranch
                dockPreviewTarget=""
                dockPreviewBranch=""
                dockPreviewExplored=false
                activateDockMember(target)
                setBranch(key,{family:true,settings:true,tool:target.id})
                return true
            }
            return false
        }
        let inside=local.x>=0&&local.x<familyRail.width
        let near=dockX>0.5?local.x<familyRail.width+root.touchTarget*0.5:local.x>=-root.touchTarget*0.5
        dockPreviewTarget=row&&(inside||(dockPreviewExplored&&near))?row.id:""
        return false
    }
    function endDockPreview(commit) {
        let key=dockPreviewBranch
        let target=commit&&dockPreviewExplored?familyMembers.find(t=>t.id===dockPreviewTarget):null
        dockPreviewTarget=""
        dockPreviewBranch=""
        dockPreviewExplored=false
        if(!target)return false
        activateDockMember(target)
        setBranch(key,{family:true,settings:false,tool:target.id})
        canvas.forceActiveFocus()
        return true
    }
    function rememberBranch(key, state) {
        let next=Object.assign({},dockBranches)
        next[key]=state
        dockBranches=next
        if(preferencesReady)canvas.setUiPreference("dockBranches",JSON.stringify(next))
    }
    function setBranch(key,state) {
        if(key)rememberBranch(key,state)
        directDockAccess=false
        openDockBranch=key
        syncToolSettings()
    }
    function activateDockMember(t) {
        if(!t || !t.gesture)return
        dockActivating=true
        if(canvas.tool!==t.id)canvas.activate(t.id)
        dockActivating=false
    }
    function rememberedMember(t,state) {
        let members=dockMembers(t)
        return members.find(x=>x.id===state.tool) || members.find(x=>x.id===canvas.tool) || t
    }
    function selectDockRoot(t) {
        if(!t.gesture || (t.file_input && t.file_input.length)){openTool(t);return}
        let key=dockKey(t), saved=branchState(key)
        let member=rememberedMember(t,saved)
        activateDockMember(member)
        rememberBranch(key,{family:saved.family,settings:saved.settings,tool:member.id})
        // Activating the current item does not implicitly toggle navigation.
        if(openDockBranch!==key)setBranch("",null)
        else syncToolSettings()
        canvas.forceActiveFocus()
    }
    function selectDockLeaf(t) {
        if(t.file_input && t.file_input.length){openTool(t);return}
        let key=dockKey(t), saved=branchState(key)
        activateDockMember(t)
        rememberBranch(key,{family:saved.family,settings:saved.settings&&!!t.menu,tool:t.id})
        syncToolSettings()
        canvas.forceActiveFocus()
    }
    function expandDockRoot(t) {
        if(!t.gesture || (t.file_input && t.file_input.length) || dockMembers(t).length<=1)return
        let key=dockKey(t), saved=branchState(key)
        let member=rememberedMember(t,saved)
        // Navigation does not activate tools or reveal their inspector.
        setBranch(key,{family:true,settings:false,tool:member.id})
        canvas.forceActiveFocus()
    }
    function toggleDockSettings(t, fromRoot, toggle) {
        if(!t.gesture || (t.file_input && t.file_input.length))return
        let key=dockKey(t), saved=branchState(key)
        let member=fromRoot?rememberedMember(t,saved):t
        if(!member.menu)return
        let already=openDockBranch===key && settingsVisible && canvas.tool===member.id
        activateDockMember(member)
        if((!fromRoot || (openDockBranch===key && familyVisible))&&dockMembers(member).length>1){
            setBranch(key,{family:true,settings:!(toggle&&already),tool:member.id})
        }else{
            rememberBranch(key,{family:saved.family,settings:saved.settings,tool:member.id})
            directDockAccess=!(toggle&&already)
            openDockBranch=directDockAccess?key:""
            syncToolSettings()
        }
        canvas.forceActiveFocus()
    }
    function dockSwipe(t, fromRoot, distance) {
        if(distance>0){
            if(fromRoot&&dockMembers(t).length>1)expandDockRoot(t)
            else toggleDockSettings(t,fromRoot,false)
        }else if(openDockBranch===dockKey(t)){
            setBranch("",null)
            canvas.forceActiveFocus()
        }
    }
    function dismissDockSettings() {
        let key=openDockBranch
        if(!key)return
        let saved=branchState(key)
        if(visibleBranch.family)setBranch(key,{family:true,settings:false,tool:saved.tool})
        else setBranch("",null)
        canvas.forceActiveFocus()
    }
    function dockInward(dx,dy) {
        return dockX>0.5?-dx:dx
    }
    function followExternalTool() {
        if(dockActivating)return
        // A toolChanged signal can arrive before dependent QML bindings have
        // reevaluated. Resolve the descriptor from the authoritative tool ID.
        let t=canvas.tools.find(x=>x.id===canvas.tool)
        if(!t)return
        let key=dockKey(t)
        let previous=visibleBranch
        let saved=branchState(key)
        if(directDockAccess){
            rememberBranch(key,{family:Object.prototype.hasOwnProperty.call(dockBranches,key)?saved.family:dockMembers(t).length>1,settings:saved.settings,tool:t.id})
            directDockAccess=!!t.menu
            openDockBranch=t.menu?key:""
        }else if(openDockBranch && (previous.settings || openDockBranch===key)){
            // A visible inspector follows keyboard/library activation; a
            // closed branch never opens as a side effect of a shortcut.
            setBranch(key,{family:previous.family&&dockMembers(t).length>1,settings:previous.settings&&!!t.menu,tool:t.id})
        }else{
            rememberBranch(key,{family:saved.family || (!Object.prototype.hasOwnProperty.call(dockBranches,key)&&dockMembers(t).length>1),settings:saved.settings,tool:t.id})
        }
    }
    // Presentation preferences belong to stable tool IDs, not instances
    // of repeater delegates or to a global settings visibility switch.
    property var expandedToolSettings: ({})
    readonly property bool fullSettings: settings.opened && settings.dockMode
    function setToolExpanded(id, expanded) {
        let next=Object.assign({},expandedToolSettings)
        if(expanded) next[id]=true
        else delete next[id]
        expandedToolSettings=next
        canvas.setUiPreference("expandedToolSettings",JSON.stringify(next))
    }
    function syncToolSettings() {
        if (!preferencesReady) return
        let active=canvas.tools.find(t=>t.id===canvas.tool)
        let branch=branchState(openDockBranch)
        let wanted=active && active.menu && openDockBranch!=="" && (directDockAccess||branch.settings) && branch.tool===active.id && expandedToolSettings[active.id]===true
        // A temporary contextual settings dialog has priority; restore
        // the remembered dock state when it closes.
        if(settings.opened && !settings.dockMode) return
        if(!wanted){
            if(settings.dockMode && settings.opened)settings.close()
            return
        }
        settings.dockMode=true
        settings.toolId=active.id
        settings.menuData=canvas.menu(active.id)
        if(!settings.opened)settings.open()
    }
    // Disclosure gestures start only on the compact affordance or full
    // header, never on a numeric slider, palette, or scrolling body.
    function settingsDisclosureSwipe(dx,dy,expand){
        if(Math.abs(dx)>=24&&Math.abs(dx)>Math.abs(dy)*1.3){
            const inward=dockInward(dx,dy)
            if((expand&&inward>0)||(!expand&&inward<0)){
                if(expandedToolSettings[canvas.tool]!==expand)toggleFullSettings()
            }
        }else if(dy>=24&&dy>Math.abs(dx)*1.3)dismissDockSettings()
    }
    function toggleFullSettings() {
        if(!canvas.tool)return
        setToolExpanded(canvas.tool,!expandedToolSettings[canvas.tool])
        syncToolSettings()
    }
    function refreshFullSettings() {
        if(fullSettings && settings.toolId===canvas.tool)
            settings.menuData=quickMenu
    }
    // The dock is anchored, never draggable. Left/right is a preference.
    readonly property bool sideDock: true
    property real dockX: 0
    function syncDockGestureEdge() {
        if(Qt.platform.os==="android" && preferencesReady && root.active)
            canvas.setDockGestureEdge(dockX>0.5)
    }
    onDockXChanged:syncDockGestureEdge()
    onActiveChanged:syncDockGestureEdge()
    function changeDockSide() {
        dockX=dockX>0.5?0:1
        canvas.setUiPreference("dockX",dockX)
    }
    property var pins: []
    property var recentColors: []
    // Palette collections are shared; selected colors live only in tool settings.
    property int colorRevision:0
    property var namedPalettes:[]
    // Empty name selects the tool's contributed preset palette.
    property string activePaletteName:""
    function paletteEntries(parameter) {
        if(!parameter)return []
        let palette=namedPalettes.find(p=>p.name===activePaletteName)
        return palette ? palette.colors.map(c=>[root.hex(c),c]) : (parameter.kind.choices||[])
    }
    function savePalettes(palettes,name) {
        namedPalettes=palettes
        activePaletteName=name
        canvas.setUiPreference("namedPalettes",JSON.stringify(palettes))
        canvas.setUiPreference("activePaletteName",name)
    }
    function paletteNameAvailable(name) {
        return name.trim().length>0 && !namedPalettes.some(p=>p.name===name.trim())
    }
    function createPalette(name,colors) {
        name=name.trim()
        if(!paletteNameAvailable(name))return false
        savePalettes(namedPalettes.concat([{name:name,colors:colors.map(c=>Array.from(c))}]),name)
        return true
    }
    function replacePalette(name,colors) {
        savePalettes(namedPalettes.map(p=>p.name===name?{name:name,colors:colors}:p),activePaletteName)
    }
    function primaryColorParameter(menu) {
        let parameters=menu && menu.panel ? menu.panel.parameters : []
        return parameters.find(p=>p.kind.type==="color" && p.key==="color")
            || parameters.find(p=>p.kind.type==="color") || null
    }
    function toolColor(id, revision) {
        let menu=canvas.menu(id)
        let p=primaryColorParameter(menu)
        return p ? menu.panel.values[p.key] : null
    }
    readonly property var activeToolDescriptor:canvas.tools.find(t=>t.id===canvas.tool)||({})
    readonly property var activeColorParameter:primaryColorParameter(quickMenu)
    readonly property var activeColor:activeColorParameter ? quickMenu.panel.values[activeColorParameter.key] : null
    readonly property string activeColorHex:root.hex(activeColor)
    property var variants: ({})
    property bool preferencesReady: false
    readonly property int safeMargin: Qt.platform.os === "android" ? 40 : 8
    // Qt 6.8 Android can expose content behind the tablet taskbar.
    // Reserve a conservative bottom inset for interactive chrome; the
    // drawing surface remains full size. Replace with native safe-area
    // metrics when the minimum supported Qt exposes them.
    readonly property int safeBottomMargin: Qt.platform.os === "android" ? 80 : 8
    readonly property real safeHeight:Math.max(0,height-safeMargin-safeBottomMargin)
    function loadPreferences() {
        if (preferencesReady || canvas.tools.length === 0) return
        pins=JSON.parse(String(canvas.uiPreference("pins",JSON.stringify(canvas.defaultPins()))))
        recentColors=JSON.parse(String(canvas.uiPreference("recentColors","[]")))
        namedPalettes=JSON.parse(String(canvas.uiPreference("namedPalettes","[]")))
        activePaletteName=String(canvas.uiPreference("activePaletteName",""))
        if(!namedPalettes.some(p=>p.name===activePaletteName))activePaletteName=""
        variants=JSON.parse(String(canvas.uiPreference("variants","{}")))
        try { dockBranches=JSON.parse(String(canvas.uiPreference("dockBranches","{}"))) || ({}) }
        catch(e) { dockBranches=({}) }
        openDockBranch=""
        directDockAccess=false
        expandedToolSettings=JSON.parse(String(canvas.uiPreference("expandedToolSettings","{}")))
        dockX=Number(canvas.uiPreference("dockX",0))>0.5?1:0
        preferencesReady=true
        syncDockGestureEdge()
        refreshDockModel()
        Qt.callLater(root.syncToolSettings)
    }
    function togglePin(id) {
        let next=pins.slice()
        if(next.includes(id)) next=next.filter(x=>x!==id); else next.push(id)
        pins=next
        refreshDockModel()
        canvas.setUiPreference("pins",JSON.stringify(pins))
    }
    // Replacing a Repeater's array destroys its delegates, including a
    // pending double-click recognizer. Keep the root model stable on
    // ordinary tool activation within pinned families.
    property var dockModel:[]
    function dockTools() { return dockModel }
    function refreshDockModel() {
        let next=computeDockTools()
        if(JSON.stringify(next)!==JSON.stringify(dockModel))dockModel=next
    }
    function computeDockTools() {
        let ids=pins.slice()
        // The construction family is permanent. Its representative is
        // stable across activation; dockBranches remembers the last tool.
        const guides=canvas.tools.filter(t=>t.gesture&&t.group&&t.group.id==="canvas.construction.references")
        if(guides.length){
            const guide=guides.find(t=>t.id==="phenix.geometry.construct.line")||guides[0]
            ids=ids.filter(id=>!guides.some(t=>t.id===id))
            const eraser=ids.indexOf("phenix.ink.eraser")
            ids.splice(eraser<0?ids.length:eraser+1,0,guide.id)
        }
        if(canvas.tool && !ids.includes(canvas.tool)) ids.push(canvas.tool)
        let seen=new Set()
        return ids.map(id=>canvas.tools.find(t=>t.id===id)).filter(t=>{
            if(!t)return false
            let key=dockKey(t)
            if(seen.has(key))return false
            seen.add(key)
            return true
        })
    }
    function related(t) {
        if (!t || !t.id) return []
        return t.group ? canvas.tools.filter(x=>x.group && x.group.id===t.group.id) : [t]
    }
    // Store anchor coordinates, not an item reference: updating plugin
    // parameters can replace repeater delegates while a popover is open.
    function anchorRect(item) {
        let p=item.mapToItem(root.contentItem,0,0)
        return Qt.rect(p.x,p.y,item.width,item.height)
    }
    function popupX(p,w,h,side) {
        let x=side && p.x+p.width+w+12<=root.width ? p.x+p.width+6
            : side && p.x-w-6>=8 ? p.x-w-6 : p.x
        return Math.max(8,Math.min(root.width-w-8,x))
    }
    function popupY(p,w,h,side) {
        let beside=side && (p.x+p.width+w+12<=root.width || p.x-w-6>=8)
        let y=beside ? p.y : p.y-h-6>=safeMargin ? p.y-h-6 : p.y+p.height+6
        return Math.max(safeMargin,Math.min(root.height-h-safeBottomMargin,y))
    }
    function openToolOptions(t,anchor) {
        if(t.gesture){
            if(t.menu){
                toggleDockSettings(t,true,false)
            } else if(root.related(t).length>1){
                canvas.activate(t.id)
                openSettings(t)
            } else canvas.activate(t.id)
        } else openSettings(t)
    }
    function openParameter(id,p,anchor,fromSettings) {
        quickPopup.toolId=id
        quickPopup.parameter=p
        quickPopup.menuData=canvas.menu(id)
        quickPopup.anchorBox=fromSettings?anchorRect(settings):anchorRect(dock)
        quickPopup.originX=fromSettings?quickPopup.anchorBox.x:anchorRect(anchor).x
        quickPopup.fromSettings=!!fromSettings
        quickPopup.open()
    }
    // Each input event updates the local thumb immediately. Only the
    // newest value for a property is applied at the next display tick.
    property var pendingParameterValues:({})
    function parameterQueueKey(id,key){return JSON.stringify([id,key])}
    function queueParameter(id,key,value){
        pendingParameterValues[parameterQueueKey(id,key)]={id:id,key:key,value:value}
        if(!parameterFrameTimer.running)parameterFrameTimer.start()
    }
    function flushParameter(id,key){
        const k=parameterQueueKey(id,key),entry=pendingParameterValues[k]
        if(entry){delete pendingParameterValues[k];applyParameter(entry.id,entry.key,entry.value)}
    }
    function flushParameters(){
        const queued=pendingParameterValues
        pendingParameterValues=({})
        for(const k in queued){const entry=queued[k];applyParameter(entry.id,entry.key,entry.value)}
    }
    Timer{id:parameterFrameTimer;interval:16;repeat:false;onTriggered:root.flushParameters()}
    function applyParameter(id,key,value) {
        delete pendingParameterValues[parameterQueueKey(id,key)]
        if (!canvas.setParameter(id,key,value)) return false
        // toolSettingsChanged has already synchronously refreshed the
        // active menu. Reuse it instead of rebuilding the radial catalog.
        let menu=id===canvas.tool?quickMenu:canvas.menu(id)
        let parameter=menu.panel && menu.panel.parameters.find(p=>p.key===key)
        if(parameter && parameter.kind.type==="color"){
            recentColors=[Array.from(value)].concat(recentColors.filter(c=>hex(c)!==hex(value))).slice(0,8)
            canvas.setUiPreference("recentColors",JSON.stringify(recentColors))
        }
        if (settings.opened && settings.toolId===id) settings.menuData=menu
        if (quickPopup.opened && quickPopup.toolId===id) quickPopup.menuData=menu
        return true
    }
    function openSettings(t) {
        settings.dockMode=false
        settings.toolId=t.id; settings.menuData=canvas.menu(t.id); settings.open()
    }
    FontMetrics { id: settingsMetrics; font: root.font }
    // Measure descriptor text rather than the rendered layout, which
    // would create a width/implicit-width feedback loop.
    function preferredSettingsWidth(menu) {
        let panel=menu.panel
        let preferred=220
        function fit(label, allowance) {
            preferred=Math.max(preferred,Math.ceil(settingsMetrics.advanceWidth(String(label||"")))+allowance)
        }
        fit(menu.title,94)
        if(panel) {
            for(let parameter of panel.parameters || []) {
                fit(parameter.label,48)
                let kind=parameter.kind || {}
                if(kind.type==="number") preferred=Math.max(preferred,272)
                if(kind.type==="color") preferred=Math.max(preferred,300)
                if(kind.type==="choice")
                    for(let choice of kind.choices || [])fit(choice[0],76)
            }
        } else for(let choice of menu.choices || [])fit(choice.label,52)
        if(menu.rows_panel) {
            preferred=Math.max(preferred,300)
            for(let row of menu.rows_panel.rows || [])fit(row.label,52)
            for(let action of menu.rows_panel.actions || [])fit(action.label,52)
        }
        return Math.min(340,preferred)
    }
    // QVariantList sequences are not necessarily JavaScript arrays.
    function rgb(v) {return v && v.length===3 ? Qt.rgba(Number(v[0])/255,Number(v[1])/255,Number(v[2])/255,1) : "#000000"}
    function hex(v) {return v && v.length===3 ? "#"+Array.from(v).map(n=>Number(n).toString(16).padStart(2,"0")).join("") : ""}
    function popupRect(p) {return Qt.rect(p.x,p.y,p.width,p.height)}
    function loadColor(v) {
        let r=Number(v[0])/255,g=Number(v[1])/255,b=Number(v[2])/255
        let hi=Math.max(r,g,b),lo=Math.min(r,g,b),delta=hi-lo
        let h=delta===0?0:hi===r?((g-b)/delta+6)%6:hi===g?(b-r)/delta+2:(r-g)/delta+4
        advancedColor.hue=h/6
        advancedColor.saturation=hi===0?0:delta/hi
        advancedColor.brightness=hi
    }
    component ToolGlyph: Shape {
        id: glyphShape
        property string svg: ""
        property color ink: root.uiOnSurface
        implicitWidth: 24; implicitHeight: 24
        width:24; height:24
        // CurveRenderer provides analytic antialiasing on the GPU, with
        // the native QPainter fallback on the software scenegraph.
        // No low-DPI texture or full-window multisampling is needed.
        preferredRendererType:Shape.CurveRenderer
        antialiasing:true
        ShapePath {
            strokeColor:glyphShape.ink
            strokeWidth:2
            fillColor:"transparent"
            capStyle:ShapePath.RoundCap
            joinStyle:ShapePath.RoundJoin
            PathSvg{path:glyphShape.svg}
        }
    }
    // A single live reference stroke and optional help sweeps use the
    // document renderer. Slider tracks are purely semantic illustrations.
    // At most one detached native render batch; while it runs, retain
    // only the latest request for each track. Do not blank the previous
    // valid image or wait for plugin/raster work in the GUI event loop.
    property var pendingPreviewTracks:[]
    property var activePreviewBatch:[]
    property bool previewBusy:false
    property int previewContext:0
    function previewEligible(t){
        return t && t.toolId && (t.visible || t.sample) && t.previewEnabled &&
            (t.sample || (t.descriptor.kind && t.descriptor.kind.type==="number"))
    }
    // Pure dispatch policy, also exercised by the shell regression.
    function prioritizePreviewTracks(tracks){
        const eligible=tracks.filter(previewEligible)
        const live=eligible.filter(t=>t.sample&&!t.helpIllustration)
        return live.length?live:eligible
    }
    function previewPrioritySelfTest(){
        const live={toolId:"brush",sample:true,helpIllustration:false,previewEnabled:true,visible:true}
        const help={toolId:"brush",sample:false,helpIllustration:true,previewEnabled:true,visible:true,descriptor:{kind:{type:"number"}}}
        const hidden={toolId:"brush",sample:true,helpIllustration:false,previewEnabled:false,visible:false}
        const prioritized=prioritizePreviewTracks([help,hidden,live])
        const deferred=prioritizePreviewTracks([help,hidden])
        return prioritized.length===1&&prioritized[0]===live&&deferred.length===1&&deferred[0]===help
    }
    function requestPreview(track){
        if(!previewEligible(track))return
        // At most one replaceable request per track. Remove dead tracks
        // eagerly so repeated popup creation cannot grow the pending list.
        pendingPreviewTracks=pendingPreviewTracks.filter(previewEligible)
        if(!pendingPreviewTracks.includes(track))pendingPreviewTracks.push(track)
        if(previewBusy){
            const valid=activePreviewBatch.some(e=>previewEligible(e.track)&&e.track.previewTarget===e.target)
            const liveWaiting=track.sample&&!track.helpIllustration
            const liveRunning=activePreviewBatch.some(e=>e.track&&!e.track.helpIllustration&&e.track.sample)
            // Do not repeatedly cancel a visible live stroke during a
            // drag: that would starve it. Allow one completed image, then
            // pick up the newest value. Optional help is preemptible.
            if(!valid||(liveWaiting&&!liveRunning))canvas.cancelParameterPreviews()
        }
        if(!previewBusy&&!previewBatchTimer.running)previewBatchTimer.start()
    }
    function finishPreviewBatch(results,valid){
        const entries=activePreviewBatch
        activePreviewBatch=[];previewBusy=false
        for(let i=0;i<entries.length;i++){
            const entry=entries[i],track=entry.track
            if(!previewEligible(track)||track.previewTarget!==entry.target)continue
            if(valid){
                // During continuous movement show the newest completed
                // frame, never a result for a different tool or geometry.
                // A newer pending signature will replace it next.
                let preview=results[i]||({})
                if(preview.source || track.signature===entry.signature){
                    track.rendered=preview.source||""
                    track.renderedSignature=entry.signature
                    track.previewScale=preview.scale||1
                }
            }
            if(!valid || track.signature!==entry.signature)requestPreview(track)
        }
        if(pendingPreviewTracks.length&&!previewBatchTimer.running)previewBatchTimer.start()
    }
    Timer {
        id:previewBatchTimer
        interval:16
        repeat:false
        onTriggered:{
            if(root.previewBusy)return
            // A costly multi-value help sweep must not delay publication
            // of a single reference stroke. Never batch the two classes.
            const tracks=root.prioritizePreviewTracks(root.pendingPreviewTracks)
            root.pendingPreviewTracks=root.pendingPreviewTracks.filter(t=>root.previewEligible(t)&&!tracks.includes(t))
            if(!tracks.length)return
            root.activePreviewBatch=tracks.map(t=>({track:t,target:t.previewTarget,signature:t.signature}))
            root.previewBusy=true
            if(!canvas.requestParameterPreviews(tracks.map(t=>t.previewRequest()))){
                root.finishPreviewBatch([],false)
            }
        }
    }
    // Plugin-provided semantic help, usable by hover or a touch tap.
    component ParameterHelp: ToolButton {
        id:help
        property string description:""
        visible:description.length>0
        Layout.preferredWidth:26;Layout.preferredHeight:26
        padding:0;text:"?";font.pixelSize:13
        focusPolicy:Qt.NoFocus
        Accessible.name:description
        property bool disclosed:false
        hoverEnabled:true
        onClicked:disclosed=!disclosed
        onHoveredChanged:if(!hovered)disclosed=false
        property var descriptor:({})
        property var values:({})
        property string toolId:""
        objectName:"parameter-help-"+(descriptor.key||"")
        ToolTip {
            id:helpTip
            visible:help.visible&&(help.hovered||help.disclosed)
            delay:help.disclosed?0:350
            timeout:6000
            width:240
            contentItem:ColumnLayout {
                Label {Layout.fillWidth:true;text:help.description;wrapMode:Text.WordWrap;color:root.uiOnSurface}
                PreviewTrack {
                    objectName:"help-preview-"+(help.descriptor.key||"")
                    helpIllustration:true
                    Layout.fillWidth:true;Layout.preferredHeight:44
                    visible:help.descriptor.kind && (help.descriptor.kind.type==="number"||help.descriptor.kind.type==="range")
                    sample:help.descriptor.kind && help.descriptor.kind.type==="range"
                    toolId:help.toolId;descriptor:help.descriptor;values:help.values
                    previewEnabled:helpTip.visible
                }
                Label {visible:help.descriptor.kind && (help.descriptor.kind.type==="number"||help.descriptor.kind.type==="range");text:help.descriptor.kind.type==="range"?"Current pressure response":"Minimum → maximum";font.pixelSize:11;color:root.uiOnSurfaceVariant}
            }
            background:Rectangle{radius:8;color:root.uiSurface;border.color:root.uiOutline}
        }
    }
    component PreviewTrack: Item {
        id:previewTrack
        property string toolId:""
        property var descriptor:({})
        property var values:({})
        property bool vertical:false
        property bool sample:false
        property bool helpIllustration:false
        property int sampleHeight:64
        property bool previewEnabled:true
        property real fraction:0
        readonly property var contextValues:values||({})
        readonly property string previewTarget:root.previewContext+"|"+toolId+"|"+(descriptor.key||"")+"|"+Math.round(strokeImage.width)+"x"+Math.round(strokeImage.height)
        readonly property string signature:{
            let v=Object.assign({},contextValues)
            if(!sample)delete v[descriptor.key]
            return previewTarget+"|"+JSON.stringify(v)
        }
        property string rendered:""
        property string renderedSignature:""
        property real previewScale:1
        readonly property bool fitted:rendered.length>0 && previewScale<1-0.0001
        readonly property bool renderedPreview:rendered.length>0 && strokeImage.status===Image.Ready
        Accessible.description:fitted?"Stroke fitted to track; reference scale "+Number(previewScale.toPrecision(3)):"Stroke at fixed reference scale; reference input"
        function schedule(){
            if((visible || sample) && previewEnabled && (sample || (descriptor.kind && descriptor.kind.type==="number")) && toolId)
                root.requestPreview(previewTrack)
        }
        function previewRequest(){
            return {tool:toolId,key:sample?"":descriptor.key,values:contextValues,width:Math.round(strokeImage.width),height:Math.round(strokeImage.height)}
        }
        onSignatureChanged:schedule()
        onToolIdChanged:{rendered="";renderedSignature="";schedule()}
        onVisibleChanged:schedule()
        onPreviewEnabledChanged:schedule()
        Component.onCompleted:schedule()
        Rectangle {
            anchors.fill:parent
            radius:5;color:"#faf9f4";border.color:root.uiOutline
            visible:previewTrack.rendered.length>0
        }
        Image {
            id:strokeImage
            anchors.centerIn:parent
            width:previewTrack.vertical?previewTrack.height:previewTrack.width
            height:previewTrack.vertical?previewTrack.width:previewTrack.sample?previewTrack.sampleHeight:previewTrack.height
            rotation:previewTrack.vertical?-90:0
            source:previewTrack.rendered
            asynchronous:true;retainWhileLoading:true
            cache:false
            fillMode:Image.PreserveAspectFit
            visible:previewTrack.rendered.length>0
        }
        Text {
            anchors.right:parent.right;anchors.top:parent.top
            visible:previewTrack.fitted && previewTrack.renderedPreview
            text:"↕";font.pixelSize:10;color:root.uiOnSurfaceVariant
        }
        Rectangle {
            anchors.centerIn:parent
            width:previewTrack.vertical?4:parent.width
            height:previewTrack.vertical?parent.height:4
            radius:2;color:root.uiIndicatorTrack
            visible:!previewTrack.sample && !previewTrack.renderedPreview
            Rectangle {
                anchors.left:parent.left;anchors.bottom:parent.bottom
                width:previewTrack.vertical?parent.width:parent.width*previewTrack.fraction
                height:previewTrack.vertical?parent.height*previewTrack.fraction:parent.height
                radius:2;color:root.uiPrimary
            }
        }
    }
    component SemanticTrack: Item {
        id:semantic
        property var descriptor:({})
        property bool vertical:false
        property real fraction:0
        readonly property string style:descriptor.slider_style||""
        Item {
            anchors.centerIn:parent
            width:semantic.vertical?semantic.height:semantic.width
            height:semantic.vertical?semantic.width:semantic.height
            rotation:semantic.vertical?-90:0
            Rectangle {
                anchors.centerIn:parent;width:parent.width;height:4;radius:2
                color:root.uiIndicatorTrack;visible:semantic.style===""
                Rectangle {width:parent.width*semantic.fraction;height:parent.height;radius:2;color:root.uiPrimary}
            }
            Shape {
                anchors.fill:parent;visible:semantic.style==="width"
                ShapePath {
                    fillColor:root.uiOnSurface;strokeColor:"transparent"
                    PathSvg {path:"M 0 "+(semantic.vertical?semantic.width:semantic.height)/2+" L "+(semantic.vertical?semantic.height:semantic.width)+" 4 L "+(semantic.vertical?semantic.height:semantic.width)+" "+((semantic.vertical?semantic.width:semantic.height)-4)+" Z"}
                }
            }
            Rectangle {
                anchors.centerIn:parent;width:parent.width;height:Math.max(0,Math.min(20,parent.height-4))
                visible:semantic.style==="opacity";color:"#ffffff";clip:true
                Repeater {
                    model:Math.max(0,Math.ceil(parent.width/6))*4
                    Rectangle {required property int index;width:6;height:6;x:(index%Math.ceil(parent.width/6))*6;y:Math.floor(index/Math.ceil(parent.width/6))*6;color:(Math.floor(index/Math.ceil(parent.width/6))+index%Math.ceil(parent.width/6))%2?"#aab0b6":"#eeeeee"}
                }
                Rectangle {
                    anchors.fill:parent
                    gradient:Gradient {
                        orientation:Gradient.Horizontal
                        GradientStop{position:0;color:"transparent"}
                        GradientStop{position:1;color:root.uiOnSurface}
                    }
                }
            }
        }
    }
    // All contributed choice/gesture icons share the same cached asset source.
    component ChoiceGlyph: Image {
        id:choiceGlyph
        property var presentation:null
        width:24;height:24
        source: presentation && presentation.path ? "image://construction-icons/"+Qt.btoa(JSON.stringify([presentation.path,presentation.accent||""])).split("+").join("-").split("/").join("_").split("=").join("") : ""
        sourceSize.width:144;sourceSize.height:144
        cache:true
        fillMode:Image.PreserveAspectFit
    }
    // One pointer owner per navigation item. A rail's Flickable may steal
    // parallel movement; only an initially perpendicular gesture can commit.
    component DockGestureButton: IconButton {
        id:gestureButton
        signal settingsRequested()
        signal navigationSwiped(real distance)
        property var previewFamily:null
        MouseArea {
            id:railInput
            anchors.fill:parent
            acceptedButtons:Qt.LeftButton|Qt.RightButton
            preventStealing:false
            property point origin:Qt.point(0,0)
            property bool previewing:false
            property bool descended:false
            property int direction:0
            property bool moved:false
            property bool held:false
            // A shared explicit timer gives mouse and synthesized touch
            // presses the same hold threshold; motion cancels it.
            Timer {
                id:holdTimer
                interval:500;repeat:false
                onTriggered:{
                    if(railInput.pressed&&!railInput.moved&&!railInput.held){
                        railInput.held=true
                        gestureButton.settingsRequested()
                    }
                }
            }
            function measure(x,y) {
                let p=mapToItem(root.contentItem,x,y)
                let dx=p.x-origin.x,dy=p.y-origin.y
                let inward=root.dockInward(dx,dy)
                let parallel=root.sideDock?dy:dx
                if(!moved && Math.max(Math.abs(inward),Math.abs(parallel))>=12){
                    moved=true
                    holdTimer.stop()
                    if(Math.abs(inward)>Math.abs(parallel)*1.2){
                        direction=inward>0?1:-1
                        preventStealing=true
                    }
                }
                if(direction===1 && !held && !descended && inward>=root.touchTarget*0.5){
                    if(!previewing && gestureButton.previewFamily && root.dockMembers(gestureButton.previewFamily).length>1)
                        previewing=root.beginDockPreview(gestureButton.previewFamily)
                    else if(!previewing){
                        descended=true
                        gestureButton.navigationSwiped(inward)
                    }
                }
                if(previewing && root.updateDockPreview(p,parallel)){
                    previewing=false
                    descended=true
                }
                return inward
            }
            onPressed:mouse=>{
                origin=mapToItem(root.contentItem,mouse.x,mouse.y)
                direction=0;moved=false;held=false;previewing=false;descended=false
                preventStealing=false
                root.dockPointerActive=true
                if(mouse.button===Qt.LeftButton)holdTimer.restart()
            }
            onPositionChanged:mouse=>{
                if(pressed && !held)measure(mouse.x,mouse.y)
            }
            onReleased:mouse=>{
                holdTimer.stop()
                root.dockPointerActive=false
                if(held)return
                let inward=measure(mouse.x,mouse.y)
                let commit=!held && mouse.button===Qt.LeftButton && direction*inward>=root.touchTarget*0.5
                let selected=previewing&&root.endDockPreview(commit)
                previewing=false
                if(commit&&!selected&&!descended)gestureButton.navigationSwiped(inward)
                preventStealing=false
            }
            onCanceled:{
                holdTimer.stop()
                root.dockPointerActive=false
                if(previewing)root.endDockPreview(false)
                previewing=false;moved=true;held=true;direction=0;descended=false
                preventStealing=false
            }
            onClicked:mouse=>{
                if(moved||held)return
                if(mouse.button===Qt.RightButton)gestureButton.settingsRequested()
                else gestureButton.clicked()
            }
        }
    }
    component IconButton: ToolButton {
        id: iconButton
        property string glyph: ""
        property string label: ""
        property bool hasVariants:false
        property bool previewed:false
        property bool showVariantLabel:false
        property bool stackedVariantLabel:false
        property bool compactRootLabel:false
        property var toolColor:null
        readonly property string toolColorHex:root.hex(toolColor)
        implicitWidth:root.touchTarget;implicitHeight:root.touchTarget
        hoverEnabled:true
        Accessible.name:label
        Accessible.checkable:checkable || checked
        Accessible.checked:checked
        contentItem:Item {
            opacity:iconButton.enabled?1:0.38
            Item {
            anchors.horizontalCenter:parent.horizontalCenter
            anchors.top:parent.top
            width:iconButton.stackedVariantLabel?Math.min(root.touchTarget,parent.width):iconButton.showVariantLabel?Math.min(root.touchTarget,parent.width):parent.width
            height:iconButton.compactRootLabel?32:iconButton.stackedVariantLabel?width:iconButton.showVariantLabel?36:parent.height
            ToolGlyph {anchors.centerIn:parent;svg:iconButton.glyph;visible:svg.length>0;ink:iconButton.checked?root.uiPrimary:root.uiOnSurface}
            Label {anchors.centerIn:parent;text:iconButton.label.slice(0,2);visible:!iconButton.glyph;color:root.uiOnSurface}
            // Independent corner overlays, with no hit targets or layout width.
            Rectangle {
                objectName:"toolColorIndicator"
                visible:iconButton.toolColor!==null && iconButton.toolColor!==undefined
                anchors.left:parent.left;anchors.bottom:parent.bottom
                anchors.leftMargin:2;anchors.bottomMargin:2
                width:12;height:8;radius:1
                color:root.rgb(iconButton.toolColor)
                border.width:1;border.color:root.uiOnSurfaceVariant
            }
            // Variant affordance is part of the icon, not another button.
            Shape {
                visible:iconButton.hasVariants
                anchors.right:parent.right;anchors.bottom:parent.bottom
                anchors.rightMargin:2;anchors.bottomMargin:2
                width:7;height:7
                preferredRendererType:Shape.CurveRenderer
                antialiasing:true
                ShapePath {
                    strokeWidth:0;strokeColor:"transparent";fillColor:root.uiIndicator
                    startX:7;startY:0
                    PathLine{x:7;y:7} PathLine{x:0;y:7} PathLine{x:7;y:0}
                }
            }
            }
            Label {
                objectName:"variantLabel-"+iconButton.objectName
                visible:iconButton.showVariantLabel||iconButton.stackedVariantLabel
                x:0
                width:parent.width
                y:iconButton.compactRootLabel?34:iconButton.stackedVariantLabel?Math.min(root.touchTarget,parent.width):37
                text:iconButton.label;font.pixelSize:iconButton.compactRootLabel?9:iconButton.stackedVariantLabel?10:11
                wrapMode:iconButton.compactRootLabel?Text.NoWrap:Text.WordWrap;maximumLineCount:iconButton.compactRootLabel?1:2;elide:Text.ElideRight
                horizontalAlignment:Text.AlignHCenter;color:root.uiOnSurface
            }
        }
        background:Item {
            Rectangle {
                anchors.fill:parent;anchors.margins:4
                radius:(iconButton.showVariantLabel||iconButton.stackedVariantLabel)?10:20
                color:iconButton.checked?root.uiSelected:"transparent"
            }
            Rectangle {
                anchors.fill:parent;anchors.margins:4
                radius:(iconButton.showVariantLabel||iconButton.stackedVariantLabel)?10:20
                color:root.uiOnSurface
                opacity:!iconButton.enabled?0:iconButton.down?0.12:iconButton.activeFocus?0.10:iconButton.hovered?0.08:0
            }
            Rectangle {
                anchors.fill:parent;anchors.margins:2
                radius:(iconButton.showVariantLabel||iconButton.stackedVariantLabel)?12:22;color:"transparent";border.width:iconButton.activeFocus||iconButton.previewed?2:0;border.color:root.uiFocus
            }
        }
        ToolTip.text:label
        ToolTip.visible:Qt.platform.os!=="android" && hovered && !down && !root.dockPointerActive
        ToolTip.delay:600
    }
    property var quickMenu: ({})
    property var quickParameters: []
    property var pendingActions: {
        let result=[]
        if (canvas.interaction.pending && quickMenu.rows_panel)
            for (let row of quickMenu.rows_panel.rows || [])
                if (row.selected)
                    for (let action of row.actions || [])
                        if (action.enabled !== false && action.text) result.push(action)
        return result
    }
    function refreshQuick() {
        quickMenu=canvas.tool ? canvas.menu(canvas.tool) : ({})
        let descriptors=quickMenu.panel?quickMenu.panel.parameters.filter(p=>p.quick && (!activeColorParameter || p.key!==activeColorParameter.key)):[]
        if(JSON.stringify(descriptors)!==JSON.stringify(quickParameters))quickParameters=descriptors
    }
    function parameterLabel(p,v) {
        if (p.kind.type==="choice") {
            let selected=p.kind.choices.find(c=>JSON.stringify(c[1])===JSON.stringify(v))
            return selected ? selected[0] : String(v)
        }
        if (p.kind.type==="color") return root.hex(v)
        if (p.kind.type==="range") return v && v.length===2 ? (p.percentage?Math.round(v[0]*100)+"–"+Math.round(v[1]*100)+"%":Number(v[0]).toPrecision(3)+"–"+Number(v[1]).toPrecision(3)) : "—"
        if (!Number.isFinite(Number(v))) return "—"
        return p.percentage ? Math.round(v*100)+"%" : String(Number(Number(v).toPrecision(3)))
    }
    function choiceIndex(p,value) {
        return p.kind.choices.findIndex(c=>JSON.stringify(c[1])===JSON.stringify(value))
    }
    function choiceIcon(p,value) {
        if(!p.kind.icons)return null
        return p.kind.icons[root.choiceIndex(p,value)]||null
    }
    function cycleChoice(p,delta) {
        if(!p.kind.choices.length)return
        let i=root.choiceIndex(p,quickMenu.panel.values[p.key])
        let n=p.kind.choices.length
        root.applyParameter(canvas.tool,p.key,p.kind.choices[(i+delta+n)%n][1])
    }
    function isToggle(p) {
        let choices=p.kind.type==="choice" ? p.kind.choices : []
        return choices.length===2 && choices.some(c=>c[0]==="On" && c[1]===true)
            && choices.some(c=>c[0]==="Off" && c[1]===false)
    }
    function quickLabel(p, draft) {
        return parameterLabel(p,draft === undefined ? quickMenu.panel.values[p.key] : draft)
    }
    Connections {
        target: canvas
        function onToolsChanged() { root.previewContext++;root.loadPreferences();root.refreshDockModel();root.colorRevision++ }
        function onParameterPreviewsReady(results,valid){root.finishPreviewBatch(results,valid)}
        function onToolChanged() {
            if(radialWheel.visible)radialWheel.close()
            root.followExternalTool()
            root.refreshDockModel()
            root.refreshQuick()
            // Reconcile after the active descriptor and visible branch bindings settle.
            Qt.callLater(root.syncToolSettings)
        }
        function onToolSettingsChanged() { root.colorRevision++;root.refreshQuick();root.refreshFullSettings() }
        function onInteractionChanged() { root.refreshQuick() }
    }
    function groups() {
        let names = ["All"]
        for (let t of canvas.tools) {
            let label = t.group ? t.group.label : "Other"
            if (!names.includes(label)) names.push(label)
        }
        return names
    }
    function shownTools(query) {
        let term=(query||"").trim().toLowerCase()
        return canvas.tools.filter(t=>{
            let category=t.group?t.group.label:"Other"
            return term ? (t.label+" "+category).toLowerCase().includes(term) : root.toolGroup==="All" || category===root.toolGroup
        })
    }
    function openLibrary() {
        let active=canvas.tools.find(t=>t.id===canvas.tool)
        toolGroup=active && active.group ? active.group.label : "All"
        toolLibrary.query=""
        toolLibrary.open()
    }
    function openTool(t,anchor) {
        if (t.file_input && t.file_input.length) {
            mediaDialog.toolId = t.id
            mediaDialog.open()
        } else if (t.menu && t.gesture && canvas.tool === t.id && anchor) {
            root.openToolOptions(t,anchor)
        } else if (t.menu && !t.gesture) {
            root.openSettings(t)
        } else { canvas.activate(t.id); canvas.forceActiveFocus() }
    }
    Material.theme: Material.Light
    Material.accent:root.uiPrimary
    Material.primary:root.uiPrimary
    Material.foreground:root.uiOnSurface
    Material.background:root.uiSurface
    CanvasSurface {
        id: canvas
        objectName: "canvasSurface"
        inputExclusion: dock
        secondaryInputExclusion: root.fullSettings ? settings : null
        auxiliaryInputExclusion:interactionStrip
        Accessible.role: Accessible.Pane
        Accessible.name: "Drawing surface"
        enabled: (!settings.opened || root.fullSettings) && !openDialog.visible && !inputSettings.opened && !contextDialog.opened && !mediaDialog.visible && !quickPopup.opened && !rowAction.opened && !toolLibrary.opened && !fileMenu.opened && !advancedColor.opened && !radialWheel.visible
        focus: true
        onRadialRequested:(tool,position)=>radialWheel.openFor(tool,position)
        onContextRequested: (sections, position) => { contextDialog.sections = sections; contextDialog.open() }
        anchors.fill: parent
    }
    FileDialog {
        id: openDialog
        nameFilters: ["Canvas documents (*.canvas)"]
        onAccepted: { canvas.open(selectedFile); canvas.forceActiveFocus() }
        onRejected: canvas.forceActiveFocus()
    }
    FileDialog {
        id: mediaDialog
        property string toolId
        title: toolId === "phenix.media.import-pdf" ? "Import PDF" : "Import image"
        nameFilters: toolId === "phenix.media.import-pdf" ? ["PDF files (*.pdf)"] : ["Images (*.png *.jpg *.jpeg *.webp *.bmp *.gif)", "All files (*)"]
        onAccepted: { canvas.importFile(toolId,selectedFile); canvas.forceActiveFocus() }
        onRejected: canvas.forceActiveFocus()
    }
    // Full canvas remains stable; edge-anchored chrome excludes its own input.
    Rectangle {
        id: dock
        objectName: "anchoredDock"
        z: 5
        x: root.dockX>0.5?parent.width-width:0
        y:0
        readonly property bool fullHeight:true
        width: root.compactRailWidth+(familyRail.visible?root.familyRailWidth:0)+(settingsSlot.visible?settingsSlot.panelWidth:0)
        height:parent.height
        color:root.uiSurface
        Rectangle {
            visible:familyRail.visible
            x:dockContent.x+familyRail.x
            width:root.familyRailWidth
            height:dock.height
            color:root.uiContainer
        }
        Rectangle {
            visible:settingsSlot.visible
            x:dockContent.x+settingsSlot.x
            width:settingsSlot.panelWidth
            height:dock.height
            color:root.uiSurface
        }
        GridLayout {
            id: dockContent
            anchors.fill:parent
            // System insets protect controls; chrome itself reaches the edge.
            anchors.topMargin:root.safeMargin
            anchors.bottomMargin:root.safeBottomMargin
            columns:3
            layoutDirection:root.dockX>0.5?Qt.RightToLeft:Qt.LeftToRight
            columnSpacing:0;rowSpacing:3
            GridLayout {
                objectName:"mainToolRail"
                Layout.row:root.sideDock?0:2
                Layout.column:0
                columns:root.sideDock?1:9
                columnSpacing:2;rowSpacing:2
                Layout.alignment:Qt.AlignTop
                Layout.fillHeight:dock.fullHeight
                Layout.minimumWidth:root.compactRailWidth
                Layout.preferredWidth:root.compactRailWidth
                Layout.maximumWidth:root.compactRailWidth
                IconButton {
                    visible: true
                    label: "Notebooks and actions"
                    glyph: "M 2 6 L 9 6 L 12 9 L 22 9 L 22 20 L 2 20 Z"
                    onClicked: fileMenu.open()
                }
                IconButton {
                    visible: true
                    objectName: "allToolsButton"
                    label: "All tools"
                    glyph: "M 3 3 L 10 3 L 10 10 L 3 10 Z M 14 3 L 21 3 L 21 10 L 14 10 Z M 3 14 L 10 14 L 10 21 L 3 21 Z M 14 14 L 21 14 L 21 21 L 14 21 Z"
                    onClicked: root.openLibrary()
                }
                ScrollView {
                    id:rootRailScroll
                    visible: true
                    Layout.preferredWidth:root.sideDock?root.touchTarget+4:Math.min(Math.max(root.touchTarget,root.width-350),toolRow.implicitWidth)
                    Layout.preferredHeight:root.sideDock?Math.max(root.touchTarget,toolRow.implicitHeight):root.touchTarget
                    Layout.minimumHeight:root.touchTarget
                    Layout.fillHeight:dock.fullHeight
                    clip: true
                    Binding {target:rootRailScroll.contentItem;property:"flickableDirection";value:root.sideDock?Flickable.VerticalFlick:Flickable.HorizontalFlick}
                    ScrollBar.vertical.policy:root.sideDock?ScrollBar.AsNeeded:ScrollBar.AlwaysOff
                    ScrollBar.horizontal.policy:root.sideDock?ScrollBar.AlwaysOff:ScrollBar.AsNeeded
                    Grid {
                        id: toolRow
                        columns:root.sideDock?1:Math.max(1,root.dockTools().length)
                        spacing: 2
                        Repeater {
                            model: root.dockTools()
                            delegate: Row {
                                id: toolSlot
                                required property var modelData
                                spacing: 0
                                DockGestureButton {
                                    id: dockToolButton
                                    previewFamily:toolSlot.modelData.gesture?toolSlot.modelData:null
                                    objectName: "dockTool-"+toolSlot.modelData.id
                                    // The root uses the remembered tool's sharp vector
                                    // glyph just like the child rail; the corner cue
                                    // and group caption distinguish expandable families.
                                    glyph: root.rememberedMember(toolSlot.modelData,root.branchState(root.dockKey(toolSlot.modelData))).icon || ""
                                    label: root.dockMembers(toolSlot.modelData).length>1
                                        ? (toolSlot.modelData.group.id==="canvas.construction.references"?"Guides":toolSlot.modelData.group.label)
                                        : toolSlot.modelData.label
                                    padding:2
                                    stackedVariantLabel:true
                                    compactRootLabel:true
                                    implicitHeight:56
                                    checked: root.dockKey(root.activeToolDescriptor)===root.dockKey(toolSlot.modelData)
                                    hasVariants:root.dockMembers(toolSlot.modelData).length>1
                                    toolColor:root.toolColor(root.rememberedMember(toolSlot.modelData,root.branchState(root.dockKey(toolSlot.modelData))).id,root.colorRevision)
                                    Accessible.description:"Tap to activate"+(hasVariants?"; swipe inward for variants":"")+(root.rememberedMember(toolSlot.modelData,root.branchState(root.dockKey(toolSlot.modelData))).menu?"; hold for settings":"")+(toolColor?"; color "+root.hex(toolColor):"")
                                    onClicked: root.selectDockRoot(toolSlot.modelData)
                                    onPressAndHold: root.toggleDockSettings(toolSlot.modelData,true,true)
                                    onSettingsRequested:root.toggleDockSettings(toolSlot.modelData,true,true)
                                    onNavigationSwiped:distance=>root.dockSwipe(toolSlot.modelData,true,distance)
                                }
                            }
                        }
                    }
                }
                IconButton {
                    visible:true;objectName:"fingerDrawButton";checkable:true;checked:canvas.fingerDraw
                    glyph:"M 7 12 L 7 5 C 7 3 10 3 10 5 L 10 10 L 10 3 C 10 1 13 1 13 3 L 13 10 L 13 4 C 13 2 16 2 16 4 L 16 11 L 16 7 C 16 5 19 5 19 7 L 19 15 C 19 21 15 22 12 22 C 8 22 6 19 4 16 L 2 13 C 1 11 3 9 5 10 Z"
                    label:"Finger drawing";Accessible.role:Accessible.CheckBox
                    onClicked:{canvas.fingerDraw=checked;canvas.forceActiveFocus()}
                }
                IconButton {visible:root.width>=400;label:"Undo";glyph:"M 9 5 L 3 11 L 9 17 M 3 11 L 14 11 C 19 11 21 14 21 19";onClicked:{canvas.undo();canvas.forceActiveFocus()}}
                IconButton {visible:root.width>=400;label:"Redo";glyph:"M 15 5 L 21 11 L 15 17 M 21 11 L 10 11 C 5 11 3 14 3 19";onClicked:{canvas.redo();canvas.forceActiveFocus()}}

            }
            ScrollView {
                id:familyRail
                objectName:"toolFamilyRail"
                Layout.row:root.sideDock?0:1
                Layout.column:root.sideDock?1:0
                visible:root.familyVisible && root.familyMembers.length>1
                Layout.alignment:Qt.AlignTop
                Layout.fillHeight:dock.fullHeight
                Layout.minimumWidth:root.familyRailWidth
                Layout.preferredWidth:root.familyRailWidth
                Layout.maximumWidth:root.familyRailWidth
                Layout.preferredHeight:root.sideDock?Math.max(root.touchTarget,familyTools.implicitHeight):root.touchTarget
                Layout.minimumHeight:root.touchTarget
                clip:true
                contentWidth:familyTools.implicitWidth
                contentHeight:Math.max(familyTools.implicitHeight,availableHeight)
                Binding {target:familyRail.contentItem;property:"flickableDirection";value:root.sideDock?Flickable.VerticalFlick:Flickable.HorizontalFlick}
                ScrollBar.vertical.policy:root.sideDock?ScrollBar.AsNeeded:ScrollBar.AlwaysOff
                ScrollBar.horizontal.policy:root.sideDock?ScrollBar.AlwaysOff:ScrollBar.AsNeeded
                Item {
                    width:familyRail.contentWidth
                    height:familyRail.contentHeight
                    MouseArea {
                        objectName:"familyRailBackground"
                        anchors.fill:parent
                        property point origin:Qt.point(0,0)
                        onPressed:mouse=>origin=mapToItem(root.contentItem,mouse.x,mouse.y)
                        onReleased:mouse=>{
                            let p=mapToItem(root.contentItem,mouse.x,mouse.y)
                            let inward=root.dockInward(p.x-origin.x,p.y-origin.y)
                            if(inward<=-root.touchTarget*0.5 && Math.abs(inward)>Math.abs(p.y-origin.y)){
                                root.setBranch("",null)
                                canvas.forceActiveFocus()
                            }
                        }
                    }
                Grid {
                    id:familyTools
                    columns:root.sideDock?1:Math.max(1,root.familyMembers.length)
                    spacing:2
                    Repeater {
                        model:root.familyMembers
                        delegate:DockGestureButton {
                            required property var modelData
                            objectName:"familyTool-"+modelData.id
                            width:root.familyTileWidth
                            height:root.familyTileHeight
                            // Reserve predictable caption height inside the
                            // full rectangular selection/touch target.
                            padding:2
                            stackedVariantLabel:true
                            previewed:root.dockPreviewTarget===modelData.id
                            glyph:modelData.icon||""
                            label:modelData.label
                            checked:canvas.tool===modelData.id
                            toolColor:root.toolColor(modelData.id,root.colorRevision)
                            Accessible.description:"Tap to select; swipe outward to close family; swipe inward or hold for settings"
                            onClicked:root.selectDockLeaf(modelData)
                            onPressAndHold:root.toggleDockSettings(modelData,false,true)
                            onSettingsRequested:root.toggleDockSettings(modelData,false,true)
                            onNavigationSwiped:distance=>root.dockSwipe(modelData,false,distance)
                        }
                    }
                }
                }
            }
            Item {
                id:settingsSlot
                objectName:"dockSettingsContainer"
                Layout.row:0;Layout.column:2;Layout.fillHeight:true
                readonly property bool compactWanted:root.settingsVisible && !settings.opened
                readonly property real panelWidth:root.fullSettings?settings.panelWidth:compactPanel.railWidth
                visible:compactWanted||root.fullSettings
                Layout.minimumWidth:panelWidth;Layout.preferredWidth:panelWidth;Layout.maximumWidth:panelWidth
                GridLayout {
                id:compactPanel
                objectName:"compactSettingsPanel"
                anchors.fill:parent
                visible:settingsSlot.compactWanted
                columns:1
                columnSpacing:2;rowSpacing:2
                readonly property real railWidth:Math.max(root.compactRailWidth,Math.min(root.compactRailWidth*3,quickRow.implicitWidth+4))
                ScrollView {
                id:quickScroll
                objectName:"quickSettingsScroll"
                Layout.row:root.sideDock?1:0
                Layout.column:0
                Layout.preferredWidth:root.sideDock?compactPanel.railWidth:Math.min(Math.max(0,root.width-76),quickRow.implicitWidth)
                Layout.preferredHeight:root.sideDock?quickRow.height:root.touchTarget
                Layout.minimumHeight:root.touchTarget
                Layout.fillHeight:dock.fullHeight
                contentWidth:quickRow.implicitWidth
                contentHeight:root.sideDock?quickRow.height:quickRow.implicitHeight
                clip: true
                ScrollBar.vertical.policy:ScrollBar.AlwaysOff
                ScrollBar.horizontal.policy:ScrollBar.AsNeeded
                Flow {
                    id: quickRow
                    objectName:"quickSettingsFlow"
                    flow:root.sideDock?Flow.TopToBottom:Flow.LeftToRight
                    height:root.sideDock?Math.max(root.touchTarget,root.safeHeight-12-root.touchTarget-2-8):implicitHeight
                    spacing:4
                    // Use the same packing rule as Flow without depending on
                    // the palette's own size or post-layout child positions.
                    function paletteSpace(){
                        let used=0
                        for(let child of children){
                            if(child===quickPalette)break
                            if(!child.visible||child.height<=0)continue
                            if(used>0&&used+spacing+child.height>height)used=0
                            used+=(used>0?spacing:0)+child.height
                        }
                        let remaining=height-used-(used>0?spacing:0)
                        return remaining>=2*root.touchTarget+5?remaining:height
                    }
                    PreviewTrack {
                        objectName:"compact-live-stroke"
                        sample:true;sampleHeight:root.touchTarget;toolId:canvas.tool;vertical:root.sideDock
                        width:root.sideDock?root.touchTarget:112
                        height:root.sideDock?76:root.touchTarget
                        visible:rendered.length>0
                        // A hidden unsupported sample must still be probed
                        // when the tool changes, without occupying rail space.
                        previewEnabled:compactPanel.visible
                        values:root.quickMenu.panel?root.quickMenu.panel.values:({})
                    }
                    Repeater {
                        model: root.quickParameters
                        delegate: Column {
                            id:quickEntry
                            required property var modelData
                            property var descriptor:modelData
                            property bool segmented:descriptor.kind.type==="choice" && !root.isToggle(descriptor) && descriptor.kind.choices.length>=2 && descriptor.kind.choices.length<=3
                            property bool direct:root.sideDock && descriptor.kind.type==="number" && !descriptor.integer && (descriptor.key==="width" || descriptor.key==="opacity")
                            width:segmented?(root.sideDock?root.touchTarget:root.touchTarget*descriptor.kind.choices.length):root.sideDock?root.touchTarget:quickDockButton.implicitWidth
                            spacing:1
                            Rectangle {
                                objectName:"quick-segments-"+quickEntry.descriptor.key
                                visible:quickEntry.segmented
                                width:quickEntry.width
                                height:segmentLayout.implicitHeight+4
                                radius:8;color:root.uiContainer;border.color:root.uiOutline
                                Grid {
                                    id:segmentLayout
                                    x:2;y:2
                                    columns:root.sideDock?1:quickEntry.descriptor.kind.choices.length
                                    spacing:0
                                    Repeater {
                                        model:quickEntry.segmented?quickEntry.descriptor.kind.choices:[]
                                        delegate:ToolButton {
                                            id:segment
                                            required property var modelData
                                            required property int index
                                            objectName:"quick-segment-"+quickEntry.descriptor.key+"-"+index
                                            width:root.sideDock?quickEntry.width-4:(quickEntry.width-4)/segmentLayout.columns
                                            height:root.touchTarget
                                            // Selection is owned by the parameter value. Do not
                                            // allow a second click on the chosen segment to toggle it off.
                                            checkable:false
                                            checked:JSON.stringify(root.quickMenu.panel.values[quickEntry.descriptor.key])===JSON.stringify(modelData[1])
                                            Accessible.checkable:true
                                            Accessible.checked:checked
                                            Accessible.name:quickEntry.descriptor.label+": "+modelData[0]
                                            focusPolicy:Qt.NoFocus
                                            background:Rectangle{
                                                radius:6;color:segment.checked?root.uiSelected:"transparent"
                                                border.width:segment.checked?1:0;border.color:root.uiFocus
                                            }
                                            contentItem:Column{
                                                spacing:1
                                                ChoiceGlyph{
                                                    anchors.horizontalCenter:parent.horizontalCenter
                                                    visible:!!quickEntry.descriptor.kind.icons
                                                    presentation:root.choiceIcon(quickEntry.descriptor,segment.modelData[1])
                                                    width:22;height:22
                                                }
                                                Label{
                                                    width:parent.width
                                                    text:segment.modelData[0]
                                                    color:root.uiOnSurface;font.pixelSize:9
                                                    wrapMode:Text.WordWrap;maximumLineCount:2;elide:Text.ElideRight
                                                    horizontalAlignment:Text.AlignHCenter
                                                }
                                            }
                                            onClicked:root.applyParameter(canvas.tool,quickEntry.descriptor.key,modelData[1])
                                        }
                                    }
                                }
                            }
                            ToolButton {
                            property var modelData:quickEntry.descriptor
                            id: quickDockButton
                            visible:!quickEntry.segmented
                            width:quickEntry.width
                            implicitHeight:quickEntry.direct?32:root.touchTarget
                            focusPolicy:Qt.NoFocus
                            objectName: "quick-"+modelData.key
                            text: modelData.kind.type==="color" ? "" : root.quickLabel(modelData)
                            Accessible.name: modelData.label+": "+root.quickLabel(modelData)
                            icon.color: "transparent"
                            property bool iconChoice:!!modelData.kind.icons
                            implicitWidth:root.sideDock||iconChoice?root.touchTarget:modelData.kind.type==="color"?64:Math.max(60,Math.ceil(settingsMetrics.advanceWidth(text))+36)
                            contentItem: Item {
                                Row {
                                    visible:!quickDockButton.iconChoice
                                    anchors.centerIn: parent; spacing: 4
                                    ToolGlyph {svg: quickDockButton.modelData.icon || ""; visible: quickDockButton.modelData.kind.type!=="color" && !quickEntry.direct && !root.sideDock}
                                    Rectangle {visible: quickDockButton.modelData.kind.type==="color";width:26;height:26;radius:13;border.color:"#bcc5cf";color:root.rgb(root.quickMenu.panel.values[quickDockButton.modelData.key])}
                                    Label {anchors.verticalCenter:parent.verticalCenter;visible:quickDockButton.modelData.kind.type!=="color";width:root.sideDock?root.touchTarget-8:Math.max(24,quickDockButton.implicitWidth-36);horizontalAlignment:Text.AlignHCenter;wrapMode:Text.WordWrap;maximumLineCount:2;elide:Text.ElideRight;text:(!quickEntry.direct&&quickDockButton.modelData.kind.type==="number"?quickDockButton.modelData.label+"\n":"")+root.quickLabel(quickDockButton.modelData,quickEntry.direct&&directSlider.pressed?directSlider.actual(directSlider.value):undefined);font.pixelSize:quickEntry.direct?12:10;color:root.uiOnSurface}
                                    ToolGlyph {visible:quickDockButton.modelData.kind.type==="color" && !root.sideDock;svg:"M 7 10 L 12 15 L 17 10"}
                                }
                                ChoiceGlyph {
                                    anchors.centerIn:parent
                                    visible:quickDockButton.iconChoice
                                    presentation:quickDockButton.iconChoice?root.choiceIcon(quickDockButton.modelData,root.quickMenu.panel.values[quickDockButton.modelData.key]):null
                                }
                            }
                            ToolTip.text:Accessible.name
                            ToolTip.visible:hovered && !pressed && Qt.platform.os!=="android"
                            onClicked:if(iconChoice)root.cycleChoice(modelData,1);else root.openParameter(canvas.tool,modelData,quickDockButton,false)
                            onPressAndHold:if(iconChoice)root.openParameter(canvas.tool,modelData,quickDockButton,false)
                            DragHandler {
                                enabled:quickDockButton.iconChoice
                                target:null
                                xAxis.enabled:root.sideDock
                                yAxis.enabled:!root.sideDock
                                property real distance:0
                                onActiveTranslationChanged:if(active)distance=root.sideDock?activeTranslation.x:activeTranslation.y
                                onActiveChanged:{
                                    if(active)distance=0
                                    else if(Math.abs(distance)>12)root.cycleChoice(quickDockButton.modelData,distance>0?1:-1)
                                }
                            }
                            }
                            Slider {
                                id:directSlider
                                objectName:"direct-"+quickEntry.descriptor.key
                                visible:quickEntry.direct
                                anchors.horizontalCenter:parent.horizontalCenter
                                width:root.touchTarget;height:104
                                padding:0
                                focusPolicy:Qt.NoFocus
                                orientation:Qt.Vertical
                                background:SemanticTrack {
                                    objectName:"direct-preview-"+quickEntry.descriptor.key
                                    x:(directSlider.width-width)/2;y:10
                                    width:30;height:directSlider.height-20
                                    descriptor:quickEntry.descriptor
                                    vertical:true;fraction:directSlider.position
                                }
                                handle:Rectangle {
                                    x:(directSlider.width-width)/2
                                    y:6+directSlider.visualPosition*(directSlider.height-12-height)
                                    width:38;height:8;radius:3
                                    color:"transparent";border.color:root.uiPrimary;border.width:2
                                    Rectangle{anchors.fill:parent;anchors.margins:2;radius:1;border.color:"white";color:"transparent"}
                                }
                                from:0;to:1
                                Accessible.name:quickEntry.descriptor.label
                                property real lo:Number(quickEntry.descriptor.kind.min ?? 0)
                                property real hi:Number(quickEntry.descriptor.kind.max ?? 1)
                                property bool logarithmic:!!quickEntry.descriptor.logarithmic && lo>0
                                property real current:Number(root.quickMenu.panel.values[quickEntry.descriptor.key])||0
                                function actual(t) {
                                    let v=logarithmic?lo*Math.pow(hi/lo,t):lo+(hi-lo)*t
                                    return quickEntry.descriptor.integer?Math.round(v):v
                                }
                                function normalized(v) {
                                    return hi===lo?0:logarithmic?Math.log(Math.max(lo,v)/lo)/Math.log(hi/lo):(v-lo)/(hi-lo)
                                }
                                value:normalized(current)
                                function commitValue(){root.applyParameter(canvas.tool,quickEntry.descriptor.key,actual(value))}
                                onMoved:root.queueParameter(canvas.tool,quickEntry.descriptor.key,actual(value))
                                onPressedChanged:if(!pressed){
                                    root.flushParameter(canvas.tool,quickEntry.descriptor.key)
                                    if(Math.abs(actual(value)-current)>0.00001)commitValue()
                                }
                            }
                        }
                    }
                                    Repeater {
                        model: root.pendingActions
                        delegate: Button {
                            required property var modelData
                            text:modelData.label
                            width:root.sideDock?root.touchTarget:implicitWidth
                            height:root.touchTarget
                            contentItem:Label{text:modelData.label;wrapMode:Text.WordWrap;maximumLineCount:2;elide:Text.ElideRight;horizontalAlignment:Text.AlignHCenter;verticalAlignment:Text.AlignVCenter;font.pixelSize:11}
                            onClicked:{settings.toolId=canvas.tool;settings.menuData=root.quickMenu;rowAction.openAction(modelData)}
                        }
                    }
                GridLayout {
                    id:quickPalette
                    objectName:"quickPaletteSection"
                    visible:root.activeColorParameter!==null
                    width:root.sideDock?root.touchTarget:implicitWidth
                    height:root.sideDock?quickRow.paletteSpace():implicitHeight
                    columns:root.sideDock?1:2
                    rowSpacing:2;columnSpacing:2
                    Rectangle {
                        visible:root.sideDock
                        Layout.columnSpan:root.sideDock?1:2
                        Layout.preferredWidth:root.touchTarget
                        Layout.preferredHeight:1
                        color:root.uiOutline
                    }
                    ToolButton {
                        id:quickColor
                        objectName:"quick-color"
                        Layout.preferredWidth:root.touchTarget;Layout.preferredHeight:root.touchTarget
                        padding:4;focusPolicy:Qt.NoFocus
                        Accessible.name:root.activeColorParameter?root.activeColorParameter.label+": "+root.hex(root.activeColor):"Color"
                        contentItem:Item {
                            Rectangle {
                                anchors.horizontalCenter:parent.horizontalCenter;anchors.top:parent.top
                                anchors.topMargin:1;width:28;height:28;radius:14
                                color:root.rgb(root.activeColor);border.color:root.uiOnSurfaceVariant
                            }
                            Shape {
                                anchors.horizontalCenter:parent.horizontalCenter;anchors.bottom:parent.bottom
                                width:10;height:6
                                preferredRendererType:Shape.CurveRenderer
                                ShapePath {
                                    strokeColor:root.uiOnSurface;strokeWidth:1.5;fillColor:"transparent"
                                    startX:0;startY:0
                                    PathLine{x:5;y:5} PathLine{x:10;y:0}
                                }
                            }
                        }
                        onClicked:if(root.activeColorParameter)root.openParameter(canvas.tool,root.activeColorParameter,quickColor,false)
                    }
                    Flickable {
                        id:quickSwatchScroll
                        objectName:"quickSwatchScroll"
                        Layout.preferredWidth:root.sideDock?root.touchTarget:Math.min(root.width-88,root.touchTarget*4)
                        Layout.preferredHeight:root.sideDock?Math.max(root.touchTarget,quickPalette.height-root.touchTarget-5):root.touchTarget
                        Layout.fillHeight:root.sideDock
                        clip:true
                        contentWidth:swatchGrid.implicitWidth
                        contentHeight:swatchGrid.implicitHeight
                        onContentHeightChanged:contentY=Math.min(contentY,Math.max(0,contentHeight-height))
                        onContentWidthChanged:contentX=Math.min(contentX,Math.max(0,contentWidth-width))
                        flickableDirection:root.sideDock?Flickable.VerticalFlick:Flickable.HorizontalFlick
                        boundsBehavior:Flickable.StopAtBounds
                        ScrollBar.vertical:ScrollBar {
                            policy:root.sideDock && quickSwatchScroll.contentHeight>quickSwatchScroll.height?ScrollBar.AlwaysOn:ScrollBar.AlwaysOff
                            width:4;padding:0
                        }
                        ScrollBar.horizontal:ScrollBar {
                            policy:!root.sideDock && quickSwatchScroll.contentWidth>quickSwatchScroll.width?ScrollBar.AsNeeded:ScrollBar.AlwaysOff
                            height:4;padding:0
                        }
                        Grid {
                            id:swatchGrid
                            columns:root.sideDock?1:Math.max(1,root.paletteEntries(root.activeColorParameter).length)
                            Repeater {
                                model:root.paletteEntries(root.activeColorParameter)
                                delegate:ToolButton {
                                    id:railSwatch
                                    required property var modelData
                                    required property int index
                                    objectName:"direct-color-"+index
                                    width:root.touchTarget;height:root.touchTarget;padding:4
                                    focusPolicy:Qt.NoFocus
                                    Accessible.name:modelData[0]
                                    property bool selected:root.hex(modelData[1])===root.hex(root.activeColor)
                                    Accessible.checkable:true;Accessible.checked:selected
                                    background:Rectangle {
                                        anchors.centerIn:parent;width:24;height:24;radius:12
                                        color:root.rgb(railSwatch.modelData[1])
                                        border.color:railSwatch.selected?root.uiPrimary:root.uiOnSurfaceVariant
                                        border.width:railSwatch.selected?2:1
                                    }
                                    contentItem:Item {
                                        ToolGlyph {
                                            anchors.centerIn:parent;visible:railSwatch.selected
                                            svg:"M 6 12 L 10 16 L 18 8"
                                            ink:Number(railSwatch.modelData[1][0])+Number(railSwatch.modelData[1][1])+Number(railSwatch.modelData[1][2])>480?"#182433":"white"
                                        }
                                    }
                                    onClicked:if(root.activeColorParameter)root.applyParameter(canvas.tool,root.activeColorParameter.key,modelData[1])
                                }
                            }
                        }
                    }
                }

                }
                }
                IconButton {
                    objectName:"fullSettingsToggle"
                    visible:canvas.tools.some(t=>t.id===canvas.tool && t.menu)
                    label:"Expand tool settings"
                    Accessible.description:"Tap or swipe toward canvas to expand; swipe down to dismiss"
                    Layout.row:0
                    Layout.column:root.sideDock?0:1
                    Layout.alignment:root.sideDock?(root.dockX>0.5?Qt.AlignLeft:Qt.AlignRight):Qt.AlignVCenter
                    implicitWidth:root.touchTarget;implicitHeight:root.touchTarget
                    focusPolicy:Qt.NoFocus
                    padding:0
                    onClicked:root.toggleFullSettings()
                    contentItem:Ui.EdgeDragHandle {
                        direction:root.sideDock?(root.dockX>0.5?Qt.LeftArrow:Qt.RightArrow):Qt.UpArrow
                        edgeAlignment:root.sideDock?(root.dockX>0.5?Qt.AlignLeft:Qt.AlignRight):Qt.AlignBottom
                        surfaceColor:root.uiContainer
                        indicatorColor:root.uiPrimary
                        activeColor:root.uiFocus
                        highlighted:parent.hovered
                        dragging:fullSettingsDrag.dragging
                    }
                    Ui.EdgeDragHandler {
                        id:fullSettingsDrag
                        verticalDrag:true
                        onDragFinished:(dx,dy,committed)=>{if(committed)root.settingsDisclosureSwipe(dx,dy,true)}
                    }
                }
                }
            }
        }
    }
    // Center guidance within the unobstructed canvas, not beside the
    // dock. ApplicationWindow headers already reserve content-item space.
    // An in-content horizontal top dock additionally reserves its bottom edge.
    readonly property real guidanceLeft: dock.visible&&sideDock&&dockX<=0.5?dock.x+dock.width:0
    readonly property real guidanceRight: dock.visible&&sideDock&&dockX>0.5?dock.x:contentItem.width
    readonly property real guidanceTop: dock.visible&&!sideDock&&dock.y<=safeMargin?dock.y+dock.height:0
    // On platforms with an overlaid system bar, extend the tab background
    // to the top edge but keep its controls inside the safe area.
    readonly property real guidanceContentInset: Math.max(0,safeMargin-guidanceTop)
    // Guidance is not a dock layout child. Idle guidance is available in
    // the inspector; pending construction actions keep a bounded surface.
    Rectangle {
        id:interactionStrip
        objectName:"interactionStatusStrip"
        z:6
        visible:(!!canvas.interaction.pending || (!!root.activeToolDescriptor.id && root.activeToolDescriptor.readiness!=="approved"))
        width:Math.max(1,Math.min(statusBody.implicitWidth+12,root.guidanceRight-root.guidanceLeft-16))
        height:statusBody.implicitHeight+6+root.guidanceContentInset
        x:(root.guidanceLeft+root.guidanceRight-width)/2
        y:root.guidanceTop
        radius:10;topLeftRadius:0;topRightRadius:0
        color:root.uiSurface;border.color:root.uiOutline
        // Hide the top border so the U-shaped tab joins the edge/bar.
        Rectangle {anchors.top:parent.top;anchors.left:parent.left;anchors.right:parent.right;height:1;color:parent.color}
        RowLayout {
            id:statusBody
            objectName:"interactionStatusRow"
            anchors.left:parent.left;anchors.right:parent.right;anchors.top:parent.top
            anchors.leftMargin:6;anchors.rightMargin:6;anchors.topMargin:3+root.guidanceContentInset
            spacing:4
            Label {
                id:statusText
                objectName:"interactionStatusText"
                Layout.fillWidth:true;Layout.minimumWidth:0
                Layout.alignment:Qt.AlignVCenter
                elide:Text.ElideRight;maximumLineCount:1;font.pixelSize:11
                text:canvas.interaction.pending&&canvas.interaction.hint
                    ?canvas.interaction.hint
                    :(root.activeToolDescriptor.label||"Tool")+" · WIP"
                      +(canvas.tool==="phenix.ink.pencil"?" · "+canvas.graphitePath:"")
                color:root.uiOnSurfaceVariant
                ToolTip.visible:statusHover.hovered&&truncated
                ToolTip.text:text
                HoverHandler{id:statusHover}
            }
            ToolButton {
                objectName:"interactionStatusBack"
                text:"Back";visible:!!canvas.interaction.pending&&!!canvas.interaction.back
                font.pixelSize:11;padding:3;implicitHeight:28
                Layout.alignment:Qt.AlignVCenter
                onClicked:canvas.action(canvas.tool,canvas.interaction.back)
            }
            ToolButton {
                objectName:"interactionStatusConfirm"
                text:"Confirm";visible:!!canvas.interaction.pending&&!!canvas.interaction.confirm
                font.pixelSize:11;padding:3;implicitHeight:28
                Layout.alignment:Qt.AlignVCenter
                onClicked:canvas.action(canvas.tool,canvas.interaction.confirm)
            }
            ToolButton {
                objectName:"interactionStatusCancel"
                text:"Cancel";visible:!!canvas.interaction.pending&&!!canvas.interaction.cancel
                font.pixelSize:11;padding:3;implicitHeight:28
                Layout.alignment:Qt.AlignVCenter
                onClicked:canvas.action(canvas.tool,canvas.interaction.cancel)
            }
        }
    }
    Label {
        objectName:"canvasErrorStatus"
        width:Math.max(1,Math.min(implicitWidth,root.guidanceRight-root.guidanceLeft-16))
        x:(root.guidanceLeft+root.guidanceRight-width)/2
        y:root.guidanceTop+(interactionStrip.visible?interactionStrip.height+8:0)
        visible:canvas.error.length>0; text:canvas.error; color:"#a32020";z:6
        wrapMode:Text.WordWrap;horizontalAlignment:Text.AlignHCenter
        padding:8;topPadding:8+(interactionStrip.visible?0:root.guidanceContentInset)
        background:Rectangle{radius:8;topLeftRadius:interactionStrip.visible?8:0;topRightRadius:interactionStrip.visible?8:0;color:"#fff1f0"}
    }
    Popup {
        id:fileMenu
        x:root.popupX(root.anchorRect(dock),width,height,root.sideDock)
        y:root.popupY(root.anchorRect(dock),width,height,root.sideDock)
        width:240;modal:false;closePolicy:Popup.CloseOnEscape|Popup.CloseOnPressOutside
        ColumnLayout {
            Button{text:"Open notebook";Layout.fillWidth:true;onClicked:{fileMenu.close();openDialog.open()}}
            Button{text:"Save notebook";Layout.fillWidth:true;onClicked:{fileMenu.close();canvas.save()}}
            Repeater {
                model:canvas.tools.filter(t=>t.file_input && t.file_input.length)
                delegate:Button {
                    required property var modelData
                    text:modelData.label
                    Layout.fillWidth:true
                    onClicked:{fileMenu.close();root.openTool(modelData,null)}
                }
            }
            Button{text:"Undo";visible:root.width<400;Layout.fillWidth:true;onClicked:{fileMenu.close();canvas.undo()}}
            Button{text:"Redo";visible:root.width<400;Layout.fillWidth:true;onClicked:{fileMenu.close();canvas.redo()}}
            Button{text:root.dockX>0.5?"Dock on left":"Dock on right";Layout.fillWidth:true;onClicked:{fileMenu.close();root.changeDockSide()}}
            Button{text:"Input bindings";Layout.fillWidth:true;onClicked:{fileMenu.close();inputSettings.draft=JSON.parse(JSON.stringify(canvas.bindings));inputSettings.open()}}
            CheckBox {
                text:"Finger drawing";checked:canvas.fingerDraw
                Accessible.name:"Finger drawing";Accessible.role:Accessible.CheckBox;Accessible.checked:checked
                onToggled:canvas.fingerDraw=checked
            }
            CheckBox {
                text:"Allow canvas rotation";checked:canvas.rotationEnabled
                onToggled:canvas.rotationEnabled=checked
            }
            Button {
                text:"Reset canvas rotation";Layout.fillWidth:true
                enabled:Math.abs(canvas.viewRotation)>0.000001
                onClicked:{fileMenu.close();canvas.resetViewRotation();canvas.forceActiveFocus()}
            }
            Label {
                Layout.fillWidth:true
                text:canvas.rendererVersion+"\n"+(canvas.gpuTexturesActive?"Accelerated backend":"Software backend")
                font.pixelSize:12;wrapMode:Text.WordWrap
                color:root.uiOnSurfaceVariant
            }
        }
    }
    Popup {
        id:toolLibrary
        objectName: "toolLibraryPopup"
        property string query:""
        readonly property var results:root.shownTools(query)
        width:Math.min(root.width-24,420);height:Math.min(root.safeHeight,520)
        padding:12
        x:root.popupX(root.anchorRect(dock),width,height,root.sideDock)
        y:root.popupY(root.anchorRect(dock),width,height,root.sideDock)
        modal:false;closePolicy:Popup.CloseOnEscape|Popup.CloseOnPressOutside
        background:Rectangle{radius:root.panelRadius;color:root.uiSurface;border.color:root.uiOutline}
        contentItem:ColumnLayout {
            RowLayout {
                Layout.fillWidth:true
                Label{text:"Tools";font.pixelSize:20;font.weight:Font.Medium;Layout.fillWidth:true}
                IconButton{glyph:"M 6 6 L 18 18 M 18 6 L 6 18";label:"Close tools";onClicked:toolLibrary.close()}
            }
            RowLayout {
                Layout.fillWidth:true
                TextField {
                    id:toolSearch
                    objectName:"toolSearchField"
                    placeholderText:"Find a tool"
                    Layout.fillWidth:true
                    text:toolLibrary.query
                    onTextEdited:toolLibrary.query=text
                }
                IconButton {
                    objectName:"clearToolSearch"
                    visible:toolLibrary.query.length>0
                    glyph:"M 6 6 L 18 18 M 18 6 L 6 18"
                    label:"Clear search"
                    onClicked:{toolLibrary.query="";toolSearch.text=""}
                }
            }
            ScrollView {
                id:categoryScroll
                objectName:"toolCategoryScroll"
                visible:!toolLibrary.query.trim()
                Layout.fillWidth:true
                Layout.preferredHeight:Math.min(144,categoryFlow.implicitHeight)
                clip:true
                contentWidth:availableWidth
                ScrollBar.horizontal.policy:ScrollBar.AlwaysOff
                ScrollBar.vertical.policy:contentHeight>availableHeight+1?ScrollBar.AlwaysOn:ScrollBar.AlwaysOff
                Flow {
                    id:categoryFlow
                    width:categoryScroll.availableWidth-8
                    spacing:4
                    Repeater {
                        model:root.groups()
                        delegate:Button {
                            id:categoryButton
                            required property var modelData
                            objectName:"tool-category-"+modelData
                            text:modelData
                            highlighted:root.toolGroup===modelData
                            implicitHeight:root.touchTarget
                            implicitWidth:Math.min(categoryFlow.width,Math.max(52,categoryLabel.implicitWidth+22))
                            Accessible.checkable:true
                            Accessible.checked:highlighted
                            contentItem:Label {
                                id:categoryLabel
                                text:categoryButton.text
                                color:root.uiOnSurface
                                horizontalAlignment:Text.AlignHCenter
                                verticalAlignment:Text.AlignVCenter
                                wrapMode:Text.WordWrap
                            }
                            background:Rectangle {
                                radius:10
                                color:categoryButton.highlighted?root.uiSelected:root.uiContainer
                                border.width:categoryButton.activeFocus?2:0
                                border.color:root.uiFocus
                                Rectangle {
                                    anchors.fill:parent;radius:parent.radius
                                    color:root.uiOnSurface
                                    opacity:categoryButton.down?0.12:categoryButton.hovered?0.08:0
                                }
                            }
                            onClicked:{root.toolGroup=modelData;toolLibrary.query="";toolSearch.text=""}
                        }
                    }
                }
            }
            Label {
                visible:toolLibrary.query.trim().length>0
                text:toolLibrary.results.length+" matching tools"
                color:root.uiOnSurfaceVariant
                font.pixelSize:12
            }
            Label {
                objectName:"emptyToolSearch"
                visible:toolLibrary.results.length===0
                Layout.fillWidth:true
                Layout.fillHeight:true
                horizontalAlignment:Text.AlignHCenter
                verticalAlignment:Text.AlignVCenter
                wrapMode:Text.WordWrap
                color:root.uiOnSurfaceVariant
                text:"No matching tools. Try another name."
            }
            Flickable {
                id:libraryScroll
                objectName:"toolLibraryFlickable"
                visible:toolLibrary.results.length>0
                Layout.fillWidth:true;Layout.fillHeight:true;clip:true
                readonly property real availableWidth:Math.max(1,width-14)
                contentWidth:availableWidth
                contentHeight:libraryGrid.implicitHeight
                flickableDirection:Flickable.VerticalFlick
                boundsBehavior:Flickable.StopAtBounds
                ScrollBar.vertical:ScrollBar {
                    parent:libraryScroll
                    x:libraryScroll.width-width
                    y:0
                    height:libraryScroll.height
                    width:10
                    policy:libraryScroll.contentHeight>libraryScroll.height?ScrollBar.AlwaysOn:ScrollBar.AlwaysOff
                }
                GridLayout {
                    id:libraryGrid
                    width:libraryScroll.availableWidth
                    columns:Math.max(2,Math.floor(width/118))
                    columnSpacing:6;rowSpacing:6
                    Repeater {
                        model:toolLibrary.results
                        delegate:Rectangle {
                            id:toolTile
                            required property var modelData
                            Layout.fillWidth:true;Layout.preferredWidth:100;Layout.preferredHeight:128
                            radius:12
                            property bool selected:canvas.tool===modelData.id
                            color:selected?root.uiSelected:root.uiContainer
                            border.color:selected?root.uiFocus:root.uiOutline
                            ToolButton {
                                id:tileAction
                                objectName:"library-tool-"+toolTile.modelData.id
                                anchors.left:parent.left;anchors.right:parent.right
                                anchors.bottom:parent.bottom;anchors.top:tilePin.bottom
                                padding:4
                                Accessible.name:toolTile.modelData.label
                                Accessible.checkable:true
                                Accessible.checked:toolTile.selected
                                contentItem:Item {
                                    Column {
                                        width:parent.width
                                        anchors.verticalCenter:parent.verticalCenter
                                        spacing:4
                                        ToolGlyph {
                                            anchors.horizontalCenter:parent.horizontalCenter
                                            svg:toolTile.modelData.icon||""
                                            ink:toolTile.selected?root.uiPrimary:root.uiOnSurface
                                        }
                                        Label {width:parent.width;horizontalAlignment:Text.AlignHCenter;wrapMode:Text.WordWrap;maximumLineCount:2;elide:Text.ElideRight;text:toolTile.modelData.label;font.pixelSize:13;font.weight:toolTile.selected?Font.Medium:Font.Normal;color:root.uiOnSurface}
                                    }
                                }
                                background:Rectangle {
                                    radius:10;color:root.uiOnSurface
                                    opacity:tileAction.down?0.12:tileAction.activeFocus?0.10:tileAction.hovered?0.08:0
                                }
                                onClicked:{toolLibrary.close();root.openTool(toolTile.modelData)}
                            }
                            Label {
                                objectName:"library-readiness-"+toolTile.modelData.id
                                anchors.left:parent.left;anchors.leftMargin:6;anchors.top:parent.top;anchors.topMargin:8
                                text:toolTile.modelData.readiness==="approved"?"Viable":"WIP"
                                color:root.uiOnSurfaceVariant;font.pixelSize:11
                                Accessible.name:toolTile.modelData.readiness==="approved"?"User approved":"Work in progress"
                            }
                            IconButton {
                                anchors.top:parent.top;anchors.right:parent.right
                                width:root.touchTarget;height:root.touchTarget
                                id:tilePin
                                objectName:"library-pin-"+toolTile.modelData.id
                                property bool pinned:root.pins.includes(toolTile.modelData.id)
                                label:(pinned?"Unpin ":"Pin ")+toolTile.modelData.label
                                checked:pinned
                                glyph:pinned?"M 8 4 L 16 4 L 15 10 L 19 14 L 5 14 L 9 10 Z M 12 14 L 12 21":"M 12 5 L 12 19 M 5 12 L 19 12"
                                onClicked:root.togglePin(toolTile.modelData.id)
                            }
                        }
                    }
                }
            }
        }
    }
    // A single wheel layout consumes the same plugin parameter descriptors
    // and shared palette as the rest of the UI. Angular sectors are stable
    // throughout an invocation; radial movement changes only the latched key.
    Popup {
        id:radialWheel
        objectName:"radialQuickSettings"
        parent:root.contentItem
        width:Math.max(1,Math.min(360,root.width-16,root.safeHeight-16))
        height:width
        padding:0
        modal:true;dim:false;focus:true;z:45
        closePolicy:Popup.CloseOnEscape|Popup.CloseOnPressOutside
        background:Item{}
        property string toolId:""
        property var panel:({})
        property var sectors:[]
        property var swatches:[]
        property var colorParameter:null
        property var groups:[]
        property var selectedGroup:null
        property int page:0 // 0 quick settings, 1 tool groups, 2 group members
        readonly property var pageItems:page===1?groups:page===2&&selectedGroup?selectedGroup.members:[]
        readonly property var toolDescriptor:canvas.tools.find(t=>t.id===toolId)||({})
        property int pendingNavigation:-3 // -3 none, -2 back, -1 open groups
        property int activeSector:-1
        // Center-origin outward flicks are available on navigation pages.
        property bool flickArmed:false
        property int flickTarget:-3
        property real paletteStart:0
        property real outerRadius:162
        property real innerRadius:48
        property real center:180
        // One layout for the navigation glyph and its painted label.
        // Coordinates are in the canonical 360-unit wheel.
        function sectorTextBox(a,b,halfHeight){
            const t=((a+b)/2-90)*Math.PI/180,ux=Math.cos(t),uy=Math.sin(t)
            const cosHalf=Math.cos(Math.min(89,(b-a)/2-2)*Math.PI/180)
            function fits(x,y,w){
                // The nearest point of the rectangle must clear
                // the hub; its four corners must clear the rim
                // and both straight sector boundaries.
                if(Math.hypot(Math.max(0,Math.abs(x)-w),Math.max(0,Math.abs(y)-halfHeight))<innerRadius+3)return false
                for(const dx of [-w,w])for(const dy of [-halfHeight,halfHeight]){
                    const px=x+dx,py=y+dy,r=Math.hypot(px,py)
                    if(r>outerRadius-3||px*ux+py*uy<r*cosHalf)return false
                }
                return true
            }
            let bestWidth=0,bestRadius=0
            for(let r=innerRadius+halfHeight;r<=outerRadius-halfHeight;r+=3){
                let lo=0,hi=70
                if(!fits(ux*r,uy*r,0))continue
                for(let j=0;j<8;j++){
                    const m=(lo+hi)/2
                    if(fits(ux*r,uy*r,m))lo=m
                    else hi=m
                }
                if(lo>bestWidth){bestWidth=lo;bestRadius=r}
            }
            return {x:center+ux*bestRadius,y:center+uy*bestRadius,halfWidth:bestWidth}
        }
        function navigationTextBox(index){
            const step=360/pageItems.length
            return sectorTextBox(index*step,(index+1)*step,29)
        }
        function openFor(tool,position){
            const menu=canvas.menu(tool)
            if(tool!==canvas.tool||!menu.radial)return false
            toolId=tool;panel=menu.panel||({values:{}})
            groups=menu.radial.groups||[]
            selectedGroup=null;page=0;pendingNavigation=-3
            sectors=menu.radial.sectors||[]
            paletteStart=menu.radial.palette_start
            colorParameter=menu.radial.palette||null
            swatches=colorParameter?root.paletteEntries(colorParameter).slice(0,10):[]
            if(!sectors.length&&!colorParameter&&!groups.length)return false
            activeSector=-1
            const at=root.contentItem.mapFromItem(null,position.x,position.y)
            x=Math.max(8,Math.min(root.width-width-8,at.x-width/2))
            y=Math.max(root.safeMargin,Math.min(root.height-root.safeBottomMargin-height,at.y-height/2))
            open()
            wheelPaint.requestPaint()
            return true
        }
        function fraction(parameter){
            if(parameter.kind.type==="choice"){
                const index=root.choiceIndex(parameter,panel.values[parameter.key])
                return (Math.max(0,index)+1)/parameter.kind.choices.length
            }
            const lo=parameter.kind.min,hi=parameter.kind.max
            const v=Number(panel.values[parameter.key])
            const n=parameter.logarithmic&&lo>0?Math.log(Math.max(lo,v)/lo)/Math.log(hi/lo):(v-lo)/(hi-lo)
            return Math.max(0,Math.min(1,n))
        }
        function chooseNumber(index,radius){
            if(index<0||index>=sectors.length)return
            const p=sectors[index].parameter,lo=p.kind.min,hi=p.kind.max
            const f=Math.max(0,Math.min(1,(radius-innerRadius)/(outerRadius-innerRadius)))
            let value
            if(p.kind.type==="choice"){
                const choices=p.kind.choices
                value=choices[Math.min(choices.length-1,Math.floor(f*choices.length))][1]
            }else{
                value=p.logarithmic&&lo>0?lo*Math.pow(hi/lo,f):lo+(hi-lo)*f
                if(p.integer)value=Math.round(value)
            }
            if(JSON.stringify(value)===JSON.stringify(panel.values[p.key]))return
            const values=Object.assign({},panel.values)
            values[p.key]=value
            panel=Object.assign({},panel,{values:values})
            root.queueParameter(toolId,p.key,value)
            wheelPaint.requestPaint()
        }
        function positionAt(px,py){
            const x=px*360/width-center,y=py*360/height-center
            return {r:Math.hypot(x,y),angle:(Math.atan2(y,x)*180/Math.PI+450)%360}
        }
        function navigationAt(pos){
            if(pos.r>outerRadius+7)return -3
            if(page!==0){
                if(pos.r<innerRadius)return -2
                if(!pageItems.length)return -3
                return Math.min(pageItems.length-1,Math.floor(pos.angle/360*pageItems.length))
            }
            if(groups.length&&pos.r<innerRadius)return -1
            return -3
        }
        function startAt(px,py){
            const pos=positionAt(px,py)
            pendingNavigation=navigationAt(pos)
            flickArmed=false;flickTarget=-3
            // Commit only on release. Center-out flicks choose one sector
            // on the current navigation page; ring-origin taps stay latched.
            if(pendingNavigation!==-3){wheelPaint.requestPaint();return}
            if(pos.r<innerRadius||pos.r>outerRadius+7){close();return}
            if(page!==0)return
            const indexOfSector=sectors.findIndex(s=>pos.angle>=s.start&&pos.angle<s.end)
            if(indexOfSector>=0){
                activeSector=indexOfSector
                chooseNumber(activeSector,pos.r)
            }else if(colorParameter&&pos.angle>=paletteStart){
                const index=Math.min(swatches.length,Math.floor((pos.angle-paletteStart)/(360-paletteStart)*(swatches.length+1)))
                if(index<swatches.length){
                    root.applyParameter(toolId,colorParameter.key,swatches[index][1])
                    close()
                }else{
                    const current=panel.values[colorParameter.key]
                    advancedColor.targetTool=toolId
                    advancedColor.targetKey=colorParameter.key
                    advancedColor.anchorBox=root.popupRect(radialWheel)
                    if(current&&current.length===3)root.loadColor(current)
                    close()
                    Qt.callLater(()=>advancedColor.open())
                }
            }
        }
        function updateFlick(pos){
            if(page===0||pendingNavigation!==-2)return
            if(pos.r>=innerRadius+12)flickArmed=true
            if(flickArmed){
                const target=navigationAt(pos)
                flickTarget=pos.r>=innerRadius+12&&target>=0?target:-3
            }
        }
        function dragAt(px,py){
            const pos=positionAt(px,py)
            if(activeSector>=0)chooseNumber(activeSector,pos.r)
            else if(page!==0&&pendingNavigation===-2){
                updateFlick(pos);wheelPaint.requestPaint()
            }
        }
        function finishAt(px,py){
            const pos=positionAt(px,py)
            if(activeSector>=0){chooseNumber(activeSector,pos.r);root.flushParameter(toolId,sectors[activeSector].parameter.key)}
            updateFlick(pos)
            const pending=flickArmed?flickTarget:pendingNavigation
            pendingNavigation=-3;activeSector=-1;flickArmed=false;flickTarget=-3
            if(pending!==-3&&navigationAt(pos)===pending){
                if(pending===-2){
                    page=Math.max(0,page-1)
                    if(page!==2)selectedGroup=null
                }else if(pending===-1){
                    page=1
                }else if(page===1&&groups[pending]){
                    selectedGroup=groups[pending]
                    page=2
                }else if(page===2&&pageItems[pending]){
                    const id=pageItems[pending].id
                    close()
                    Qt.callLater(()=>canvas.activate(id))
                }
            }
            wheelPaint.requestPaint()
        }
        function cancelAt(){if(activeSector>=0)root.flushParameter(toolId,sectors[activeSector].parameter.key);pendingNavigation=-3;activeSector=-1;flickArmed=false;flickTarget=-3;wheelPaint.requestPaint()}
        onClosed:{if(activeSector>=0)root.flushParameter(toolId,sectors[activeSector].parameter.key);pendingNavigation=-3;page=0;selectedGroup=null;activeSector=-1;flickArmed=false;flickTarget=-3;canvas.forceActiveFocus()}
        contentItem:Item{
            Canvas {
                id:wheelPaint
                anchors.fill:parent
                renderTarget:Canvas.Image
                antialiasing:true
                onWidthChanged:requestPaint()
                onHeightChanged:requestPaint()
                onPaint:{
                    const ctx=getContext("2d");ctx.reset()
                    ctx.scale(width/360,height/360)
                    const c=180,inner=radialWheel.innerRadius,outer=radialWheel.outerRadius
                    const radians=a=>(a-90)*Math.PI/180
                    function wedge(a,b,r1,r2,fill,stroke){
                        if(r2<=r1||b<=a)return
                        ctx.beginPath()
                        ctx.arc(c,c,r2,radians(a),radians(b),false)
                        ctx.arc(c,c,r1,radians(b),radians(a),true)
                        ctx.closePath();ctx.fillStyle=fill;ctx.fill()
                        if(stroke){ctx.strokeStyle=stroke;ctx.lineWidth=1.5;ctx.stroke()}
                    }
                    function label(a,r,text,size,color){
                        const t=radians(a)
                        ctx.font=size+"px sans-serif";ctx.textAlign="center";ctx.textBaseline="middle"
                        ctx.fillStyle=color;ctx.fillText(String(text),c+Math.cos(t)*r,c+Math.sin(t)*r)
                    }
                    // Keep text upright, but fit its entire rectangular block
                    // inside the annular sector. Radial offsets alone make
                    // labels and values collide in horizontal wedges.
                    function sectorLabel(a,b,title,value,withIcon){
                        const hasValue=value!==undefined
                        const box=radialWheel.sectorTextBox(a,b,withIcon?29:hasValue?18:12)
                        if(box.halfWidth<3)return
                        const x=box.x,y=box.y,maxWidth=2*box.halfWidth-2
                        ctx.textAlign="center";ctx.textBaseline="middle";ctx.fillStyle="white"
                        function elide(s){
                            if(ctx.measureText(s).width<=maxWidth)return s
                            while(s.length&&ctx.measureText(s+"…").width>maxWidth)s=s.slice(0,-1)
                            return ctx.measureText(s+"…").width<=maxWidth?s+"…":""
                        }
                        ctx.font="10px sans-serif"
                        title=String(title)
                        let lines=[title]
                        if(ctx.measureText(title).width>maxWidth){
                            const words=title.split(" ")
                            let score=Infinity
                            for(let j=1;j<words.length;j++){
                                const first=words.slice(0,j).join(" "),second=words.slice(j).join(" ")
                                const width=Math.max(ctx.measureText(first).width,ctx.measureText(second).width)
                                if(width<score){score=width;lines=[first,second]}
                            }
                        }
                        const startY=withIcon?y+7:y-(lines.length-1)*6-(hasValue?6:0)
                        for(let j=0;j<lines.length;j++)ctx.fillText(elide(lines[j]),x,startY+j*12)
                        if(hasValue){
                            ctx.font="11px sans-serif"
                            ctx.fillText(elide(String(value)),x,y+(lines.length===2?12:7))
                        }
                    }
                    ctx.beginPath();ctx.arc(c,c,169,0,2*Math.PI);ctx.fillStyle="#222831";ctx.fill()
                    ctx.strokeStyle="#525c68";ctx.stroke()
                    const sectors=radialWheel.sectors
                    const swatches=radialWheel.swatches
                    const accent=root.uiFocus
                    const items=radialWheel.pageItems
                    if(radialWheel.page!==0&&items.length){
                        const step=360/items.length
                        for(let i=0;i<items.length;i++){
                            const member=items[i]
                            const selected=radialWheel.page===1?member.members.some(t=>t.id===radialWheel.toolId):member.id===radialWheel.toolId
                            wedge(i*step+1,(i+1)*step-1,inner,outer,selected||radialWheel.pendingNavigation===i||radialWheel.flickTarget===i?accent:"#37414d",selected?"white":null)
                            sectorLabel(i*step,(i+1)*step,member.label,undefined,true)
                        }
                        ctx.beginPath();ctx.arc(c,c,inner-4,0,2*Math.PI);ctx.fillStyle="#faf9f4";ctx.fill()
                        label(0,0,"Back",13,"#303842")
                        return
                    }
                    for(let i=0;i<sectors.length;i++){
                        const sector=sectors[i],p=sector.parameter,a=sector.start,b=sector.end
                        wedge(a+1,b-1,inner,outer,"#37414d")
                        wedge(a+1,b-1,inner,inner+(outer-inner)*radialWheel.fraction(p),accent)
                        if(radialWheel.activeSector===i){
                            ctx.beginPath();ctx.arc(c,c,outer-1,radians(a+1),radians(b-1));ctx.strokeStyle="white";ctx.lineWidth=2;ctx.stroke()
                        }
                        if(p.kind.type==="choice"){
                            for(let j=1;j<p.kind.choices.length;j++){
                                const r=inner+(outer-inner)*j/p.kind.choices.length
                                ctx.beginPath();ctx.arc(c,c,r,radians(a+1),radians(b-1));ctx.strokeStyle="#222831";ctx.lineWidth=1;ctx.stroke()
                            }
                        }
                        sectorLabel(a,b,p.label,root.parameterLabel(p,radialWheel.panel.values[p.key]))
                    }
                    if(radialWheel.colorParameter){
                        const start=radialWheel.paletteStart
                        const step=(360-start)/(swatches.length+1)
                        const current=root.hex(radialWheel.panel.values[radialWheel.colorParameter.key])
                        for(let i=0;i<swatches.length;i++){
                            const color=root.hex(swatches[i][1])
                            wedge(start+i*step+1,start+(i+1)*step-1,inner,outer,color,current===color?"white":"#222831")
                        }
                        const a=start+swatches.length*step
                        for(let i=0;i<24;i++)wedge(a+1+(step-2)*i/24,a+1+(step-2)*(i+1)/24,inner,outer,Qt.hsva(i/24,.75,.9,1).toString())
                        sectorLabel(a,a+step,"Custom")
                    }
                    ctx.beginPath();ctx.arc(c,c,inner-4,0,2*Math.PI);ctx.fillStyle="#faf9f4";ctx.fill()
                    ctx.strokeStyle=radialWheel.pendingNavigation===-1?accent:"#718094";ctx.lineWidth=2;ctx.stroke()
                    if(radialWheel.groups.length)label(90,35,"⌄",14,"#303842")
                }
            }
            PreviewTrack {
                id:radialPreview
                anchors.centerIn:parent
                width:parent.width*76/360;height:parent.height*40/360
                sample:true;sampleHeight:Math.round(height)
                toolId:radialWheel.toolId;values:radialWheel.panel.values||({})
                visible:radialWheel.page===0
                previewEnabled:radialWheel.visible&&visible
            }
            ToolGlyph{
                anchors.centerIn:parent
                visible:radialWheel.page===0&&!radialPreview.renderedPreview
                svg:radialWheel.toolDescriptor.icon||""
                ink:"#303842"
                width:28;height:28
            }
            Repeater {
                model:radialWheel.pageItems
                delegate:ToolGlyph{
                    required property var modelData
                    required property int index
                    readonly property var labelBox:radialWheel.navigationTextBox(index)
                    visible:labelBox.halfWidth>=12
                    width:parent.width*24/360;height:width
                    x:labelBox.x*parent.width/360-width/2
                    y:(labelBox.y-13)*parent.height/360-height/2
                    svg:modelData.icon||""
                    ink:"white"
                }
            }
            MouseArea {
                objectName:"radialSectorInput"
                anchors.fill:parent
                preventStealing:true
                onPressed:mouse=>radialWheel.startAt(mouse.x,mouse.y)
                onPositionChanged:mouse=>{if(pressed)radialWheel.dragAt(mouse.x,mouse.y)}
                onReleased:mouse=>radialWheel.finishAt(mouse.x,mouse.y)
                onCanceled:radialWheel.cancelAt()
            }
        }
    }
    Dialog {
        id: quickPopup
        objectName: "quickSettingsPopup"
        parent:root.contentItem
        property var parameter: ({})
        property string toolId:""
        property var menuData:({})
        property rect anchorBox:Qt.rect(0,0,0,0)
        property bool fromSettings:false
        property real originX:0
        property var current: menuData.panel && parameter.key ? menuData.panel.values[parameter.key] : null
        property var kind: parameter.kind || ({})
        function choose(v) { if(root.applyParameter(toolId,parameter.key,v))close() }
        function formatNumber(v) {
            return Number.isFinite(Number(v)) ? String(Number((Number(v)*(parameter.percentage?100:1)).toPrecision(5))) : ""
        }
        modal:false;focus:true;z:35
        closePolicy:advancedColor.visible||paletteManager.visible?Popup.NoAutoClose:Popup.CloseOnEscape|Popup.CloseOnPressOutside
        x:(fromSettings||root.sideDock)?root.popupX(anchorBox,width,height,true):Math.max(8,Math.min(root.width-width-8,originX))
        y:root.popupY(anchorBox,width,height,fromSettings||root.sideDock)
        width: Math.min(root.width-24,360)
        title: parameter.label || "Quick setting"
        standardButtons: Dialog.Close
        // Unsubmitted numeric text is a draft; slider changes apply live.
        onOpened: if(kind.type==="number"){
            quickValue.text=formatNumber(current)
            quickSlider.value=quickSlider.fromValue(Number(current)||0)
        }
        // Numeric sliders apply immediately; typed text still requires validation.
        onClosed: {advancedColor.close();paletteManager.close();if(fromSettings && settings.opened && !settings.dockMode)settings.contentItem.forceActiveFocus();else canvas.forceActiveFocus();fromSettings=false}
        background:Rectangle{radius:root.panelRadius;color:root.uiSurface;border.color:root.uiOutline}
        contentItem:ScrollView {
            implicitHeight:Math.min(quickPopupBody.implicitHeight,Math.max(100,root.safeHeight-110))
            contentWidth:availableWidth
            ScrollBar.horizontal.policy:ScrollBar.AlwaysOff
            clip:true
            ColumnLayout {
            id:quickPopupBody
            width:quickPopup.availableWidth
            PreviewTrack {
                objectName:"popup-live-stroke"
                Layout.fillWidth:true;Layout.preferredHeight:rendered.length>0?64:0
                sample:true;toolId:quickPopup.toolId
                values:quickPopup.menuData.panel?quickPopup.menuData.panel.values:({})
                previewEnabled:quickPopup.opened
            }
            RowLayout {
                visible:quickPopup.kind.type==="color"
                Layout.fillWidth:true
                ComboBox {
                    id:paletteSelector
                    objectName:"paletteSelector"
                    Layout.fillWidth:true
                    model:["Tool presets"].concat(root.namedPalettes.map(p=>p.name))
                    currentIndex:Math.max(0,root.namedPalettes.findIndex(p=>p.name===root.activePaletteName)+1)
                    Accessible.name:"Active palette"
                    onActivated:root.savePalettes(root.namedPalettes,currentIndex===0?"":root.namedPalettes[currentIndex-1].name)
                }
                IconButton {
                    objectName:"managePalettesButton"
                    label:"Manage palettes"
                    glyph:"M 3 6 L 21 6 M 3 12 L 21 12 M 3 18 L 21 18 M 8 3 L 8 9 M 16 9 L 16 15 M 10 15 L 10 21"
                    onClicked:{paletteManager.anchorBox=root.popupRect(quickPopup);paletteManager.open()}
                }
            }
            Flow {
                id:presetFlow
                Layout.fillWidth: true
                spacing: 4
                readonly property int choiceColumns:Math.max(1,Math.min(3,(quickPopup.kind.choices||[]).length,Math.floor((width+spacing)/100)))
                Repeater {
                    model: quickPopup.kind.type==="color"?root.paletteEntries(quickPopup.parameter):(quickPopup.kind.choices || [])
                    delegate: Button {
                        id:presetButton
                        required property var modelData
                        required property int index
                        objectName:"preset-"+quickPopup.parameter.key+"-"+index
                        property var optionValue: quickPopup.kind.type==="number" ? modelData : modelData[1]
                        text: quickPopup.kind.type==="color" ? "" : quickPopup.kind.type==="number" ? (quickPopup.parameter.percentage ? Math.round(modelData*100)+"%" : String(modelData)) : modelData[0]
                        Accessible.name:quickPopup.kind.type==="color"?modelData[0]:text
                        width:quickPopup.kind.type==="color"?root.touchTarget:quickPopup.kind.type==="number"?58:Math.max(48,Math.floor((presetFlow.width-(presetFlow.choiceColumns-1)*presetFlow.spacing)/presetFlow.choiceColumns))
                        height:quickPopup.kind.type==="choice"?Math.max(48,presetLabel.implicitHeight+(quickPopup.kind.icons?40:16)):48
                        implicitWidth:width;implicitHeight:height
                        topInset:0;bottomInset:0;leftInset:0;rightInset:0
                        topPadding:0;bottomPadding:0;leftPadding:0;rightPadding:0
                        readonly property bool labelFits:!presetLabel.truncated && presetLabel.paintedWidth<=presetLabel.width+1 && presetLabel.paintedHeight<=height
                        contentItem:Item {
                            Column {
                                visible:quickPopup.kind.type!=="color"
                                width:Math.max(1,presetButton.width-12)
                                anchors.centerIn:parent;spacing:4
                                Rectangle {
                                    anchors.horizontalCenter:parent.horizontalCenter
                                    visible:quickPopup.kind.type==="number" && (quickPopup.parameter.key==="width" || quickPopup.parameter.key==="opacity")
                                    width:32;height:quickPopup.parameter.key==="width"?Math.max(1,Math.min(12,Number(presetButton.optionValue))):6
                                    radius:height/2
                                    color:root.rgb(quickPopup.menuData.panel ? quickPopup.menuData.panel.values.color : null)
                                    opacity:quickPopup.parameter.key==="opacity"?Number(presetButton.optionValue):1
                                }
                                ChoiceGlyph {
                                    visible:!!quickPopup.kind.icons
                                    anchors.horizontalCenter:parent.horizontalCenter
                                    presentation:quickPopup.kind.icons?quickPopup.kind.icons[presetButton.index]:null
                                }
                                Text {
                                    id:presetLabel
                                    width:parent.width
                                    horizontalAlignment:Text.AlignHCenter
                                    wrapMode:Text.WordWrap
                                    text:presetButton.text;color:root.uiOnSurface;font.pixelSize:12
                                }
                            }
                            ToolGlyph {
                                visible:quickPopup.kind.type==="color" && presetButton.highlighted
                                anchors.centerIn:parent
                                svg:"M 6 12 L 10 16 L 18 8"
                                ink:visible&&(Number(presetButton.optionValue[0])+Number(presetButton.optionValue[1])+Number(presetButton.optionValue[2])>480)?"#182433":"white"
                            }
                        }
                        background: Rectangle {radius:quickPopup.kind.type==="color"?22:8;color:quickPopup.kind.type==="color"?root.rgb(presetButton.optionValue):(presetButton.highlighted?root.uiSelected:"#eeeeee");border.width:presetButton.highlighted?3:1;border.color:presetButton.highlighted?root.uiPrimary:"#c9ced4"}
                        highlighted: JSON.stringify(optionValue)===JSON.stringify(quickPopup.current)
                        onClicked: quickPopup.choose(optionValue)
                    }
                }
            }
            Label {visible:quickPopup.kind.type==="color" && root.recentColors.length>0;text:"Recent colors";font.pixelSize:12;color:root.uiOnSurfaceVariant}
            Flow {
                visible:quickPopup.kind.type==="color" && root.recentColors.length>0
                Layout.fillWidth:true;spacing:4
                Repeater {
                    model:root.recentColors
                    delegate:Button {
                        id:recentSwatch
                        required property var modelData
                        implicitWidth:root.touchTarget;implicitHeight:root.touchTarget;padding:0
                        Accessible.name:root.hex(modelData)
                        background:Rectangle{radius:22;color:root.rgb(recentSwatch.modelData);border.color:"#aeb8c4"}
                        onClicked:quickPopup.choose(modelData)
                    }
                }
            }
            Button {
                id:customColorButton
                objectName:"customColorButton"
                visible:quickPopup.kind.type==="color"
                Layout.fillWidth:true
                text:"Custom color…"
                onClicked:{
                    advancedColor.anchorBox=root.popupRect(quickPopup)
                    advancedColor.targetTool=quickPopup.toolId
                    advancedColor.targetKey=quickPopup.parameter.key
                    if(quickPopup.current && quickPopup.current.length===3){
                        root.loadColor(quickPopup.current)
                        advancedColor.open()
                    }
                }
            }
            Slider {
                id: quickSlider
                visible: quickPopup.kind.type==="number"
                Layout.fillWidth:true;Layout.preferredHeight:48
                leftPadding:8;rightPadding:8
                background:SemanticTrack {
                    objectName:"popup-preview-"+quickPopup.parameter.key
                    x:quickSlider.leftPadding+5;y:(quickSlider.height-height)/2
                    width:quickSlider.availableWidth-10;height:36
                    descriptor:quickPopup.parameter
                    fraction:quickSlider.position
                }
                handle:Rectangle {
                    x:quickSlider.leftPadding+quickSlider.visualPosition*(quickSlider.availableWidth-width)
                    y:(quickSlider.height-height)/2
                    width:10;height:40;radius:3;color:"transparent"
                    border.color:root.uiPrimary;border.width:2
                    Rectangle{anchors.fill:parent;anchors.margins:2;radius:1;border.color:"white";color:"transparent"}
                }
                from: 0
                to: 1
                Accessible.name:quickPopup.parameter.label || "Value"
                function toValue(t) {
                    let lo=quickPopup.kind.min ?? 0, hi=quickPopup.kind.max ?? 1
                    let v=quickPopup.parameter.logarithmic && lo>0 ? lo*Math.pow(hi/lo,t) : lo+(hi-lo)*t
                    return quickPopup.parameter.integer ? Math.round(v) : v
                }
                function fromValue(v) {
                    let lo=quickPopup.kind.min ?? 0, hi=quickPopup.kind.max ?? 1
                    return hi===lo ? 0 : quickPopup.parameter.logarithmic && lo>0 ? Math.log(Math.max(lo,v)/lo)/Math.log(hi/lo) : (v-lo)/(hi-lo)
                }
                value: fromValue(Number(quickPopup.current)||0)
                onMoved: {
                    let next=toValue(value)
                    quickValue.text=quickPopup.formatNumber(next)
                    root.queueParameter(quickPopup.toolId,quickPopup.parameter.key,next)
                }
                onPressedChanged:if(!pressed)root.flushParameter(quickPopup.toolId,quickPopup.parameter.key)
            }
            RowLayout {
                visible: quickPopup.kind.type==="number"
                TextField {
                    id: quickValue
                    objectName:"quickNumericValue"
                    Layout.fillWidth: true
                    property real parsedValue:text.trim().length ? Number(text)/(quickPopup.parameter.percentage?100:1) : NaN
                    text: quickPopup.formatNumber(quickPopup.current)
                    Accessible.name:(quickPopup.parameter.label || "Value")+(quickPopup.parameter.percentage?" (percent)":"")
                    inputMethodHints: Qt.ImhFormattedNumbersOnly
                    onAccepted: if (quickApply.enabled) quickPopup.choose(quickPopup.parameter.integer ? Math.round(parsedValue) : parsedValue)
                }
                Label {visible:!!quickPopup.parameter.percentage;text:"%";color:root.uiOnSurfaceVariant}
                Button {
                    id: quickApply
                    text: "Apply"
                    enabled: Number.isFinite(quickValue.parsedValue) && quickValue.parsedValue>=quickPopup.kind.min && quickValue.parsedValue<=quickPopup.kind.max
                    onClicked: quickPopup.choose(quickPopup.parameter.integer ? Math.round(quickValue.parsedValue) : quickValue.parsedValue)
                }
            }
            }
        }
    }
    Dialog {
        id:paletteManager
        objectName:"paletteManager"
        parent:root.contentItem
        property rect anchorBox:Qt.rect(0,0,0,0)
        readonly property var selected:root.namedPalettes.find(p=>p.name===root.activePaletteName)||null
        property int selectedSwatch:-1
        function editSwatch(value) {
            if(!selected || selectedSwatch<0 || selectedSwatch>=selected.colors.length)return
            let colors=selected.colors.slice()
            colors[selectedSwatch]=value
            root.replacePalette(selected.name,colors)
        }
        function moveSwatch(delta) {
            if(!selected || selectedSwatch<0 || selectedSwatch+delta<0 || selectedSwatch+delta>=selected.colors.length)return
            let colors=selected.colors.slice()
            let moved=colors.splice(selectedSwatch,1)[0]
            colors.splice(selectedSwatch+delta,0,moved)
            selectedSwatch+=delta
            root.replacePalette(selected.name,colors)
        }
        width:Math.min(root.width-24,360)
        x:root.popupX(anchorBox,width,height,true)
        y:root.popupY(anchorBox,width,height,true)
        z:45;modal:true;focus:true
        title:"Manage palettes"
        standardButtons:Dialog.Close
        onOpened:{paletteName.text="";selectedSwatch=-1}
        background:Rectangle{radius:root.panelRadius;color:root.uiSurface;border.color:root.uiOutline}
        contentItem:ScrollView {
            id:paletteManagerScroll
            implicitHeight:Math.min(paletteBody.implicitHeight,Math.max(100,root.safeHeight-110))
            rightPadding:8
            contentWidth:availableWidth
            clip:true
            ScrollBar.horizontal.policy:ScrollBar.AlwaysOff
            ColumnLayout {
                id:paletteBody
                objectName:"paletteManagerBody"
                width:paletteManagerScroll.availableWidth
                spacing:8
                ComboBox {
                    Layout.fillWidth:true
                    model:["Tool presets"].concat(root.namedPalettes.map(p=>p.name))
                    currentIndex:Math.max(0,root.namedPalettes.findIndex(p=>p.name===root.activePaletteName)+1)
                    Accessible.name:"Palette to edit"
                    onActivated:{root.savePalettes(root.namedPalettes,currentIndex===0?"":root.namedPalettes[currentIndex-1].name);paletteManager.selectedSwatch=-1}
                }
                TextField {
                    id:paletteName
                    objectName:"paletteNameField"
                    Layout.fillWidth:true
                    placeholderText:"New palette name"
                    Accessible.name:"Palette name"
                }
                RowLayout {
                    Layout.fillWidth:true
                    Button {
                        objectName:"createPaletteButton"
                        Layout.fillWidth:true;Layout.minimumWidth:0;Layout.preferredWidth:1
                        leftPadding:6;rightPadding:6
                        text:"Create"
                        enabled:root.paletteNameAvailable(paletteName.text)
                        onClicked:if(root.createPalette(paletteName.text,[])){paletteName.clear();paletteManager.selectedSwatch=-1}
                    }
                    Button {
                        objectName:"duplicatePaletteButton"
                        Layout.fillWidth:true;Layout.minimumWidth:0;Layout.preferredWidth:1
                        leftPadding:6;rightPadding:6
                        text:"Duplicate"
                        enabled:root.paletteNameAvailable(paletteName.text)
                        onClicked:if(root.createPalette(paletteName.text,root.paletteEntries(quickPopup.parameter).map(c=>c[1]))){paletteName.clear();paletteManager.selectedSwatch=-1}
                    }
                    Button {
                        objectName:"renamePaletteButton"
                        Layout.fillWidth:true;Layout.minimumWidth:0;Layout.preferredWidth:1
                        leftPadding:6;rightPadding:6
                        text:"Rename"
                        enabled:!!paletteManager.selected && root.paletteNameAvailable(paletteName.text)
                        onClicked:{
                            let name=paletteName.text.trim(),old=paletteManager.selected.name
                            root.savePalettes(root.namedPalettes.map(p=>p.name===old?{name:name,colors:p.colors}:p),name)
                            paletteName.clear()
                        }
                    }
                }
                Label {
                    Layout.fillWidth:true
                    wrapMode:Text.WordWrap
                    visible:!paletteManager.selected
                    text:"Tool presets are contributed by the tool. Duplicate them to edit a custom palette."
                }
                Label {
                    visible:!!paletteManager.selected
                    Layout.fillWidth:true
                    font.bold:true
                    text:"Swatches ("+(paletteManager.selected?paletteManager.selected.colors.length:0)+")"
                }
                Label {
                    visible:!!paletteManager.selected && paletteManager.selected.colors.length===0
                    Layout.fillWidth:true;wrapMode:Text.WordWrap
                    color:root.uiOnSurfaceVariant;text:"No swatches yet. Enter a color below to add one."
                }
                Flow {
                    Layout.fillWidth:true
                    spacing:4
                    Repeater {
                        model:paletteManager.selected?paletteManager.selected.colors:[]
                        delegate:ToolButton {
                            required property var modelData
                            required property int index
                            width:root.touchTarget;height:root.touchTarget
                            Accessible.name:root.hex(modelData)
                            checked:paletteManager.selectedSwatch===index
                            background:Rectangle {
                                radius:8;color:root.rgb(modelData)
                                border.width:paletteManager.selectedSwatch===index?3:1
                                border.color:root.uiOnSurfaceVariant
                            }
                            onClicked:{paletteManager.selectedSwatch=index;swatchHex.text=root.hex(modelData)}
                        }
                    }
                }
                RowLayout {
                    visible:!!paletteManager.selected
                    Layout.fillWidth:true
                    TextField {
                        id:swatchHex
                        Layout.fillWidth:true;Layout.minimumWidth:0
                        placeholderText:"#RRGGBB"
                        Accessible.name:"Swatch color hex"
                        text:root.hex(quickPopup.current)
                        readonly property bool validHex:/^#[0-9a-fA-F]{6}$/.test(text)
                        function rgbValue(){return [parseInt(text.slice(1,3),16),parseInt(text.slice(3,5),16),parseInt(text.slice(5,7),16)]}
                    }
                    Button {
                        text:"Add"
                        objectName:"paletteAddSwatch"
                        Layout.minimumWidth:0;Layout.preferredWidth:62
                        leftPadding:6;rightPadding:6
                        enabled:swatchHex.validHex
                        onClicked:root.replacePalette(paletteManager.selected.name,paletteManager.selected.colors.concat([swatchHex.rgbValue()]))
                    }
                    Button {
                        text:"Edit"
                        objectName:"paletteEditSwatch"
                        Layout.minimumWidth:0;Layout.preferredWidth:62
                        leftPadding:6;rightPadding:6
                        enabled:swatchHex.validHex && paletteManager.selectedSwatch>=0
                        onClicked:paletteManager.editSwatch(swatchHex.rgbValue())
                    }
                }
                RowLayout {
                    visible:!!paletteManager.selected
                    Layout.fillWidth:true
                    Button {text:"←";Layout.minimumWidth:48;Layout.preferredWidth:48;leftPadding:4;rightPadding:4;Accessible.name:"Move swatch earlier";enabled:paletteManager.selectedSwatch>0;onClicked:paletteManager.moveSwatch(-1)}
                    Button {text:"→";Layout.minimumWidth:48;Layout.preferredWidth:48;leftPadding:4;rightPadding:4;Accessible.name:"Move swatch later";enabled:!!paletteManager.selected && paletteManager.selectedSwatch>=0 && paletteManager.selectedSwatch<paletteManager.selected.colors.length-1;onClicked:paletteManager.moveSwatch(1)}
                    Button {
                        objectName:"paletteRemoveSwatch"
                        Layout.fillWidth:true;Layout.minimumWidth:0;leftPadding:6;rightPadding:6
                        text:"Remove swatch"
                        enabled:paletteManager.selectedSwatch>=0
                        onClicked:{
                            let colors=paletteManager.selected.colors.slice()
                            colors.splice(paletteManager.selectedSwatch,1);paletteManager.selectedSwatch=-1
                            root.replacePalette(paletteManager.selected.name,colors)
                        }
                    }
                }
                Button {
                    visible:!!paletteManager.selected
                    Layout.fillWidth:true
                    text:"Delete palette"
                    onClicked:deletePaletteConfirm.open()
                }
            }
        }
        Dialog {
            id:deletePaletteConfirm
            anchors.centerIn:parent
            modal:true
            title:"Delete palette?"
            standardButtons:Dialog.Cancel|Dialog.Ok
            onAccepted:{
                root.savePalettes(root.namedPalettes.filter(p=>p.name!==root.activePaletteName),"")
                paletteManager.selectedSwatch=-1
            }
        }
    }
    Dialog {
        id:advancedColor
        objectName:"advancedColorPopup"
        parent:root.contentItem
        property rect anchorBox:Qt.rect(0,0,0,0)
        property string targetTool:""
        property string targetKey:""
        property real hue:0
        property real saturation:0.5
        property real brightness:0.5
        readonly property color selected:Qt.hsva(hue,saturation,brightness,1)
        width:Math.min(root.width-24,320)
        x:root.popupX(anchorBox,width,height,true)
        y:root.popupY(anchorBox,width,height,true)
        z:40;modal:false;focus:true
        title:"Custom color"
        standardButtons:Dialog.Cancel|Dialog.Ok
        closePolicy:Popup.CloseOnEscape|Popup.CloseOnPressOutside
        onAccepted:{
            if(targetTool&&targetKey)root.applyParameter(targetTool,targetKey,[Math.round(selected.r*255),Math.round(selected.g*255),Math.round(selected.b*255)])
        }
        onClosed:if(quickPopup.opened)quickPopup.contentItem.forceActiveFocus();else canvas.forceActiveFocus()
        background:Rectangle{radius:root.panelRadius;color:root.uiSurface;border.color:root.uiOutline}
        contentItem:ColumnLayout {
            Rectangle {
                id:svPlane
                Layout.fillWidth:true;implicitHeight:150;radius:8;clip:true
                gradient:Gradient{orientation:Gradient.Horizontal;GradientStop{position:0;color:"white"} GradientStop{position:1;color:Qt.hsva(advancedColor.hue,1,1,1)}}
                Rectangle{anchors.fill:parent;gradient:Gradient{GradientStop{position:0;color:"transparent"} GradientStop{position:1;color:"black"}}}
                Rectangle{x:advancedColor.saturation*parent.width-width/2;y:(1-advancedColor.brightness)*parent.height-height/2;width:16;height:16;radius:8;color:"transparent";border.color:"white";border.width:2}
                MouseArea{
                    anchors.fill:parent
                    function updateColor(px,py){advancedColor.saturation=Math.max(0,Math.min(1,px/width));advancedColor.brightness=1-Math.max(0,Math.min(1,py/height))}
                    onPressed:mouse=>updateColor(mouse.x,mouse.y)
                    onPositionChanged:mouse=>{if(pressed)updateColor(mouse.x,mouse.y)}
                }
            }
            Slider {
                id:hueControl
                Layout.fillWidth:true;from:0;to:1;value:advancedColor.hue;onMoved:advancedColor.hue=value
                Accessible.name:"Hue"
                background:Rectangle {
                    x:hueControl.leftPadding;y:hueControl.height/2-height/2;width:hueControl.availableWidth;height:14;radius:7
                    gradient:Gradient{orientation:Gradient.Horizontal;GradientStop{position:0;color:"red"} GradientStop{position:1/6;color:"yellow"} GradientStop{position:2/6;color:"lime"} GradientStop{position:3/6;color:"cyan"} GradientStop{position:4/6;color:"blue"} GradientStop{position:5/6;color:"magenta"} GradientStop{position:1;color:"red"}}
                }
            }
            RowLayout{
                Layout.fillWidth:true
                Rectangle{Layout.fillWidth:true;implicitHeight:36;radius:8;color:root.rgb(quickPopup.current);border.color:"#c9ced4"}
                ToolGlyph{svg:"M 4 12 L 20 12 M 14 6 L 20 12 L 14 18"}
                Rectangle{Layout.fillWidth:true;implicitHeight:36;radius:8;color:advancedColor.selected;border.color:"#c9ced4"}
            }
            TextField{
                Layout.fillWidth:true
                objectName:"customHexField"
                text:"#"+[advancedColor.selected.r,advancedColor.selected.g,advancedColor.selected.b].map(v=>Math.round(v*255).toString(16).padStart(2,"0")).join("")
                Accessible.name:"Hex color"
                onAccepted:if(/^#?[0-9a-fA-F]{6}$/.test(text)){
                    let s=text.replace("#","")
                    root.loadColor([parseInt(s.slice(0,2),16),parseInt(s.slice(2,4),16),parseInt(s.slice(4,6),16)])
                }
            }
        }
    }
    Dialog {
        id: contextDialog
        property var sections: []
        modal: true
        anchors.centerIn: parent
        title: "Canvas actions"
        width: Math.min(root.width - 24, 360)
        standardButtons: Dialog.Close
        onClosed: canvas.forceActiveFocus()
        contentItem: ColumnLayout {
            Repeater {
                model: contextDialog.sections
                delegate: ColumnLayout {
                    id: section
                    required property var modelData
                    Label { text: section.modelData.menu.title; font.bold: true }
                    Repeater {
                        model: section.modelData.menu.choices
                        delegate: Button {
                            required property var modelData
                            Layout.fillWidth: true
                            text: modelData.label
                            onClicked: {
                                const tool=section.modelData.tool
                                const input=modelData.input
                                contextDialog.close()
                                if(input.context==="properties") {
                                    objectInspector.openFor(tool,input)
                                } else {
                                    canvas.action(tool,input);canvas.forceActiveFocus()
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    // Instance properties are distinct from persistent insertion settings.
    // The catalog, reference choices, units and locks come from the provider.
    Popup {
        id: objectInspector
        objectName:"objectPropertyInspector"
        parent:root.contentItem
        modal:false
        focus:true
        z:31
        padding:12
        width:Math.min(340,Math.max(1,root.width-root.compactRailWidth-16))
        height:Math.min(root.safeHeight,body.implicitHeight+24)
        x:root.popupX(root.anchorRect(dock),width,height,true)
        y:root.popupY(root.anchorRect(dock),width,height,true)
        closePolicy:Popup.CloseOnEscape|Popup.CloseOnPressOutside
        property string toolId:""
        property string objectId:""
        property var descriptor:({})
        property string editError:""
        function refresh(){
            const next=canvas.objectProperties(toolId,objectId)
            if(!next.object){close();return}
            descriptor=next
        }
        function openFor(tool,input){
            const result=canvas.actionResult(tool,input)
            if(!result.ok)return
            toolId=tool;objectId=input.object
            editError=""
            refresh()
            if(descriptor.object===objectId)open()
        }
        function commit(field,value,reference){
            const n=Number(value)
            if(String(value).trim()===""||!Number.isFinite(n)){
                editError="Enter a finite number.";return
            }
            const change={key:field.key,value:n}
            if(reference)change.reference=reference
            const result=canvas.actionResult(toolId,{context:"set-property",object:objectId,change:change})
            editError=result.ok?"":String(result.error||"Edit rejected")
            if(result.ok)Qt.callLater(refresh)
        }
        onClosed:canvas.forceActiveFocus()
        background:Rectangle{radius:root.panelRadius;color:root.uiSurface;border.color:root.uiOutline}
        contentItem:ScrollView{
            clip:true
            contentWidth:availableWidth
            ColumnLayout{
                id:body
                width:parent.width
                spacing:8
                RowLayout{
                    Layout.fillWidth:true
                    Label{Layout.fillWidth:true;text:"Properties";font.bold:true}
                    Button{text:"Close";onClicked:objectInspector.close()}
                }
                Label{
                    Layout.fillWidth:true
                    wrapMode:Text.Wrap
                    text:String(objectInspector.descriptor.type||"").split(".").pop()
                    font.bold:true
                }
                Label{
                    Layout.fillWidth:true
                    visible:!!objectInspector.descriptor.source&&objectInspector.descriptor.source!==objectInspector.objectId
                    text:"Linked geometry"
                    color:root.uiOnSurfaceVariant
                }
                Label{
                    Layout.fillWidth:true
                    visible:!(objectInspector.descriptor.fields||[]).length
                    wrapMode:Text.WordWrap
                    text:objectInspector.descriptor.reason||"No editable properties contributed for this object."
                }
                Repeater{
                    model:objectInspector.descriptor.fields||[]
                    delegate:ColumnLayout{
                        id:propertyRow
                        required property var modelData
                        Layout.fillWidth:true
                        spacing:2
                        readonly property bool locked:!!modelData.read_only_reason
                        property var references:modelData.references||[]
                        RowLayout{
                            Layout.fillWidth:true
                            Label{Layout.fillWidth:true;text:propertyRow.modelData.label;wrapMode:Text.WordWrap}
                            TextField{
                                id:entry
                                Layout.preferredWidth:108
                                text:String(Number(Number(propertyRow.modelData.value).toPrecision(12)))
                                readOnly:propertyRow.locked
                                selectByMouse:true
                                inputMethodHints:Qt.ImhFormattedNumbersOnly
                                onAccepted:if(!propertyRow.locked)objectInspector.commit(propertyRow.modelData,text,referenceBox.currentValue)
                            }
                            Label{text:propertyRow.modelData.unit||"";color:root.uiOnSurfaceVariant}
                            Button{
                                visible:!propertyRow.locked
                                text:"Set"
                                onClicked:objectInspector.commit(propertyRow.modelData,entry.text,referenceBox.currentValue)
                            }
                        }
                        ComboBox{
                            id:referenceBox
                            Layout.fillWidth:true
                            visible:!propertyRow.locked&&propertyRow.references.length>0
                            enabled:propertyRow.references.length>1
                            model:propertyRow.references
                            textRole:"label";valueRole:"key"
                        }
                        Label{
                            Layout.fillWidth:true
                            visible:propertyRow.locked
                            text:propertyRow.modelData.read_only_reason||""
                            wrapMode:Text.WordWrap
                            color:root.uiOnSurfaceVariant
                            font.pixelSize:11
                        }
                    }
                }
                Label{
                    Layout.fillWidth:true
                    visible:objectInspector.editError.length>0
                    text:objectInspector.editError
                    color:"#a4262c";wrapMode:Text.WordWrap
                }
            }
        }
        Connections{
            target:canvas
            function onToolChanged(){if(objectInspector.opened)objectInspector.close()}
            function onToolSettingsChanged(){if(objectInspector.opened)Qt.callLater(objectInspector.refresh)}
        }
    }
    Dialog {
        id: inputSettings
        property var draft: []
        anchors.centerIn: parent
        width: Math.min(root.width-16,720)
        height: Math.min(root.height-24,640)
        modal: true
        title: "Input bindings"
        standardButtons: Dialog.Cancel
        onClosed: canvas.forceActiveFocus()
        contentItem: ColumnLayout {
            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: "Use + to combine signals, e.g. key.space or mod.ctrl+key.z. Device scope is optional. Higher priority wins. Hold bindings select a tool for the next gesture only." }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 8
                model: inputSettings.draft.length
                delegate: ColumnLayout {
                    id: bindingRow
                    required property int index
                    property var rule: inputSettings.draft[index]
                    width: ListView.view.width
                    RowLayout {
                        Layout.fillWidth: true
                        TextField { Layout.fillWidth: true; text: bindingRow.rule.chord.join("+"); placeholderText: "Chord"; onTextEdited: bindingRow.rule.chord=text.split("+").map(s=>s.trim()).filter(s=>s.length) }
                        ComboBox {
                            model: ["hold","select","toggle","action"]
                            currentIndex: model.indexOf(bindingRow.rule.mode)
                            onActivated: bindingRow.rule.mode=currentText
                        }
                        ToolButton { text: "Remove"; onClicked: { let d=inputSettings.draft.slice(); d.splice(bindingRow.index,1); inputSettings.draft=d } }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        TextField { Layout.fillWidth: true; text: bindingRow.rule.target; placeholderText: "Target ID"; onTextEdited: bindingRow.rule.target=text }
                        TextField { Layout.preferredWidth: 120; text: (bindingRow.rule.devices || []).join(","); placeholderText: "Devices"; onTextEdited: bindingRow.rule.devices=text.split(",").map(s=>s.trim()).filter(s=>s.length) }
                        SpinBox { from: -1000; to: 1000; value: bindingRow.rule.priority || 0; onValueModified: bindingRow.rule.priority=value }
                    }
                    TextField { Layout.fillWidth: true; text: (bindingRow.rule.tools || []).join(","); placeholderText: "Active tool scopes (optional, comma-separated IDs)"; onTextEdited: bindingRow.rule.tools=text.split(",").map(s=>s.trim()).filter(s=>s.length) }
                    CheckBox { text: "Exact modifiers"; checked: !!bindingRow.rule.exact_modifiers; onToggled: bindingRow.rule.exact_modifiers=checked }
                    MenuSeparator { Layout.fillWidth: true }
                }
            }
            RowLayout {
                Button { text: "Add"; onClicked: inputSettings.draft=inputSettings.draft.concat([{chord:["key.space"],devices:["mouse","pen"],mode:"hold",target:canvas.tool,input:null,priority:0,exact_modifiers:true,allow_during_gesture:false}]) }
                Button { text: "Defaults"; onClicked: inputSettings.draft=JSON.parse(JSON.stringify(canvas.defaultBindings())) }
                Item { Layout.fillWidth: true }
                Button { text: "Apply"; highlighted: true; onClicked: { if(canvas.setBindings(inputSettings.draft)) inputSettings.close() } }
            }
        }
    }
    Dialog {
        id: rowAction
        property var pending: ({})
        function openAction(action) {
            if (action.text || action.confirm) {
                pending = action
                actionText.text = action.text ? action.text.initial || "" : ""
                open()
            } else settings.applyAction(action)
        }
        anchors.centerIn: parent
        modal: true
        title: pending.label || "Confirm"
        standardButtons: Dialog.Ok | Dialog.Cancel
        ColumnLayout {
            Label { visible: !!rowAction.pending.confirm; text: rowAction.pending.confirm || "" }
            TextField { id: actionText; visible: !!rowAction.pending.text; Layout.fillWidth: true }
        }
        onClosed: if (!settings.opened) canvas.forceActiveFocus()
        onAccepted: {
            let action = Object.assign({}, pending)
            if (pending.text) {
                action.input = Object.assign({}, pending.input)
                action.input[pending.text.key] = actionText.text
            }
            settings.applyAction(action)
        }
    }
    // Context-only actions may still use a transient host; the dock's
    // quick and full presentations share one permanently anchored slot.
    Popup {
        id:contextSettingsHost
        parent:root.contentItem
        modal:false;focus:true;z:30;padding:0
        width:settings.panelWidth
        height:Math.min(root.safeHeight,Math.max(140,settingsBody.implicitHeight+84))
        x:root.popupX(root.anchorRect(dock),width,height,true)
        y:root.popupY(root.anchorRect(dock),width,height,true)
        closePolicy:(quickPopup.visible&&quickPopup.fromSettings)?Popup.NoAutoClose:Popup.CloseOnEscape|Popup.CloseOnPressOutside
        contentItem:Item {}
        background:Rectangle{radius:root.panelRadius;color:root.uiSurface;border.color:root.uiOutline}
        onClosed:{
            if(!settings.dockMode){
                settings.opened=false
                settings.advancedExpanded=false
                canvas.forceActiveFocus()
                Qt.callLater(root.syncToolSettings)
            }
        }
    }
    Pane {
        id: settings
        objectName: "toolSettingsPanel"
        parent:dockMode?settingsSlot:contextSettingsHost.contentItem
        anchors.fill:parent
        property bool dockMode:false
        property bool opened:false
        visible:opened
        function open(){
            opened=true
            if(!dockMode)contextSettingsHost.open()
        }
        function close(){
            opened=false
            advancedExpanded=false
            if(!dockMode)contextSettingsHost.close()
            dockMode=false
            canvas.forceActiveFocus()
        }
        property string toolId
        property var menuData: ({})
        property var descriptorParameters:[]
        onMenuDataChanged:{
            let next=menuData.panel?(menuData.panel.parameters||[]):[]
            if(JSON.stringify(next)!==JSON.stringify(descriptorParameters))descriptorParameters=next
        }
        property bool advancedExpanded:false
        onToolIdChanged:advancedExpanded=false
        readonly property var constructionModes:menuData.panel?(menuData.panel.construction_modes||[]):[]
        function isConstructionParameter(p){return constructionModes.length>0&&Object.prototype.hasOwnProperty.call(constructionModes[0].settings,p.key)}
        readonly property var primaryParameters:descriptorParameters.filter(p=>!p.advanced&&!isConstructionParameter(p))
        readonly property var additionalParameters:descriptorParameters.filter(p=>!!p.advanced&&!isConstructionParameter(p))
        readonly property var orderedParameters:primaryParameters.concat(additionalParameters)
        readonly property var toolDescriptor:canvas.tools.find(t=>t.id===toolId)||({})
        function applyParameter(key, value) { root.applyParameter(toolId,key,value) }
        function applyAction(action) {
            if (canvas.action(toolId, action.input))
                menuData = canvas.menu(toolId)
        }
        readonly property real preferredPanelWidth:root.preferredSettingsWidth(menuData)
        readonly property real maximumPanelWidth:Math.max(1,Math.min(root.width-root.compactRailWidth*2-(familyRail.visible?root.familyRailWidth:0),340,root.width>=720?Math.max(240,Math.floor(root.width*0.28)):340))
        readonly property real panelWidth:Math.min(preferredPanelWidth,maximumPanelWidth)
        readonly property real availablePanelHeight:root.safeHeight
        padding:12
        topPadding:root.touchTarget+12
        property string title:toolDescriptor.label || menuData.title || "Tool settings"
        property Item header:RowLayout {
            parent:settings
            x:12;y:4;width:Math.max(0,settings.width-24);height:root.touchTarget
            spacing:6
            DragHandler {
                enabled:settings.dockMode
                target:null
                property point movement:Qt.point(0,0)
                onActiveTranslationChanged:if(active)movement=activeTranslation
                onActiveChanged:{
                    if(active)movement=Qt.point(0,0)
                    else root.settingsDisclosureSwipe(movement.x,movement.y,false)
                }
            }
            ToolGlyph {
                Layout.leftMargin:12
                Layout.alignment:Qt.AlignVCenter
                svg:settings.toolDescriptor.icon||""
                visible:svg.length>0
            }
            Label {
                text:settings.title
                font.bold:true
                Layout.leftMargin:settings.toolDescriptor.icon?0:12
                Layout.fillWidth:true
                elide:Text.ElideRight
            }
            IconButton {
                objectName:"inspectorPin"
                visible:!!settings.toolDescriptor.id
                glyph:root.pins.includes(settings.toolId)?"M 8 3 L 16 3 L 15 9 L 19 13 L 5 13 L 9 9 Z M 12 13 L 12 22":"M 12 4 L 12 20 M 4 12 L 20 12"
                label:root.pins.includes(settings.toolId)?"Unpin tool":"Pin tool"
                onClicked:root.togglePin(settings.toolId)
            }
            IconButton {
                objectName:"collapseFullSettings"
                visible:settings.dockMode
                label:"Collapse to quick settings"
                Accessible.description:"Tap or swipe toward dock to collapse"
                implicitWidth:root.touchTarget;implicitHeight:root.touchTarget
                focusPolicy:Qt.NoFocus
                padding:0
                onClicked:root.toggleFullSettings()
                contentItem:Ui.EdgeDragHandle {
                    direction:root.sideDock?(root.dockX>0.5?Qt.RightArrow:Qt.LeftArrow):Qt.DownArrow
                    edgeAlignment:root.sideDock?(root.dockX>0.5?Qt.AlignLeft:Qt.AlignRight):Qt.AlignBottom
                    surfaceColor:root.uiContainer
                    indicatorColor:root.uiPrimary
                    activeColor:root.uiFocus
                    highlighted:parent.hovered
                    dragging:collapseSettingsDrag.dragging
                }
                Ui.EdgeDragHandler {
                    id:collapseSettingsDrag
                    verticalDrag:true
                    onDragFinished:(dx,dy,committed)=>{if(committed)root.settingsDisclosureSwipe(dx,dy,false)}
                }
            }
            IconButton {
                visible:!settings.dockMode
                label:"Close settings"
                glyph:"M 6 6 L 18 18 M 18 6 L 6 18"
                onClicked:settings.close()
            }
        }
        background:Rectangle{radius:settings.dockMode?0:root.panelRadius;color:root.uiSurface}
        contentItem:ScrollView {
            id:settingsScroll
            objectName:"fullSettingsScroll"
            // Fit the available height rather than clipping at a fixed
            // 420px, with an always-visible cue whenever scrolling is needed.
            implicitHeight: Math.min(Math.max(80,settings.availablePanelHeight-96),settingsBody.implicitHeight)
            rightPadding:12
            contentWidth:availableWidth
            ScrollBar.horizontal.policy:ScrollBar.AlwaysOff
            ScrollBar.vertical:ScrollBar {
                id:inspectorScrollbar
                objectName:"inspectorScrollbar"
                // Explicit geometry: custom attached bars must not fall
                // back to x=0 on Android's Material style.
                parent:settingsScroll
                x:settingsScroll.width-width
                y:0
                height:settingsScroll.height
                policy:settingsScroll.contentHeight>settingsScroll.availableHeight+1?ScrollBar.AlwaysOn:ScrollBar.AlwaysOff
                width:8
                padding:2
                contentItem:Rectangle {
                    implicitWidth:4;implicitHeight:24
                    radius:2
                    color:inspectorScrollbar.pressed?root.uiFocus:root.uiIndicator
                }
                background:Rectangle{color:root.uiIndicatorTrack;radius:4}
            }
            clip:true
            ColumnLayout {
                id: settingsBody
                width:settingsScroll.availableWidth
                spacing:6
                PreviewTrack {
                    objectName:"full-live-stroke"
                    Layout.fillWidth:true;Layout.preferredHeight:rendered.length>0?64:0
                    sample:true;toolId:settings.toolId
                    values:settings.menuData.panel?settings.menuData.panel.values:({})
                    previewEnabled:settings.opened
                }
                Label {
                    objectName:"inspectorReadiness"
                    visible:settings.toolDescriptor.readiness!=="approved"
                    Layout.fillWidth:true;text:"Work in progress";color:root.uiOnSurfaceVariant;font.pixelSize:11
                }
                Label {
                    visible:settings.toolId===canvas.tool && !!canvas.interaction.hint
                    Layout.fillWidth:true;wrapMode:Text.WordWrap;text:canvas.interaction.hint||"";color:root.uiOnSurfaceVariant;font.pixelSize:11
                }
                Label {
                    visible:settings.constructionModes.length>0
                    Layout.fillWidth:true
                    text:"Construction method"
                    color:root.uiOnSurfaceVariant
                    font.pixelSize:12
                }
                GridLayout {
                    objectName:"constructionModeStrip"
                    visible:settings.constructionModes.length>0
                    Layout.fillWidth:true
                    columns:Math.max(1,Math.min(settings.constructionModes.length,Math.floor(settingsBody.width/76)))
                    columnSpacing:4;rowSpacing:4
                    Repeater {
                        model:settings.constructionModes
                        delegate:ToolButton {
                            id:methodButton
                            required property var modelData
                            required property int index
                            objectName:"construction-mode-"+index
                            Layout.fillWidth:true;Layout.minimumWidth:0;Layout.preferredWidth:1;Layout.preferredHeight:72
                            checkable:true;checked:!!modelData.selected
                            Accessible.name:modelData.label
                            ToolTip.visible:hovered;ToolTip.text:modelData.label
                            background:Rectangle {
                                radius:8
                                color:methodButton.checked?root.uiSelected:"transparent"
                                border.color:methodButton.checked?root.uiPrimary:"#c9ced4"
                                border.width:methodButton.checked?2:1
                            }
                            contentItem:ColumnLayout {
                                spacing:2
                                ChoiceGlyph {
                                    objectName:"construction-glyph-"+methodButton.index
                                    Layout.alignment:Qt.AlignHCenter
                                    Layout.preferredWidth:36;Layout.preferredHeight:36
                                    presentation:methodButton.modelData.icon
                                }
                                Label {
                                    Layout.fillWidth:true
                                    text:methodButton.modelData.label
                                    horizontalAlignment:Text.AlignHCenter
                                    wrapMode:Text.WordWrap;maximumLineCount:2;elide:Text.ElideRight
                                    font.pixelSize:10;color:root.uiOnSurface
                                }
                            }
                            onClicked:settings.applyAction({"input":{"settings":modelData.settings}})
                        }
                    }
                }
                Label {
                    visible:!settings.dockMode&&root.related(settings.toolDescriptor).length>1
                    Layout.fillWidth:true
                    text:"Tool variants";color:root.uiOnSurfaceVariant;font.pixelSize:12
                }
                GridLayout {
                    objectName:"inspectorVariants"
                    visible:!settings.dockMode&&root.related(settings.toolDescriptor).length>1
                    Layout.fillWidth:true;columnSpacing:3;rowSpacing:3
                    columns:Math.max(1,Math.min(3,Math.floor(settingsBody.width/82)))
                    Repeater {
                        model:!settings.dockMode&&root.related(settings.toolDescriptor).length>1?root.related(settings.toolDescriptor):[]
                        delegate:IconButton{
                            required property var modelData
                            objectName:"inspector-variant-"+modelData.id
                            Layout.fillWidth:true;Layout.minimumWidth:0;Layout.preferredWidth:1
                            Layout.preferredHeight:64
                            showVariantLabel:true
                            glyph:modelData.icon||"";label:modelData.label||""
                            checked:settings.toolId===modelData.id
                            toolColor:root.toolColor(modelData.id,root.colorRevision)
                            onClicked:{
                                if(modelData.gesture && modelData.menu){
                                    root.setToolExpanded(modelData.id,true)
                                    canvas.activate(modelData.id)
                                    root.syncToolSettings()
                                }else{
                                    if(settings.dockMode)root.setToolExpanded(settings.toolId,false)
                                    settings.close()
                                    root.openTool(modelData)
                                }
                            }
                        }
                    }
                }
                Repeater {
                    model: settings.menuData.panel ? [] : (settings.menuData.choices || [])
                    delegate: Button {
                        required property var modelData
                        Layout.fillWidth: true
                        text: modelData.label
                        onClicked: {
                            canvas.action(settings.toolId, modelData.input)
                            settings.menuData = canvas.menu(settings.toolId)
                        }
                    }
                }
                Repeater {
                    model:settings.orderedParameters
                    delegate:ColumnLayout {
                        id:parameter
                        required property var modelData
                        required property int index
                        property var value:settings.menuData.panel.values[modelData.key]
                        property var kind:modelData.kind
                        Layout.fillWidth:true
                        spacing:2
                        visible:(!parameter.modelData.advanced || settings.advancedExpanded)
                            && (!parameter.modelData.visible_when || settings.menuData.panel.values[parameter.modelData.visible_when[0]] === parameter.modelData.visible_when[1])
                        RowLayout {
                            visible:!root.isToggle(parameter.modelData)
                            Layout.fillWidth:true
                            Label {
                                text:parameter.modelData.label
                                Layout.maximumWidth:Math.max(42,parent.width-(parameter.kind.type==="number"?160:parameter.kind.type==="range"?160:42))
                                wrapMode:Text.WordWrap
                                font.weight:Font.Medium
                                color:root.uiOnSurface
                            }
                            ParameterHelp {description:parameter.modelData.description||"";descriptor:parameter.modelData;toolId:settings.toolId;values:settings.menuData.panel?settings.menuData.panel.values:({})}
                            Item {Layout.fillWidth:true}
                            TextField {
                                id:fullInput
                                objectName:"full-input-"+parameter.modelData.key
                                visible:parameter.kind.type==="number"
                                Layout.preferredWidth:64
                                Layout.minimumHeight:root.touchTarget
                                horizontalAlignment:Text.AlignRight
                                inputMethodHints:Qt.ImhFormattedNumbersOnly
                                Accessible.name:parameter.modelData.label
                                readonly property string formatted:parameter.modelData.percentage?String(Number((Number(parameter.value)*100).toPrecision(5))):String(Number(Number(parameter.value).toPrecision(5)))
                                Binding {target:fullInput;property:"text";value:fullInput.formatted;when:!fullInput.activeFocus;restoreMode:Binding.RestoreNone}
                                function submit(){
                                    let v=text.trim().length?Number(text)/(parameter.modelData.percentage?100:1):NaN
                                    if(Number.isFinite(v)&&v>=numeric.lo&&v<=numeric.hi&&(!parameter.modelData.integer||Math.round(v)===v))
                                        settings.applyParameter(parameter.modelData.key,v)
                                    text=formatted
                                }
                                onAccepted:submit()
                                onEditingFinished:submit()
                            }
                            Label {visible:fullInput.visible&&!!parameter.modelData.percentage;text:"%";color:root.uiOnSurfaceVariant}
                            Button {
                                id:fullValue
                                objectName:"full-value-"+parameter.modelData.key
                                focusPolicy:Qt.NoFocus
                                visible:parameter.kind.type==="number"
                                Layout.preferredWidth:28
                                Layout.minimumHeight:root.touchTarget
                                property real shownValue:numeric.pressed?numeric.actual(numeric.value):Number(parameter.value)||0
                                text:parameter.modelData.percentage?Math.round(shownValue*100)+"%":String(Number(shownValue.toPrecision(3)))
                                Accessible.name:parameter.modelData.label+" presets"
                                contentItem:ToolGlyph{svg:"M 7 10 L 12 15 L 17 10";ink:root.uiOnSurface}
                                background:Rectangle{radius:8;color:fullValue.down?root.uiSelected:"#eff3f7"}
                                onClicked:root.openParameter(settings.toolId,parameter.modelData,fullValue,true)
                            }

                            Label {
                                visible:parameter.kind.type==="range"
                                text:parameter.kind.type==="range"?root.parameterLabel(parameter.modelData,parameter.value):""
                                color:root.uiOnSurface; font.pixelSize:12
                            }
                        }
                        RowLayout {
                            visible:root.isToggle(parameter.modelData)
                            Layout.fillWidth:true
                            Label {
                                Layout.fillWidth:true
                                wrapMode:Text.WordWrap
                                text:parameter.modelData.label
                                color:root.uiOnSurface
                            }
                            ParameterHelp {description:parameter.modelData.description||"";descriptor:parameter.modelData;toolId:settings.toolId;values:settings.menuData.panel?settings.menuData.panel.values:({})}
                            Switch {
                                objectName:"full-toggle-"+parameter.modelData.key
                                checked:parameter.value===true
                                Accessible.name:parameter.modelData.label
                                onToggled:settings.applyParameter(parameter.modelData.key,checked)
                            }
                        }
                        Button {
                            id:fullChoice
                            objectName:"full-choice-"+parameter.modelData.key
                            Layout.fillWidth:true
                            visible:parameter.kind.type==="choice" && !root.isToggle(parameter.modelData) && !parameter.kind.icons
                            text:root.parameterLabel(parameter.modelData,parameter.value)
                            Accessible.name:parameter.modelData.label+": "+text
                            contentItem:RowLayout {
                                ChoiceGlyph{visible:!!parameter.kind.icons;presentation:root.choiceIcon(parameter.modelData,parameter.value)}
                                Label{Layout.fillWidth:true;elide:Text.ElideRight;text:fullChoice.text}
                                ToolGlyph{svg:"M 7 10 L 12 15 L 17 10"}
                            }
                            // The existing parameter popup excludes canvas input across its entire extent.
                            onClicked:root.openParameter(settings.toolId,parameter.modelData,fullChoice,true)
                        }
                        GridLayout {
                            objectName:"full-choice-grid-"+parameter.modelData.key
                            visible:parameter.kind.type==="choice" && !!parameter.kind.icons
                            Layout.fillWidth:true
                            columns:Math.max(1,Math.min((parameter.kind.choices||[]).length,Math.floor(width/76)))
                            columnSpacing:4;rowSpacing:4
                            Repeater {
                                model:parameter.kind.icons?parameter.kind.choices:[]
                                delegate:ToolButton {
                                    id:choiceCard
                                    required property var modelData
                                    required property int index
                                    objectName:"full-icon-choice-"+parameter.modelData.key+"-"+index
                                    Layout.fillWidth:true;Layout.minimumWidth:0;Layout.preferredWidth:1
                                    Layout.preferredHeight:68
                                    checkable:true
                                    checked:JSON.stringify(parameter.value)===JSON.stringify(modelData[1])
                                    Accessible.name:modelData[0]
                                    ToolTip.visible:hovered;ToolTip.text:modelData[0]
                                    background:Rectangle {
                                        radius:8;color:choiceCard.checked?root.uiSelected:"transparent"
                                        border.color:choiceCard.checked?root.uiPrimary:"#c9ced4"
                                        border.width:choiceCard.checked?2:1
                                    }
                                    contentItem:ColumnLayout {
                                        spacing:2
                                        ChoiceGlyph {
                                            Layout.alignment:Qt.AlignHCenter
                                            Layout.preferredWidth:32;Layout.preferredHeight:32
                                            presentation:parameter.kind.icons[choiceCard.index]
                                        }
                                        Label {
                                            Layout.fillWidth:true
                                            text:choiceCard.modelData[0];horizontalAlignment:Text.AlignHCenter
                                            wrapMode:Text.WordWrap;maximumLineCount:2;elide:Text.ElideRight
                                            font.pixelSize:11;color:root.uiOnSurface
                                        }
                                    }
                                    onClicked:settings.applyParameter(parameter.modelData.key,modelData[1])
                                }
                            }
                        }
                        TextField {
                            id:numberListInput
                            visible:parameter.kind.type==="number_list"
                            objectName:"full-list-"+parameter.modelData.key
                            Layout.fillWidth:true
                            placeholderText:"Comma-separated values"
                            selectByMouse:true
                            Accessible.name:parameter.modelData.label
                            readonly property string formatted:parameter.kind.type==="number_list" && parameter.value ? Array.from(parameter.value).join(", ") : ""
                            Binding {target:numberListInput;property:"text";value:numberListInput.formatted;when:!numberListInput.activeFocus;restoreMode:Binding.RestoreNone}
                            function submit(){
                                if(!visible)return
                                let parts=text.trim().length?text.split(/[,;\s]+/).filter(v=>v.length>0):[]
                                let values=parts.map(v=>Number(v))
                                if(values.length<=Number(parameter.kind.max_count)&&values.every(v=>Number.isFinite(v)&&v>=Number(parameter.kind.min)&&v<=Number(parameter.kind.max)))
                                    settings.applyParameter(parameter.modelData.key,values)
                                text=formatted
                            }
                            onAccepted:submit()
                            onEditingFinished:submit()
                        }
                        RowLayout {
                            visible:parameter.kind.type==="number"
                            Layout.fillWidth:true
                            Slider {
                                id:numeric
                                objectName:"full-slider-"+parameter.modelData.key
                                Layout.fillWidth:true
                                Layout.minimumWidth:60;Layout.preferredHeight:48
                                leftPadding:7;rightPadding:7
                                background:SemanticTrack {
                                    objectName:"preview-track-"+parameter.modelData.key
                                    x:numeric.leftPadding+5;y:(numeric.height-height)/2
                                    width:numeric.availableWidth-10;height:36
                                    descriptor:parameter.modelData
                                    fraction:numeric.position
                                }
                                handle:Rectangle {
                                    x:numeric.leftPadding+numeric.visualPosition*(numeric.availableWidth-width)
                                    y:(numeric.height-height)/2
                                    width:10;height:40;radius:3;color:"transparent"
                                    border.color:root.uiPrimary;border.width:2
                                    Rectangle{anchors.fill:parent;anchors.margins:2;radius:1;border.color:"white";color:"transparent"}
                                }
                                focusPolicy:Qt.NoFocus
                                Accessible.name:parameter.modelData.label
                                property real lo:Number(parameter.kind.min ?? 0)
                                property real hi:Number(parameter.kind.max ?? 1)
                                property bool logarithmic:!!parameter.modelData.logarithmic && lo>0 && hi>lo
                                function actual(t) {
                                    let v=logarithmic?lo*Math.pow(hi/lo,t):lo+(hi-lo)*t
                                    return parameter.modelData.integer?Math.round(v):v
                                }
                                function normalized(v) {
                                    return hi<=lo?0:Math.max(0,Math.min(1,logarithmic?Math.log(Math.max(lo,v)/lo)/Math.log(hi/lo):(v-lo)/(hi-lo)))
                                }
                                from:0;to:1
                                enabled:hi>lo
                                value:normalized(Number(parameter.value)||0)
                                function commitValue(){settings.applyParameter(parameter.modelData.key,actual(value))}
                                onMoved:root.queueParameter(settings.toolId,parameter.modelData.key,actual(value))
                                onPressedChanged:if(!pressed){
                                    root.flushParameter(settings.toolId,parameter.modelData.key)
                                    if(visible&&Math.abs(actual(value)-Number(parameter.value))>0.000001)commitValue()
                                }
                            }
                        }
                        Item {
                            visible:parameter.kind.type==="number" && (parameter.modelData.marks||[]).length>0
                            objectName:"full-marks-"+parameter.modelData.key
                            Layout.fillWidth:true
                            Layout.preferredHeight:24
                            Repeater {
                                model:parameter.modelData.marks||[]
                                delegate:Item {
                                    required property var modelData
                                    readonly property real position:numeric.normalized(Number(modelData[0]))
                                    x:numeric.leftPadding+5+position*(numeric.availableWidth-10)
                                    width:0;height:24
                                    Rectangle {x:-0.5;width:1;height:5;color:root.uiOnSurfaceVariant}
                                    Label {
                                        y:6
                                        x:Math.max(-parent.x,Math.min(-implicitWidth/2,parent.parent.width-parent.x-implicitWidth))
                                        text:modelData[1]
                                        font.pixelSize:10;color:root.uiOnSurfaceVariant
                                    }
                                }
                            }
                        }
                        RowLayout {
                            visible:parameter.kind.type==="range"
                            Layout.fillWidth:true
                            RangeSlider {
                                id:rangeControl
                                objectName:"full-range-"+parameter.modelData.key
                                Layout.fillWidth:true
                                Layout.preferredHeight:48
                                from:Number(parameter.kind.min ?? 0)
                                to:Number(parameter.kind.max ?? 1)
                                first.value:parameter.kind.type==="range"?Number(parameter.value[0]):from
                                second.value:parameter.kind.type==="range"?Number(parameter.value[1]):to
                                live:true
                                first.onMoved:root.queueParameter(settings.toolId,parameter.modelData.key,[first.value,second.value])
                                second.onMoved:root.queueParameter(settings.toolId,parameter.modelData.key,[first.value,second.value])
                                first.onPressedChanged:if(!first.pressed)root.flushParameter(settings.toolId,parameter.modelData.key)
                                second.onPressedChanged:if(!second.pressed)root.flushParameter(settings.toolId,parameter.modelData.key)
                                Accessible.name:parameter.modelData.label
                            }
                        }
                        Flow {
                            id:fullColorRow
                            visible:parameter.kind.type==="color"
                            Layout.fillWidth:true
                            spacing:3
                            // Reserve a full-size palette disclosure target.
                            // Avoid stranding it alone on a second row.
                            readonly property int presetCount:Math.max(1,Math.min(4,Math.floor((width+spacing-root.touchTarget)/(root.touchTarget+spacing))))
                            Repeater {
                                model:parameter.kind.type==="color"?root.paletteEntries(parameter.modelData).slice(0,fullColorRow.presetCount):[]
                                delegate:ToolButton {
                                    id:fullSwatch
                                    required property var modelData
                                    required property int index
                                    objectName:"full-swatch-"+parameter.modelData.key+"-"+index
                                    width:root.touchTarget;height:root.touchTarget;focusPolicy:Qt.NoFocus
                                    Accessible.name:modelData[0]
                                    property bool selected:root.hex(modelData[1])===root.hex(parameter.value)
                                    background:Rectangle {
                                        anchors.centerIn:parent;width:32;height:32;radius:16
                                        color:root.rgb(fullSwatch.modelData[1])
                                        border.color:fullSwatch.selected?root.uiPrimary:"#c9ced4"
                                        border.width:fullSwatch.selected?3:1
                                    }
                                    contentItem:Item {
                                        ToolGlyph {
                                            anchors.centerIn:parent
                                            visible:fullSwatch.selected
                                            svg:"M 6 12 L 10 16 L 18 8"
                                            ink:Number(fullSwatch.modelData[1][0])+Number(fullSwatch.modelData[1][1])+Number(fullSwatch.modelData[1][2])>480?"#182433":"white"
                                        }
                                    }
                                    onClicked:settings.applyParameter(parameter.modelData.key,modelData[1])
                                }
                            }
                            IconButton {
                                id:fullPalette
                                objectName:"full-palette-"+parameter.modelData.key
                                glyph:"M 12 4 L 12 20 M 4 12 L 20 12"
                                label:"More colors"
                                focusPolicy:Qt.NoFocus
                                implicitWidth:root.touchTarget;implicitHeight:root.touchTarget
                                onClicked:root.openParameter(settings.toolId,parameter.modelData,fullPalette,true)
                            }
                        }
                    }
                }
                Button {
                    objectName:"advancedSettingsHeading"
                    visible:settings.additionalParameters.length>0
                    Layout.fillWidth:true
                    text:settings.advancedExpanded?"Hide advanced settings":"Show advanced settings"
                    onClicked:settings.advancedExpanded=!settings.advancedExpanded
                }
                Repeater {
                    model: settings.menuData.rows_panel ? settings.menuData.rows_panel.actions : []
                    delegate: Button {
                        required property var modelData
                        Layout.fillWidth: true
                        text: modelData.label
                        enabled: modelData.enabled !== false
                        onClicked: rowAction.openAction(modelData)
                    }
                }
                Repeater {
                    model: settings.menuData.rows_panel ? settings.menuData.rows_panel.rows : []
                    delegate: ColumnLayout {
                        id: row
                        required property var modelData
                        required property int index
                        Layout.fillWidth: true
                        function reorderTo(target) {
                            let r=settings.menuData.rows_panel.reorder
                            let input=Object.assign({},r.input)
                            input[r.source_key]=row.modelData.key
                            input[r.target_key]=target.key
                            settings.applyAction({input:input})
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            IconButton {
                                glyph:"M 12 20 L 12 4 M 6 10 L 12 4 L 18 10"
                                visible:!!settings.menuData.rows_panel.reorder
                                enabled:row.index>0
                                label:"Move up"
                                onClicked: row.reorderTo(settings.menuData.rows_panel.rows[row.index-1])
                            }
                            IconButton {
                                glyph:"M 12 4 L 12 20 M 6 14 L 12 20 L 18 14"
                                visible:!!settings.menuData.rows_panel.reorder
                                enabled:row.index+1<settings.menuData.rows_panel.rows.length
                                label:"Move down"
                                onClicked: row.reorderTo(settings.menuData.rows_panel.rows[row.index+1])
                            }
                        }
                        Button {
                            Layout.fillWidth: true
                            text: row.modelData.label
                            highlighted: !!row.modelData.selected
                            enabled: !!row.modelData.primary
                            onClicked: settings.applyAction({input: row.modelData.primary})
                        }
                        Flow {
                            Layout.fillWidth: true
                            spacing: 4
                            Repeater {
                                model: row.modelData.actions
                                delegate: Button {
                                    required property var modelData
                                    text: modelData.label
                                    enabled: modelData.enabled !== false
                                    highlighted: !!modelData.selected
                                    onClicked: rowAction.openAction(modelData)
                                }
                            }
                        }
                    }
                }
                Label {
                    visible: !!settings.menuData.rows_panel && !!settings.menuData.rows_panel.reorder
                    text: "Use the arrows to reorder rows."
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
            }
        }
    }
}
