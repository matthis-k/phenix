#include "canvas_control.h"
#include "canvas_item.h"
#include "canvas_shell.h"
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QKeySequence>
#include <QQmlApplicationEngine>
#include <QSettings>
#include <QSaveFile>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <cstdio>
#include <deque>
#include <iostream>
#include <mutex>
#include <private/qhighdpiscaling_p.h>
#include <qpa/qwindowsysteminterface.h>
#include <string>
#include <thread>

namespace {

constexpr int maxPoints=10000;
constexpr int maxFrames=60;
constexpr double maxDuration=30000.;

struct Failure{QString message;};
[[noreturn]] void fail(const QString &message){throw Failure{message};}

struct Sample{QPointF at;double pressure;};

QString allowed(const QStringList &names){return names.join(QStringLiteral(", "));}

// Misspelled fields must not pass silently: a test would check less than it says.
void onlyFields(const QJsonObject &command,QStringList fields){
    fields<<QStringLiteral("do")<<QStringLiteral("id")<<QStringLiteral("note");
    for(auto it=command.begin();it!=command.end();++it)
        if(!fields.contains(it.key()))fail(QStringLiteral("unknown field `%1`; use %2").arg(it.key(),allowed(fields)));
}
double number(const QJsonObject &command,const char *name,double fallback,double low,double high){
    const auto value=command.value(QLatin1String(name));
    if(value.isUndefined())return fallback;
    const auto result=value.toDouble(qQNaN());
    if(!(result>=low&&result<=high))fail(QStringLiteral("`%1` must be between %2 and %3").arg(QLatin1String(name)).arg(low).arg(high));
    return result;
}
QString text(const QJsonObject &command,const char *name){
    const auto value=command.value(QLatin1String(name));
    if(!value.isString()||value.toString().isEmpty())fail(QStringLiteral("`%1` must be a non-empty string").arg(QLatin1String(name)));
    return value.toString();
}
QPointF point(const QJsonValue &value){
    const auto pair=value.toArray();
    if(pair.size()<2||!pair[0].isDouble()||!pair[1].isDouble())fail(QStringLiteral("a point is [x, y] in window coordinates"));
    return {pair[0].toDouble(),pair[1].toDouble()};
}
QVector<Sample> samples(const QJsonValue &value,double pressure){
    const auto list=value.toArray();
    if(list.isEmpty()||list.size()>maxPoints)fail(QStringLiteral("`points` needs 1 to %1 points: [[x, y], [x, y, pressure], ...]").arg(maxPoints));
    QVector<Sample> result;
    for(const auto &item:list){
        const auto own=item.toArray().size()>2?item.toArray()[2].toDouble(-1):pressure;
        if(own<0||own>1)fail(QStringLiteral("pressure is between 0 and 1"));
        result.append({point(item),own});
    }
    return result;
}
// Straight segments between the given points, dense enough to look like a hand.
QVector<Sample> densify(const QVector<Sample> &given,int perSegment){
    QVector<Sample> result{given.first()};
    for(qsizetype i=1;i<given.size();++i)for(int step=1;step<=perSegment;++step){
        const auto t=double(step)/perSegment;
        const auto &a=given[i-1],&b=given[i];
        result.append({a.at+(b.at-a.at)*t,a.pressure+(b.pressure-a.pressure)*t});
    }
    return result;
}
QKeyCombination combination(const QString &name){
    static const QHash<QString,Qt::KeyboardModifier> modifiers{
        {QStringLiteral("Ctrl"),Qt::ControlModifier},{QStringLiteral("Shift"),Qt::ShiftModifier},{QStringLiteral("Alt"),Qt::AltModifier}};
    const auto sequence=QKeySequence::fromString(name,QKeySequence::PortableText);
    if(sequence.count()!=1||sequence[0].key()==Qt::Key_unknown||sequence[0].key()==Qt::Key(0))
        fail(QStringLiteral("unknown key `%1`; use names such as Ctrl+Z, Escape or Space").arg(name));
    return sequence[0];
}
Qt::KeyboardModifiers held(const QJsonObject &command){
    Qt::KeyboardModifiers result;
    for(const auto &item:command.value(QStringLiteral("modifiers")).toArray()){
        const auto name=item.toString();
        if(name==QStringLiteral("Ctrl"))result|=Qt::ControlModifier;
        else if(name==QStringLiteral("Shift"))result|=Qt::ShiftModifier;
        else if(name==QStringLiteral("Alt"))result|=Qt::AltModifier;
        else fail(QStringLiteral("modifiers are Ctrl, Shift and Alt"));
    }
    return result;
}

QJsonValue at(const QJsonValue &root,const QString &path){
    QJsonValue value=root;
    for(const auto &part:path.split('.')){
        bool index=false;
        const auto i=part.toInt(&index);
        if(value.isArray()&&index){
            const auto list=value.toArray();
            value=list.at(i<0?list.size()+i:i);
        }else value=value.toObject().value(part);
    }
    return value;
}
QString shown(const QJsonValue &value){
    if(value.isUndefined())return QStringLiteral("nothing");
    const auto wrapped=QJsonDocument(QJsonArray{value}).toJson(QJsonDocument::Compact);
    return QString::fromUtf8(wrapped.mid(1,wrapped.size()-2)).left(400);
}
bool matches(const QJsonValue &actual,const QJsonValue &wanted){
    const auto rule=wanted.toObject();
    const auto known={QStringLiteral("at_least"),QStringLiteral("at_most"),QStringLiteral("near"),QStringLiteral("within"),
                      QStringLiteral("not"),QStringLiteral("contains")};
    const bool isRule=wanted.isObject()&&std::any_of(known.begin(),known.end(),[&](const QString &k){return rule.contains(k);});
    if(!isRule)return actual==wanted;
    for(const auto &key:rule.keys())
        if(std::find(known.begin(),known.end(),key)==known.end())fail(QStringLiteral("unknown expectation `%1`").arg(key));
    if(rule.contains(QStringLiteral("within"))&&!rule.contains(QStringLiteral("near")))fail(QStringLiteral("`within` belongs to `near`"));
    bool ok=true;
    if(rule.contains(QStringLiteral("at_least")))ok&=actual.isDouble()&&actual.toDouble()>=rule.value(QStringLiteral("at_least")).toDouble();
    if(rule.contains(QStringLiteral("at_most")))ok&=actual.isDouble()&&actual.toDouble()<=rule.value(QStringLiteral("at_most")).toDouble();
    if(rule.contains(QStringLiteral("near")))
        ok&=actual.isDouble()&&std::abs(actual.toDouble()-rule.value(QStringLiteral("near")).toDouble())<=rule.value(QStringLiteral("within")).toDouble(.5);
    if(rule.contains(QStringLiteral("not")))ok&=actual!=rule.value(QStringLiteral("not"));
    if(rule.contains(QStringLiteral("contains"))){
        const auto item=rule.value(QStringLiteral("contains"));
        ok&=actual.isArray()?actual.toArray().contains(item):actual.isString()&&actual.toString().contains(item.toString());
    }
    return ok;
}

class Control{
public:
    Control(SystemAppearance &appearance,QSize size,const QString &artifacts):m_artifacts(artifacts){
        if(!m_scratch.isValid())fail(m_scratch.errorString());
        // Nothing of the person's own settings, recent files or notebooks.
        QStandardPaths::setTestModeEnabled(true);
        QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,m_scratch.path());
        if(m_artifacts.isEmpty())m_artifacts=m_scratch.filePath(QStringLiteral("artifacts"));
        if(!QDir().mkpath(m_artifacts))fail(QStringLiteral("cannot create %1").arg(m_artifacts));
        if(!loadShell(m_engine,appearance))fail(QStringLiteral("the application shell did not load"));
        m_window=qobject_cast<QQuickWindow *>(m_engine.rootObjects().constFirst());
        m_canvas=m_engine.rootObjects().constFirst()->findChild<CanvasItem *>(QStringLiteral("canvasSurface"));
        if(!m_window||!m_canvas)fail(QStringLiteral("the canvas surface is missing"));
        QObject::connect(m_window,&QQuickWindow::afterRendering,m_window,[this]{++m_frames;},Qt::DirectConnection);
        m_window->resize(size);
        m_window->show();
        m_window->requestActivate();
        QWindowSystemInterface::registerInputDevice(&m_pen);
        QWindowSystemInterface::registerInputDevice(&m_touch);
        m_canvas->enablePaletteDrawingDefaults();
        open({});
        settle();
        // Away from every control, where no tooltip appears.
        const QPointF middle(size.width()/2.,size.height()/2.);
        mouseEvent(middle,Qt::NoButton,Qt::NoButton,QEvent::MouseMove,Qt::NoModifier);
        settle();
    }

