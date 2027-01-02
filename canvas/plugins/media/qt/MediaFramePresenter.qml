pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs
import Phenix.Canvas
import Phenix.Style as Style

Item {
    id: media
    required property var services
    required property var chrome
    MediaFrameRuntime { id: runtime; objectName: "mediaFrameRuntime"; surface: media.services }
    readonly property bool dialogVisible: imageFile.visible || pdfFile.visible || multimediaFile.visible || resourceFile.visible
    property var placement: null
    property var pendingResource: null
    property string pendingContext: ""
    readonly property string resourceTool: "phenix.media.resources"
    readonly property Component notebookResources: Component {
        ResourceLibrary {
            runtime: runtime
            chrome: media.resourceChrome
            onPlace: entry => media.armResource(entry)
            onBrowseFile: resourceFile.open()
        }
    }
    property url importedPdf
    readonly property Component pdfImport: Component {
        PdfImportPanel {
            runtime: runtime
            services: media.services
            chrome: media.chrome
            source: media.importedPdf
            onFinished: media.chrome.hidePanel()
        }
    }
    function importFile(tool, url) {
        if (!tool.file_input.includes("application/pdf")) return false
        importedPdf = url
        chrome.showPanel(pdfImport)
        return true
    }
    function armResource(entry) {
        if (!chrome.openTool(resourceTool)) return
        pendingResource=entry
        pendingContext=services.extensionContextKey()
        chrome.dismissNotebook()
        chrome.hidePanel()
        chrome.notice(qsTr("Tap the canvas to place %1").arg(entry.name))
    }
    readonly property var resourceChrome: QtObject {
        readonly property color secondaryText:media.chrome.secondaryText
        readonly property int touchTarget:media.chrome.touchTarget
        readonly property color accent:media.chrome.accent
        readonly property color accentInk:media.chrome.accentInk
        readonly property color accentFill:media.chrome.accentFill
        readonly property color text:media.chrome.text
        readonly property color container:media.chrome.container
        readonly property color sectionSurface:media.chrome.sectionSurface
        readonly property color sectionRow:media.chrome.sectionRow
        readonly property color selected:media.chrome.selected
        readonly property color outline:media.chrome.outline
        function inspectClipboard(){ return media.chrome.resourceChoices() }
        function releaseClipboard(){ media.chrome.releaseClipboard() }
        function resourceFormat(mime){ return media.chrome.resourceFormat(mime) }
        function requestAction(label,initial,confirm,apply){
            return media.chrome.requestAction(label,initial,confirm,apply)
        }
    }
    Connections {
        target:runtime
        function onResourceTextImported(name,text){
            const option=media.chrome.resourceTextType(text)
            if(!option){media.chrome.notice(qsTr("There is no supported format for this text file."));return}
            runtime.addResourceSource(Object.assign({},option,{name}))
        }
        function onStoredResourceTextReady(mime,text,at){
            if(!media.chrome.placeResourceText(mime,text,at))
                media.chrome.notice(qsTr("This resource could not be placed."))
        }
    }
    Connections {
        target:media.services
        function onNotebookChanged(){media.pendingResource=null}
        function onToolChanged(){if(media.services.tool!==media.resourceTool)media.pendingResource=null}
    }
    TapHandler {
        enabled:media.services.tool===media.resourceTool && media.chrome.allowInteractiveOverlay && media.services.enabled
        acceptedButtons:Qt.LeftButton
        acceptedDevices:PointerDevice.Mouse|PointerDevice.TouchScreen|PointerDevice.TouchPad
        gesturePolicy:TapHandler.DragThreshold
        onTapped:(point)=>{
            const at=media.mapToItem(media.services,point.position)
            const a=media.chrome.viewArea
            if (at.x<a.x||at.y<a.y||at.x>a.x+a.width||at.y>a.y+a.height)return
            Qt.callLater(()=>media.tapResourceAt(at,a))

        }
    }
    function pointTapped(tool,at) {
        if(tool!==resourceTool)return false
        const a=chrome.viewArea
        if(at.x>=a.x&&at.y>=a.y&&at.x<=a.x+a.width&&at.y<=a.y+a.height)
            Qt.callLater(()=>media.tapResourceAt(at,a))
        return true
    }
    function tapResourceAt(at,area) {
        if(services.tool!==resourceTool||!chrome.allowInteractiveOverlay||!services.enabled)return
        if (!pendingResource) { chrome.requestInsertMenu(at,"media"); return }
        const entry=pendingResource
        if(pendingContext!==services.extensionContextKey()){
            pendingResource=null
            chrome.notice(qsTr("The page changed. Choose the resource again."))
            return
        }
        if(runtime.placeResource(entry,area,runtime.captureResourcePlacement(at)))pendingResource=null
    }
    function filePlacement(area, point) {
        return {area:area||chrome.viewArea,target:point ? runtime.captureResourcePlacement(point) : null}
    }
    function placementPoint() {
        return placement?.target ? runtime.resourcePlacementPoint(placement.target) : null
    }
    function acceptPlacement(callback) {
        const point=placementPoint()
        if(placement?.target && (!point || point.x===undefined))return
        callback(point)
    }

    function colors() {
        return {
            services: runtime,
            surfaceColor: Qt.binding(() => media.chrome.surface),
            textColor: Qt.binding(() => media.chrome.text),
            accentColor: Qt.binding(() => media.chrome.accent)
        }
    }
    readonly property var providers: [
        {id: "phenix.media.pdf", rows: runtime.pdfFrames,
         component: Qt.resolvedUrl("PdfFrameView.qml"), minSize: _ => [150,120],
         initialProperties: () => media.colors()},
        {id: "phenix.media.multimedia", rows: runtime.multimediaFrames,
         component: Qt.resolvedUrl("MultimediaFrameView.qml"),
         minSize: frame => [150,frame?.kind === "audio" ? 84 : 120],
         initialProperties: () => Object.assign(media.colors(), {
             allowInlinePlayer: Qt.binding(() => media.chrome.allowInteractiveOverlay && !media.dialogVisible),
             inlineClipRect: Qt.binding(() => media.chrome.viewArea)
         })}
    ]
    readonly property var indexTypes:[
        {id:"phenix.media.pdf-frame",label:qsTr("PDF")},
        {id:"phenix.media.raster",label:qsTr("Image")},
        {id:"phenix.media.playback-frame",label:qsTr("Media"),kinds:{
            audio:qsTr("Audio"),video:qsTr("Video"),youtube:qsTr("YouTube"),web_image:qsTr("Web image / GIF")}}
    ].map(descriptor=>Object.assign({notebookTab:"media"},descriptor))
    readonly property var actions: [
        {id: "placePdfFrame", order:20, shortLabel:qsTr("PDF"), label: qsTr("Place PDF frame…"),
         contextLabel:qsTr("Insert PDF…")},
        {id: "placeMultimediaFrame", order:30, shortLabel:qsTr("Audio / video"), label: qsTr("Place audio or video…"),
         contextLabel:qsTr("Insert audio or video…")},
        {id: "openWebFramePanel", order:40, shortLabel:qsTr("Web media"), label: qsTr("Place from web…"),contextLabel:qsTr("From a link…")},
        {id:"placeImageFrame",order:10,shortLabel:qsTr("Image"),label:qsTr("Image…"),
         contextLabel:qsTr("Insert image…")},
        {id:"chooseResource",order:6,shortLabel:qsTr("Resources"),label:qsTr("Choose a resource…"),
         contextLabel:qsTr("Choose a saved resource…")}
    ].map(action=>Object.assign({notebookTab:"media"},action))
    function invokeAction(id, area, point) {
        placement=filePlacement(area,point)
        if(point && !placement.target?.scope) return false
        if (id === "openWebFramePanel" || id === "chooseResource") {
            chrome.showPanel(id==="chooseResource" ? resourcePicker : webForm)
            return true
        }
        const picker=id==="placeImageFrame" ? imageFile : id==="placePdfFrame" ? pdfFile :
            id==="placeMultimediaFrame" ? multimediaFile : null
        if (!picker) return false
        picker.open()
        return true
    }
    function destinationLabel(entry) {
        return entry.provider === "canvas.pdf"
            ? qsTr("PDF page %1").arg(Number(entry.payload.pdf_page)+1) : ""
    }
    function resolveDestination(provider,schema,target,area,checkOnly) {
        return provider === "canvas.pdf" && schema === 1 && (checkOnly || runtime.resolveDestination(target,area))
    }
    function clipboardChoices(snapshot) {
        const choices=[]
        if (snapshot.hasImage) choices.push({label:qsTr("Paste image"),
            input:{pasteImage:true,imageKey:snapshot.imageKey,imageUri:snapshot.imageUri},
            resource:{kind:"image",label:qsTr("Image"),imageKey:snapshot.imageKey,imageUri:snapshot.imageUri}})
        const fileKind=runtime.clipboardFileKind(snapshot.fileMime)
        if(fileKind && (fileKind!=="image" || !snapshot.hasImage)){
            const label=fileKind==="pdf"?qsTr("Paste PDF"):fileKind==="image"?qsTr("Paste image"):
                snapshot.fileMime.startsWith("audio/")?qsTr("Paste audio"):qsTr("Paste video")
            const type=fileKind==="pdf"?qsTr("PDF"):fileKind==="image"?qsTr("Image"):
                snapshot.fileMime.startsWith("audio/")?qsTr("Audio"):qsTr("Video")
            choices.push({label,input:{file:snapshot.url,fileKind},
                resource:{kind:"file",label:type,url:snapshot.url}})
        }
        const link = snapshot.hasUrls ? snapshot.url.toString() : snapshot.text.trim()
        const kind = runtime.clipboardLinkKind(link)
        if (kind) choices.push({label:kind === "youtube" ? qsTr("Paste as video") : qsTr("Paste as web image"),
            input:{link:link}})
        return choices.length ? {choices} : null
    }
    function additionalResources(snapshot) {
        const url=snapshot.hasUrls ? snapshot.url.toString() : snapshot.text.trim()
        return runtime.resourceLinkSupported(url) ? [{kind:"link",label:qsTr("Link"),url}] : []
    }
    function invokeClipboard(input, point) {
        const scene=services.mapToItem(null,point.x,point.y)
        if (input.pasteImage) return {ok:runtime.pasteClipboardImageAt(scene,input.imageKey,input.imageUri)}
        if(input.fileKind==="pdf")return {ok:runtime.insertPdfFrame(input.file,chrome.viewArea,point)}
        if(input.fileKind==="image")return {ok:runtime.placeImageFile(input.file,point)}
        if(input.fileKind==="media")return {ok:runtime.addMultimediaFile(input.file,"",chrome.viewArea,point)}
        return {ok:runtime.pasteMediaLinkAt(scene,input.link)}
    }

    FileDialog {
        id: imageFile
        objectName: "imageFrameFileDialog"
        title: qsTr("Insert image")
        fileMode: FileDialog.OpenFile
        nameFilters: media.services.imageImportFilters()
        onAccepted: media.acceptPlacement(point=>runtime.placeImageFile(selectedFile,point))
    }
    FileDialog {
        id: pdfFile
        objectName: "pdfFrameFileDialog"
        title: qsTr("Place a PDF frame")
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTr("PDF files (*.pdf)")]
        onAccepted: media.acceptPlacement(point=>runtime.insertPdfFrame(selectedFile,media.placement.area,point))
    }
    FileDialog {
        id: multimediaFile
        objectName: "multimediaFileDialog"
        title: qsTr("Place audio or video")
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTr("Media files (*.mp3 *.m4a *.aac *.flac *.wav *.ogg *.opus *.webm *.mp4 *.mkv *.mov *.mpg *.mpeg *.ogv)")]
        onAccepted: media.acceptPlacement(point=>runtime.addMultimediaFile(selectedFile,"",media.placement.area,point))
    }
    FileDialog {
        id:resourceFile
        objectName:"resourceFileDialog"
        title:qsTr("Add resource to notebook")
        fileMode:FileDialog.OpenFile
        nameFilters:[qsTr("All files (*)")]
        onAccepted:runtime.addResourceSource({kind:"file",url:selectedFile})
    }
    Component {
        id: resourcePicker
        ResourceLibrary {
            runtime:runtime
            chrome:media.resourceChrome
            placing:true
            anchored:!!media.placement?.target
            onCloseRequested:media.chrome.hidePanel()
            onPlace: entry=>{
                if(!media.placement.target) media.armResource(entry)
                else if(runtime.placeResource(entry,media.placement.area,media.placement.target))
                    media.chrome.hidePanel()
            }
        }
    }
    Component {
        id: webForm
        ColumnLayout {
            objectName: "webFramePanel"
            spacing: 8
            RowLayout {
                Layout.fillWidth: true
                Label { text: qsTr("Place from web"); font.pixelSize: 23; Layout.fillWidth: true }
                VectorAction {
                    symbol: "close"; iconColor: media.chrome.text; Accessible.name: qsTr("Close")
                    onClicked: media.chrome.hidePanel()
                }
            }
            Style.ChoiceGroup {
                id: webMediaKind
                tones: media.chrome.tones
                touchTarget: media.chrome.touchTarget
                currentIndex: 0
                onActivated: index => currentIndex = index
                objectName: "webMediaKind"
                Layout.fillWidth: true
                Accessible.name: qsTr("Media type")
                model: [qsTr("Image or GIF"), qsTr("YouTube video")]
            }
            TextField {
                id: webMediaUrl
                objectName: "webMediaUrl"
                Layout.fillWidth: true
                implicitHeight: media.chrome.touchTarget
                maximumLength: 2048
                inputMethodHints: Qt.ImhUrlCharactersOnly
                placeholderText: qsTr("Paste an HTTPS link")
                Accessible.name: placeholderText
                onAccepted: if (webFrameAdd.enabled) webFrameAdd.clicked()
            }
            Label {
                Layout.fillWidth: true; wrapMode: Text.Wrap
                color: media.chrome.secondaryText
                text: webMediaKind.currentIndex === 0
                    ? qsTr("The image host is contacted only when you load the frame.")
                    : (runtime.youTubeInlineSupported
                        ? qsTr("Placing the frame fetches a preview. The player loads only when you tap Play.")
                        : qsTr("Placing the frame fetches a preview. This build opens the player in your browser."))
            }
            Button {
                id: webFrameAdd
                objectName: "placeWebFrame"
                Layout.fillWidth: true; highlighted: true
                text: qsTr("Place frame")
                enabled: webMediaUrl.text.trim().length > 0
                onClicked: {
                    const url = webMediaUrl.text.trim()
                    const area = media.placement.area
                    media.acceptPlacement(point=>{
                        const ok = webMediaKind.currentIndex === 0
                            ? runtime.addWebImageFrame(url, area, point)
                            : runtime.addYouTubeFrame(url, area, point)
                        if (ok) media.chrome.hidePanel()
                    })
                }
            }
            Item { Layout.fillHeight: true }
        }
    }
}
