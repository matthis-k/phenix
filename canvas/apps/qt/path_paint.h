#pragma once

// Native realization of portable path paint. The color field is bounded,
// generated once per retained primitive, and clipped by the exact vector
// path at paint time; camera changes do not recompute the interpolation.
#include <QBrush>
#include <QColor>
#include <QGradient>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QPainter>
#include <QPainterPath>
#include <QPolygon>
#include <QRegion>
#include <algorithm>
#include <array>
#include <cmath>
#include <functional>
#include <limits>
#include <queue>
#include <vector>

namespace canvas_path_paint {

using Premul = std::array<double,4>;
inline QPointF point(const QJsonValue &v){
    const auto o=v.toObject();
    return {o.value("x").toDouble(),o.value("y").toDouble()};
}
inline QColor color(const QJsonValue &v){
    const auto a=v.toArray();
    return a.size()==4?QColor(a[0].toInt(),a[1].toInt(),a[2].toInt(),a[3].toInt()):QColor(Qt::transparent);
}
inline Premul premul(QColor c){
    const double a=c.alphaF();
    return {c.red()*a,c.green()*a,c.blue()*a,double(c.alpha())};
}
inline QRgb pixel(const Premul &v,double weight=1.){
    const auto byte=[&](size_t i){return qBound(0,qRound(v[i]/weight),255);};
    return qRgba(byte(0),byte(1),byte(2),byte(3));
}

struct Stop { double at; QColor color; };
inline std::vector<Stop> stops(const QJsonObject &o){
    std::vector<Stop> out;
    for(const auto &v:o.value("stops").toArray()){
        const auto stop=v.toObject();
        out.push_back({stop.value("at").toDouble(),color(stop.value("rgba"))});
    }
    return out;
}
inline QBrush brush(const QJsonObject &o){
    const auto mode=o.value("mode").toString();
    if(mode=="solid")return QBrush(color(o.value("rgba")));
    const auto a=point(o.value("a")),b=point(o.value("b"));
    const auto ramp=stops(o);
    auto style=[&](QGradient &g){
        for(const auto &s:ramp)g.setColorAt(s.at,s.color);
        g.setSpread(QGradient::PadSpread);
        g.setCoordinateMode(QGradient::LogicalMode);
        return QBrush(g);
    };
    if(mode=="linear"){
        QLinearGradient g(a,b);return style(g);
    }
    if(mode=="radial"){
        QRadialGradient g(a,std::hypot(b.x()-a.x(),b.y()-a.y()));return style(g);
    }
    return QBrush(Qt::NoBrush);
}

struct Band{
    QLinearGradient middle;
    QRadialGradient start,end;
    QPointF a,b,unit;
    bool valid=false;
};
inline Band prepareBand(const QJsonObject &o){
    Band band;
    const auto a=point(o.value("a")),b=point(o.value("b")),delta=b-a;
    const double length=std::hypot(delta.x(),delta.y()),width=o.value("width").toDouble();
    if(!std::isfinite(length)||length<=0.||width<=0.)return band;
    const auto unit=delta/length;
    const QPointF n(-unit.y(),unit.x());
    band.a=a;band.b=b;band.unit=unit;
    band.middle=QLinearGradient(a-width*n,a+width*n);
    band.start=QRadialGradient(a,width);
    band.end=QRadialGradient(b,width);
    for(const auto &s:stops(o)){
        band.middle.setColorAt(.5*(1.-s.at),s.color);
        band.middle.setColorAt(.5*(1.+s.at),s.color);
        band.start.setColorAt(s.at,s.color);
        band.end.setColorAt(s.at,s.color);
    }
    band.valid=true;
    return band;
}
inline void drawBand(QPainter *p,const QPainterPath &path,const Band &band){
    const auto device=p->deviceTransform();
    bool ok=false;
    const auto unmap=device.inverted(&ok);
    if(!ok||!device.isAffine()||!p->device())return;
    const auto mapped=device.mapRect(path.boundingRect()).adjusted(-1.,-1.,1.,1.);
    const auto clipped=mapped.intersected(QRectF(0,0,p->device()->width(),p->device()->height()));
    if(clipped.isEmpty()||!std::isfinite(clipped.width())||!std::isfinite(clipped.height()))return;
    const QRect target=clipped.toAlignedRect();
    const QRegion all(target);
    const auto world=p->worldTransform();
    const auto viewEnabled=p->viewTransformEnabled(),worldEnabled=p->worldMatrixEnabled();

    // Make complementary hard clips in device space. Fractional coverage
    // of two independent AA clips darkens a translucent gradient when
    // they are composed. Only the outer path should be antialiased.
    const auto before=[&](QPointF end){
        const QRectF r(target);
        QPolygonF poly;
        const std::array<QPointF,4> corners{r.topLeft(),r.topRight(),r.bottomRight(),r.bottomLeft()};
        const auto side=[&](QPointF q){return QPointF::dotProduct(unmap.map(q)-end,band.unit);};
        auto a=corners.back();double va=side(a);
        for(auto b:corners){
            const double vb=side(b);
            if((va<0.)!=(vb<0.))poly<<a+(b-a)*(va/(va-vb));
            if(vb<0.)poly<<b;
            a=b;va=vb;
        }
        return QRegion(poly.toPolygon(),Qt::WindingFill);
    };
    const auto start=before(band.a);
    const auto through=before(band.b).united(start);
    const auto section=[&](const QRegion &region,const QBrush &brush){
        if(region.isEmpty())return;
        p->save();
        p->setViewTransformEnabled(false);
        p->setWorldTransform(QTransform());
        const auto inverse=p->deviceTransform().inverted(&ok);
        if(ok){
            p->setWorldTransform(inverse);
            p->setClipRegion(region,Qt::IntersectClip);
            p->setWorldTransform(world);
            p->setWorldMatrixEnabled(worldEnabled);
            p->setViewTransformEnabled(viewEnabled);
            p->fillPath(path,brush);
        }
        p->restore();
    };
    section(start,QBrush(band.start));
    section(through.subtracted(start),QBrush(band.middle));
    section(all.subtracted(through),QBrush(band.end));
}

struct Raster {
    QRectF rect;
    QImage pixels;
};
inline Raster field(const QJsonObject &o,const QPainterPath &path,bool live){
    const auto mode=o.value("mode").toString();
    const auto rect=path.boundingRect();
    const auto span=std::max(rect.width(),rect.height());
    if(!std::isfinite(span)||span<=0.||rect.width()<=0.||rect.height()<=0.)return {};
    const int limit=live?92:164;
    // At least three samples on a thin dimension keep narrow shape
    // interiors representable. Work never scales with document dimensions.
    const int w=std::max(3,qRound(limit*rect.width()/span));
    const int h=std::max(3,qRound(limit*rect.height()/span));
    const double dx=rect.width()/w,dy=rect.height()/h;
    const auto at=[&](int i){return QPointF(rect.left()+(i%w+.5)*dx,rect.top()+(i/w+.5)*dy);};
    const int n=w*h;
    auto image=QImage(w,h,QImage::Format_ARGB32_Premultiplied);
    const auto write=[&](int i,QRgb value){reinterpret_cast<QRgb *>(image.scanLine(i/w))[i%w]=value;};
    const auto pins=o.value("pins").toArray();
    if(mode!="pins"||pins.isEmpty()||pins.size()>24)return {};
    // The blend travels through the fill, not through the invisible
    // bounding box. Walk an eight-neighbor graph of samples inside this
    // path; diagonal moves may not cut corners across holes/notches.
    std::vector<unsigned char> inside(n);
    std::vector<int> valid;valid.reserve(n);
    for(int i=0;i<n;++i)if(path.contains(at(i))){inside[i]=1;valid.push_back(i);}
    const auto fallback=premul(color(pins[0].toObject().value("rgba")));
    if(valid.empty()){image.fill(pixel(fallback));return {rect,std::move(image)};}
    struct Blend { Premul sum{}; double weight=0.; };
    std::vector<Blend> blends(n);
    using Node=std::pair<double,int>;
    constexpr double inf=std::numeric_limits<double>::infinity();
    const double eps=std::min(dx,dy)*.20,diag=std::hypot(dx,dy);
    for(const auto &v:pins){
        const auto pin=v.toObject();
        const auto pos=point(pin.value("point"));
        const auto c=premul(color(pin.value("rgba")));
        const auto euclidean=[&](int i){const auto q=at(i)-pos;return q.x()*q.x()+q.y()*q.y();};
        const int seed=*std::min_element(valid.begin(),valid.end(),[&](int a,int b){return euclidean(a)<euclidean(b);});
        std::vector<double> cost(n,inf);
        std::priority_queue<Node,std::vector<Node>,std::greater<Node>> open;
        // An edge pin is anchored at the nearest interior sample, so it
        // does not vanish from the field when its position is on a contour.
        cost[seed]=0.;open.emplace(0.,seed);
        while(!open.empty()){
            const auto [dist,i]=open.top();open.pop();
            if(dist!=cost[i])continue;
            const double weight=1./(dist*dist+eps*eps);
            auto &dst=blends[i];dst.weight+=weight;
            for(size_t ch=0;ch<4;++ch)dst.sum[ch]+=c[ch]*weight;
            const int x=i%w,y=i/w;
            for(int oy=-1;oy<=1;++oy)for(int ox=-1;ox<=1;++ox){
                if((ox==0&&oy==0)||x+ox<0||x+ox>=w||y+oy<0||y+oy>=h)continue;
                const int next=i+ox+oy*w;
                if(!inside[next]||(ox&&oy&&(!inside[i+ox]||!inside[i+oy*w])))continue;
                const double proposed=dist+(ox&&oy?diag:ox?dx:dy);
                if(proposed<cost[next]){cost[next]=proposed;open.emplace(proposed,next);}
            }
        }
    }
    // Draw the field under the exact vector clip. Copy nearby interior
    // values just outside its domain so filtered edge texels do not darken.
    for(int i=0;i<n;++i){
        int sample=i;
        if(!inside[i]){
            int distance=99;
            for(int y=std::max(0,i/w-2);y<=std::min(h-1,i/w+2);++y)
                for(int x=std::max(0,i%w-2);x<=std::min(w-1,i%w+2);++x){
                    const int j=y*w+x,ax=x-i%w,ay=y-i/w,d=ax*ax+ay*ay;
                    if(inside[j]&&d<distance){sample=j;distance=d;}
                }
        }
        const auto &b=blends[sample];
        write(i,b.weight>0.?pixel(b.sum,b.weight):pixel(fallback));
    }
    return {rect,std::move(image)};
}
inline void draw(QPainter *p,const QPainterPath &path,const Raster &r){
    if(r.pixels.isNull())return;
    p->setClipPath(path,Qt::IntersectClip);
    p->setRenderHint(QPainter::SmoothPixmapTransform);
    p->drawImage(r.rect,r.pixels);
}
}
