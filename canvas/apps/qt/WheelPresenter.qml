import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ThemePalette.js" as Colors
import "RadialGeometry.js" as Radial
import "ToolLabels.js" as ToolLabels

Popup {
    id:radialWheel
    required property var services
    objectName:"radialQuickSettings"
    parent:services.contentItem
    width:Math.max(1,Math.min(designDiameter,services.width-16,services.safeHeight-16))
    height:width
    padding:0
    modal:true;dim:true;focus:true;z:45
    Overlay.modal: Rectangle { color:Qt.rgba(0,0,0,.32) }
    closePolicy:Popup.CloseOnEscape|Popup.CloseOnPressOutside
    background:Item{}
    property string toolId:""
    property var panel:({})
    property var quickControls:[]
    // The home wheel is divided evenly over the visible descriptors
    // sampled on open. Paint and pointer selection use the same sectors.
    readonly property real quickStep:360/Math.max(1,quickControls.length)
    readonly property var sectors:quickControls.map((entry,i)=>({
        parameter:entry.parameter,start:i*quickStep,end:(i+1)*quickStep,
        mid:(i+.5)*quickStep,inner:innerRadius,outer:outerRadius,key:"setting-"+i
    }))
    readonly property var currentPaletteRgb:colorParameter?services.resolvedBrushColor(panel.values,colorParameter.key):null
    property var colorChannels:[]
    property int paletteChannelIndex:0
    readonly property var paletteChannel:colorChannels[paletteChannelIndex]||null
    readonly property var colorParameter:paletteChannel?.parameter||null
    readonly property var swatches:paletteChannel?.swatches||[]
    property string expandedChoiceKey:""
    readonly property var expandedChoice:sectors.find(entry=>entry.parameter.key===expandedChoiceKey)||null
    function usesOuterChoice(entry){
        const p=entry.parameter
        if(p.kind.type!=="choice")return false
        const n=p.kind.choices.length
        // Keep simple switches directly available. Larger sets need a
        // separate band even for tools that don't have a color palette.
        return n>=4 || (n>=3 && (!!colorParameter || entry.end-entry.start<60))
    }
    readonly property bool reservesChoiceRing:sectors.some(entry=>usesOuterChoice(entry))
    readonly property var choiceSectors:sectors.filter(e=>e.parameter.kind.type==="choice"&&!usesOuterChoice(e))
    readonly property bool paletteOpen:page===0&&!!colorParameter&&!expandedChoice
    readonly property var outerChoiceItems:{
        if(!expandedChoice)return []
        const entry=expandedChoice,p=entry.parameter,choices=p.kind.choices
        const step=Math.min(36,360/choices.length)
        const start=entry.mid-choices.length*step/2
        return choices.map((choice,index)=>({
            key:"choice-"+index,index,label:choice[0],value:choice[1],icon:p.kind.icons?.[index]||null,
            mid:start+(index+.5)*step,start:start+index*step,end:start+(index+1)*step,
            inner:outerRadius,outer:outerRadius+choiceRingThickness
        }))
    }
    property bool customColorMode:false
    // A small palette stays a fan; a full palette wraps around the entire wheel.
    readonly property real paletteAngle:0
    readonly property var paletteItems:{
        if(!colorParameter)return []
        const items=[{key:"custom",label:qsTr("Custom")}]
        for(let i=0;i<swatches.length;i++)items.push({key:"swatch-"+i,rgb:swatches[i][1]})
        items.push({key:"menu",label:qsTr("Palette")})
        if(colorChannels.length>1){
            const next=colorChannels[(paletteChannelIndex+1)%colorChannels.length]
            items.push({key:"channel",label:next.parameter.label})
        }
        const step=Math.min(16.5,360/items.length)
        return items.map((item,index)=>{
            const mid=paletteAngle+((items.length-1)/2-index)*step
            return Object.assign(item,{mid,start:mid-step/2,end:mid+step/2,
                                       inner:outerRadius,outer:outerRadius+ringThickness})
        })
    }
    readonly property var quickOuterItems:expandedChoice?outerChoiceItems:paletteItems
    property var groups:[]
    // Rings retain their geometry for the entire invocation. A branch is
    // an ordered stack of entry sectors, not a series of replacement pages.
    property var rings:[]
    property var branch:[]
    readonly property int page:rings.length // zero = quick settings
    readonly property int navigationDepth:treeDepth(groups)
    readonly property var navigationItems:rings.reduce((all,ring)=>all.concat(ring),[])
    // A selected tool stays visible even while another sector is targeted.
    // Open ancestors are tinted but don't look like the selected tool.
    readonly property string currentToolEntryKey:{
        for(let i=navigationItems.length-1;i>=0;i--)
            if(containsTool(navigationItems[i].node))return navigationItems[i].key
        return ""
    }
    readonly property color accentInk:Colors.contrastInk(services.uiFocus.toString())
    function currentEntry(entry){return currentToolEntryKey===entry.key}
    function navigationFill(entry){
        if(currentEntry(entry))return services.uiFocus
        if(highlighted===entry.key)return services.uiSelected
        if(!branch.some(e=>e.key===entry.key))return services.uiSurface
        const base=services.uiSurface, active=services.uiSelected
        const mix=(a,b)=>a+(b-a)*0.45
        return Qt.rgba(mix(base.r,active.r),mix(base.g,active.g),mix(base.b,active.b),1)
    }
    readonly property var toolDescriptor:services.tools.find(t=>t.id===toolId)||({})
    property int activeSector:-1
    property int activeThumb:-1
    property real thumbOffset:0
    readonly property real rangeStart:innerRadius+17
    readonly property real rangeEnd:outerRadius-58
    property bool navigating:false
    property var lastPosition:null
    property double lastSampleTime:0
    property var outsidePress:null
    property var hubPress:null
    property var pendingBack:null
    property var reopenGuard:null
    property string highlighted:""
    readonly property real boundarySlop:8/wheelScale
    readonly property real reopenTravel:12/wheelScale
    Timer {
        id:backGrace
        interval:100
        repeat:false
        onTriggered:radialWheel.confirmBack()
    }
    readonly property real outerRadius:180
    readonly property real innerRadius:48
    readonly property real ringThickness:66
    // Leave the palette, value tracks and hub at their original design
    // radii. The complete navigation tree determines the fit scale.
    readonly property real navigationThickness:98
    readonly property real choiceRingThickness:96
    readonly property real navigationTarget:66
    // Reserve stable space for the deepest ring before the gesture.
    // Fit the whole wheel on compact displays, not individual rings.
    readonly property real designDiameter:2*(Math.max(outerRadius+(reservesChoiceRing?choiceRingThickness:colorParameter?ringThickness:0),ringBoundary(navigationDepth))+8)
    readonly property real wheelScale:width/designDiameter
    readonly property real center:designDiameter/2
    // One layout for the navigation glyph and its painted label, in
    // logical design units shared by rendering and hit testing.
    function sectorTextBox(a,b,halfHeight,r1,r2){
        const ri=r1===undefined?innerRadius:r1,ro=r2===undefined?outerRadius:r2
        const t=((a+b)/2-90)*Math.PI/180,ux=Math.cos(t),uy=Math.sin(t)
        const cosHalf=Math.cos(Math.min(89,(b-a)/2-2)*Math.PI/180)
        function fits(x,y,w){
            // The nearest point of the rectangle must clear
            // the hub; its four corners must clear the rim
            // and both straight sector boundaries.
            if(Math.hypot(Math.max(0,Math.abs(x)-w),Math.max(0,Math.abs(y)-halfHeight))<ri+3)return false
            for(const dx of [-w,w])for(const dy of [-halfHeight,halfHeight]){
                const px=x+dx,py=y+dy,r=Math.hypot(px,py)
                if(r>ro-3||px*ux+py*uy<r*cosHalf)return false
            }
            return true
        }
        let bestWidth=0,bestRadius=0
        for(let r=ri+halfHeight;r<=ro-halfHeight;r+=3){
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
    function children(node){
        const modes=node.geometryModes
        if(!modes)return node.members||[]
        const mode=modes.find(m=>m.mode===services.geometryMode)||modes[0]
        const other=modes.find(m=>m!==mode)
        if(!other)return mode.members
        return mode.members.concat([{
            id:node.id+":switch-"+other.mode, modeTarget:other.mode,
            label:other.label+" ›", accessibleLabel:qsTr("Switch to %1 geometry").arg(other.label),
            icon:other.icon
        }])
    }
    function treeDepth(items){
        let depth=0
        for(const item of items)depth=Math.max(depth,1+treeDepth(children(item)))
        return depth
    }
    function angleDelta(a,b){return ((a-b+540)%360+360)%360-180}
    function ringBoundary(depth){return innerRadius+navigationThickness*depth}
    function layoutRing(items,depth,parent){
        const ri=ringBoundary(depth),ro=ringBoundary(depth+1)
        const radius=(ri+ro)/2
        // Reserve enough tangential space for a comfortable target and
        // label; spread only the root over the whole circle by default.
        const preferred=Math.max(24,2*Math.asin(Math.min(1,navigationTarget/(2*radius)))*180/Math.PI)
        const span=parent?Radial.childSpan(parent.end-parent.start,items.length,preferred):360
        const step=span/items.length
        const origin=parent?parent.mid-span/2:0
        return items.map((node,index)=>({
            node,index,depth,inner:ri,outer:ro,
            start:origin+index*step,end:origin+(index+1)*step,
            mid:origin+(index+.5)*step,key:depth+":"+index
        }))
    }
    function navigationTextBox(entry){
        // The root has short, one-line labels. Reserve two lines only
        // for nested tool names; the extra room lets root labels sit fully
        // inside diagonal wedges without changing their hit geometry.
        if(entry.depth===0){
            const oneLine=sectorTextBox(entry.start,entry.end,17,entry.inner,entry.outer)
            if(oneLine.halfWidth>=10)
                return {x:oneLine.x,y:oneLine.y,halfWidth:oneLine.halfWidth,
                        glyphCenter:oneLine.y-7,glyphSize:20,firstBaseline:oneLine.y+14,lineStep:10}
        }
        // Fit the icon and up to two label lines as one upright block.
        // Keep a gap even with a Qt font's full ascent and descent.
        const box=sectorTextBox(entry.start,entry.end,23,entry.inner,entry.outer)
        if(box.halfWidth>=10)
            return {x:box.x,y:box.y,halfWidth:box.halfWidth,
                    glyphCenter:box.y-13,glyphSize:20,firstBaseline:box.y+10,lineStep:10}
        // If a densely populated ring has room for only the glyph,
        // keep it centered and intact instead of shrinking the tool.
        const icon=sectorTextBox(entry.start,entry.end,10,entry.inner,entry.outer)
        return {x:icon.x,y:icon.y,halfWidth:0,glyphCenter:icon.y,
                glyphSize:icon.halfWidth>=10?20:0,firstBaseline:0,lineStep:10}
    }
    function containsTool(node){
        const members=node.geometryModes ? node.geometryModes.reduce((all,mode)=>all.concat(mode.members),[]) : children(node)
        return members.length?members.some(containsTool):node.id===toolId
    }
    function inAngle(entry,angle){
        const half=(entry.end-entry.start)/2
        return half>=180||Math.abs(angleDelta(angle,entry.mid))<=half
    }
    function hitRing(pos,ring){
        if(!ring||!ring.length||pos.r<ring[0].inner||pos.r>ring[0].outer)return null
        return ring.find(e=>inAngle(e,pos.angle))||null
    }
    function currentHit(pos){return hitRing(pos,page===0?quickOuterItems:rings[rings.length-1])}
    function returnParent(){return branch[branch.length-1]}
    function expandable(entry){return entry&&entry.node&&children(entry.node).length}
    function containsWheel(pos){
        if(pos.r<innerRadius)return true
        if(page!==0)return navigationItems.some(entry=>insideSector(entry,pos))
        return sectors.some(entry=>insideSector(entry,pos)) || quickOuterItems.some(entry=>insideSector(entry,pos))
    }
    function returnToRoot(){
        clearBack();reopenGuard=null
        if(page>1){rings=rings.slice(0,1);branch=[]}
        else if(page===0)expandedChoiceKey=""
        highlighted=""
    }
    function clearBack(){backGrace.stop();pendingBack=null}
    function resetNavigation(){
        clearBack();reopenGuard=null;rings=[];branch=[];expandedChoiceKey="";paletteChannelIndex=0
        customColorMode=false;navigating=false;lastPosition=null;outsidePress=null;hubPress=null;highlighted=""
    }
    function toggleView(){
        clearBack();reopenGuard=null;expandedChoiceKey="";highlighted=""
        if(page!==0){rings=[];branch=[]}
        else if(groups.length){rings=[layoutRing(groups,0,null)];branch=[]}
    }
    function expand(entry){
        const members=children(entry.node)
        if(!members.length)return
        clearBack();reopenGuard=null
        branch=branch.concat([entry])
        rings=rings.concat([layoutRing(members,entry.depth+1,entry)])
    }
    function insideSector(entry,pos){
        return entry&&pos&&pos.r>=entry.inner&&pos.r<entry.outer&&inAngle(entry,pos.angle)
    }
    function sectorInset(entry,pos){
        const half=(entry.end-entry.start)/2
        const side=half>=180?Infinity:pos.r*Math.sin(Math.min(90,half-Math.abs(angleDelta(pos.angle,entry.mid)))*Math.PI/180)
        return Math.min(pos.r-entry.inner,entry.outer-pos.r,side)
    }
    function popRing(pos){
        const entry=returnParent()
        clearBack()
        branch=branch.slice(0,-1)
        rings=rings.slice(0,-1)
        reopenGuard={entry,lowRadius:pos.r}
    }
    function confirmBack(){
        if(!pendingBack||!lastPosition||!navigating)return
        if(insideSector(pendingBack,lastPosition))popRing(lastPosition)
        else clearBack()
        updateHighlight(lastPosition)
        wheelPaint.requestPaint()
    }
    function updateHighlight(pos){
        const hit=currentHit(pos)
        highlighted=hit?hit.key:""
    }
    // Process a continuous pointer path, including segments spanning
    // multiple rings between coalesced move events.
    function navigateTo(pos,previous,pressedHere,radialSpeed){
        // A separate hub route works from any direction. Slow grazing needs
        // a deeper entry; a brisk inward stroke can cross the smaller buffer.
        // Ordinary backtracking still only pops through the original parent.
        const inwardBuffer=Math.min(innerRadius/3,boundarySlop*(radialSpeed>=.45?.5:1))
        if(page===0){
            const hubEdge=innerRadius-inwardBuffer
            if(expandedChoice&&previous&&previous.r>=hubEdge&&pos.r<hubEdge)returnToRoot()
            updateHighlight(pos)
            return
        }
        if(page>1&&pos.r<(pressedHere?innerRadius:innerRadius-inwardBuffer)){
            returnToRoot()
            return
        }
        const outward=previous&&pos.r>previous.r
        const entry=returnParent()
        if(entry){
            if(!insideSector(entry,pos))clearBack()
            else {
                if(!pendingBack&&(pressedHere||!insideSector(entry,previous))){
                    pendingBack=entry
                    backGrace.restart()
                }
                if(pendingBack&&sectorInset(entry,pos)>=boundarySlop){
                    popRing(pos)
                    updateHighlight(pos)
                    return
                }
            }
        }
        if(reopenGuard){
            // Start inside the same parent; keep counting through its
            // outer rim, but discard travel through the hub or a sibling.
            const {entry,lowRadius}=reopenGuard
            let low=null
            if(inAngle(entry,pos.angle)&&pos.r>=entry.inner){
                if(lowRadius!==null)low=Math.min(lowRadius,pos.r)
                else if(insideSector(entry,pos))low=pos.r
            }
            if(!pressedHere&&low!==null&&outward&&pos.r-low>=reopenTravel){
                expand(entry)
                updateHighlight(pos)
                return
            }
            reopenGuard={entry,lowRadius:low}
        }
        const hit=currentHit(pos)
        if(expandable(hit)&&
           (pressedHere||((!reopenGuard||hit.key!==reopenGuard.entry.key)&&(!previous||pos.r>=previous.r))))expand(hit)
        updateHighlight(pos)
    }
    function moveNavigation(pos){
        if(!navigating)return
        if(!lastPosition){lastPosition=pos;return}
        const from=lastPosition,dx=pos.x-from.x,dy=pos.y-from.y
        const count=Math.max(1,Math.ceil(Math.hypot(dx,dy)/Math.max(2,boundarySlop/2)))
        if(dx||dy){
            const now=Date.now(),elapsed=Math.max(12,now-lastSampleTime)
            lastSampleTime=now
            const speed=Math.hypot(dx,dy)*wheelScale/elapsed
            for(let i=1;i<=count;i++){
                const next=polarPosition(from.x+dx*i/count,from.y+dy*i/count)
                const direction=((lastPosition.x-next.x)*next.x+(lastPosition.y-next.y)*next.y)/
                    Math.max(1,Math.hypot(next.x-lastPosition.x,next.y-lastPosition.y)*next.r)
                navigateTo(next,lastPosition,false,speed*Math.max(0,direction))
                lastPosition=next
            }
        }
        wheelPaint.requestPaint()
    }
    function navigationGroups(){
        const groupsById=new Map()
        for(const t of services.tools){
            if(!(t.gesture||t.surfaces?.includes("canvas.surface.point-presenter"))||t.file_input?.length||t.variant&&t.id!==t.variant.primary)continue
            const id=t.group?"group:"+t.group.id:"tool:"+t.id
            if(!groupsById.has(id)){
                const ringLabel=t.group?.compact_label || (t.group?.id==="phenix.navigation.tools"?qsTr("View"):"")
                groupsById.set(id,{id,label:t.group?.label||t.label,ringLabel,icon:t.icon,members:[]})
            }
            const group=groupsById.get(id), mode=ToolLabels.geometry(t)
            let destination=group
            if(mode){
                destination=group.members.find(node=>node.mode===mode)
                if(!destination){
                    destination={id:id+":"+mode,mode,label:mode==="draw"?qsTr("Draw"):qsTr("Construct"),icon:t.icon,members:[]}
                    group.members.push(destination)
                }
            }
            const current=t.variant?services.preferredVariant(t):t
            destination.members.push({id:current?.id||t.id,label:ToolLabels.family(t),icon:current?.icon||t.icon})
        }
        // Stable ordering without asking the document editor to build a wheel.
        return Array.from(groupsById.keys()).sort().map(id=>{
            const group=groupsById.get(id)
            // Group metadata also organizes the dock and tool catalog.
            // A single eligible tool needs no navigational level here.
            if(group.members.some(node=>node.mode)){
                group.members.sort((a,b)=>a.mode===b.mode?0:a.mode==="draw"?-1:1)
                group.geometryModes=group.members
                delete group.members
                return group
            }
            return group.members.length===1?group.members[0]:group
        })
    }
    function openFor(tool,position){
        const menu=services.menu(tool)
        if(tool!==services.activeTool||!services.owns(tool))return false
        toolId=tool;panel=menu.panel||({values:{}})
        groups=navigationGroups()
        resetNavigation()
        quickControls=menu.radial?.sectors||[]
        colorChannels=(menu.radial?.palettes||[]).map(parameter=>({
            parameter,swatches:services.paletteEntries(parameter)
        }))
        if(!sectors.length&&!colorChannels.length&&!groups.length)return false
        activeSector=-1;activeThumb=-1
        const at=services.contentItem.mapFromItem(null,position.x,position.y)
        x=Math.max(8,Math.min(services.width-width-8,at.x-width/2))
        y=Math.max(services.safeMargin+8,Math.min(services.height-services.safeBottomMargin-height-8,at.y-height/2))
        open()
        wheelPaint.requestPaint()
        return true
    }
    function fraction(parameter){
        return services.sliderFraction(parameter,panel.values[parameter.key])
    }
    function rangeAxis(sector){
        const angle=(sector.mid-90)*Math.PI/180
        return Qt.point(Math.cos(angle),Math.sin(angle))
    }
    function rangeRadius(sector,thumb){
        const parameter=sector.parameter
        return rangeStart+(rangeEnd-rangeStart)*services.sliderFraction(parameter,panel.values[parameter.key][thumb])
    }
    function rangeHandle(sector,thumb){
        const axis=rangeAxis(sector),radius=rangeRadius(sector,thumb)
        // Slightly offset the grips sideways; both still read the same radial track.
        // This keeps either grip separately selectable when the values are equal.
        const offset=(thumb===0?-1:1)*Math.min(11,radius*Math.tan((sector.end-sector.start)*Math.PI/540))
        return Qt.point(axis.x*radius-axis.y*offset,axis.y*radius+axis.x*offset)
    }
    function rangeProjection(sector,pos){
        const axis=rangeAxis(sector)
        return pos.x*axis.x+pos.y*axis.y
    }
    function chooseAdjustment(pos){
        if(activeSector<0)return
        const sector=sectors[activeSector],p=sector.parameter,current=panel.values[p.key]
        let value
        if(activeThumb>=0){
            const radius=rangeProjection(sector,pos)+thumbOffset
            const next=services.sliderValue(p,(radius-rangeStart)/(rangeEnd-rangeStart))
            const ordered=activeThumb===0?Math.min(next,current[1]):Math.max(next,current[0])
            if(Math.abs(ordered-current[activeThumb])<1e-8)return
            value=activeThumb===0?[ordered,current[1]]:[current[0],ordered]
        }else{
            value=services.sliderValue(p,(pos.r-innerRadius)/(outerRadius-innerRadius))
            if(value===current)return
        }
        const values=Object.assign({},panel.values)
        values[p.key]=value
        panel=Object.assign({},panel,{values:values})
        services.queueParameter(toolId,p.key,value)
        wheelPaint.requestPaint()
    }
    function polarPosition(x,y){
        return {x,y,r:Math.hypot(x,y),angle:(Math.atan2(y,x)*180/Math.PI+450)%360}
    }
    function positionAt(px,py){
        return polarPosition(px/wheelScale-center,py/wheelScale-center)
    }
    function beginNavigation(pos){
        navigating=true;lastPosition=pos;lastSampleTime=Date.now();clearBack();reopenGuard=null
        navigateTo(pos,null,true,0)
        wheelPaint.requestPaint()
    }
    function startAt(px,py){
        const pos=positionAt(px,py)
        if(!containsWheel(pos)){
            outsidePress={x:px,y:py,dragged:false}
            return
        }
        if(pos.r<innerRadius){
            hubPress={x:px,y:py,time:Date.now()}
            beginNavigation(pos)
            return
        }
        if(page!==0||pos.r>=outerRadius){
            beginNavigation(pos)
            return
        }
        const indexOfSector=sectors.findIndex(s=>pos.angle>=s.start&&pos.angle<s.end)
        if(indexOfSector<0)return
        const sector=sectors[indexOfSector],kind=sector.parameter.kind.type
        if(usesOuterChoice(sector)){
            expandedChoiceKey=expandedChoice===sector?"":sector.parameter.key
            beginNavigation(pos)
            return
        }
        if(expandedChoice){expandedChoiceKey="";wheelPaint.requestPaint()}
        if(kind==="number"){
            activeSector=indexOfSector
            chooseAdjustment(pos)
        }else if(kind==="range"){
            const distance=point=>Math.hypot(pos.x-point.x,pos.y-point.y)
            activeSector=indexOfSector
            activeThumb=distance(rangeHandle(sector,0))<=distance(rangeHandle(sector,1))?0:1
            thumbOffset=rangeRadius(sector,activeThumb)-rangeProjection(sector,pos)
            wheelPaint.requestPaint()
        }
    }
    function applyPaletteColor(rgb){
        if(!services.applyParameter(toolId,colorParameter.key,rgb))return
        if(colorChannels.length===1){close();return}
        // Refresh from authoritative settings: editing the primary can detach a
        // named color, whereas editing a secondary must not touch the primary.
        panel=services.menu(toolId).panel
        customColorMode=false
        wheelPaint.requestPaint()
    }
    function applyPaletteTarget(target){
        const id=toolId
        const parameter=colorParameter
        if(target.rgb){
            applyPaletteColor(target.rgb)
            return
        }
        if(target.key==="custom"){
            customColorMode=true
            radialPicker.begin(currentPaletteRgb)
        }else if(target.key==="channel"){
            paletteChannelIndex=(paletteChannelIndex+1)%colorChannels.length
        }else if(target.key==="menu"){
            close()
            Qt.callLater(()=>services.openParameter(id,parameter,radialWheel.contentItem))
        }
    }
    function dragAt(px,py){
        if(outsidePress){
            if(Math.hypot(px-outsidePress.x,py-outsidePress.y)>8)outsidePress.dragged=true
            return
        }
        if(hubPress&&Math.hypot(px-hubPress.x,py-hubPress.y)>8)hubPress=null
        const pos=positionAt(px,py)
        if(activeSector>=0)chooseAdjustment(pos)
        else moveNavigation(pos)
    }
    function refreshControls(id) {
        if(!visible||toolId!==id||services.activeTool!==id)return
        const menu=services.menu(id)
        panel=menu.panel
        // Conditional controls can change after a gesture commits.
        const next=menu.radial?.sectors||[]
        if(JSON.stringify(next)!==JSON.stringify(quickControls))
            Qt.callLater(()=>{
                if(radialWheel.visible&&radialWheel.toolId===id&&services.activeTool===id)
                    radialWheel.quickControls=next
            })
    }
    function finishAt(px,py){
        const pos=positionAt(px,py)
        if(outsidePress){
            const tap=!outsidePress.dragged&&Math.hypot(px-outsidePress.x,py-outsidePress.y)<=8
            outsidePress=null
            if(tap&&!containsWheel(pos))close()
            return
        }
        if(activeSector>=0){
            chooseAdjustment(pos)
            const id=toolId,key=sectors[activeSector].parameter.key
            activeSector=-1;activeThumb=-1
            services.flushParameter(id,key)
            refreshControls(id)
        }
        const toggle=hubPress&&pos.r<innerRadius&&Date.now()-hubPress.time<450&&
            Math.hypot(px-hubPress.x,py-hubPress.y)<=8
        hubPress=null
        if(toggle)toggleView()
        else if(navigating){
            moveNavigation(pos)
            const target=currentHit(pos)
            // Cancellation or returning through the hub never changes the view.
            if(target&&page===0&&expandedChoice){
                const p=expandedChoice.parameter
                const id=toolId
                expandedChoiceKey=""
                if(services.choiceIndex(p,panel.values[p.key])!==target.index&&
                   services.applyParameter(id,p.key,target.value))refreshControls(id)
            }else if(target&&paletteOpen)applyPaletteTarget(target)
            else if(target?.node?.modeTarget){
                const parentEntry=branch[branch.length-1]
                services.selectGeometryMode(target.node.modeTarget)
                rings=rings.slice(0,-1).concat([layoutRing(children(parentEntry.node),target.depth,parentEntry)])
            }else if(target&&target.node&&!children(target.node).length){
                const id=target.node.id
                close()
                Qt.callLater(()=>services.activate(id))
            }
        }
        clearBack();reopenGuard=null;activeSector=-1;activeThumb=-1;navigating=false;lastPosition=null;highlighted=""
        wheelPaint.requestPaint()
    }
    function interruptAdjustment() {
        if(activeSector<0)return
        const parameter=sectors[activeSector].parameter
        activeSector=-1;activeThumb=-1
        if(parameter.commit_on_release){
            services.discardParameter(toolId,parameter.key)
            refreshControls(toolId)
        }else services.flushParameter(toolId,parameter.key)
    }
    function cancelAt(){
        outsidePress=null;hubPress=null
        interruptAdjustment()
        clearBack();reopenGuard=null;activeSector=-1;activeThumb=-1;navigating=false;lastPosition=null;highlighted=""
        wheelPaint.requestPaint()
    }
    onClosed:{
        interruptAdjustment()
        resetNavigation()
    }
    contentItem:Item{
        Canvas {
            id:wheelPaint
            visible:!radialWheel.customColorMode
            anchors.fill:parent
            readonly property real paintPad:26*radialWheel.wheelScale
            anchors.margins:-paintPad
            renderTarget:Canvas.Image
            antialiasing:true
            onWidthChanged:requestPaint()
            onHeightChanged:requestPaint()
            Connections {
                target:services
                function onThemeRolesChanged(){wheelPaint.requestPaint()}
            }
            onPaint:{
                const ctx=getContext("2d");ctx.reset()
                ctx.clearRect(0,0,width,height)
                ctx.translate(paintPad,paintPad)
                ctx.scale(radialWheel.wheelScale,radialWheel.wheelScale)
                const c=radialWheel.center,inner=radialWheel.innerRadius,outer=radialWheel.outerRadius
                const radians=a=>(a-90)*Math.PI/180
                function wedge(a,b,r1,r2,fill,stroke){
                    const gap=Radial.inset(a,b,Math.min(1,(b-a)*0.12))
                    Radial.annulus(ctx,c,a+gap,b-gap,r1,r2,fill,stroke,1.5)
                }
                function label(a,r,text,size,color){
                    const t=radians(a)
                    ctx.font=size+"px sans-serif";ctx.textAlign="center";ctx.textBaseline="middle"
                    ctx.fillStyle=color;ctx.fillText(String(text),c+Math.cos(t)*r,c+Math.sin(t)*r)
                }
                // Keep text upright, but fit its entire rectangular block
                // inside the annular sector. Radial offsets alone make
                // labels and values collide in horizontal wedges.
                function sectorLabel(a,b,title,value,withIcon,entry,labelBand){
                    const hasValue=value!==undefined
                    const labelHeight=labelBand!==undefined?10:hasValue?18:12
                    const box=entry?radialWheel.navigationTextBox(entry):radialWheel.sectorTextBox(a,b,labelHeight,labelBand,outer)
                    if(box.halfWidth<3)return
                    const x=box.x,y=box.y,maxWidth=2*box.halfWidth-2
                    ctx.textAlign="center";ctx.textBaseline="middle";ctx.fillStyle=services.uiOnSurface.toString()
                    function elide(s){
                        if(ctx.measureText(s).width<=maxWidth)return s
                        while(s.length&&ctx.measureText(s+"…").width>maxWidth)s=s.slice(0,-1)
                        return ctx.measureText(s+"…").width<=maxWidth?s+"…":""
                    }
                    ctx.font=(labelBand===undefined?10:9)+"px sans-serif"
                    title=String(title)
                    let lines=[title]
                    if(labelBand===undefined&&entry?.depth!==0&&ctx.measureText(title).width>maxWidth){
                        const words=title.split(" ")
                        let score=Infinity
                        for(let j=1;j<words.length;j++){
                            const first=words.slice(0,j).join(" "),second=words.slice(j).join(" ")
                            const width=Math.max(ctx.measureText(first).width,ctx.measureText(second).width)
                            if(width<score){score=width;lines=[first,second]}
                        }
                    }
                    if(withIcon)ctx.textBaseline="alphabetic"
                    const startY=withIcon?box.firstBaseline:y-(lines.length-1)*6-(hasValue?(labelBand===undefined?6:5):0)
                    const lineStep=withIcon?box.lineStep:12
                    for(let j=0;j<lines.length;j++)ctx.fillText(elide(lines[j]),x,startY+j*lineStep)
                    if(hasValue){
                        ctx.font=(labelBand===undefined?11:9)+"px sans-serif"
                        ctx.fillText(elide(String(value)),x,y+(labelBand===undefined?(lines.length===2?12:7):5))
                    }
                }
                const accent=services.uiFocus.toString()
                const selectedFill=services.uiSelected.toString()
                const wedgeFill=services.uiSurface.toString()
                const ink=services.uiOnSurface.toString()
                function paintRange(sector,active){
                    const axis=radialWheel.rangeAxis(sector)
                    const track=(lo,hi,color,lineWidth)=>{
                        ctx.beginPath();ctx.moveTo(c+axis.x*lo,c+axis.y*lo)
                        ctx.lineTo(c+axis.x*hi,c+axis.y*hi)
                        ctx.strokeStyle=color;ctx.lineWidth=lineWidth;ctx.stroke()
                    }
                    track(radialWheel.rangeStart,radialWheel.rangeEnd,"#a9b5c1",3)
                    track(radialWheel.rangeRadius(sector,0),radialWheel.rangeRadius(sector,1),accent,5)
                    for(let thumb=0;thumb<2;thumb++){
                        const point=radialWheel.rangeHandle(sector,thumb)
                        const radius=radialWheel.rangeRadius(sector,thumb)
                        ctx.beginPath();ctx.moveTo(c+axis.x*radius,c+axis.y*radius)
                        ctx.lineTo(c+point.x,c+point.y);ctx.strokeStyle="white";ctx.lineWidth=1.5;ctx.stroke()
                        ctx.beginPath();ctx.arc(c+point.x,c+point.y,8,0,2*Math.PI)
                        ctx.fillStyle=active&&radialWheel.activeThumb===thumb?accent:thumb===0?"#37414d":"white";ctx.fill()
                        ctx.strokeStyle="white";ctx.lineWidth=2;ctx.stroke()
                    }
                }
                const sectors=radialWheel.sectors
                const items=radialWheel.navigationItems
                const rim=services.uiOnSurfaceVariant
                const seam=services.uiOutline.toString()
                const shadow=Qt.rgba(0,0,0,Colors.luminance(wedgeFill)>.45?.34:.60)
                const shadowClear=Qt.rgba(0,0,0,0)
                function plate(a,b,from,to,halo){
                    Radial.backplate(ctx,c,a,b,from,to,services.uiContainer,rim,shadow,shadowClear,halo)
                }
                function band(entries){
                    const span=Radial.bandSpan(entries)
                    if(span)plate(span.start,span.end,Math.max(0,span.inner-2),span.outer)
                }
                function paintHub(quick){
                    const paper=services.previewPaper.toString()
                    ctx.beginPath();ctx.arc(c,c,inner-4,0,2*Math.PI)
                    ctx.fillStyle=quick?paper:selectedFill;ctx.fill()
                    if(radialWheel.hubPress||hubToggle.activeFocus){
                        ctx.strokeStyle=accent;ctx.lineWidth=2;ctx.stroke()
                    }
                    if(!quick){
                        label(0,6,qsTr("Quick"),11,ink)
                        label(180,8,qsTr("settings"),11,ink)
                    }
                }
                if(radialWheel.page!==0){
                    // Keep the base fade short and fixed across branch changes.
                    // Additional backing and fade follow only the open fan.
                    plate(0,360,0,radialWheel.ringBoundary(1),16)
                    for(const ring of radialWheel.rings.slice(1))band(ring)
                    for(const entry of items){
                        const hot=radialWheel.highlighted===entry.key
                        const current=radialWheel.currentEntry(entry)
                        const edge=hot?(current?radialWheel.accentInk:accent):current?accent:seam
                        wedge(entry.start,entry.end,entry.inner,entry.outer,
                              radialWheel.navigationFill(entry).toString(),edge.toString())
                    }
                    paintHub(false)
                    return
                }
                if(sectors.length){
                    const fanOpen=!!(radialWheel.expandedChoice||radialWheel.paletteOpen)
                    plate(0,360,0,outer,16)
                    if(fanOpen)band(radialWheel.quickOuterItems)
                }
                for(let i=0;i<sectors.length;i++){
                    const sector=sectors[i],p=sector.parameter,a=sector.start,b=sector.end
                    if(p.kind.type==="choice"){
                        if(radialWheel.usesOuterChoice(sector)){
                            const active=radialWheel.expandedChoice===sector
                            wedge(a,b,inner,outer,active?selectedFill:wedgeFill,active?accent:null)
                            const picked=services.choiceIndex(p,radialWheel.panel.values[p.key])
                            sectorLabel(a,b,p.label+" ›",p.compact?.choices?.[picked]||p.kind.choices[picked]?.[0],false,null)
                        }
                        continue
                    }
                    wedge(a,b,inner,outer,wedgeFill,seam)
                    if(p.kind.type==="range")paintRange(sector,radialWheel.activeSector===i)
                    else wedge(a,b,inner,inner+(outer-inner)*radialWheel.fraction(p),selectedFill)
                    if(p.snap_marks)for(const mark of p.marks||[]){
                        const radius=Math.max(inner+4,Math.min(outer-4,inner+(outer-inner)*services.sliderFraction(p,mark[0])))
                        ctx.beginPath()
                        ctx.arc(c,c,radius,radians(b-9),radians(b-2))
                        ctx.strokeStyle=accent;ctx.lineWidth=1.5;ctx.stroke()
                    }
                    if(radialWheel.activeSector===i){
                        ctx.beginPath();ctx.arc(c,c,outer-1,radians(a+1),radians(b-1));ctx.strokeStyle=accent;ctx.lineWidth=3;ctx.stroke()
                    }
                    sectorLabel(a,b,p.compact?.label||p.label,
                                services.parameterLabel(p,radialWheel.panel.values[p.key])+(p.compact?.unit||""),
                                false,null,p.kind.type==="range"?radialWheel.rangeEnd+8:undefined)
                }
                if(radialWheel.expandedChoice){
                    const p=radialWheel.expandedChoice.parameter
                    const selected=services.choiceIndex(p,radialWheel.panel.values[p.key])
                    for(const item of radialWheel.outerChoiceItems){
                        const active=item.index===selected||radialWheel.highlighted===item.key
                        wedge(item.start,item.end,item.inner,item.outer,active?selectedFill:wedgeFill,
                              active?accent:services.uiOutline.toString())
                        sectorLabel(item.start,item.end,item.label,undefined,!!item.icon,item)
                    }
                }else if(radialWheel.paletteOpen){
                    const current=services.hex(radialWheel.currentPaletteRgb)
                    for(const item of radialWheel.paletteItems){
                        const color=item.rgb?services.hex(item.rgb):null
                        const hot=radialWheel.highlighted===item.key
                        // A swatch close to the paper or wheel surface needs
                        // a visible edge, not a lighter, inaccurate swatch.
                        const lowContrast=color&&Math.min(Colors.contrast(color,wedgeFill),
                            Colors.contrast(color,services.previewPaper.toString()))<2
                        const outline=(lowContrast?services.uiOnSurfaceVariant:services.uiOutline).toString()
                        const focus=color&&Colors.luminance(color)>.45?"#222831":"#ffffff"
                        wedge(item.start,item.end,item.inner,item.outer,color||(hot?selectedFill:wedgeFill),
                              hot||color===current?focus:outline)
                        if(item.label){
                            const textBox=radialWheel.sectorTextBox(item.start,item.end,13,item.inner,item.outer)
                            ctx.font="10px sans-serif";ctx.textAlign="center";ctx.textBaseline="middle"
                            ctx.fillStyle=ink
                            ctx.fillText(item.label,textBox.x,textBox.y,Math.max(1,textBox.halfWidth*2-2))
                        }else if(color===current){
                            const angle=radians(item.mid),r=(item.inner+item.outer)/2
                            const x=c+Math.cos(angle)*r,y=c+Math.sin(angle)*r
                            ctx.beginPath();ctx.arc(x,y,9,0,2*Math.PI);ctx.fillStyle="#222831";ctx.fill()
                            ctx.font="12px sans-serif";ctx.textAlign="center";ctx.textBaseline="middle"
                            ctx.fillStyle="white";ctx.fillText("✓",x,y)
                        }
                    }
                }
                paintHub(true)
            }
        }
        CanvasStrokePreview {
            services:radialWheel.services
            id:radialPreview
            objectName:"radialLiveStroke"
            anchors.centerIn:parent
            width:72*radialWheel.wheelScale;height:34*radialWheel.wheelScale
            sample:true;sampleHeight:Math.round(height)
            showFrame:false;showFitMarker:false
            toolId:radialWheel.toolId;values:radialWheel.panel.values||({})
            visible:radialWheel.page===0&&!radialWheel.customColorMode
            previewEnabled:radialWheel.visible&&visible
        }
        CanvasToolIcon{
            theme:radialWheel.services
            anchors.centerIn:parent
            visible:radialWheel.page===0&&!radialWheel.customColorMode&&!radialPreview.renderedPreview
            svg:radialWheel.toolDescriptor.icon||""
            colorSample:radialWheel.toolDescriptor.icon_color_sample||""
            sampleColorHex:colorSample?services.hex(services.toolColor(radialWheel.toolId,services.colorRevision)):""
            ink:"#303842"
            width:28*radialWheel.wheelScale;height:width
        }
        Repeater {
            model:radialWheel.navigationItems
            delegate:Item {
                id:navItem
                required property var modelData
                readonly property var labelBox:radialWheel.navigationTextBox(modelData)
                readonly property real factor:radialWheel.wheelScale
                readonly property var entry:modelData.node
                readonly property var toolDescriptor:services.tools.find(t=>t.id===entry.id)||({})
                visible:labelBox.glyphSize>0
                width:Math.max(labelBox.glyphSize,2*labelBox.halfWidth+(modelData.depth===0?2:-2))*factor
                height:(modelData.depth===0?34:46)*factor
                x:labelBox.x*factor-width/2
                y:labelBox.y*factor-height/2
                Accessible.role:Accessible.Button
                Accessible.name:entry.accessibleLabel||entry.label
                Accessible.onPressAction:{
                    const px=labelBox.x*factor,py=labelBox.y*factor
                    radialWheel.startAt(px,py)
                    radialWheel.finishAt(px,py)
                }
                CanvasToolIcon {
                    theme:radialWheel.services
                    objectName:"radialGlyph-"+navItem.entry.id
                    width:navItem.factor*navItem.labelBox.glyphSize;height:width
                    anchors.horizontalCenter:parent.horizontalCenter
                    y:navItem.labelBox.glyphCenter*navItem.factor-navItem.y-height/2
                    svg:navItem.entry.icon||""
                    colorSample:navItem.toolDescriptor.icon_color_sample||""
                    sampleColorHex:colorSample?services.hex(services.toolColor(navItem.toolDescriptor.id,services.colorRevision)):""
                    sampleBackdrop:radialWheel.navigationFill(navItem.modelData)
                    ink:radialWheel.currentEntry(navItem.modelData)?radialWheel.accentInk:services.uiOnSurface
                }
                Label {
                    objectName:"radialLabel-"+navItem.entry.id
                    visible:navItem.labelBox.halfWidth>0
                    width:parent.width
                    height:parent.height-21*navItem.factor
                    anchors.bottom:parent.bottom
                    text:navItem.entry.ringLabel||navItem.entry.label
                    maximumLineCount:navItem.modelData.depth===0?1:2
                    wrapMode:Text.WordWrap
                    font.pixelSize:Math.max(1,Math.round(11*navItem.factor))
                    minimumPixelSize:Math.max(1,Math.floor(10*navItem.factor))
                    fontSizeMode:Text.Fit
                    horizontalAlignment:Text.AlignHCenter
                    verticalAlignment:Text.AlignVCenter
                    elide:Text.ElideRight
                    color:radialWheel.currentEntry(navItem.modelData)?radialWheel.accentInk:services.uiOnSurface
                    font.bold:radialWheel.currentEntry(navItem.modelData)
                    Accessible.ignored:true
                }
            }
        }
        Repeater {
            model:radialWheel.page===0?radialWheel.outerChoiceItems:[]
            delegate:CanvasChoiceIcon {
                required property var modelData
                readonly property var labelBox:radialWheel.navigationTextBox(modelData)
                visible:!!modelData.icon&&labelBox.glyphSize>0
                presentation:modelData.icon
                width:radialWheel.wheelScale*labelBox.glyphSize;height:width
                x:labelBox.x*radialWheel.wheelScale-width/2
                y:labelBox.glyphCenter*radialWheel.wheelScale-height/2
            }
        }
        MouseArea {
            objectName:"radialSectorInput"
            enabled:!radialWheel.customColorMode
            anchors.fill:parent
            preventStealing:true
            onPressed:mouse=>radialWheel.startAt(mouse.x,mouse.y)
            onPositionChanged:mouse=>{if(pressed)radialWheel.dragAt(mouse.x,mouse.y)}
            onReleased:mouse=>radialWheel.finishAt(mouse.x,mouse.y)
            onCanceled:radialWheel.cancelAt()
        }
        Repeater {
            model:radialWheel.choiceSectors
            delegate:RadialChoiceWedge {
                required property var modelData
                id:settingWedge
                objectName:"radialChoiceWedge-"+modelData.parameter.key
                anchors.fill:parent
                visible:radialWheel.page===0&&!radialWheel.customColorMode
                enabled:visible&&!radialWheel.navigating&&radialWheel.activeSector<0
                origin:radialWheel.center
                scaleFactor:radialWheel.wheelScale
                sector:modelData
                title:modelData.parameter.compact?.label||modelData.parameter.label
                options:modelData.parameter.kind.choices.map((choice,i)=>({
                    label:modelData.parameter.compact?.choices?.[i]||choice[0],
                    accessibleLabel:modelData.parameter.label+": "+choice[0],
                    icon:(modelData.parameter.kind.icons||[])[i]||null
                }))
                selectedIndex:services.choiceIndex(modelData.parameter,radialWheel.panel.values[modelData.parameter.key])
                accent:services.uiFocus
                panelColor:services.uiSurface;trackColor:services.uiContainer
                selectionColor:services.uiSelected;outlineColor:services.uiOutline;ink:services.uiOnSurface
                accentInk:radialWheel.accentInk
                fitBox:(a,b,h,ri,ro)=>radialWheel.sectorTextBox(a,b,h,ri,ro)
                optionContent:Component {
                    Rectangle {
                        color:services.uiContainer;radius:width/4
                        CanvasChoiceIcon {
                            objectName:"radialChoiceIcon-"+parent.parent.indexInWedge
                            anchors.centerIn:parent;width:parent.width-2;height:width
                            presentation:parent.parent.presentation
                        }
                    }
                }
                onChosen:index=>{
                    radialWheel.expandedChoiceKey=""
                    wheelPaint.requestPaint()
                    const p=modelData.parameter,value=p.kind.choices[index][1]
                    const oldTool=radialWheel.toolId
                    if(services.applyParameter(oldTool,p.key,value))radialWheel.refreshControls(oldTool)
                }
            }
        }
        Item {
            id:hubToggle
            anchors.centerIn:parent
            width:2*radialWheel.innerRadius*radialWheel.wheelScale;height:width
            visible:!radialWheel.customColorMode
            activeFocusOnTab:visible
            Accessible.role:Accessible.Button
            Accessible.name:radialWheel.page===0?qsTr("Show tools"):qsTr("Show quick settings")
            onActiveFocusChanged:wheelPaint.requestPaint()
            Accessible.onPressAction:switchView()
            Keys.onSpacePressed:switchView()
            Keys.onReturnPressed:switchView()
            function switchView(){
                if(radialWheel.navigating||radialWheel.activeSector>=0)return
                radialWheel.toggleView()
                wheelPaint.requestPaint()
            }
        }
        RadialColorPicker {
            id:radialPicker
            objectName:"radialCustomPicker"
            anchors.fill:parent
            visible:radialWheel.customColorMode
            origin:radialWheel.center
            scaleFactor:radialWheel.wheelScale
            accent:services.uiFocus
            panelColor:services.uiSurface;innerColor:services.uiContainer
            selectionColor:services.uiSelected;outlineColor:services.uiOutline;ink:services.uiOnSurface
            rimColor:services.uiOnSurfaceVariant
            onBack:{
                radialWheel.customColorMode=false
                wheelPaint.requestPaint()
            }
            onApply:rgb=>radialWheel.applyPaletteColor(rgb)
        }
    }
}
