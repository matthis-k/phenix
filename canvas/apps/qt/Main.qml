import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts
import QtQuick.Dialogs
import QtQuick.Shapes
import Phenix.Canvas 1.0
import Phenix.Style 1.0 as Style
import "ThemePalette.js" as Colors
import "SettingsSpacing.js" as SettingGap
import "ToolLabels.js" as ToolLabels

import "SidebarLayout.js" as SidebarLayout

ApplicationWindow {
    id: root
    NotebookCloseGuard { id: closeGuard; editor: canvas; host: root }
    onClosing: event => closeGuard.allow(event)
    width: 1100
    height: 760
    visible: true
    title: canvas.notebookName ? canvas.notebookName + " · Phenix Canvas" : "Phenix Canvas"
    required property QtObject systemAppearance
    // What the plugins fill the shell with: slot name to entries, in list order.
    required property var pluginSlots
    readonly property bool systemDark: systemAppearance.dark
    // UI tokens are independent of paper, linked document colors, and brush state.
    property string themePaletteName:""
    readonly property var themePalettes:namedPalettes.filter(Colors.hasTheme)
    readonly property var currentThemePalette:themePalettes.find(p=>p.name===themePaletteName)||null
    readonly property var themeRoles:currentThemePalette
        ? (systemDark?currentThemePalette.appearance.dark:currentThemePalette.appearance.light)
        : (systemDark?Colors.dark:Colors.light)
    readonly property string currentThemeVariant:currentThemePalette?currentThemePalette.name:
        systemSwatchPalette.label
    readonly property bool darkChrome:Colors.luminance(themeRoles.surface)<0.18
    readonly property color uiPrimary:themeRoles.accent
    readonly property color uiOnSurface:themeRoles.text
    readonly property color uiOnSurfaceVariant:themeRoles.muted
    readonly property color uiSurface:themeRoles.surface
    readonly property color uiPasteboard:currentThemePalette
        ? Colors.blend(themeRoles.container,themeRoles.outline,0.2) : themeRoles.pasteboard
    readonly property color uiContainer:themeRoles.container
    readonly property color uiSelected:Colors.selectedSurface(themeRoles)
    readonly property color uiOutline:themeRoles.outline
    readonly property color uiFocus:themeRoles.accent
    readonly property color uiIndicator:themeRoles.muted
    readonly property color uiIndicatorTrack:Colors.blend(themeRoles.surface,themeRoles.muted,0.16)
    function selectThemePalette(name) {
        themePaletteName=themePalettes.some(p=>p.name===name)?name:""
        canvas.setUiPreference("themePaletteName",themePaletteName)
    }
    // Feed the library the existing Canvas palette, rather than inventing a
    // second notebook theme or overriding the application's global Qt style.
    Style.Tones {
        id:notebookTones
        dark:root.darkChrome
        window:root.uiSurface
        backdrop:root.uiPasteboard
        card:root.uiContainer
        control:root.uiSelected
        groove:root.uiOutline
        accent:root.uiPrimary
        text:root.uiOnSurface
        mutedText:root.uiOnSurfaceVariant
    }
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
    property string geometryMode: "construct"
    function geometryModeFor(tool) {
        return ToolLabels.geometry(tool) || geometryMode
    }
    function geometryModeLabel(mode) {
        return mode==="draw" ? qsTr("Draw") : qsTr("Construct")
    }
    function selectGeometryMode(mode) {
        geometryMode=mode
    }
    // The root is permanent; branch visibility never deactivates a tool.
    SidebarNavigation {
        id: sidebarNavigation
        capacity: root.sidebarCapacity
        layouts: root.sidebarLayouts
        onBranchRemembered: branches => {
            if (root.preferencesReady) canvas.setUiPreference("dockBranches", JSON.stringify(branches))
        }
    }
    property alias openDockBranch: sidebarNavigation.branch
    property alias dockBranches: sidebarNavigation.remembered
    property bool dockActivating: false
    property alias sidebarSpan: sidebarNavigation.span
    property alias sidebarResizing: sidebarNavigation.resizing
    property alias sidebarSnapWidth: sidebarNavigation.snapWidth
    property var sidebarUtility: null
    property real toolSidebarSpan:0
    function supportsSidebar(t) {
        return sidebarHost.supports(t)
    }
    // Browse one item per family, but keep the actual tools reachable by name.
    function groupedTools(tools) {
        const seen=new Set()
        return tools.filter(t=>{
            const family=t.variant?.family
            if(!family)return true
            if(seen.has(family))return false
            seen.add(family)
            return true
        })
    }
    function familyLabel(tool) {
        return ToolLabels.family(tool)
    }
    readonly property string polygonSidesKey:"__polygon_sides"
    readonly property string nativePolygonSidesKey:"polygon_sides"
    function variantTools(id) {
        const family=canvas.tools.find(t=>t.id===id)?.variant?.family
        return family ? canvas.tools.filter(t=>t.variant?.family===family) : []
    }
    function polygonSides(menu) {
        return Number(menu.panel?.values?.[nativePolygonSidesKey] ?? 4)
    }
    function allowsPolygonSides(tool,n) {
        const bounds=tool.variant?.polygon?.sides
        return !!bounds&&n>=bounds[0]&&n<=bounds[1]
    }
    function eligibleVariants(tools,n) {
        return tools.filter(t=>!t.variant.polygon||
            (!t.variant.polygon.alias_for&&allowsPolygonSides(t,n)))
    }
    function menuWithVariants(id) {
        const menu=canvas.menu(id)
        const family=variantTools(id)
        if(family.length<2)return menu
        const current=family.find(t=>t.id===id)
        const polygon=current?.variant.polygon
        const n=polygonSides(menu)
        const tools=eligibleVariants(family,n)
        const panel=menu.panel || ({title:menu.title,parameters:[],values:{}})
        const radial=menu.radial || ({sectors:[],palettes:[]})
        const axes=current.variant.axes || []
        const choices=(key,label,options)=>({
            key,label,quick:true,defining:true,kind:{type:"choice",choices:options,
                icons:options.map(option=>({path:family.find(t=>t.id===option[1])?.icon||""}))}
        })
        const extra=axes.length ? axes.map(axis=>{
            const available=axis.choices.map((option,i)=>({option,icon:axis.icons?.[i]}))
                .filter(row=>family.some(t=>t.id===row.option[1]))
            const parameter=choices(axis.key,axis.label,available.map(row=>row.option))
            parameter.kind.icons=available.map((row,i)=>row.icon?{path:row.icon}:parameter.kind.icons[i])
            return parameter
        }).filter(p=>p.kind.choices.length>1)
            : [choices("__tool_variant",current.variant.selector||qsTr("Variant"),
                tools.map(t=>[t.variant.label,t.id]))]
        const values=Object.assign({},panel.values)
        for(const parameter of extra)
            values[parameter.key]=parameter.key==="__tool_variant" ? polygon?.alias_for||id : id
        // One family-wide control even when the current preset has fixed sides.
        // On commit it either updates the active N or selects an eligible preset.
        if(polygon){
            extra.unshift({key:polygonSidesKey,label:qsTr("Sides"),quick:true,defining:true,integer:true,commit_on_release:true,
                        kind:{type:"number",min:polygon.limits[0],max:polygon.limits[1]}})
            values[polygonSidesKey]=n
        }
        return Object.assign({},menu,{panel:Object.assign({},panel,{
            parameters:extra.concat((panel.parameters||[]).filter(p=>!polygon||p.key!==nativePolygonSidesKey)),
            values
        }),radial:Object.assign({},radial,{
            sectors:extra.map(parameter=>({parameter})).concat((radial.sectors||[]).filter(e=>!polygon||e.parameter.key!==nativePolygonSidesKey))
        })})
    }
    function dockMembers(t) { if(t?.directShortcut)return [t];return groupedTools(related(t).filter(x=>x.gesture&&supportsSidebar(x))) }
    function dockKey(t) {
        return t && t.id ? (t.directShortcut ? "shortcut:"+t.id : t.gesture && t.group && dockMembers(t).length>1 ? "group:"+t.group.id : "tool:"+t.id) : ""
    }
    function branchState(key) { return sidebarNavigation.branchState(key) }
    readonly property string currentBranch:openDockBranch||dockKey(activeToolDescriptor)
    readonly property var allFamilyMembers: {
        const representative=canvas.tools.find(t=>currentBranch==="tool:"+t.id||
            (t.group&&currentBranch==="group:"+t.group.id))
        return representative?dockMembers(representative):[]
    }
    readonly property var familyGeometryModes:ToolLabels.geometryModes(allFamilyMembers)
    readonly property var familyMembers:familyGeometryModes.length>1
        ? allFamilyMembers.filter(t=>ToolLabels.geometry(t)===geometryMode) : allFamilyMembers
    readonly property bool familyAvailable:allFamilyMembers.length>1&&sidebarHost.hasToolLayouts
    readonly property real familyInset:familyAvailable?familyRailWidth:0
    readonly property bool inspectorAvailable:sidebarHost.hasToolLayouts&&supportsSidebar(activeToolDescriptor)&&!!activeToolDescriptor.menu&&
        (dockKey(activeToolDescriptor)===currentBranch||currentBranch==="shortcut:"+activeToolDescriptor.id)
    readonly property real sidebarCapacity:Math.max(0,width-compactRailWidth-Math.min(180,Math.max(96,width*0.32)))
    readonly property var sidebarLayouts:SidebarLayout.compose(
        sidebarUtility ? [sidebarUtility.layouts] : [
            familyAvailable ? sidebarHost.familyLayouts : [],
            inspectorAvailable ? sidebarHost.settingsLayouts : []
        ])
    readonly property var sidebarPresentation:sidebarNavigation.presentation
    readonly property real sidebarExtent:sidebarPresentation.minimum
    readonly property var displayedSidebar:sidebarResizing&&(!sidebarUtility||sidebarUtility.responsiveResize)
        ? sidebarNavigation.dragPresentation : sidebarPresentation
    readonly property real displayedSidebarExtent:displayedSidebar.minimum
    readonly property bool familyVisible:!sidebarUtility&&familyAvailable&&displayedSidebarExtent>=familyInset
    readonly property bool settingsVisible:!sidebarUtility&&(displayedSidebar.mode==="quick"||displayedSidebar.mode==="full")
    readonly property bool fullSettings:settingsVisible&&displayedSidebar.mode==="full"
    // A selected-object panel is an opt-in sidebar capability, not a
    // special case for wireframes. It reuses the normal settings mount.
    readonly property bool contextualInspector: (activeToolDescriptor?.surfaces||[])
        .includes("canvas.surface.selection-inspector")
    readonly property bool inspectorShown: fullSettings || (settingsVisible && contextualInspector)
    property string inspectorSelection: ""
    onInspectorShownChanged:syncToolSettings()
    // Leaving Full during the drag hides the mounted controls without
    // transferring focus off the grip or rebuilding the inspector.
    onSidebarResizingChanged:if(!sidebarResizing&&!inspectorShown)syncToolSettings()
    function followInspectorSelection() {
        if (!contextualInspector) {inspectorSelection="";return}
        const row=quickMenu.rows_panel?.rows?.find(item=>item.selected)
        const key=row ? JSON.stringify([canvas.tool,row.primary]) : ""
        if(key===inspectorSelection)return
        inspectorSelection=key
        if(key && !settingsVisible && !sidebarUtility){
            openDockBranch=dockKey(activeToolDescriptor)
            requestSidebar("quick")
        }
        if(key && settings.dockMode)settings.resetScroll()
    }
    function resizeSidebar(width) { sidebarNavigation.resizeTo(width) }
    function finishSidebarResize(width, dragged) {
        if(sidebarNavigation.settle(width,dragged)===0 && sidebarUtility){sidebarUtility.close();sidebarSpan=0}
        canvas.forceActiveFocus()
    }
    function requestSidebar(mode) { sidebarNavigation.request(mode) }
    function rememberVariant(t) {
        if(t?.variant && branchState("variant:"+t.variant.family).tool!==t.id)
            sidebarNavigation.remember("variant:"+t.variant.family,{tool:t.id})
    }
    function preferredVariant(t){
        if(!t?.variant||t.directShortcut)return t
        const remembered=branchState("variant:"+t.variant.family).tool
        return variantTools(t.id).find(x=>x.id===remembered)||t
    }
    function activateDockMember(t) {
        if(!t || !t.gesture)return
        rememberVariant(t)
        dockActivating=true
        if(canvas.tool!==t.id)canvas.activate(t.id)
        dockActivating=false
        if(canvas.tool===t.id){
            geometryMode=geometryModeFor(t)
            rememberDockTool(activeToolDescriptor)
        }
    }
    function rememberDockTool(t) {
        const key=dockKey(t)
        if(key&&branchState(key).tool!==t.id)sidebarNavigation.remember(key,{tool:t.id})
    }
    function recalledDockMember(t,state) {
        const key=dockKey(t)
        if(!state.tool||!key.startsWith("group:"))return null
        const member=canvas.tools.find(x=>x.id===state.tool)
        // Hidden presets can still be selected deliberately via search or a
        // shortcut. Restore those just like any other remembered family member.
        return member?.gesture&&!(member.file_input?.length)&&supportsSidebar(member)&&
            dockKey(member)===key ? member : null
    }
    function rememberedMember(t,state) {
        if(t.directShortcut)return t
        const active=activeToolDescriptor
        return active.id&&dockKey(active)===dockKey(t) ? active
            : recalledDockMember(t,state)||t
    }
    function closeSidebarUtility() { if(sidebarUtility)sidebarUtility.close() }
    function selectDockRoot(t) {
        closeSidebarUtility()
        if(!t.gesture || (t.file_input && t.file_input.length)){openTool(t);return}
        const key=dockKey(t)
        if(dockMembers(t).length>1){
            const member=dockKey(activeToolDescriptor)!==key ? recalledDockMember(t,branchState(key)) : null
            const close=!member&&openDockBranch===key&&familyVisible
            if(member)activateDockMember(member)
            sidebarNavigation.selectFamily(key,close,familyRailWidth)
        }else{
            activateDockMember(t)
            sidebarNavigation.selectRoot(key,!!t.menu)
        }
        syncToolSettings()
        canvas.forceActiveFocus()
    }
    function selectDockLeaf(t) {
        if(t.file_input && t.file_input.length){openTool(t);return}
        const keepFull=fullSettings
        const key=dockKey(t)
        activateDockMember(t)
        sidebarNavigation.selectMember(key,!!t.menu,keepFull)
        syncToolSettings()
        canvas.forceActiveFocus()
    }
    function toggleDockSettings(t, fromRoot, toggle) {
        if(!t.gesture || (t.file_input && t.file_input.length))return
        const key=dockKey(t)
        const member=fromRoot?rememberedMember(t,branchState(key)):t
        if(!member.menu)return
        const fold=toggle&&settingsVisible&&canvas.tool===member.id
        closeSidebarUtility()
        activateDockMember(member)
        sidebarNavigation.toggleSettings(key,fold,familyInset)
        syncToolSettings()
        canvas.forceActiveFocus()
    }
    function dockInward(dx) { return dockX>0.5?-dx:dx }
    function followExternalTool() {
        if(dockActivating)return
        const t=canvas.tools.find(x=>x.id===canvas.tool)
        if(!t)return
        rememberVariant(t)
        geometryMode=geometryModeFor(t)
        const layer=sidebarUtility?"":sidebarPresentation.mode
        const key=dockKey(t)
        rememberDockTool(t)
        sidebarNavigation.followTool(key,layer,!!t.menu,familyInset)
        syncToolSettings()
    }
    function syncToolSettings() {
        if(!preferencesReady||!settings)return
        const wanted=inspectorShown&&canvas.tool
        if(!wanted){
            if(settings.dockMode && settings.opened && !sidebarResizing)settings.close()
            return
        }
        settings.dockMode=true
        settings.toolId=canvas.tool
        settings.menuData=menuWithVariants(canvas.tool)
        if(!settings.opened)settings.open()
    }
    function refreshFullSettings() {
        if(inspectorShown && settings.toolId===canvas.tool)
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
    readonly property var systemSwatchPalette:Colors.systemSwatches(systemDark)
    // An empty selection means contributed tool presets. Only the reserved
    // system selection follows the OS; old saved names remain explicit.
    property string activePaletteName:Colors.defaultSwatches
    readonly property var paletteChoices:[
        {label:qsTr("Tool presets"),key:""},
        {label:qsTr("System · %1").arg(systemSwatchPalette.label),
            shortLabel:qsTr("System · %1").arg(systemDark?qsTr("Mocha"):qsTr("Latte")),key:Colors.defaultSwatches}
    ].concat(namedPalettes.map(p=>({label:p.name,key:p.name})),builtInPaletteChoices)
    // Keep an old custom name valid even if it used our newly reserved prefix.
    readonly property var builtInPaletteChoices:Colors.builtInSwatches.map(p=>{
        let key=p.key
        while(namedPalettes.some(custom=>custom.name===key))key="@"+key
        return {key:key,label:p.label,shortLabel:p.label.slice("Catppuccin ".length),colors:p.colors}
    })
    function paletteEntries(parameter,name=undefined) {
        if(name===undefined){
            if(!parameter)return []
            name=activePaletteName
        }
        const builtIn=name===Colors.defaultSwatches?systemSwatchPalette:
            builtInPaletteChoices.find(p=>p.key===name)
        if(builtIn)return builtIn.colors.map(c=>[c,parsePaintHex(c)])
        const palette=namedPalettes.find(p=>p.name===name)
        return palette ? palette.colors.map(c=>[root.hex(c),c]) : (parameter?.kind.choices||[])
    }
    function selectSwatchPalette(name) {
        if(activePaletteName===name)return
        activePaletteName=name
        canvas.setUiPreference("activePaletteName",name)
    }
    function savePalettes(palettes,name) {
        namedPalettes=palettes
        activePaletteName=name
        canvas.setUiPreference("namedPalettes",JSON.stringify(palettes))
        canvas.setUiPreference("activePaletteName",name)
        if(themePaletteName && !themePalettes.some(p=>p.name===themePaletteName))selectThemePalette("")
    }
    function paletteNameAvailable(name) {
        const key=name.trim()
        return key.length>0 && key!==Colors.defaultSwatches &&
            !Colors.builtInSwatches.some(p=>p.key===key) && !builtInPaletteChoices.some(p=>p.key===key) &&
            !namedPalettes.some(p=>p.name===key)
    }
    function createPalette(name,colors) {
        name=name.trim()
        if(!paletteNameAvailable(name))return false
        savePalettes(namedPalettes.concat([{name:name,colors:colors.map(c=>Array.from(c))}]),name)
        return true
    }
    function replacePalette(name,colors) {
        savePalettes(namedPalettes.map(p=>p.name===name?Object.assign({},p,{colors:colors}):p),activePaletteName)
    }
    function renamePalette(oldName,newName) {
        if(!paletteNameAvailable(newName))return
        const wasTheme=themePaletteName===oldName
        savePalettes(namedPalettes.map(p=>p.name===oldName?Object.assign({},p,{name:newName}):p),newName)
        if(wasTheme)selectThemePalette(newName)
    }
    function setPaletteTheme(name,appearance) {
        if(appearance && !Colors.hasTheme({appearance:appearance}))return
        savePalettes(namedPalettes.map(p=>{
            if(p.name!==name)return p
            let updated=Object.assign({},p)
            if(appearance)updated.appearance=appearance
            else delete updated.appearance
            return updated
        }),activePaletteName)
    }
    readonly property var documentSlots:canvas.documentPaint.slots||({})
    readonly property var documentSlotKeys:Object.keys(documentSlots)
    function documentSlot(key) {
        return Object.prototype.hasOwnProperty.call(documentSlots,key)?documentSlots[key]:null
    }
    function resolvedBrushColor(values,key) {
        const slot=values&&key==="color"?documentSlot(values.color_slot||""):null
        return slot?slot.rgb:values?values[key]:null
    }
    function paintDraft() {
        return JSON.parse(JSON.stringify(canvas.documentPaint.catalog||{presets:{},active:null,paper:null}))
    }
    function parsePaintHex(value) {
        return [parseInt(value.slice(1,3),16),parseInt(value.slice(3,5),16),parseInt(value.slice(5,7),16)]
    }
    function primaryColorParameter(menu) {
        let parameters=menu && menu.panel ? menu.panel.parameters : []
        return parameters.find(p=>p.kind.type==="color" && p.key==="color")
            || parameters.find(p=>p.kind.type==="color") || null
    }
    function toolColor(id, revision) {
        let menu=canvas.menu(id)
        let p=primaryColorParameter(menu)
        return p ? root.resolvedBrushColor(menu.panel.values,p.key) : null
    }
    readonly property var activeToolDescriptor:canvas.tools.find(t=>t.id===canvas.tool)||({})
    readonly property var activeColorParameter:primaryColorParameter(quickMenu)
    readonly property var activeColor:activeColorParameter ? root.resolvedBrushColor(quickMenu.panel.values,activeColorParameter.key) : null
    readonly property string activeColorHex:root.hex(activeColor)
    property var variants: ({})
    property bool preferencesReady: false
    property bool firstDrawing: false
    // ApplicationWindow content is already below the Android status bar.
    readonly property int safeMargin: 8
    // Android supplies only the part of its current system inset that
    // actually overlaps the Qt content. Keep ordinary chrome padding.
    readonly property real safeBottomMargin: 8 + canvas.systemBottomInset
    readonly property real safeHeight:Math.max(0,contentItem.height-safeMargin-safeBottomMargin)
    readonly property var paperStyle: canvas.pagePaperStyle
    readonly property color previewPaper:canvas.effectivePaperColor
    function applyPaperStyle(style, save) {
        if(!canvas.setPaperStyle(style))return false
        if(save)canvas.setUiPreference("paperStyle",JSON.stringify({customColor:style.customColor,color:style.color}))
        return true
    }
    Component.onCompleted: loadPalettePreferences()
    function loadPalettePreferences() {
        const savedPalettes=String(canvas.uiPreference("namedPalettes",""))
        try {
            const parsed=JSON.parse(savedPalettes||"[]")
            namedPalettes=Array.isArray(parsed)?parsed.filter(p=>p && typeof p.name==="string" &&
                p.name!==Colors.defaultSwatches && Array.isArray(p.colors)):[]
        } catch(e) { namedPalettes=[] }
        const savedName=String(canvas.uiPreference("activePaletteName",Colors.defaultSwatches))
        activePaletteName=paletteChoices.some(p=>p.key===savedName)?savedName:Colors.defaultSwatches
        const savedTheme=String(canvas.uiPreference("themePaletteName",""))
        themePaletteName=themePalettes.some(p=>p.name===savedTheme)?savedTheme:""
    }
    function loadPreferences() {
        if (preferencesReady || canvas.tools.length === 0) return
        // The notebook is added to recents after the first successful open.
        firstDrawing=canvas.uiPreference("recentNotebooks",[]).length===0
        pins=canvas.sidebarPins()
        recentColors=JSON.parse(String(canvas.uiPreference("recentColors","[]")))
        variants=JSON.parse(String(canvas.uiPreference("variants","{}")))
        try {
            dockBranches=JSON.parse(String(canvas.uiPreference("dockBranches","{}"))) || ({})
        }
        catch(e) { dockBranches=({}) }
        openDockBranch=""
        sidebarSpan=0
        dockX=Number(canvas.uiPreference("dockX",0))>0.5?1:0
        try {
            const saved=JSON.parse(String(canvas.uiPreference("paperStyle","{}")))
            applyPaperStyle(Object.assign({},paperStyle,{customColor:!!saved.customColor,color:saved.color||paperStyle.color}),false)
        } catch(e) { /* An unreadable preference leaves the default paper intact. */ }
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
        canvas.saveSidebarPins(pins)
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
        if(canvas.tool && !ids.includes(canvas.tool)) ids.push(canvas.tool)
        let seen=new Set()
        return ids.map(id=>{
            const t=canvas.tools.find(t=>t.id===id)
            return t?.variant && pins.includes(id) && !t.variant.group_pin
                ? Object.assign({},t,{directShortcut:true}) : t
        }).filter(t=>{
            if(!supportsSidebar(t))return false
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
        quickPopup.menuData=menuWithVariants(id)
        quickPopup.fromSettings=!!fromSettings
        quickPopup.open()
    }
    // Each input event updates the local thumb immediately. Only the
    // newest value for a property is applied at the next display tick.
    property var pendingParameterValues:({})
    function parameterQueueKey(id,key){return JSON.stringify([id,key])}
    // The size of the text being written or selected follows the slider in the editor.
    function textSizeParameter(id,key){
        return key==="size"&&id===canvas.tool&&(inlineText.editing||inlineText.selectionPrompt!==null)
    }
    function queueParameter(id,key,value){
        pendingParameterValues[parameterQueueKey(id,key)]={id:id,key:key,value:value}
        // Preview text in the native editor but keep one document edit per drag.
        if(textSizeParameter(id,key)){inlineText.previewSize=value; return}
        // Changing sides can switch tools. Wait until pointer release.
        if(key!==polygonSidesKey&&!parameterFrameTimer.running)parameterFrameTimer.start()
    }
    function flushParameter(id,key){
        const k=parameterQueueKey(id,key),entry=pendingParameterValues[k]
        if(entry){delete pendingParameterValues[k];applyParameter(entry.id,entry.key,entry.value)}
    }
    function discardParameter(id,key){
        delete pendingParameterValues[parameterQueueKey(id,key)]
    }
    function flushParameters(){
        const queued=pendingParameterValues
        pendingParameterValues={}
        for(const k in queued){
            const entry=queued[k]
            if(entry.key===polygonSidesKey||textSizeParameter(entry.id,entry.key))pendingParameterValues[k]=entry
            else applyParameter(entry.id,entry.key,entry.value)
        }
    }
    Timer{id:parameterFrameTimer;interval:16;repeat:false;onTriggered:root.flushParameters()}
    function activateVariant(id,next,n) {
        const sides=next.variant.polygon?.sides
        if(sides&&sides[0]!==sides[1]&&!canvas.setParameter(next.id,nativePolygonSidesKey,n))return false
        if(canvas.tool!==next.id){
            if (next.id!==id && next.variant.shared_parameters?.length) {
                const from=canvas.menu(id).panel?.values || {}
                const to=canvas.menu(next.id).panel?.values || {}
                for(const key of next.variant.shared_parameters) {
                    if(from[key]!==undefined && to[key]!==undefined && JSON.stringify(from[key])!==JSON.stringify(to[key]) &&
                       !canvas.setParameter(next.id,key,from[key]))return false
                }
            }
            canvas.activate(next.id)
            if(settings.opened && settings.toolId===id){
                settings.toolId=next.id
                settings.menuData=menuWithVariants(next.id)
            }
            if(quickPopup.opened&&quickPopup.toolId===id)quickPopup.close()
        }else if(sides){
            const menu=menuWithVariants(next.id)
            if(settings.opened&&settings.toolId===next.id&&!settings.dockMode)settings.menuData=menu
            if(quickPopup.opened&&quickPopup.toolId===next.id)quickPopup.menuData=menu
        }
        return canvas.tool===next.id
    }
    function applyParameter(id,key,value) {
        delete pendingParameterValues[parameterQueueKey(id,key)]
        if(key==="__tool_variant"||key===polygonSidesKey||key.startsWith("__preset_")){
            const tools=variantTools(id)
            const current=tools.find(t=>t.id===id)
            if(!current)return false
            if(key.startsWith("__preset_")){
                const axis=current.variant.axes?.find(a=>a.key===key)
                const next=tools.find(t=>t.id===value)
                return !!next && !!axis?.choices.some(option=>option[1]===value) && activateVariant(id,next)
            }
            if(key==="__tool_variant"){
                if(current.variant.axes?.length)return false
                const n=polygonSides(canvas.menu(id))
                const next=eligibleVariants(tools,n).find(t=>t.id===value)
                return !!next&&activateVariant(id,next,n)
            }
            const n=Number(value),policy=current.variant.polygon
            if(!policy||!Number.isInteger(n)||n<policy.limits[0]||n>policy.limits[1])return false
            if(allowsPolygonSides(current,n))return activateVariant(id,current,n)
            const target=policy.side_fallbacks.find(entry=>entry[0]===n)?.[1]||policy.default_fallback
            const next=eligibleVariants(tools,n).find(t=>t.id===target)
            return !!next&&activateVariant(id,next,n)
        }
        const applied=canvas.setParameter(id,key,value)
        if (textSizeParameter(id,key)){inlineText.previewSize=NaN}
        if (!applied) return false
        // toolSettingsChanged has already synchronously refreshed the
        // active menu. Reuse it instead of rebuilding the radial catalog.
        let menu=id===canvas.tool?quickMenu:menuWithVariants(id)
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
        settings.toolId=t.id; settings.menuData=menuWithVariants(t.id); settings.open()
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
    // Shared application chrome; tool and mode glyphs stay plugin-owned.
    QtObject {
        id:glyphs
        readonly property string notebook:"M 7 19 V 5 Q 7 3 9 3 H 18 Q 20 3 20 5 V 19 Q 20 21 18 21 H 9 Q 7 21 7 19 Z M 4 7 H 9 M 4 12 H 9 M 4 17 H 9 M 11 8 H 16 M 11 12 H 16 M 11 16 H 14"
        readonly property string folder:"M 4 5 H 9 L 11 7 H 20 Q 21 7 21 8 V 18 Q 21 19 20 19 H 4 Q 3 19 3 18 V 6 Q 3 5 4 5 Z"
        readonly property string allTools:"M 5 4 H 9 Q 10 4 10 5 V 9 Q 10 10 9 10 H 5 Q 4 10 4 9 V 5 Q 4 4 5 4 Z M 15 4 H 19 Q 20 4 20 5 V 9 Q 20 10 19 10 H 15 Q 14 10 14 9 V 5 Q 14 4 15 4 Z M 5 14 H 9 Q 10 14 10 15 V 19 Q 10 20 9 20 H 5 Q 4 20 4 19 V 15 Q 4 14 5 14 Z M 15 14 H 19 Q 20 14 20 15 V 19 Q 20 20 19 20 H 15 Q 14 20 14 19 V 15 Q 14 14 15 14 Z"
        readonly property string palette:"M 12 3 C 7 3 3 7 3 12 S 7 21 12 21 H 13 C 15 21 16 19 14.5 17.8 C 13.4 16.8 14.1 15 15.5 15 H 18 C 20 15 21 13.5 21 12 C 21 7 17 3 12 3 Z M 7.4 12 H 7.6 M 9.4 7.6 H 9.6 M 14.4 7.6 H 14.6 M 17.4 11 H 17.6"
        readonly property string panHand:"M 8 13.5 V 6 A 1.5 1.5 0 0 1 11 6 V 10 M 11 10 V 4.5 A 1.5 1.5 0 0 1 14 4.5 V 10.5 V 6 A 1.5 1.5 0 0 1 17 6 V 11 V 8.5 A 1.5 1.5 0 0 1 20 8.5 V 14.5 C 20 18.5 17 21 13.5 21 C 10.5 21 8.5 19.5 6.5 17 L 4 14 A 1.5 1.5 0 0 1 6.1 11.9 L 8 13.5"
        readonly property string undo:"M 9 5 L 4 10 L 9 15 M 4 10 H 14 Q 20 10 20 16 V 18"
        readonly property string redo:"M 15 5 L 20 10 L 15 15 M 20 10 H 10 Q 4 10 4 16 V 18"
        readonly property string smallDown:"M 7.5 10 L 12 14.5 L 16.5 10"
        readonly property string check:"M 5.5 12 L 10 16.5 L 19 7.5"
        readonly property string chevronLeft:"M 14.5 6.5 L 9 12 L 14.5 17.5"
        readonly property string chevronRight:"M 9.5 6.5 L 15 12 L 9.5 17.5"
        readonly property string chevronUp:"M 6.5 14.5 L 12 9 L 17.5 14.5"
        readonly property string close:"M 6.5 6.5 L 17.5 17.5 M 17.5 6.5 L 6.5 17.5"
        readonly property string bookmark:"M 7 4 H 17 Q 18 4 18 5 V 20 L 12 16 L 6 20 V 5 Q 6 4 7 4 Z"
        readonly property string pushPin:"M 8 4 H 16 M 9 4 V 10 L 6.5 13 V 14.5 H 17.5 V 13 L 15 10 V 4 M 12 14.5 V 20.5"
        readonly property string addSmall:"M 12 5.5 V 18.5 M 5.5 12 H 18.5"
        readonly property string adjustments:"M 4 6 H 9 M 13 6 H 20 M 11 4 V 8 M 4 12 H 14 M 18 12 H 20 M 16 10 V 14 M 4 18 H 7 M 11 18 H 20 M 9 16 V 20"
        readonly property string arrowRight:"M 4.5 12 H 19.5 M 14 6.5 L 19.5 12 L 14 17.5"
        readonly property string add:"M 12 4.5 V 19.5 M 4.5 12 H 19.5"
        readonly property string chevronDown:"M 6.5 9.5 L 12 15 L 17.5 9.5"
        readonly property string arrowUp:"M 12 19.5 V 4.5 M 6.5 10 L 12 4.5 L 17.5 10"
        readonly property string arrowDown:"M 12 4.5 V 19.5 M 6.5 14 L 12 19.5 L 17.5 14"
        readonly property string save:"M 5 4 H 17 L 20 7 V 20 H 4 V 4 Z M 8 4 V 10 H 16 V 4 M 8 20 V 14 H 16 V 20"
        readonly property string share:"M 6 12 V 20 H 18 V 12 M 12 15 V 4 M 8 8 L 12 4 L 16 8"
        readonly property string more:"M 6 12 H 6.5 M 11.75 12 H 12.25 M 17.5 12 H 18"
        readonly property string reorder:"M 9 6 H 9.2 M 15 6 H 15.2 M 9 12 H 9.2 M 15 12 H 15.2 M 9 18 H 9.2 M 15 18 H 15.2"
        readonly property string search:"M 17 10 A 7 7 0 1 1 3 10 A 7 7 0 1 1 17 10 M 15 15 L 21 21"
        readonly property string filter:"M 4 6 H 20 M 7 12 H 17 M 10 18 H 14"
        readonly property string download:"M 12 3 V 16 M 6 10 L 12 16 L 18 10 M 4 21 H 20"
    }
    component ToolGlyph: CanvasToolIcon { theme:root }

    // Plugin-provided semantic help, usable by hover or a touch tap.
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
                if(preview.frame!==undefined || track.signature===entry.signature){
                    track.setPreviewFrame(preview.frame)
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
    component SettingField: CanvasSettingField {
        surface:root.uiContainer
        outline:root.uiOutline
        focusOutline:root.uiFocus
        muted:root.uiOnSurfaceVariant
        foreground:root.uiOnSurface
        targetHeight:root.touchTarget
    }
    // Use the same card for plugin-provided method and variant choices.
    // Labels determine row height; a narrow panel never trades a name for “…”.
    component SettingOptionCard: ToolButton {
        id:optionCard
        required property var presentation
        property string glyphObjectName:""
        Layout.fillWidth:true
        Layout.fillHeight:true
        Layout.minimumWidth:root.touchTarget
        Layout.preferredWidth:1
        Layout.minimumHeight:72
        Layout.preferredHeight:Math.max(72, contentItem.implicitHeight+topPadding+bottomPadding)
        padding:6
        topInset:0
        bottomInset:0
        Accessible.name:text
        Accessible.checkable:true
        Accessible.checked:checked
        ToolTip.visible:hovered
        ToolTip.text:text
        background:Rectangle {
            radius:8
            color:optionCard.checked?root.uiSelected:optionCard.down||optionCard.hovered?root.uiContainer:"transparent"
            border.color:optionCard.checked||optionCard.visualFocus?root.uiPrimary:root.uiOutline
            border.width:optionCard.checked||optionCard.visualFocus?2:1
        }
        contentItem:ColumnLayout {
            spacing:SettingGap.related
            ChoiceGlyph {
                objectName:optionCard.glyphObjectName
                Layout.alignment:Qt.AlignHCenter
                Layout.preferredWidth:32
                Layout.preferredHeight:32
                presentation:optionCard.presentation
            }
            Label {
                Layout.fillWidth:true
                Layout.minimumWidth:0
                text:optionCard.text
                horizontalAlignment:Text.AlignHCenter
                wrapMode:Text.Wrap
                font.pixelSize:12
                color:root.uiOnSurface
            }
        }
    }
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
    component PreviewTrack: CanvasStrokePreview { services:root }

    component SemanticTrack: CanvasSemanticTrack { services:root }

    // All contributed choice/gesture icons share the same cached asset source.
    component ChoiceGlyph: CanvasChoiceIcon {}

    // Qt ScrollView flicks with touch and still handles wheel/trackpad
    // input. Tablet events are separate: only a pen drag adds scrolling.
    component PenScroll: CanvasPenScroll {}

    // Route a tablet's horizontal drag to a horizontal slider instead of
    // using the synthesized mouse stream or the panel's vertical scroll.
    component StylusSlider: CanvasStylusSlider {}

    component SidebarScrollView: CanvasScrollView {}

    component SidebarFlickable: CanvasFlickable {}

    component SidebarListView: CanvasListView {}

    component IconButton: CanvasRailButton { services:root }

    // A native tablet tap is not guaranteed to synthesize a mouse click.
    // Share native pen activation for notebook controls without stealing a drag.
    component NotebookIconButton: IconButton {
        id:notebookButton
        property int penTapPolicy:TapHandler.ReleaseWithinBounds
        TapHandler {
            acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
            acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
            gesturePolicy:notebookButton.penTapPolicy
            enabled:notebookButton.enabled
            onTapped:notebookButton.clicked()
        }
    }
    component NotebookTurnButton: NotebookIconButton {
        required property int delta
        glyph:delta<0?glyphs.chevronLeft:glyphs.chevronRight
        label:delta<0?qsTr("Previous page"):qsTr("Next page")
        enabled:pagePicker.canJump&&(delta<0?pagePicker.index>0:pagePicker.index+1<pagePicker.pages.length)
        onClicked:pagePicker.step(delta)
    }

    property var quickMenu: ({})
    readonly property var quickValues: quickMenu.panel?.values ?? ({})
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
    function parameterVisible(p,values) {
        if(!p.visible_when)return true
        const current=values[p.visible_when[0]],expected=p.visible_when[1]
        return current===expected||(expected&&typeof expected==="object"&&
            typeof expected.length==="number"&&Array.from(expected).includes(current))
    }
    function refreshQuick() {
        quickMenu=canvas.tool ? menuWithVariants(canvas.tool) : ({})
        // The dock popover remains scalar/choice-only; ranges are available
        // in full settings and in the radial wheel.
        const panel=quickMenu.panel
        let descriptors=panel?panel.parameters.filter(p=>p.quick && p.kind.type!=="range"
            && parameterVisible(p,panel.values)
            && (!activeColorParameter || p.key!==activeColorParameter.key)):[]
        if(JSON.stringify(descriptors)!==JSON.stringify(quickParameters))quickParameters=descriptors
        followInspectorSelection()
    }
    // Numeric controls share one mapping. Presets are drag stops, not
    // validators: exact text entry and existing document values stay valid.
    function sliderFraction(p, value) {
        const kind=p.kind||{},lo=Number(kind.min ?? 0),hi=Number(kind.max ?? 1)
        if(hi<=lo)return 0
        const n=Number(value)
        const v=Number.isFinite(n)?Math.max(lo,Math.min(hi,n)):lo
        return p.logarithmic&&lo>0?Math.log(v/lo)/Math.log(hi/lo):(v-lo)/(hi-lo)
    }
    function sliderStops(p) {
        const kind=p.kind||{}
        if(kind.type!=="number")return []
        const lo=Number(kind.min),hi=Number(kind.max)
        const stops=(kind.choices||[]).map(Number).filter(x=>Number.isFinite(x)&&x>=lo&&x<=hi&&(!p.integer||Number.isInteger(x)))
        if(stops.length)return [...new Set(stops)].sort((a,b)=>a-b)
        if(p.snap_marks)return (p.marks||[]).map(mark=>Number(mark[0]))
        if(p.integer&&Math.floor(hi)-Math.ceil(lo)<12)
            return Array.from({length:Math.max(0,Math.floor(hi)-Math.ceil(lo)+1)},(_,i)=>Math.ceil(lo)+i)
        return []
    }
    function sliderValue(p, fraction) {
        const kind=p.kind||{},lo=Number(kind.min ?? 0),hi=Number(kind.max ?? 1)
        const t=Math.max(0,Math.min(1,fraction))
        const v=t===0?lo:t===1?hi:p.logarithmic&&lo>0?lo*Math.pow(hi/lo,t):lo+(hi-lo)*t
        if(p.integer)return Math.max(Math.ceil(lo),Math.min(Math.floor(hi),Math.round(v)))
        if(p.snap_marks){
            // A small magnet around each tick, without discretizing the slider.
            const stops=(p.marks||[]).map(mark=>({value:Number(mark[0]),at:sliderFraction(p,mark[0])}))
            for(const stop of stops){
                const neighbor=stops.reduce((gap,other)=>other===stop?gap:Math.min(gap,Math.abs(other.at-stop.at)),Infinity)
                if(Math.abs(stop.at-t)<=Math.min(.027,neighbor/3))return stop.value
            }
        }
        let closest=v,distance=Infinity
        for(const candidate of kind.choices||[]){
            const stop=Number(candidate)
            if(!Number.isFinite(stop)||stop<lo||stop>hi)continue
            const d=Math.abs(sliderFraction(p,stop)-t)
            if(d<distance||(d===distance&&stop<closest)){closest=stop;distance=d}
        }
        return closest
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
        let i=root.choiceIndex(p,quickValues[p.key])
        let n=p.kind.choices.length
        root.applyParameter(canvas.tool,p.key,p.kind.choices[(i+delta+n)%n][1])
    }
    function isToggle(p) {
        let choices=p.kind.type==="choice" ? p.kind.choices : []
        return choices.length===2 && choices.some(c=>c[0]==="On" && c[1]===true)
            && choices.some(c=>c[0]==="Off" && c[1]===false)
    }
    function quickLabel(p, draft) {
        return parameterLabel(p,draft === undefined ? quickValues[p.key] : draft)
    }
    Connections {
        target: canvas
        function onHistoryAvailabilityChanged() { if (canvas.canUndo) root.firstDrawing=false }
        function onFingerDrawChanged() { root.firstDrawing=false }
        function onToolsChanged() { root.previewContext++;root.loadPreferences();root.refreshDockModel();root.colorRevision++ }
        function onParameterPreviewsReady(results,valid){root.finishPreviewBatch(results,valid)}
        function onToolChanged() {
            inlineText.previewSize=NaN
            toolPopupHost.dismiss()
            root.followExternalTool()
            root.refreshDockModel()
            root.refreshQuick()
            // Reconcile after the active descriptor and visible branch bindings settle.
            Qt.callLater(root.syncToolSettings)
        }
        function onToolSettingsChanged() { root.colorRevision++;root.refreshQuick();root.refreshFullSettings() }
        function onDocumentPaintChanged(){root.previewContext++;root.colorRevision++;root.refreshQuick();root.refreshFullSettings()}
        function onInteractionChanged() {
            root.refreshQuick()
            const tool=canvas.tool, prompt=canvas.interaction.prompt
            if (prompt?.input && inlineText.editing && inlineText.tool===tool)
                inlineText.prompt=prompt
            if (prompt?.input && !inlineText.editing)
                Qt.callLater(()=>{if(canvas.tool===tool && canvas.interaction.prompt?.input && !inlineText.editing)
                    inlineText.begin(tool,canvas.interaction.prompt,canvas.interaction.cancel)})
        }
        function onInlineEditCommitRequested() { if (inlineText.editing) inlineText.finish(false) }
        // Inspector actions may target the current selection even when the
        // main interaction hint and parameter values did not change.
        function onToolMenuContextChanged() {
            if(root.contextualInspector||(root.fullSettings&&settings.menuData.rows_panel)){
                root.refreshQuick()
                root.refreshFullSettings()
            }
            // Utility row panels can stay open alongside a different active
            // canvas tool. Their data follows the current editing context too.
            if(settings.opened&&settings.toolId!==canvas.tool&&settings.menuData.rows_panel)
                settings.menuData=root.menuWithVariants(settings.toolId)
        }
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
        const modes=ToolLabels.geometryModes(canvas.tools)
        const mode=modes.length===1 ? modes[0] : geometryMode
        const matches=canvas.tools.filter(t=>{
            const category=t.group?t.group.label:"Other"
            if(term)return ToolLabels.matches(t,term)
            if(toolGroup==="All")return true
            return category===toolGroup&&(!ToolLabels.geometry(t)||ToolLabels.geometry(t)===mode)
        })
        return term ? matches : groupedTools(matches)
    }
    function openLibrary() {
        let active=canvas.tools.find(t=>t.id===canvas.tool)
        toolGroup=active && active.group ? active.group.label : "All"
        toolLibrary.query=""
        toolLibrary.open()
    }
    function openTool(t,anchor) {
        if (t.file_input && t.file_input.length) {
            mediaDialog.importTool = t
            mediaDialog.open()
        } else if (t.menu && t.gesture && canvas.tool === t.id && anchor) {
            root.openToolOptions(t,anchor)
        } else if (t.menu && !t.gesture) {
            root.openSettings(t)
        } else { canvas.activate(t.id); canvas.forceActiveFocus() }
    }
    Material.theme: root.darkChrome?Material.Dark:Material.Light
    Material.accent:root.uiPrimary
    Material.primary:root.uiPrimary
    Material.foreground:root.uiOnSurface
    Material.background:root.uiSurface
    function applyPasteChoice(choice,at) {
        const result=choice.clipboardSlot
            ? framePresenters.invokeClipboard(choice.clipboardSlot,choice.input,at)
            : canvas.actionResult(choice.clipboardTool,choice.input)
        if(result?.error) {root.exportNotice=result.error;exportNoticeTimer.restart()}
    }
    function pasteOnCanvas(tool) {
        const area=visibleViewArea()
        const mouse=canvasHover.point.position
        const at=canvasHover.hovered&&mouse.x>=area.x&&mouse.x<=area.x+area.width&&
            mouse.y>=area.y&&mouse.y<=area.y+area.height
            ? mouse : Qt.point(area.x+area.width/2,area.y+area.height/2)
        const external=framePresenters.clipboardSections().reduce((rows,s)=>rows.concat(s.menu.choices),[])
        const local=canvas.clipboardObjectChoices(tool,at).map(row=>
            Object.assign({},row,{label:external.length ? qsTr("Paste Canvas objects") : row.label}))
        const choices=external.concat(local)
        if(choices.length===1)applyPasteChoice(choices[0],at)
        else if(choices.length>1)contextBubble.openAt([{menu:{title:qsTr("Paste"),choices}}],at)
        else {root.exportNotice=qsTr("Clipboard has no supported Canvas content.");exportNoticeTimer.restart()}
        if(choices.length<2)framePresenters.releaseClipboardSnapshot()
    }
    CanvasSurface {
        id: canvas
        objectName: "canvasSurface"
        HoverHandler {
            id:canvasHover
            acceptedDevices:PointerDevice.Mouse|PointerDevice.TouchPad
        }
        extensionPasteHandler:function(tool){root.pasteOnCanvas(tool)}
        onNotebookPageSwiped:{
            if(pagePicker.opened)pagePicker.revealActivePage()
            pageTurnNoticeTimer.restart()
        }
        onNotebookAddPageRequested:pageSize.begin(true)
        paletteDrawingDefaults: ({
            paper:root.themeRoles.paper||root.themeRoles.surface,
            pencil:root.themeRoles.pencil||root.themeRoles.text,
            pasteboard:root.uiPasteboard
        })
        inputExclusion: dock
        secondaryInputExclusion: root.inspectorShown ? settings : null
        auxiliaryInputExclusion:interactionStrip
        extensionInputHitTest:function(x,y){
            // The outer grip straddles the dock. Its canvas-side half
            // must claim pen contact before CanvasItem treats it as ink.
            return dock.edgeGripContainsScene(x,y)||framePresenters.interceptsSceneInput(Qt.point(x,y))
        }
        extensionContextProvider:framePresenters.hasContextActions
            ? function(x,y,selected,allowCreation){return framePresenters.clipboardSections().concat(framePresenters.contextSections(Qt.point(x,y),selected,allowCreation))} : undefined
        extensionDestinationHandler:function(provider,schema,target,area,checkOnly){
            return framePresenters.resolveDestination(provider,schema,target,area,checkOnly)
        }
        inlineInputExclusion:inlineText.editing ? inlineText : null
        inlineHiddenObject:inlineText.visible ? inlineText.displayed?.object || "" : ""
        Accessible.role: Accessible.Pane
        Accessible.name: "Drawing surface"
        Accessible.description:pagePicker.pages.length>1 ? qsTr("Page Up and Page Down move between notebook pages.") : ""
        enabled: !openDialog.visible && !notebookCopyFile.visible && !diagnosticSave.visible && !diagnosticConsent.opened && !diagnosticDiscard.opened && !contextBubble.opened && !pageActions.opened && !pageFilters.opened && !mediaDialog.visible && !framePresenters.dialogVisible && !rowAction.opened && !advancedColor.opened && !toolPopupHost.opened && !exportFile.visible && !root.framingExport && !newNotebook.opened && !renamePage.opened && !paperSnapMenu.opened && !paperSettings.opened
        focus: true
        // Use the focused drawing surface, not a window shortcut: text
        // fields and tool bindings keep their own keyboard behavior.
        Keys.priority:Keys.AfterItem
        Keys.onPressed:event=>{
            if(event.modifiers!==Qt.NoModifier ||
               (event.key!==Qt.Key_PageUp && event.key!==Qt.Key_PageDown))return
            if(!event.isAutoRepeat && pagePicker.step(event.key===Qt.Key_PageUp ? -1 : 1)){
                pageTurnNoticeTimer.restart()
                event.accepted=true
            }
        }
        toolPopupCapability:toolPopupHost.capability
        onToolPopupRequested:(tool,position)=>toolPopupHost.present(tool,position)
        onContextRequested: (sections, position) => {
            const direct=sections.find(section=>!!section.open_settings)
            if(direct){
                if(canvas.action(direct.tool,direct.open_settings)){
                    if(direct.tool===canvas.tool){
                        root.requestSidebar("full")
                        root.syncToolSettings()
                    }
                    if(!root.fullSettings||direct.tool!==canvas.tool)root.openSettings({id:direct.tool})
                }
            }else{
                const frame=sections.reduce((all,s)=>all.concat(s.menu?.choices||[]),[]).find(c=>c.frame)?.frame
                // A frame has dedicated Duplicate/Delete actions. Keep the
                // ordinary selection actions for groups and other objects.
                const filtered=frame ? sections.map(s=>{
                    const list=s.menu?.choices||[]
                    return Object.assign({},s,{menu:Object.assign({},s.menu,{choices:list.filter(c=>{
                        const cmd=c.input
                        if(cmd?.ids?.length!==1||!Number.isSafeInteger(cmd.ids[0])||String(cmd.ids[0])!==frame.id)
                            return true
                        return cmd.context!=="duplicate"&&cmd.context!=="delete"&&
                            (frame.portable!==false||(cmd.context!=="cut"&&cmd.context!=="copy"))
                    })})})
                }).filter(s=>s.menu.choices.length) : sections
                contextBubble.openAt(filtered,position)
            }
        }
        anchors.fill: parent
    }
    CanvasInlineText {
        id:inlineText
        anchors.fill:canvas
        z:5
        surface:canvas
        selectionPrompt:canvas.interaction.prompt?.input ? null : canvas.interaction.prompt || null
        accent:root.uiPrimary
        panel:root.uiSurface
        onEnded:canvas.forceActiveFocus()
    }
    // Frontend services, not a reference to the editor or the shell's
    // private item tree. Both built-in and alternate presenters see these.
    QtObject {
        id:toolPopupServices
        readonly property string geometryMode:root.geometryMode
        function selectGeometryMode(mode){root.selectGeometryMode(mode)}
        readonly property Item contentItem:root.contentItem
        readonly property real width:root.width
        readonly property real height:root.height
        readonly property real safeHeight:root.safeHeight
        readonly property real safeMargin:root.safeMargin
        readonly property real safeBottomMargin:root.safeBottomMargin
        readonly property var themeRoles:root.themeRoles
        readonly property color uiSurface:root.uiSurface
        readonly property color uiContainer:root.uiContainer
        readonly property color uiOutline:root.uiOutline
        readonly property color uiSelected:root.uiSelected
        readonly property color uiFocus:root.uiFocus
        readonly property color uiOnSurface:root.uiOnSurface
        readonly property color uiOnSurfaceVariant:root.uiOnSurfaceVariant
        readonly property color uiPrimary:root.uiPrimary
        readonly property color uiIndicatorTrack:root.uiIndicatorTrack
        readonly property color previewPaper:root.previewPaper
        readonly property int previewContext:root.previewContext
        readonly property int colorRevision:root.colorRevision
        readonly property string activeTool:canvas.tool
        readonly property var tools:canvas.tools.filter(t=>toolPopupHost.supports(t))
        readonly property var documentSlotKeys:root.documentSlotKeys
        function owns(id){return tools.some(t=>t.id===id)}
        function menu(id){return owns(id)?root.menuWithVariants(id):({})}
        function activate(id){if(owns(id))canvas.activate(id)}
        function preferredVariant(tool){return root.preferredVariant(tool)}
        function returnFocus(){if(canvas.enabled)canvas.forceActiveFocus()}
        function applyParameter(id,key,value){return owns(id)&&root.applyParameter(id,key,value)}
        function textSizeParameter(id,key){return root.textSizeParameter(id,key)}
    function queueParameter(id,key,value){if(owns(id))root.queueParameter(id,key,value)}
        function flushParameter(id,key){root.flushParameter(id,key)}
        function discardParameter(id,key){root.discardParameter(id,key)}
        function openParameter(id,p,anchor){if(owns(id))root.openParameter(id,p,anchor,false)}
        function resolvedBrushColor(values,key){return root.resolvedBrushColor(values,key)}
        function paletteEntries(p){return root.paletteEntries(p)}
        function parameterLabel(p,v){return root.parameterLabel(p,v)}
        function choiceIndex(p,v){return root.choiceIndex(p,v)}
        function hex(v){return root.hex(v)}
        function toolColor(id,revision){return owns(id)?root.toolColor(id,revision):null}
        function sliderValue(p,f){return root.sliderValue(p,f)}
        function sliderFraction(p,v){return root.sliderFraction(p,v)}
        function requestPreview(track){if(owns(track.toolId))root.requestPreview(track)}
    }
    ToolPopupPresenterHost {
        id:toolPopupHost
        objectName:"toolPopupPresenterHost"
        entry:root.pluginSlots.popup?.[0]??null
        services:toolPopupServices
    }
    FileDialog {
        id: openDialog
        nameFilters: ["Canvas documents (*.canvas)"]
        onAccepted: { canvas.openNotebookFile(selectedFile); canvas.forceActiveFocus() }
        onRejected: canvas.forceActiveFocus()
    }
    property bool framingExport:false
    property string exportNotice:""
    Timer {id:exportNoticeTimer;interval:4400;onTriggered:root.exportNotice=""}
    Connections {
        target:canvas
        function onPageExportFinished(ok,url){
            root.exportNotice=ok?qsTr("%1 saved").arg(exportFile.formatLabel):""
            if(ok)exportNoticeTimer.restart()
        }
        function onNotebookCopyFinished(ok,url){
            root.exportNotice=ok?qsTr("Editable notebook copy saved"):""
            if(ok)exportNoticeTimer.restart()
        }
    }
    FileDialog {
        id:notebookCopyFile
        objectName:"notebookCopyFileDialog"
        fileMode:FileDialog.SaveFile
        title:qsTr("Save editable notebook copy")
        defaultSuffix:"canvas"
        nameFilters:[qsTr("Canvas notebook (*.canvas)")]
        onAccepted:{
            if(canvas.saveNotebookCopy(selectedFile)){
                exportNoticeTimer.stop()
                root.exportNotice=qsTr("Saving notebook copy…")
            }
            canvas.forceActiveFocus()
        }
        onRejected:canvas.forceActiveFocus()
    }
    FileDialog {
        id:exportFile
        objectName:"pageExportFileDialog"
        fileMode:FileDialog.SaveFile
        property string formatKey:"png"
        property string formatLabel:"PNG"
        property var pageIds:[]
        property rect region:Qt.rect(0,0,0,0)
        property bool includePaper:true
        title:qsTr("Save %1").arg(formatLabel)
        defaultSuffix:formatKey==="jpeg"?"jpg":formatKey
        nameFilters:formatKey==="pdf"?[qsTr("PDF document (*.pdf)")]:
            formatKey==="jpeg"?[qsTr("JPEG image (*.jpg *.jpeg)")]:[qsTr("PNG image (*.png)")]
        onAccepted:{
            if(canvas.exportPages(selectedFile,formatKey,pageIds,region,includePaper)){
                exportNoticeTimer.stop()
                root.exportNotice=qsTr("Exporting…")
            }
            canvas.forceActiveFocus()
        }
        onRejected:{sharePanel.open();canvas.forceActiveFocus()}
    }
    Rectangle {
        id:exportFrameOverlay
        anchors.fill:parent
        visible:root.framingExport
        color:"transparent"
        z:50
        focus:visible
        Keys.onEscapePressed:{root.framingExport=false;sharePanel.open()}
        MouseArea {
            id:exportArea
            objectName:"exportFrameArea"
            anchors.fill:parent
            cursorShape:Qt.CrossCursor
            property point start:Qt.point(0,0)
            onPressed:m=>{start=Qt.point(m.x,m.y)}
            onReleased:m=>{
                if(Math.abs(m.x-start.x)<12||Math.abs(m.y-start.y)<12)return
                const a=mapToItem(canvas,start.x,start.y),b=mapToItem(canvas,m.x,m.y)
                sharePanel.frame=canvas.exportPlane(a.x,a.y,b.x,b.y)
                root.framingExport=false
                sharePanel.open()
            }
        }
        Rectangle{
            visible:exportArea.pressed
            x:Math.min(exportArea.start.x,exportArea.mouseX);y:Math.min(exportArea.start.y,exportArea.mouseY)
            width:Math.abs(exportArea.mouseX-exportArea.start.x);height:Math.abs(exportArea.mouseY-exportArea.start.y)
            color:Qt.rgba(root.uiPrimary.r,root.uiPrimary.g,root.uiPrimary.b,.15)
            border.width:2;border.color:root.uiPrimary
        }
        Pane {
            anchors.top:parent.top;anchors.topMargin:Math.max(10,root.safeMargin);anchors.horizontalCenter:parent.horizontalCenter
            contentItem:RowLayout{
                Label{text:qsTr("Drag a rectangle to export")}
                Button{text:qsTr("Cancel");implicitHeight:root.touchTarget;onClicked:{root.framingExport=false;sharePanel.open()}}
            }
        }
    }
    Pane {
        z:40;visible:root.exportNotice!==""||canvas.pageExportBusy
        anchors.bottom:parent.bottom;anchors.bottomMargin:12;anchors.horizontalCenter:parent.horizontalCenter
        contentItem:Label{text:canvas.pageExportBusy?qsTr("Preparing export…"):root.exportNotice}
    }
    FileDialog {
        id: diagnosticSave
        objectName:"diagnosticSaveFileDialog"
        title:"Save diagnostic recording"
        fileMode:FileDialog.SaveFile
        defaultSuffix:"json"
        nameFilters:["Diagnostic recording (*.json)"]
        onAccepted:{canvas.saveDiagnostic(selectedFile);canvas.forceActiveFocus()}
        onRejected:canvas.forceActiveFocus()
    }
    Dialog {
        id:diagnosticConsent
        objectName:"diagnosticConsentDialog"
        title:"Record a diagnostic?"
        modal:true;anchors.centerIn:parent
        width:Math.min(420,root.width-32)
        standardButtons:Dialog.Ok|Dialog.Cancel
        Label {
            width:parent.width
            wrapMode:Text.WordWrap
            text:"Records your document, tool settings and drawing commands for debugging. The recording stays on this device until you choose to share it. Avoid confidential drawings. Includes pointer input, keyboard commands and diagnostic timing. Some operations cannot yet be replayed."
        }
        onAccepted:{canvas.startDiagnostic();canvas.forceActiveFocus()}
    }
    Dialog {
        id:diagnosticDiscard
        objectName:"diagnosticDiscardDialog"
        title:"Discard unsaved recording?"
        modal:true;anchors.centerIn:parent
        footer:DialogButtonBox {
            Button {
                text:"Cancel"
                DialogButtonBox.buttonRole:DialogButtonBox.RejectRole
            }
            Button {
                objectName:"confirmDiscardDiagnosticButton"
                text:"Discard recording"
                DialogButtonBox.buttonRole:DialogButtonBox.DestructiveRole
                onClicked:{canvas.discardDiagnostic();diagnosticDiscard.close()}
            }
        }
        onClosed:canvas.forceActiveFocus()
    }
    FileDialog {
        id: mediaDialog
        property var importTool
        objectName:"canvasMediaDialog"
        title: importTool?.label ?? qsTr("Import file")
        nameFilters: canvas.importFilters(importTool?.file_input??[])
        onAccepted: {
            if(!importTool||framePresenters.importFile(importTool,selectedFile))return
            canvas.importFile(importTool.id,selectedFile)
            canvas.forceActiveFocus()
        }
        onRejected: canvas.forceActiveFocus()
    }
    property string importNotice:""
    Timer {id:importNoticeTimer;interval:4400;onTriggered:root.importNotice=""}
    Connections {
        target:canvas
        function onFileImportFinished(ok,name){
            if(ok){
                root.importNotice=qsTr("Imported %1").arg(name)
                importNoticeTimer.restart()
            }
        }
    }
    Pane {
        z:40;visible:canvas.fileImportBusy||root.importNotice.length>0
        anchors.bottom:parent.bottom;anchors.bottomMargin:12;anchors.horizontalCenter:parent.horizontalCenter
        contentItem:Label{text:canvas.fileImportBusy?qsTr("Importing file…"):root.importNotice}
    }
    // Full canvas remains stable; edge-anchored chrome excludes its own input.
    readonly property Item dock:sidebarHost.presenter
    readonly property Item settingsSlot:sidebarHost.inspectorMount||unmountedSidebarContent
    readonly property Item sidebarUtilitySlot:sidebarHost.utilityMount||unmountedSidebarContent
    Item {id:unmountedSidebarContent;visible:false}
    QtObject {
        id:sidebarApi
        readonly property real width:sidebarServices.width
        readonly property real height:sidebarServices.height
        readonly property real dockX:sidebarServices.dockX
        readonly property color uiSurface:sidebarServices.uiSurface
        readonly property color uiOnSurface:sidebarServices.uiOnSurface
        readonly property int touchTarget:sidebarServices.touchTarget
        readonly property string activeTool:sidebarServices.activeTool
        readonly property var tools:sidebarServices.tools
        function dockTools(){return sidebarServices.dockTools()}
        function activateTool(id){sidebarServices.activateTool(id)}
        function toolMenu(id){return sidebarServices.toolMenu(id)}
        function invokeToolAction(id,action){return sidebarServices.invokeToolAction(id,action)}
        function returnFocus(){sidebarServices.returnFocus()}
        // Rich rails can reuse this layout controller without making every
        // alternate presenter depend on the built-in rail's layout state.
        readonly property QtObject adaptive:sidebarServices
    }
    QtObject {
        id:sidebarServices
        readonly property real width:root.contentItem.width
        readonly property real height:root.contentItem.height
        readonly property color uiPrimary:root.uiPrimary
        readonly property color uiFocus:root.uiFocus
        readonly property color uiOnSurfaceVariant:root.uiOnSurfaceVariant
        readonly property color uiOutline:root.uiOutline
        readonly property color uiSurface:root.uiSurface
        readonly property color uiSelected:root.uiSelected
        readonly property color uiOnSurface:root.uiOnSurface
        readonly property color uiContainer:root.uiContainer
        readonly property color uiIndicator:root.uiIndicator
        readonly property color uiIndicatorTrack:root.uiIndicatorTrack
        readonly property color previewPaper:root.previewPaper
        readonly property int previewContext:root.previewContext
        readonly property bool sideDock:root.sideDock
        readonly property real dockX:root.dockX
        readonly property real sidebarExtent:root.sidebarExtent
        readonly property real displayedSidebarExtent:root.displayedSidebarExtent
        readonly property bool sidebarResizing:root.sidebarResizing
        readonly property real sidebarSnapWidth:root.sidebarSnapWidth
        readonly property real sidebarCapacity:root.sidebarCapacity
        readonly property var sidebarLayouts:root.sidebarLayouts
        readonly property var sidebarUtility:root.sidebarUtility
        readonly property int touchTarget:root.touchTarget
        readonly property int compactRailWidth:root.compactRailWidth
        readonly property real familyInset:root.familyInset
        readonly property int familyTileHeight:root.familyTileHeight
        readonly property int familyTileWidth:root.familyTileWidth
        readonly property int familyRailWidth:root.familyRailWidth
        readonly property bool familyVisible:root.familyVisible
        readonly property var familyMembers:root.familyMembers
        readonly property var familyGeometryModes:root.familyGeometryModes
        readonly property string geometryMode:root.geometryMode
        function geometryModeLabel(mode){return root.geometryModeLabel(mode)}
        function selectGeometryMode(mode){root.selectGeometryMode(mode)}
        readonly property bool settingsVisible:root.settingsVisible
        readonly property bool fullSettings:root.fullSettings
        readonly property bool contextualInspector:root.contextualInspector
        readonly property bool inspectorShown:root.inspectorShown
        readonly property real safeMargin:root.safeMargin
        readonly property real safeBottomMargin:root.safeBottomMargin
        readonly property var activeToolDescriptor:root.activeToolDescriptor
        readonly property var activeColor:root.activeColor
        readonly property var activeColorParameter:root.activeColorParameter
        readonly property int colorRevision:root.colorRevision
        readonly property var pendingActions:root.pendingActions
        readonly property var quickMenu:root.quickMenu
        readonly property var quickValues:root.quickValues
        readonly property var quickParameters:root.quickParameters
        readonly property Item contentItem:root.contentItem
        readonly property var glyphs:root.presenterGlyphs
        readonly property string activeTool:canvas.tool
        readonly property var tools:canvas.tools.filter(t=>sidebarHost.supports(t))
        readonly property bool fingerDrawing:canvas.fingerDraw
        readonly property bool notebookOpen:fileMenu.opened&&fileMenu.notebookSection||notebookExplorerPanel.opened
        readonly property bool toolLibraryOpen:toolLibrary.opened
        readonly property bool colorsOpen:colorsPanel.opened||paletteManager.opened||documentPalette.opened
        readonly property bool appSettingsOpen:fileMenu.opened&&!fileMenu.notebookSection
        function activateTool(id){
            const tool=tools.find(t=>t.id===id)
            if(tool)root.activateDockMember(tool)
        }
        function returnFocus(){if(canvas.enabled)canvas.forceActiveFocus()}
        function setFingerDrawing(enabled){canvas.fingerDraw=enabled}
        readonly property bool canUndo:canvas.canUndo
        readonly property bool canRedo:canvas.canRedo
        function undo(){canvas.undo()}
        function redo(){canvas.redo()}
        function toggleNotebook(){fileMenu.openSection("notebook")}
        function toggleNotebookExplorer(){notebookExplorerPanel.showExplorer()}
        function toggleAppSettings(){fileMenu.openSection("settings")}
        function toggleColors(){if(colorsPanel.opened)colorsPanel.close();else colorsPanel.open()}
        function toggleToolLibrary(){
            if(toolLibrary.opened)toolLibrary.close()
            else {if(settings.opened)settings.close();fileMenu.close();root.openLibrary()}
        }
        function toolMenu(id){return tools.some(t=>t.id===id)?root.menuWithVariants(id):({})}
        function invokeToolAction(id,action){
            if(!tools.some(t=>t.id===id)||!action||!action.enabled)return false
            return rowAction.openAction(id,action)
        }
        function measureLabel(text){return settingsMetrics.advanceWidth(text)}
        function beginResize(floor){sidebarNavigation.begin(floor)}
        function previewResize(width){sidebarNavigation.preview(width)}
        function cancelResize(){root.sidebarResizing=false}
        function dockTools(){return root.dockTools()}
        function dockMembers(tool){return root.dockMembers(tool)}
        function familyLabel(tool){return root.familyLabel(tool)}
        function preferredVariant(tool){return root.preferredVariant(tool)}
        function activeFamilyMember(tool) {
            return tool.id===canvas.tool||!!tool.variant &&
                tool.variant.family===root.activeToolDescriptor.variant?.family
        }
        function activateFamily(tool){root.selectDockLeaf(root.preferredVariant(tool))}
        function branchState(key){return root.branchState(key)}
        function dockKey(tool){return root.dockKey(tool)}
        function rememberedMember(tool,branch){return root.rememberedMember(tool,branch)}
        function recalledDockMember(tool,branch){return root.recalledDockMember(tool,branch)}
        function applyParameter(id,key,value){return root.applyParameter(id,key,value)}
        function textSizeParameter(id,key){return root.textSizeParameter(id,key)}
    function queueParameter(id,key,value){return root.queueParameter(id,key,value)}
        function flushParameter(id,key){return root.flushParameter(id,key)}
        function openParameter(id,p,anchor,fromSettings){return root.openParameter(id,p,anchor,fromSettings)}
        function paletteEntries(p){return root.paletteEntries(p)}
        function choiceIcon(p,value){return root.choiceIcon(p,value)}
        function quickLabel(p,value){return root.quickLabel(p,value)}
        function cycleChoice(p,delta){return root.cycleChoice(p,delta)}
        function hex(value){return root.hex(value)}
        function rgb(value){return root.rgb(value)}
        function isToggle(p){return root.isToggle(p)}
        function sliderFraction(p,value){return root.sliderFraction(p,value)}
        function sliderValue(p,fraction){return root.sliderValue(p,fraction)}
        function sliderStops(p){return root.sliderStops(p)}
        function toolColor(id,revision){return root.toolColor(id,revision)}
        function preferredSettingsWidth(menu){return root.preferredSettingsWidth(menu)}
        function selectDockRoot(tool){return root.selectDockRoot(tool)}
        function selectDockLeaf(tool){return root.selectDockLeaf(tool)}
        function toggleDockSettings(tool,fromRoot,toggle){return root.toggleDockSettings(tool,fromRoot,toggle)}
        function resizeSidebar(width){return root.resizeSidebar(width)}
        function finishSidebarResize(width,dragged){return root.finishSidebarResize(width,dragged)}
        function dockInward(dx){return root.dockInward(dx)}
        function requestPreview(track){return root.requestPreview(track)}
        function closeSidebarUtility(){return root.closeSidebarUtility()}
    }
    readonly property QtObject presenterGlyphs:glyphs
    SidebarPresenterHost {
        id:sidebarHost
        objectName:"sidebarPresenterHost"
        entry:root.pluginSlots.sidebar?.[0]??null
        services:sidebarApi
        onCapabilityChanged:root.refreshDockModel()
        z:5
    }
    // Center guidance within the unobstructed canvas, not beside the
    // dock. ApplicationWindow headers already reserve content-item space.
    // An in-content horizontal top dock additionally reserves its bottom edge.
    readonly property bool sidebarAtLeft:!!dock&&dock.x+dock.width/2<=contentItem.width/2
    readonly property real guidanceLeft: dock&&dock.visible&&sideDock&&sidebarAtLeft?dock.x+dock.width:0
    readonly property real guidanceRight: dock&&dock.visible&&sideDock&&!sidebarAtLeft?dock.x:contentItem.width
    readonly property real guidanceTop: dock&&dock.visible&&!sideDock&&dock.y<=safeMargin?dock.y+dock.height:0
    // On platforms with an overlaid system bar, extend the tab background
    // to the top edge but keep its controls inside the safe area.
    readonly property real guidanceContentInset: Math.max(0,safeMargin-guidanceTop)
    property var paperSnapPanel: ({})
    function refreshPaperSnapPanel() {
        root.paperSnapPanel=canvas.tool ? canvas.menu(canvas.tool).panel||{} : {}
    }
    Connections {
        target:canvas
        function onToolChanged(){root.refreshPaperSnapPanel()}
        function onToolsChanged(){root.refreshPaperSnapPanel()}
        function onToolSettingsChanged(){root.refreshPaperSnapPanel()}
    }
    readonly property var paperSnapModes: {
        const controls=root.paperSnapPanel.parameters||[]
        const spec=controls.find(parameter=>parameter.key==="snap_to_paper")
        return spec&&spec.kind.choices ? spec.kind.choices : []
    }
    function visibleViewArea() {
        return Qt.rect(root.guidanceLeft,root.safeMargin,
            Math.max(1,root.guidanceRight-root.guidanceLeft),
            Math.max(1,canvas.height-root.safeMargin-root.safeBottomMargin))
    }
    FramePresenterHost {
        id:framePresenters
        anchors.fill:canvas
        z:1
        entries:root.pluginSlots.frames??[]
        services:canvas
        chrome:QtObject {
            readonly property color surface:root.uiSurface
            readonly property color text:root.uiOnSurface
            readonly property color secondaryText:root.uiOnSurfaceVariant
            readonly property color accent:root.uiPrimary
            readonly property color accentInk:"#191b22"
            readonly property color accentFill:{
                const hue=root.themeRoles.accent
                // Give a reverse glyph a readable fill even on darker accent palettes.
                for(let step=0;step<10;step++){
                    const fill=Colors.blend(hue,"#ffffff",step/10)
                    if(Colors.contrast(fill,"#191b22")>=5.2)return fill
                }
                return "#ffffff"
            }
            readonly property color container:root.uiContainer
            readonly property color sectionSurface:Colors.blend(root.themeRoles.surface,root.themeRoles.container,0.65)
            readonly property color sectionRow:Colors.blend(root.themeRoles.surface,root.themeRoles.outline,0.22)
            readonly property color selected:root.uiSelected
            readonly property color outline:root.uiOutline
            readonly property int touchTarget:root.touchTarget
            readonly property rect viewArea:root.visibleViewArea()
            readonly property bool allowInteractiveOverlay:!root.sidebarUtility&&!root.sidebarResizing&&
                !toolPopupHost.opened&&!quickPopup.opened&&!contextBubble.opened&&!root.framingExport&&
                !openDialog.visible&&!mediaDialog.visible&&!exportFile.visible&&!newNotebook.opened&&
                !renamePage.opened&&!pageSize.opened&&!advancedColor.opened&&
                !diagnosticConsent.opened&&!diagnosticDiscard.opened
            function requestInsertMenu(at,slot){
                if(!allowInteractiveOverlay||!canvas.enabled) return
                const entries=framePresenters.insertionSections(slot)
                if(entries.length)contextBubble.openAt(entries,at)
            }
            function dismissNotebook(){fileMenu.close()}
            function resourceChoices(){return framePresenters.resourceChoices()}
            function resourceTextType(source){return framePresenters.resourceTextType(source)}
            function resourceFormat(mime){return framePresenters.resourceFormat(mime)?.format ?? null}
            function placeResourceText(mime,source,at){return framePresenters.invokeResourceText(mime,source,at)}
            function releaseClipboard(){framePresenters.releaseClipboardSnapshot()}
            function showPanel(component){framePresenters.panel=component;frameExtensionPanel.open()}
            function hidePanel(){frameExtensionPanel.close()}
            function requestAction(label,initial,confirm,apply){
                return rowAction.openCallback(label,initial,confirm,apply)
            }
            function notice(message){root.exportNotice=message;exportNoticeTimer.restart()}
            function openTool(id){
                const tool=canvas.tools.find(t=>t.id===id)
                if(!tool)return false
                root.openTool(tool,null)
                return true
            }
        }
    }
    DockUtilityPanel {
        id:frameExtensionPanel
        desiredWidth:360
        onClosed:framePresenters.panel=null
        contentItem:Loader {sourceComponent:framePresenters.panel}
    }

    DockUtilityPanel {
        id:framesIndexPanel
        objectName:"framesIndexPanel"
        desiredWidth:360
        property rect originalArea
        function begin(){
            originalArea=root.visibleViewArea()
            open()
        }
        contentItem:FramesIndex{
            services:canvas
            host:framePresenters
            chrome:framePresenters.chrome
            captureArea:framesIndexPanel.originalArea
            closePanel:()=>framesIndexPanel.close()
        }
    }

    Timer{id:pageTurnNoticeTimer;interval:1200}
    Label {
        objectName:"pageTurnNotice"
        visible:pageTurnNoticeTimer.running
        text:pagePicker.positionLabel
        x:(root.guidanceLeft+root.guidanceRight-width)/2
        y:parent.height-root.safeBottomMargin-height-12
        z:6
        padding:8
        leftPadding:14;rightPadding:14
        color:root.uiOnSurface
        background:Rectangle{
            color:root.uiSurface;radius:12;border.color:root.uiOutline
        }
    }
    // Page alignment lines are independent of the two-finger guide.
    Repeater {
        model:canvas.viewPanGuides
        delegate:Rectangle {
            required property var modelData
            z:5;enabled:false;color:root.uiPrimary;opacity:.8
            x:modelData.vertical?Math.max(0,Math.min(canvas.width-2,modelData.position-1)):0
            y:modelData.vertical?0:Math.max(0,Math.min(canvas.height-2,modelData.position-1))
            width:modelData.vertical?2:canvas.width
            height:modelData.vertical?canvas.height:2
        }
    }
    readonly property bool hasViewportRotation:Math.abs(canvas.viewRotation)>0.000001||!canvas.rotationEnabled
    readonly property bool hasViewportZoom:Math.abs(canvas.viewScale-1)>0.000001
    function zoomPercent(scale) {
        return qsTr("%1%").arg(Number((scale*100).toFixed(scale<0.1?2:1)))
    }
    ViewportGuide {
        id:viewportGuide
        objectName:"viewportGuide"
        readonly property rect area:root.visibleViewArea()
        x:area.x;y:area.y;width:area.width;height:area.height
        z:6
        surface:canvas
        zoomText:root.zoomPercent
        // The theme variant that reads well on this paper, whatever the chrome uses.
        theme:{
            const paper=canvas.effectivePaperColor
            const variants=root.currentThemePalette?root.currentThemePalette.appearance:Colors
            return .2126*paper.r+.7152*paper.g+.0722*paper.b>.5?variants.light:variants.dark
        }
    }
    Item {
        id:canvasOrigin
        objectName:"canvasOriginMarker"
        readonly property rect area:root.visibleViewArea()
        x:area.x;y:area.y;width:area.width;height:area.height
        z:5;enabled:false;clip:true
        visible:canvas.enabled&&!root.framingExport&&width>64&&height>64
        readonly property point origin:Qt.point(canvas.documentToItem[4]-x,canvas.documentToItem[5]-y)
        readonly property bool onScreen:origin.x>=0&&origin.x<=width&&origin.y>=0&&origin.y<=height
        readonly property point marker:Qt.point(onScreen?origin.x:Math.max(14,Math.min(width-14,origin.x)),
            onScreen?origin.y:Math.max(14,Math.min(height-14,origin.y)))
        readonly property color ink:viewportGuide.theme.muted
        Item {
            x:canvasOrigin.marker.x-width/2
            y:canvasOrigin.marker.y-height/2
            width:20;height:20
            opacity:.62
            visible:canvasOrigin.onScreen
            Rectangle{anchors.centerIn:parent;width:18;height:1;color:canvasOrigin.ink}
            Rectangle{anchors.centerIn:parent;width:1;height:18;color:canvasOrigin.ink}
            Rectangle{anchors.centerIn:parent;width:6;height:6;radius:3;color:"transparent";border.color:canvasOrigin.ink}
        }
        ToolGlyph {
            x:canvasOrigin.marker.x-width/2
            y:canvasOrigin.marker.y-height/2
            width:18;height:18
            visible:!canvasOrigin.onScreen
            svg:glyphs.arrowRight;ink:canvasOrigin.ink
            opacity:.72
            rotation:Math.atan2(canvasOrigin.origin.y-canvasOrigin.marker.y,canvasOrigin.origin.x-canvasOrigin.marker.x)*180/Math.PI
        }
        Label {
            x:Math.max(2,Math.min(parent.width-width-2,canvasOrigin.marker.x+10))
            y:Math.max(2,Math.min(parent.height-height-2,canvasOrigin.marker.y+8))
            text:"0,0";font.pixelSize:10;color:canvasOrigin.ink;opacity:.62
        }
    }
    readonly property bool canFinishAdjustment:!!canvas.interaction.accept_adjustment
    readonly property string paperSnapMode: (root.paperSnapPanel.values||{}).snap_to_paper||"off"
    // A provider can publish a non-interactive first-step hint before it
    // has a pending edit. Keep the tool's readiness information alongside it.
    readonly property string interactionHint:canvas.interaction.hint||""
    readonly property bool activeToolWip:!!root.activeToolDescriptor.id && root.activeToolDescriptor.readiness!=="approved"
    readonly property bool hasToolGuidance:!!root.interactionHint||root.canFinishAdjustment||
        !!canvas.interaction.pending||!!canvas.interaction.secondary||root.activeToolWip
    Rectangle {
        id:interactionStrip
        objectName:"interactionStatusStrip"
        z:6
        // Angle marks pass along the top edge while the page turns.
        opacity:viewportGuide.rotating?0:1
        Behavior on opacity { NumberAnimation { duration:120 } }
        readonly property bool inUse:root.paperSnapModes.length>1||canvas.diagnosticRecording||root.hasToolGuidance||
            root.hasViewportRotation||root.hasViewportZoom||inlineText.editing
        readonly property bool showTip:root.firstDrawing && !inUse && sidebarHost.hasToolLayouts &&
            !!root.activeToolDescriptor.requires_finger_ink && canvas.enabled && !root.sidebarResizing &&
            !root.sidebarUtility && root.sidebarExtent===0 && root.guidanceRight-root.guidanceLeft>=272 && root.safeHeight>=300
        visible:inUse||showTip||canvas.enabled
        width:Math.max(1,Math.min(statusBody.implicitWidth+12,root.guidanceRight-root.guidanceLeft-16))
        height:statusBody.implicitHeight+6
        x:(root.guidanceLeft+root.guidanceRight-width)/2
        y:root.guidanceTop+root.guidanceContentInset
        radius:Style.Metrics.baseRadius;topLeftRadius:root.guidanceContentInset>0?radius:0;topRightRadius:topLeftRadius
        color:root.uiSurface;border.color:root.uiOutline
        // The U-shaped tab joins the edge only where there's no safe-area inset.
        Rectangle {visible:root.guidanceContentInset===0;anchors.top:parent.top;anchors.left:parent.left;anchors.right:parent.right;height:1;color:parent.color}
        RowLayout {
            id:statusBody
            CanvasDrawingTips {
                objectName:"firstDrawingTip"
                visible:interactionStrip.showTip
                compact:true
                theme:sidebarServices
                fingerDrawing:canvas.fingerDraw
                onToggleDrawing:{canvas.fingerDraw=!canvas.fingerDraw;canvas.forceActiveFocus()}
                Layout.topMargin:6
                Layout.bottomMargin:6
                Layout.preferredWidth:380
                Layout.minimumWidth:0
                Layout.fillWidth:true
            }
            IconButton {
                objectName:"dismissDrawingTip"
                visible:interactionStrip.showTip
                label:qsTr("Dismiss drawing tip")
                glyph:glyphs.close
                Layout.minimumWidth:root.touchTarget
                onClicked:{root.firstDrawing=false;canvas.forceActiveFocus()}
            }
            ToolButton {
                objectName:"canvasInlineDone"
                visible:inlineText.editing
                text:qsTr("Done")
                font.pixelSize:13;padding:8;implicitHeight:root.touchTarget
                implicitWidth:Math.max(root.touchTarget, implicitContentWidth+leftPadding+rightPadding)
                onClicked:inlineText.finish(false)
            }
            objectName:"interactionStatusRow"
            anchors.left:parent.left;anchors.right:parent.right;anchors.top:parent.top
            anchors.leftMargin:6;anchors.rightMargin:6;anchors.topMargin:3
            spacing:4
            Label {
                visible:canvas.diagnosticRecording
                text:"● REC";color:"#a32020";font.pixelSize:11;font.bold:true
                Accessible.name:"Diagnostic recording active"
                Layout.alignment:Qt.AlignVCenter
            }
            ToolButton {
                objectName:"stopDiagnosticRecording"
                visible:canvas.diagnosticRecording;text:qsTr("Stop");font.pixelSize:13;padding:8;implicitHeight:root.touchTarget;implicitWidth:root.touchTarget
                onClicked:if(canvas.stopDiagnostic())diagnosticSave.open()
            }
            ToolButton {
                objectName:"paperSnapToggle"
                visible:root.paperSnapModes.length>1
                checked:root.paperSnapMode!=="off"
                readonly property var choice: root.paperSnapModes.find(entry=>entry[1]===root.paperSnapMode)
                text:"Paper snap: "+(choice?choice[0]:"Off")
                Accessible.name:text
                Accessible.description:qsTr("Choose what the active tool snaps to. Freehand is unaffected.")
                font.pixelSize:13
                implicitHeight:root.touchTarget
                onClicked:paperSnapMenu.open()
                Menu {
                    id:paperSnapMenu
                    objectName:"paperSnapMenu"
                    x:0;y:parent.height
                    width:180
                    background:Rectangle{
                        radius:12;color:root.uiSurface
                        border.color:root.uiOutline
                    }
                    Instantiator {
                        model:root.paperSnapModes
                        onObjectAdded:(index,item)=>paperSnapMenu.insertItem(index,item)
                        onObjectRemoved:(index,item)=>paperSnapMenu.removeItem(item)
                        delegate:MenuItem {
                            required property var modelData
                            objectName:"paperSnapChoice-"+modelData[1]
                            text:modelData[0];checkable:true;checked:root.paperSnapMode===modelData[1]
                            implicitHeight:root.touchTarget
                            onTriggered:canvas.setParameter(canvas.tool,"snap_to_paper",modelData[1])
                        }
                    }
                }
            }
            Label {
                id:statusText
                visible:root.hasToolGuidance
                objectName:"interactionStatusText"
                Layout.fillWidth:true;Layout.minimumWidth:0
                Layout.alignment:Qt.AlignVCenter
                elide:Text.ElideRight;maximumLineCount:1;font.pixelSize:11
                text:{
                    const readiness=root.activeToolWip
                        ?(ToolLabels.name(root.activeToolDescriptor)||qsTr("Tool"))+" · WIP"
                         +(canvas.contactPath?" · "+canvas.contactPath:"")
                        :""
                    return root.interactionHint&&readiness
                        ?root.interactionHint+"  ·  "+readiness
                        :root.interactionHint||readiness
                }
                color:root.uiOnSurfaceVariant
                ToolTip.visible:statusHover.hovered&&truncated
                ToolTip.text:text
                HoverHandler{id:statusHover}
            }
            ToolButton {
                id:zoomReadout
                objectName:"viewportZoomReadout"
                visible:root.hasViewportZoom
                text:root.zoomPercent(canvas.viewScale)
                Accessible.name:qsTr("Canvas zoom %1. Reset zoom").arg(text)
                ToolTip.visible:hovered
                ToolTip.text:qsTr("Reset canvas zoom to 100%")
                font.pixelSize:13
                padding:8
                implicitHeight:root.touchTarget
                implicitWidth:Math.max(root.touchTarget,implicitContentWidth+leftPadding+rightPadding)
                Layout.minimumWidth:implicitWidth
                Layout.alignment:Qt.AlignVCenter
                function reset(){if(canvas.resetViewZoom())canvas.forceActiveFocus()}
                onClicked:reset()
                TapHandler {
                    acceptedDevices:PointerDevice.TouchScreen
                    onTapped:zoomReadout.reset()
                }
            }
            ToolButton {
                id:rotationReadout
                objectName:"viewportRotationReadout"
                visible:root.hasViewportRotation
                readonly property real degrees:viewportGuide.signedDegrees(canvas.viewRotation,2)
                text:viewportGuide.degreeText(degrees)
                Accessible.name:qsTr("Canvas rotation %1 degrees. Reset rotation").arg(degrees)
                ToolTip.visible:hovered
                ToolTip.text:qsTr("Reset canvas rotation")
                font.pixelSize:13
                padding:8
                implicitHeight:root.touchTarget
                implicitWidth:Math.max(root.touchTarget,implicitContentWidth+leftPadding+rightPadding)
                Layout.minimumWidth:implicitWidth
                Layout.alignment:Qt.AlignVCenter
                function reset(){if(canvas.resetViewRotation())canvas.forceActiveFocus()}
                onClicked:reset()
                TapHandler {
                    acceptedDevices:PointerDevice.TouchScreen
                    onTapped:rotationReadout.reset()
                }
            }
            IconButton {
                objectName:"viewportRotationLock"
                visible:canvas.enabled
                checkable:true
                checked:!canvas.rotationEnabled
                label:canvas.rotationEnabled?qsTr("Lock canvas rotation"):qsTr("Unlock canvas rotation")
                Accessible.description:qsTr("Keep the current angle. Pan and zoom still work.")
                glyph:canvas.rotationEnabled
                    ?"M 7 11 V 8 A 5 5 0 0 1 16 5 M 5 11 H 19 V 21 H 5 Z M 12 15 V 17"
                    :"M 7 11 V 8 A 5 5 0 0 1 17 8 V 11 M 5 11 H 19 V 21 H 5 Z M 12 15 V 17"
                Layout.minimumWidth:root.touchTarget
                Layout.alignment:Qt.AlignVCenter
                onClicked:{canvas.rotationEnabled=!canvas.rotationEnabled;canvas.forceActiveFocus()}
            }
            ToolButton {
                objectName:"interactionStatusBack"
                text:"Back";visible:!!canvas.interaction.pending&&!!canvas.interaction.back
                font.pixelSize:13;padding:8;implicitHeight:root.touchTarget
                implicitWidth:Math.max(root.touchTarget, implicitContentWidth+leftPadding+rightPadding)
                Layout.minimumWidth:implicitWidth
                Layout.alignment:Qt.AlignVCenter
                onClicked:canvas.action(canvas.tool,canvas.interaction.back)
            }
            ToolButton {
                id:statusSecondary
                objectName:"interactionStatusSecondary"
                readonly property var choice:canvas.interaction.secondary
                text:choice?choice.label:""
                visible:!!choice
                font.pixelSize:13;padding:8;implicitHeight:root.touchTarget
                implicitWidth:Math.max(root.touchTarget, implicitContentWidth+leftPadding+rightPadding)
                Layout.minimumWidth:implicitWidth
                Layout.alignment:Qt.AlignVCenter
                function invoke(){
                    if(choice){canvas.action(canvas.tool,choice.input);canvas.forceActiveFocus()}
                }
                onClicked:invoke()
                TapHandler {
                    acceptedDevices:PointerDevice.TouchScreen
                    onTapped:statusSecondary.invoke()
                }
            }
            ToolButton {
                id:statusConfirm
                objectName:"interactionStatusConfirm"
                text:root.canFinishAdjustment?qsTr("Done"):qsTr("Confirm")
                visible:root.canFinishAdjustment||(!!canvas.interaction.pending&&!!canvas.interaction.confirm)
                checked:root.canFinishAdjustment
                font.pixelSize:13;padding:8;implicitHeight:root.touchTarget
                implicitWidth:Math.max(root.touchTarget, implicitContentWidth+leftPadding+rightPadding)
                Layout.minimumWidth:implicitWidth
                Layout.alignment:Qt.AlignVCenter
                function complete(){
                    const command=canvas.interaction.accept_adjustment||canvas.interaction.confirm
                    if(command){canvas.action(canvas.tool,command);canvas.forceActiveFocus()}
                }
                onClicked:complete()
                TapHandler {
                    acceptedDevices:PointerDevice.TouchScreen
                    onTapped:statusConfirm.complete()
                }
            }
            ToolButton {
                objectName:"interactionStatusCancel"
                text:"Cancel";visible:!!canvas.interaction.pending&&!!canvas.interaction.cancel
                font.pixelSize:13;padding:8;implicitHeight:root.touchTarget
                implicitWidth:Math.max(root.touchTarget, implicitContentWidth+leftPadding+rightPadding)
                Layout.minimumWidth:implicitWidth
                Layout.alignment:Qt.AlignVCenter
                onClicked:if(inlineText.editing)inlineText.finish(true);else canvas.action(canvas.tool,canvas.interaction.cancel)
            }
        }
    }
    Label {
        objectName:"canvasErrorStatus"
        width:Math.max(1,Math.min(implicitWidth,root.guidanceRight-root.guidanceLeft-16))
        x:(root.guidanceLeft+root.guidanceRight-width)/2
        y:interactionStrip.visible?interactionStrip.y+interactionStrip.height+8:root.guidanceTop+root.guidanceContentInset
        visible:canvas.error.length>0; text:canvas.error; color:"#a32020";z:6
        wrapMode:Text.WordWrap;horizontalAlignment:Text.AlignHCenter
        padding:8
        background:Rectangle{radius:8;color:"#fff1f0"}
    }
    component SwatchPaletteSelector: ComboBox {
        id:selector
        signal palettePicked()
        Layout.fillWidth:true
        Layout.minimumWidth:0
        Layout.preferredHeight:root.touchTarget
        model:root.paletteChoices
        textRole:"label";valueRole:"key"
        currentIndex:Math.max(0,root.paletteChoices.findIndex(p=>p.key===root.activePaletteName))
        displayText:root.paletteChoices[currentIndex]?.shortLabel || currentText
        Accessible.name:qsTr("Color palette")
        contentItem:Label {
            text:selector.displayText
            color:root.uiOnSurface
            leftPadding:8
            verticalAlignment:Text.AlignVCenter
            elide:Text.ElideRight
            font.pixelSize:13
        }
        // Keep full names readable over the swatch grid, including
        // on the software backend where elevation effects can disappear.
        popup.width:Math.max(selector.width,Math.min(264,root.width-24))
        popup.y:selector.height+4
        popup.background:Rectangle {
            radius:8
            color:root.uiSurface
            border.color:root.uiOutline
        }
        onActivated:index=>{
            root.selectSwatchPalette(valueAt(index))
            palettePicked()
        }
    }
    // A real layout child, not a popup positioned beside the dock.
    // It reserves canvas space exactly like the tool columns.
    component DockUtilityPanel: Pane {
        id:utilityPanel
        property int desiredWidth:384
        property int minimumPanelWidth:240
        property var panelLayouts:null
        property bool responsiveResize:false
        readonly property var layouts:panelLayouts||[
            {mode:"utility",minimum:Math.min(minimumPanelWidth,root.sidebarCapacity)},
            {mode:"utility",minimum:Math.min(desiredWidth,root.sidebarCapacity)}
        ]
        property string title:""
        readonly property bool opened:root.sidebarUtility===utilityPanel
        signal panelOpened()
        signal closed()
        function open() {
            if(opened||!sidebarHost.utilityMount)return
            const widthBefore=root.sidebarUtility?root.toolSidebarSpan:root.sidebarSpan
            root.closeSidebarUtility()
            root.toolSidebarSpan=widthBefore
            root.sidebarUtility=utilityPanel
            root.resizeSidebar(Math.min(desiredWidth,root.sidebarCapacity))
            forceActiveFocus()
            panelOpened()
        }
        function close(){
            if(!opened)return
            root.sidebarUtility=null
            root.resizeSidebar(root.toolSidebarSpan)
            closed()
            if(canvas.enabled)canvas.forceActiveFocus()
        }
        parent:sidebarUtilitySlot
        anchors.fill:parent
        visible:opened&&root.displayedSidebar.mode!=="rail"
        padding:14
        Keys.onEscapePressed:close()
        background:Rectangle{color:root.uiSurface}
    }
    component UtilityRow: ItemDelegate {
        id:utility
        property bool disclosure:false
        implicitHeight:root.touchTarget
        font.pixelSize:15
        Layout.fillWidth:true
        background:Rectangle{
            radius:10
            color:utility.highlighted?root.uiSelected:utility.down||utility.hovered?root.uiContainer:"transparent"
            border.width:utility.activeFocus?2:0
            border.color:root.uiFocus
        }
        contentItem:RowLayout{
            Label {
                Layout.fillWidth:true
                text:utility.text
                font:utility.font
                color:utility.enabled?root.uiOnSurface:root.uiOnSurfaceVariant
                elide:Text.ElideRight
            }
            ToolGlyph{
                visible:utility.disclosure
                svg:glyphs.chevronRight
                ink:root.uiOnSurfaceVariant
                width:18;height:18
            }
        }
    }
    DockUtilityPanel {
        id:sharePanel
        objectName:"shareNotebookPanel"
        property rect frame:Qt.rect(0,0,0,0)
        readonly property bool framed:frame.width>0&&frame.height>0
        property bool includePaper:true
        readonly property var formats:["png","jpeg","pdf"]
        readonly property var formatLabels:["PNG","JPEG","PDF"]
        readonly property string formatKey:formats[exportFormat.currentIndex]||"png"
        readonly property bool currentOnly:formatKey!=="pdf"||exportScope.currentIndex===0
        property var selectedIds:[]
        property bool pickingPages:false
        onClosed:pickingPages=false
        function begin(){
            frame=Qt.rect(0,0,0,0)
            includePaper=true
            exportFormat.currentIndex=0
            exportScope.currentIndex=0
            selectedIds=[]
            open()
        }
        function openDestination(){
            exportFile.formatKey=formatKey
            exportFile.formatLabel=formatLabels[exportFormat.currentIndex]||"PNG"
            exportFile.pageIds=currentOnly?[]:exportScope.currentIndex===1?selectedIds.slice():
                (canvas.notebookPages.pages||[]).filter(page=>!page.hidden).map(page=>page.id)
            exportFile.region=currentOnly?frame:Qt.rect(0,0,0,0)
            exportFile.includePaper=includePaper
            close()
            exportFile.open()
        }
        contentItem:StackLayout {
            currentIndex:sharePanel.pickingPages?1:0
            ColumnLayout {
                RowLayout {
                    Layout.fillWidth:true
                    Label{text:qsTr("Share / Export");font.pixelSize:23;font.weight:Font.Medium;Layout.fillWidth:true}
                    IconButton{glyph:glyphs.close;label:qsTr("Close export");onClicked:sharePanel.close()}
                }
                UtilityRow{
                    objectName:"saveNotebookCopyButton"
                    enabled:!canvas.diagnosticRecording&&!canvas.pageExportBusy&&!canvas.fileImportBusy
                    text:qsTr("Save editable copy…")
                    Accessible.description:qsTr("Save all pages as an editable Canvas notebook.")
                    onClicked:{
                        sharePanel.close()
                        if(Qt.platform.os==="android") canvas.chooseNotebookCopy(false)
                        else notebookCopyFile.open()
                    }
                }
                UtilitySection{text:qsTr("FORMAT")}
                ComboBox {
                    id:exportFormat
                    objectName:"exportFormat"
                    Accessible.name:qsTr("Export format")
                    Layout.fillWidth:true
                    implicitHeight:root.touchTarget
                    model:[qsTr("PNG image"),qsTr("JPEG image"),qsTr("PDF document")]
                }
                UtilitySection{text:qsTr("INCLUDE")}
                ComboBox {
                    id:exportScope
                    objectName:"exportPageScope"
                    Accessible.name:qsTr("Pages included in PDF")
                    visible:sharePanel.formatKey==="pdf"
                    Layout.fillWidth:true
                    implicitHeight:root.touchTarget
                    model:[qsTr("Current page"),qsTr("Selected pages"),qsTr("Whole notebook")]
                }
                UtilityRow {
                    objectName:"chooseExportPages"
                    visible:sharePanel.formatKey==="pdf"&&exportScope.currentIndex===1
                    text:sharePanel.selectedIds.length
                        ?qsTr("Choose pages (%1 selected)…").arg(sharePanel.selectedIds.length)
                        :qsTr("Choose pages…")
                    disclosure:true
                    onClicked:exportPagePicker.begin()
                }
                UtilityRow {
                    visible:sharePanel.currentOnly
                    text:qsTr("Whole page")
                    highlighted:!sharePanel.framed
                    Accessible.checkable:true;Accessible.checked:highlighted
                    onClicked:sharePanel.frame=Qt.rect(0,0,0,0)
                }
                UtilityRow {
                    objectName:"chooseExportRegion"
                    visible:sharePanel.currentOnly
                    text:sharePanel.framed?qsTr("Redraw selected region…"):qsTr("Choose a region…")
                    highlighted:sharePanel.framed;disclosure:true
                    Accessible.checkable:true;Accessible.checked:highlighted
                    enabled:Math.abs(canvas.viewRotation)<.00001
                    onClicked:{sharePanel.close();root.framingExport=true;exportFrameOverlay.forceActiveFocus()}
                }
                Label{
                    Layout.fillWidth:true;wrapMode:Text.WordWrap;color:root.uiOnSurfaceVariant
                    text:{
                        if(sharePanel.currentOnly&&Math.abs(canvas.viewRotation)>=.00001)
                            return qsTr("Reset canvas rotation to draw a region. Whole-page output is already upright.")
                        if(sharePanel.formatKey==="pdf"){
                            if(sharePanel.currentOnly&&sharePanel.framed)
                                return qsTr("Only the framed region will be included, fitted to A4.")
                            return qsTr("Sized pages keep their dimensions. All artwork on each infinite page fits on A4.")
                        }
                        if(sharePanel.framed)return qsTr("Only the framed region will be included.")
                        return qsTr("Sized paper keeps its page bounds. Infinite pages use the bounds of your artwork.")
                    }
                }
                CheckBox {
                    text:qsTr("Include paper and pattern")
                    checked:sharePanel.includePaper;implicitHeight:root.touchTarget
                    onToggled:sharePanel.includePaper=checked
                }
                Label{
                    visible:!sharePanel.includePaper&&sharePanel.formatKey!=="png"
                    Layout.fillWidth:true;wrapMode:Text.WordWrap;color:root.uiOnSurfaceVariant
                    text:qsTr("Areas without ink will be white.")
                }
                Item{Layout.fillHeight:true}
                Button {
                    objectName:"savePageExportButton"
                    Layout.alignment:Qt.AlignRight
                    implicitHeight:root.touchTarget
                    text:qsTr("Save %1…").arg(sharePanel.formatLabels[exportFormat.currentIndex]||"PNG")
                    highlighted:true
                    enabled:!canvas.pageExportBusy&&!canvas.diagnosticRecording&&
                        (sharePanel.currentOnly||exportScope.currentIndex===2||sharePanel.selectedIds.length>0)
                    onClicked:sharePanel.openDestination()
                }
            }
            ColumnLayout {
                id:exportPagePicker
                objectName:"exportPagePicker"
                property var draft:[]
                function begin(){
                    draft=sharePanel.selectedIds.slice()
                    sharePanel.pickingPages=true
                }
                function accept(){
                    sharePanel.selectedIds=draft
                    sharePanel.pickingPages=false
                }
                RowLayout {
                    Layout.fillWidth:true
                    IconButton{
                        glyph:glyphs.arrowRight;rotation:180;label:qsTr("Back to export")
                        onClicked:sharePanel.pickingPages=false
                    }
                    Label{
                        Layout.fillWidth:true
                        text:qsTr("Choose pages for PDF")
                        font.pixelSize:20;font.weight:Font.Medium
                    }
                }
                CanvasListView {
                    Layout.fillWidth:true
                    Layout.fillHeight:true
                    clip:true
                    model:(canvas.notebookPages.pages||[]).filter(page=>!page.hidden)
                    delegate:CheckDelegate {
                        required property var modelData
                        required property int index
                        objectName:"exportPageChoice-"+modelData.id
                        width:ListView.view.width
                        implicitHeight:root.touchTarget
                        text:modelData.title
                            ?qsTr("Page %1 · %2").arg(index+1).arg(modelData.title)
                            :qsTr("Page %1").arg(index+1)
                        checked:exportPagePicker.draft.includes(modelData.id)
                        onToggled:exportPagePicker.draft=checked?exportPagePicker.draft.concat([modelData.id]):
                            exportPagePicker.draft.filter(id=>id!==modelData.id)
                    }
                }
                Button {
                    text:qsTr("Use selected pages")
                    Layout.alignment:Qt.AlignRight
                    implicitHeight:root.touchTarget
                    highlighted:true
                    enabled:exportPagePicker.draft.length>0
                    onClicked:exportPagePicker.accept()
                }
            }
        }
    }
    Dialog {
        id:newNotebook
        objectName:"newNotebookDialog"
        parent:Overlay.overlay;anchors.centerIn:parent
        modal:true;title:qsTr("New notebook")
        standardButtons:Dialog.NoButton
        property string problem:""
        onOpened:{problem="";notebookNameInput.clear();notebookNameInput.forceActiveFocus()}
        ColumnLayout {
            TextField {
                id:notebookNameInput;objectName:"notebookNameInput"
                placeholderText:qsTr("Notebook name");Accessible.name:placeholderText
                maximumLength:80;implicitWidth:Math.min(root.width-72,300);implicitHeight:root.touchTarget
                Layout.fillWidth:true
                onTextEdited:newNotebook.problem=""
                onAccepted:if(createNotebookButton.enabled)createNotebookButton.clicked()
            }
            Label{visible:!!newNotebook.problem;text:newNotebook.problem;Layout.fillWidth:true;wrapMode:Text.WordWrap}
        }
        footer:DialogButtonBox {
            Button{text:qsTr("Cancel");implicitHeight:root.touchTarget;onClicked:newNotebook.close()}
            Button{
                id:createNotebookButton;objectName:"createNotebookButton"
                text:qsTr("Create");highlighted:true;implicitHeight:root.touchTarget
                enabled:!!notebookNameInput.text.trim()
                onClicked:{
                    if(canvas.createNotebook(notebookNameInput.text)){newNotebook.close();notebookExplorerPanel.close();fileMenu.close()}
                    else newNotebook.problem=canvas.error
                }
            }
        }
    }
    component UtilitySection: Label {
        Layout.fillWidth: true
        Layout.topMargin: SettingGap.section
        Layout.leftMargin: 12
        font.pixelSize: 12
        font.weight: Font.DemiBold
        color: root.uiOnSurfaceVariant
    }
    component NotebookPageList: SidebarListView {
        id:pageList
        property bool presenting:false
        signal pagePicked()
        model:pagePicker.visiblePages
        // Preview insertion by translating stable delegates. The model and
        // pointer grab survive until the single persisted move on release.
        property int dragSource:-1
        property int dragTarget:-1
        property real dragPointerY:0
        property real dragOffset:0
        property real dragOriginY:0
        property real dragPitch:1
        property string dragId:""
        property var dragOwner:null
        readonly property bool reordering:dragSource>=0
        function beginReorder(row,pointerY,owner){
            if(reordering||!presenting||!pagePicker.canManage||pagePicker.filtered||pagePicker.selectionMode)return false
            dragOwner=owner
            dragSource=row.index;dragTarget=row.index;dragId=row.modelData.id
            dragPointerY=pointerY;dragOriginY=row.y
            dragOffset=pointerY+contentY-row.y
            dragPitch=row.height+spacing
            return true
        }
        function updateReorder(pointerY){
            if(!reordering)return
            dragPointerY=pointerY
            const relative=(pointerY+contentY-dragOffset-dragOriginY)/dragPitch
            const next=Math.max(0,Math.min(count-1,dragSource+Math.round(relative)))
            // A small spatial hysteresis prevents repeated swaps at a boundary.
            if(next!==dragTarget&&Math.abs(relative-(dragTarget-dragSource))>.58)
                dragTarget=next
        }
        function endReorder(commit){
            const source=dragId, target=dragTarget, changed=target!==dragSource
            dragSource=-1;dragTarget=-1;dragId="";dragOwner=null
            if(commit&&changed)pagePicker.reorder(source,target)
        }
        interactive:!reordering
        // Keep the grabbed delegate alive during edge scrolling, even if its original slot leaves the viewport.
        cacheBuffer:reordering?Math.max(height,Math.abs(contentY-dragOriginY)+height):height
        onPresentingChanged:if(!presenting&&reordering)endReorder(false)
        // Model replacements (bookmark filter, notebook change) cannot
        // carry a pointer preview across to an unrelated page at that index.
        onModelChanged:if(reordering)endReorder(false)
        Timer {
            interval:16;repeat:true;running:pageList.reordering
            onTriggered:{
                const y=pageList.dragPointerY,h=pageList.height
                const delta=y<48?-Math.min(14,(48-y)*.25):y>h-48?Math.min(14,(y-h+48)*.25):0
                if(delta){
                    const start=pageList.originY
                    pageList.contentY=Math.max(start,Math.min(start+Math.max(0,pageList.contentHeight-h),pageList.contentY+delta))
                    pageList.updateReorder(y)
                }
            }
        }
        currentIndex:pagePicker.visiblePages.findIndex(page=>page.id===canvas.notebookPages.active)
        clip:true

        delegate:ItemDelegate {
            id:pageRow
            required property var modelData
            required property int index
            readonly property int pageNumber:pagePicker.allPages.findIndex(p=>p.id===modelData.id)+1
            readonly property bool selected:pagePicker.selectedIds.includes(modelData.id)
            readonly property bool cut:pagePicker.cutIds.includes(modelData.id)
            objectName:"notebookPage-"+modelData.id
            width:ListView.view.width
            height:Math.max(root.touchTarget,implicitHeight)
            highlighted:selected||modelData.id===canvas.notebookPages.active
            opacity:cut ? .55 : 1
            Accessible.name:qsTr("Page %1").arg(pageNumber)+(modelData.title?", "+modelData.title:"")+", "+pagePicker.sheetLabel(modelData)
            Accessible.description:[modelData.bookmarked?qsTr("Bookmarked"):"",
                modelData.hidden?qsTr("Hidden from navigation and export"):"",cut?qsTr("Pending cut"):""].filter(Boolean).join(", ")
            Accessible.checkable:true
            Accessible.checked:pagePicker.selectionMode?selected:highlighted
            implicitHeight:88
            padding:4
            background:Style.Surface {
                tones:notebookTones
                // The list is an edge-to-edge surface, not a series of cards.
                exteriorSeams:[true,true,true,true]
                color:pageRow.highlighted?root.uiSelected:pageRow.hovered?Qt.alpha(root.uiOnSurface,.05):"transparent"
                Rectangle {
                    visible:pageRow.highlighted
                    anchors.left:parent.left;anchors.top:parent.top;anchors.bottom:parent.bottom
                    width:3;color:root.uiPrimary
                }
            }
            readonly property bool lifted:pageList.reordering&&pageList.dragSource===index
            readonly property real previewShift:!pageList.reordering?0:lifted?
                pageList.dragPointerY+pageList.contentY-pageList.dragOffset-y:
                (pageList.dragSource<index&&index<=pageList.dragTarget?-pageList.dragPitch:
                 pageList.dragTarget<=index&&index<pageList.dragSource?pageList.dragPitch:0)
            z:lifted?10:0
            transform:Translate {
                y:pageRow.previewShift
                Behavior on y {enabled:pageList.reordering&&!pageRow.lifted;NumberAnimation{duration:100;easing.type:Easing.OutCubic}}
            }
            Style.Surface {
                anchors.fill:parent;anchors.margins:3
                tones:notebookTones;z:1;color:"transparent";border.width:2;border.color:root.uiFocus
                visible:pageRow.lifted
            }
            contentItem:RowLayout {
                spacing:4
                NotebookIconButton {
                    id:pageGrip
                    penTapPolicy:TapHandler.DragThreshold
                    objectName:"notebookPageGrip-"+pageRow.modelData.id
                    glyph:pagePicker.selectionMode?(pageRow.selected?"M 5 5 H 19 V 19 H 5 Z M 8 12 L 11 15 L 16 9":"M 5 5 H 19 V 19 H 5 Z"):glyphs.reorder
                    checkable:pagePicker.selectionMode
                    checked:pageRow.selected
                    label:pagePicker.selectionMode?qsTr("Select page %1").arg(pageRow.pageNumber):qsTr("Reorder page %1").arg(pageRow.pageNumber)
                    Accessible.description:pagePicker.selectionMode?qsTr("Toggle page selection"):qsTr("Drag to reorder. Use Up and Down with keyboard focus.")
                    Accessible.checkable:pagePicker.selectionMode
                    Accessible.checked:pageRow.selected
                    focusPolicy:Qt.StrongFocus
                    opacity:!pagePicker.selectionMode&&pagePicker.filtered ? .38 : 1
                    onClicked:if(pagePicker.selectionMode)pagePicker.toggleSelection(pageRow.modelData.id)
                    Keys.onUpPressed:if(!pageList.reordering&&!pagePicker.filtered&&!pagePicker.selectionMode)pagePicker.reorder(pageRow.modelData.id,pageRow.index-1)
                    Keys.onDownPressed:if(!pageList.reordering&&!pagePicker.filtered&&!pagePicker.selectionMode)pagePicker.reorder(pageRow.modelData.id,pageRow.index+1)
                    HoverHandler{enabled:!pagePicker.selectionMode&&!pagePicker.filtered;cursorShape:pageDrag.active?Qt.ClosedHandCursor:Qt.OpenHandCursor}
                    DragHandler {
                        id:pageDrag
                        enabled:!pagePicker.filtered&&!pagePicker.selectionMode&&pagePicker.allPages.length>1
                        target:null
                        xAxis.enabled:false
                        grabPermissions:PointerHandler.CanTakeOverFromItems|PointerHandler.CanTakeOverFromHandlersOfDifferentType
                        onCentroidChanged:if(active&&pageList.dragOwner===pageDrag){
                            const p=pageList.mapFromItem(null,centroid.scenePosition.x,centroid.scenePosition.y)
                            pageList.updateReorder(p.y)
                        }
                        onGrabChanged:transition=>{
                            if(transition===PointerDevice.GrabExclusive){
                                const p=pageList.mapFromItem(null,centroid.scenePosition.x,centroid.scenePosition.y)
                                const press=pageList.mapFromItem(null,centroid.scenePressPosition.x,centroid.scenePressPosition.y)
                                if(pageList.beginReorder(pageRow,press.y,pageDrag))
                                    pageList.updateReorder(p.y)
                            }else if(pageList.dragOwner===pageDrag){
                                if(transition===PointerDevice.CancelGrabExclusive)pageList.endReorder(false)
                                else if(transition===PointerDevice.UngrabExclusive)pageList.endReorder(true)
                            }
                        }
                    }
                }
                Item {
                    Layout.preferredWidth:52
                    Layout.preferredHeight:72
                    opacity:modelData.hidden ? .42 : 1
                    Image{
                        id:inkThumbnail
                        objectName:"notebookThumbnail-"+modelData.id
                        anchors.fill:parent
                        fillMode:Image.PreserveAspectFit
                        cache:false
                        source:pageList.presenting?canvas.pagePreview(modelData.id):""
                        Accessible.ignored:true
                        Connections {
                            target:canvas
                            function onDevicePaperChanged(){
                                if(pageList.presenting)inkThumbnail.source=canvas.pagePreview(modelData.id)
                            }
                            function onPagePreviewReady(id,image){
                                if(id===modelData.id&&pageList.presenting)inkThumbnail.source=image
                            }
                            function onNotebookPageSaved(id){
                                if(id===modelData.id&&pageList.presenting)canvas.pagePreview(id)
                            }
                        }
                        Connections {
                            target:pageList
                            function onPresentingChanged(){
                                inkThumbnail.source=pageList.presenting?canvas.pagePreview(modelData.id):""
                            }
                        }
                    }
                    Canvas {
                        visible:inkThumbnail.status!==Image.Ready
                        id:paperIcon
                        anchors.centerIn:parent
                        readonly property bool finite:modelData.width_mm>0
                        readonly property real ar:finite?modelData.width_mm/modelData.height_mm:1.28
                        width:Math.min(parent.width,parent.height*ar)
                        height:Math.min(parent.height,parent.width/ar)
                        property int pattern:modelData.pattern||0
                        onPatternChanged:requestPaint()
                        onPaint:{
                            const c=getContext("2d")
                            c.clearRect(0,0,width,height)
                            c.fillStyle=root.uiSurface
                            c.fillRect(1,1,width-2,height-2)
                            c.strokeStyle=root.uiOutline
                            c.fillStyle=root.uiIndicator
                            c.save()
                            c.beginPath();c.rect(4,4,width-8,height-8);c.clip()
                            if(pattern===4){
                                for(let y=7;y<height;y+=7)for(let x=7;x<width;x+=7)c.fillRect(x,y,1,1)
                            }else if(pattern===3){
                                c.beginPath()
                                for(let y=6;y<height+6;y+=6)for(let x=3;x<width+6;x+=12){
                                    const dx=(Math.floor(y/6)%2)*6
                                    c.moveTo(x+dx,y);c.lineTo(x+dx+3,y-3);c.lineTo(x+dx+8,y-3);c.lineTo(x+dx+11,y)
                                }
                                c.stroke()
                            }else if(pattern>0){
                                c.beginPath()
                                for(let y=7;y<height;y+=7){c.moveTo(4,y);c.lineTo(width-4,y)}
                                if(pattern===2)for(let x=7;x<width;x+=7){c.moveTo(x,4);c.lineTo(x,height-4)}
                                c.stroke()
                            }
                            c.restore()
                            c.strokeStyle=root.uiIndicator
                            if(!finite)c.setLineDash([3,3])
                            c.strokeRect(1,1,width-2,height-2)
                        }
                    }
                }
                ColumnLayout {
                    Layout.fillWidth:true;Layout.minimumWidth:0
                    spacing:3
                    Label {
                        Layout.fillWidth:true;Layout.minimumWidth:0
                        text:modelData.title||qsTr("Page %1").arg(pageRow.pageNumber)
                        elide:Text.ElideRight
                        font.weight:Font.Medium
                        font.pixelSize:16
                        color:root.uiOnSurface
                        opacity:modelData.hidden ? .45 : 1
                    }
                    Label {
                        Layout.fillWidth:true;Layout.minimumWidth:0;elide:Text.ElideRight
                        text:pageRow.pageNumber+" · "+pagePicker.compactSheetLabel(modelData)+" · "+pagePicker.patternLabel(modelData)
                        font.pixelSize:12;color:root.uiOnSurfaceVariant
                        opacity:modelData.hidden ? .55 : 1
                    }
                    Label {
                        Layout.fillWidth:true;Layout.minimumWidth:0;elide:Text.ElideRight
                        visible:!!modelData.hidden||!!modelData.bookmarked
                        text:modelData.hidden?qsTr("Hidden"):qsTr("Bookmarked")
                        color:modelData.hidden?root.uiOnSurfaceVariant:root.uiPrimary
                        opacity:modelData.hidden ? .55 : 1
                        font.pixelSize:12
                    }
                }
                NotebookIconButton {
                    id:pageMoreButton
                    objectName:"notebookPageMore-"+pageRow.modelData.id
                    glyph:glyphs.more
                    label:qsTr("Page %1 actions").arg(pageRow.pageNumber)
                    onClicked:pageActions.begin(pageRow.modelData.id,pageMoreButton)
                }
            }
            enabled:pagePicker.canManage
            onPressAndHold:pagePicker.toggleSelection(modelData.id)
            onClicked:{
                if(pagePicker.selectionMode||modelData.hidden){pagePicker.toggleSelection(modelData.id);return}
                if(canvas.selectNotebookPage(modelData.id))pageList.pagePicked()
            }
            Keys.onSpacePressed:pagePicker.toggleSelection(modelData.id)
        }
    }

    component PageActionItem: ItemDelegate {
        id:entry
        property string valueText:""
        property bool disclosure:false
        property bool destructive:false
        property string section:""
        property bool marked:false
        property bool showMark:false
        signal triggered()
        Layout.fillWidth:true
        padding:8
        function activate(){
            if(!enabled)return
            if(section==="")pageActions.close()
            triggered()
        }
        onClicked:activate()
        background:Style.Surface {
            tones:notebookTones
            color:entry.highlighted||entry.down||entry.hovered||(entry.section!==""&&pageActions.section===entry.section)?root.uiSelected:root.uiContainer
            border.color:entry.activeFocus?root.uiFocus:"transparent"
            border.width:1
        }
        implicitHeight:root.touchTarget
        contentItem:RowLayout {
            spacing:8
            Label {
                text:(entry.showMark?(entry.marked?"✓  ":"    "):"")+entry.text
                font.pixelSize:15
                color:entry.destructive?(root.darkChrome?"#f38ba8":"#b3261e"):root.uiOnSurface
                opacity:entry.enabled?1:.4
                Layout.fillWidth:true;Layout.minimumWidth:0;elide:Text.ElideRight
            }
            Label {
                visible:entry.valueText!==""
                text:entry.valueText;color:root.uiOnSurfaceVariant
                font.pixelSize:13
            }
            ToolGlyph {
                visible:entry.disclosure
                svg:glyphs.chevronRight;ink:root.uiOnSurfaceVariant
                Layout.preferredWidth:16;Layout.preferredHeight:16
            }
        }
        TapHandler {
            acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
            acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
            gesturePolicy:TapHandler.DragThreshold
            enabled:entry.enabled
            onTapped:entry.activate()
        }
    }
    component PageFilterItem: MenuItem {
        id:filterEntry
        implicitHeight:root.touchTarget
        TapHandler {
            acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
            acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
            gesturePolicy:TapHandler.DragThreshold
            enabled:filterEntry.enabled
            onTapped:{pageFilters.close();filterEntry.triggered()}
        }
    }
    component PaperPatternSample: Canvas {
        property color paper:canvas.effectivePaperColor
        property color rule:canvas.automaticPatternColor
        property int pattern:root.paperStyle.pattern
        property real pitchX:Math.max(4,root.paperStyle.x*.45)
        property real pitchY:Math.max(4,root.paperStyle.y*.45)
        onPaperChanged:requestPaint()
        onRuleChanged:requestPaint()
        onPatternChanged:requestPaint()
        onPitchXChanged:requestPaint()
        onPitchYChanged:requestPaint()
        onWidthChanged:requestPaint()
        onHeightChanged:requestPaint()
        onPaint:{
            const c=getContext("2d")
            c.fillStyle=paper;c.fillRect(0,0,width,height)
            c.strokeStyle=rule;c.fillStyle=rule;c.lineWidth=1
            if(pattern===0)return
            c.beginPath()
            if(pattern===4){
                for(let y=pitchY/2;y<height;y+=pitchY)
                    for(let x=pitchX/2;x<width;x+=pitchX)c.fillRect(x,y,1.5,1.5)
            }else if(pattern===3){
                const dy=Math.sqrt(3)*pitchX/2
                for(let r=-1;r*dy<height+dy;r++)
                    for(let x=-pitchX;x<width+pitchX;x+=3*pitchX){
                        const cx=x+(r%2?1.5*pitchX:0),cy=r*dy
                        for(let i=0;i<6;i++){
                            const a=Math.PI*i/3
                            if(i===0)c.moveTo(cx+pitchX*Math.cos(a),cy)
                            else c.lineTo(cx+pitchX*Math.cos(a),cy+pitchX*Math.sin(a))
                        }
                        c.closePath()
                    }
            }else{
                for(let y=pitchY/2;y<height;y+=pitchY){c.moveTo(0,y);c.lineTo(width,y)}
                if(pattern===2)for(let x=pitchX/2;x<width;x+=pitchX){c.moveTo(x,0);c.lineTo(x,height)}
            }
            c.stroke()
        }
    }

    Popup {
        id:pageActions
        objectName:"notebookPageActions"
        popupType:Popup.Item
        parent:Overlay.overlay
        focus:true
        closePolicy:Popup.CloseOnEscape|Popup.CloseOnPressOutside
        padding:0
        property string section:""
        property rect anchorBox:Qt.rect(0,0,0,0)
        readonly property real listWidth:Math.min(284,parent.width-32)
        readonly property real editorWidth:Math.min(320,parent.width-32)
        readonly property bool cascade:parent.width>=listWidth+editorWidth+56
        width:section===""?listWidth+16:cascade?listWidth+editorWidth+40:editorWidth+16
        height:Math.min(parent.height-16,16+Math.max(section===""||cascade?actionList.implicitHeight:0,section!==""?appearanceList.implicitHeight:0))
        x:Math.max(8,Math.min(parent.width-width-8,root.dockX>0.5?anchorBox.x-width:anchorBox.x+anchorBox.width))
        y:Math.max(8,Math.min(parent.height-height-8,anchorBox.y))
        background:Item {}
        property string pageId:""
        property string notebookId:""
        readonly property var page:pagePicker.allPages.find(p=>p.id===pageId)
        readonly property bool valid:!!page&&notebookId===canvas.notebookPages.id&&pagePicker.canManage
        onValidChanged:if(!valid&&opened)close()
        readonly property bool editable:valid&&!page.hidden
        readonly property bool removable:valid&&(page.hidden||pagePicker.pages.length>1)
        readonly property bool targetActive:editable&&pageId===canvas.notebookPages.active
        onTargetActiveChanged:if(opened&&section!==""&&!targetActive)close()
        onSectionChanged:if(section!=="color")canvas.clearPaperColorPreview()
        onAboutToHide:canvas.clearPaperColorPreview()
        onClosed:section=""
        function begin(id,anchor){
            section=""
            colorEditor.customMode=false
            pageId=id
            notebookId=canvas.notebookPages.id
            const at=anchor.mapToItem(parent,0,0)
            anchorBox=Qt.rect(at.x,at.y,anchor.width,anchor.height)
            open()
        }
        function edit(action){
            if(!editable)return
            if(pageId!==canvas.notebookPages.active&&!canvas.selectNotebookPage(pageId))return
            if(action==="size"){close();pageSize.begin(false);return}
            if(action==="color")colorEditor.loadCurrent()
            section=action
        }
        function setColor(rgb,slot){
            if(!opened||section!=="color"||!targetActive)return false
            const draft=root.paintDraft()
            const paper=rgb?{slot:slot||null,fallback:Array.from(rgb)}:null
            if(JSON.stringify(draft.paper)===JSON.stringify(paper))return true
            draft.paper=paper
            return canvas.setDocumentPaint(draft)
        }
        function setPattern(change){
            if(!targetActive)return false
            return root.applyPaperStyle(Object.assign({},root.paperStyle,change),false)
        }
        contentItem:RowLayout {
            spacing:8
            layoutDirection:root.dockX>0.5?Qt.RightToLeft:Qt.LeftToRight
            SidebarScrollView {
                id:actionScroll
                visible:pageActions.section===""||pageActions.cascade
                Layout.preferredWidth:pageActions.listWidth+16
                Layout.preferredHeight:Math.min(pageActions.height,actionList.implicitHeight+16)
                Layout.alignment:Qt.AlignTop
                padding:8
                background:Style.Surface {tones:notebookTones;color:root.uiContainer;border.color:root.uiOutline;border.width:1}
                contentWidth:availableWidth
                ColumnLayout {
                    id:actionList
                    width:actionScroll.availableWidth
                    spacing:2
                    Label {
                        Layout.fillWidth:true;Layout.leftMargin:8;Layout.minimumHeight:32
                        text:pageActions.page?.title||qsTr("Page")
                        color:root.uiOnSurfaceVariant;elide:Text.ElideRight;font.weight:Font.Medium
                        Accessible.role:Accessible.Heading
                    }
                    PageActionItem{objectName:"pageContextColor";section:"color";text:qsTr("Color");disclosure:true;enabled:pageActions.editable;onTriggered:pageActions.edit("color")}
                    PageActionItem{objectName:"pageContextPattern";section:"pattern";text:qsTr("Pattern");disclosure:true;valueText:pageActions.page?pagePicker.patternLabel(pageActions.page):"";enabled:pageActions.editable;onTriggered:pageActions.edit("pattern")}
                    PageActionItem{objectName:"editNotebookPageButton";text:qsTr("Size");disclosure:true;valueText:pageActions.page?pagePicker.compactSheetLabel(pageActions.page):"";enabled:pageActions.editable;onTriggered:pageActions.edit("size")}
                    PageActionItem{
                        objectName:"pageContextHidden";text:qsTr("Hidden");showMark:true;marked:!!(pageActions.page?.hidden)
                        enabled:pageActions.removable
                        onTriggered:if(pageActions.valid)canvas.setNotebookPagesHidden([pageActions.pageId],!pageActions.page.hidden)
                    }
                    Rectangle{Layout.fillWidth:true;implicitHeight:1;color:root.uiOutline}
                    PageActionItem{
                        objectName:"renamePageButton";text:qsTr("Rename");enabled:pageActions.valid
                        onTriggered:renamePage.begin(false,pageActions.pageId)
                    }
                    PageActionItem{
                        objectName:"pageContextBookmark"
                        text:pageActions.page?.bookmarked?qsTr("Remove bookmark"):qsTr("Bookmark")
                        enabled:pageActions.valid
                        onTriggered:if(pageActions.valid)canvas.setNotebookPageBookmarked(pageActions.pageId,!pageActions.page.bookmarked)
                    }
                    Rectangle{Layout.fillWidth:true;implicitHeight:1;color:root.uiOutline}
                    PageActionItem{
                        objectName:"pageContextCopy";text:qsTr("Copy");enabled:pageActions.valid
                        onTriggered:if(pageActions.valid&&canvas.copyNotebookPages([pageActions.pageId]))pagePicker.clearSelection()
                    }
                    PageActionItem{
                        objectName:"pageContextCut";text:qsTr("Cut");enabled:pageActions.valid&&pagePicker.allPages.length>1
                        onTriggered:if(pageActions.valid&&canvas.cutNotebookPages([pageActions.pageId]))pagePicker.clearSelection()
                    }
                    PageActionItem{
                        objectName:"pageContextPaste";text:qsTr("Paste after")
                        enabled:pageActions.valid&&!!pagePicker.clipboard&&!pagePicker.cutIds.includes(pageActions.pageId)
                        onTriggered:if(pageActions.valid&&canvas.pasteNotebookPages(pageActions.pageId))pagePicker.clearSelection()
                    }
                    PageActionItem{
                        objectName:"duplicateNotebookPage";text:qsTr("Duplicate");enabled:pageActions.editable
                        onTriggered:if(pageActions.editable&&canvas.duplicateNotebookPage(pageActions.pageId)){
                            pagePicker.onlyBookmarks=false;pagePicker.revealActivePage()
                        }
                    }
                    PageActionItem{
                        objectName:"pageContextDelete";text:qsTr("Delete…");enabled:pageActions.removable
                        destructive:true;onTriggered:if(pageActions.removable)deletePagesDialog.begin([pageActions.pageId])
                    }
                            }
            }
            SidebarScrollView {
                id:appearanceScroll
                visible:pageActions.section!==""
                Layout.preferredWidth:pageActions.editorWidth+16
                Layout.preferredHeight:Math.min(pageActions.height,appearanceList.implicitHeight+16)
                Layout.alignment:Qt.AlignTop
                padding:8
                background:Style.Surface {tones:notebookTones;color:root.uiSurface;border.color:root.uiOutline;border.width:1}
                contentWidth:availableWidth
                ColumnLayout {
                    id:appearanceList
                    width:appearanceScroll.availableWidth
                    spacing:SettingGap.related
                    RowLayout {
                        Layout.fillWidth:true
                        Button {
                            id:appearanceBack
                            objectName:"pageAppearanceBack"
                            text:qsTr("Back")
                            implicitHeight:root.touchTarget
                            onClicked:pageActions.section=""
                            TapHandler {
                                acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
                                acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
                                onTapped:appearanceBack.clicked()
                            }
                        }
                        Label {
                            Layout.fillWidth:true
                            text:pageActions.section==="color"?qsTr("Page color"):qsTr("Page pattern")
                            color:root.uiOnSurface;font.weight:Font.Medium
                        }
                    }
                    ColumnLayout {
                        id:colorEditor
                        visible:pageActions.section==="color"
                        Layout.fillWidth:true
                        spacing:SettingGap.related
                        property bool customMode:false
                        property real hue:0
                        property real saturation:0
                        property real value:1
                        readonly property color chosen:Qt.hsva(hue,saturation,value,1)
                        readonly property var authored:canvas.documentPaint.catalog?.paper
                        function loadCurrent(){
                            const c=canvas.effectivePaperColor
                            hue=Math.max(0,c.hsvHue);saturation=c.hsvSaturation;value=c.hsvValue
                            colorHex.text=hex()
                        }
                        function rgb(){return [chosen.r,chosen.g,chosen.b].map(n=>Math.round(n*255))}
                        function hex(){return root.hex(rgb())}
                        function preview(){
                            if(!pageActions.opened||pageActions.section!=="color"||!pageActions.targetActive)return
                            canvas.previewPaperColor(chosen)
                            colorHex.text=hex()
                        }
                        function cancelPreview(){
                            canvas.clearPaperColorPreview()
                            loadCurrent()
                        }
                        function commit(){
                            const saved=pageActions.setColor(rgb(),null)
                            canvas.clearPaperColorPreview()
                            if(!saved)loadCurrent()
                            else colorHex.text=hex()
                        }
                        function choose(rgb,slot){
                            pageActions.setColor(rgb,slot)
                            canvas.clearPaperColorPreview()
                            loadCurrent()
                        }
                        ComboBox {
                            objectName:"pageColorSource"
                            Layout.fillWidth:true
                            implicitHeight:root.touchTarget
                            Accessible.name:qsTr("Paper color source")
                            model:[qsTr("Device paper"),qsTr("Fixed color")].concat(root.documentSlotKeys.map(key=>root.documentSlot(key).label),
                                colorEditor.authored?.slot&&!root.documentSlot(colorEditor.authored.slot)?[qsTr("Unavailable palette color")]:[])
                            currentIndex:!colorEditor.authored?0:!colorEditor.authored.slot?1:root.documentSlotKeys.includes(colorEditor.authored.slot)?2+root.documentSlotKeys.indexOf(colorEditor.authored.slot):model.length-1
                            onActivated:i=>{
                                if(i===0)colorEditor.choose(null,null)
                                else if(i===1)colorEditor.commit()
                                else {
                                    const key=root.documentSlotKeys[i-2]
                                    if(key)colorEditor.choose(root.documentSlot(key).rgb,key)
                                }
                            }
                        }
                        Style.ControlGroup {
                            Layout.fillWidth:true
                            joinMode:"joined"
                            outerRadius:12
                            Repeater {
                                model:[qsTr("Palette"),qsTr("Custom")]
                                delegate:Button {
                                    id:colorMode
                                    required property int index
                                    required property string modelData
                                    Layout.fillWidth:true;Layout.preferredWidth:1
                                    implicitHeight:root.touchTarget
                                    text:modelData
                                    objectName:index===0?"pageColorPaletteMode":"pageColorCustomMode"
                                    readonly property bool selected:colorEditor.customMode===(index===1)
                                    Accessible.checkable:true
                                    Accessible.checked:selected
                                    background:Style.Surface {
                                        tones:notebookTones
                                        color:colorMode.selected||colorMode.down?root.uiSelected:root.uiSurface
                                        border.color:colorMode.selected||colorMode.activeFocus?root.uiPrimary:root.uiOutline
                                        border.width:colorMode.selected?2:1
                                    }
                                    onClicked:{
                                        if(selected)return
                                        colorEditor.cancelPreview()
                                        colorEditor.customMode=index===1
                                    }
                                    TapHandler {
                                        acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
                                        acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
                                        onTapped:colorMode.clicked()
                                    }
                                }
                            }
                        }
                        SwatchPaletteSelector {visible:!colorEditor.customMode}
                        Flow {
                            visible:!colorEditor.customMode
                            Layout.fillWidth:true
                            Layout.preferredHeight:implicitHeight
                            spacing:4
                            Repeater {
                                model:root.paletteEntries(root.activeColorParameter,root.activePaletteName||(!root.activeColorParameter?Colors.defaultSwatches:""))
                                delegate:Button {
                                    id:paperSwatch
                                    required property var modelData
                                    required property int index
                                    width:root.touchTarget;height:root.touchTarget
                                    objectName:"pageColorSwatch-"+index
                                    Accessible.name:qsTr("Paper color %1").arg(modelData[0])
                                    readonly property bool selected:!!colorEditor.authored&&!colorEditor.authored.slot&&root.hex(colorEditor.authored.fallback)===root.hex(modelData[1])
                                    background:Rectangle {
                                        radius:6;color:root.rgb(paperSwatch.modelData[1])
                                        border.color:paperSwatch.selected||paperSwatch.activeFocus?root.uiPrimary:root.uiOutline
                                        border.width:paperSwatch.selected?3:1
                                    }
                                    contentItem:Label {
                                        text:paperSwatch.selected?"✓":""
                                        color:root.rgb(paperSwatch.modelData[1]).hslLightness>.5?"#111111":"#ffffff"
                                        horizontalAlignment:Text.AlignHCenter;verticalAlignment:Text.AlignVCenter
                                    }
                                    onClicked:colorEditor.choose(modelData[1],null)
                                    TapHandler {
                                        acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
                                        acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
                                        onTapped:paperSwatch.clicked()
                                    }
                                }
                            }
                        }
                        Canvas {
                            id:hueRing
                            visible:colorEditor.customMode
                            objectName:"pageColorHue"
                            Layout.alignment:Qt.AlignHCenter
                            Layout.preferredWidth:Math.min(180,colorEditor.width)
                            Layout.preferredHeight:width
                            onWidthChanged:requestPaint()
                            onHeightChanged:requestPaint()
                            property real hue:colorEditor.hue
                            onHueChanged:requestPaint()
                            onVisibleChanged:if(visible)requestPaint()
                            onPaint:{
                                const c=getContext("2d"),r=width*.39
                                c.clearRect(0,0,width,height)
                                c.lineWidth=width*.16
                                for(let i=0;i<180;i++){
                                    c.strokeStyle=Qt.hsva(i/180,1,1,1)
                                    c.beginPath();c.arc(width/2,height/2,r,i*Math.PI/90,(i+1.15)*Math.PI/90);c.stroke()
                                }
                                const a=hue*Math.PI*2
                                c.beginPath();c.arc(width/2+r*Math.cos(a),height/2+r*Math.sin(a),6,0,2*Math.PI)
                                c.lineWidth=2;c.strokeStyle="white";c.stroke()
                                c.lineWidth=1;c.strokeStyle="#222222";c.stroke()
                            }
                            Rectangle {
                                anchors.centerIn:parent
                                width:parent.width*.53;height:width;radius:width/2
                                color:colorEditor.chosen;border.color:root.uiOutline
                            }
                            MouseArea {
                                anchors.fill:parent
                                preventStealing:true
                                function sample(x,y){
                                    const dx=x-width/2,dy=y-height/2
                                    if(Math.abs(dx)+Math.abs(dy)<2)return
                                    colorEditor.hue=(Math.atan2(dy,dx)/(2*Math.PI)+1)%1
                                    colorEditor.preview()
                                }
                                onPressed:m=>sample(m.x,m.y)
                                onPositionChanged:m=>{if(pressed)sample(m.x,m.y)}
                                onReleased:colorEditor.commit()
                                onCanceled:colorEditor.cancelPreview()
                            }
                        }
                        Canvas {
                            id:shadePlane
                            visible:colorEditor.customMode
                            objectName:"pageColorShade"
                            Layout.fillWidth:true;Layout.preferredHeight:104
                            property real hue:colorEditor.hue
                            property real saturation:colorEditor.saturation
                            property real value:colorEditor.value
                            onHueChanged:requestPaint()
                            onSaturationChanged:requestPaint()
                            onValueChanged:requestPaint()
                            onWidthChanged:requestPaint()
                            onHeightChanged:requestPaint()
                            onVisibleChanged:if(visible)requestPaint()
                            onPaint:{
                                const c=getContext("2d")
                                let g=c.createLinearGradient(0,0,width,0)
                                g.addColorStop(0,"white");g.addColorStop(1,Qt.hsva(hue,1,1,1))
                                c.fillStyle=g;c.fillRect(0,0,width,height)
                                g=c.createLinearGradient(0,0,0,height)
                                g.addColorStop(0,"#00000000");g.addColorStop(1,"black")
                                c.fillStyle=g;c.fillRect(0,0,width,height)
                                c.beginPath();c.arc(Math.max(6,Math.min(width-6,saturation*width)),Math.max(6,Math.min(height-6,(1-value)*height)),5,0,2*Math.PI)
                                c.lineWidth=2;c.strokeStyle="white";c.stroke()
                                c.lineWidth=1;c.strokeStyle="black";c.stroke()
                            }
                            MouseArea {
                                anchors.fill:parent
                                preventStealing:true
                                function sample(x,y){
                                    colorEditor.saturation=Math.max(0,Math.min(1,x/width))
                                    colorEditor.value=1-Math.max(0,Math.min(1,y/height))
                                    colorEditor.preview()
                                }
                                onPressed:m=>sample(m.x,m.y)
                                onPositionChanged:m=>{if(pressed)sample(m.x,m.y)}
                                onReleased:colorEditor.commit()
                                onCanceled:colorEditor.cancelPreview()
                            }
                        }
                        RowLayout {
                            visible:colorEditor.customMode
                            Layout.fillWidth:true
                            Rectangle{color:colorEditor.chosen;radius:6;border.color:root.uiOutline;Layout.preferredWidth:48;Layout.preferredHeight:48}
                            SettingField {
                                id:colorHex
                                objectName:"pageColorHex"
                                Layout.fillWidth:true
                                Accessible.name:qsTr("Custom paper RGB")
                                validator:RegularExpressionValidator{regularExpression:/#[0-9a-fA-F]{6}/}
                                onAccepted:if(acceptableInput)colorEditor.choose(root.parsePaintHex(text),null)
                            }
                        }
                        Label {
                            visible:colorEditor.customMode
                            Layout.fillWidth:true
                            color:root.uiOnSurfaceVariant
                            text:qsTr("H %1°  ·  S %2%  ·  L %3%").arg(Math.round(Math.max(0,colorEditor.chosen.hslHue)*360)).arg(Math.round(colorEditor.chosen.hslSaturation*100)).arg(Math.round(colorEditor.chosen.hslLightness*100))
                        }
                    }
                    ColumnLayout {
                        visible:pageActions.section==="pattern"
                        Layout.fillWidth:true
                        spacing:SettingGap.related
                        Repeater {
                            model:[[0,1,2],[3,4]]
                            delegate:Style.ControlGroup {
                                id:patternGroup
                                required property var modelData
                                Layout.fillWidth:true
                                joinMode:"joined"
                                outerRadius:12
                                columns:modelData.length
                                Repeater {
                                    model:patternGroup.modelData
                                    delegate:Button {
                                        id:patternChoice
                                        required property int modelData
                                        Layout.fillWidth:true;Layout.preferredWidth:1;Layout.minimumWidth:0
                                        implicitHeight:82
                                        objectName:"pagePatternChoice-"+modelData
                                        text:[qsTr("Plain"),qsTr("Ruled"),qsTr("Grid"),qsTr("Hex"),qsTr("Dots")][modelData]
                                        readonly property bool selected:root.paperStyle.pattern===modelData
                                        Accessible.name:text
                                        background:Style.Surface {
                                            tones:notebookTones
                                            color:patternChoice.selected||patternChoice.down?root.uiSelected:root.uiSurface
                                            border.color:patternChoice.selected||patternChoice.activeFocus?root.uiPrimary:root.uiOutline
                                            border.width:patternChoice.selected?2:1
                                        }
                                        contentItem:ColumnLayout {
                                            spacing:3
                                            PaperPatternSample {
                                                pattern:patternChoice.modelData
                                                Layout.fillWidth:true;Layout.preferredHeight:44
                                            }
                                            Label {
                                                Layout.fillWidth:true;text:patternChoice.text
                                                horizontalAlignment:Text.AlignHCenter
                                                font.pixelSize:12;elide:Text.ElideRight
                                            }
                                        }
                                        onClicked:pageActions.setPattern({pattern:modelData})
                                        TapHandler {
                                            acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
                                            acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
                                            onTapped:patternChoice.clicked()
                                        }
                                    }
                                }
                            }
                        }
                        GridLayout {
                            Layout.fillWidth:true
                            columns:2
                            Label{visible:root.paperStyle.pattern>1;text:root.paperStyle.pattern===3?qsTr("Hex side"):qsTr("Horizontal")}
                            SpinBox {
                                objectName:"pagePatternSpacingX"
                                visible:root.paperStyle.pattern>1
                                Layout.fillWidth:true
                                from:8;to:512;editable:true
                                value:Math.round(root.paperStyle.x)
                                onValueModified:pageActions.setPattern({x:value})
                            }
                            Label{visible:root.paperStyle.pattern>0&&root.paperStyle.pattern!==3;text:root.paperStyle.pattern===1?qsTr("Line spacing"):qsTr("Vertical")}
                            SpinBox {
                                objectName:"pagePatternSpacingY"
                                visible:root.paperStyle.pattern>0&&root.paperStyle.pattern!==3
                                Layout.fillWidth:true
                                from:8;to:512;editable:true
                                value:Math.round(root.paperStyle.y)
                                onValueModified:pageActions.setPattern({y:value})
                            }
                        }
                    }
                }
            }
        }
    }

    Dialog{
        id:deletePagesDialog
        objectName:"deleteNotebookPagesDialog"
        parent:Overlay.overlay;anchors.centerIn:parent
        modal:true;title:qsTr("Delete pages?")
        property var ids:[]
        property string notebookId:""
        function begin(selection){
            ids=selection.slice()
            notebookId=canvas.notebookPages.id
            open()
        }
        standardButtons:Dialog.NoButton
        Label{
            text:qsTr("Permanently delete %1 selected page(s)? This cannot be undone.").arg(deletePagesDialog.ids.length)
            width:Math.min(320,root.width-64);wrapMode:Text.WordWrap
        }
        footer:DialogButtonBox{
            Button{
                objectName:"cancelDeleteNotebookPages";text:qsTr("Cancel");implicitHeight:root.touchTarget
                onClicked:deletePagesDialog.reject()
            }
            Button{
                objectName:"confirmDeleteNotebookPages";text:qsTr("Delete pages");implicitHeight:root.touchTarget
                palette.buttonText:"#b3261e";onClicked:deletePagesDialog.accept()
            }
        }
        onAccepted:if(notebookId===canvas.notebookPages.id&&canvas.deleteNotebookPages(ids))pagePicker.clearSelection()
    }

    DockUtilityPanel {
        id:notebookExplorerPanel
        objectName:"notebookExplorer"
        onClosed:explorerContent.reset()
        function showExplorer() {
            if(opened){close();return}
            toolLibrary.close()
            open()
        }
        contentItem:ColumnLayout {
            RowLayout {
                Layout.fillWidth:true
                IconButton {
                    glyph:glyphs.arrowRight
                    rotation:180
                    label:qsTr("Back to pages")
                    onClicked:fileMenu.openSection("notebook")
                }
                Label {
                    text:qsTr("Notebooks")
                    Layout.fillWidth:true
                    font.pixelSize:23
                    font.weight:Font.Medium
                }
                IconButton{glyph:glyphs.close;label:qsTr("Close panel");onClicked:notebookExplorerPanel.close()}
            }
            NotebookExplorer {
                id:explorerContent
                Layout.fillWidth:true
                Layout.fillHeight:true
                currentName:canvas.notebookName
                notebooks:visible&&notebookExplorerPanel.opened ? canvas.availableNotebooks : []
                touchTarget:root.touchTarget
                canOpen:!canvas.diagnosticRecording&&!canvas.pageExportBusy&&!canvas.fileImportBusy
                onOpenBook:book=>{
                    if(canvas.openRecentNotebook(book.path))notebookExplorerPanel.close()
                    else problem=canvas.error
                }
                onReturnToPages:fileMenu.openSection("notebook")
                onCreateBook:newNotebook.open()
                onBrowseFiles:{notebookExplorerPanel.close();openDialog.open()}
                onShowFolder:book=>{
                    if(!Qt.openUrlExternally(book.folder))problem=qsTr("Could not open this folder.")
                }
                onForgetBook:book=>canvas.forgetRecentNotebook(book.path)
            }
        }
    }

    DockUtilityPanel {
        id:fileMenu
        objectName:"notebookSidebar"
        property string section:"notebook"
        // All three stops belong to the same utility mount and grip.
        // On very small windows compress the two larger stops rather than
        // making the management list unreachable.
        readonly property real expandedWidth:Math.min(desiredWidth,root.sidebarCapacity)
        readonly property real narrowWidth:Math.min(68,expandedWidth)
        readonly property real quickWidth:Math.min(264,Math.max(narrowWidth+1,expandedWidth*.72),expandedWidth)
        responsiveResize:section==="notebook"
        panelLayouts:section==="notebook"?[
            {mode:"notebook-narrow",minimum:narrowWidth},
            {mode:"notebook-quick",minimum:quickWidth},
            {mode:"notebook-expanded",minimum:expandedWidth}
        ]:null
        readonly property bool narrow:section==="notebook"&&root.displayedSidebar.mode==="notebook-narrow"
        readonly property bool quick:section==="notebook"&&root.displayedSidebar.mode==="notebook-quick"
        readonly property bool expanded:section==="notebook"&&!narrow&&!quick
        padding:narrow?4:quick?8:expanded?0:14
        function showNotebookActions(){
            section="notebookMore"
            root.resizeSidebar(expandedWidth)
        }
        onExpandedChanged:if(opened&&!root.sidebarResizing&&section==="notebook"){
            if(!expanded)pagePicker.clearSelection()
            else Qt.callLater(()=>pagePicker.revealActivePage())
        }
        Connections{
            target:root
            function onSidebarResizingChanged(){
                if(fileMenu.opened&&!root.sidebarResizing&&fileMenu.section==="notebook"){
                    if(!fileMenu.expanded)pagePicker.clearSelection()
                    else Qt.callLater(()=>pagePicker.revealActivePage())
                }
            }
        }
        readonly property bool notebookHome:section==="notebook"
        readonly property bool notebookTransfer:section==="notebookTransfer"
        readonly property bool notebookResources:section==="notebookResources"
        readonly property bool notebookMore:section==="notebookMore"
        readonly property bool appSettings:section==="settings"
        readonly property bool drawingTips:section==="tips"
        readonly property bool diagnostics:section==="diagnostics"
        readonly property bool notebookSection: notebookHome||notebookMore||notebookTransfer||notebookResources
        function openSection(target) {
            if(opened&&section===target){close();return}
            if(settings.opened)settings.close()
            toolLibrary.close()
            paletteManager.close()
            section=target
            open()
        }
        onSectionChanged:{
            if(utilityScroll.contentItem)utilityScroll.contentItem.contentY=0
        }
        contentItem:ColumnLayout {
            spacing:8
            RowLayout {
                Layout.fillWidth:true
                Layout.leftMargin:fileMenu.expanded?12:0
                Layout.rightMargin:fileMenu.expanded?8:0
                Layout.topMargin:fileMenu.expanded?4:0
                spacing:2
                IconButton {
                    visible:fileMenu.diagnostics||fileMenu.drawingTips||(fileMenu.notebookSection&&!fileMenu.notebookHome)
                    glyph:glyphs.arrowRight
                    rotation:180
                    objectName:"notebookPagesTab"
                    label:fileMenu.diagnostics||fileMenu.drawingTips?"Back to app settings":"Back to pages"
                    onClicked:fileMenu.section=fileMenu.diagnostics||fileMenu.drawingTips?"settings":"notebook"
                }
                Label {
                    visible:!fileMenu.notebookHome
                    text:fileMenu.notebookSection ? (fileMenu.notebookResources?qsTr("Resources"):fileMenu.notebookTransfer?qsTr("Import / Export"):qsTr("Notebook actions")) : ({
                        settings:qsTr("App settings"),tips:qsTr("Drawing tips"),diagnostics:qsTr("Diagnostics")
                    })[fileMenu.section]
                    font.pixelSize:23;font.weight:Font.Medium;Layout.fillWidth:true
                    Layout.minimumWidth:0;elide:Text.ElideRight
                }
                ToolButton {
                    objectName:"openDrawingTips"
                    visible:fileMenu.appSettings && sidebarHost.hasToolLayouts
                    text:qsTr("Tips")
                    Accessible.name:qsTr("Drawing tips")
                    implicitHeight:root.touchTarget
                    Layout.minimumWidth:root.touchTarget
                    onClicked:fileMenu.section="tips"
                }
                ToolButton {
                    objectName:"moreNotebookActionsButton"
                    background:Style.Surface {
                        tones:notebookTones
                        color:parent.down||parent.hovered?Qt.alpha(root.uiOnSurface,.07):"transparent"
                    }
                    padding:0
                    visible:fileMenu.notebookHome&&fileMenu.expanded
                    Layout.fillWidth:true;Layout.minimumWidth:0
                    implicitHeight:root.touchTarget
                    Accessible.name:qsTr("%1, notebook actions").arg(canvas.notebookName)
                    onClicked:fileMenu.showNotebookActions()
                    contentItem:Label{
                        objectName:"currentNotebookName";text:canvas.notebookName
                        elide:Text.ElideRight;font.pixelSize:21;font.weight:Font.Medium
                        verticalAlignment:Text.AlignVCenter
                    }
                }
                NotebookIconButton {
                    objectName:"notebookHeaderImport"
                    visible:fileMenu.expanded&&canvas.tools.some(t=>t.file_input&&t.file_input.length)
                    glyph:glyphs.download;label:qsTr("Import")
                    onClicked:fileMenu.section="notebookTransfer"
                }
                NotebookIconButton {
                    objectName:"notebookHeaderShare"
                    visible:fileMenu.expanded
                    glyph:glyphs.share;label:qsTr("Share / Export")
                    enabled:!canvas.diagnosticRecording
                    onClicked:{fileMenu.close();sharePanel.begin()}
                }
                NotebookIconButton {
                    objectName:"notebookHeaderSave"
                    visible:fileMenu.expanded
                    glyph:glyphs.save;label:qsTr("Save notebook")
                    onClicked:canvas.saveWithInlineEdit()
                }
                Label {
                    visible:fileMenu.quick
                    Layout.fillWidth:true;Layout.minimumWidth:0
                    text:pagePicker.pages[pagePicker.index]?.title||qsTr("Page %1").arg(pagePicker.index+1)
                    elide:Text.ElideRight;font.weight:Font.DemiBold
                }
                IconButton{
                    visible:fileMenu.narrow
                    glyph:glyphs.more;label:qsTr("Notebook actions")
                    onClicked:fileMenu.showNotebookActions()
                }
                IconButton{visible:!fileMenu.narrow&&!fileMenu.expanded;glyph:glyphs.close;label:"Close panel";onClicked:fileMenu.close()}
            }
            ColumnLayout {
                id:pagePicker
                objectName:"notebookPagePicker"
                readonly property bool opened:fileMenu.opened&&fileMenu.notebookHome
                readonly property bool staysOpen:fileMenu.quick||fileMenu.narrow||(keepOpen&&root.width>=1000)
                visible:fileMenu.notebookHome
                Layout.fillWidth:true
                Layout.fillHeight:true
                spacing:SettingGap.related
                property bool keepOpen:false
                property bool onlyBookmarks:false
                property bool showHidden:true
                property bool expandedNavigation:false
                readonly property bool pageControlsVisible:fileMenu.quick||(fileMenu.expanded&&expandedNavigation&&!selectionMode)
                property string query:""
                readonly property string normalizedQuery:query.trim().toLowerCase()
                readonly property bool filtered:onlyBookmarks||!showHidden||normalizedQuery!==""
                onQueryChanged:clearSelection()
                onOnlyBookmarksChanged:clearSelection()
                onShowHiddenChanged:clearSelection()
                property bool enteringPage:false
                property string returnPageId:""
                readonly property int returnPageIndex:pages.findIndex(p=>p.id===returnPageId)
                readonly property bool canManage:index>=0&&!canvas.diagnosticRecording&&
                    !canvas.fileImportBusy&&!canvas.pageExportBusy
                readonly property bool canJump:canManage&&pages.length>1
                readonly property var allPages:canvas.notebookPages.pages||[]
                readonly property var pages:allPages.filter(p=>!p.hidden)
                readonly property var visiblePages:allPages.filter((p,i)=>{
                    if(onlyBookmarks&&!p.bookmarked||!showHidden&&p.hidden)return false
                    if(!normalizedQuery)return true
                    const number=String(i+1)
                    if(/^\d+$/.test(normalizedQuery))return number===normalizedQuery
                    const name=p.title||qsTr("Page %1").arg(number)
                    const haystack=[name,number,sheetLabel(p),compactSheetLabel(p),patternLabel(p)].join(" ").toLowerCase()
                    return normalizedQuery.split(/\s+/).every(word=>haystack.includes(word))
                })
                readonly property int bookmarkCount:allPages.filter(p=>p.bookmarked).length
                property var selectedIds:[]
                readonly property bool selectionMode:selectedIds.length>0
                readonly property var clipboard:canvas.notebookPages.clipboard||null
                readonly property var cutIds:clipboard?.kind==="cut"?clipboard.ids:[]
                readonly property bool selectedHidden:allPages.some(p=>selectedIds.includes(p.id)&&p.hidden)
                readonly property bool selectedVisible:allPages.some(p=>selectedIds.includes(p.id)&&!p.hidden)
                readonly property bool canRemoveSelected:selectionMode&&pages.some(p=>!selectedIds.includes(p.id))
                readonly property string pasteAnchor:selectedIds.length===1?selectedIds[0]:(canvas.notebookPages.active||"")
                function toggleSelection(id){
                    if(!fileMenu.expanded||!canManage)return
                    selectedIds=selectedIds.includes(id)?selectedIds.filter(value=>value!==id):selectedIds.concat([id])
                }
                function clearSelection(){selectedIds=[]}
                function applySelection(hidden){
                    if(canvas.setNotebookPagesHidden(selectedIds,hidden))clearSelection()
                }
                onAllPagesChanged:selectedIds=(selectedIds||[]).filter(id=>allPages.some(p=>p.id===id))

                readonly property int index:pages.findIndex(p=>p.id===canvas.notebookPages.active)
                readonly property bool boundedPage:index>=0&&pages[index].width_mm>0&&pages[index].height_mm>0
                readonly property string positionLabel:index<0?"":qsTr("Page %1 of %2").arg(index+1).arg(pages.length)
                onOpenedChanged:{
                    if(opened){
                        keepOpen=!!canvas.uiPreference("keepPagesOpen",false)
                        Qt.callLater(()=>{if(opened)revealActivePage()})
                    }else{
                        onlyBookmarks=false;showHidden=true;query="";enteringPage=false;clearSelection()
                    }
                }
                function close(){if(opened)fileMenu.close()}
                Connections{
                    target:canvas
                    function onNotebookChanged(){
                        pagePicker.returnPageId=""
                        pagePicker.enteringPage=false
                        pagePicker.clearSelection()
                    }
                }
                function beginJump(){
                    if(!canJump)return
                    pageNumberInput.clear()
                    enteringPage=true
                    pageNumberInput.forceActiveFocus()
                }
                function endJump(){
                    enteringPage=false
                    openPageJump.forceActiveFocus()
                }
                function jumpTo(index){
                    if(!canJump||index<0||index>=pages.length)return
                    const current=canvas.notebookPages.active
                    const target=pages[index].id
                    if(target===current){endJump();return}
                    if(canvas.selectNotebookPage(target)){
                        returnPageId=current
                        revealActivePage()
                        endJump()
                    }
                }
                function returnFromJump(){
                    if(!canJump||returnPageIndex<0||returnPageIndex===index)return
                    if(canvas.selectNotebookPage(returnPageId)){
                        returnPageId=""
                        revealActivePage()
                        endJump()
                    }
                }
                function revealActivePage(){
                    const row=visiblePages.findIndex(p=>p.id===canvas.notebookPages.active)
                    if(row>=0)notebookPageList.positionViewAtIndex(row,ListView.Contain)
                }
                function step(delta){
                    if(!canvas.stepNotebookPage(delta))return false
                    if(opened)revealActivePage()
                    return true
                }
                function fit(widthOnly){
                    // Page tools live in the attached sidebar. Use its rendered
                    // extent (including either side or a horizontal dock), not its
                    // requested layout width.
                    const top=Math.max(root.safeMargin,root.guidanceTop+
                        (interactionStrip.visible?interactionStrip.height+root.guidanceContentInset:0))
                    let bottom=canvas.height-root.safeBottomMargin
                    if(dock&&dock.visible&&!sideDock&&dock.y>root.safeMargin)
                        bottom=Math.min(bottom,dock.y)
                    const width=root.guidanceRight-root.guidanceLeft
                    if(width>32&&bottom-top>32)
                        canvas.fitNotebookPage(Qt.rect(root.guidanceLeft,top,width,bottom-top),widthOnly)
                }
                function reorder(source,destination){
                    const target=allPages[destination]?.id
                    if(target&&target!==source)Qt.callLater(()=>{
                        if(opened&&!filtered&&!selectionMode&&canvas.moveNotebookPage(source,target)){
                            const next=allPages.findIndex(p=>p.id===source)
                            if(next>=0)notebookPageList.positionViewAtIndex(next,ListView.Contain)
                        }
                    })
                }
                function patternLabel(page){
                    return [qsTr("Plain"),qsTr("Ruled"),qsTr("Grid"),qsTr("Hex"),qsTr("Dots")][page.pattern||0]||qsTr("Plain")
                }
                function compactSheetLabel(page){
                    if(!(page.width_mm>0))return qsTr("Infinite")
                    const size=sheetLabel(page)
                    return /^A\d+ /.test(size)?"DIN "+size.split(" ")[0]:size
                }
                function sheetLabel(page){
                    if(!(page.width_mm>0))return "Infinite canvas"
                    const sizes=[[841,1189],[594,841],[420,594],[297,420],[210,297],
                        [148,210],[105,148],[74,105],[52,74],[37,52],[26,37]]
                    const w=Math.min(page.width_mm,page.height_mm)
                    const h=Math.max(page.width_mm,page.height_mm)
                    const iso=sizes.findIndex(pair=>pair[0]===w&&pair[1]===h)
                    return iso<0?page.width_mm+" × "+page.height_mm+" mm":
                        "A"+iso+(page.width_mm>page.height_mm?" landscape":" portrait")
                }
                RowLayout {
                    visible:fileMenu.expanded&&pagePicker.selectionMode
                    Layout.fillWidth:true
                    Label {
                        text:qsTr("%1 selected").arg(pagePicker.selectedIds.length)
                        Layout.fillWidth:true
                        font.pixelSize:15
                        font.weight:Font.DemiBold
                    }
                    IconButton{
                        visible:pagePicker.selectionMode
                        glyph:glyphs.close;label:qsTr("Clear page selection")
                        onClicked:pagePicker.clearSelection()
                    }
                }
                RowLayout{
                    visible:fileMenu.expanded&&(pagePicker.selectionMode||pagePicker.clipboard)
                    Layout.fillWidth:true
                    spacing:2
                    IconButton{
                        objectName:"copySelectedNotebookPages"
                        visible:pagePicker.selectionMode
                        glyph:"M 8 8 H 20 V 20 H 8 Z M 4 16 V 4 H 16"
                        label:qsTr("Copy selected pages")
                        enabled:pagePicker.canManage&&pagePicker.selectionMode
                        onClicked:if(canvas.copyNotebookPages(pagePicker.selectedIds))pagePicker.clearSelection()
                    }
                    IconButton{
                        objectName:"cutSelectedNotebookPages"
                        visible:pagePicker.selectionMode
                        glyph:"M 6 4 A 3 3 0 1 0 6 10 A 3 3 0 1 0 6 4 M 6 14 A 3 3 0 1 0 6 20 A 3 3 0 1 0 6 14 M 8 9 L 21 20 M 8 15 L 21 4"
                        label:qsTr("Cut selected pages (move on paste)")
                        enabled:pagePicker.canManage&&pagePicker.selectionMode&&pagePicker.selectedIds.length<pagePicker.allPages.length
                        onClicked:if(canvas.cutNotebookPages(pagePicker.selectedIds))pagePicker.clearSelection()
                    }
                    IconButton{
                        objectName:"pasteNotebookPages"
                        glyph:"M 8 5 H 5 V 21 H 19 V 5 H 16 M 8 3 H 16 V 7 H 8 Z"
                        label:qsTr("Paste pages after selected or current page")
                        enabled:pagePicker.canManage&&!!pagePicker.clipboard&&!pagePicker.cutIds.includes(pagePicker.pasteAnchor)
                        onClicked:if(canvas.pasteNotebookPages(pagePicker.pasteAnchor))pagePicker.clearSelection()
                    }
                    IconButton{
                        objectName:"clearNotebookPageClipboard"
                        visible:!!pagePicker.clipboard
                        glyph:glyphs.close;label:qsTr("Clear page clipboard")
                        onClicked:canvas.clearNotebookPageClipboard()
                    }
                    Item{Layout.fillWidth:true}
                    Button{
                        objectName:"deleteSelectedNotebookPages"
                        visible:pagePicker.selectionMode
                        text:qsTr("Delete")
                        palette.buttonText:"#b3261e"
                        enabled:pagePicker.canManage&&pagePicker.canRemoveSelected
                        implicitHeight:root.touchTarget
                        onClicked:deletePagesDialog.begin(pagePicker.selectedIds)
                    }
                }
                RowLayout{
                    visible:fileMenu.expanded&&pagePicker.selectionMode
                    Layout.fillWidth:true
                    Button{
                        objectName:"hideSelectedNotebookPages";text:qsTr("Hide");Layout.fillWidth:true
                        implicitHeight:root.touchTarget
                        enabled:pagePicker.canManage&&pagePicker.canRemoveSelected&&pagePicker.selectedVisible
                        onClicked:pagePicker.applySelection(true)
                    }
                    Button{
                        objectName:"unhideSelectedNotebookPages";text:qsTr("Unhide");Layout.fillWidth:true
                        implicitHeight:root.touchTarget
                        enabled:pagePicker.canManage&&pagePicker.selectedHidden
                        onClicked:pagePicker.applySelection(false)
                    }
                }
                Label{
                    visible:fileMenu.expanded&&!!pagePicker.clipboard
                    Layout.fillWidth:true;elide:Text.ElideRight;font.pixelSize:12
                    text:pagePicker.clipboard?.kind==="cut"?qsTr("%1 pages pending move").arg(pagePicker.clipboard.count):
                        qsTr("%1 pages copied").arg(pagePicker.clipboard?.count||0)
                    color:root.uiOnSurfaceVariant
                }
                RowLayout {
                    visible:fileMenu.expanded&&!pagePicker.selectionMode
                    Layout.fillWidth:true
                    Layout.leftMargin:12;Layout.rightMargin:8
                    spacing:4
                    Style.SearchField {
                        id:pageSearch
                        objectName:"notebookPageSearch"
                        tones:notebookTones
                        compact:true
                        Layout.fillWidth:true;Layout.minimumWidth:0
                        implicitHeight:root.touchTarget
                        placeholderText:qsTr("Name, number or size")
                        text:pagePicker.query
                        leftPadding:34
                        // Native editing and programmatic clearing share one query.
                        onTextChanged:if(pagePicker.query!==text)pagePicker.query=text
                        ToolGlyph {
                            anchors.left:parent.left;anchors.leftMargin:9;anchors.verticalCenter:parent.verticalCenter
                            width:18;height:18;svg:glyphs.search;ink:root.uiOnSurfaceVariant
                        }
                    }
                    NotebookIconButton {
                        id:pageFilterButton
                        objectName:"pageFilterButton"
                        glyph:glyphs.filter
                        label:qsTr("Page filters")
                        checked:pagePicker.onlyBookmarks||!pagePicker.showHidden
                        onClicked:pageFilters.open()
                        Menu {
                            id:pageFilters
                            x:Math.min(0,parent.width-width);y:parent.height
                            width:Math.min(260,root.width-16)
                            popupType:Popup.Item
                            background:Style.Surface {tones:notebookTones;color:root.uiContainer;border.color:root.uiOutline;border.width:1}
                            PageFilterItem {
                                objectName:"showBookmarkedPages"
                                text:qsTr("Bookmarked only (%1)").arg(pagePicker.bookmarkCount)
                                checkable:true;checked:pagePicker.onlyBookmarks
                                onTriggered:{pagePicker.onlyBookmarks=!pagePicker.onlyBookmarks;pagePicker.revealActivePage()}
                            }
                            PageFilterItem {
                                text:qsTr("Show hidden pages")
                                checkable:true;checked:pagePicker.showHidden
                                onTriggered:pagePicker.showHidden=!pagePicker.showHidden
                            }
                            PageFilterItem {
                                objectName:"keepPagesOpen"
                                text:qsTr("Keep pages open")
                                checkable:true;checked:pagePicker.keepOpen
                                onTriggered:{pagePicker.keepOpen=!pagePicker.keepOpen;canvas.setUiPreference("keepPagesOpen",pagePicker.keepOpen)}
                            }
                            PageFilterItem {
                                objectName:"showPageControls"
                                text:qsTr("Show page navigation controls")
                                checkable:true;checked:pagePicker.expandedNavigation
                                onTriggered:{
                                    pagePicker.expandedNavigation=!pagePicker.expandedNavigation
                                    if(!pagePicker.expandedNavigation&&pagePicker.enteringPage)pagePicker.endJump()
                                }
                            }
                            MenuSeparator{}
                            PageFilterItem {
                                objectName:"bookmarkCurrentPage"
                                readonly property bool marked:pagePicker.pages[pagePicker.index]?.bookmarked??false
                                text:marked?qsTr("Remove current bookmark"):qsTr("Bookmark current page")
                                enabled:pagePicker.canManage
                                onTriggered:canvas.setNotebookPageBookmarked(canvas.notebookPages.active,!marked)
                            }
                        }
                    }
                }
                Label {
                    objectName:"emptyPageBookmarks"
                    text:pagePicker.onlyBookmarks?qsTr("No bookmarked pages match. Change the filters to see all pages."):qsTr("No matching pages.")
                    visible:fileMenu.expanded&&pagePicker.filtered&&!pagePicker.visiblePages.length
                    Layout.fillWidth:true;Layout.leftMargin:12;Layout.rightMargin:12
                    wrapMode:Text.WordWrap
                    color:root.uiOnSurfaceVariant
                }
                NotebookPageList {
                    id:notebookPageList
                    objectName:"notebookPageList"
                    Layout.fillWidth:true
                    Layout.fillHeight:true
                    visible:fileMenu.expanded
                    presenting:pagePicker.opened&&visible
                    onPagePicked:if(!pagePicker.staysOpen)fileMenu.close()
                }
                SidebarScrollView{
                    id:quickAppearance
                    objectName:"quickNotebookAppearance"
                    visible:fileMenu.quick
                    Layout.fillWidth:true;Layout.fillHeight:true
                    clip:true;contentWidth:availableWidth
                    ColumnLayout{
                        width:quickAppearance.availableWidth
                        spacing:6
                        Button{
                            objectName:"quickNotebookColor";Layout.fillWidth:true
                            implicitHeight:root.touchTarget
                            text:qsTr("Page color")
                            enabled:pagePicker.canManage
                            onClicked:paperSettings.begin(true)
                            contentItem:RowLayout{
                                Rectangle{color:canvas.effectivePaperColor;radius:4;width:24;height:24;border.color:root.uiOutline}
                                Label{text:qsTr("Page color");Layout.fillWidth:true;elide:Text.ElideRight}
                            }
                        }
                        RowLayout{
                            Layout.fillWidth:true
                            Rectangle{color:canvas.automaticPatternColor;border.color:root.uiOutline;width:24;height:24;radius:4}
                            Label{text:qsTr("Pattern color · Auto");Layout.fillWidth:true;wrapMode:Text.WordWrap;font.pixelSize:12;color:root.uiOnSurfaceVariant}
                        }
                        PaperPatternSample {
                            objectName:"quickNotebookPatternPreview"
                            Layout.fillWidth:true;Layout.preferredHeight:72
                        }
                        ComboBox{
                            objectName:"quickNotebookPattern";Layout.fillWidth:true;implicitHeight:root.touchTarget
                            Accessible.name:qsTr("Page pattern")
                            model:[qsTr("Plain"),qsTr("Ruled"),qsTr("Grid"),qsTr("Hex"),qsTr("Dots")]
                            currentIndex:root.paperStyle.pattern
                            enabled:pagePicker.canManage
                            onActivated:index=>root.applyPaperStyle(Object.assign({},root.paperStyle,{pattern:index}),false)
                        }
                        Label{visible:root.paperStyle.pattern!==0;text:qsTr("Spacing");font.pixelSize:12;color:root.uiOnSurfaceVariant}
                        ComboBox{
                            objectName:"quickNotebookSpacing";Layout.fillWidth:true;implicitHeight:root.touchTarget
                            visible:root.paperStyle.pattern!==0;enabled:pagePicker.canManage
                            Accessible.name:qsTr("Pattern spacing in millimetres")
                            readonly property var snaps:[5,7,10,15,20]
                            readonly property real units:96/25.4
                            model:[qsTr("Custom")].concat(snaps.map(mm=>qsTr("%1 mm").arg(mm)))
                            currentIndex:{
                                const pitch=root.paperStyle.pattern===1?root.paperStyle.y:root.paperStyle.x
                                const i=snaps.findIndex(mm=>Math.abs(pitch-mm*units)<.01)
                                const equalAxes=Math.abs(root.paperStyle.x-root.paperStyle.y)<.01
                                return i>=0&&(root.paperStyle.pattern===1||root.paperStyle.pattern===3||equalAxes)?i+1:0
                            }
                            onActivated:index=>{
                                if(index===0){paperSettings.begin();return}
                                const pitch=snaps[index-1]*units
                                const style=Object.assign({},root.paperStyle,{y:pitch})
                                if(root.paperStyle.pattern!==1)style.x=pitch
                                if(root.paperStyle.pattern===3)style.y=root.paperStyle.y
                                root.applyPaperStyle(style,false)
                            }
                        }
                        Button{
                            objectName:"quickNotebookDimensions";Layout.fillWidth:true;implicitHeight:root.touchTarget
                            text:pagePicker.index<0?qsTr("Page size"):pagePicker.sheetLabel(pagePicker.pages[pagePicker.index])
                            enabled:pagePicker.canManage
                            onClicked:pageSize.begin(false)
                        }
                    }
                }
                Item{visible:fileMenu.narrow;Layout.fillHeight:true}
                RowLayout {
                    visible:!fileMenu.narrow&&(fileMenu.quick||!pagePicker.selectionMode)
                    Layout.fillWidth:true
                    Layout.leftMargin:fileMenu.expanded?12:0;Layout.rightMargin:fileMenu.expanded?12:0
                    Layout.bottomMargin:fileMenu.expanded&&!pagePicker.pageControlsVisible?12:0
                    Item {visible:fileMenu.expanded;Layout.fillWidth:true}
                    NotebookIconButton {
                        objectName:"addNotebookPageButton"
                        visible:pagePicker.pageControlsVisible
                        glyph:fileMenu.expanded?glyphs.chevronDown:glyphs.add
                        label:qsTr("Choose new page size")
                        enabled:pagePicker.canManage
                        onClicked:pageSize.begin(true)
                    }
                    Button {
                        id:matchingPage
                        objectName:"quickNotebookPage"
                        text:fileMenu.expanded?"+":fileMenu.width<230?qsTr("Add"):qsTr("Add matching")
                        Accessible.name:qsTr("Add matching page")
                        Accessible.description:qsTr("Press and hold to choose a different page size.")
                        Layout.fillWidth:fileMenu.quick
                        Layout.preferredWidth:fileMenu.expanded?56:implicitWidth
                        Layout.preferredHeight:fileMenu.expanded?56:root.touchTarget
                        implicitHeight:root.touchTarget
                        font.pixelSize:fileMenu.expanded?29:14
                        enabled:pagePicker.canManage
                        background:Style.Surface {
                            tones:notebookTones
                            uniform:true
                            radius:fileMenu.expanded?height/2:Style.Metrics.baseRadius
                            color:fileMenu.expanded?(matchingPage.down?Qt.darker(root.uiPrimary,1.15):root.uiPrimary):root.uiSelected
                        }
                        contentItem:Label {
                            text:matchingPage.text
                            font:matchingPage.font
                            horizontalAlignment:Text.AlignHCenter;verticalAlignment:Text.AlignVCenter
                            color:fileMenu.expanded?notebookTones.onAccent:root.uiOnSurface
                        }
                        onPressAndHold:pageSize.begin(true)
                        TapHandler {
                            acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
                            acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
                            gesturePolicy:TapHandler.DragThreshold
                            enabled:matchingPage.enabled
                            onTapped:matchingPage.clicked()
                            onLongPressed:matchingPage.pressAndHold()
                        }
                        onClicked:if(!pageSize.opened&&canvas.continueNotebook()){
                            pagePicker.query="";pagePicker.onlyBookmarks=false
                            if(pagePicker.staysOpen)pagePicker.revealActivePage()
                            else fileMenu.close()
                        }
                    }
                }
                ColumnLayout{
                    visible:fileMenu.narrow
                    Layout.fillWidth:true
                    IconButton{
                        objectName:"narrowNotebookAdd"
                        Layout.alignment:Qt.AlignHCenter;glyph:glyphs.add;label:qsTr("Add matching page")
                        enabled:pagePicker.canManage;onClicked:canvas.continueNotebook()
                    }
                    NotebookTurnButton{
                        objectName:"narrowPreviousNotebookPage"
                        Layout.alignment:Qt.AlignHCenter;delta:-1
                    }
                    Button{
                        objectName:"narrowNotebookPosition"
                        Layout.fillWidth:true
                        text:(pagePicker.index+1)+"/"+pagePicker.pages.length
                        Accessible.name:pagePicker.positionLabel
                        onClicked:root.requestSidebar("notebook-quick")
                    }
                    NotebookTurnButton{
                        objectName:"narrowNextNotebookPage"
                        Layout.alignment:Qt.AlignHCenter;delta:1
                    }
                }
                RowLayout {
                    visible:pagePicker.pageControlsVisible
                    Layout.fillWidth:true
                    Layout.leftMargin:fileMenu.expanded?12:0;Layout.rightMargin:fileMenu.expanded?12:0
                    NotebookTurnButton{
                        objectName:"previousNotebookPage";delta:-1
                    }
                    ColumnLayout {
                        Layout.fillWidth:true
                        spacing:1
                        Button{
                            id:openPageJump
                            objectName:"openPageJump"
                            text:fileMenu.quick&&fileMenu.width<230?(pagePicker.index+1)+"/"+pagePicker.pages.length:pagePicker.positionLabel
                            Accessible.name:qsTr("%1. Go to page").arg(pagePicker.positionLabel)
                            Layout.fillWidth:true;Layout.minimumWidth:0
                            implicitHeight:root.touchTarget
                            enabled:pagePicker.canJump
                            checked:pagePicker.enteringPage
                            onClicked:if(pagePicker.enteringPage)pagePicker.endJump();else pagePicker.beginJump()
                        }
                    }
                    NotebookTurnButton{
                        objectName:"nextNotebookPage";delta:1
                    }
                }
                RowLayout {
                    visible:pagePicker.enteringPage&&pagePicker.pageControlsVisible
                    Layout.fillWidth:true
                    TextField{
                        id:pageNumberInput
                        objectName:"pageNumberInput"
                        Layout.fillWidth:true
                        implicitHeight:root.touchTarget
                        placeholderText:qsTr("Page number (1–%1)").arg(pagePicker.pages.length)
                        Accessible.name:placeholderText
                        inputMethodHints:Qt.ImhDigitsOnly
                        validator:IntValidator{bottom:1;top:Math.max(1,pagePicker.pages.length)}
                        Keys.onEscapePressed:pagePicker.endJump()
                        onAccepted:if(confirmPageJump.enabled)pagePicker.jumpTo(Number(text)-1)
                    }
                    Button{
                        id:confirmPageJump
                        objectName:"confirmPageJump"
                        text:qsTr("Go")
                        highlighted:true
                        implicitHeight:root.touchTarget
                        enabled:pagePicker.canJump&&pageNumberInput.acceptableInput&&
                            Number(pageNumberInput.text)>=1&&Number(pageNumberInput.text)<=pagePicker.pages.length
                        onClicked:pagePicker.jumpTo(Number(pageNumberInput.text)-1)
                    }
                    IconButton{
                        glyph:glyphs.close
                        label:qsTr("Cancel page jump")
                        onClicked:pagePicker.endJump()
                    }
                }
                Button{
                    objectName:"returnFromPageJump"
                    visible:pagePicker.pageControlsVisible&&!pagePicker.enteringPage&&pagePicker.returnPageIndex>=0&&pagePicker.returnPageIndex!==pagePicker.index
                    text:qsTr("Back to page %1").arg(pagePicker.returnPageIndex+1)
                    Layout.fillWidth:true
                    implicitHeight:root.touchTarget
                    enabled:pagePicker.canJump
                    onClicked:pagePicker.returnFromJump()
                }
                RowLayout {
                    visible:pagePicker.pageControlsVisible&&pagePicker.boundedPage&&!pagePicker.enteringPage
                    enabled:!canvas.diagnosticRecording&&!canvas.fileImportBusy&&!canvas.pageExportBusy
                    Layout.fillWidth:true
                    Button {
                        objectName:"fitNotebookPage"
                        text:qsTr("Fit page")
                        Accessible.description:qsTr("Show the whole page upright.")
                        Layout.fillWidth:true
                        implicitHeight:root.touchTarget
                        onClicked:pagePicker.fit(false)
                    }
                    Button {
                        objectName:"fitNotebookWidth"
                        text:qsTr("Fit width")
                        Accessible.description:qsTr("Show the page upright at reading width.")
                        Layout.fillWidth:true
                        implicitHeight:root.touchTarget
                        onClicked:pagePicker.fit(true)
                    }
                }
            }
            Loader {
                objectName:"notebookResourceLibrary"
                visible:fileMenu.notebookResources
                Layout.fillWidth:true
                Layout.fillHeight:true
                active:fileMenu.opened&&visible
                sourceComponent:framePresenters.notebookResources
            }
            SidebarScrollView {
                id:utilityScroll
                visible:!fileMenu.notebookHome&&!fileMenu.notebookResources
                Layout.fillWidth:true;Layout.fillHeight:true
                clip:true
                contentWidth:availableWidth

                ColumnLayout {
                    width:parent ? fileMenu.availableWidth : 0
                    spacing:2
                    CanvasDrawingTips {
                        objectName:"drawingTips"
                        visible:fileMenu.drawingTips
                        Layout.fillWidth:true
                        Layout.topMargin:8
                        theme:sidebarServices
                        fingerDrawing:canvas.fingerDraw
                        onToggleDrawing:canvas.fingerDraw=!canvas.fingerDraw
                        pageSwipe:canvas.threeFingerPageSwipe
                        toolPopup:!!toolPopupHost.capability
                    }
                    UtilitySection{text:qsTr("IMPORT");visible:fileMenu.notebookTransfer}
                    Repeater {
                        model:canvas.tools.filter(t=>t.file_input && t.file_input.length)
                        delegate:UtilityRow {
                            required property var modelData
                            objectName:"import-"+modelData.id
                            visible:fileMenu.notebookTransfer
                            enabled:!canvas.fileImportBusy&&!canvas.pageExportBusy
                            text:modelData.label + "…"
                            onClicked:{fileMenu.close();root.openTool(modelData,null)}
                        }
                    }
                    UtilitySection{text:qsTr("EXPORT");visible:fileMenu.notebookTransfer}
                    UtilityRow {
                        objectName:"exportFromNotebookTab"
                        visible:fileMenu.notebookTransfer
                        text:qsTr("Share / Export…")
                        enabled:!canvas.diagnosticRecording
                        onClicked:{fileMenu.close();sharePanel.begin()}
                    }
                    UtilityRow{objectName:"openNotebookSidebarButton";visible:fileMenu.notebookMore;text:qsTr("Notebooks");onClicked:notebookExplorerPanel.showExplorer()}
                    UtilityRow{objectName:"saveNotebookSidebarButton";visible:fileMenu.notebookMore;text:qsTr("Save notebook");onClicked:canvas.saveWithInlineEdit()}
                    UtilityRow{objectName:"shareNotebookButton";visible:fileMenu.notebookMore;text:qsTr("Share / Export…");onClicked:{fileMenu.close();sharePanel.begin()}}
                    UtilityRow{
                        objectName:"notebookTransferTab";visible:fileMenu.notebookMore&&canvas.tools.some(t=>t.file_input&&t.file_input.length)
                        text:qsTr("Import / Export…");onClicked:fileMenu.section="notebookTransfer"
                    }
                    UtilityRow{
                        objectName:"notebookResourcesTab";visible:fileMenu.notebookMore&&!!framePresenters.notebookResources
                        text:qsTr("Resources…");onClicked:fileMenu.section="notebookResources"
                    }
                    UtilityRow{objectName:"openSavedViews";visible:fileMenu.notebookMore&&framePresenters.entries.length>0;text:qsTr("Saved views");onClicked:savedViewsPanel.open()}
                    UtilityRow{objectName:"openFramesIndex";visible:fileMenu.notebookMore&&framePresenters.entries.length>0;text:qsTr("Frames");onClicked:framesIndexPanel.begin()}
                    UtilityRow{visible:fileMenu.notebookMore;text:qsTr("Add page with custom size");enabled:pagePicker.canManage;onClicked:{fileMenu.section="notebook";pageSize.begin(true)}}
                    UtilityRow{objectName:"renameNotebookButton";visible:fileMenu.notebookMore;text:qsTr("Rename notebook");enabled:pagePicker.canManage;onClicked:{fileMenu.close();renamePage.begin(true)}}
                    Repeater {
                        model:framePresenters.actions
                        delegate:UtilityRow {
                            required property var modelData
                            objectName:modelData.id
                            visible:modelData.notebookTab!=="media"&&fileMenu.notebookMore
                            text:modelData.label
                            enabled:!canvas.diagnosticRecording
                            onClicked:{fileMenu.close();framePresenters.invokeAction(modelData.slot,modelData.id)}
                        }
                    }
                    UtilitySection{text:"APPEARANCE";visible:fileMenu.notebookMore}
                    UtilityRow{objectName:"paperSettingsButton";visible:fileMenu.notebookMore;text:"Canvas paper";disclosure:true;onClicked:{fileMenu.close();paperSettings.begin()}}
                    UtilityRow {
                        objectName:"notebookPalettesButton"
                        visible:fileMenu.notebookMore
                        text:"Palettes · Manage swatches";disclosure:true
                        onClicked:{fileMenu.close();paletteManager.begin(false)}
                    }
                    UtilityRow{objectName:"documentPalettesButton";visible:fileMenu.notebookMore;text:"Document colors · Linked swatches";disclosure:true;Accessible.name:"Document colors";onClicked:{fileMenu.close();documentPalette.begin()}}
                    UtilityRow{text:"Undo";visible:fileMenu.notebookMore&&root.width<400;enabled:canvas.canUndo;onClicked:{fileMenu.close();canvas.undo()}}
                    UtilityRow{text:"Redo";visible:fileMenu.notebookMore&&root.width<400;enabled:canvas.canRedo;onClicked:{fileMenu.close();canvas.redo()}}
                    Label {
                        visible:fileMenu.diagnostics
                        Layout.fillWidth:true;Layout.leftMargin:12;Layout.rightMargin:12
                        text:"Record a reproducible drawing or pen interaction for troubleshooting. The recording stays on this device until you share it."
                        wrapMode:Text.WordWrap;color:root.uiOnSurfaceVariant
                    }
                    UtilityRow {
                        objectName:"diagnosticRecordButton"
                        visible:fileMenu.diagnostics
                        text:canvas.diagnosticRecording?"Stop diagnostic recording":"Record diagnostic"
                        enabled:!canvas.diagnosticAvailable
                        onClicked:{
                            fileMenu.close()
                            if(canvas.diagnosticRecording){if(canvas.stopDiagnostic())diagnosticSave.open()}
                            else diagnosticConsent.open()
                        }
                    }
                    UtilityRow {
                        text:canvas.diagnosticPartial===true?"Save partial diagnostic":"Save pending diagnostic";visible:fileMenu.diagnostics&&canvas.diagnosticAvailable
                        onClicked:{fileMenu.close();diagnosticSave.open()}
                    }
                    UtilityRow {
                        objectName:"discardDiagnosticSidebarButton"
                        text:"Discard pending diagnostic";visible:fileMenu.diagnostics&&canvas.diagnosticAvailable
                        onClicked:{fileMenu.close();diagnosticDiscard.open()}
                    }
                    UtilitySection{text:"INTERACTION";visible:fileMenu.appSettings}
                    UtilityRow{text:root.dockX>0.5?"Move sidebar to left":"Move sidebar to right";visible:fileMenu.appSettings;onClicked:root.changeDockSide()}
                    UtilityRow{objectName:"appInputBindings";text:"Input bindings";visible:fileMenu.appSettings;onClicked:{fileMenu.close();inputSettings.draft=JSON.parse(JSON.stringify(canvas.bindings));inputSettings.open()}}
                    ColumnLayout {
                        visible:fileMenu.appSettings
                        Layout.fillWidth:true
                        Layout.bottomMargin:SettingGap.setting
                        spacing:SettingGap.related
                        Switch {
                            objectName:"quickDrawSetting"
                            text:qsTr("Quick draw");checked:canvas.quickDraw;visible:fileMenu.appSettings
                            enabled:!canvas.diagnosticRecording
                            Accessible.description:quickDrawDescription.text
                            onToggled:canvas.quickDraw=checked
                        }
                        Label {
                            id:quickDrawDescription
                            visible:fileMenu.appSettings
                            Layout.fillWidth:true;Layout.leftMargin:12;Layout.rightMargin:12
                            wrapMode:Text.WordWrap;font.pixelSize:11;color:root.uiOnSurfaceVariant
                            text:qsTr("Skip selection after placing shapes or construction geometry. Required steps and confirmation still apply.")
                        }
                    }
                    Switch {
                        text:"Finger drawing";checked:canvas.fingerDraw;visible:fileMenu.appSettings
                        onToggled:canvas.fingerDraw=checked
                    }
                    Switch {
                        objectName:"threeFingerPageSwipe"
                        text:qsTr("Three-finger page swipe");checked:canvas.threeFingerPageSwipe;visible:fileMenu.appSettings
                        Accessible.description:qsTr("Swipe left or right across the canvas. Turn off if the system reserves this gesture.")
                        onToggled:canvas.threeFingerPageSwipe=checked
                    }
                    Switch {
                        text:"Allow canvas rotation";checked:canvas.rotationEnabled;visible:fileMenu.appSettings
                        onToggled:canvas.rotationEnabled=checked
                    }
                    Switch {
                        objectName:"snapViewportRotation"
                        text:qsTr("Snap near quarter turns");checked:canvas.snapViewRotation;visible:fileMenu.appSettings
                        enabled:canvas.rotationEnabled
                        Accessible.description:qsTr("Magnetically align near 0°, 90°, 180°, or 270° while leaving other angles free.")
                        onToggled:canvas.snapViewRotation=checked
                    }
                    UtilityRow {
                        text:"Reset canvas rotation";visible:fileMenu.appSettings
                        enabled:Math.abs(canvas.viewRotation)>0.000001
                        onClicked:{fileMenu.close();canvas.resetViewRotation()}
                    }
                    Switch {
                        objectName:"snapViewportZoom"
                        text:qsTr("Snap to common zoom levels");checked:canvas.snapViewZoom;visible:fileMenu.appSettings
                        Accessible.description:qsTr("Gently snap near familiar zoom ratios without limiting free zoom.")
                        onToggled:canvas.snapViewZoom=checked
                    }
                    Switch {
                        objectName:"snapViewportPan"
                        text:qsTr("Snap to page alignment");checked:canvas.snapViewPan;visible:fileMenu.appSettings
                        Accessible.description:qsTr("Slowly align a finite page to viewport centre or edges. Infinite pages move freely.")
                        onToggled:canvas.snapViewPan=checked
                    }
                    UtilitySection{text:qsTr("APPEARANCE");visible:fileMenu.appSettings}
                    ComboBox {
                        id:appAppearanceChoice
                        objectName:"appAppearancePalette"
                        visible:fileMenu.appSettings
                        Layout.fillWidth:true
                        Accessible.name:qsTr("App theme palette")
                        textRole:"label";valueRole:"key"
                        model:[{label:qsTr("System · Catppuccin"),key:""}].concat(
                            root.themePalettes.map(p=>({label:p.name,key:p.name})))
                        currentIndex:Math.max(0,root.themePalettes.findIndex(p=>p.name===root.themePaletteName)+1)
                        onActivated:root.selectThemePalette(currentValue)
                    }
                    Label {
                        visible:fileMenu.appSettings
                        Layout.fillWidth:true;wrapMode:Text.WordWrap
                        color:root.uiOnSurfaceVariant
                        text:qsTr("%1 · %2 system mode").arg(root.currentThemeVariant)
                            .arg(root.systemDark?qsTr("dark"):qsTr("light"))
                    }
                    UtilitySection{text:"TROUBLESHOOTING";visible:fileMenu.appSettings}
                    UtilityRow {
                        objectName:"openDiagnosticsSidebarButton"
                        visible:fileMenu.appSettings
                        text:canvas.diagnosticRecording?"Diagnostics · Recording":canvas.diagnosticAvailable?"Diagnostics · Unsaved recording":"Diagnostics"
                        disclosure:true
                        onClicked:fileMenu.section="diagnostics"
                    }
                    Label {
                        Layout.fillWidth:true;visible:fileMenu.diagnostics
                        text:canvas.rendererVersion+" · "+(canvas.gpuTexturesActive?"Accelerated":"Software")
                        font.pixelSize:11;wrapMode:Text.WordWrap;color:root.uiOnSurfaceVariant
                    }
                }
            }
        }
    }
    DockUtilityPanel {
        id:toolLibrary
        objectName: "toolLibraryPopup"
        property string query:""
        readonly property var results:root.shownTools(query)
        desiredWidth:420
        contentItem:ColumnLayout {
            RowLayout {
                Layout.fillWidth:true
                Label{text:"Tools";font.pixelSize:20;font.weight:Font.Medium;Layout.fillWidth:true}
                IconButton{glyph:glyphs.close;label:"Close tools";onClicked:toolLibrary.close()}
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
                    glyph:glyphs.close
                    label:"Clear search"
                    onClicked:{toolLibrary.query="";toolSearch.text=""}
                }
            }
            SidebarScrollView {
                id:categoryScroll
                objectName:"toolCategoryScroll"
                visible:!toolLibrary.query.trim()
                Layout.fillWidth:true
                Layout.preferredHeight:Math.min(144,categoryFlow.implicitHeight)
                clip:true
                contentWidth:availableWidth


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
                            text:ToolLabels.group(canvas.tools.find(t=>t.group?.label===modelData)||{})||modelData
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
            RowLayout {
                id:libraryModeBar
                objectName:"libraryGeometryModes"
                readonly property var modes:ToolLabels.geometryModes(canvas.tools)
                visible:root.toolGroup==="Geometry"&&!toolLibrary.query.trim()&&modes.length>1
                Layout.fillWidth:true
                spacing:4
                ButtonGroup{id:libraryGeometryGroup}
                Repeater {
                    model:libraryModeBar.modes
                    delegate:Button {
                        required property string modelData
                        objectName:"libraryGeometryMode-"+modelData
                        Layout.fillWidth:true
                        text:root.geometryModeLabel(modelData)
                        checkable:true
                        checked:root.geometryMode===modelData
                        ButtonGroup.group:libraryGeometryGroup
                        onClicked:root.selectGeometryMode(modelData)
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
            SidebarFlickable {
                id:libraryScroll
                objectName:"toolLibraryFlickable"
                visible:toolLibrary.results.length>0
                Layout.fillWidth:true;Layout.fillHeight:true;clip:true
                readonly property real availableWidth:Math.max(1,width)
                contentWidth:availableWidth
                contentHeight:libraryGrid.implicitHeight
                flickableDirection:Flickable.VerticalFlick
                boundsBehavior:Flickable.StopAtBounds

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
                            readonly property bool searching:!!toolLibrary.query.trim()
                            readonly property var target:searching?modelData:root.preferredVariant(modelData)
                            property bool selected:canvas.tool===target.id
                            readonly property string caption:searching?ToolLabels.name(modelData):ToolLabels.family(modelData)
                            readonly property string groupCaption:ToolLabels.geometry(modelData)
                                ? root.geometryModeLabel(ToolLabels.geometry(modelData)) : ToolLabels.group(modelData)
                            readonly property bool showGroup:(searching||root.toolGroup==="All")&&
                                !!groupCaption&&groupCaption.toLowerCase()!==caption.toLowerCase()
                            color:selected?root.uiSelected:root.uiContainer
                            border.color:selected?root.uiFocus:root.uiOutline
                            ToolButton {
                                id:tileAction
                                objectName:"library-tool-"+toolTile.modelData.id
                                anchors.left:parent.left;anchors.right:parent.right
                                anchors.bottom:parent.bottom;anchors.top:tilePin.bottom
                                padding:4
                                Accessible.name:toolTile.showGroup?ToolLabels.qualified(toolTile.modelData,toolTile.caption):toolTile.caption
                                Accessible.checkable:true
                                Accessible.checked:toolTile.selected
                                contentItem:Item {
                                    Column {
                                        width:parent.width
                                        anchors.verticalCenter:parent.verticalCenter
                                        spacing:4
                                        ToolGlyph {
                                            anchors.horizontalCenter:parent.horizontalCenter
                                            svg:toolTile.modelData.icon||(toolTile.modelData.icon_color_sample?"":glyphs.allTools)
                                            colorSample:toolTile.modelData.icon_color_sample||""
                                            sampleColorHex:colorSample?root.hex(root.toolColor(toolTile.modelData.id,root.colorRevision)):""
                                            ink:colorSample?root.uiOnSurface:(toolTile.selected?root.uiPrimary:root.uiOnSurface)
                                        }
                                        Label {
                                            objectName:"library-caption-"+toolTile.modelData.id
                                            width:parent.width
                                            horizontalAlignment:Text.AlignHCenter
                                            wrapMode:Text.Wrap;maximumLineCount:2;elide:Text.ElideRight
                                            text:toolTile.caption;font.pixelSize:13
                                            font.weight:toolTile.selected?Font.Medium:Font.Normal;color:root.uiOnSurface
                                        }
                                        Label {
                                            objectName:"library-group-"+toolTile.modelData.id
                                            visible:toolTile.showGroup
                                            width:parent.width
                                            horizontalAlignment:Text.AlignHCenter
                                            elide:Text.ElideRight;text:toolTile.groupCaption
                                            font.pixelSize:10;color:root.uiOnSurfaceVariant
                                            Accessible.ignored:true
                                        }
                                    }
                                }
                                background:Rectangle {
                                    radius:10;color:root.uiOnSurface
                                    opacity:tileAction.down?0.12:tileAction.activeFocus?0.10:tileAction.hovered?0.08:0
                                }
                                onClicked:{toolLibrary.close();root.openTool(toolTile.target)}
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
                                label:pinned?qsTr("Unpin %1").arg(ToolLabels.qualified(toolTile.modelData,toolTile.caption))
                                            :qsTr("Pin %1").arg(ToolLabels.qualified(toolTile.modelData,toolTile.caption))
                                checked:pinned
                                glyph:pinned?glyphs.pushPin:glyphs.addSmall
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
    DockUtilityPanel {
        id: quickPopup
        objectName: "quickSettingsPopup"
        property var parameter: ({})
        property string toolId:""
        property var menuData:({})
        property bool fromSettings:false
        property var current: menuData.panel && parameter.key ? root.resolvedBrushColor(menuData.panel.values,parameter.key) : null
        property var kind: parameter.kind || ({})
        readonly property bool angleDial: kind.type==="number" && parameter.slider_style==="angle"
        function choose(v) { if(root.applyParameter(toolId,parameter.key,v))close() }
        function formatNumber(v) {
            return Number.isFinite(Number(v)) ? String(Number((Number(v)*(parameter.percentage?100:1)).toPrecision(5))) : ""
        }
        desiredWidth:360
        title: parameter.label || "Quick setting"
        // Unsubmitted numeric text is a draft; slider changes apply live.
        onPanelOpened: if(kind.type==="number")quickValue.text=formatNumber(current)
        // Numeric sliders apply immediately; typed text still requires validation.
        onClosed: {advancedColor.close();fromSettings=false}
        contentItem:SidebarScrollView {
            implicitHeight:Math.min(quickPopupBody.implicitHeight,Math.max(100,root.safeHeight-110))
            contentWidth:availableWidth

            clip:true
            ColumnLayout {
            id:quickPopupBody
            width:quickPopup.availableWidth
            spacing:SettingGap.related
            RowLayout {
                Layout.fillWidth:true
                Label{text:quickPopup.title;font.pixelSize:22;Layout.fillWidth:true;elide:Text.ElideRight}
                IconButton{glyph:glyphs.close;label:"Close setting";onClicked:quickPopup.close()}
            }
            PreviewTrack {
                objectName:"popup-live-stroke"
                Layout.fillWidth:true;Layout.preferredHeight:renderedPreview?64:0
                Layout.bottomMargin:renderedPreview?SettingGap.setting:0
                sample:true;toolId:quickPopup.toolId
                values:quickPopup.menuData.panel?quickPopup.menuData.panel.values:({})
                previewEnabled:quickPopup.opened
            }
            RowLayout {
                visible:quickPopup.kind.type==="color"
                Layout.fillWidth:true
                Rectangle {
                    Layout.preferredWidth:28;Layout.preferredHeight:28
                    radius:5
                    color:root.rgb(quickPopup.current)
                    border.color:root.uiOutline
                    Accessible.role:Accessible.Graphic
                    Accessible.name:qsTr("Current color: %1").arg(root.hex(quickPopup.current))
                }
                SwatchPaletteSelector {objectName:"paletteSelector"}
            }
            Flow {
                id:presetFlow
                visible:quickPopup.kind.type==="color"||quickPopup.kind.type==="choice"
                Layout.fillWidth: true
                spacing: 4
                readonly property int choiceColumns:Math.max(1,Math.min(3,(quickPopup.kind.choices||[]).length,Math.floor((width+spacing)/100)))
                Repeater {
                    model:quickPopup.kind.type==="color"?root.paletteEntries(quickPopup.parameter):
                        quickPopup.kind.type==="choice"?(quickPopup.kind.choices||[]):[]
                    delegate: Button {
                        id:presetButton
                        required property var modelData
                        required property int index
                        objectName:"preset-"+quickPopup.parameter.key+"-"+index
                        property var optionValue:modelData[1]
                        text:quickPopup.kind.type==="color"?"":modelData[0]
                        Accessible.name:quickPopup.kind.type==="color"?modelData[0]:text
                        width:quickPopup.kind.type==="color"?root.touchTarget:Math.max(48,Math.floor((presetFlow.width-(presetFlow.choiceColumns-1)*presetFlow.spacing)/presetFlow.choiceColumns))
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
                                svg:glyphs.check
                                ink:visible&&(Number(presetButton.optionValue[0])+Number(presetButton.optionValue[1])+Number(presetButton.optionValue[2])>480)?"#182433":"white"
                            }
                        }
                        background: Rectangle {radius:quickPopup.kind.type==="color"?6:8;color:quickPopup.kind.type==="color"?root.rgb(presetButton.optionValue):(presetButton.highlighted?root.uiSelected:root.uiContainer);border.width:presetButton.highlighted?3:1;border.color:presetButton.highlighted?root.uiPrimary:root.uiOutline}
                        highlighted: !(quickPopup.kind.type==="color"&&quickPopup.menuData.panel?.values.color_slot) && JSON.stringify(optionValue)===JSON.stringify(quickPopup.current)
                        onClicked: quickPopup.choose(optionValue)
                    }
                }
            }
            UtilityRow {
                objectName:"managePalettesButton"
                visible:quickPopup.kind.type==="color"
                text:"Manage swatches…"
                onClicked:paletteManager.begin(true)
            }
            UtilityRow {
                objectName:"manageLinkedPalettesButton"
                visible:quickPopup.kind.type==="color"
                text:"Document palettes…"
                onClicked:{quickPopup.close();documentPalette.begin()}
            }
            Label{
                readonly property string slot:quickPopup.menuData.panel?.values.color_slot||""
                visible:quickPopup.kind.type==="color"&&quickPopup.parameter.key==="color"&&!!slot&&!root.documentSlot(slot)
                Layout.fillWidth:true;wrapMode:Text.WordWrap
                text:"Linked key “"+slot+"” is missing. Using fallback "+root.hex(quickPopup.current)+"."
            }
            Label{
                visible:linkedBrushSwatches.visible
                Layout.topMargin:SettingGap.section
                text:"Linked document swatches";font.pixelSize:12;color:root.uiOnSurfaceVariant
            }
            Flow{
                id:linkedBrushSwatches
                visible:quickPopup.kind.type==="color"&&quickPopup.parameter.key==="color"&&quickPopup.menuData.panel?.values.color_slot!==undefined&&root.documentSlotKeys.length>0
                Layout.fillWidth:true;spacing:4
                Repeater{
                    model:root.documentSlotKeys
                    delegate:Button{
                        required property string modelData
                        id:linkedSwatch
                        readonly property var swatch:root.documentSlot(modelData)
                        objectName:"namedBrushSwatch-"+modelData
                        text:swatch?swatch.label:""
                        highlighted:modelData===quickPopup.menuData.panel?.values.color_slot
                        Accessible.name:"Linked swatch "+text+" ("+modelData+")"
                        leftPadding:24
                        implicitHeight:root.touchTarget
                        background:Rectangle{
                            radius:10;color:linkedSwatch.highlighted?root.uiSelected:root.uiContainer
                            border.color:linkedSwatch.highlighted?root.uiPrimary:root.uiOutline
                        }
                        contentItem:Label{text:linkedSwatch.text;color:root.uiOnSurface;verticalAlignment:Text.AlignVCenter}
                        Rectangle{
                            x:8;anchors.verticalCenter:parent.verticalCenter
                            width:10;height:10;radius:5
                            color:linkedSwatch.swatch?root.rgb(linkedSwatch.swatch.rgb):root.uiOutline
                            border.color:root.uiOutline
                        }
                        onClicked:if(canvas.selectNamedBrushColor(quickPopup.toolId,modelData))quickPopup.close()
                    }
                }
            }
            Label {visible:quickPopup.kind.type==="color" && root.recentColors.length>0;Layout.topMargin:SettingGap.section;text:"Recent colors";font.pixelSize:12;color:root.uiOnSurfaceVariant}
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
                        background:Rectangle{radius:22;color:root.rgb(recentSwatch.modelData);border.color:root.uiOutline}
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
                    advancedColor.anchorBox=root.anchorRect(quickPopup)
                    advancedColor.targetTool=quickPopup.toolId
                    advancedColor.targetKey=quickPopup.parameter.key
                    if(quickPopup.current && quickPopup.current.length===3){
                        root.loadColor(quickPopup.current)
                        advancedColor.open()
                    }
                }
            }
            GuideAngleDial {
                objectName:"quickGuideAngleDial"
                visible:quickPopup.angleDial
                Layout.alignment:Qt.AlignHCenter
                Layout.preferredWidth:Math.min(290,quickPopup.availableWidth)
                Layout.preferredHeight:Math.max(145,Math.min(width,root.safeHeight-215))
                services:root
                descriptor:quickPopup.parameter
                value:Number(quickPopup.current)||0
                onEdited:next=>{
                    quickValue.text=quickPopup.formatNumber(next)
                    root.queueParameter(quickPopup.toolId,quickPopup.parameter.key,next)
                }
                onFinished:root.flushParameter(quickPopup.toolId,quickPopup.parameter.key)
            }
            GridLayout {
                id:quickValueGrid
                visible:quickPopup.kind.type==="number"
                Layout.fillWidth:true
                readonly property bool alongside:!quickPopup.angleDial&&quickPopup.availableWidth>=270
                columns:alongside?3:2
                columnSpacing:SettingGap.inline
                rowSpacing:SettingGap.related
                StylusSlider {
                    id:quickSlider
                    onPenMoved:t=>{
                        const next=toValue(t)
                        quickValue.text=quickPopup.formatNumber(next)
                        root.queueParameter(quickPopup.toolId,quickPopup.parameter.key,next)
                    }
                    onPenFinished:root.flushParameter(quickPopup.toolId,quickPopup.parameter.key)
                    objectName:"quickParameterSlider"
                    visible: quickPopup.kind.type==="number"&&!quickPopup.angleDial
                    Layout.row:0
                    Layout.column:0
                    Layout.columnSpan:quickValueGrid.alongside?1:2
                    Layout.fillWidth:true
                    Layout.minimumWidth:90
                    Layout.preferredHeight:root.touchTarget
                    leftPadding:8;rightPadding:8
                    background:SemanticTrack {
                        objectName:"popup-preview-"+quickPopup.parameter.key
                        x:quickSlider.leftPadding+5;y:(quickSlider.height-height)/2
                        width:quickSlider.availableWidth-10;height:36
                        descriptor:quickPopup.parameter
                        fraction:quickSlider.displayPosition;mirrored:quickSlider.mirrored;tickGroup:"popup";focused:quickSlider.visualFocus
                    }
                    handle:Rectangle {
                        x:quickSlider.leftPadding+(quickSlider.mirrored?1-quickSlider.displayPosition:quickSlider.displayPosition)*(quickSlider.availableWidth-width)
                        y:(quickSlider.height-height)/2
                        width:10;height:40;radius:3;color:"transparent"
                    }
                    from: 0
                    to: 1
                    Accessible.name:quickPopup.parameter.label || "Value"
                    readonly property real displayPosition:pressed?fromValue(toValue(value)):position
                    function toValue(t){return root.sliderValue(quickPopup.parameter,t)}
                    function fromValue(v){return root.sliderFraction(quickPopup.parameter,v)}
                    value: fromValue(Number(quickPopup.current)||0)
                    onMoved: {
                        let next=toValue(value)
                        quickValue.text=quickPopup.formatNumber(next)
                        root.queueParameter(quickPopup.toolId,quickPopup.parameter.key,next)
                    }
                    onPressedChanged:if(!pressed)root.flushParameter(quickPopup.toolId,quickPopup.parameter.key)
                }
                SettingField {
                    id: quickValue
                    objectName:"quickNumericValue"
                    Layout.row:quickValueGrid.alongside||quickPopup.angleDial?0:1
                    Layout.column:quickValueGrid.alongside?1:0
                    Layout.alignment:quickValueGrid.alongside?Qt.AlignRight:Qt.AlignLeft
                    horizontalAlignment:Text.AlignRight
                    widthSample:quickPopup.parameter.percentage?"100.00":"−123.45"
                    unit:quickPopup.angleDial?"°":quickPopup.parameter.percentage?"%":""
                    property real parsedValue:text.trim().length ? Number(text)/(quickPopup.parameter.percentage?100:1) : NaN
                    text: quickPopup.formatNumber(quickPopup.current)
                    Accessible.name:(quickPopup.parameter.label || "Value")+(quickPopup.parameter.percentage?" (percent)":"")
                    inputMethodHints: Qt.ImhFormattedNumbersOnly
                    onAccepted: if (quickApply.enabled) quickPopup.choose(quickPopup.parameter.integer ? Math.round(parsedValue) : parsedValue)
                }
                Button {
                    id: quickApply
                    Layout.row:quickValueGrid.alongside||quickPopup.angleDial?0:1
                    Layout.column:quickValueGrid.alongside?2:1
                    Layout.alignment:Qt.AlignLeft
                    text: "Apply"
                    enabled: Number.isFinite(quickValue.parsedValue) && quickValue.parsedValue>=quickPopup.kind.min && quickValue.parsedValue<=quickPopup.kind.max
                    onClicked: quickPopup.choose(quickPopup.parameter.integer ? Math.round(quickValue.parsedValue) : quickValue.parsedValue)
                }
            }
            }
        }
    }
    DockUtilityPanel {
        id:colorsPanel
        objectName:"colorsSidebar"
        desiredWidth:248
        minimumPanelWidth:198
        contentItem:ColumnLayout {
            spacing:8
            RowLayout {
                Layout.fillWidth:true
                Label{text:"Colors";font.pixelSize:22;font.weight:Font.Medium;Layout.fillWidth:true}
                IconButton{glyph:glyphs.close;label:"Close colors";onClicked:colorsPanel.close()}
            }
            Label {
                Layout.fillWidth:true
                text:root.activeColorParameter?"Active tool: "+(root.activeToolDescriptor.label||canvas.tool):"The active tool has no color."
                elide:Text.ElideRight;color:root.uiOnSurfaceVariant
            }
            SidebarScrollView {
                objectName:"colorsPaletteScroll"
                Layout.fillWidth:true;Layout.fillHeight:true
                contentWidth:availableWidth;clip:true

                ColumnLayout {
                    width:colorsPanel.availableWidth
                    spacing:8
                    Repeater {
                        model:root.paletteChoices
                        delegate:Pane {
                            id:paletteCard
                            required property int index
                            required property var modelData
                            objectName:"sidebar-palette-card-"+index
                            Layout.fillWidth:true
                            padding:6
                            readonly property bool selected:root.activePaletteName===modelData.key
                            readonly property var entries:root.paletteEntries(root.activeColorParameter,modelData.key)
                            function selectCollection() {
                                root.selectSwatchPalette(modelData.key)
                            }
                            background:Rectangle {
                                radius:10;color:paletteCard.selected?root.uiSelected:root.uiContainer
                                border.width:1
                                border.color:paletteCard.selected?root.uiFocus:root.uiOutline
                            }
                            contentItem:ColumnLayout {
                                spacing:0
                                UtilityRow {
                                    objectName:"sidebar-palette-select-"+paletteCard.index
                                    text:paletteCard.modelData.key===Colors.defaultSwatches
                                        ? paletteCard.modelData.shortLabel : paletteCard.modelData.label
                                    Accessible.name:paletteCard.modelData.label
                                    highlighted:paletteCard.selected
                                    Accessible.checkable:true;Accessible.checked:paletteCard.selected
                                    onClicked:paletteCard.selectCollection()
                                }
                                Flow {
                                    id:paletteChips
                                    Layout.fillWidth:true
                                    spacing:2
                                    readonly property int columns:Math.max(1,Math.floor((width+spacing)/36))
                                    readonly property int chipSize:Math.min(40,Math.floor((width+spacing)/columns)-spacing)
                                    Repeater {
                                        model:paletteCard.entries
                                        delegate:ToolButton {
                                            id:paletteChip
                                            required property int index
                                            required property var modelData
                                            objectName:"sidebar-palette-color-"+paletteCard.index+"-"+index
                                            width:paletteChips.chipSize;height:width;padding:0
                                            enabled:!!root.activeColorParameter
                                            Accessible.name:qsTr("%1, %2").arg(paletteCard.modelData.label).arg(modelData[0])
                                            readonly property bool selected:paletteCard.selected && root.activeColor!==null
                                                && root.hex(modelData[1])===root.hex(root.activeColor)
                                            Accessible.checkable:true;Accessible.checked:selected
                                            background:Rectangle {
                                                anchors.centerIn:parent;width:Math.max(1,parent.width-6);height:width;radius:4
                                                color:root.rgb(paletteChip.modelData[1])
                                                border.color:paletteChip.selected||paletteChip.visualFocus?root.uiFocus:root.uiOutline
                                                border.width:paletteChip.selected||paletteChip.visualFocus?2:1
                                            }
                                            onClicked:{
                                                const active=root.activeColorParameter
                                                if(active && root.applyParameter(canvas.tool,active.key,modelData[1]))
                                                    paletteCard.selectCollection()
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            UtilityRow {
                text:qsTr("Use palette default")
                objectName:"sidebarUsePaletteForeground"
                visible:!!root.activeColorParameter&&canvas.canUsePaletteForeground(canvas.tool,root.activeColorParameter.key)
                onClicked:canvas.usePaletteForeground(canvas.tool,root.activeColorParameter.key)
            }
            UtilityRow {
                text:qsTr("Manage swatches…");disclosure:true
                objectName:"sidebarManageSwatches"
                onClicked:paletteManager.begin(false,true)
            }
            UtilityRow {
                text:qsTr("Document palettes…");disclosure:true
                objectName:"sidebarDocumentPalettes"
                onClicked:documentPalette.begin()
            }
        }
    }

    DockUtilityPanel {
        id:paletteManager
        objectName:"paletteManager"
        property var sourceParameter:null
        property bool returnToColors:false
        readonly property var parameter:sourceParameter||root.activeColorParameter
        function begin(colorPopup,fromSidebar){
            sourceParameter=colorPopup?quickPopup.parameter:null
            returnToColors=!!fromSidebar
            open()
        }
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
        desiredWidth:380
        onPanelOpened:{paletteName.text="";selectedSwatch=-1}
        contentItem:ColumnLayout {
            RowLayout {
                Layout.fillWidth:true
                IconButton {
                    visible:paletteManager.returnToColors
                    glyph:glyphs.arrowRight;rotation:180;label:"Back to Colors"
                    onClicked:colorsPanel.open()
                }
                Label{text:"Manage swatches";font.pixelSize:22;font.weight:Font.Medium;Layout.fillWidth:true;elide:Text.ElideRight}
                IconButton{glyph:glyphs.close;label:"Close swatches";onClicked:paletteManager.close()}
            }
            SidebarScrollView {
                Layout.fillWidth:true;Layout.fillHeight:true
            id:paletteManagerScroll
            implicitHeight:Math.min(paletteBody.implicitHeight,Math.max(100,root.safeHeight-110))
            rightPadding:8
            contentWidth:availableWidth
            clip:true

            ColumnLayout {
                id:paletteBody
                objectName:"paletteManagerBody"
                width:paletteManagerScroll.availableWidth
                spacing:SettingGap.related
                SwatchPaletteSelector {
                    objectName:"paletteEditorSelection"
                    Accessible.name:qsTr("Palette to edit")
                    onPalettePicked:paletteManager.selectedSwatch=-1
                }
                SettingField {
                    id:paletteName
                    objectName:"paletteNameField"
                    Layout.fillWidth:true
                    Layout.topMargin:SettingGap.setting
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
                        onClicked:if(root.createPalette(paletteName.text,root.paletteEntries(paletteManager.parameter,root.activePaletteName).map(c=>c[1]))){paletteName.clear();paletteManager.selectedSwatch=-1}
                    }
                    Button {
                        objectName:"renamePaletteButton"
                        Layout.fillWidth:true;Layout.minimumWidth:0;Layout.preferredWidth:1
                        leftPadding:6;rightPadding:6
                        text:"Rename"
                        enabled:!!paletteManager.selected && root.paletteNameAvailable(paletteName.text)
                        onClicked:{
                            let name=paletteName.text.trim(),old=paletteManager.selected.name
                            root.renamePalette(old,name)
                            paletteName.clear()
                        }
                    }
                }
                Label {
                    Layout.fillWidth:true
                    wrapMode:Text.WordWrap
                    visible:!paletteManager.selected
                    text:root.activePaletteName===Colors.defaultSwatches
                        ? qsTr("System swatches follow your device. Duplicate them to edit a custom set.")
                        : root.activePaletteName
                            ? qsTr("This built-in palette is read-only. Duplicate it to make it your own.")
                            : qsTr("Tool presets are contributed by the tool. Duplicate them to edit a custom palette.")
                }
                Label {
                    visible:!!paletteManager.selected
                    Layout.fillWidth:true
                    font.bold:true
                    Layout.topMargin:SettingGap.section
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
                    SettingField {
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
                    Button {
                        Layout.minimumWidth:48;Layout.preferredWidth:48
                        leftPadding:4;rightPadding:4
                        contentItem:ToolGlyph{svg:glyphs.arrowRight;rotation:180}
                        Accessible.name:"Move swatch earlier"
                        enabled:paletteManager.selectedSwatch>0
                        onClicked:paletteManager.moveSwatch(-1)
                    }
                    Button {
                        Layout.minimumWidth:48;Layout.preferredWidth:48
                        leftPadding:4;rightPadding:4
                        contentItem:ToolGlyph{svg:glyphs.arrowRight}
                        Accessible.name:"Move swatch later"
                        enabled:!!paletteManager.selected && paletteManager.selectedSwatch>=0 && paletteManager.selectedSwatch<paletteManager.selected.colors.length-1
                        onClicked:paletteManager.moveSwatch(1)
                    }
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
                ThemePaletteEditor {
                    visible:!!paletteManager.selected
                    Layout.fillWidth:true
                    Layout.topMargin:SettingGap.section
                    Layout.bottomMargin:SettingGap.section
                    paletteEntry:paletteManager.selected
                    surface:root.uiSurface; muted:root.uiOnSurfaceVariant; outline:root.uiOutline
                    foreground:root.uiOnSurface; focusOutline:root.uiFocus; container:root.uiContainer
                    onSaveTheme:appearance=>{
                        if(paletteManager.selected)root.setPaletteTheme(paletteManager.selected.name,appearance)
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
        }
        Dialog {
            id:deletePaletteConfirm
            anchors.centerIn:parent
            modal:true
            title:"Delete palette?"
            standardButtons:Dialog.Cancel|Dialog.Ok
            onAccepted:{
                root.savePalettes(root.namedPalettes.filter(p=>p.name!==root.activePaletteName),Colors.defaultSwatches)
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
            spacing:SettingGap.related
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
                Layout.topMargin:SettingGap.setting
                Rectangle{Layout.fillWidth:true;implicitHeight:36;radius:8;color:root.rgb(quickPopup.current);border.color:root.uiOutline}
                ToolGlyph{svg:glyphs.arrowRight}
                Rectangle{Layout.fillWidth:true;implicitHeight:36;radius:8;color:advancedColor.selected;border.color:root.uiOutline}
            }
            SettingField{
                Layout.alignment:Qt.AlignHCenter
                widthSample:"#WWWWWW"
                Layout.minimumWidth:implicitWidth
                maximumLength:7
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
    Popup {
        id:contextBubble
        objectName:"canvasContextBubble"
        parent:root.contentItem
        property var sections:[]
        property point at:Qt.point(0,0)
        readonly property int pointerSize:9
        readonly property bool below:at.y+height+pointerSize<=root.height-root.safeBottomMargin ||
            at.y-height-pointerSize<root.safeMargin
        modal:false
        focus:true
        closePolicy:Popup.CloseOnEscape | Popup.CloseOnPressOutside
        width:Math.min(296,root.width-16)
        height:Math.min(choices.implicitHeight+pointerSize+16,root.safeHeight)
        x:Math.max(8,Math.min(root.width-width-8,at.x-width/2))
        y:Math.max(root.safeMargin,Math.min(root.height-root.safeBottomMargin-height,
            below?at.y+pointerSize:at.y-height-pointerSize))
        topPadding:below?pointerSize+8:8
        bottomPadding:below?8:pointerSize+8
        leftPadding:8;rightPadding:8
        function openAt(items,position) {
            sections=items
            at=position
            open()
        }
        // Keep focus on the actual action controls in displayed order, even
        // across plugin sections. The same row receives keys and AT actions.
        function focusAction(current, step) {
            const rows=[]
            for (let section=0;section<contextSections.count;++section) {
                const actions=contextSections.itemAt(section).actions
                for (let i=0;i<actions.count;++i)
                    rows.push(actions.itemAt(i))
            }
            if (!rows.length) return
            const index=rows.indexOf(current)
            rows[index<0?(step<0?rows.length-1:0):(index+step+rows.length)%rows.length]
                .forceActiveFocus(step<0?Qt.BacktabFocusReason:Qt.TabFocusReason)
        }
        function revealAction(row) {
            const viewport=contextScroll.contentItem as Flickable
            const y=row.mapToItem(choices,0,0).y
            const maxY=Math.max(0,viewport.contentHeight-viewport.height)
            if (y<viewport.contentY) viewport.contentY=Math.min(maxY,y)
            else if (y+row.height>viewport.contentY+viewport.height)
                viewport.contentY=Math.min(maxY,y+row.height-viewport.height)
        }
        onOpened: {
            contextScroll.contentItem.contentY=0
            Qt.callLater(()=>{if(opened)focusAction(null,1)})
        }
        onClosed:{
            sections=[]
            if(!objectInspector.visible)canvas.forceActiveFocus()
            Qt.callLater(()=>{if(!visible)framePresenters.releaseClipboardSnapshot()})
        }
        background:Item {
            Shape {
                x:Math.max(15,Math.min(contextBubble.width-31,contextBubble.at.x-contextBubble.x-8))
                y:contextBubble.below?0:parent.height
                width:16
                ShapePath {
                    strokeColor:root.uiOutline
                    fillColor:root.uiSurface
                    startX:0;startY:contextBubble.below?contextBubble.pointerSize:-contextBubble.pointerSize
                    PathLine{x:8;y:0}
                    PathLine{x:16;y:contextBubble.below?contextBubble.pointerSize:-contextBubble.pointerSize}
                }
            }
            Rectangle {
                x:0;y:contextBubble.below?contextBubble.pointerSize:0
                width:parent.width;height:parent.height-contextBubble.pointerSize
                radius:root.panelRadius;color:root.uiSurface;border.color:root.uiOutline
            }
        }
        contentItem:SidebarScrollView {
            id:contextScroll
            clip:true
            contentWidth:availableWidth
            Accessible.role:Accessible.Grouping
            Accessible.name:qsTr("Context actions")

            ColumnLayout {
                id:choices
                width:contextBubble.availableWidth
                spacing:1
                Repeater {
                    id:contextSections
                    model:contextBubble.sections
                    delegate:ColumnLayout {
                        id:section
                        Layout.fillWidth:true
                        spacing:1
                        required property var modelData
                        property alias actions:actionRows
                        UtilitySection {
                            text:section.modelData.menu.title
                            elide:Text.ElideRight
                            Accessible.role:Accessible.Heading
                            Accessible.name:text
                        }
                        Repeater {
                            id:actionRows
                            model:section.modelData.menu.choices
                            delegate:UtilityRow {
                                id:actionRow
                                objectName:modelData.pagePaper?"canvasPagePaperAction":"canvasContextAction"
                                required property var modelData
                                text:modelData.label
                                Accessible.role:Accessible.Button
                                Accessible.name:text
                                Accessible.description:section.modelData.menu.title
                                Accessible.focusable:true
                                onActiveFocusChanged:if(activeFocus)contextBubble.revealAction(actionRow)
                                Keys.onDownPressed:contextBubble.focusAction(actionRow,1)
                                Keys.onUpPressed:contextBubble.focusAction(actionRow,-1)
                                Keys.onTabPressed:contextBubble.focusAction(actionRow,1)
                                Keys.onBacktabPressed:contextBubble.focusAction(actionRow,-1)
                                Keys.onReturnPressed:click()
                                Keys.onEnterPressed:click()
                                onClicked:{
                                    const tool=section.modelData.tool
                                    const input=modelData.input
                                    const choice=modelData
                                    const slot=choice.clipboardSlot
                                    const at=contextBubble.at
                                    contextBubble.close()
                                    if(choice.pagePaper){paperSettings.begin();return}
                                    if(slot||choice.clipboardTool){
                                        root.applyPasteChoice(choice,at)
                                        return
                                    }
                                    if(choice.frameAction){
                                        framePresenters.invokeFrameContext(choice,at)
                                        return
                                    }
                                    if(framePresenters.invokeContext(tool,input,canvas.mapToItem(null,at.x,at.y)))return
                                    if(input.context==="properties")objectInspector.openFor(tool,input)
                                    else canvas.action(tool,input)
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
    DockUtilityPanel {
        id: objectInspector
        objectName:"objectPropertyInspector"
        padding:12
        desiredWidth:340
        property string toolId:""
        property string objectId:""
        property var descriptor:({})
        property string editError:""
        // The native inspector returns QVariantMap, not a QObject. In Qt 6.8
        // typed AOT dot lookup on that map can crash before the panel opens.
        function mapValue(map,key){return map[key]}
        function refresh(){
            const next=canvas.objectProperties(toolId,objectId)
            if(!mapValue(next,"object")){close();return}
            descriptor=next
        }
        function openFor(tool,input){
            const result=canvas.actionResult(tool,input)
            if(!mapValue(result,"ok"))return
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
            const ok=mapValue(result,"ok")
            editError=ok?"":String(mapValue(result,"error")||"Edit rejected")
            if(ok)Qt.callLater(refresh)
        }
        onClosed:canvas.forceActiveFocus()
        contentItem:SidebarScrollView {
            clip:true
            contentWidth:availableWidth
            ColumnLayout{
                id:body
                width:parent.width
                spacing:SettingGap.setting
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
                        spacing:SettingGap.related
                        readonly property bool locked:!!modelData.read_only_reason
                        property var references:modelData.references||[]
                        property var choices:modelData.choices||[]
                        RowLayout{
                            Layout.fillWidth:true
                            Label{Layout.fillWidth:true;Layout.minimumWidth:0;text:propertyRow.modelData.label;wrapMode:Text.Wrap}
                            SettingField{
                                id:entry
                                objectName:propertyRow.modelData.toggle?"":"object-property-"+propertyRow.modelData.key
                                visible:!propertyRow.modelData.toggle&&propertyRow.choices.length===0
                                widthSample:"−1234.5678"
                                unit:propertyRow.modelData.unit||""
                                Layout.maximumWidth:Math.max(root.touchTarget,body.width*.43)
                                horizontalAlignment:Text.AlignRight
                                Accessible.name:propertyRow.modelData.label+(unit?" ("+unit+")":"")
                                text:String(Number(Number(propertyRow.modelData.value).toPrecision(8)))
                                readOnly:propertyRow.locked
                                selectByMouse:true
                                inputMethodHints:Qt.ImhFormattedNumbersOnly
                                onAccepted:if(!propertyRow.locked)objectInspector.commit(propertyRow.modelData,text,referenceBox.currentValue)
                            }
                            Switch{
                                objectName:propertyRow.modelData.toggle?"object-property-"+propertyRow.modelData.key:""
                                visible:!!propertyRow.modelData.toggle
                                enabled:!propertyRow.locked
                                checked:propertyRow.modelData.value===1
                                onToggled:objectInspector.commit(propertyRow.modelData,checked?1:0,null)
                            }
                            ComboBox{
                                id:propertyChoice
                                visible:propertyRow.choices.length>0
                                enabled:!propertyRow.locked
                                Layout.preferredWidth:166
                                model:propertyRow.choices
                                textRole:"label";valueRole:"value"
                                currentIndex:propertyRow.choices.findIndex(choice=>choice.value===propertyRow.modelData.value)
                                onActivated:(index)=>objectInspector.commit(propertyRow.modelData,valueAt(index),null)
                            }
                            Button{
                                visible:!propertyRow.modelData.toggle&&!propertyRow.locked&&propertyRow.choices.length===0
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
    DockUtilityPanel {
        id:documentPalette
        objectName:"documentPaletteEditor"
        title:"Document colors"
        desiredWidth:460
        onClosed:canvas.forceActiveFocus()
        property var draft:({presets:{},active:null,paper:null})
        property string editing:""
        readonly property var presetNames:Object.keys(draft.presets||{})
        readonly property var slots:draft.active&&draft.presets[draft.active]?draft.presets[draft.active]:({})
        function has(map,key){return Object.prototype.hasOwnProperty.call(map,key)}
        function put(map,key,value){
            Object.defineProperty(map,key,{value:value,enumerable:true,configurable:true,writable:true})
        }
        function begin(){draft=root.paintDraft();presetName.text="";clearEditor();open()}
        function clearEditor(){editing="";slotKey.text="";slotLabel.text="";slotHex.text="#202020"}
        function selectPreset(name){draft=Object.assign({},draft,{active:name});clearEditor()}
        function makePreset(){
            const name=presetName.text.trim()
            if(!name||has(draft.presets,name))return
            const next=JSON.parse(JSON.stringify(draft))
            put(next.presets,name,JSON.parse(JSON.stringify(slots)))
            next.active=name;draft=next;presetName.text="";clearEditor()
        }
        function updateSlot(){
            const key=editing||slotKey.text.trim()
            if(!draft.active||!key||(!editing&&has(slots,key))||!slotHex.acceptableInput)return
            const next=JSON.parse(JSON.stringify(draft))
            put(next.presets[next.active],key,{label:slotLabel.text.trim()||key,rgb:root.parsePaintHex(slotHex.text)})
            draft=next;clearEditor()
        }
        contentItem:SidebarScrollView {
            id:documentPaletteScroll
            contentWidth:availableWidth
            ColumnLayout {
                width:documentPaletteScroll.availableWidth
                spacing:SettingGap.related
                Label{text:documentPalette.title;font.pixelSize:22;Layout.fillWidth:true}
                Label{Layout.fillWidth:true;wrapMode:Text.WordWrap;text:"Linked brushes and paper follow their keys. Fixed colors never change when you switch palettes."}
                ComboBox{
                    objectName:"documentPaletteChooser"
                    visible:documentPalette.presetNames.length>0
                    Layout.fillWidth:true
                    Accessible.name:"Active document palette"
                    model:documentPalette.presetNames
                    currentIndex:documentPalette.presetNames.indexOf(documentPalette.draft.active)
                    onActivated:documentPalette.selectPreset(currentText)
                }
                Label {
                    visible:documentPalette.presetNames.length===0
                    Layout.fillWidth:true
                    Layout.topMargin:SettingGap.setting
                    wrapMode:Text.Wrap
                    text:qsTr("Create a palette to start linking swatches.")
                    color:root.uiOnSurfaceVariant
                }
                RowLayout {
                    Layout.fillWidth:true
                    SettingField{id:presetName;objectName:"documentPaletteName";Layout.fillWidth:true;placeholderText:"New palette name";maximumLength:64;Accessible.name:"New palette name"}
                    Button{
                        objectName:"createDocumentPalette";text:"Create"
                        enabled:!!presetName.text.trim()&&!documentPalette.has(documentPalette.draft.presets,presetName.text.trim())
                        onClicked:documentPalette.makePreset()
                    }
                }
                UtilitySection {
                    visible:!!documentPalette.draft.active
                    text:qsTr("LINKED SWATCHES")
                    Layout.leftMargin:0
                }
                SidebarScrollView {
                    visible:slotList.implicitHeight>0
                    Layout.fillWidth:true
                    Layout.preferredHeight:Math.min(170,slotList.implicitHeight)
                    contentWidth:availableWidth
                    clip:true
                    Column {
                        id:slotList
                        width:parent.width
                        spacing:2
                        Repeater{
                            model:Object.keys(documentPalette.slots)
                            delegate:Button{
                                required property string modelData
                                width:slotList.width
                                objectName:"editDocumentSwatch-"+modelData
                                id:slotButton
                                readonly property var swatch:documentPalette.slots[modelData]
                                text:swatch.label===modelData?modelData+"  "+root.hex(swatch.rgb):swatch.label+" ("+modelData+")  "+root.hex(swatch.rgb)
                                Rectangle{
                                    x:12;anchors.verticalCenter:parent.verticalCenter;width:16;height:16;radius:8
                                    color:root.rgb(slotButton.swatch.rgb);border.color:root.uiOutline
                                }
                                onClicked:{
                                    documentPalette.editing=modelData;slotKey.text=modelData
                                    const swatch=documentPalette.slots[modelData]
                                    slotLabel.text=swatch.label;slotHex.text=root.hex(swatch.rgb)
                                }
                            }
                        }
                    }
                }
                RowLayout{
                    Layout.fillWidth:true
                    Layout.topMargin:SettingGap.setting
                    visible:!!documentPalette.draft.active
                    SettingField{id:slotKey;objectName:"documentSwatchKey";Layout.fillWidth:true;Layout.preferredWidth:70;placeholderText:"Key";maximumLength:96;readOnly:!!documentPalette.editing;Accessible.name:"Swatch key"}
                    SettingField{id:slotLabel;objectName:"documentSwatchLabel";Layout.fillWidth:true;placeholderText:"Label";maximumLength:96;Accessible.name:"Swatch label"}
                    SettingField{
                        id:slotHex;objectName:"documentSwatchHex";widthSample:"#WWWWWW";placeholderText:"#000000";maximumLength:7
                        validator:RegularExpressionValidator{regularExpression:/#[0-9a-fA-F]{6}/}
                        Accessible.name:"Swatch RGB hex"
                    }
                }
                RowLayout {
                    visible:!!documentPalette.draft.active
                    Button{
                        objectName:"storeDocumentSwatch"
                        text:documentPalette.editing?"Update swatch":"Add swatch"
                        enabled:slotHex.acceptableInput&&!!slotKey.text.trim()&&
                            (!!documentPalette.editing||!documentPalette.has(documentPalette.slots,slotKey.text.trim()))
                        onClicked:documentPalette.updateSlot()
                    }
                    Button{text:"New swatch";visible:!!documentPalette.editing;onClicked:documentPalette.clearEditor()}
                    Button{
                        text:"Remove swatch";visible:!!documentPalette.editing
                        onClicked:{
                            const next=JSON.parse(JSON.stringify(documentPalette.draft))
                            delete next.presets[next.active][documentPalette.editing]
                            documentPalette.draft=next;documentPalette.clearEditor()
                        }
                    }
                }
                RowLayout {
                    Item{Layout.fillWidth:true}
                    Button{objectName:"cancelDocumentPalette";text:"Cancel";onClicked:documentPalette.close()}
                    Button{
                        id:commitDocumentPalette
                        objectName:"applyDocumentPalette";text:"Save and activate"
                        enabled:!!documentPalette.draft.active
                        implicitHeight:root.touchTarget
                        background:Rectangle{radius:16;color:commitDocumentPalette.enabled?root.uiPrimary:root.uiContainer}
                        contentItem:Label{text:commitDocumentPalette.text;color:commitDocumentPalette.enabled?"white":root.uiOnSurface;horizontalAlignment:Text.AlignHCenter;verticalAlignment:Text.AlignVCenter}
                        onClicked:if(canvas.setDocumentPaint(documentPalette.draft))documentPalette.close()
                    }
                }
            }
        }
    }

    DockUtilityPanel {
        id:paperSettings
        objectName:"paperSettings"
        title:pageColorOnly?qsTr("Page color"):qsTr("Canvas paper")
        property bool pageColorOnly:false
        property bool returnToNotebook:false
        property string returnNotebookMode:"notebook-expanded"
        property bool documentColor:false
        property string slot:""
        property real originalX:32
        property real originalY:32
        function begin(colorOnly=false){
            returnToNotebook=pagePicker.opened
            returnNotebookMode=root.sidebarPresentation.mode
            pageColorOnly=!!colorOnly
            originalX=root.paperStyle.x;originalY=root.paperStyle.y
            paperPattern.currentIndex=root.paperStyle.pattern
            customPaper.checked=root.paperStyle.customColor
            const authored=canvas.documentPaint.catalog?.paper
            slot=authored&&authored.slot?authored.slot:""
            documentColor=!!authored
            paperColor.text=authored?root.hex(authored.fallback):root.paperStyle.color
            paperX.value=Math.round(root.paperStyle.x)
            paperY.value=Math.round(root.paperStyle.y)
            open()
        }
        desiredWidth:380
        onClosed:{
            const reopen=returnToNotebook,mode=returnNotebookMode
            returnToNotebook=false
            pageColorOnly=false
            canvas.forceActiveFocus()
            if(reopen)Qt.callLater(()=>{
                if(!root.sidebarUtility){fileMenu.openSection("notebook");root.requestSidebar(mode)}
            })
        }
        contentItem:SidebarScrollView {
            id:paperSettingsScroll
            contentWidth:availableWidth
            ColumnLayout {
                width:paperSettingsScroll.availableWidth
                spacing:SettingGap.related
                Label{text:paperSettings.title;font.pixelSize:22;Layout.fillWidth:true}
                Label{visible:!paperSettings.pageColorOnly;text:qsTr("Spacing is in canvas units.");wrapMode:Text.WordWrap;Layout.fillWidth:true;Layout.bottomMargin:SettingGap.setting}
                UtilitySection {visible:!paperSettings.pageColorOnly;text:qsTr("PATTERN");Layout.leftMargin:0}
                ComboBox {
                    id:paperPattern
                    objectName:"paperPattern"
                    visible:!paperSettings.pageColorOnly
                    Accessible.name:"Paper pattern"
                    Layout.fillWidth:true
                    model:["Plain","Ruled","Rectangular grid","Hexagonal grid","Dot grid"]
                }
                GridLayout {
                    columns:2
                    visible:!paperSettings.pageColorOnly&&paperPattern.currentIndex>0
                    Label {
                        visible:paperX.visible
                        text:paperPattern.currentIndex===3?"Hex side length":"Horizontal spacing"
                    }
                    SpinBox {
                        id:paperX
                        objectName:"paperX"
                        Accessible.name:paperPattern.currentIndex===3?"Hex side length":"Horizontal spacing"
                        visible:paperPattern.currentIndex>1
                        editable:true;from:8;to:512
                    }
                    Label{visible:paperY.visible;text:paperPattern.currentIndex===1?"Line spacing":"Vertical spacing"}
                    SpinBox {
                        id:paperY
                        objectName:"paperY"
                        Accessible.name:paperPattern.currentIndex===1?"Line spacing":"Vertical spacing"
                        visible:paperPattern.currentIndex!==3
                        editable:true;from:8;to:512
                    }
                }
                UtilitySection {text:qsTr("PAPER COLOR");Layout.leftMargin:0}
                ComboBox{
                    objectName:"paperPaintSource"
                    Accessible.name:"Paper color source"
                    Layout.fillWidth:true
                    model:["Device paper color","Fixed document RGB"].concat(root.documentSlotKeys.map(key=>root.documentSlot(key).label+" ("+key+")"),
                        paperSettings.slot&&!root.documentSlot(paperSettings.slot)?["Unavailable ("+paperSettings.slot+")"]:[])
                    currentIndex:!paperSettings.documentColor?0:!paperSettings.slot?1:
                        root.documentSlot(paperSettings.slot)?2+root.documentSlotKeys.indexOf(paperSettings.slot):model.length-1
                    onActivated:index=>{
                        paperSettings.documentColor=index>0
                        paperSettings.slot=index<2?"":(root.documentSlotKeys[index-2]||paperSettings.slot)
                        const chosen=root.documentSlot(paperSettings.slot)
                        if(chosen)paperColor.text=root.hex(chosen.rgb)
                    }
                }
                Label{
                    visible:paperSettings.documentColor&&!!paperSettings.slot&&!root.documentSlot(paperSettings.slot)
                    Layout.fillWidth:true;wrapMode:Text.WordWrap
                    text:"This palette lacks the selected Paper key. Using the saved fallback instead."
                }
                CheckBox{id:customPaper;objectName:"customPaper";visible:!paperSettings.pageColorOnly&&!paperSettings.documentColor;text:"Custom device color"}
                SettingField {
                    id:paperColor
                    objectName:"paperColor"
                    visible:paperSettings.documentColor||(!paperSettings.pageColorOnly&&customPaper.checked)
                    Accessible.name:paperSettings.slot?"Paper fallback RGB hex":"Paper RGB hex"
                    placeholderText:"#faf9f4"
                    widthSample:"#WWWWWW"
                    validator:RegularExpressionValidator{regularExpression:/#[0-9a-fA-F]{6}/}
                }
                RowLayout {
                    Layout.fillWidth:true
                    Layout.topMargin:SettingGap.section
                    Item{Layout.fillWidth:true}
                    Button{text:"Cancel";onClicked:paperSettings.close()}
                    Button {
                        id:commitPaperStyle
                        objectName:"applyPaperSettings"
                        text:"Apply"
                        enabled:(!paperSettings.documentColor&&(paperSettings.pageColorOnly||!customPaper.checked))||paperColor.acceptableInput
                        implicitHeight:root.touchTarget
                        background:Rectangle{radius:16;color:commitPaperStyle.enabled?root.uiPrimary:root.uiContainer}
                        contentItem:Label{text:commitPaperStyle.text;color:commitPaperStyle.enabled?"white":root.uiOnSurface;horizontalAlignment:Text.AlignHCenter;verticalAlignment:Text.AlignVCenter}
                        onClicked:{
                            const draft=root.paintDraft()
                            const paper=paperSettings.documentColor?{slot:paperSettings.slot||null,fallback:root.parsePaintHex(paperColor.text)}:null
                            if(JSON.stringify(draft.paper)!==JSON.stringify(paper)){
                                draft.paper=paper
                                if(!canvas.setDocumentPaint(draft))return
                            }
                            if(!paperSettings.pageColorOnly&&!root.applyPaperStyle({pattern:paperPattern.currentIndex,
                                customColor:paperSettings.documentColor?root.paperStyle.customColor:customPaper.checked,
                                color:paperSettings.documentColor?root.paperStyle.color:paperColor.text,
                                x:paperX.value===Math.round(paperSettings.originalX)?paperSettings.originalX:paperX.value,
                                y:paperY.value===Math.round(paperSettings.originalY)?paperSettings.originalY:paperY.value},true))return
                            paperSettings.close()
                        }
                    }
                }
            }
        }
    }


    Dialog {
        id:renamePage
        objectName:"renamePageDialog"
        parent:Overlay.overlay;anchors.centerIn:parent
        title:notebook?qsTr("Rename notebook"):qsTr("Rename page");modal:true
        standardButtons:Dialog.Ok|Dialog.Cancel
        property bool notebook:false
        property string pageId:""
        function begin(wholeNotebook,targetId=canvas.notebookPages.active){notebook=wholeNotebook;pageId=targetId;open()}
        onOpened:{
            renameText.text=notebook?canvas.notebookName:canvas.pageTitle(pageId)
            renameText.forceActiveFocus();renameText.selectAll()
        }
        onAccepted:notebook?canvas.renameNotebook(renameText.text):canvas.renameNotebookPage(pageId,renameText.text)
        TextField {
            id:renameText;objectName:"pageTitleInput";maximumLength:80
            placeholderText:renamePage.notebook?qsTr("Notebook name"):qsTr("Page name");Accessible.name:placeholderText
            implicitWidth:Math.min(root.width-72,300);implicitHeight:root.touchTarget
            onAccepted:renamePage.accept()
        }
    }
    DockUtilityPanel {
        id:pageSize
        objectName:"notebookPageSizeDialog"
        title:!adding?qsTr("Change page size"):
            pagePicker.index===pagePicker.pages.length-1?qsTr("Add page"):qsTr("Insert after current page")
        property bool adding:true
        property bool returnToNotebook:false
        property string returnNotebookMode:"notebook-expanded"
        desiredWidth:390
        function begin(add) {
            returnToNotebook=pagePicker.opened
            returnNotebookMode=root.sidebarPresentation.mode
            if(returnToNotebook)fileMenu.close()
            adding=add
            const current=(canvas.notebookPages.pages||[]).find(p=>p.id===canvas.notebookPages.active)
            sheetSize.currentIndex=add?5:current&&current.width_mm>0?12:0
            sheetOrientation.currentIndex=0
            pageWidth.text=String(!add&&current&&current.width_mm>0?current.width_mm:210)
            pageHeight.text=String(!add&&current&&current.height_mm>0?current.height_mm:297)
            open()
        }
        function finish(){close()}
        onClosed:{
            const reopen=returnToNotebook,mode=returnNotebookMode
            returnToNotebook=false
            if(reopen)Qt.callLater(()=>{
                if(!root.sidebarUtility){fileMenu.openSection("notebook");root.requestSidebar(mode)}
            })
        }
        contentItem:SidebarScrollView {
            id:pageSizeScroll
            contentWidth:availableWidth
            ColumnLayout {
                width:pageSizeScroll.availableWidth
                spacing:SettingGap.related
                Label{text:pageSize.title;font.pixelSize:22;Layout.fillWidth:true}
                Label{text:pageSize.adding?"Choose an infinite canvas or a sheet.":"Ink is kept beyond a smaller sheet’s edge.";Layout.fillWidth:true;wrapMode:Text.WordWrap}
                ComboBox {
                    id:sheetSize
                    objectName:"notebookSheetSize"
                    Accessible.name:"Page size"
                    Layout.fillWidth:true
                    model:["Infinite","DIN A0","DIN A1","DIN A2","DIN A3","DIN A4","DIN A5","DIN A6","DIN A7","DIN A8","DIN A9","DIN A10","Custom size"]
                }
                ComboBox {
                    id:sheetOrientation
                    objectName:"notebookSheetOrientation"
                    Accessible.name:"Page orientation"
                    Layout.fillWidth:true
                    visible:sheetSize.currentIndex>0&&sheetSize.currentIndex<12
                    model:["Portrait","Landscape"]
                }
                GridLayout {
                    Layout.fillWidth:true
                    columns:2
                    visible:sheetSize.currentIndex===12
                    Label{text:"Width (mm)"}
                    SettingField{
                        id:pageWidth;objectName:"notebookSheetWidth";Accessible.name:"Width in millimetres"
                        widthSample:"10000.00"
                        inputMethodHints:Qt.ImhFormattedNumbersOnly
                        validator:DoubleValidator{bottom:1;top:10000;decimals:2;notation:DoubleValidator.StandardNotation}
                    }
                    Label{text:"Height (mm)"}
                    SettingField{
                        id:pageHeight;objectName:"notebookSheetHeight";Accessible.name:"Height in millimetres"
                        widthSample:"10000.00"
                        inputMethodHints:Qt.ImhFormattedNumbersOnly
                        validator:DoubleValidator{bottom:1;top:10000;decimals:2;notation:DoubleValidator.StandardNotation}
                    }
                }
                RowLayout {
                    Layout.fillWidth:true
                    Layout.topMargin:SettingGap.section
                    Button{text:"Cancel";onClicked:pageSize.finish()}
                    Item{Layout.fillWidth:true}
                    Button{
                        id:applySheet
                        objectName:"applyNotebookSheetSize"
                        text:pageSize.adding?"Add page":"Apply"
                        enabled:sheetSize.currentIndex!==12||(pageWidth.acceptableInput&&pageHeight.acceptableInput)
                        implicitHeight:root.touchTarget
                        background:Rectangle{radius:16;color:applySheet.enabled?root.uiPrimary:root.uiContainer}
                        contentItem:Label{text:applySheet.text;color:applySheet.enabled?"white":root.uiOnSurface;horizontalAlignment:Text.AlignHCenter;verticalAlignment:Text.AlignVCenter}
                        onClicked:{
                            const index=sheetSize.currentIndex
                            const options=index===0?{size:"infinite"}:index===12?{size:"custom",
                                width_mm:Number.fromLocaleString(Qt.locale(),pageWidth.text),
                                height_mm:Number.fromLocaleString(Qt.locale(),pageHeight.text)}:
                                {size:"iso",number:index-1,landscape:sheetOrientation.currentIndex===1}
                            if(!((pageSize.adding?canvas.insertNotebookPage(options):canvas.setNotebookPageSize(options))))return
                            pageSize.finish()
                            canvas.forceActiveFocus()
                        }
                    }
                }
            }
        }
    }

    DockUtilityPanel {
        id:savedViewsPanel
        objectName:"savedViewsPanel"
        property rect captureArea
        property var renaming:null
        desiredWidth:360
        onPanelOpened:{captureArea=root.visibleViewArea();savedViewName.clear();externalTarget.clear()}
        onClosed:renaming=null
        function providerLabel(entry) {
            if(entry.provider==="canvas.external")return qsTr("Web link")
            if(entry.provider==="canvas.viewport")return qsTr("Canvas view")
            if(entry.provider==="canvas.page")return qsTr("Notebook page")
            return framePresenters.destinationLabel(entry)||qsTr("Unavailable type")
        }
        contentItem:ColumnLayout {
            spacing:SettingGap.related
            RowLayout {
                Layout.fillWidth:true
                Label{text:qsTr("Saved views");font.pixelSize:23;Layout.fillWidth:true}
                IconButton{glyph:glyphs.close;label:qsTr("Close saved views");onClicked:savedViewsPanel.close()}
            }
            Label {
                visible:canvas.savedDestinations.length===0
                text:qsTr("Save a canvas view to return to the same area later.")
                Layout.fillWidth:true;wrapMode:Text.Wrap;color:root.uiOnSurfaceVariant
            }
            SidebarListView {
                id:savedDestinationList
                objectName:"savedDestinationList"
                Layout.fillWidth:true;Layout.fillHeight:true
                model:canvas.savedDestinations
                clip:true
                delegate:RowLayout {
                    id:savedRow
                    required property var modelData
                    width:ListView.view.width
                    spacing:4
                    ItemDelegate {
                        objectName:"savedDestination-"+savedRow.modelData.id
                        Layout.fillWidth:true;Layout.minimumWidth:0
                        implicitHeight:66
                        Accessible.name:savedRow.modelData.label
                        Accessible.description:savedViewsPanel.providerLabel(savedRow.modelData)
                        contentItem:RowLayout {
                            spacing:8
                            Image {
                                id:targetPreview
                                property string pageId:savedRow.modelData.payload?.page_id||""
                                Layout.preferredWidth:44;Layout.preferredHeight:48
                                visible:status===Image.Ready
                                fillMode:Image.PreserveAspectFit
                                source:pageId?canvas.pagePreview(pageId):""
                                Accessible.ignored:true
                                Connections {
                                    target:canvas
                                    function onPagePreviewReady(id,image){if(id===targetPreview.pageId)targetPreview.source=image}
                                }
                            }
                            ToolGlyph {
                                visible:!targetPreview.visible
                                svg:glyphs.bookmark
                                ink:root.uiIndicator
                                Layout.preferredWidth:44
                            }
                            ColumnLayout {
                                Layout.fillWidth:true
                                Label {
                                    text:savedRow.modelData.label;elide:Text.ElideRight
                                    Layout.fillWidth:true;font.weight:Font.Medium
                                }
                                Label {
                                    text:savedViewsPanel.providerLabel(savedRow.modelData)
                                    Layout.fillWidth:true;font.pixelSize:11;color:root.uiOnSurfaceVariant
                                }
                            }
                        }
                        onClicked:{
                            const destination=savedRow.modelData.id
                            savedViewsPanel.close()
                            Qt.callLater(()=>{
                                if(!canvas.followSavedDestination(destination,root.visibleViewArea()))
                                    savedViewsPanel.open()
                            })
                        }
                    }
                    IconButton {
                        objectName:"renameSavedDestination-"+savedRow.modelData.id
                        glyph:glyphs.adjustments
                        label:qsTr("Rename saved view")
                        onClicked:{
                            savedViewsPanel.renaming=savedRow.modelData.id
                            savedViewName.text=savedRow.modelData.label
                            savedViewName.forceActiveFocus()
                        }
                    }
                    IconButton {
                        glyph:glyphs.close
                        label:qsTr("Remove saved view")
                        onClicked:canvas.removeSavedDestination(savedRow.modelData.id)
                    }
                }
            }
            TextField {
                id:savedViewName
                objectName:"savedViewName"
                Layout.fillWidth:true;implicitHeight:root.touchTarget
                maximumLength:80;placeholderText:qsTr("Name this view or link")
                Accessible.name:qsTr("Saved view name")
            }
            TextField {
                id:externalTarget
                objectName:"savedViewUrl"
                visible:!savedViewsPanel.renaming
                Layout.fillWidth:true;implicitHeight:root.touchTarget
                maximumLength:2048
                inputMethodHints:Qt.ImhUrlCharactersOnly
                placeholderText:qsTr("Optional web address")
                Accessible.name:placeholderText
            }
            Button {
                objectName:"saveCurrentView"
                Layout.fillWidth:true;implicitHeight:root.touchTarget
                highlighted:true;enabled:!!savedViewName.text.trim()
                text:savedViewsPanel.renaming?qsTr("Save name"):externalTarget.text.trim()?qsTr("Save link"):qsTr("Save current view")
                onClicked:{
                    const label=savedViewName.text
                    const ok=savedViewsPanel.renaming?canvas.renameSavedDestination(savedViewsPanel.renaming,label):
                        externalTarget.text.trim()?canvas.saveExternalDestination(label,externalTarget.text.trim()):
                        canvas.saveViewportDestination(label,root.visibleViewArea())
                    if(ok){savedViewsPanel.renaming=null;savedViewName.clear();externalTarget.clear()}
                }
            }
        }
    }

    DockUtilityPanel {
        id: inputSettings
        objectName:"inputSettingsPanel"
        property var draft: []
        desiredWidth:480
        minimumPanelWidth:320
        title: "Input bindings"
        onClosed: canvas.forceActiveFocus()
        contentItem: ColumnLayout {
            Label{text:inputSettings.title;font.pixelSize:22;Layout.fillWidth:true}
            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: "Use + to combine signals, e.g. key.space or mod.ctrl+key.z. Device scope is optional. Higher priority wins. Hold bindings select a tool for the next gesture only." }
            SidebarListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: SettingGap.section
                model: inputSettings.draft.length
                delegate: ColumnLayout {
                    id: bindingRow
                    required property int index
                    property var rule: inputSettings.draft[index]
                    width: ListView.view.width
                    spacing:SettingGap.related
                    RowLayout {
                        Layout.fillWidth: true
                        SettingField { Layout.fillWidth: true; text: bindingRow.rule.chord.join("+"); placeholderText: "Chord"; onTextEdited: bindingRow.rule.chord=text.split("+").map(s=>s.trim()).filter(s=>s.length) }
                        ComboBox {
                            model: ["hold","select","toggle","action"]
                            currentIndex: model.indexOf(bindingRow.rule.mode)
                            onActivated: bindingRow.rule.mode=currentText
                        }
                        ToolButton { text: "Remove"; onClicked: { let d=inputSettings.draft.slice(); d.splice(bindingRow.index,1); inputSettings.draft=d } }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        SettingField { Layout.fillWidth: true; text: bindingRow.rule.target; placeholderText: "Target ID"; onTextEdited: bindingRow.rule.target=text }
                        SettingField { Layout.preferredWidth: 84; text: (bindingRow.rule.devices || []).join(","); placeholderText: "Devices"; onTextEdited: bindingRow.rule.devices=text.split(",").map(s=>s.trim()).filter(s=>s.length) }
                    }
                    SettingField { Layout.fillWidth: true; text: (bindingRow.rule.tools || []).join(","); placeholderText: "Active tool scopes (optional, comma-separated IDs)"; onTextEdited: bindingRow.rule.tools=text.split(",").map(s=>s.trim()).filter(s=>s.length) }
                    RowLayout {
                        Layout.fillWidth:true
                        CheckBox { text: "Exact modifiers"; checked: !!bindingRow.rule.exact_modifiers; onToggled: bindingRow.rule.exact_modifiers=checked }
                        Item {Layout.fillWidth:true}
                        Label {text:qsTr("Priority")}
                        SpinBox { from: -1000; to: 1000; value: bindingRow.rule.priority || 0; Accessible.name:qsTr("Priority");onValueModified: bindingRow.rule.priority=value }
                    }
                    MenuSeparator { Layout.fillWidth: true; Layout.topMargin:SettingGap.related }
                }
            }
            RowLayout {
                Button {text:"Cancel";onClicked:inputSettings.close()}
                Button { text: "Add"; onClicked: inputSettings.draft=inputSettings.draft.concat([{chord:["key.space"],devices:["mouse","pen"],mode:"hold",target:canvas.tool,input:null,priority:0,exact_modifiers:true,allow_during_gesture:false}]) }
                Button { text: "Reset bindings"; onClicked: inputSettings.draft=JSON.parse(JSON.stringify(canvas.defaultBindings())) }
                Item { Layout.fillWidth: true }
                Button { text: "Apply"; highlighted: true; onClicked: { if(canvas.setBindings(inputSettings.draft)) inputSettings.close() } }
            }
        }
    }
    Dialog {
        id: rowAction
        objectName:"rowActionDialog"
        property var pending: ({})
        property string targetTool: ""
        property string actionError: ""
        property var callback: null
        function openCallback(label,initial,confirm,apply){
            if(opened)return false
            pending={label,confirm,text:initial===null?null:{key:"name",initial}}
            actionError=""
            callback=apply
            actionText.text=initial||""
            open()
            Qt.callLater(()=>{if(opened&&pending.text){actionText.forceActiveFocus();actionText.selectAll()}})
            return true
        }
        readonly property bool multiline: !!pending.text?.multiline
        readonly property bool readOnly: !!pending.text?.read_only
        function openAction(toolId, action) {
            if (opened || !toolId) return false
            if (action.text || action.confirm) {
                targetTool = toolId
                actionError = ""
                pending = action
                let field = multiline ? actionArea : actionText
                field.text = action.text ? action.text.initial || "" : ""
                open()
                Qt.callLater(function() { if (rowAction.opened && pending.text) field.forceActiveFocus() })
                return true
            }
            return apply(toolId,action)
        }
        function apply(toolId,action) {
            if(!canvas.action(toolId,action.input))return false
            if(settings.opened&&settings.toolId===toolId)settings.menuData=menuWithVariants(toolId)
            return true
        }
        function submit() {
            if(readOnly){close();return}
            let action = Object.assign({}, pending)
            if (pending.text) {
                action.input = Object.assign({}, pending.input)
                action.input[pending.text.key] = multiline ? actionArea.text : actionText.text
            }
            if(callback){
                const result=callback(actionText.text.trim())
                if(!result.ok){actionError=result.error||qsTr("Unable to apply change");return}
                close();return
            }
            const result=canvas.actionResult(targetTool,action.input)
            if(!result.ok){actionError=result.error || qsTr("Unable to apply change");return}
            if(settings.opened&&settings.toolId===targetTool)settings.menuData=menuWithVariants(targetTool)
            close()
        }
        anchors.centerIn: parent
        modal: true
        width: Math.min(parent.width - 36, multiline ? 560 : 380)
        background:Rectangle { color:root.uiSurface; radius:root.panelRadius }
        Overlay.modal:Rectangle { color:Qt.rgba(0,0,0,0.43) }
        title: pending.label || "Confirm"
        contentItem: ColumnLayout {
            spacing:SettingGap.related
            Label { visible: !!rowAction.pending.confirm; text: rowAction.pending.confirm || ""; Layout.fillWidth:true; wrapMode:Text.WordWrap }
            SettingField {
                id: actionText; objectName:"rowActionLineInput"
                visible: !!rowAction.pending.text && !rowAction.multiline
                Layout.fillWidth: true
                onAccepted:rowAction.submit()
            }
            ScrollView {
                visible: rowAction.multiline
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(290, root.height * 0.39)
                contentWidth:availableWidth
                TextArea {
                    id:actionArea; objectName:"rowActionMultilineInput"
                    font.family:"monospace"; wrapMode: TextEdit.Wrap; textFormat:TextEdit.PlainText
                    color:root.uiOnSurface; selectionColor:root.uiPrimary; selectedTextColor:root.uiSurface
                    readOnly:rowAction.readOnly; selectByMouse:true
                    Accessible.name:rowAction.title
                }
            }
            Label { objectName:"rowActionError"; visible:!!rowAction.actionError; text:rowAction.actionError; color:root.uiOnSurface; Layout.fillWidth:true; wrapMode:Text.WordWrap }
        }
        footer: DialogButtonBox {
            Button {
                text:qsTr("Copy")
                visible:rowAction.readOnly
                objectName:"rowActionCopy"
                onClicked:{ actionArea.selectAll(); actionArea.copy() }
            }
            Button { objectName:"rowActionClose"; text: rowAction.readOnly ? qsTr("Close") : qsTr("Cancel"); onClicked: rowAction.close() }
            Button {
                text:rowAction.callback&&rowAction.pending.confirm ? qsTr("Delete") : qsTr("Apply"); visible:!rowAction.readOnly; highlighted:true
                objectName:"rowActionApply"; onClicked:rowAction.submit()
            }
        }
        onClosed: {callback=null;canvas.forceActiveFocus()}
    }
    // Context-only actions may still use a transient host; the dock's
    // quick and full presentations share one permanently anchored slot.
    DockUtilityPanel {
        id:contextSettingsHost
        objectName:"sidebarToolSettingsHost"
        z:30;padding:0
        desiredWidth:settings.panelWidth
        contentItem:Item {}
        onClosed:{
            if(!settings.dockMode){
                settings.opened=false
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
        visible:opened&&(!dockMode||root.inspectorShown)
        function open(){
            opened=true
            if(!dockMode)contextSettingsHost.open()
        }
        function close(){
            opened=false
            if(!dockMode)contextSettingsHost.close()
            dockMode=false
            canvas.forceActiveFocus()
        }
        property string toolId
        function resetScroll() {
            const requested=toolId
            Qt.callLater(()=>{
                if(toolId!==requested)return
                const viewport=settingsScroll.contentItem
                if(!viewport)return
                viewport.cancelFlick()
                viewport.contentY=viewport.originY
            })
        }
        onToolIdChanged:resetScroll()
        property var menuData: ({})
        property var descriptorParameters:[]
        readonly property bool contextual:(toolDescriptor.surfaces||[]).includes("canvas.surface.selection-inspector")
        // Preserve the text delegates (and their focus) while values change.
        // Track the actual action list and selection capability as bindings.
        readonly property string inlineKeySignature:JSON.stringify(rowActions.filter(a=>isInline(a)).map(a=>a.label))
        readonly property var inlineKeys:JSON.parse(inlineKeySignature)
        readonly property var rowActions:menuData.rows_panel?.actions || []
        readonly property bool compactRowActions:!!menuData.rows_panel?.reorder &&
            rowActions.length>0&&rowActions.every(action=>!!action.icon)
        function isInline(a){return contextual && !!a.text && !a.text.multiline && !a.text.read_only && !a.confirm}
        function inlineAction(key){return rowActions.find(a=>isInline(a)&&a.label===key)}
        function commitInline(action,text){
            if(!action || !action.enabled)return qsTr("This property is no longer available")
            if(text===(action.text.initial||""))return ""
            const input=Object.assign({},action.input)
            input[action.text.key]=text
            const result=canvas.actionResult(toolId,input)
            return result.ok?"":result.error||qsTr("Unable to apply change")
        }
        onMenuDataChanged:{
            let next=menuData.panel?(menuData.panel.parameters||[]):[]
            if(JSON.stringify(next)!==JSON.stringify(descriptorParameters))descriptorParameters=next
        }
        readonly property var values:menuData.panel?.values||({})
        readonly property var constructionModes:menuData.panel?(menuData.panel.construction_modes||[]):[]
        function isConstructionParameter(p){return constructionModes.length>0&&Object.prototype.hasOwnProperty.call(constructionModes[0].settings,p.key)}
        readonly property var primaryParameters:descriptorParameters.filter(p=>!p.advanced&&!isConstructionParameter(p))
        readonly property var additionalParameters:descriptorParameters.filter(p=>!!p.advanced&&!isConstructionParameter(p))
        // The conventional brush controls stay together; tools without
        // this trio retain their contributed order.
        readonly property var brushBasics: {
            const size=primaryParameters.find(p=>p.kind.type==="number"&&p.slider_style==="width")
            const opacity=primaryParameters.find(p=>p.kind.type==="number"&&p.slider_style==="opacity")
            const color=primaryParameters.find(p=>p.kind.type==="color")
            return size&&opacity&&color?[size,opacity,color]:[]
        }
        readonly property var definingParameters:primaryParameters.filter(p=>p.defining)
        readonly property var orderedParameters:brushBasics.concat(
            primaryParameters.filter(p=>!p.defining&&!brushBasics.some(b=>b.key===p.key)),additionalParameters)
        readonly property var toolDescriptor:canvas.tools.find(t=>t.id===toolId)||({})
        function applyParameter(key, value) { root.applyParameter(toolId,key,value) }
        function applyAction(action) {
            return rowAction.apply(toolId,action)
        }
        readonly property real preferredPanelWidth:root.preferredSettingsWidth(menuData)
        readonly property real maximumPanelWidth:Math.max(1,Math.min(root.sidebarCapacity-(dockMode?root.familyInset:0),340))
        readonly property real panelWidth:Math.min(preferredPanelWidth,maximumPanelWidth)
        readonly property real availablePanelHeight:root.safeHeight
        padding:12
        topPadding:root.touchTarget+12
        property string title: {
            const child=ToolLabels.name(toolDescriptor)
            if (menuData.rows_panel?.title) return menuData.rows_panel.title
            if (dockMode && child) return child
            return ToolLabels.local(toolDescriptor,menuData.panel?.title || child || menuData.title)
                   || qsTr("Tool settings")
        }
        // Keep the fixed header opaque while the panel content moves beneath it.
        Rectangle {
            parent:settings
            z:1
            width:settings.width;height:settings.topPadding
            color:root.uiSurface
        }
        property Item header:RowLayout {
            parent:settings
            z:2
            x:12;y:4;width:Math.max(0,settings.width-24);height:root.touchTarget
            spacing:6
            ToolGlyph {
                Layout.alignment:Qt.AlignVCenter
                svg:settings.toolDescriptor.icon||""
                colorSample:settings.toolDescriptor.icon_color_sample||""
                sampleColorHex:colorSample?root.hex(root.toolColor(settings.toolId,root.colorRevision)):""
                visible:svg.length>0
            }
            Label {
                objectName:"fullSettingsTitle"
                Accessible.name:text
                text:settings.title
                font.bold:true
                Layout.fillWidth:true
                Layout.minimumWidth:0
                wrapMode:Text.Wrap
                maximumLineCount:2
                elide:Text.ElideRight
            }
            IconButton {
                objectName:"inspectorPin"
                visible:!settings.contextual&&!!settings.toolDescriptor.id
                glyph:root.pins.includes(settings.toolId)?glyphs.pushPin:glyphs.add
                label:root.pins.includes(settings.toolId)?"Unpin tool":"Pin tool"
                onClicked:root.togglePin(settings.toolId)
            }
            IconButton {
                visible:!settings.dockMode
                label:"Close settings"
                glyph:glyphs.close
                onClicked:settings.close()
            }
        }
        background:Rectangle{radius:settings.dockMode?0:root.panelRadius;color:root.uiSurface}
        contentItem:SidebarScrollView {
            id:settingsScroll
            objectName:"fullSettingsScroll"
            // Use the available tablet height without reserving a scrollbar gutter.
            implicitHeight: Math.min(Math.max(80,settings.availablePanelHeight-96),settingsBody.implicitHeight)
            contentWidth:availableWidth
            clip:true
            Binding {
                target:settingsScroll.contentItem
                property:"boundsBehavior"
                value:Flickable.StopAtBounds
            }
            ColumnLayout {
                id: settingsBody
                width:settingsScroll.availableWidth
                spacing:SettingGap.related
                PreviewTrack {
                    objectName:"full-live-stroke"
                    Layout.bottomMargin:renderedPreview?SettingGap.section:0
                    Layout.fillWidth:true;Layout.preferredHeight:renderedPreview?64:0
                    sample:true;toolId:settings.toolId
                    values:settings.values
                    previewEnabled:settings.visible
                }
                ColumnLayout {
                    id:settingsIntro
                    readonly property bool pending:settings.toolDescriptor.readiness!=="approved"
                    readonly property bool hasHint:settings.toolId===canvas.tool && !!canvas.interaction.hint
                    visible:!settings.contextual&&(pending||hasHint)
                    Layout.fillWidth:true
                    Layout.bottomMargin:SettingGap.setting
                    spacing:SettingGap.related
                    Label {
                        id:readiness
                        objectName:"inspectorReadiness"
                        visible:settingsIntro.pending
                        Layout.fillWidth:true
                        text:qsTr("Work in progress")
                        color:root.uiOnSurfaceVariant
                        font.pixelSize:11
                    }
                    Label {
                        visible:settingsIntro.hasHint
                        Layout.fillWidth:true
                        wrapMode:Text.Wrap
                        text:canvas.interaction.hint||""
                        color:root.uiOnSurfaceVariant
                        font.pixelSize:11
                    }
                }
                Repeater {
                    model:settings.definingParameters
                    delegate:settingsParameterRow
                }
                Label {
                    visible:settings.constructionModes.length>0
                    Layout.fillWidth:true
                    text:qsTr("Construction method")
                    font.weight:Font.Medium
                    color:root.uiOnSurface
                }
                GridLayout {
                    objectName:"constructionModeStrip"
                    visible:settings.constructionModes.length>0
                    Layout.fillWidth:true
                    columns:SettingGap.choiceColumns(settings.constructionModes.length,width)
                    columnSpacing:SettingGap.inline
                    rowSpacing:SettingGap.inline
                    uniformCellHeights:true
                    Layout.bottomMargin:SettingGap.setting
                    Repeater {
                        model:settings.constructionModes
                        delegate:SettingOptionCard {
                            required property var modelData
                            required property int index
                            objectName:"construction-mode-"+index
                            glyphObjectName:"construction-glyph-"+index
                            text:modelData.label
                            presentation:modelData.icon
                            checked:!!modelData.selected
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
                            glyph:modelData.icon||"";label:ToolLabels.name(modelData)
                            glyphColorSample:modelData.icon_color_sample||""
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
                    model: settings.menuData.panel || (settings.contextual && settings.rowActions.length) ? [] : (settings.menuData.choices || [])
                    delegate: Button {
                        required property var modelData
                        Layout.fillWidth: true
                        text: modelData.label
                        onClicked: {
                            canvas.action(settings.toolId, modelData.input)
                            settings.menuData = menuWithVariants(settings.toolId)
                        }
                    }
                }
                Repeater {
                    model:settings.orderedParameters
                    delegate:settingsParameterRow
                }
                Component {
                    id:settingsParameterRow
                    ColumnLayout {
                        id:parameter
                        required property var modelData
                        required property int index
                        property var value:settings.values[modelData.key]
                        property var kind:modelData.kind
                        Layout.fillWidth:true
                        spacing:SettingGap.related
                        Layout.bottomMargin:SettingGap.setting
                        readonly property bool marked:(modelData.marks||[]).length>0
                        readonly property bool angle:modelData.slider_style==="angle"
                        readonly property bool valueInHeader:angle||marked
                        visible:root.parameterVisible(parameter.modelData,settings.values)
                        RowLayout {
                            visible:!root.isToggle(parameter.modelData)
                            Layout.fillWidth:true
                            spacing:SettingGap.inline
                            Label {
                                objectName:"full-label-"+parameter.modelData.key
                                text:parameter.modelData.label
                                Layout.minimumWidth:0
                                Layout.fillWidth:true
                                wrapMode:Text.Wrap
                                font.weight:Font.Medium
                                color:root.uiOnSurface
                            }
                            ParameterHelp {description:parameter.modelData.description||"";descriptor:parameter.modelData;toolId:settings.toolId;values:settings.values}
                            SwatchPaletteSelector {
                                visible:parameter.kind.type==="color"
                                objectName:"full-color-palette-"+parameter.modelData.key
                            }
                            IconButton {
                                id:fullPalette
                                visible:parameter.kind.type==="color"
                                objectName:"full-palette-"+parameter.modelData.key
                                glyph:glyphs.add
                                label:qsTr("More color options")
                                implicitWidth:root.touchTarget;implicitHeight:root.touchTarget
                                onClicked:root.openParameter(settings.toolId,parameter.modelData,fullPalette,true)
                            }
                            Item {
                                id:headerValueSlot
                                objectName:"full-header-value-box-"+parameter.modelData.key
                                visible:parameter.kind.type==="number"&&parameter.valueInHeader
                                Layout.preferredWidth:Math.max(84, fullInput.implicitWidth)
                                Layout.preferredHeight:fullInput.implicitHeight
                                Layout.minimumHeight:fullInput.implicitHeight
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
                            ParameterHelp {description:parameter.modelData.description||"";descriptor:parameter.modelData;toolId:settings.toolId;values:settings.values}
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
                                ToolGlyph{svg:glyphs.smallDown}
                            }
                            // The existing parameter popup excludes canvas input across its entire extent.
                            onClicked:root.openParameter(settings.toolId,parameter.modelData,fullChoice,true)
                        }
                        GridLayout {
                            objectName:"full-choice-grid-"+parameter.modelData.key
                            visible:parameter.kind.type==="choice" && !!parameter.kind.icons
                            Layout.fillWidth:true
                            columns:SettingGap.choiceColumns((parameter.kind.choices||[]).length,width)
                            columnSpacing:SettingGap.inline
                            rowSpacing:SettingGap.inline
                            uniformCellHeights:true
                            Repeater {
                                model:parameter.kind.icons?parameter.kind.choices:[]
                                delegate:SettingOptionCard {
                                    required property var modelData
                                    required property int index
                                    objectName:"full-icon-choice-"+parameter.modelData.key+"-"+index
                                    text:modelData[0]
                                    presentation:parameter.kind.icons[index]
                                    checked:JSON.stringify(parameter.value)===JSON.stringify(modelData[1])
                                    onClicked:settings.applyParameter(parameter.modelData.key,modelData[1])
                                }
                            }
                        }
                        SettingField {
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
                            spacing:SettingGap.inline
                            Loader {
                                active:parameter.modelData.slider_style==="angle"
                                visible:active
                                Layout.preferredWidth:root.touchTarget
                                Layout.preferredHeight:root.touchTarget
                                sourceComponent:GuideAngleDial {
                                    objectName:"full-inline-angle-"+parameter.modelData.key
                                    compact:true
                                    services:root
                                    descriptor:parameter.modelData
                                    value:Number(parameter.value)||0
                                    onEdited:next=>root.queueParameter(settings.toolId,parameter.modelData.key,next)
                                    onFinished:root.flushParameter(settings.toolId,parameter.modelData.key)
                                }
                            }
                            Item { visible:parameter.modelData.slider_style==="angle"; Layout.fillWidth:true }
                            StylusSlider {
                                id:numeric
                                visible:parameter.modelData.slider_style!=="angle"
                                onPenMoved:t=>root.queueParameter(settings.toolId,parameter.modelData.key,actual(t))
                                onPenFinished:root.flushParameter(settings.toolId,parameter.modelData.key)
                                objectName:"full-slider-"+parameter.modelData.key
                                Layout.fillWidth:true
                                Layout.minimumWidth:60;Layout.preferredHeight:48
                                leftPadding:7;rightPadding:7
                                background:SemanticTrack {
                                    objectName:"preview-track-"+parameter.modelData.key
                                    x:numeric.leftPadding+5;y:(numeric.height-height)/2
                                    width:numeric.availableWidth-10;height:36
                                    descriptor:parameter.modelData
                                    fraction:numeric.displayPosition;mirrored:numeric.mirrored;tickGroup:"full";focused:numeric.visualFocus
                                }
                                handle:Rectangle {
                                    x:numeric.leftPadding+(numeric.mirrored?1-numeric.displayPosition:numeric.displayPosition)*(numeric.availableWidth-width)
                                    y:(numeric.height-height)/2
                                    width:10;height:40;radius:3;color:"transparent"
                                }
                                focusPolicy:Qt.NoFocus
                                Accessible.name:parameter.modelData.label
                                property real lo:Number(parameter.kind.min ?? 0)
                                property real hi:Number(parameter.kind.max ?? 1)
                                readonly property real displayPosition:pressed?normalized(actual(value)):position
                                function actual(t){return root.sliderValue(parameter.modelData,t)}
                                function normalized(v){return root.sliderFraction(parameter.modelData,v)}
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
                            Item {
                                id:inlineValueSlot
                                objectName:"full-value-box-"+parameter.modelData.key
                                visible:!parameter.valueInHeader
                                Layout.preferredWidth:Math.max(84, fullInput.implicitWidth)
                                Layout.preferredHeight:fullInput.implicitHeight
                                Layout.minimumHeight:fullInput.implicitHeight
                            }
                            SettingField {
                                id:fullInput
                                // One editor, one draft, even when the presentation changes.
                                parent:parameter.valueInHeader?headerValueSlot:inlineValueSlot
                                anchors.fill:parent
                                objectName:"full-input-"+parameter.modelData.key
                                horizontalAlignment:Text.AlignRight
                                inputMethodHints:Qt.ImhFormattedNumbersOnly
                                unit:parameter.modelData.percentage?"%":parameter.angle?"°":""
                                widthSample:parameter.modelData.percentage?"100.00":"−123.45"
                                Accessible.name:parameter.modelData.label+(unit==="%"?" (percent)":unit==="°"?" (degrees)":"")
                                readonly property string formatted:String(Number((Number(parameter.value)*(parameter.modelData.percentage?100:1)).toPrecision(5)))
                                Binding {target:fullInput;property:"text";value:fullInput.formatted;when:!fullInput.activeFocus;restoreMode:Binding.RestoreNone}
                                function submit(){
                                    if(!visible)return
                                    let v=text.trim().length?Number(text)/(parameter.modelData.percentage?100:1):NaN
                                    if(Number.isFinite(v)&&v>=numeric.lo&&v<=numeric.hi&&(!parameter.modelData.integer||Math.round(v)===v))
                                        settings.applyParameter(parameter.modelData.key,v)
                                    text=formatted
                                }
                                onAccepted:submit()
                                onEditingFinished:submit()
                            }
                            IconButton {
                                id:fullAngleDial
                                objectName:"full-angle-dial-"+parameter.modelData.key
                                visible:parameter.modelData.slider_style==="angle"
                                Layout.preferredWidth:root.touchTarget
                                Layout.preferredHeight:root.touchTarget
                                glyph:"M 12 3 A 9 9 0 1 1 11.99 3 M 12 12 V 4 M 12 12 L 18 17"
                                label:qsTr("Open guide angle dial")
                                onClicked:root.openParameter(settings.toolId,parameter.modelData,fullAngleDial,true)
                            }
                        }
                        Item {
                            visible:parameter.kind.type==="number" && parameter.modelData.slider_style!=="angle" && (parameter.modelData.marks||[]).length>0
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
                                        // Keep all physical marks, thinning only captions in a narrow pane.
                                        visible:parameter.modelData.slider_style!=="angle"||numeric.availableWidth>=350||Math.abs(Number(modelData[0]))%90===0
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
                                background:SemanticTrack {
                                    readonly property real leading:rangeControl.first.handle ? rangeControl.first.handle.width/2 : 5
                                    readonly property real trailing:rangeControl.second.handle ? rangeControl.second.handle.width/2 : 5
                                    x:rangeControl.leftPadding+leading
                                    y:(rangeControl.height-height)/2
                                    width:Math.max(0,rangeControl.availableWidth-leading-trailing)
                                    height:36
                                    descriptor:parameter.modelData
                                    lowerFraction:rangeControl.first.position
                                    fraction:rangeControl.second.position
                                    mirrored:rangeControl.mirrored
                                    focused:rangeControl.visualFocus
                                }
                                // Qt handles mouse, touch and keyboard. Tablet events
                                // need a horizontal handler like the single-value slider.
                                function penFraction(point) {
                                    const inset = first.handle ? first.handle.width/2 : 8
                                    const room = Math.max(1, availableWidth - 2*inset)
                                    const value = Math.max(0, Math.min(1, (point.x-leftPadding-inset)/room))
                                    return mirrored ? 1-value : value
                                }
                                function penEndpoint(press, next) {
                                    const nearFirst = Math.abs(press-first.position)
                                    const nearSecond = Math.abs(press-second.position)
                                    if (Math.abs(nearFirst-nearSecond) <= 0.000001)
                                        return next < (first.position+second.position)*0.5 ? 0 : 1
                                    return nearFirst < nearSecond ? 0 : 1
                                }
                                function samplePen(which, fraction) {
                                    const value = from+fraction*(to-from)
                                    const pair = which===0
                                        ? [Math.min(value,second.value),second.value]
                                        : [first.value,Math.max(value,first.value)]
                                    root.queueParameter(settings.toolId,parameter.modelData.key,pair)
                                }
                                DragHandler {
                                    target:null
                                    acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
                                    acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
                                    xAxis.enabled:true
                                    yAxis.enabled:false
                                    property int endpoint:-1
                                    onActiveChanged:{
                                        if (active) {
                                            const now = rangeControl.penFraction(centroid.position)
                                            endpoint = rangeControl.penEndpoint(rangeControl.penFraction(centroid.pressPosition), now)
                                            rangeControl.samplePen(endpoint, now)
                                        } else if (endpoint>=0) {
                                            endpoint = -1
                                            root.flushParameter(settings.toolId,parameter.modelData.key)
                                        }
                                    }
                                    onCentroidChanged:if(active&&endpoint>=0)
                                        rangeControl.samplePen(endpoint,rangeControl.penFraction(centroid.position))
                                }
                                TapHandler {
                                    acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
                                    acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
                                    onTapped:point=>{
                                        const next = rangeControl.penFraction(point.position)
                                        rangeControl.samplePen(rangeControl.penEndpoint(next,next),next)
                                        root.flushParameter(settings.toolId,parameter.modelData.key)
                                    }
                                }
                                component RangeHit: Item {
                                    required property real location
                                    width:16;height:36
                                    x:rangeControl.leftPadding+location*(rangeControl.availableWidth-width)
                                    y:(rangeControl.height-height)/2
                                }
                                first.handle:RangeHit {location:rangeControl.first.visualPosition}
                                second.handle:RangeHit {location:rangeControl.second.visualPosition}
                                from:Number(parameter.kind.min ?? 0)
                                to:Number(parameter.kind.max ?? 1)
                                first.value:parameter.kind.type==="range"?Number(parameter.value?.[0] ?? from):from
                                second.value:parameter.kind.type==="range"?Number(parameter.value?.[1] ?? to):to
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
                            objectName:"full-color-swatches-"+parameter.modelData.key
                            readonly property var swatches:parameter.kind.type==="color"?root.paletteEntries(parameter.modelData):[]
                            Repeater {
                                model:fullColorRow.swatches
                                delegate:ToolButton {
                                    id:fullSwatch
                                    required property var modelData
                                    required property int index
                                    objectName:"full-swatch-"+parameter.modelData.key+"-"+index
                                    width:root.touchTarget;height:root.touchTarget;focusPolicy:Qt.TabFocus
                                    Accessible.name:modelData[0]
                                    Accessible.checkable:true;Accessible.checked:selected
                                    readonly property bool selected:root.hex(modelData[1])===root.hex(parameter.value)
                                    background:Rectangle {
                                        anchors.centerIn:parent;width:34;height:34;radius:5
                                        color:root.rgb(fullSwatch.modelData[1])
                                        border.color:fullSwatch.selected||fullSwatch.visualFocus?root.uiPrimary:root.uiOutline
                                        border.width:fullSwatch.selected||fullSwatch.visualFocus?2:1
                                    }
                                    contentItem:Item {
                                        ToolGlyph {
                                            anchors.centerIn:parent
                                            visible:fullSwatch.selected
                                            svg:glyphs.check
                                            ink:Number(fullSwatch.modelData[1][0])+Number(fullSwatch.modelData[1][1])+Number(fullSwatch.modelData[1][2])>480?"#182433":"white"
                                        }
                                    }
                                    onClicked:settings.applyParameter(parameter.modelData.key,modelData[1])
                                }
                            }
                        }
                        Rectangle {
                            objectName:"brushBasicSettingsDivider-"+parameter.modelData.key
                            visible:settings.brushBasics.length===3&&
                                parameter.modelData.key===settings.brushBasics[2].key&&settings.orderedParameters.length>3
                            Layout.fillWidth:true
                            Layout.topMargin:SettingGap.setting
                            Layout.preferredHeight:1
                            color:root.uiOutline
                        }
                    }
                }
                Repeater {
                    model: settings.inlineKeys
                    delegate: ColumnLayout {
                        id:inlineProperty
                        required property string modelData
                        Layout.fillWidth:true
                        spacing:2
                        readonly property var action:settings.inlineAction(modelData)
                        property string error:""
                        onActionChanged:error=""
                        RowLayout {
                            Layout.fillWidth:true
                            Label {
                                Layout.fillWidth:true
                                text:inlineProperty.modelData
                                wrapMode:Text.WordWrap
                            }
                            SettingField {
                                objectName:"selectionProperty-"+inlineProperty.action?.input?.action
                                Layout.preferredWidth:Math.min(126,settings.panelWidth*.46)
                                Accessible.name:inlineProperty.modelData
                                Accessible.description:inlineProperty.action?.input?.hint || ""
                                placeholderText:inlineProperty.action?.input?.placeholder || ""
                                text:inlineProperty.action?.text?.initial || ""
                                selectByMouse:true
                                onAccepted:inlineProperty.error=settings.commitInline(inlineProperty.action,text)
                            }
                        }
                        Label {
                            Layout.fillWidth:true
                            visible:inlineProperty.error!==""
                            text:inlineProperty.error
                            color:"#a32020";wrapMode:Text.WordWrap
                        }
                    }
                }
                Flow {
                    Layout.fillWidth:true
                    visible:settings.compactRowActions
                    spacing:4
                    Repeater {
                        model:settings.compactRowActions?settings.rowActions:[]
                        delegate:IconButton {
                            required property var modelData
                            objectName:"toolRowAction-"+modelData.label
                            glyph:modelData.icon
                            label:modelData.label
                            enabled:modelData.enabled!==false
                            onClicked:rowAction.openAction(settings.toolId,modelData)
                        }
                    }
                }
                Repeater {
                    model: settings.compactRowActions?[]:settings.rowActions.filter(a=>!settings.isInline(a))
                    delegate: Button {
                        required property var modelData
                        Layout.fillWidth: true
                        text: modelData.label
                        objectName: "toolRowAction-"+modelData.label
                        enabled: modelData.enabled !== false
                        onClicked: rowAction.openAction(settings.toolId,modelData)
                    }
                }
                Label {
                    visible:!!settings.menuData.rows_panel?.reorder
                    text:"Drag a grip to reorder. With a grip focused, use ↑ or ↓."
                    wrapMode:Text.WordWrap;Layout.fillWidth:true
                    font.pixelSize:12;color:root.uiOnSurfaceVariant
                }
                Repeater {
                    id:settingsActionRows
                    model:settings.menuData.rows_panel?.rows||[]
                    property int dropIndex:-1
                    function rowAt(x,y) {
                        if(x<0||x>settingsBody.width)return -1
                        for(let i=0;i<count;++i){
                            const item=itemAt(i)
                            if(item&&y>=item.y&&y<item.y+item.height)return i
                        }
                        return -1
                    }
                    delegate:Pane {
                        id:row
                        required property var modelData
                        required property int index
                        objectName:"actionRow-"+modelData.key
                        Layout.fillWidth:true
                        padding:4
                        property bool dropHere:settingsActionRows.dropIndex===index
                        background:Rectangle {
                            radius:12
                            color:row.modelData.selected?root.uiSelected:root.uiContainer
                            border.color:row.dropHere?root.uiFocus:"transparent"
                            border.width:2
                        }
                        function reorderTo(destination) {
                            const panel=settings.menuData.rows_panel
                            const target=panel?.rows?.[destination]
                            const reorder=panel?.reorder
                            if(!target||!reorder||destination===index)return
                            const input=Object.assign({},reorder.input)
                            input[reorder.source_key]=modelData.key
                            input[reorder.target_key]=target.key
                            const toolId=settings.toolId
                            // The descriptor refresh will replace delegates; finish the gesture first.
                            Qt.callLater(()=>{if(settings.opened&&settings.toolId===toolId)settings.applyAction({input:input})})
                        }
                        contentItem:ColumnLayout {
                            spacing:0
                            RowLayout {
                                Layout.fillWidth:true
                                IconButton {
                                    id:grip
                                    objectName:"reorderGrip-"+row.modelData.key
                                    glyph:"M 7 8 H 17 M 7 12 H 17 M 7 16 H 17"
                                    visible:!!settings.menuData.rows_panel?.reorder && settingsActionRows.count>1
                                    label:"Reorder "+row.modelData.label
                                    Accessible.description:"Drag to reorder, or press Up and Down."
                                    focusPolicy:Qt.StrongFocus
                                    Keys.onUpPressed:row.reorderTo(row.index-1)
                                    Keys.onDownPressed:row.reorderTo(row.index+1)
                                    HoverHandler{cursorShape:drag.active?Qt.ClosedHandCursor:Qt.OpenHandCursor}
                                    DragHandler {
                                        id:drag
                                        target:null
                                        xAxis.enabled:false
                                        onCentroidChanged:if(active){
                                            const p=grip.mapToItem(settingsBody,centroid.position.x,centroid.position.y)
                                            settingsActionRows.dropIndex=settingsActionRows.rowAt(p.x,p.y)
                                        }
                                        onGrabChanged:transition=>{
                                            if(transition===PointerDevice.CancelGrabExclusive)settingsActionRows.dropIndex=-1
                                            if(transition===PointerDevice.UngrabExclusive){
                                                const destination=settingsActionRows.dropIndex
                                                settingsActionRows.dropIndex=-1
                                                row.reorderTo(destination)
                                            }
                                        }
                                    }
                                }
                                ItemDelegate {
                                    Layout.fillWidth:true
                                    text:row.modelData.label
                                    highlighted:!!row.modelData.selected
                                    enabled:!!row.modelData.primary
                                    onClicked:settings.applyAction({input:row.modelData.primary})
                                }
                            }
                            Flow {
                                Layout.fillWidth:true
                                spacing:0
                                Repeater {
                                    model:row.modelData.actions
                                    delegate:IconButton {
                                        required property var modelData
                                        objectName:"rowAction-"+row.modelData.key+"-"+(modelData.input?.op||modelData.label)
                                        glyph:modelData.icon||""
                                        label:modelData.label
                                        enabled:modelData.enabled!==false
                                        checked:!!modelData.selected
                                        onClicked:rowAction.openAction(settings.toolId,modelData)
                                    }
                                }
                            }
                        }
                    }
                }

            }
        }
    }
}
