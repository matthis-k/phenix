import QtQuick

// The pattern of the page in view: what it offers, its values, and a draft
// while something is being dragged or hovered. Nothing here knows a pattern.
QtObject {
    id:model
    required property var services
    required property var surface

    readonly property var state:surface.pagePattern
    readonly property string activeId:state.active||""
    // The descriptions stay the same objects while values change, so that
    // controls are not rebuilt under the finger.
    property var patterns:[]
    readonly property var pattern:patterns.find(p=>p.id===activeId)||({id:"",label:"",groups:[]})
    readonly property int index:patterns.findIndex(p=>p.id===activeId)
    readonly property var settings:settingsOf(pattern)

    property string draftId:""
    property var draft:({})
    readonly property bool drafting:draftId!==""
    readonly property var shown:drafting?surface.pagePatternWith(draftId,draft):state
    readonly property var values:shown.values||({})
    readonly property var layers:shown.layers||[]

    onStateChanged:refresh()
    // A draft belongs to the pattern and page it began on.
    readonly property string subject:activeId+"/"+(surface.notebookPages.active||"")
    onSubjectChanged:if(drafting)clear()
    Component.onCompleted:refresh()
    function refresh() {
        const next=state.patterns||[]
        if(next.length!==patterns.length||next.some((p,i)=>p.id!==patterns[i].id))patterns=JSON.parse(JSON.stringify(next))
    }
    function settingsOf(pattern) {
        return pattern.groups.reduce((all,group)=>all.concat(group.settings.map(setting=>Object.assign({group:group.label},setting))),[])
    }
    function setting(key) {return settings.find(s=>s.key===key)}
    function title(setting) {return setting?.group?setting.group+" · "+setting.label:setting?.label||""}
    // How another pattern would look with the values they share.
    function sample(id) {
        if(!id)return []
        if(!state||id===activeId&&!drafting)return layers
        const keys=settingsOf(patterns.find(p=>p.id===id)||pattern).map(s=>s.key)
        const patch={}
        for(const key of Object.keys(draft).filter(key=>keys.includes(key)))patch[key]=draft[key]
        return surface.pagePatternWith(id,patch).layers||[]
    }
    function preview(patch,id) {
        draft=patch;draftId=id||activeId
        surface.previewPagePattern(draftId,patch)
    }
    function clear() {
        draftId="";draft=({})
        surface.clearPatternPreview()
    }
    function store(patch,id) {
        const stored=surface.setPagePattern(id||activeId,patch)
        clear()
        return stored
    }
    function mixed(paper,contrast) {
        const light=.299*paper.r+.587*paper.g+.114*paper.b<.5?1:0
        return Qt.rgba(...[paper.r,paper.g,paper.b].map(c=>c*(1-contrast)+light*contrast),1)
    }
    function paint(setting) {
        const paint=values[setting.key]
        if(!paint)return mixed(surface.effectivePaperColor,setting.kind.contrast)
        const rgb=paint.slot&&services.documentSlot(paint.slot)?.rgb||paint.fallback
        return Qt.rgba(rgb[0]/255,rgb[1]/255,rgb[2]/255,1)
    }
    function layerColor(layer,paper) {
        return layer.rgb?Qt.rgba(layer.rgb[0]/255,layer.rgb[1]/255,layer.rgb[2]/255,1):mixed(paper,layer.contrast)
    }
    function text(setting,value,withUnit=true) {
        if(setting.kind.type==="choice")return setting.kind.choices.find(c=>c[1]===value)?.[0]||""
        const digits=setting.integer||value%1<.05||value%1>.95?0:1
        const number=Number(Number(value).toFixed(1)).toLocaleString(Qt.locale(),"f",digits)
        return withUnit&&setting.compact?.unit?qsTr("%1 %2").arg(number).arg(setting.compact.unit):number
    }
}
