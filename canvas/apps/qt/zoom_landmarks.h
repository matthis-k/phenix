#pragma once

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <optional>
#include <limits>

// Pure camera interaction policy. Ratios are exact, even when the displayed
// percent (e.g. 133%) is rounded. Work in log scale for symmetric pinch feel.
namespace canvas_zoom {
inline constexpr std::array<double,23> landmarks{
    .10,1./8.,1./6.,1./5.,1./4.,.30,1./3.,.5,2./3.,.75,1.,1.25,4./3.,
    1.5,2.,2.5,3.,4.,5.,6.,7.,8.,10.
};
inline std::size_t nearest(double scale){
    const auto it=std::lower_bound(landmarks.begin(),landmarks.end(),scale);
    if(it==landmarks.begin())return 0;
    if(it==landmarks.end())return landmarks.size()-1;
    const auto i=std::size_t(it-landmarks.begin());
    return scale/landmarks[i-1]<landmarks[i]/scale?i-1:i;
}
inline double gap(std::size_t i){
    const double lo=i?std::log(landmarks[i]/landmarks[i-1]):1.;
    const double hi=i+1<landmarks.size()?std::log(landmarks[i+1]/landmarks[i]):1.;
    return std::min(lo,hi);
}
// Raw velocity, independent of the snapped output. A nonzero delta with
// no elapsed time cannot safely acquire or hold a snap.
inline double speed(double delta,double milliseconds){
    return milliseconds>0.?std::abs(delta)*1000./milliseconds:
        delta==0.?0.:std::numeric_limits<double>::infinity();
}
inline bool slowEnough(double velocity,bool latched,double acquire,double release){
    return std::isfinite(velocity)&&velocity<=(latched?release:acquire);
}
struct Tuning { double acquire, release, fullSpeed, acquireSpeed, releaseSpeed; };
inline constexpr Tuning zoomTuning{.020,.035,.03,.25,.45};
inline constexpr double degree=3.14159265358979323846/180.;
// Twist that two fingers must make before the page starts to turn.
inline constexpr double twistThreshold=5.*degree;
inline constexpr Tuning rotationTuning{4.5*degree,7.*degree,5.*degree,45.*degree,70.*degree};
inline constexpr Tuning diagonalRotationTuning{2.*degree,3.5*degree,5.*degree,45.*degree,70.*degree};
inline constexpr Tuning panTuning{6.,10.,10.,100.,180.};
inline double smoothstep(double t){t=std::clamp(t,0.,1.);return t*t*(3.-2.*t);}
inline double tolerance(double maximum,double velocity,double full,double cutoff){
    if(!std::isfinite(velocity))return 0.;
    return maximum*(1.-smoothstep((std::abs(velocity)-full)/(cutoff-full)));
}
// A common scalar policy: raw coordinates never freeze. Release blocks the
// same landmark until spatial exit or a deliberate reversal toward it.
// The residual correction decays by travelled distance, never by a timer.
class AdaptiveMagnet {
public:
    double apply(double raw,double candidate,bool enabled,double velocity,Tuning tuning){
        if(!enabled||!std::isfinite(raw)||!std::isfinite(candidate)){reset();return raw;}
        const double delta=m_previous?raw-*m_previous:0.;
        const double acquire=tolerance(tuning.acquire,velocity,tuning.fullSpeed,tuning.acquireSpeed);
        const double release=tolerance(tuning.release,velocity,tuning.fullSpeed,tuning.releaseSpeed);
        bool justReleased=false;
        if(m_target){
            if(release>0.&&std::abs(raw-*m_target)<=release){
                m_previous=raw;m_correction=*m_target-raw;return *m_target;
            }
            m_blocked=m_target;m_target.reset();justReleased=true;
            m_residual=m_correction;m_travel=0.;
            // Recover from the detent smoothly, but never let correction
            // chase live input beyond one acquisition band.
            m_decay=std::clamp(std::abs(m_residual)*1.5,tuning.acquire*.25,tuning.acquire);
        }
        if(m_blocked&&!justReleased){
            const double error=raw-*m_blocked;
            const bool returning=m_previous&&std::abs(error)+1.e-9<std::abs(*m_previous-*m_blocked);
            if(std::abs(error)>tuning.release||returning)m_blocked.reset();
        }
        if(!justReleased&&acquire>0.&&std::abs(raw-candidate)<=acquire&&
           (!m_blocked||std::abs(candidate-*m_blocked)>1.e-8)){
            m_target=candidate;m_residual=0.;m_correction=candidate-raw;m_previous=raw;
            return candidate;
        }
        if(m_decay>0.){
            m_travel+=std::abs(delta);
            m_correction=m_residual*(1.-smoothstep(m_travel/m_decay));
            if(m_travel>=m_decay){m_residual=0.;m_decay=0.;m_correction=0.;}
        }else m_correction=0.;
        m_previous=raw;return raw+m_correction;
    }
    // A movement that starts at this landmark leaves it freely. The block
    // ends as it does after a release.
    void leave(double landmark,double raw){reset();m_blocked=landmark;m_previous=raw;}
    void reset(){m_target.reset();m_blocked.reset();m_previous.reset();m_residual=m_travel=m_decay=m_correction=0.;}
    bool latched()const{return m_target.has_value();}
    bool active()const{return latched()||m_decay>0.;}
    double correction()const{return m_correction;}
    std::optional<double> target()const{return m_target;}
private:
    std::optional<double> m_target,m_blocked,m_previous;
    double m_residual=0.,m_travel=0.,m_decay=0.,m_correction=0.;
};
// Keep the raw angle unwrapped so crossing ±180° or completing a
// full turn is no different from crossing any other landmark.
inline constexpr double rotationStep=45.*degree;
inline double rotationSnap(AdaptiveMagnet &magnet,double raw,bool enabled,double velocity){
    constexpr double step=rotationStep;
    const auto candidate=std::round(raw/step)*step;
    const auto reference=magnet.target().value_or(candidate);
    const bool cardinal=std::abs(std::remainder(reference,2.*step))<1.e-8;
    return magnet.apply(raw,candidate,enabled,velocity,cardinal?rotationTuning:diagonalRotationTuning);
}
class Magnet{
public:
    double apply(double raw,bool enabled,double velocity=0.){
        if(!enabled||!std::isfinite(raw)||raw<=0.){reset();return raw;}
        const auto i=nearest(raw);
        const auto target=m_magnet.target();
        const auto limit=target?nearest(std::exp(*target)):i;
        auto tuning=zoomTuning;
        tuning.acquire=std::min(tuning.acquire,.22*gap(limit));
        tuning.release=std::min(tuning.release,.40*gap(limit));
        return std::exp(m_magnet.apply(std::log(raw),std::log(landmarks[i]),enabled,velocity,tuning));
    }
    void reset(){m_magnet.reset();}
    bool latched()const{return m_magnet.latched();}
    bool active()const{return m_magnet.active();}
private:
    AdaptiveMagnet m_magnet;
};
}
