pragma ComponentBehavior: Bound
import QtQuick

// A provider contributes rows, a component URL, and optional per-frame
// sizing and initial bindings. The host knows no media or document codecs.
Item {
    id: layer
    required property var providers
    required property var documentToItem
    clip: true
    readonly property var placements: {
        const out = Object.create(null)
        const inputs = providers || []
        for (const provider of inputs) {
            for (const frame of provider.rows || []) {
                const key = JSON.stringify([provider.id, frame.context, frame.id])
                out[key] = { provider, frame }
            }
        }
        return out
    }
    ListModel { id: instanceKeys }
    function reconcile() {
        const present = Object.keys(placements)
        // Do not reset the model when a new frame is added or an old one
        // is deleted: neighbouring readers/players keep their instances.
        for (let i = instanceKeys.count - 1; i >= 0; --i) {
            if (!(instanceKeys.get(i).frameKey in placements))
                instanceKeys.remove(i)
        }
        const known = new Set()
        for (let i = 0; i < instanceKeys.count; ++i)
            known.add(instanceKeys.get(i).frameKey)
        for (const key of present) if (!known.has(key)) instanceKeys.append({frameKey:key})
    }
    onPlacementsChanged: reconcile()
    Component.onCompleted: reconcile()

    function map(matrix, x, y) {
        return Qt.point(matrix[0]*x + matrix[2]*y + matrix[4], matrix[1]*x + matrix[3]*y + matrix[5])
    }
    function interceptsSceneInput(scenePoint) {
        const frontToBack = []
        for (let n = 0; n < frames.count; ++n) {
            const placement = frames.itemAt(n)
            if (placement?.presenter)
                frontToBack.push(placement)
        }
        frontToBack.sort((a,b) => a.z-b.z)
        for (let n = frontToBack.length - 1; n >= 0; --n) {
            const item = frontToBack[n].presenter
            if (typeof item.interceptsCanvasInput === "function" && item.interceptsCanvasInput(scenePoint))
                return true
        }
        return false
    }

    Repeater {
        id: frames
        model: instanceKeys
        delegate: Item {
            id: placement
            required property string frameKey
            readonly property var entry: layer.placements[frameKey] || null
            readonly property var frame: entry?.frame || null
            readonly property var provider: entry?.provider || null
            readonly property var presenter: load.item
            readonly property var local: frame?.rect || [0,0,0,0]
            readonly property var minSize: provider?.minSize ? provider.minSize(frame) : [120,100]
            readonly property string componentUrl: String(provider?.component || "")
            function at(localX, localY) {
                const tr = frame?.transform || [1,0,0,1,0,0]
                const doc = layer.map(tr, local[0]+localX, local[1]+localY)
                return layer.map(layer.documentToItem, doc.x, doc.y)
            }
            // Derive geometry and visibility in one evaluation. Separate
            // corner bindings briefly crossed the loader cutoff during a move.
            readonly property var geometry: {
                const a=at(0,0), b=at(local[2],0), c=at(0,local[3]), d=at(local[2],local[3])
                return {x:a.x, y:a.y, w:Math.hypot(b.x-a.x,b.y-a.y), h:Math.hypot(c.x-a.x,c.y-a.y),
                        rotation:Math.atan2(b.y-a.y,b.x-a.x)*180/Math.PI,
                        visible: Math.max(a.x,b.x,c.x,d.x)>0 && Math.min(a.x,b.x,c.x,d.x)<layer.width &&
                                 Math.max(a.y,b.y,c.y,d.y)>0 && Math.min(a.y,b.y,c.y,d.y)<layer.height}
            }
            x: geometry.x
            y: geometry.y
            z: frame?.order || 0
            width: geometry.w
            height: geometry.h
            transformOrigin: Item.TopLeft
            rotation: geometry.rotation

            function loadPresenter() {
                if (!componentUrl) { load.source = ""; return }
                const props = provider.initialProperties ? provider.initialProperties() : ({})
                props.frame = Qt.binding(() => placement.frame || ({}))
                load.setSource(componentUrl, props)
            }
            onComponentUrlChanged: loadPresenter()
            Component.onCompleted: { if (!load.source.toString()) loadPresenter() }
            Loader {
                id: load
                anchors.fill: parent
                active: !!placement.frame && placement.geometry.visible &&
                        placement.geometry.w>=placement.minSize[0] && placement.geometry.h>=placement.minSize[1]
            }
        }
    }
}
