#pragma once
#include "canvas_app.h"
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QKeyEvent>
#include <QKeySequence>
#include <QMouseEvent>
#include <QTabletEvent>
#include <QPointingDevice>
#include <QSet>
#include <QString>

// Qt only translates physical input into namespaced activeSignals. The Rust
// router owns precedence, chord matching, edge detection and modes.
class InputAdapter {
public:
    InputAdapter()=default;
    InputAdapter(const InputAdapter&)=delete;
    InputAdapter& operator=(const InputAdapter&)=delete;
    ~InputAdapter(){ canvas_input_free(router); }
    static QJsonArray defaults(){
        char *raw=canvas_input_defaults();
        if(!raw) return {};
        const auto value=QJsonDocument::fromJson(QByteArray(raw)).array();
        canvas_free_string(raw);
        return value;
    }
    bool configure(const QJsonArray &profile){
        auto *next=canvas_input_new(QJsonDocument(profile).toJson(QJsonDocument::Compact).constData());
        if(!next) return false;
        canvas_input_free(router); router=next; reset(); return true;
    }
    void reset(){ keys.clear(); pointer.clear(); modifiers={}; cached=false; if(router) canvas_input_reset(router); }
    QString keyboard(QKeyEvent *e,bool down){
        modifiers=e->modifiers();
        const auto key=keyName(e->key());
        if(!key.isEmpty()) { if(down) keys.insert(key); else keys.remove(key); }
        return signalForKey(e->key());
    }
    static QString signalForKey(int key){
        if(key==Qt::Key_Control) return "mod.ctrl";
        if(key==Qt::Key_Shift) return "mod.shift";
        if(key==Qt::Key_Alt) return "mod.alt";
        if(key==Qt::Key_Meta) return "mod.meta";
        return keyName(key);
    }
    void mouse(QMouseEvent *e){
        device=e->pointingDevice()->type()==QInputDevice::DeviceType::TouchPad?"trackpad":"mouse"; modifiers=e->modifiers(); pointer.clear();
        if(e->buttons()&Qt::LeftButton) pointer.insert("mouse.left");
        if(e->buttons()&Qt::MiddleButton) pointer.insert("mouse.middle");
        if(e->buttons()&Qt::RightButton) pointer.insert("mouse.right");
        if(e->buttons()&Qt::BackButton) pointer.insert("mouse.back");
        if(e->buttons()&Qt::ForwardButton) pointer.insert("mouse.forward");
    }
    void pen(QTabletEvent *e){
        device="pen"; modifiers=e->modifiers(); pointer.clear();
        if(e->pointingDevice()->pointerType()==QPointingDevice::PointerType::Eraser) pointer.insert("stylus.inverted");
        if(e->buttons()&Qt::RightButton) pointer.insert("stylus.primary");
        if(e->buttons()&Qt::MiddleButton) pointer.insert("stylus.secondary");
        if(e->buttons()&Qt::LeftButton) pointer.insert("stylus.tip");
    }
    void touch(Qt::KeyboardModifiers mods){ device="touch"; modifiers=mods; pointer.clear(); }
    int touchTap(int phase,quint64 time,const QJsonArray &contacts){
        return router?canvas_input_touch_tap(router,phase,time,QJsonDocument(contacts).toJson(QJsonDocument::Compact).constData()):0;
    }
    void touchCommand(int count,Qt::KeyboardModifiers mods){
        touch(mods);pointer.insert(QString("touch.tap%1").arg(count));
    }
    void mouseHover(Qt::KeyboardModifiers mods){ device="mouse"; modifiers=mods; pointer.clear(); }
    QJsonObject route(const QString &tool,bool busy,bool reuse=true) const {
        if(!router) return {};
        if(reuse && cached && lastKeys==keys && lastPointer==pointer && lastModifiers==modifiers && lastDevice==device && lastTool==tool && lastBusy==busy) return lastResult;
        QJsonArray activeSignals;
        for(const auto &key:keys) activeSignals.append(key);
        for(const auto &key:pointer) activeSignals.append(key);
        if(modifiers&Qt::ControlModifier) activeSignals.append("mod.ctrl");
        if(modifiers&Qt::ShiftModifier) activeSignals.append("mod.shift");
        if(modifiers&Qt::AltModifier) activeSignals.append("mod.alt");
        if(modifiers&Qt::MetaModifier) activeSignals.append("mod.meta");
        const QJsonObject frame{{"device",device},{"signals",activeSignals},{"active_tool",tool},{"busy",busy}};
        char *raw=canvas_input_update(router,QJsonDocument(frame).toJson(QJsonDocument::Compact).constData());
        if(!raw) return {};
        const auto result=QJsonDocument::fromJson(QByteArray(raw)).object();
        canvas_free_string(raw);
        if(reuse && !result.isEmpty()) {
            lastKeys=keys;lastPointer=pointer;lastModifiers=modifiers;lastDevice=device;lastTool=tool;lastBusy=busy;
            lastResult=result;
            // Selection and command effects are one-shot, never replay cached edges.
            lastResult["effects"]=QJsonArray{};
            // A select/toggle may return a different tool than the supplied
            // active tool: recompute rather than caching a one-shot selection.
            cached=result.value("effects").toArray().isEmpty();
        } else cached=false;
        return result;
    }
private:
    static QString keyName(int key){
        if(key==Qt::Key_Control||key==Qt::Key_Shift||key==Qt::Key_Alt||key==Qt::Key_Meta) return {};
        if(key==Qt::Key_Space) return "key.space";
        if(key==Qt::Key_Return||key==Qt::Key_Enter) return "key.enter";
        if(key==Qt::Key_Escape) return "key.escape";
        if(key==Qt::Key_Delete) return "key.delete";
        if(key==Qt::Key_unknown) return {};
        const auto name=QKeySequence(key).toString(QKeySequence::PortableText).toLower();
        return name.isEmpty()?QString():"key."+name;
    }
    CanvasInputRouter *router=nullptr;
    QSet<QString> keys,pointer;
    Qt::KeyboardModifiers modifiers{};
    QString device="mouse";
    mutable bool cached=false,lastBusy=false;
    mutable QSet<QString> lastKeys,lastPointer;
    mutable Qt::KeyboardModifiers lastModifiers{};
    mutable QString lastDevice,lastTool;
    mutable QJsonObject lastResult;
};
