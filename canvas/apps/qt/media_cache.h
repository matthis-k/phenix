#pragma once
#include <QImage>
#include <QImageReader>
#include <QBuffer>
#include <QHash>
#include <QTransform>
#include <QRectF>
#include <algorithm>
#include <cmath>
#include <vector>

// Generic cache for image primitives, independent of their object provider.
// The authoritative source is never modified. A bounded cache retains
// decoded images and conservative minification levels.
namespace canvas_media {
inline int levelFor(const QSize &source,const QRectF &rect,const QTransform &device){
    if(source.isEmpty()||rect.isEmpty()||!device.isAffine())return 0;
    // Length of each projected image axis, not the bounding box of a
    // rotated rectangle. Keep at least two source texels per screen pixel
    // on both axes. Anisotropic or magnified images remain full resolution.
    const double x=std::abs(rect.width())*std::hypot(device.m11(),device.m12());
    const double y=std::abs(rect.height())*std::hypot(device.m21(),device.m22());
    if(!std::isfinite(x)||!std::isfinite(y)||x<=0.||y<=0.)return 0;
    int level=0;
    while(level<10){
        const int w=std::max(1,source.width()>>(level+1));
        const int h=std::max(1,source.height()>>(level+1));
        if(w<2.*x||h<2.*y||w<2||h<2)break;
        ++level;
    }
    return level;
}
class Cache{
    struct Entry{qint64 id;int level;QImage image;quint64 access;};
    std::vector<Entry> entries;
    QHash<qint64,QSize> dimensions;
    qint64 budget,used=0;
    quint64 clock=0;
    QImage find(qint64 id,int level){
        for(auto &e:entries)if(e.id==id&&e.level==level){e.access=++clock;return e.image;}
        return {};
    }
    void insert(qint64 id,int level,const QImage &image){
        const auto bytes=image.sizeInBytes();
        if(bytes<=0||bytes>budget)return;
        for(auto it=entries.begin();it!=entries.end();++it)if(it->id==id&&it->level==level){
            used-=it->image.sizeInBytes();entries.erase(it);break;
        }
        while(!entries.empty()&&used>budget-bytes){
            auto victim=std::min_element(entries.begin(),entries.end(),[](const auto &a,const auto &b){return a.access<b.access;});
            used-=victim->image.sizeInBytes();entries.erase(victim);
        }
        entries.push_back({id,level,image,++clock});used+=bytes;
    }
public:
    explicit Cache(qint64 bytes=48ll*1024*1024):budget(std::max<qint64>(0,bytes)){}
    void clear(){entries.clear();dimensions.clear();used=0;clock=0;}
    qint64 retainedBytes()const{return used;}
    // Determine the bounded source dimensions before allocating pixels.
    // The format plugin may decode directly at the requested resolution;
    // formats without native scaling use QImageReader's scaling fallback.
    // Cache policy uses the same projected footprint as decoded images.
    template<class LoadBytes>
    QImage getEncoded(qint64 id,const QRectF &rect,const QTransform &device,LoadBytes load,bool adaptive=true){
        QSize baseSize=dimensions.value(id);
        if(!baseSize.isEmpty()){
            const int level=adaptive?levelFor(baseSize,rect,device):0;
            auto hit=find(id,level);
            if(!hit.isNull())return hit;
        }
        auto bytes=load();
        if(bytes.isEmpty())return {};
        QBuffer buffer(&bytes);
        if(!buffer.open(QIODevice::ReadOnly))return {};
        QImageReader reader(&buffer);
        QSize source=reader.size();
        if(source.isEmpty()){
            // Some image handlers cannot expose dimensions without decode.
            auto base=reader.read();
            if(base.isNull())return {};
            if(base.width()>2048||base.height()>2048)base=base.scaled(2048,2048,Qt::KeepAspectRatio,Qt::SmoothTransformation);
            baseSize=base.size();
            if(dimensions.size()>=2048&&!dimensions.contains(id))dimensions.clear();
            dimensions.insert(id,baseSize);
            const int level=adaptive?levelFor(baseSize,rect,device):0;
            auto image=level?base.scaled(std::max(1,base.width()>>level),std::max(1,base.height()>>level),Qt::IgnoreAspectRatio,Qt::SmoothTransformation):base;
            insert(id,level,image);return image;
        }
        baseSize=source;
        if(source.width()>2048||source.height()>2048)baseSize.scale(2048,2048,Qt::KeepAspectRatio);
        if(dimensions.size()>=2048&&!dimensions.contains(id))dimensions.clear();
        dimensions.insert(id,baseSize);
        const int level=adaptive?levelFor(baseSize,rect,device):0;
        auto hit=find(id,level);
        if(!hit.isNull())return hit;
        const QSize target(std::max(1,baseSize.width()>>level),std::max(1,baseSize.height()>>level));
        if(target!=source)reader.setScaledSize(target);
        auto image=reader.read();
        if(!image.isNull()&&image.size()!=target)image=image.scaled(target,Qt::IgnoreAspectRatio,Qt::SmoothTransformation);
        insert(id,level,image);return image;
    }
    // The full-resolution fallback is the existing bounded decoded image.
    // Derive levels directly from that image rather than repeatedly
    // downsampling earlier levels, so output does not depend on zoom history.
    template<class Load>
    QImage get(qint64 id,const QRectF &rect,const QTransform &device,Load load,bool adaptive=true){
        auto base=find(id,0);
        if(base.isNull()){
            base=load();
            if(base.isNull())return {};
            if(base.width()>2048||base.height()>2048)base=base.scaled(2048,2048,Qt::KeepAspectRatio,Qt::SmoothTransformation);
            insert(id,0,base);
        }
        const int level=adaptive?levelFor(base.size(),rect,device):0;
        if(level==0)return base;
        auto image=find(id,level);
        if(image.isNull()){
            image=base.scaled(std::max(1,base.width()>>level),std::max(1,base.height()>>level),Qt::IgnoreAspectRatio,Qt::SmoothTransformation);
            insert(id,level,image);
        }
        return image.isNull()?base:image;
    }
};
}
