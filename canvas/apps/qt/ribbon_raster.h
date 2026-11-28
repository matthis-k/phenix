#pragma once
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
#include <vector>

namespace canvas_ribbon {
// Render one varying-opacity ribbon as a single coverage field. Shared
// triangle edges must not be composited twice; overlapping parts of the
// same ribbon use maximum sample opacity. Separate objects still use
// ordinary source-over. Tiles bound the working raster allocation.
struct Vertex { QPointF p; double alpha; };
struct Triangle { std::array<Vertex,3> v; QRect bounds; double area; };
inline double cross(QPointF a,QPointF b) { return a.x()*b.y()-a.y()*b.x(); }
inline void paint(QPainter &p,const QJsonArray &sections,const QColor &rgb,bool tightTiles=true,const QRegion *dirty=nullptr) {
    if (sections.size()<10 || sections.size()%5) return;
    const auto device=p.deviceTransform();
    const QRect extent(0,0,p.device()->width(),p.device()->height());
    if (extent.isEmpty()||(dirty&&dirty->isEmpty())) return;
    // Dirty regions are supplied in physical device pixels, just like the
    // retained raster. Never evaluate coverage outside their bounding box.
    const QRect work=dirty?extent.intersected(dirty->boundingRect()):extent;
    if(work.isEmpty())return;
    std::vector<Triangle> triangles;
    constexpr int tileSize=128;
    std::map<std::pair<int,int>,std::vector<size_t>> tiles;
    auto vertex=[&](qsizetype i,int side) {
        return Vertex{device.map(QPointF(sections.at(i+side*2).toDouble(),sections.at(i+side*2+1).toDouble())),
            std::clamp(sections.at(i+4).toDouble(),0.0,1.0)};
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
        triangles.push_back({{a,b,c},bounds,area});
        for (int y=bounds.top()/tileSize;y<=bounds.bottom()/tileSize;++y)
            for (int x=bounds.left()/tileSize;x<=bounds.right()/tileSize;++x)
                if(!dirty||dirty->intersects(QRect(x*tileSize,y*tileSize,tileSize,tileSize)))
                    tiles[{x,y}].push_back(index);
    };
    auto a=vertex(0,0),b=vertex(0,1);
    for (qsizetype i=5;i+4<sections.size();i+=5) {
        const auto c=vertex(i,0),d=vertex(i,1);
        add(a,b,c); add(b,c,d);
        a=c;b=d;
    }
    p.save();
    p.resetTransform();
    bool invertible=false;
    const auto inverse=p.deviceTransform().inverted(&invertible);
    if (!invertible) { p.restore(); return; }
    p.setWorldTransform(inverse);
    p.setRenderHint(QPainter::SmoothPixmapTransform,false);
    constexpr int samples=4;
    constexpr std::array<double,2> offsets={0.25,0.75};
    for (const auto &[tile,indices]:tiles) {
        const QRect tileBox=QRect(tile.first*tileSize,tile.second*tileSize,tileSize,tileSize).intersected(extent);
        QRect box=tileBox.intersected(work);
        if(tightTiles){
            QRect covered;
            for(const auto index:indices) covered=covered.united(tileBox.intersected(triangles[index].bounds));
            box=covered.intersected(work);
        }
        if(box.isEmpty())continue;
        const int w=box.width(),h=box.height();
        std::vector<unsigned char> coverage(size_t(w)*h*samples,0);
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
        if (image.isNull()) continue;
        for (int y=0;y<h;++y) {
            auto *line=reinterpret_cast<QRgb *>(image.scanLine(y));
            for (int x=0;x<w;++x) {
                const size_t k=(size_t(y)*w+x)*samples;
                const int alpha=(coverage[k]+coverage[k+1]+coverage[k+2]+coverage[k+3]+2)/samples;
                line[x]=qPremultiply(qRgba(rgb.red(),rgb.green(),rgb.blue(),alpha));
            }
        }
        p.drawImage(box.topLeft(),image);
    }
    p.restore();
}
}
