#include "ordered_workers.h"
#include <cassert>
#include <stdexcept>
#include <iostream>
int main(){
    canvas_work::OrderedWorkers pool(4);
    for(int round=0;round<100;++round){
        std::vector<unsigned> actual(4096),expected(4096);
        auto compute=[](std::size_t i){return unsigned((i*7919)^((i+17)*11));};
        pool.run(actual.size(),[&](auto i){actual[i]=compute(i);});
        pool.run(expected.size(),[&](auto i){expected[i]=compute(i);},false);
        assert(actual==expected);
    }
    std::atomic<unsigned> nested{0};
    pool.run(16,[&](auto){pool.run(7,[&](auto){++nested;});});
    assert(nested==112);
    bool caught=false;
    try{pool.run(64,[](auto i){if(i==12)throw std::runtime_error("expected");});}
    catch(const std::runtime_error&){caught=true;}
    assert(caught);
    std::atomic<unsigned> count{0};
    std::thread other([&]{for(int i=0;i<100;++i)pool.run(64,[&](auto){++count;});});
    for(int i=0;i<100;++i)pool.run(64,[&](auto){++count;});
    other.join();assert(count==12800);
    std::cout<<"ordered worker checks passed\n";
}
