#include "canvas_item.h"

// Capture and export of raw Qt input alongside the semantic recording.
bool CanvasItem::startDiagnostic() {
    if(!m_open)return fail("Open a notebook page before recording");
    if(m_diagnosticRecording)return fail("A diagnostic recording is already active");
    if(diagnosticAvailable())return fail("Save or discard the pending diagnostic first");
    if(m_drawing||m_navigating)return fail("Finish the current gesture before recording");
    if(!canvas_diagnostic_start(canvas_build::revision()))
        return fail(nativeGestureError("Cannot start diagnostic","native capture refused"));
    m_error.clear();emit errorChanged();
    m_diagnosticEvents=QJsonArray{};m_diagnosticRawTruncated=false;m_diagnosticDevices.clear();
    m_diagnosticClock.start();
    m_diagnosticMetadata=QJsonObject{{"platform",QGuiApplication::platformName()},{"renderer",rendererVersion()},
        {"backend",m_hybrid?"gpu":"cpu"},{"qt",QString::fromLatin1(qVersion())},{"width",width()},{"height",height()},
        {"dpr",window()?window()->devicePixelRatio():1.},{"tool",m_tool},{"finger_draw",m_fingerDraw},{"rotation_enabled",m_rotationEnabled},{"snap_view_rotation",m_snapViewRotation},{"bindings",m_profile},
        {"sheet",QJsonArray{m_sheet.width(),m_sheet.height()}},{"paper_fallback",devicePaperColor().name(QColor::HexRgb)}};
    m_diagnosticRecording=true;
    const auto generation=++m_diagnosticGeneration;
    // A queued notification is observed on the GUI thread. It is not
    // a GPU fence or a physical display timestamp.
    if(window())m_diagnosticFrameConnection=connect(window(),&QQuickWindow::frameSwapped,this,[this,generation]{
        if(m_diagnosticRecording&&generation==m_diagnosticGeneration)
            diagnosticEvent("frame_swapped_notified",{{"last_epoch",double(m_gesture.epoch())},
                {"last_stage_sequence",double(m_diagnosticLastStage)}});
    },Qt::QueuedConnection);
    m_diagnosticLastStage=-1;emit diagnosticChanged();return true;
}
bool CanvasItem::stopDiagnostic() {
    if(!m_diagnosticRecording)return false;
    if(m_drawing||m_navigating)return fail("Finish the gesture before stopping the diagnostic");
    bool semanticPartial=false;
    auto *raw=canvas_diagnostic_stop(&semanticPartial);
    m_diagnosticRecording=false;
    disconnect(m_diagnosticFrameConnection);
    if(raw){
        // Preserve the exact Rust JSON bytes: Qt's numeric conversion
        // must not round document IDs or floating-point snapshots.
        const auto native=QJsonDocument(QJsonObject{{"metadata",m_diagnosticMetadata},
            {"truncated",m_diagnosticRawTruncated},{"events",m_diagnosticEvents}}).toJson(QJsonDocument::Compact);
        m_diagnosticBytes=QByteArray("{\"bundle_schema\":1,\"semantic\":")+QByteArray(raw)+",\"native\":"+native+"}";
        canvas_free_string(raw);
        m_diagnosticPartial=semanticPartial||m_diagnosticRawTruncated;
        if(!m_error.isEmpty()){m_error.clear();emit errorChanged();}
    }
    m_diagnosticEvents=QJsonArray{};m_diagnosticDevices.clear();m_diagnosticMetadata=QJsonObject{};
    emit diagnosticChanged();
    if(!raw)return fail(nativeGestureError("Cannot finish diagnostic","native export failed"));
    return true;
}
bool CanvasItem::saveDiagnostic(const QUrl &url) {
    if(!diagnosticAvailable()||url.isEmpty())return false;
    // Atomic local writes. Android document-provider URIs use the
    // existing Qt content-file adapter, not QSaveFile rename.
    if(url.isLocalFile()){
        QSaveFile file(url.toLocalFile());
        if(!file.open(QIODevice::WriteOnly)||file.write(m_diagnosticBytes)!=m_diagnosticBytes.size()||!file.commit())
            return fail("Cannot save diagnostic");
    }else if(url.scheme()=="content"){
        QFile file(url.toString());
        if(!file.open(QIODevice::WriteOnly|QIODevice::Truncate)||file.write(m_diagnosticBytes)!=m_diagnosticBytes.size()||!file.flush())
            return fail("Cannot save diagnostic to document provider");
        file.close();
        if(file.error()!=QFileDevice::NoError)return fail("Cannot close diagnostic file");
    }else return fail("Choose a local diagnostic destination");
    m_diagnosticBytes.clear();m_diagnosticPartial=false;m_error.clear();emit errorChanged();emit diagnosticChanged();return true;
}
void CanvasItem::discardDiagnostic() {
    if(m_diagnosticRecording||!diagnosticAvailable())return;
    m_diagnosticBytes.clear();m_diagnosticPartial=false;
    // A previous refusal (for example starting while a capture was
    // pending) is no longer actionable once discard succeeds.
    if(!m_error.isEmpty()){m_error.clear();emit errorChanged();}
    emit diagnosticChanged();
}

