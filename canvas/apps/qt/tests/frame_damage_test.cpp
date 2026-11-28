#include "frame_damage.h"
#include <cassert>
#include <limits>
#include <random>
using namespace canvas_damage;
int main(){
    FrameDamage empty;
    assert(empty.pixels(640,480).width==0);
    FrameDamage hover;
    hover.add({12.2,18.7,25.1,31.3});hover.add({40.9,18.,44.1,39.1});
    const auto h=hover.pixels(640,480);
    assert(!h.full&&h.x==8&&h.y==14&&h.width==41&&h.height==30);
    FrameDamage outside;outside.add({-50.,-40.,-20.,-10.});
    assert(outside.pixels(640,480).width==0);
    FrameDamage full;full.add({0.,0.,640.,480.});assert(full.pixels(640,480).full);
    FrameDamage unknown;unknown.invalidate();assert(unknown.pixels(640,480).full);
    FrameDamage bad;bad.add({0.,0.,std::numeric_limits<double>::infinity(),2.});assert(bad.pixels(640,480).full);
    std::mt19937 gen(42);std::uniform_real_distribution<double> pos(-200.,900.),extent(0.,120.);
    for(int n=0;n<10000;++n){
        FrameDamage damage;Rect rectangles[2];
        for(auto &r:rectangles){r.left=pos(gen);r.top=pos(gen);r.right=r.left+extent(gen);r.bottom=r.top+extent(gen);damage.add(r);}
        const auto p=damage.pixels(640,480);
        if(p.full)continue;
        for(const auto &r:rectangles){
            const auto l=std::max(0.,r.left-4.),t=std::max(0.,r.top-4.);
            const auto right=std::min(640.,r.right+4.),bottom=std::min(480.,r.bottom+4.);
            if(l>=right||t>=bottom)continue;
            assert(p.width>0&&p.height>0&&p.x<=l&&p.y<=t&&p.x+p.width>=right&&p.y+p.height>=bottom);
        }
    }
}