    // Files named by a scenario are relative to it.
    void setBase(const QDir &base){m_base=base;}

    QJsonObject run(const QJsonObject &command){
        const auto name=text(command,"do");
        QJsonObject result;
        if(name==QStringLiteral("open")){onlyFields(command,{"copy_of"});open(command.value(QStringLiteral("copy_of")).toString());}
        else if(name==QStringLiteral("tool")){
            onlyFields(command,{"tool"});
            const auto id=text(command,"tool");
            const auto tools=m_canvas->tools();
            if(std::none_of(tools.begin(),tools.end(),[&](const QVariant &tool){return tool.toMap().value(QStringLiteral("id"))==id;}))
                fail(QStringLiteral("no tool `%1`; `tools` lists them").arg(id));
            m_canvas->setTool(id);
        }
        else if(name==QStringLiteral("parameter")){
            onlyFields(command,{"tool","key","value"});
            if(!m_canvas->setParameter(text(command,"tool"),text(command,"key"),command.value(QStringLiteral("value")).toVariant()))
                fail(QStringLiteral("rejected: %1").arg(m_canvas->error()));
        }
        else if(name==QStringLiteral("pen"))pen(command,result);
        else if(name==QStringLiteral("mouse"))mouse(command,result);
        else if(name==QStringLiteral("touch"))touch(command,result);
        else if(name==QStringLiteral("key"))key(command);
        else if(name==QStringLiteral("type"))type(command);
        else if(name==QStringLiteral("click"))click(command);
        else if(name==QStringLiteral("wait")){onlyFields(command,{"ms"});spin(number(command,"ms",0,0,maxDuration));}
        else if(name==QStringLiteral("screenshot")){onlyFields(command,{"name"});result=capture(command.value(QStringLiteral("name")).toString());}
        else if(name==QStringLiteral("state")){onlyFields(command,{});settle();return {{"state",m_canvas->visibleState()}};}
        else if(name==QStringLiteral("tools")){onlyFields(command,{});return {{"tools",tools()}};}
        else if(name==QStringLiteral("controls")){onlyFields(command,{});settle();return {{"controls",controls()}};}
        else if(name==QStringLiteral("expect")){expect(command);return {};}
        else fail(QStringLiteral("unknown command `%1`; use open, tool, parameter, pen, mouse, touch, key, type, click, wait, "
                                 "screenshot, state, tools, controls or expect").arg(name));
        if(!settle())result[QStringLiteral("still_animating")]=true;
        return result;
    }

private:
    void open(const QString &source){
        const auto path=m_scratch.filePath(QStringLiteral("notebook-%1.canvas").arg(++m_notebooks));
        if(!source.isEmpty()){
            const auto absolute=m_base.absoluteFilePath(source);
            if(!canvas_notebook_snapshot_to(absolute.toUtf8().constData(),path.toUtf8().constData())){
                auto *reason=canvas_take_error();
                const auto why=QString::fromUtf8(reason?reason:"unreadable notebook");
                if(reason)canvas_free_string(reason);
                fail(QStringLiteral("cannot copy %1: %2").arg(absolute,why));
            }
        }
        if(!m_canvas->open(QUrl::fromLocalFile(path)))fail(QStringLiteral("cannot open the notebook: %1").arg(m_canvas->error()));
    }

