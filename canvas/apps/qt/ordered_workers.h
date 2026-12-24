#pragma once
#include <algorithm>
#include <atomic>
#include <condition_variable>
#include <cstddef>
#include <exception>
#include <functional>
#include <mutex>
#include <thread>
#include <vector>

namespace canvas_work {
// A synchronous, reusable executor for independent indexed work. The caller
// owns inputs and outputs; all workers finish before run returns. Nested or
// concurrent batches fall back to serial rather than blocking another batch.
class OrderedWorkers {
    std::vector<std::thread> workers;
    std::mutex mutex;
    std::condition_variable wake,done;
    std::atomic_flag busy=ATOMIC_FLAG_INIT;
    std::atomic<std::size_t> next{0};
    std::size_t count=0,generation=0,pending=0;
    bool stopping=false;
    std::function<void(std::size_t)> task;
    std::exception_ptr failure;
    void consume() noexcept {
        for(;;){
            const auto i=next.fetch_add(1,std::memory_order_relaxed);
            if(i>=count)return;
            try{task(i);}catch(...){
                std::lock_guard<std::mutex> lock(mutex);
                if(!failure)failure=std::current_exception();
            }
        }
    }
    void loop(){
        std::size_t seen=0;
        std::unique_lock<std::mutex> lock(mutex);
        for(;;){
            wake.wait(lock,[&]{return stopping||generation!=seen;});
            if(stopping)return;
            seen=generation;
            lock.unlock();consume();lock.lock();
            if(--pending==0)done.notify_one();
        }
    }
    void stop(){
        {std::lock_guard<std::mutex> lock(mutex);stopping=true;}
        wake.notify_all();
        for(auto &worker:workers)worker.join();
    }
public:
    explicit OrderedWorkers(unsigned threads=std::min(4u,std::thread::hardware_concurrency())){
        try{
            for(unsigned i=1;i<threads;++i)workers.emplace_back([this]{loop();});
        }catch(...){stop();throw;}
    }
    ~OrderedWorkers(){stop();}
    OrderedWorkers(const OrderedWorkers&)=delete;
    OrderedWorkers& operator=(const OrderedWorkers&)=delete;
    template<class F>
    void run(std::size_t size,F &&fn,bool parallel=true){
        if(!parallel||size<2||workers.empty()||busy.test_and_set(std::memory_order_acquire)){
            for(std::size_t i=0;i<size;++i)fn(i);
            return;
        }
        struct Release{std::atomic_flag &flag;~Release(){flag.clear(std::memory_order_release);}} release{busy};
        {
            std::lock_guard<std::mutex> lock(mutex);
            task=[&fn](std::size_t i){fn(i);};
            count=size;next.store(0,std::memory_order_relaxed);failure=nullptr;
            pending=workers.size();++generation;
        }
        wake.notify_all();consume();
        std::unique_lock<std::mutex> lock(mutex);
        done.wait(lock,[&]{return pending==0;});
        task={};
        if(failure)std::rethrow_exception(failure);
    }
};
inline OrderedWorkers &rendererWorkers(){static OrderedWorkers workers;return workers;}
}
