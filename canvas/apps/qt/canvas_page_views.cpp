#include "canvas_item.h"

// Render a placement that shows another place in the notebook.

QVariantMap CanvasItem::requestViewportPreview(const QString &context,const QString &id,const QVariantMap &target) {
    if(!m_open||context!=extensionContextKey()||id.isEmpty()||id.size()>20)return {{"status","missing"}};
    const auto active=m_pages.value("active").toString();
    const QString key=context+"/"+id+"/"+QString::number(m_viewportRevision)+"/"+
        QString::number(m_paperAppearanceRevision)+"/"+QString::fromUtf8(payload(target));
    if(const auto *cached=m_viewportPreviews.object(key)){
        auto result=*cached;result["key"]=key;
        publishPlacementRaster(id,result.value("frame").value<QImage>());return result;
    }
    if(m_viewportPending.contains(key))return {{"key",key},{"status","loading"}};
    if(m_viewportPending.size()>=4)return {{"key",key},{"status","busy"}};
    auto root=pageOutput(active);
    if(!root)return {{"status","missing"}};
    m_viewportPending.insert(key);
    const auto appearance=m_paperAppearanceRevision,revision=m_viewportRevision;
    const auto surface=devicePaperColor();
    m_pageWorkers.start([this,root,active,id,context,key,target,appearance,revision,surface]{
        if(m_pageStopping.load(std::memory_order_relaxed))return;
        ViewportComposition state;
        state.path.insert(active+"/"+id);
        QImage image;
        try{image=renderViewportCamera(root.get(),QJsonObject::fromVariantMap(target),surface,640,0,state);}
        catch(...){qWarning("Viewport preview render failed");}
        const auto remaining=state.remaining,cycles=state.cycles,limited=state.limited;
        QMetaObject::invokeMethod(this,[this,image,id,key,context,appearance,revision,cycles,limited,remaining]{
            m_viewportPending.remove(key);
            if(context!=extensionContextKey()||revision!=m_viewportRevision||appearance!=m_paperAppearanceRevision){
                emit viewportPreviewReady(key,{},"stale");return;
            }
            const QString status=image.isNull()?"missing":"ready";
            m_viewportPreviews.insert(key,new QVariantMap{{"frame",image},{"status",status},{"cycles",cycles},{"limited",limited},{"renders",12-remaining}},
                std::max(64,int(image.sizeInBytes())));
            publishPlacementRaster(id,image);
            emit viewportPreviewReady(key,image,status);
        },Qt::QueuedConnection);
    },-1);
    return {{"key",key},{"status","loading"}};
}


QImage CanvasItem::renderViewportCamera(CanvasPageOutput *root,const QJsonObject &camera,QColor surface,
                                       int longest,int depth,ViewportComposition &state) {
    const auto page=camera.value("page_id").toString();
    if(page.isEmpty()||state.remaining<=0)return {};
    --state.remaining;
    const auto center=camera.value("center").toArray(),extent=camera.value("size").toArray();
    const auto rotation=camera.value("rotation").toDouble();
    if(center.size()!=2||extent.size()!=2||!std::isfinite(rotation))return {};
    const double w=extent.at(0).toDouble(),h=extent.at(1).toDouble();
    const QRectF region(center.at(0).toDouble()-w/2.,center.at(1).toDouble()-h/2.,w,h);
    if(!region.isValid()||!std::isfinite(region.right())||!std::isfinite(region.bottom()))return {};
    PageOutput snapshot(canvas_page_output_related(root,page.toUtf8().constData()),canvas_page_output_free);
    if(!snapshot)return {};
    return renderViewportScene(root,snapshot.get(),page,surface,longest,region,true,nullptr,rotation,depth,state);
}

QImage CanvasItem::renderViewportScene(CanvasPageOutput *root,CanvasPageOutput *snapshot,const QString &page,
                                      QColor surface,int longest,const QRectF &region,bool paper,
                                      QSizeF *physicalSize,double rotation,int depth,ViewportComposition &state) {
    // Depth -1 is the outer page (or region) export. A path-local ancestry set
    // permits siblings to share a camera without mistaking them for loops.
    auto result=renderPage(snapshot,surface,longest,region,paper,physicalSize,rotation,
        [&](QPainter &p,const QString &frame,const QJsonObject &record) {
            const QRectF box(0,0,record.value("width").toDouble(),record.value("height").toDouble());
            if(!box.isValid())return;
            const auto notice=[&](const QString &message){
                const auto ink=surface.lightness()<128?QColor("#cdd6f4"):QColor("#4c4f69");
                p.fillRect(box,surface);p.setPen(ink);
                p.drawRect(box.adjusted(.5,.5,-.5,-.5));
                if(box.width()<45||box.height()<20)return;
                p.setClipRect(box,Qt::IntersectClip);
                auto f=p.font();f.setPixelSize(std::clamp(int(box.width()/11),10,30));p.setFont(f);
                p.drawText(box.adjusted(4,3,-4,-3),Qt::AlignCenter|Qt::TextWordWrap,message);
            };
            if(state.stopping&&state.stopping->load()){state.incomplete=true;return;}
            // Top-level siblings are independent. Bound recursive fan-out within each tree.
            if(depth<0)state.remaining=12;
            const auto child=page+"/"+frame;
            if(state.path.contains(child)){++state.cycles;notice(tr("Recursive view"));return;}
            if(depth>=4||state.remaining<=0){++state.limited;state.incomplete=true;notice(tr("Preview limit"));return;}
            const auto pixels=p.deviceTransform().mapRect(box);
            if(pixels.width()<18||pixels.height()<14){p.fillRect(box,surface);return;}
            const int childLongest=depth<0?std::clamp(qRound(std::min(640.,std::max(pixels.width(),pixels.height()))),18,640):384;
            const auto target=record.value("target").toObject();
            const auto key=QByteArray::number(childLongest)+'/'+QJsonDocument(target).toJson(QJsonDocument::Compact);
            QImage image;
            if(depth<0){if(auto cached=state.cameras.object(key))image=*cached;}
            if(image.isNull()){
                const int cycles=state.cycles,limited=state.limited;
                state.path.insert(child);
                image=renderViewportCamera(root,target,surface,childLongest,depth+1,state);
                state.path.remove(child);
                // A recursion notice depends on ancestry. Never reuse that image for a sibling.
                if(depth<0&&!image.isNull()&&!state.incomplete&&cycles==state.cycles&&limited==state.limited)
                    state.cameras.insert(key,new QImage(image),int(image.sizeInBytes()));
            }
            if(image.isNull()){state.incomplete=true;notice(tr("Source unavailable"));return;}
            auto fit=QSizeF(image.size());
            fit.scale(box.size(),Qt::KeepAspectRatio);
            const QRectF rect(box.center()-QPointF(fit.width()/2.,fit.height()/2.),fit);
            p.fillRect(box,surface);p.drawImage(rect,image);
        },depth>=0);
    return depth<0&&state.incomplete?QImage{}:result;
}
