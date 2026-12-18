#include "canvas_item.h"
#include <QDesktopServices>
#include <QJSEngine>

using canvas_detail::payload;

namespace {
QVariantList ownedArray(char *raw) {
    if(!raw)return {};
    const auto rows=QJsonDocument::fromJson(QByteArray(raw)).array().toVariantList();
    canvas_free_string(raw);return rows;
}
bool supportedLink(const QUrl &url) {
    return url.isValid() && !url.host().isEmpty() && url.userInfo().isEmpty() &&
        (url.scheme()=="https" || url.scheme()=="http");
}
}

QVariantList CanvasItem::savedDestinations()const {return m_open?ownedArray(canvas_saved_destinations_json()):QVariantList{};}

bool CanvasItem::saveViewportDestination(const QString &label,const QRectF &area){
    if(!m_open||m_drawing||m_diagnosticRecording||!area.isValid())return false;
    if(!canvas_save_viewport_destination(label.trimmed().toUtf8().constData(),area.x(),area.y(),area.width(),area.height()))
        return fail(tr("Could not save this view."));
    emit savedDestinationsChanged();
    return true;
}

bool CanvasItem::saveExternalDestination(const QString &label,const QUrl &url) {
    if(!m_open||m_diagnosticRecording||!supportedLink(url))return fail(tr("Use an http or https address."));
    const QVariantMap target{{"url",url.toString(QUrl::FullyEncoded)}};
    if(!canvas_add_saved_destination(label.trimmed().toUtf8().constData(),"canvas.external",1,
                                     payload(target).constData()))return fail(tr("Could not save the link."));
    emit savedDestinationsChanged();
    return true;
}

bool CanvasItem::followSavedDestination(const QString &id,const QRectF &area) {
    if(!m_open||m_drawing||m_navigating||m_tablet||m_diagnosticRecording||m_pageExportBusy||m_fileImportBusy)return false;
    const auto invokeExtension=[this,&area](const QString &provider,int schema,const QVariantMap &target,bool checkOnly){
        if(!m_extensionDestinationHandler.isCallable())return false;
        auto *engine=qjsEngine(this);
        if(!engine)return false;
        const auto result=m_extensionDestinationHandler.call({QJSValue(provider),QJSValue(schema),
            engine->toScriptValue(target),engine->toScriptValue(area),QJSValue(checkOnly)});
        return result.isBool()&&result.toBool();
    };
    for(const auto &entry:savedDestinations()) {
        const auto row=entry.toMap();
        if(row.value("id").toString()!=id)continue;
        const int schema=row.value("schema").toInt();
        const auto provider=row.value("provider").toString();
        const bool builtin=provider=="canvas.external"||provider=="canvas.viewport"||provider=="canvas.page";
        if(builtin&&schema!=1)break;
        const auto target=row.value("payload").toMap();
        if(provider=="canvas.external") {
            const QUrl url(target.value("url").toString(),QUrl::StrictMode);
            return supportedLink(url)&&QDesktopServices::openUrl(url);
        }
        if(!builtin&&!invokeExtension(provider,schema,target,true))break;
        const auto host=target.value("page_id").toString();
        if(host.isEmpty()||!selectNotebookPage(host))return fail(tr("The saved notebook page is unavailable."));
        if(provider=="canvas.page")return true;
        if(provider=="canvas.viewport") {
            if(!canvas_restore_viewport_destination(id.toLongLong(),area.x(),area.y(),area.width(),area.height()))
                return fail(tr("Could not restore the saved view."));
            reload();
            savePageView();
            return true;
        }
        return invokeExtension(provider,schema,target,false);
    }
    return fail(tr("This saved destination type is not available here."));
}

bool CanvasItem::renameSavedDestination(const QString &id,const QString &label){
    if(!m_open||m_diagnosticRecording||!canvas_rename_saved_destination(id.toLongLong(),label.trimmed().toUtf8().constData()))
        return fail(tr("Could not rename the saved view."));
    emit savedDestinationsChanged();
    return true;
}

bool CanvasItem::removeSavedDestination(const QString &id){
    if(!m_open||m_diagnosticRecording||!canvas_remove_saved_destination(id.toLongLong()))
        return fail(tr("Could not remove the saved view."));
    emit savedDestinationsChanged();
    return true;
}