    void spin(double ms){
        QElapsedTimer timer;timer.start();
        do QCoreApplication::processEvents(QEventLoop::AllEvents,5);
        while(timer.elapsed()<ms);
    }
    // Idle means two quiet periods without a rendered frame or a running import
    // or export. A blinking cursor never gets there, so there is a limit.
    bool settle(){
        QElapsedTimer timer;timer.start();
        for(int quiet=0;quiet<2;){
            const auto before=m_frames.load();
            spin(40);
            quiet=m_frames.load()==before&&!m_canvas->fileImportBusy()&&!m_canvas->pageExportBusy()?quiet+1:0;
            if(timer.elapsed()>4000)return quiet>0;
        }
        return true;
    }

    // Moves between press and release, spread over the duration so that the
    // application previews the gesture as it would for a hand.
    template<typename Move>
    void travel(qsizetype count,const QJsonObject &command,QJsonObject &result,Move move){
        const auto duration=number(command,"duration_ms",120,0,maxDuration);
        const auto wanted=int(number(command,"frames",0,0,maxFrames));
        QJsonArray frames;
        for(qsizetype i=1;i<count;++i){
            move(i);
            m_stamp+=ulong(qMax(1.,duration/count));
            spin(duration/count);
            if(wanted&&i*wanted/(count-1)>(i-1)*wanted/(count-1))
                frames.append(capture(QStringLiteral("frame-%1-%2").arg(m_shots+1,3,10,QLatin1Char('0')).arg(frames.size()+1,2,10,QLatin1Char('0')),false));
        }
        spin(number(command,"hold_ms",0,0,maxDuration));
        if(wanted){++m_shots;result[QStringLiteral("frames")]=frames;}
    }

