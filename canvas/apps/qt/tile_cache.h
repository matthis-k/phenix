#pragma once
#include <algorithm>
#include <cstdint>
#include <cmath>
#include <cstddef>
#include <map>
#include <utility>
#include <vector>

namespace canvas_tiles {
using Coord=std::int64_t;
using Key=std::pair<Coord,Coord>;
constexpr Coord side=128;
constexpr Coord guard=2;
inline Coord floorDiv(Coord a,Coord b){const auto q=a/b;return q-(a%b<0);}
inline Coord ceilDiv(Coord a,Coord b){return -floorDiv(-a,b);}
struct Tile{Key key;int x,y;};
// tx,ty are bounded integer device translations relative to one fixed
// affine lattice. Cache only complete tiles, away from viewport clipping.
inline std::vector<Tile> completeTiles(Coord tx,Coord ty,int w,int h){
    std::vector<Tile> out;
    const auto x0=ceilDiv(guard-tx,side),x1=floorDiv(Coord(w)-guard-tx,side);
    const auto y0=ceilDiv(guard-ty,side),y1=floorDiv(Coord(h)-guard-ty,side);
    for(auto y=y0;y<y1;++y)for(auto x=x0;x<x1;++x)
        out.push_back({{x,y},int(x*side+tx),int(y*side+ty)});
    return out;
}
inline bool contained(Key key,Coord tx,Coord ty,int w,int h){
    const auto x=key.first*side+tx,y=key.second*side+ty;
    return x>=guard&&y>=guard&&x+side<=Coord(w)-guard&&y+side<=Coord(h)-guard;
}
// Half-open damage bounds on the anchor lattice. A nonfinite or
// otherwise unrepresentable extent must use the full invalidation path.
struct Damage{double left,top,right,bottom;
    bool valid()const{return std::isfinite(left)&&std::isfinite(top)&&std::isfinite(right)&&std::isfinite(bottom)&&left<=right&&top<=bottom;}
    bool intersects(Key k)const{
        const double x=double(k.first)*side,y=double(k.second)*side;
        return left<x+side&&right>x&&top<y+side&&bottom>y;
    }
};
// Bounded generic LRU. Values are independent immutable raster tiles; the
// frontend owns revision/transform invalidation and supplies their byte cost.
template<class Value> class Cache{
    struct Entry{Value value;std::size_t bytes;std::uint64_t access;};
    std::map<Key,Entry> entries;
    std::size_t budget,used=0;
    std::uint64_t clock=0;
public:
    explicit Cache(std::size_t budget):budget(budget){}
    void clear(){entries.clear();used=0;clock=0;}
    std::size_t bytes()const{return used;}
    bool contains(Key key)const{return entries.find(key)!=entries.end();}
    std::size_t invalidate(const std::vector<Damage> &damage){
        const auto before=entries.size();
        if(std::any_of(damage.begin(),damage.end(),[](const auto &d){return !d.valid();})){clear();return before;}
        for(auto it=entries.begin();it!=entries.end();){
            if(std::any_of(damage.begin(),damage.end(),[&](const auto &d){return d.intersects(it->first);})){
                used-=it->second.bytes;it=entries.erase(it);
            }else ++it;
        }
        return before-entries.size();
    }
    const Value *get(Key key){
        auto it=entries.find(key);if(it==entries.end())return nullptr;
        it->second.access=++clock;return &it->second.value;
    }
    void put(Key key,Value value,std::size_t bytes){
        if(bytes==0||bytes>budget)return;
        auto old=entries.find(key);
        if(old!=entries.end()){used-=old->second.bytes;entries.erase(old);}
        while(used>budget-bytes){
            auto victim=std::min_element(entries.begin(),entries.end(),[](const auto &a,const auto &b){return a.second.access<b.second.access;});
            used-=victim->second.bytes;entries.erase(victim);
        }
        entries.emplace(key,Entry{std::move(value),bytes,++clock});used+=bytes;
    }
};
}
