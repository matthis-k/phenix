#pragma once
#include "canvas_app.h"
#include <cstdint>
#include <cstddef>
#include <memory>
#include <limits>
#include <optional>
#include <string_view>
#include <utility>
#include <vector>

namespace canvas_tiles {
using Coord=std::int64_t;
using Key=std::pair<Coord,Coord>;
constexpr Coord side=CANVAS_RETAINED_TILE_SIDE;
struct Tile{Key key;int x,y;};
inline std::vector<Tile> completeTiles(Coord tx,Coord ty,int w,int h){
    const auto count=canvas_render_complete_tiles(tx,ty,w,h,nullptr,0);
    std::vector<CanvasRasterTile> native(count);
    if(count&&canvas_render_complete_tiles(tx,ty,w,h,native.data(),count)!=count)return {};
    std::vector<Tile> out;out.reserve(count);
    for(const auto &t:native)out.push_back({{t.key_x,t.key_y},int(t.screen_x),int(t.screen_y)});
    return out;
}
inline bool contained(Key key,Coord tx,Coord ty,int w,int h){
    return canvas_render_tile_contained(key.first,key.second,tx,ty,w,h);
}
using Damage=CanvasDamageRect;
// Typed RAII adapter. No eviction, budget, damage or lattice algorithms
// here: the core decides when to release backend-owned resource values.
template<class Value> class Cache{
    std::unique_ptr<CanvasTileCache,decltype(&canvas_tile_cache_free)> cache;
    static CanvasNativeTileKey native(Key key,std::string_view scope){
        return {key.first,key.second,reinterpret_cast<const uint8_t *>(scope.data()),scope.size()};
    }
    static void release(void *value){delete static_cast<Value*>(value);}
public:
    explicit Cache(std::size_t budget,int tileSide=int(side),std::size_t maxEntries=std::numeric_limits<std::size_t>::max()):cache(canvas_tile_cache_new(budget,tileSide,maxEntries),canvas_tile_cache_free){}
    Cache(const Cache &other):cache(canvas_tile_cache_clone(other.cache.get()),canvas_tile_cache_free){}
    Cache &operator=(const Cache &other){
        if(this!=&other)cache.reset(canvas_tile_cache_clone(other.cache.get()));
        return *this;
    }
    Cache(Cache&&)=default;
    Cache &operator=(Cache&&)=default;
    std::vector<Key> keys(std::string_view scope={})const{
        const auto *bytes=reinterpret_cast<const uint8_t*>(scope.data());
        const auto count=canvas_tile_cache_keys(cache.get(),bytes,scope.size(),nullptr,0);
        std::vector<CanvasNativeTileCoord> native(count);
        if(count&&canvas_tile_cache_keys(cache.get(),bytes,scope.size(),native.data(),count)!=count)return {};
        std::vector<Key> result;result.reserve(count);
        for(const auto &k:native)result.emplace_back(k.x,k.y);
        return result;
    }
    void clear(){canvas_tile_cache_clear(cache.get());}
    std::size_t bytes()const{return canvas_tile_cache_bytes(cache.get());}
    bool contains(Key key,std::string_view scope={})const{return canvas_tile_cache_contains(cache.get(),native(key,scope));}
    std::size_t invalidate(const std::vector<Damage> &damage,std::string_view scope={}){
        return canvas_tile_cache_invalidate(cache.get(),reinterpret_cast<const uint8_t *>(scope.data()),scope.size(),damage.data(),damage.size());
    }
    const Value *get(Key key,std::string_view scope={}){
        return static_cast<const Value*>(canvas_tile_cache_get(cache.get(),native(key,scope)));
    }
    void put(Key key,Value value,std::size_t bytes,std::string_view scope={}){
        canvas_tile_cache_put(cache.get(),native(key,scope),new Value(std::move(value)),bytes,release);
    }
    void remove(Key key,std::string_view scope={}){canvas_tile_cache_remove(cache.get(),native(key,scope));}
    // Nonspatial resources use their identity as the scope; the spatial
    // coordinate is an implementation detail of the native bridge.
    const Value *get(std::string_view identity){return get({0,0},identity);}
    void put(std::string_view identity,Value value,std::size_t bytes){put({0,0},std::move(value),bytes,identity);}
    void remove(std::string_view identity){remove({0,0},identity);}
    // Ordered incremental composition uses the same native cache and
    // budget as ordinary resources. The core owns prefix verification.
    template<class Producer>
    std::optional<Value> compose(Key key,std::string_view scope,const std::vector<CanvasCompositionMember> &members,bool append,Producer producer,uint8_t *kind=nullptr){
        auto create=[](void *context,const void *base,size_t first,size_t count) noexcept -> CanvasTileCreated{
            try{
                auto result=(*static_cast<Producer*>(context))(static_cast<const Value*>(base),first,count);
                if(!result)return {};
                const auto bytes=result->second;
                return {new Value(std::move(result->first)),bytes};
            }catch(...){return {};}
        };
        std::unique_ptr<CanvasTileLease,decltype(&canvas_tile_lease_free)> lease(
            canvas_tile_cache_compose(cache.get(),native(key,scope),members.data(),members.size(),append,&producer,create,release,kind),canvas_tile_lease_free);
        const auto *value=static_cast<const Value*>(canvas_tile_lease_value(lease.get()));
        if(!value)return std::nullopt;
        return *value;
    }
    // The backend closure returns an optional (resource, byte cost).
    // Rust owns hit/miss control flow and lifetime, even for rejected tiles.
    template<class Producer>
    std::optional<Value> acquire(Key key,std::string_view scope,Producer producer,bool *hit=nullptr){
        auto create=[](void *context) noexcept -> CanvasTileCreated{
            try{
                auto result=(*static_cast<Producer*>(context))();
                if(!result)return {};
                const auto bytes=result->second;
                return {new Value(std::move(result->first)),bytes};
            }catch(...){return {};}
        };
        std::unique_ptr<CanvasTileLease,decltype(&canvas_tile_lease_free)> lease(
            canvas_tile_cache_acquire(cache.get(),native(key,scope),&producer,create,release,hit),canvas_tile_lease_free);
        const auto *value=static_cast<const Value*>(canvas_tile_lease_value(lease.get()));
        if(!value)return std::nullopt;
        return *value;
    }
};
}