    void inside(const QPointF &p)const{
        if(!QRectF(QPointF(),QSizeF(m_window->size())).contains(p))
            fail(QStringLiteral("[%1, %2] is outside the %3x%4 window").arg(p.x()).arg(p.y()).arg(m_window->width()).arg(m_window->height()));
    }
    // The platform reports native pixels, which differ from window
    // coordinates on a scaled screen such as a tablet's.
    QPointF local(const QPointF &p)const{return QHighDpi::toNativeLocalPosition(p,m_window);}
    QPointF global(const QPointF &p)const{return QHighDpi::toNativeGlobalPosition(QPointF(m_window->mapToGlobal(QPoint(0,0)))+p,m_window);}

    void pen(const QJsonObject &command,QJsonObject &result){
        onlyFields(command,{"points","pressure","tilt","button","hover","duration_ms","hold_ms","frames","samples","modifiers"});
        const auto path=densify(samples(command.value(QStringLiteral("points")),number(command,"pressure",.6,0,1)),int(number(command,"samples",8,1,200)));
        for(const auto &sample:path)inside(sample.at);
        const auto tilt=command.contains(QStringLiteral("tilt"))?point(command.value(QStringLiteral("tilt"))):QPointF(15,20);
        const bool hover=command.value(QStringLiteral("hover")).toBool();
        const auto name=command.value(QStringLiteral("button")).toString();
        if(!name.isEmpty()&&name!=QStringLiteral("barrel"))fail(QStringLiteral("the pen `button` is barrel"));
        const Qt::MouseButtons barrel=name.isEmpty()?Qt::NoButton:Qt::RightButton;
        const auto modifiers=held(command);
        const auto send=[&](const Sample &sample,Qt::MouseButtons buttons){
            QWindowSystemInterface::handleTabletEvent(m_window,m_stamp,&m_pen,local(sample.at),global(sample.at),buttons,
                buttons?sample.pressure:0.,tilt.x(),tilt.y(),0.,0.,0,modifiers);
            QWindowSystemInterface::flushWindowSystemEvents();
        };
        QWindowSystemInterface::handleTabletEnterLeaveProximityEvent(m_window,++m_stamp,&m_pen,true,local(path.first().at),global(path.first().at));
        send(path.first(),Qt::NoButton);
        // The barrel is pressed before the tip lands and released after it lifts.
        const auto contact=hover?barrel:barrel|Qt::LeftButton;
        if(barrel)send({path.first().at,0.},barrel);
        if(!hover)send(path.first(),contact);
        travel(path.size(),command,result,[&](qsizetype i){send(path[i],contact);});
        if(!hover&&barrel)send({path.last().at,0.},barrel);
        if(contact)send(path.last(),Qt::NoButton);
        if(!hover)QWindowSystemInterface::handleTabletEnterLeaveProximityEvent(m_window,++m_stamp,&m_pen,false,local(path.last().at),global(path.last().at));
        QWindowSystemInterface::flushWindowSystemEvents();
    }