QVariantList CanvasItem::indexPlacements(const QStringList &types)const {
    if(!m_open||types.isEmpty())return {};
    const auto request=QJsonDocument(QJsonArray::fromStringList(types)).toJson(QJsonDocument::Compact);
    auto rows=ownedArray(canvas_index_placements(request.constData()));
    for(auto &entry:rows){
        auto row=entry.toMap();row["context"]=extensionContextKey();entry=row;
    }
    return rows;
}

QVariantMap CanvasItem::managePlacement(const QString &context,const QString &id,const QString &op,const QString &name) {
    if(extensionEditingBusy()||context!=extensionContextKey())return {{"ok",false},{"error",tr("The page changed. Select the frame again.")}};
    auto *raw=canvas_manage_placement(id.toUtf8().constData(),op.toUtf8().constData(),name.toUtf8().constData());
    if(!raw)return {{"ok",false},{"error",tr("Could not edit this frame.")}};
    const auto row=QJsonDocument::fromJson(raw).object().toVariantMap();
    canvas_free_string(raw);
    if(row.value("ok").toBool()){changed();emit toolMenuContextChanged();}
    return row;
}

bool CanvasItem::revealPlacement(const QString &context,const QString &id,const QRectF &area) {
    if(extensionEditingBusy()||context!=extensionContextKey()||!area.isValid())return false;
    if(!canvas_reveal_placement(id.toUtf8().constData(),area.x(),area.y(),area.width(),area.height()))
        return fail(tr("Could not show this frame."));
    extensionViewChanged();return true;
}

bool CanvasItem::duplicateSavedDestination(const QString &id,const QString &label) {
    if(extensionEditingBusy())return false;
    for(const auto &item:savedDestinations()){
        const auto row=item.toMap();
        if(row.value("id").toString()!=id)continue;
        if(!canvas_add_saved_destination(label.trimmed().toUtf8().constData(),row.value("provider").toString().toUtf8().constData(),
            row.value("schema").toUInt(),payload(row.value("payload").toMap()).constData()))return fail(tr("Could not duplicate the saved view."));
        emit savedDestinationsChanged();return true;
    }
    return false;
}

QVariantMap CanvasItem::captureViewport(const QRectF &area) {
    if(extensionEditingBusy()||!area.isValid())return {};
    return object(canvas_capture_viewport(area.x(),area.y(),area.width(),area.height())).toVariantMap();
}

bool CanvasItem::openViewport(const QVariantMap &target,const QRectF &area) {
    if(extensionEditingBusy()||m_tablet||m_pageExportBusy||m_fileImportBusy||!area.isValid())return false;
    auto *prepared=canvas_fit_viewport_target(payload(target).constData(),area.x(),area.y(),area.width(),area.height());
    if(!prepared)return fail(tr("Could not open the source view."));
    const QByteArray view(prepared);
    canvas_free_string(prepared);
    const auto host=target.value("page_id").toString();
    if(host.isEmpty()||!selectNotebookPage(host))return fail(tr("The source page is unavailable."));
    if(!canvas_view(view.constData()))return fail(tr("Could not open the source view."));
    extensionViewChanged();return true;
}

// Install read-only extension pixels into their committed placement, not a
// full-body UI overlay. Subsequent ink stays in ordinary authored paint order.
void CanvasItem::publishPlacementRaster(const QString &id,const QImage &image) {
    auto entry=m_preparedGroups.find(id);
    if(entry==m_preparedGroups.end()||!entry->hasBounds||!entry->bounds.isValid())return;
    auto &prims=entry->primitives;
    auto preview=std::find_if(prims.begin(),prims.end(),[](const auto &p){return p.kind==PreparedPrimitive::Kind::PlacementRaster;});
    if(preview==prims.end()){
        if(image.isNull())return;
        prims.emplace_back();
        preview=std::prev(prims.end());
        preview->kind=PreparedPrimitive::Kind::PlacementRaster;
        preview->placementRect=entry->bounds.adjusted(1.5,1.5,-1.5,-1.5);
    }
    if(preview->placementRaster.cacheKey()==image.cacheKey())return;
    preview->placementRaster=image;
    entry->generation=++m_hybridGroupGeneration;
    ++m_hybridSerial;
    m_cache={};m_cachedCount=0;m_viewCache.clear();
    std::vector<canvas_tiles::Damage> damage;
    if(addTileDamage(id,damage))m_worldTileInvalidations+=m_worldTiles.invalidate(damage);
    else{m_worldTiles.clear();m_tileAnchorValid=false;}
    repaintDocumentPaint();
}
