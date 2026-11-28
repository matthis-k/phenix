#pragma once
#include "ordered_workers.h"
#include <QPainter>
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
#include <memory>
#include <vector>

namespace canvas_ribbon {
// Render one varying-opacity ribbon as a single coverage field. Shared
// triangle edges must not be composited twice; overlapping parts of the
// same ribbon use maximum sample opacity. Separate objects still use
// ordinary source-over. Tiles bound the working raster allocation.
struct Vertex { QPointF p; double alpha; };
struct Triangle { std::array<Vertex,3> v; QRect bounds; double area; };
inline double cross(QPointF a,QPointF b) { return a.x()*b.y()-a.y()*b.x(); }
struct Section{QPointF left,right;double alpha;};
struct Chunk{size_t first,last;QRectF bounds;double minimumAlpha,maximumAlpha;};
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
    std::vector<Section> sections;
    std::vector<Chunk> chunks;
    std::shared_ptr<RasterCache> raster;
    bool uniformAlpha() const {
        if(sections.empty())return true;
        const double a=sections.front().alpha;
        return std::all_of(chunks.begin(),chunks.end(),[a](const Chunk &c){return c.minimumAlpha==a&&c.maximumAlpha==a;});
    }
};
template<class Read> inline Geometry prepareSequence(size_t length,Read read,const Geometry *prior=nullptr,size_t keep=0,bool retainRaster=false){
    Geometry out;
    if(length<10||length%5)return out;
    const size_t count=length/5;
    if(!prior||keep>prior->sections.size()||keep>count)keep=0;
    out.sections.reserve(count);
    if(keep)out.sections.insert(out.sections.end(),prior->sections.begin(),prior->sections.begin()+keep);
    for(size_t i=keep*5;i<length;i+=5){
        out.sections.push_back({{read(i),read(i+1)},
            {read(i+2),read(i+3)},std::clamp(read(i+4),0.,1.)});
    }
    constexpr size_t segments=32;
    size_t first=0;
    if(keep){
        for(const auto &chunk:prior->chunks){
            // A chunk includes the next segment's first section. Reuse
            // complete blocks only; a formerly short final block can grow.
            if(chunk.last>=keep||chunk.last-chunk.first!=segments)break;
            out.chunks.push_back(chunk);first=chunk.last;
        }
    }
    for(;first+1<out.sections.size();first+=segments){
        const size_t last=std::min(first+segments,out.sections.size()-1);
        const auto p=out.sections[first].left;
        double l=p.x(),r=l,t=p.y(),b=t;
        double low=out.sections[first].alpha,high=low;
        for(size_t i=first;i<=last;++i){
            const auto &section=out.sections[i];
            low=std::min(low,section.alpha);high=std::max(high,section.alpha);
            for(const auto &v:{section.left,section.right}){
                l=std::min(l,v.x());r=std::max(r,v.x());t=std::min(t,v.y());b=std::max(b,v.y());
            }
        }
        out.chunks.push_back({first,last,QRectF(QPointF(l,t),QPointF(r,b)),low,high});
    }
    if(retainRaster){
        out.raster=std::make_shared<RasterCache>();
        if(keep&&prior->raster&&prior->raster->valid){
            *out.raster=*prior->raster;
            // Unchanged segments end at keep-1. Repaint all tiles touched
            // by old OR new mutable tail; folded strokes are safe because
            // affected tiles are recomputed from every intersecting segment.
            if(keep!=prior->sections.size()||keep!=out.sections.size()){
                bool finite=true,any=false;
                double l=0,r=0,t=0,b=0;
                const auto scan=[&](const std::vector<Section> &sections){
                    for(size_t i=keep-1;i<sections.size();++i){
                        for(const auto &p:{sections[i].left,sections[i].right}){
                            const auto q=out.raster->transform.map(p);
                            if(!std::isfinite(q.x())||!std::isfinite(q.y())){finite=false;continue;}
                            if(!any){l=r=q.x();t=b=q.y();any=true;}
                            else{l=std::min(l,q.x());r=std::max(r,q.x());t=std::min(t,q.y());b=std::max(b,q.y());}
                        }
                    }
                };
                if(out.raster->transform.isAffine()){
                    scan(prior->sections);scan(out.sections);
                    if(finite&&any)out.raster->invalidate(QRectF(QPointF(l,t),QPointF(r,b)).adjusted(-2,-2,2,2));
                    else out.raster->clear();
                }else out.raster->clear();
            }
        }
    }
    return out;
}
inline Geometry prepare(const QJsonArray &wire,const Geometry *prior=nullptr,size_t keep=0){
    return prepareSequence(size_t(wire.size()),[&](size_t i){return wire.at(qsizetype(i)).toDouble();},prior,keep);
}
inline void paint(QPainter &p,const Geometry &geometry,const QColor &rgb,bool tightTiles=true,const QRegion *dirty=nullptr,bool cullChunks=true,bool parallel=true) {
    if (geometry.sections.size()<2) return;
    const auto device=p.deviceTransform();
    const QRect extent(0,0,p.device()->width(),p.device()->height());
    if (extent.isEmpty()||(dirty&&dirty->isEmpty())) return;
    // Dirty regions are supplied in physical device pixels, just like the
    // retained raster. Never evaluate coverage outside their bounding box.
    const QRect work=dirty?extent.intersected(dirty->boundingRect()):extent;
    if(work.isEmpty())return;
    auto *cache=(!dirty&&tightTiles&&cullChunks&&device.isAffine())?geometry.raster.get():nullptr;
    if(cache)cache->begin(device,extent,rgb);
    std::vector<Triangle> triangles;
    constexpr int tileSize=128;
    std::map<std::pair<int,int>,std::vector<size_t>> tiles;
    auto vertex=[&](size_t i,int side) {
        const auto &s=geometry.sections[i];
        return Vertex{device.map(side?s.right:s.left),s.alpha};
    };
    auto add=[&](Vertex a,Vertex b,Vertex c) {
        const double area=cross(b.p-a.p,c.p-a.p);
        if (!std::isfinite(area)||std::abs(area)<1e-9) return;
        const double l=std::max(0.0,std::floor(std::min({a.p.x(),b.p.x(),c.p.x()})));
        const double t=std::max(0.0,std::floor(std::min({a.p.y(),b.p.y(),c.p.y()})));
        const double r=std::min(double(extent.width()),std::ceil(std::max({a.p.x(),b.p.x(),c.p.x()})));
        const double d=std::min(double(extent.height()),std::ceil(std::max({a.p.y(),b.p.y(),c.p.y()})));
        if (!(l<r&&t<d)) return;
        const QRect bounds=QRect(int(l),int(t),int(r-l),int(d-t)).intersected(work);
        if(bounds.isEmpty()||(dirty&&!dirty->intersects(bounds)))return;
        const size_t index=triangles.size();
        bool needed=false;
        for(int y=bounds.top()/tileSize;y<=bounds.bottom()/tileSize;++y)
            for(int x=bounds.left()/tileSize;x<=bounds.right()/tileSize;++x){
                const auto key=std::make_pair(x,y);
                if(cache&&cache->tiles.count(key))continue;
                if(dirty&&!dirty->intersects(QRect(x*tileSize,y*tileSize,tileSize,tileSize)))continue;
                tiles[key].push_back(index);needed=true;
            }
        if(needed)triangles.push_back({{a,b,c},bounds,area});
    };
    auto emit=[&](size_t first,size_t last){
        auto a=vertex(first,0),b=vertex(first,1);
        for(size_t i=first+1;i<=last;++i){
            const auto c=vertex(i,0),d=vertex(i,1);
            add(a,b,c);add(b,c,d);a=c;b=d;
        }
    };
    if(cullChunks&&device.isAffine()){
        for(const auto &chunk:geometry.chunks){
            // Affine transforms preserve containment of all vertices.
            // A one-pixel expansion conservatively covers sample edges.
            const auto bounds=device.mapRect(chunk.bounds).adjusted(-1,-1,1,1);
            if(!bounds.intersects(QRectF(work)))continue;
            if(dirty&&!dirty->intersects(bounds.intersected(QRectF(work)).toAlignedRect()))continue;
            emit(chunk.first,chunk.last);
        }
    }else emit(0,geometry.sections.size()-1);
    p.save();
    p.resetTransform();
    bool invertible=false;
    const auto inverse=p.deviceTransform().inverted(&invertible);
    if (!invertible) { p.restore(); return; }
    p.setWorldTransform(inverse);
    p.setRenderHint(QPainter::SmoothPixmapTransform,false);
    constexpr int samples=4;
    constexpr std::array<double,2> offsets={0.25,0.75};
    struct Work{std::pair<int,int> key;QRect box;const std::vector<size_t> *indices;};
    std::vector<Work> workItems;
    // The cache contains complete, disjoint tiles from the same device
    // lattice. Cached pixels never need triangle binning or coverage work.
    if(cache){
        for(const auto &entry:cache->tiles){
            p.drawImage(entry.second.origin,entry.second.image);++cache->hits;
        }
    }
    for (const auto &[tile,indices]:tiles) {
        const QRect tileBox=QRect(tile.first*tileSize,tile.second*tileSize,tileSize,tileSize).intersected(extent);
        QRect box=tileBox.intersected(work);
        if(tightTiles){
            QRect covered;
            for(const auto index:indices) covered=covered.united(tileBox.intersected(triangles[index].bounds));
            box=covered.intersected(work);
        }
        if(!box.isEmpty())workItems.push_back({tile,box,&indices});
    }
    // Quantized coverage has only 256 possible output values. Build the
    // exact premultiplied palette once per ribbon, not once per pixel.
    std::array<QRgb,256> palette;
    for(int a=0;a<256;++a)palette[size_t(a)]=qPremultiply(qRgba(rgb.red(),rgb.green(),rgb.blue(),a));
    auto renderTile=[&](const Work &item)->QImage{
        const auto &box=item.box;
        const auto &indices=*item.indices;
        const int w=box.width(),h=box.height();
        // The largest tile is 128x128 with four samples (64 KiB).
        // Each worker reuses its own bounded scratch; independent calls
        // on different threads do not share mutable coverage.
        thread_local std::vector<unsigned char> coverage;
        coverage.assign(size_t(w)*h*samples,0);
        for (const auto index:indices) {
            const auto &tri=triangles[index];
            const auto &a=tri.v[0], &b=tri.v[1], &c=tri.v[2];
            const auto region=box.intersected(tri.bounds);
            for (int y=region.top();y<=region.bottom();++y) {
                for (int x=region.left();x<=region.right();++x) {
                    const size_t pixel=(size_t(y-box.top())*w+(x-box.left()))*samples;
                    int i=0;
                    for (double sy:offsets) for (double sx:offsets) {
                        const QPointF q(x+sx,y+sy);
                        const double wb=cross(q-a.p,c.p-a.p)/tri.area;
                        const double wc=cross(b.p-a.p,q-a.p)/tri.area;
                        const double wa=1-wb-wc;
                        if (wa>=-1e-8&&wb>=-1e-8&&wc>=-1e-8) {
                            const auto alpha=static_cast<unsigned char>(std::lround(255*std::clamp(wa*a.alpha+wb*b.alpha+wc*c.alpha,0.0,1.0)));
                            coverage[pixel+i]=std::max(coverage[pixel+i],alpha);
                        }
                        ++i;
                    }
                }
            }
        }
        QImage image(w,h,QImage::Format_ARGB32_Premultiplied);
        if (image.isNull()) return {};
        for (int y=0;y<h;++y) {
            auto *line=reinterpret_cast<QRgb *>(image.scanLine(y));
            for (int x=0;x<w;++x) {
                const size_t k=(size_t(y)*w+x)*samples;
                const int alpha=(coverage[k]+coverage[k+1]+coverage[k+2]+coverage[k+3]+2)/samples;
                line[x]=palette[size_t(alpha)];
            }
        }
        return image;
    };
    // Keep temporary image allocations bounded. Workers produce independent
    // tiles only; the caller alone composites with QPainter, in paint order.
    constexpr size_t batchSize=16;
    for(size_t first=0;first<workItems.size();first+=batchSize){
        const size_t count=std::min(batchSize,workItems.size()-first);
        size_t pixels=0;
        for(size_t i=0;i<count;++i){
            const auto &box=workItems[first+i].box;
            pixels+=size_t(box.width())*size_t(box.height());
        }
        if(parallel&&count>=4&&pixels>=32768){
            std::vector<QImage> results(count);
            canvas_work::rendererWorkers().run(count,[&](size_t i){results[i]=renderTile(workItems[first+i]);});
            for(size_t i=0;i<count;++i){
                const auto &item=workItems[first+i];
                p.drawImage(item.box.topLeft(),results[i]);
                if(cache)cache->put(item.key,item.box.topLeft(),results[i]);
            }
        }else{
            for(size_t i=0;i<count;++i){
                const auto &item=workItems[first+i];
                const auto image=renderTile(item);
                p.drawImage(item.box.topLeft(),image);
                if(cache)cache->put(item.key,item.box.topLeft(),image);
            }
        }
    }
    p.restore();
}
inline void paint(QPainter &p,const QJsonArray &sections,const QColor &rgb,bool tightTiles=true,const QRegion *dirty=nullptr){
    paint(p,prepare(sections),rgb,tightTiles,dirty);
}
}
