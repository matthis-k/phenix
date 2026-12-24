#pragma once

#include <QEvent>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointF>
#include <QSet>
#include <algorithm>
#include <cmath>

// Canvas-only page turn. Track the same three contacts through pointer
// reordering/staggered lift; never turn a one/two-finger pan into a page turn.
class PageSwipe {
public:
    enum class Outcome { Pass, Consume, Previous, Next };

    void reset() { *this={}; }

    void viewportMoved() { m_rejected=true; }

    Outcome update(QEvent::Type phase,quint64 time,const QJsonArray &frame,qreal width) {
        if(phase==QEvent::TouchCancel) {
            const auto outcome=m_owns?Outcome::Consume:Outcome::Pass;
            reset();
            return outcome;
        }
        if(phase==QEvent::TouchBegin) {
            reset();
            m_started=true;
            m_start=time;
        }
        if(!m_started)return Outcome::Pass;

        const bool ended=phase==QEvent::TouchEnd;
        const auto finish=[&](Outcome outcome) {
            if(ended)reset();
            return outcome;
        };
        // Any three-plus contact sequence stops viewport navigation until
        // every finger lifts, even if the page turn is later disqualified.
        if(frame.size()>=3)m_owns=true;
        if(m_rejected)return finish(m_owns?Outcome::Consume:Outcome::Pass);
        if(time<m_start||time-m_start>850||frame.size()>3) {
            m_rejected=true;
            return finish(m_owns?Outcome::Consume:Outcome::Pass);
        }

        QSet<qint64> seen;
        const bool wasLifting=m_lifted>0;
        for(const auto &value:frame) {
            const auto point=value.toObject();
            const auto id=point.value("id").toInteger();
            const QPointF at(point.value("x").toDouble(),point.value("y").toDouble());
            const bool released=point.value("released").toBool();
            if(seen.contains(id)||!std::isfinite(at.x())||!std::isfinite(at.y())) {
                m_rejected=true;
                return finish(m_owns?Outcome::Consume:Outcome::Pass);
            }
            seen.insert(id);
            auto it=m_contacts.find(id);
            if(it==m_contacts.end()) {
                if(released||wasLifting||m_contacts.size()>=3) {
                    m_rejected=true;
                    return finish(m_owns?Outcome::Consume:Outcome::Pass);
                }
                it=m_contacts.insert(id,{at,at,false});
            }
            if(it->released&&!released){
                m_rejected=true;
                return finish(m_owns?Outcome::Consume:Outcome::Pass);
            }
            if(!wasLifting)it->last=at;
            if(released&&!it->released){it->released=true;++m_lifted;}
        }
        for(auto it=m_contacts.cbegin();it!=m_contacts.cend();++it) {
            if(!it->released&&!seen.contains(it.key()))m_rejected=true;
        }
        if(m_rejected)return finish(m_owns?Outcome::Consume:Outcome::Pass);
        if(!m_armed) {
            const bool alreadyMoved=std::any_of(m_contacts.cbegin(),m_contacts.cend(),[](const auto &c){
                const auto d=c.last-c.origin;
                return std::hypot(d.x(),d.y())>8.;
            });
            if(alreadyMoved||m_lifted>0||time-m_start>150)m_rejected=true;
            else if(m_contacts.size()==3&&seen.size()==3)m_armed=true;
        }

        if(m_armed&&!wasLifting) {
            QPointF mean;
            for(const auto &c:m_contacts)mean+=c.last-c.origin;
            mean/=3.;
            const auto dx=std::abs(mean.x()),dy=std::abs(mean.y());
            const bool incoherent=std::any_of(m_contacts.cbegin(),m_contacts.cend(),[&](const auto &c){
                const auto error=c.last-c.origin-mean;
                return std::hypot(error.x(),error.y())>26.;
            });
            // A vertical excursion or a pinch cannot become a horizontal
            // swipe later in the same gesture, even if the fingers realign.
            if((dy>30.&&dy>dx*.55)||incoherent)m_rejected=true;
            if(m_lifted>0&&!m_rejected) {
                const auto threshold=std::clamp(width*.085,64.,96.);
                if(dx>=threshold&&dy<=dx*.4)m_turn=mean.x()>0.?Outcome::Previous:Outcome::Next;
            }
        }

        if(ended&&m_lifted==3&&!m_rejected&&m_turn!=Outcome::Pass)
            return finish(m_turn);
        return finish(m_owns?Outcome::Consume:Outcome::Pass);
    }

private:
    struct Contact {QPointF origin,last; bool released;};
    QHash<qint64,Contact> m_contacts;
    quint64 m_start=0;
    int m_lifted=0;
    bool m_started=false,m_owns=false,m_armed=false,m_rejected=false;
    Outcome m_turn=Outcome::Pass;
};