    void mouseEvent(const QPointF &p,Qt::MouseButtons buttons,Qt::MouseButton button,QEvent::Type type,Qt::KeyboardModifiers modifiers){
        QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
            m_window,++m_stamp,local(p),global(p),buttons,button,type,modifiers);
    }
    void mouse(const QJsonObject &command,QJsonObject &result){
        onlyFields(command,{"points","button","hover","duration_ms","hold_ms","frames","samples","modifiers"});
        const auto path=densify(samples(command.value(QStringLiteral("points")),1),int(number(command,"samples",8,1,200)));
        for(const auto &sample:path)inside(sample.at);
        const auto name=command.value(QStringLiteral("button")).toString(QStringLiteral("left"));
        const QHash<QString,Qt::MouseButton> buttons{{QStringLiteral("left"),Qt::LeftButton},{QStringLiteral("middle"),Qt::MiddleButton},{QStringLiteral("right"),Qt::RightButton}};
        if(!buttons.contains(name))fail(QStringLiteral("the mouse `button` is left, middle or right"));
        const auto button=buttons.value(name);
        const auto modifiers=held(command);
        const bool hover=command.value(QStringLiteral("hover")).toBool();
        mouseEvent(path.first().at,Qt::NoButton,Qt::NoButton,QEvent::MouseMove,modifiers);
        if(!hover)mouseEvent(path.first().at,button,button,QEvent::MouseButtonPress,modifiers);
        travel(path.size(),command,result,[&](qsizetype i){
            mouseEvent(path[i].at,hover?Qt::NoButton:button,Qt::NoButton,QEvent::MouseMove,modifiers);
        });
        if(!hover)mouseEvent(path.last().at,Qt::NoButton,button,QEvent::MouseButtonRelease,modifiers);
    }

    void touch(const QJsonObject &command,QJsonObject &result){
        onlyFields(command,{"fingers","duration_ms","hold_ms","frames","samples"});
        const auto list=command.value(QStringLiteral("fingers")).toArray();
        if(list.isEmpty()||list.size()>5)fail(QStringLiteral("`fingers` needs 1 to 5 paths: [[[x, y], ...], ...]"));
        QVector<QVector<Sample>> paths;
        for(const auto &finger:list){
            auto path=samples(finger,1);
            if(!paths.isEmpty()&&path.size()!=list[0].toArray().size())fail(QStringLiteral("every finger needs the same number of points"));
            path=densify(path,int(number(command,"samples",8,1,200)));
            for(const auto &sample:path)inside(sample.at);
            paths.append(path);
        }
        const auto send=[&](qsizetype i,QEventPoint::State state){
            QList<QWindowSystemInterface::TouchPoint> contacts;
            for(qsizetype finger=0;finger<paths.size();++finger){
                const auto p=paths[finger][i].at;
                QWindowSystemInterface::TouchPoint contact;
                contact.id=int(finger)+1;
                contact.state=state;
                contact.area={global(p)-QPointF(5,5),QSizeF(10,10)};
                contact.normalPosition={p.x()/m_window->width(),p.y()/m_window->height()};
                contact.pressure=state==QEventPoint::State::Released?0.:1.;
                contacts.append(contact);
            }
            QWindowSystemInterface::handleTouchEvent<QWindowSystemInterface::SynchronousDelivery>(m_window,++m_stamp,&m_touch,contacts);
        };
        send(0,QEventPoint::State::Pressed);
        travel(paths[0].size(),command,result,[&](qsizetype i){send(i,QEventPoint::State::Updated);});
        send(paths[0].size()-1,QEventPoint::State::Released);
    }

    void keyEvent(QEvent::Type type,int code,Qt::KeyboardModifiers modifiers,const QString &characters={}){
        QWindowSystemInterface::handleKeyEvent<QWindowSystemInterface::SynchronousDelivery>(m_window,++m_stamp,type,code,modifiers,characters);
    }
    void key(const QJsonObject &command){
        onlyFields(command,{"key","press"});
        const auto press=command.value(QStringLiteral("press")).toString(QStringLiteral("tap"));
        if(press!=QStringLiteral("tap")&&press!=QStringLiteral("down")&&press!=QStringLiteral("up"))fail(QStringLiteral("`press` is tap, down or up"));
        const auto combined=combination(text(command,"key"));
        if(press!=QStringLiteral("up"))keyEvent(QEvent::KeyPress,combined.key(),combined.keyboardModifiers());
        if(press!=QStringLiteral("down"))keyEvent(QEvent::KeyRelease,combined.key(),combined.keyboardModifiers());
    }
    void type(const QJsonObject &command){
        onlyFields(command,{"text"});
        for(const auto c:text(command,"text")){
            const auto code=c==QLatin1Char('\n')?int(Qt::Key_Return):int(c.toUpper().unicode());
            keyEvent(QEvent::KeyPress,code,Qt::NoModifier,c==QLatin1Char('\n')?QStringLiteral("\r"):QString(c));
            keyEvent(QEvent::KeyRelease,code,Qt::NoModifier);
        }
    }

    // Delegates are visual children, not always QObject descendants.
    template<typename Visit>
    static void visible(QQuickItem *item,Visit visit){
        if(!item->isVisible()||item->opacity()<=0)return;
        visit(item);
        for(auto *child:item->childItems())visible(child,visit);
    }
    void click(const QJsonObject &command){
        onlyFields(command,{"control","at","button","with","hold_ms"});
        QPointF where;
        if(command.contains(QStringLiteral("at")))where=point(command.value(QStringLiteral("at")));
        else{
            const auto name=text(command,"control");
            QVector<QQuickItem *> found;
            visible(m_window->contentItem(),[&](QQuickItem *item){if(item->objectName()==name)found.append(item);});
            if(found.isEmpty())fail(QStringLiteral("no visible control `%1`; `controls` lists them").arg(name));
            if(found.size()>1)fail(QStringLiteral("%1 visible controls are named `%2`; click a point with `at`").arg(found.size()).arg(name));
            if(!found.first()->isEnabled())fail(QStringLiteral("`%1` is disabled").arg(name));
            where=found.first()->mapToScene(QPointF(found.first()->width()/2,found.first()->height()/2));
        }
        inside(where);
        // Clang reads braces around one array as a copy, not as a list of one.
        const auto listOf=[](const QJsonValue &item){QJsonArray list;list.append(item);return list;};
        const auto here=listOf(QJsonArray{where.x(),where.y()});
        QJsonObject ignored;
        const auto with=command.value(QStringLiteral("with")).toString(QStringLiteral("mouse"));
        const auto hold=number(command,"hold_ms",0,0,maxDuration);
        if(with==QStringLiteral("mouse"))mouse({{"points",here},{"button",command.value(QStringLiteral("button")).toString(QStringLiteral("left"))},{"hold_ms",hold}},ignored);
        else if(with==QStringLiteral("pen"))pen({{"points",here},{"hold_ms",hold}},ignored);
        else if(with==QStringLiteral("touch"))touch({{"fingers",listOf(here)},{"hold_ms",hold}},ignored);
        else fail(QStringLiteral("`with` is mouse, pen or touch"));
    }
    QJsonArray controls()const{
        QJsonArray result;
        visible(m_window->contentItem(),[&](QQuickItem *item){
            if(item->objectName().isEmpty()||item->width()<=0||item->height()<=0)return;
            const auto area=item->mapRectToScene(QRectF(0,0,item->width(),item->height()));
            if(!area.intersects(QRectF(QPointF(),QSizeF(m_window->size()))))return;
            QJsonObject entry{{"control",item->objectName()},{"area",QJsonArray{qRound(area.x()),qRound(area.y()),qRound(area.width()),qRound(area.height())}}};
            if(!item->isEnabled())entry[QStringLiteral("enabled")]=false;
            for(const auto *name:{"text","checked","value","currentText"}){
                const auto value=item->property(name);
                if(value.isValid()&&value.typeId()!=QMetaType::UnknownType&&!value.toString().isEmpty()&&value.toString()!=QStringLiteral("false"))
                    entry[QLatin1String(name)]=value.toString().left(120);
            }
            result.append(entry);
        });
        return result;
    }
    QJsonArray tools()const{
        QJsonArray result;
        for(const auto &item:m_canvas->tools()){
            const auto tool=item.toMap();
            result.append(QJsonObject{{"tool",tool.value(QStringLiteral("id")).toString()},{"name",tool.value(QStringLiteral("name"),tool.value(QStringLiteral("label"))).toString()}});
        }
        return result;
    }

    QJsonObject capture(QString name,bool wait=true){
        if(wait)settle();
        if(name.isEmpty())name=QStringLiteral("screenshot-%1").arg(++m_shots,3,10,QLatin1Char('0'));
        static const QRegularExpression safe(QStringLiteral("^[A-Za-z0-9][A-Za-z0-9 ._-]{0,80}$"));
        if(!safe.match(name).hasMatch())fail(QStringLiteral("a screenshot name has letters, digits, spaces, `.`, `_` and `-`"));
        const auto image=m_window->grabWindow();
        const auto path=QDir(m_artifacts).absoluteFilePath(name+QStringLiteral(".png"));
        if(image.isNull()||!image.save(path))fail(QStringLiteral("cannot capture the window to %1").arg(path));
        return {{"file",path},{"width",image.width()},{"height",image.height()}};
    }

    void expect(const QJsonObject &command){
        onlyFields(command,{"state"});
        const auto wanted=command.value(QStringLiteral("state")).toObject();
        if(wanted.isEmpty())fail(QStringLiteral("`expect` needs `state`: {\"objects.count\": 1}"));
        settle();
        const auto actual=m_canvas->visibleState();
        QStringList wrong;
        for(auto it=wanted.begin();it!=wanted.end();++it){
            const auto value=at(actual,it.key());
            if(!matches(value,it.value()))wrong<<QStringLiteral("%1 is %2, expected %3").arg(it.key(),shown(value),shown(it.value()));
        }
        if(wrong.isEmpty())return;
        // A lost key usually went to another control, or to no active window.
        const auto *focus=m_window->activeFocusItem();
        fail(QStringLiteral("%1 (window %2, keys go to %3)").arg(wrong.join(QStringLiteral("; ")),
            m_window->isActive()?QStringLiteral("active"):QStringLiteral("inactive"),
            !focus?QStringLiteral("nothing"):focus->objectName().isEmpty()?QString::fromLatin1(focus->metaObject()->className()):focus->objectName()));
    }

    QTemporaryDir m_scratch;
    QString m_artifacts;
    QDir m_base=QDir::current();
    QQmlApplicationEngine m_engine;
    QQuickWindow *m_window=nullptr;
    CanvasItem *m_canvas=nullptr;
    std::atomic<quint64> m_frames=0;
    ulong m_stamp=1000;
    int m_notebooks=0,m_shots=0;
    QPointingDevice m_pen{QStringLiteral("Control pen"),7101,QInputDevice::DeviceType::Stylus,QPointingDevice::PointerType::Pen,
        QInputDevice::Capability::Position|QInputDevice::Capability::Pressure|QInputDevice::Capability::XTilt|
        QInputDevice::Capability::YTilt|QInputDevice::Capability::Hover,1,3,QString(),QPointingDeviceUniqueId::fromNumericId(7101)};
    QPointingDevice m_touch{QStringLiteral("Control touch"),7102,QInputDevice::DeviceType::TouchScreen,QPointingDevice::PointerType::Finger,
        QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,5,0};
};

