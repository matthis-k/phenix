#include "canvas_item.h"

// Render an immutable page snapshot without consulting the live editor.

QImage CanvasItem::renderPage(CanvasPageOutput *snapshot,QColor fallback,int longest,const QRectF &region,bool paper,
                             QSizeF *physicalSize,double rotation,
                             const std::function<void(QPainter&,const QString&,const QJsonObject&)> &composite,
                             bool camera) {
    using Packet=std::unique_ptr<CanvasGeometryPacket,decltype(&canvas_geometry_free)>;
    Packet packet(canvas_page_output_scene(snapshot),canvas_geometry_free);
    if(!packet)return {};
    const auto *meta=canvas_geometry_metadata(packet.get());
    if(!meta)return {};
    const auto scene=QJsonDocument::fromJson(QByteArray::fromRawData(meta,qsizetype(std::strlen(meta)))).object();
    if(!scene.contains("page")||!scene.value("groups").isArray())return {};
    const auto page=scene.value("page").toObject();
    const auto rgb=scene.value("paper_rgb").toArray();
    canvas_paper::Style style;
    style.color=rgb.size()==3?QColor(rgb[0].toInt(),rgb[1].toInt(),rgb[2].toInt()):fallback;
    const auto rule=scene.value("pattern_rgb").toArray();
    if(rule.size()==3)style.rule=QColor(rule[0].toInt(),rule[1].toInt(),rule[2].toInt());
    style.pattern=canvas_paper::Pattern(page.value("pattern").toInt());
    style.x=page.value("x").toDouble(32.);style.y=page.value("y").toDouble(32.);
    const auto w=page.value("width_mm").toDouble()*UnitsPerMillimetre;
    const auto h=page.value("height_mm").toDouble()*UnitsPerMillimetre;
    const QRectF sheet(0,0,w,h);
    if(physicalSize&&!sheet.isEmpty()&&region.isNull())
        *physicalSize=sheet.size()/UnitsPerMillimetre;
    std::vector<PreparedGroup> groups;
    std::vector<QString> groupIds;
    const auto placements=composite?object(canvas_page_output_cameras(snapshot)):QJsonObject{};
    QRectF artwork;
    QRectF sourceEnvelope;
    if(composite&&region.isValid()){
        QTransform cameraAxes;
        cameraAxes.translate(region.center().x(),region.center().y());
        cameraAxes.rotateRadians(-rotation);
        const auto side=std::max(region.width(),region.height());
        const auto pad=4.*side/longest;
        sourceEnvelope=cameraAxes.mapRect(QRectF(-region.width()/2.-pad,-region.height()/2.-pad,
            region.width()+2.*pad,region.height()+2.*pad));
    }
    for(const auto &wire:scene.value("groups").toArray()){
        if(sourceEnvelope.isValid()){
            const auto group=wire.toObject();
            const auto b=group.value("bounds").toArray();
            if(b.size()==4&&!group.contains("contacts")){
                const auto transform=canvas_detail::decodeTransform(group.value("transform").toArray());
                const auto bounds=transform.mapRect(QRectF(QPointF(b[0].toDouble(),b[1].toDouble()),
                    QPointF(b[2].toDouble(),b[3].toDouble())));
                if(bounds.isValid()&&!sourceEnvelope.intersects(bounds))continue;
            }
        }
        PreparedGroup group;
        if(!prepareTypedGroup(wire.toObject(),nullptr,canvas_geometry_data(packet.get()),canvas_geometry_count(packet.get()),group,false))return {};
        if(!group.contact&&group.primitives.empty())continue;
        const auto inkBounds=group.transform.mapRect(group.contact?group.committedContactBounds:group.bounds);
        const bool validBounds=(group.hasBounds||group.contact)&&inkBounds.isValid()&&
            std::isfinite(inkBounds.left()+inkBounds.top()+inkBounds.right()+inkBounds.bottom());
        if(validBounds)artwork=artwork.united(inkBounds);
        else if(sheet.isEmpty()&&region.isNull()&&(group.contact||
            std::any_of(group.primitives.cbegin(),group.primitives.cend(),[](const auto &primitive){
                return primitive.kind!=PreparedPrimitive::Kind::Dynamic||!primitive.dynamic.contains("label");
            }))){
            // Refuse rather than cropping an unbounded contributed
            // primitive to the arbitrary empty-page fallback.
            return {};
        }
        groupIds.push_back(key(wire.toObject().value("object")));
        groups.push_back(std::move(group));
    }
    // Infinite pages are framed by ink, not by whatever portion
    // happened to be visible when Share was opened.
    QRectF bounds=region;
    if(bounds.isEmpty())bounds=sheet.isEmpty()?
        (artwork.isEmpty()?QRectF(0,0,320,220):artwork.adjusted(-16,-16,16,16)):sheet;
    if(!sheet.isEmpty()&&!camera)bounds=bounds.intersected(sheet);
    if(bounds.isEmpty()||!std::isfinite(bounds.right())||!std::isfinite(bounds.bottom()))return {};
    const double scale=double(longest)/std::max(bounds.width(),bounds.height());
    if(!std::isfinite(scale)||scale<=0)return {};
    const QSize size(std::clamp(qRound(bounds.width()*scale),1,longest),
                     std::clamp(qRound(bounds.height()*scale),1,longest));
    QImage canvas(size,QImage::Format_ARGB32_Premultiplied);
    QImage ink(size,QImage::Format_ARGB32_Premultiplied);
    if(canvas.isNull()||ink.isNull())return {};
    canvas.fill(paper?style.color:QColor(Qt::transparent));
    ink.fill(Qt::transparent);
    QTransform view(scale,0,0,scale,-bounds.left()*scale,-bounds.top()*scale);
    if(camera){
        view.reset();
        view.translate(size.width()/2.,size.height()/2.);
        view.scale(scale,scale);
        view.rotateRadians(rotation);
        view.translate(-bounds.center().x(),-bounds.center().y());
    }
    if(paper){
        QPainter base(&canvas);
        canvas_paper::paint(&base,style,view,QRectF(QPointF(),QSizeF(size)));
    }
    QPainter p(&ink);
    p.setRenderHint(QPainter::Antialiasing);p.setRenderHint(QPainter::SmoothPixmapTransform);
    p.setWorldTransform(view);
    if(!sheet.isEmpty()&&camera)p.setClipRect(sheet);
    canvas_media::Cache media(24ll*1024*1024);
    const auto loadAsset=[&](qint64 id)->QByteArray{
        const auto len=canvas_page_output_asset_len(snapshot,uint64_t(id));
        if(!len||len>128*1024*1024)return {};
        QByteArray bytes(qsizetype(len),Qt::Uninitialized);
        if(!canvas_page_output_asset_copy(snapshot,uint64_t(id),reinterpret_cast<uint8_t*>(bytes.data()),len))return {};
        return bytes;
    };
    std::vector<CoverageColor> coverage;
    QString layer;
    for(size_t gi=0;gi<groups.size();++gi){
        const auto &g=groups[gi];
        if(composite&&g.hasBounds) {
            const auto inkBounds=g.transform.mapRect(g.contact?g.committedContactBounds:g.bounds);
            if(inkBounds.isValid()&&!view.mapRect(inkBounds).adjusted(-4,-4,4,4).intersects(QRectF(QPointF(),QSizeF(size))))continue;
        }
        if(layer!=g.layer){paintCoverage(&p,coverage,true);layer=g.layer;}
        const auto placement=placements.value(groupIds[gi]).toObject();
        if(composite&&!placement.isEmpty()) {
            paintCoverage(&p,coverage,true);
            p.save();p.setWorldTransform(g.transform,true);
            composite(p,groupIds[gi],placement);
            p.restore();
        }
        p.save();p.setWorldTransform(g.transform,true);
        if(g.contact&&!paintContactWith(&p,g,nullptr,nullptr)){p.restore();return {};}
        for(size_t i=0;i<g.primitives.size();++i){
            const auto &primitive=g.primitives[i];
            if(i<g.coverageCount&&collectCoverage(primitive,g.transform,coverage))continue;
            if(primitive.kind==PreparedPrimitive::Kind::Dynamic && primitive.dynamic.contains("label"))continue;
            paintPreparedWith(&p,primitive,nullptr,true,media,loadAsset,false);
        }
        p.restore();
    }
    paintCoverage(&p,coverage,true);
    p.end();
    QPainter result(&canvas);result.drawImage(0,0,ink);result.end();
    return canvas;
}
