#include "gesture_session.h"
#include "zoom_landmarks.h"

#include <cstdio>
#include <vector>

int main() {
    bool ok = true;
    auto check = [&](bool condition, const char *name) {
        if (!condition) {
            std::fprintf(stderr, "Gesture session failed: %s\n", name);
            ok = false;
        }
    };
    CanvasGestureSession gesture;
    const QJsonObject invocation{{"operation", "add"}};
    gesture.begin("selection", invocation);
    const auto epoch = gesture.epoch();
    CanvasPointerSample first{}, second{};
    first.time_ms = 10;
    second.time_ms = 20;
    gesture.append(first);
    auto tail = gesture.previewTail();
    check(tail.epoch == epoch && tail.offset == 0 && tail.count == 1
        && tail.samples && tail.samples[0].time_ms == 10, "new gesture submits first sample");
    gesture.acceptPreview();
    tail = gesture.previewTail();
    check(tail.offset == 1 && tail.count == 0 && !tail.samples, "no new samples submit a null tail");

    gesture.append(second);
    tail = gesture.previewTail();
    check(tail.epoch == epoch && tail.offset == 1 && tail.count == 1
        && tail.samples && tail.samples[0].time_ms == 20, "next preview submits only the suffix");
    gesture.restartPreview();
    tail = gesture.previewTail();
    check(tail.epoch == epoch && tail.offset == 0 && tail.count == 2, "packet failure retries the full stream");
    check(gesture.tool() == "selection" && gesture.invocation() == invocation
        && gesture.samples().size() == 2 && gesture.samples().front().time_ms == 10,
        "recorded invocation and full sample stream survive preview adoption and retry");

    gesture.acceptPreview();
    gesture.clear();
    tail = gesture.previewTail();
    check(gesture.invocation().isEmpty() && gesture.samples().empty()
        && tail.count == 0 && tail.offset == 0, "cancel clears input and pending suffix");
    gesture.begin("ink", {});
    check(gesture.tool() == "ink" && gesture.epoch() == epoch + 1,
        "next stroke resolves its own tool and starts a distinct preview epoch");
    using namespace canvas_zoom;
    const auto close=[](double a,double b){return std::abs(a-b)<1.e-10;};
    check(close(tolerance(12.,5.,5.,40.),12.)&&close(tolerance(12.,40.,5.,40.),0.),"adaptive endpoints");
    check(close(tolerance(12.,22.5,5.,40.),6.),"smoothstep midpoint");
    AdaptiveMagnet pan;
    check(close(pan.apply(96.,100.,true,150.,panTuning),96.)&&!pan.latched(),"fast pan passes freely");
    check(close(pan.apply(97.,100.,true,5.,panTuning),100.)&&pan.latched(),"slow pan acquires");
    check(close(pan.apply(108.,100.,true,5.,panTuning),100.)&&pan.latched(),"slow pan holds within release");
    const auto release=pan.apply(111.,100.,true,5.,panTuning);
    check(!pan.latched()&&release>100.&&release<111.,"slow crossing releases with spatial transition");
    check(!pan.latched()&&close(pan.apply(130.,100.,true,5.,panTuning),130.),"residual fully decays");
    check(close(pan.apply(104.,100.,true,5.,panTuning),100.)&&pan.latched(),"reversal reacquires");
    check(close(pan.apply(104.,100.,false,5.,panTuning),104.)&&!pan.latched(),"toggle clears correction");
    AdaptiveMagnet rotate;
    check(close(rotationSnap(rotate,86.*degree,true,2.*degree),90.*degree),"slow cardinal rotation captures inside a tight band");
    rotationSnap(rotate,87.*degree,true,80.*degree);
    check(!rotate.latched(),"fast rotation releases");
    rotationSnap(rotate,88.*degree,true,1.*degree);
    check(rotate.latched(),"reversal toward target permits reacquisition");
    AdaptiveMagnet diagonal;
    check(close(rotationSnap(diagonal,132.*degree,true,2.*degree),132.*degree)&&!diagonal.latched(),
          "the diagonal band is narrower than the cardinal one");
    check(close(rotationSnap(diagonal,134.*degree,true,2.*degree),135.*degree)&&diagonal.latched(),
          "close slow diagonal captures");
    rotationSnap(diagonal,139.*degree,true,2.*degree);
    check(!diagonal.latched(),"slow motion passes through a diagonal stop");
    for(bool reverse:{false,true})for(double velocity:{17.,210.}){
        AdaptiveMagnet magnet;
        std::vector<int> stops;
        double result=0.;
        for(int i=0;i<=2300;++i){
            const auto raw=(reverse?295.-i/10.:65.+i/10.)*degree;
            const auto was=magnet.latched();
            result=rotationSnap(magnet,raw,true,velocity*degree);
            if(!was&&magnet.latched())stops.push_back(int(std::lround(*magnet.target()/degree)));
            if(velocity>100.)check(close(result,raw),"fast rotation does not alter any sample");
        }
        check(stops==(velocity>100.?std::vector<int>{}:reverse?std::vector<int>{270,225,180,135,90}
                                                              :std::vector<int>{90,135,180,225,270}),
              "passes catch the five landmarks in travel order only at slow speed");
        check(!magnet.latched()&&close(result,(reverse?65.:295.)*degree),"both directions recover exactly");
    }
    AdaptiveMagnet wrap;
    bool heldAcrossZero=true;
    for(double deg:{357.,358.,359.,360.,361.,362.})
        heldAcrossZero=heldAcrossZero&&close(rotationSnap(wrap,deg*degree,true,10.*degree),360.*degree);
    check(heldAcrossZero&&wrap.latched(),"horizontal rotation holds seamlessly across zero");
    AdaptiveMagnet turnFromUpright;
    double settled=0.;
    for(double deg:{5.,10.,15.,20.,25.,30.})
        settled=turnFromUpright.apply(deg*degree,0.,true,10.*degree,rotationTuning);
    check(!turnFromUpright.latched()&&close(settled,30.*degree),
          "leaving an upright detent does not trail the gesture into the free-rotation region");
    Magnet zoom;
    check(close(zoom.apply(1.324,true,.9),1.324)&&!zoom.latched(),"fast zoom passes through landmark");
    check(close(zoom.apply(1.325,true,.04),4./3.)&&zoom.latched(),"slow zoom acquires landmark");
    check(close(zoom.apply(1.34,true,.2),4./3.)&&zoom.latched(),"adaptive retention");
    zoom.apply(1.341,true,.6);
    check(!zoom.latched(),"acceleration releases zoom");
    zoom.apply(1.342,true,.04);
    check(!zoom.latched(),"outward movement cannot re-latch");
    check(close(zoom.apply(1.42,true,.04),1.42)&&!zoom.latched(),"zoom recovery ends");
    check(speed(0.,0.)==0.&&!std::isfinite(speed(.01,0.)),"duplicate timestamp cannot acquire during movement");
    check(close(speed(.01,100.),.1),"velocity in seconds");
    return ok ? 0 : 1;
}
