#include "canvas_item.h"

// Synchronize retained scene geometry on the GUI thread.
void CanvasItem::reload(bool reset) {
    if (!m_open || m_tool.isEmpty()) return;
    emit extensionSceneChanged();
    if(width()>0.&&height()>0.)canvas_screen_extent(width(),height());
    using Packet=std::unique_ptr<CanvasGeometryPacket,decltype(&canvas_geometry_free)>;
    // Reference mode is reserved for the comparison fixtures. Normal
    // operation retains native geometry, not a second JSON vertex copy.
    const bool typed=m_numericScene;
    Packet packet(typed?canvas_scene_geometry(m_tool.toUtf8().constData(),reset,m_compactScene):nullptr,canvas_geometry_free);
    QJsonObject scene;
    if(typed){
        if(packet){
            const auto *meta=canvas_geometry_metadata(packet.get());
            if(meta)scene=QJsonDocument::fromJson(QByteArray::fromRawData(meta,qsizetype(std::strlen(meta)))).object();
        }
    }else scene=object(m_compactScene?canvas_scene_delta(m_tool.toUtf8().constData(),reset):canvas_scene_update(m_tool.toUtf8().constData(),reset));
    // Validate every group before mutating frontend state. A failed
    // delta must be recovered from the authoritative Rust snapshot.
    const auto groups=scene.value("groups").toArray();
    std::vector<PreparedGroup> incoming;
    incoming.reserve(size_t(groups.size()));
    bool valid=scene.value("groups").isArray();
    if(valid)for(const auto &value:groups){
        PreparedGroup prepared;
        if(typed){
            if(!prepareTypedGroup(value.toObject(),nullptr,canvas_geometry_data(packet.get()),canvas_geometry_count(packet.get()),prepared,false)){valid=false;break;}
        }else prepared=prepareGroup(value.toObject());
        incoming.push_back(std::move(prepared));
    }
    const bool appendPacket=scene.contains("order_append");
    const auto append=scene.value("order_append").toObject();
    const auto suffix=append.value("ids").toArray();
    const auto oldCount=m_order.size();
    const auto revision=scene.value("scene_revision").toString();
    QSet<QString> appendedIds;
    if(valid&&appendPacket){
        // Reject a mismatched suffix before
        // mutating groups, indices, caches or raster damage.
        valid=!reset&&!scene.contains("order")&&!scene.contains("live_ids")&&
            !revision.isEmpty()&&!m_sceneWireRevision.isEmpty()&&
            append.value("base_revision").toString()==m_sceneWireRevision&&
            append.value("order_prefix").toInteger(-1)==oldCount&&
            append.value("live_prefix").toInteger(-1)==m_liveIds.size()&&!suffix.isEmpty();
        auto high=m_liveIds.isEmpty()?qint64(0):m_liveIds.at(m_liveIds.size()-1).toInteger(-1);
        for(const auto &id:suffix){
            const auto next=id.toInteger(-1);
            if(next<=high||m_preparedGroups.contains(key(id))){valid=false;break;}
            high=next;appendedIds.insert(key(id));
        }
        QSet<QString> seen;
        for(const auto &value:groups){
            const auto id=value.toObject().value("object");
            if(id.isNull())continue;
            const auto k=key(id);
            if(!appendedIds.contains(k)||seen.contains(k)){valid=false;break;}
            seen.insert(k);
        }
    }
    if(!valid){
        if(!reset){reload(true);return;}
        fail("Scene update failed");return;
    }
    const auto nextOrder = appendPacket?QJsonArray{}:(scene.contains("order")?scene.value("order").toArray():m_order);
    // Saved raster views are only valid for the same committed scene.
    // Overlay/settings/viewport updates never invalidate them.
    bool sceneChanged=reset||appendPacket||nextOrder!=m_order;
    for(const auto &value:scene.value("groups").toArray()){
        if(!value.toObject().value("object").isNull()){sceneChanged=true;break;}
    }
    if(sceneChanged){m_viewCache.clear();++m_hybridSerial;}
    // Append-only scene deltas can extend the existing raster. Any
    // reordering, deletion or change to an existing object invalidates it.
    bool appendOnly = !reset && (appendPacket||nextOrder.size()>=oldCount);
    // On unchanged order there is no prefix scan. Existing-group
    // membership is already represented by the retained group map.
    if(appendOnly && !appendPacket && nextOrder!=m_order) {
        for(qsizetype i=0;i<m_order.size();++i) {
            if(m_order.at(i)!=nextOrder.at(i)){appendOnly=false;break;}
        }
    }
    if(appendOnly) for(const auto &value:scene.value("groups").toArray()) {
        const auto id=value.toObject().value("object");
        if(!id.isNull() && m_preparedGroups.contains(key(id))) {appendOnly=false;break;}
    }
    // Derive damage from the old and new retained scene. A relative
    // stacking change of surviving objects is deliberately conservative.
    // An append-only update still uses the cheaper append painter.
    // Coverage paths participate in a layer-wide union, but an
    // ordinary pen edit on a highlighted page does not change that
    // union. Only invalidate all tiles when coverage itself changes.
    bool coverageChange=false;
    if(sceneChanged){
        if(!appendPacket){
            const QSet<QString> nextIds=[&]{QSet<QString> result;for(const auto &id:nextOrder)result.insert(key(id));return result;}();
            for(const auto &id:m_order){
                const auto k=key(id);const auto old=m_preparedGroups.constFind(k);
                if(old!=m_preparedGroups.cend()&&old->coverageCount&&!nextIds.contains(k)){coverageChange=true;break;}
            }
        }
        for(qsizetype i=0;!coverageChange&&i<groups.size();++i){
            const auto id=groups.at(i).toObject().value("object");
            if(id.isNull())continue;
            const auto old=m_preparedGroups.constFind(key(id));
            coverageChange=incoming[size_t(i)].coverageCount||(old!=m_preparedGroups.cend()&&old->coverageCount);
        }
        // Even a plain appended mark belongs underneath the layer's
        // highlighter union, so the simple append painter is unsafe.
        if(m_uniformCoverage||coverageChange)appendOnly=false;
    }
    bool repair=!coverageChange&&!appendOnly&&!reset&&m_repairCommitted&&!m_cache.isNull()&&m_cachedCount==m_order.size();
    QRegion damage;
    QSet<QString> changedIds;
    // Classify once for both the active viewport and offscreen tiles.
    // Relative stacking changes conservatively invalidate all retained
    // pixels; insertion, deletion and replacement share local bounds.
    bool preserveTiles=!coverageChange&&sceneChanged&&!reset&&m_tileAnchorValid&&m_worldTiles.bytes()>0;
    std::vector<canvas_tiles::Damage> tileDamage;
    QSet<QString> newIds;
    if((repair||preserveTiles)&&appendPacket){
        // Known suffix: no surviving object moved or disappeared.
        changedIds=appendedIds;newIds=appendedIds;
    }else if(repair||preserveTiles){
        QSet<QString> oldIds;
        for(const auto &v:m_order)oldIds.insert(key(v));
        for(const auto &v:nextOrder)newIds.insert(key(v));
        QJsonArray oldCommon,newCommon;
        for(const auto &v:m_order)if(newIds.contains(key(v)))oldCommon.append(v);else changedIds.insert(key(v));
        for(const auto &v:nextOrder)if(oldIds.contains(key(v)))newCommon.append(v);else changedIds.insert(key(v));
        const bool orderStable=oldCommon==newCommon;
        repair=repair&&orderStable;preserveTiles=preserveTiles&&orderStable;
        for(const auto &value:scene.value("groups").toArray()){
            const auto id=value.toObject().value("object");
            if(!id.isNull())changedIds.insert(key(id));
        }
        for(const auto &id:changedIds){
            if(!oldIds.contains(id))continue;
            if(repair&&!addCommittedDamage(id,damage))repair=false;
            if(preserveTiles&&!addTileDamage(id,tileDamage))preserveTiles=false;
        }
    }
    if (!appendOnly&&!repair) {
        m_cache={}; m_cachedCount=0;
    }
    if (reset) {m_groups.clear();m_preparedGroups.clear();}
    const auto previousOrder=appendPacket?QJsonArray{}:m_order;
    m_sceneWireRevision=revision;
    if(appendPacket){
        for(const auto &id:suffix){m_order.append(id);m_liveIds.append(id);}
    }else m_order=nextOrder;
    if(scene.contains("layer_order"))m_layerOrder=scene.value("layer_order").toArray();
    const auto liveIds=!appendPacket&&scene.contains("live_ids")?scene.value("live_ids").toArray():m_liveIds;
    if(!appendPacket&&(reset||liveIds!=m_liveIds)){
        QSet<QString> live;
        for(const auto &id:liveIds)live.insert(key(id));
        for(auto it=m_preparedGroups.begin();it!=m_preparedGroups.end();){
            if(!live.contains(it.key())){m_groups.remove(it.key());it=m_preparedGroups.erase(it);}else ++it;
        }
        m_liveIds=liveIds;
    }
    m_overlay={};m_preparedOverlay.clear();
    for(qsizetype i=0;i<groups.size();++i){
        const auto group=groups.at(i).toObject();
        if(group.value("object").isNull()){
            if(!typed)m_overlay.append(group);
            m_preparedOverlay.push_back(std::move(incoming[size_t(i)]));
        }else{
            const auto id=key(group.value("object"));
            if(!typed)m_groups.insert(id,group);
            else m_groups.remove(id);
            auto &next=incoming[size_t(i)];
            next.generation=++m_hybridGroupGeneration;
            // Keep the last complete preview across a placement move or
            // resize while its replacement is computed. A full reset
            // (including notebook/page changes) never carries it over.
            if(const auto prior=m_preparedGroups.constFind(id);prior!=m_preparedGroups.cend()&&next.hasBounds&&next.bounds.isValid()){
                for(const auto &p:prior->primitives)if(p.kind==PreparedPrimitive::Kind::PlacementRaster){
                    auto resized=p;resized.placementRect=next.bounds.adjusted(1.5,1.5,-1.5,-1.5);
                    next.primitives.push_back(std::move(resized));break;
                }
            }
            m_preparedGroups.insert(id,std::move(next));
        }
    }
    if(sceneChanged){
        m_uniformCoverage=appendPacket?(m_uniformCoverage||coverageChange):coverageDocument();
        // The GUI thread owns index mutation. Qt's scene sync runs
        // while that thread is blocked, so the renderer sees one snapshot.
        updateSceneBounds(previousOrder,groups,reset,appendPacket?oldCount:-1);
    }
    if(repair||preserveTiles){
        for(const auto &id:changedIds){
            if(!newIds.contains(id))continue;
            if(repair&&!addCommittedDamage(id,damage))repair=false;
            if(preserveTiles&&!addTileDamage(id,tileDamage))preserveTiles=false;
        }
    }
    if(sceneChanged){
        if(preserveTiles)m_worldTileInvalidations+=m_worldTiles.invalidate(tileDamage);
        else{m_worldTiles.clear();m_tileAnchorValid=false;}
    }
    if(repair){
        const auto area=damage.boundingRect();
        if(qint64(area.width())*area.height()>qint64(m_cache.width())*m_cache.height()/2)repair=false;
        if(repair){
            repaintCommittedDamage(damage);
            m_cachedCount=m_order.size();
            ++m_committedRepairs;
        }else{m_cache={};m_cachedCount=0;}
    }
    const double oldScale=viewScale(),oldRotation=viewRotation();
    const auto nextView=scene.value("view").toObject();
    const bool viewChanged=nextView!=m_view;
    if(viewChanged){m_view=nextView;emit documentToItemChanged();}
    if(viewScale()!=oldScale){
        emit viewScaleChanged();
    }
    if(viewRotation()!=oldRotation)emit viewRotationChanged();
    const bool canUndo=scene.value("can_undo").toBool(),canRedo=scene.value("can_redo").toBool();
    if(m_canUndo!=canUndo||m_canRedo!=canRedo){
        m_canUndo=canUndo;m_canRedo=canRedo;emit historyAvailabilityChanged();
    }
    const auto interaction=scene.value("interaction").toObject().toVariantMap();
    if(interaction!=m_interaction){m_interaction=interaction;emit interactionChanged();}
    const auto requested = scene.value("requested_tool").toString();
    if (!requested.isEmpty() && isGesture(requested) && requested != m_tool) { m_tool = requested; emit toolChanged(); }
    m_hover = {};
    // An implicit full QQuickPaintedItem update can be narrowed by
    // subsequent cursor damage before Qt syncs. Commit a real rectangle
    // for scene/view changes; hover-only updates still stay local.
    if(sceneChanged||viewChanged)repaintDocumentPaint();
    else update();
}