QJsonObject parse(const QByteArray &bytes){
    QJsonParseError error;
    const auto document=QJsonDocument::fromJson(bytes,&error);
    if(error.error!=QJsonParseError::NoError)fail(QStringLiteral("invalid JSON at byte %1: %2").arg(error.offset).arg(error.errorString()));
    if(!document.isObject())fail(QStringLiteral("expected a JSON object"));
    return document.object();
}

int serve(Control &control){
    std::mutex mutex;
    std::deque<QByteArray> lines;
    bool closed=false;
    std::thread reader([&]{
        const auto wake=[]{QMetaObject::invokeMethod(QCoreApplication::instance(),[]{},Qt::QueuedConnection);};
        for(std::string line;std::getline(std::cin,line);wake()){
            const std::lock_guard lock(mutex);
            lines.push_back(QByteArray::fromStdString(line));
        }
        {const std::lock_guard lock(mutex);closed=true;}
        wake();
    });
    const auto answer=[](const QJsonObject &value){
        const auto bytes=QJsonDocument(value).toJson(QJsonDocument::Compact);
        std::fwrite(bytes.constData(),1,size_t(bytes.size()),stdout);
        std::fputc('\n',stdout);std::fflush(stdout);
    };
    answer({{"ready",true},{"protocol",1},{"build",QString::fromLatin1(canvas_build::revision())}});
    // One command at a time: executing from an event handler would let a
    // command run inside the event loop of the one before it.
    for(;;){
        QByteArray line;
        {
            const std::lock_guard lock(mutex);
            if(!lines.empty()){line=lines.front();lines.pop_front();}
            else if(closed)break;
        }
        if(line.isNull()){QCoreApplication::processEvents(QEventLoop::WaitForMoreEvents);continue;}
        if(line.trimmed().isEmpty())continue;
        QJsonValue id(QJsonValue::Undefined);
        try{
            const auto command=parse(line);
            id=command.value(QStringLiteral("id"));
            auto result=control.run(command);
            result[QStringLiteral("ok")]=true;
            if(!id.isUndefined())result[QStringLiteral("id")]=id;
            answer(result);
        }catch(const Failure &failure){
            QJsonObject result{{"ok",false},{"error",failure.message}};
            if(!id.isUndefined())result[QStringLiteral("id")]=id;
            answer(result);
        }
    }
    reader.join();
    return 0;
}