int CanvasItem::diagnosticDevice(const QPointingDevice *device) {
    if(!device)return -1;
    const auto id=device->systemId();
    auto it=m_diagnosticDevices.find(id);
    if(it!=m_diagnosticDevices.end())return it.value();
    if(m_diagnosticDevices.size()>=64){m_diagnosticRawTruncated=true;return -1;}
    const int scoped=m_diagnosticDevices.size();m_diagnosticDevices.insert(id,scoped);return scoped;
}
// GUI-thread only, bounded in-memory trace. No file I/O or JSON
// serialization during pointer handling. Device IDs are trace-local.
void CanvasItem::diagnosticEvent(const QString &kind,QJsonObject data) {
    if(m_diagnosticRawTruncated)return;
    if(m_diagnosticEvents.size()>=40000){m_diagnosticRawTruncated=true;return;}
    data.insert("kind",kind);data.insert("sequence",double(m_diagnosticEvents.size()));
    data.insert("elapsed_us",double(m_diagnosticClock.nsecsElapsed()/1000));
    if(kind=="preview"||kind=="commit"||kind=="parameter_apply"||kind=="parameter_preview_result")
        m_diagnosticLastStage=m_diagnosticEvents.size();
    m_diagnosticEvents.append(data);
}
void CanvasItem::diagnosticMouse(const QMouseEvent *e) {
    diagnosticEvent("mouse",{{"phase",int(e->type())},{"source_ms",double(e->timestamp())},
        {"device",diagnosticDevice(e->pointingDevice())},{"x",e->position().x()},{"y",e->position().y()},
        {"buttons",int(e->buttons())},{"button",int(e->button())},{"modifiers",int(e->modifiers())},{"source",int(e->source())}});
}
void CanvasItem::diagnosticKey(const QKeyEvent *e) {
    // Record commands/modifiers, never arbitrary typed text.
    diagnosticEvent("key",{{"phase",int(e->type())},{"source_ms",double(e->timestamp())},
        {"key",e->key()},{"modifiers",int(e->modifiers())},{"repeat",e->isAutoRepeat()}});
}

// What a person could tell about the document and the current interaction.
QJsonObject CanvasItem::visibleState()const{
    QJsonArray objects;
    int painted=0;
    for(const auto &id:m_order){
        const auto name=key(id);
        const auto group=m_groups.value(name);
        const auto prepared=m_preparedGroups.constFind(name);
        const bool visible=prepared!=m_preparedGroups.cend()?!prepared->primitives.empty():!group.value(QStringLiteral("paths")).toArray().isEmpty();
        painted+=visible;
        QJsonObject object{{"id",name},{"painted",visible}};
        const auto bounds=group.value(QStringLiteral("bounds")).toArray();
        if(bounds.size()==4)object[QStringLiteral("bounds")]=bounds;
        objects.append(object);
    }
    const auto pages=m_pages.value(QStringLiteral("pages")).toList();
    const auto visiblePages=std::count_if(pages.cbegin(),pages.cend(),[](const auto &row){
        return !row.toMap().value(QStringLiteral("hidden")).toBool();
    });
    return {
        {"tool",m_tool},
        {"objects",QJsonObject{{"count",m_order.size()},{"painted",painted},{"list",objects}}},
        {"drawing",m_drawing},
        {"can_undo",canUndo()},
        {"can_redo",canRedo()},
        {"view",QJsonObject{{"scale",viewScale()},{"rotation",viewRotation()},{"offset",m_view.value(QStringLiteral("offset"))}}},
        {"page",QJsonObject{{"active",m_pages.value(QStringLiteral("active")).toString()},{"count",pages.size()},
            {"visible_count",int(visiblePages)}}},
        {"paper",QJsonObject{{"id",m_pagePattern.value("active").toString()},{"layers",displayPaper().layers().size()},{"pattern",pagePaperStyle().value("pattern").toInt()},
            {"color",effectivePaperColor().name()},
            {"authored",!documentPaint().value("catalog").toMap().value("paper").toMap().isEmpty()}}},
        {"interaction",QJsonArray::fromStringList(m_interaction.keys())},
        {"hover",!m_hover.value(QStringLiteral("groups")).toArray().isEmpty()},
        {"error",m_error},
    };
}
