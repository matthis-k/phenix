#pragma once
#include "ordered_workers.h"
#include "canvas_app.h"
#include <QPainter>
#include <QPainterPath>
#include <QImage>
#include <QJsonArray>
#include <QPointF>
#include <QRect>
#include <QRegion>
#include <QColor>
#include <algorithm>
#include <array>
#include <cmath>
#include <map>
#include <limits>
#include <memory>
#include <vector>

namespace canvas_ribbon {
// Render one varying-opacity ribbon as a single coverage field. Shared
// triangle edges must not be composited twice; overlapping parts of the
// same ribbon use maximum sample opacity. Separate objects still use
// ordinary source-over. Tiles bound the working raster allocation.
// A live ribbon owns a bounded cache of complete device-pixel tiles.
// QImage copies share immutable pixels. No renderer-global state or
// platform-specific graphics API is required.
struct RasterCache{
    struct Tile{QPoint origin;QImage image;};
    QTransform transform;
    QRect extent;
    QColor color;
    std::map<std::pair<int,int>,Tile> tiles;
    size_t bytes=0,hits=0;
    bool valid=false;
    static constexpr size_t budget=4u*1024u*1024u;
    void clear(){tiles.clear();bytes=0;valid=false;}
    void begin(const QTransform &t,const QRect &e,const QColor &c){
        if(!valid||transform!=t||extent!=e||color!=c){
            clear();transform=t;extent=e;color=c;valid=true;
        }
    }
    void invalidate(const QRectF &damage){
        if(!valid)return;
        for(auto it=tiles.begin();it!=tiles.end();){
            const auto &key=it->first;
            // Invalidate against the entire tile, not its old tight image:
            // new geometry may extend into previously transparent pixels.
            const QRectF tile(key.first*128,key.second*128,128,128);
            if(tile.intersects(damage)){
                bytes-=size_t(it->second.image.sizeInBytes());it=tiles.erase(it);
            }else ++it;
        }
    }
    void put(std::pair<int,int> key,QPoint origin,const QImage &image){
        const auto cost=size_t(image.sizeInBytes());
        if(!cost||cost>budget||tiles.count(key))return;
        while(bytes>budget-cost&&!tiles.empty()){
            bytes-=size_t(tiles.begin()->second.image.sizeInBytes());tiles.erase(tiles.begin());
        }
        tiles.emplace(key,Tile{origin,image});bytes+=cost;
    }
};
struct Geometry{
    std::shared_ptr<CanvasRibbonGeometry> retained;
    mutable std::shared_ptr<QPainterPath> nativeContour;
    std::shared_ptr<RasterCache> raster;
    const CanvasRibbonSection *sections(size_t &count)const{return canvas_ribbon_sections(retained.get(),&count);}
    size_t count()const{size_t n=0;sections(n);return n;}
    bool uniformAlpha()const{return canvas_ribbon_uniform(retained.get());}
    bool contourSafe()const{return canvas_ribbon_contour_safe(retained.get());}
};
inline Geometry prepareTail(const double *values,size_t length,const Geometry *prior=nullptr,size_t keep=0,bool retainRaster=false){
    Geometry out;
    if(length%5||keep>std::numeric_limits<size_t>::max()-length/5||keep>(prior?prior->count():0))return out;
    const size_t count=keep+length/5;
    out.retained=std::shared_ptr<CanvasRibbonGeometry>(canvas_ribbon_prepare(prior?prior->retained.get():nullptr,keep,values,length),canvas_ribbon_free);
    if(!out.retained)return out;
    if(prior&&length==0&&keep==prior->count())out.nativeContour=prior->nativeContour;
    if(retainRaster){
        out.raster=std::make_shared<RasterCache>();
        if(keep&&prior->raster&&prior->raster->valid){
            *out.raster=*prior->raster;
            if(keep!=prior->count()||keep!=count){
                CanvasDamageRect bounds{};
                if(out.raster->transform.isAffine()&&canvas_ribbon_changed_bounds(out.retained.get(),prior->retained.get(),keep,&bounds)){
                    // Transform the local conservative bound, not the geometry.
                    const QRectF local(QPointF(bounds.left,bounds.top),QPointF(bounds.right,bounds.bottom));
                    const auto damage=out.raster->transform.mapRect(local).adjusted(-2,-2,2,2);
                    if(std::isfinite(damage.left())&&std::isfinite(damage.top())&&std::isfinite(damage.right())&&std::isfinite(damage.bottom()))
                        out.raster->invalidate(damage);
                    else out.raster->clear();
                }else out.raster->clear();
            }
        }
    }
    return out;
}
template<class Read> inline Geometry prepareSequence(size_t length,Read read,const Geometry *prior=nullptr,size_t keep=0,bool retainRaster=false){
    if(length%5)return {};
    const size_t count=length/5;
    if(!prior||keep>prior->count()||keep>count)keep=0;
    std::vector<double> tail;
    tail.reserve((count-keep)*5);
    for(size_t i=keep*5;i<length;++i)tail.push_back(read(i));
    return prepareTail(tail.data(),tail.size(),prior,keep,retainRaster);
}
inline Geometry prepare(const QJsonArray &wire,const Geometry *prior=nullptr,size_t keep=0){
    return prepareSequence(size_t(wire.size()),[&](size_t i){return wire.at(qsizetype(i)).toDouble();},prior,keep);
}
// Qt's winding fill is retained for uniform-alpha contours, matching the
// previous renderer. Construct the native path only when first presented.
inline void paintUniform(QPainter &p,const Geometry &geometry,const QColor &rgb){
    size_t count=0;const auto *sections=geometry.sections(count);
    if(count<2)return;
    if(!geometry.nativeContour){
        auto path=std::make_shared<QPainterPath>();
        path->setFillRule(Qt::WindingFill);
        path->moveTo(sections[0].left_x,sections[0].left_y);
        for(size_t i=1;i<count;++i)path->lineTo(sections[i].left_x,sections[i].left_y);
        for(size_t i=count;i>0;--i)path->lineTo(sections[i-1].right_x,sections[i-1].right_y);
        path->closeSubpath();geometry.nativeContour=std::move(path);
    }
    QColor color=rgb;color.setAlphaF(sections[0].alpha);
    p.fillPath(*geometry.nativeContour,QBrush(color));
}
inline void paint(QPainter &p,const Geometry &geometry,const QColor &rgb,bool tightTiles=true,const QRegion *dirty=nullptr,bool cullChunks=true,bool parallel=true) {
    if (geometry.count()<2) return;
    const auto device=p.deviceTransform();
    const QRect extent(0,0,p.device()->width(),p.device()->height());
    if (extent.isEmpty()||(dirty&&dirty->isEmpty())) return;
    // Dirty regions are supplied in physical device pixels, just like the
    // retained raster. Never evaluate coverage outside their bounding box.
    const QRect work=dirty?extent.intersected(dirty->boundingRect()):extent;
    if(work.isEmpty())return;
    auto *cache=(!dirty&&tightTiles&&cullChunks&&device.isAffine())?geometry.raster.get():nullptr;
    if(cache)cache->begin(device,extent,rgb);
    std::vector<CanvasCoverageTile> dirtyRects;
    if(dirty)for(const auto &r:*dirty)dirtyRects.push_back({r.x(),r.y(),r.width(),r.height()});
    std::vector<CanvasTileKey> cachedKeys;
    if(cache)for(const auto &entry:cache->tiles)cachedKeys.push_back({entry.first.first,entry.first.second});
    std::unique_ptr<CanvasCoveragePlan,decltype(&canvas_coverage_plan_free)> plan(nullptr,canvas_coverage_plan_free);
    if(device.isAffine()){
        plan.reset(canvas_ribbon_plan(geometry.retained.get(),{device.m11(),device.m12(),device.m21(),device.m22(),device.dx(),device.dy()},
            extent.width(),extent.height(),dirtyRects.data(),dirtyRects.size(),cachedKeys.data(),cachedKeys.size(),tightTiles,cullChunks));
    }else{
        // Non-affine mapping is a native backend detail. Keep it late.
        size_t count=0;const auto *sections=geometry.sections(count);
        std::vector<CanvasRibbonSection> mapped; mapped.reserve(count);
        for(size_t i=0;i<count;++i){
            const auto &s=sections[i];
            const auto l=device.map(QPointF(s.left_x,s.left_y)),r=device.map(QPointF(s.right_x,s.right_y));
            mapped.push_back({l.x(),l.y(),r.x(),r.y(),s.alpha});
        }
        plan.reset(canvas_ribbon_mapped_plan(mapped.data(),mapped.size(),extent.width(),extent.height(),dirtyRects.data(),dirtyRects.size(),tightTiles));
    }
    if(!plan)return;
    const auto view=canvas_coverage_plan_view(plan.get());
    p.save();
    p.resetTransform();
    bool invertible=false;
    const auto inverse=p.deviceTransform().inverted(&invertible);
    if (!invertible) { p.restore(); return; }
    p.setWorldTransform(inverse);
    p.setRenderHint(QPainter::SmoothPixmapTransform,false);
    // The shared plan describes disjoint tiles. Presentation and native
    // image ownership are the only concerns of this adapter.
    if(cache){
        for(const auto &entry:cache->tiles){
            p.drawImage(entry.second.origin,entry.second.image);++cache->hits;
        }
    }
    // Quantized coverage has only 256 possible output values. Build the
    // exact premultiplied palette once per ribbon, not once per pixel.
    std::array<QRgb,256> palette;
    for(int a=0;a<256;++a)palette[size_t(a)]=qPremultiply(qRgba(rgb.red(),rgb.green(),rgb.blue(),a));
    auto renderTile=[&](const CanvasTileWork &item)->QImage{
        const auto &box=item.tile;
        const int w=box.width,h=box.height;
        // Rust computes the exact coverage field in one borrowed-buffer
        // call per tile. Qt only packs pixels into its native image format.
        thread_local std::vector<uint8_t> alpha;
        alpha.resize(size_t(w)*size_t(h));
        if(!canvas_render_coverage(box,view.triangles,view.triangle_count,view.indices+item.index_start,item.index_count,alpha.data(),alpha.size()))return {};
        QImage image(w,h,QImage::Format_ARGB32_Premultiplied);
        if (image.isNull()) return {};
        for (int y=0;y<h;++y) {
            auto *line=reinterpret_cast<QRgb *>(image.scanLine(y));
            for (int x=0;x<w;++x) {
                line[x]=palette[alpha[size_t(y)*size_t(w)+size_t(x)]];
            }
        }
        return image;
    };
    // Keep temporary image allocations bounded. Workers produce independent
    // tiles only; the caller alone composites with QPainter, in paint order.
    constexpr size_t batchSize=16;
    for(size_t first=0;first<view.tile_count;first+=batchSize){
        const size_t count=std::min(batchSize,view.tile_count-first);
        size_t pixels=0;
        for(size_t i=0;i<count;++i){
            const auto &box=view.tiles[first+i].tile;
            pixels+=size_t(box.width)*size_t(box.height);
        }
        if(parallel&&count>=4&&pixels>=32768){
            std::vector<QImage> results(count);
            canvas_work::rendererWorkers().run(count,[&](size_t i){results[i]=renderTile(view.tiles[first+i]);});
            for(size_t i=0;i<count;++i){
                const auto &item=view.tiles[first+i];
                p.drawImage(QPoint(item.tile.x,item.tile.y),results[i]);
                if(cache)cache->put({item.key.x,item.key.y},QPoint(item.tile.x,item.tile.y),results[i]);
            }
        }else{
            for(size_t i=0;i<count;++i){
                const auto &item=view.tiles[first+i];
                const auto image=renderTile(item);
                p.drawImage(QPoint(item.tile.x,item.tile.y),image);
                if(cache)cache->put({item.key.x,item.key.y},QPoint(item.tile.x,item.tile.y),image);
            }
        }
    }
    p.restore();
}
inline void paint(QPainter &p,const QJsonArray &sections,const QColor &rgb,bool tightTiles=true,const QRegion *dirty=nullptr){
    paint(p,prepare(sections),rgb,tightTiles,dirty);
}
}