int play(Control &control,const QString &path,const QJsonObject &scenario){
    const auto name=scenario.value(QStringLiteral("name")).toString(QFileInfo(path).completeBaseName());
    const auto steps=scenario.value(QStringLiteral("steps")).toArray();
    control.setBase(QFileInfo(path).absoluteDir());
    int checks=0;
    for(qsizetype i=0;i<steps.size();++i){
        const auto step=steps[i].toObject();
        const auto label=step.value(QStringLiteral("note")).toString(step.value(QStringLiteral("do")).toString());
        try{control.run(step);}
        catch(const Failure &failure){
            qWarning("scenario/%s: step %lld %s: FAIL: %s",qPrintable(name),static_cast<long long>(i+1),qPrintable(label),qPrintable(failure.message));
            try{
                const auto shot=control.run({{"do","screenshot"},{"name",name+QStringLiteral("-failed")}});
                const auto state=control.run({{"do","state"}});
                qWarning("%s\n%s",qPrintable(shot.value(QStringLiteral("file")).toString()),
                    QJsonDocument(state).toJson(QJsonDocument::Compact).constData());
            }catch(const Failure &){}
            return 6;
        }
        checks+=step.value(QStringLiteral("do"))==QStringLiteral("expect");
        qInfo("scenario/%s: step %lld %s: PASS",qPrintable(name),static_cast<long long>(i+1),qPrintable(label));
    }
    qInfo("scenario/%s: %d expectations met",qPrintable(name),checks);
    return 0;
}

