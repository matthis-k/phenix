#include "tile_cache.h"
#include <cassert>
#include <set>
#include <iostream>
int main(){
    using namespace canvas_tiles;
    assert(floorDiv(-1,128)==-1&&ceilDiv(-1,128)==0);
    for(int tx=-300;tx<=300;tx+=17)for(int ty=-300;ty<=300;ty+=23){
        const auto tiles=completeTiles(tx,ty,640,480);
        std::set<Key> keys;
        for(const auto &tile:tiles){
            assert(contained(tile.key,tx,ty,640,480));
            assert(tile.x==tile.key.first*side+tx&&tile.y==tile.key.second*side+ty);
            assert(keys.insert(tile.key).second);
        }
        for(int y=-8;y<=8;++y)for(int x=-8;x<=8;++x)assert(bool(keys.count({x,y}))==contained({x,y},tx,ty,640,480));
    }
    assert(completeTiles(0,0,100,100).empty());
    Cache<int> cache(12);cache.put({0,0},10,4);cache.put({1,0},11,4);cache.put({2,0},12,4);
    assert(*cache.get({0,0})==10);cache.put({3,0},13,4);
    assert(!cache.contains({1,0})&&cache.bytes()==12);
    cache.put({0,0},20,8);assert(*cache.get({0,0})==20&&cache.bytes()==12);
    cache.put({4,0},40,13);assert(!cache.contains({4,0}));
    cache.clear();assert(cache.bytes()==0&&!cache.get({0,0}));
    Cache<int> damage(100);
    for(int x=-2;x<=2;++x)damage.put({x,0},x,4);
    // Move across disjoint regions: old and new bounds both invalidate.
    assert(damage.invalidate({{-128.,10.,0.,30.},{128.,10.,256.,30.}})==2);
    assert(damage.contains({-2,0})&&damage.contains({0,0})&&damage.contains({2,0}));
    assert(damage.bytes()==12);
    // Exact half-open edges do not remove adjacent tiles.
    assert(damage.invalidate({{0.,128.,128.,150.}})==0);
    assert(damage.invalidate({{127.5,0.,128.5,20.}})==1);
    assert(damage.bytes()==8);
    assert(damage.invalidate({{0.,0.,-1.,1.}})==2&&damage.bytes()==0);
    std::cout<<"tile lattice, LRU and damage checks passed\n";
}