QSize windowSize(const QStringList &args,const QJsonObject &scenario){
    const auto index=args.indexOf(QStringLiteral("--window"));
    const auto list=scenario.value(QStringLiteral("window")).toArray();
    const auto parts=index>=0?args.value(index+1).split('x'):QStringList{QString::number(list.isEmpty()?1280:list[0].toInt()),QString::number(list.isEmpty()?800:list.size()>1?list[1].toInt():0)};
    const QSize size(parts.value(0).toInt(),parts.value(1).toInt());
    if(size.width()<320||size.height()<240||size.width()>4096||size.height()>4096)fail(QStringLiteral("the window is 320x240 to 4096x4096"));
    return size;
}

QJsonObject load(const QString &path){
    QFile file(path);
    if(!file.open(QIODevice::ReadOnly)||file.size()>4*1024*1024)fail(QStringLiteral("cannot read the scenario %1").arg(path));
    const auto scenario=parse(file.readAll());
    for(const auto &key:scenario.keys())
        if(!QStringList{"version","name","description","window","steps"}.contains(key))fail(QStringLiteral("unknown scenario field `%1`").arg(key));
    if(scenario.value(QStringLiteral("version"))!=1)fail(QStringLiteral("the scenario needs \"version\": 1"));
    const auto steps=scenario.value(QStringLiteral("steps")).toArray();
    if(std::none_of(steps.begin(),steps.end(),[](const QJsonValue &step){return step.toObject().value(QStringLiteral("do"))==QStringLiteral("expect");}))
        fail(QStringLiteral("a scenario needs at least one `expect` step; without one it cannot fail"));
    return scenario;
}

} // namespace

std::optional<int> runCanvasControl(const QStringList &args,SystemAppearance &appearance){
    const auto scenarioIndex=args.indexOf(QStringLiteral("--scenario"));
    if(scenarioIndex<0&&!args.contains(QStringLiteral("--control")))return std::nullopt;
    const auto artifactIndex=args.indexOf(QStringLiteral("--artifacts"));
    const auto artifacts=artifactIndex>=0?args.value(artifactIndex+1):qEnvironmentVariable("CANVAS_RENDER_ARTIFACT_DIR");
    const auto path=scenarioIndex>=0?args.value(scenarioIndex+1):QString();
    int status=9;
    try{
        const auto scenario=scenarioIndex>=0?load(path):QJsonObject();
        Control control(appearance,windowSize(args,scenario),artifacts);
        status=scenarioIndex>=0?play(control,path,scenario):serve(control);
    }catch(const Failure &failure){
        qWarning("canvas control: %s",qPrintable(failure.message));
    }
    // Activity launchers cannot observe main()'s exit code. Publish the
    // same outcome atomically for every scenario, including setup failures.
    if(scenarioIndex>=0&&!artifacts.isEmpty()){
        QSaveFile result(QDir(artifacts).filePath(QStringLiteral("scenario.exit")));
        const auto bytes=QByteArray::number(status)+"\n";
        if(!QDir().mkpath(artifacts)||!result.open(QIODevice::WriteOnly)||
           result.write(bytes)!=bytes.size()||!result.commit()){
            qCritical("Cannot publish scenario outcome: %s",qPrintable(result.errorString()));
            return 9;
        }
    }
    return status;
}
