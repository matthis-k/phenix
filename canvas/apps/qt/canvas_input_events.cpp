#include "canvas_item.h"

// Native Qt events enter the shared gesture router here.

void CanvasItem::mousePressEvent(QMouseEvent *e) {
    if(m_diagnosticRecording)diagnosticMouse(e);
    if (!m_open || m_drawing || m_navigating || e->source()!=Qt::MouseEventNotSynthesized) { e->ignore(); return; }
    inputPrecision(1.);
    forceActiveFocus();
    m_input.mouse(e);
    const auto route=routeInput();
    const auto hold=route.value("hold").toArray();
    const QString button=mouseSignal(e->button());
    if(e->button()==Qt::LeftButton&&hasPointPresenter(route.value("tool").toString(m_tool))){e->ignore();return;}
    if (e->button()!=Qt::LeftButton && !hold.contains(button)) { if(e->button()==Qt::RightButton && showContext(e->position()))e->accept();else e->ignore(); return; }
    m_mouseButton=e->button();
    m_pointerDeviceId=e->pointingDevice()->systemId();
    begin(pointerSample(e->position(),1,e->timestamp()),route.value("tool").toString(m_tool),route.value("hold_input").toObject());
    if(e->button()==Qt::LeftButton&&m_drawing){
        m_penHoldSections=holdSettings(m_gesture.tool(),e->position());
        if(!m_penHoldSections.isEmpty()){
            m_penHoldOrigin=e->position();m_pointerSettingsMouse=true;
            if(!m_nativeReplay)m_penHold.start();
        }
    }
    e->accept();
}

void CanvasItem::mouseMoveEvent(QMouseEvent *e) {
    if(m_diagnosticRecording)diagnosticMouse(e);
    if (e->source()!=Qt::MouseEventNotSynthesized || m_navigating || (m_drawing && (m_tablet || m_touchDrawing || e->pointingDevice()->systemId()!=m_pointerDeviceId))) { e->ignore(); return; }
    if(m_pointerSettingsMouse&&QLineF(e->position(),m_penHoldOrigin).length()>5.)stopPenContext();
    m_input.mouse(e); routeInput();
    if (m_drawing && !m_tablet && !m_touchDrawing && m_mouseButton!=Qt::NoButton) { append(pointerSample(e->position(), 1, e->timestamp())); e->accept(); }
    else e->ignore();
}

void CanvasItem::mouseReleaseEvent(QMouseEvent *e) {
    if(m_diagnosticRecording)diagnosticMouse(e);
    if (e->source()!=Qt::MouseEventNotSynthesized || m_navigating || (m_drawing && (m_tablet || m_touchDrawing || e->pointingDevice()->systemId()!=m_pointerDeviceId))) { e->ignore(); return; }
    m_input.mouse(e); routeInput();
    if (m_drawing && !m_tablet && !m_touchDrawing && m_mouseButton!=Qt::NoButton && e->button()==m_mouseButton) { append(pointerSample(e->position(),1,e->timestamp())); finish(); e->accept(); }
    else e->ignore();
}

void CanvasItem::mouseUngrabEvent() { if (m_mouseButton!=Qt::NoButton) cancel(); }

void CanvasItem::hoverMoveEvent(QHoverEvent *e) {
    // Qt still delivers hover to the rest of the UI. Do not let its
    // integer mouse fallback overwrite a precise stylus position here.
    if(m_nativeBarrelBridge&&m_nativePenHoverActive)return;
    if(!hoverEligible(e->position(),mapToScene(e->position()))){clearHover();return;}
    inputPrecision(1.);
    m_penHoverValid=false;
    if(m_nativeBarrelBridge&&m_barrel.pressed())m_input.penHover(true,e->modifiers());
    else m_input.mouseHover(e->modifiers());
    hover(e->position(),routeInput().value("tool").toString(m_tool));
}

void CanvasItem::keyPressEvent(QKeyEvent *e) {
    if(m_diagnosticRecording)diagnosticKey(e);
    if (!m_open) { e->ignore(); return; }
    const bool contextKey=(e->key()==Qt::Key_Menu&&e->modifiers()==Qt::NoModifier)||
                          (e->key()==Qt::Key_F10&&e->modifiers()==Qt::ShiftModifier);
    if(contextKey&&!m_drawing&&!m_navigating){
        const auto context=object(canvas_keyboard_selection_context(m_tool.toUtf8().constData()));
        const auto sections=context.value("sections").toArray().toVariantList();
        if(!sections.isEmpty()){
            const auto at=context.value("position").toObject();
            const QPointF pos(std::clamp(at.value("x").toDouble(),0.,width()),
                              std::clamp(at.value("y").toDouble(),0.,height()));
            if(!e->isAutoRepeat())emit contextRequested(extensionContextSections(pos,true)+sections,pos);
            e->accept();
            return;
        }
    }
    if(e->key()==Qt::Key_E&&e->modifiers()==Qt::NoModifier&&m_penHoverValid&&!m_drawing&&!m_navigating){
        if(e->isAutoRepeat()||requestToolPopup(m_penHoverPosition)){e->accept();return;}
    }
    const auto signal=e->isAutoRepeat()?InputAdapter::signalForKey(e->key()):m_input.keyboard(e,true);
    const auto route=routeInput();
    e->setAccepted(route.value("consumed_signals").toArray().contains(QJsonValue(signal)));
}

void CanvasItem::keyReleaseEvent(QKeyEvent *e) {
    if(m_diagnosticRecording)diagnosticKey(e);
    if (!e->isAutoRepeat()) m_input.keyboard(e,false);
    routeInput(); e->ignore();
}

void CanvasItem::focusOutEvent(QFocusEvent *e) {
    cancel(); m_input.reset(); m_barrel.cancel(); m_pageSwipe.reset(); QQuickPaintedItem::focusOutEvent(e);
}

void CanvasItem::hoverLeaveEvent(QHoverEvent *) {
    if(!(m_nativeBarrelBridge&&m_nativePenHoverActive))clearHover();
}

void CanvasItem::touchEvent(QTouchEvent *e) {
    e->accept();
    QList<QPointF> points;
    QPointF release;
    QJsonArray contacts;
    for(const auto &point:e->points()){
        const bool released=point.state()==QEventPoint::State::Released;
        if(!released) points.append(point.position());
        else release=point.position();
        contacts.append(QJsonObject{{"id",point.id()},{"x",point.position().x()},{"y",point.position().y()},{"released",released}});
    }
    if(m_diagnosticRecording){
        QJsonArray raw;
        for(const auto &point:e->points()){
            raw.append(QJsonObject{{"id",point.id()},{"x",point.position().x()},{"y",point.position().y()},
                {"state",int(point.state())},{"pressure",point.pressure()}});
        }
        diagnosticEvent("touch",{{"phase",int(e->type())},{"source_ms",double(e->timestamp())},
            {"device",diagnosticDevice(e->pointingDevice())},{"modifiers",int(e->modifiers())},{"contacts",raw}});
    }
    handleTouch(e->type(),points,release,e->timestamp(),e->modifiers(),contacts);
}

void CanvasItem::handleTouch(QEvent::Type phase,const QList<QPointF> &points,QPointF release,
                 quint64 timestamp,Qt::KeyboardModifiers modifiers,const QJsonArray &nativeContacts) {
    const bool terminal=phase==QEvent::TouchEnd || phase==QEvent::TouchCancel;
    if(terminal||phase==QEvent::TouchBegin||points.size()!=2){endRotationGesture();endZoomGesture();}
    if(terminal||phase==QEvent::TouchBegin||points.size()>2)endPanGesture();
    m_touchContacts=!terminal;
    if(phase==QEvent::TouchBegin)m_touchBlocked=false;
    // A contact sequence ignored while another device owns the canvas
    // must stay ignored until every finger has lifted.
    if(m_tablet || (m_drawing && !m_touchDrawing))m_touchBlocked=true;
    if(m_touchBlocked || !m_open){
        m_pageSwipe.reset();
        m_input.touchTap(3,timestamp,{});
        if(terminal)m_touchBlocked=false;
        return;
    }
    // Real events retain Qt's stable contact IDs, including releases.
    // Synthetic single-contact/navigation smoke frames use index IDs.
    QJsonArray contacts=nativeContacts;
    if(contacts.isEmpty()){
        for(int i=0;i<points.size();++i)
            contacts.append(QJsonObject{{"id",i},{"x",points[i].x()},{"y",points[i].y()},{"released",false}});
        if(phase==QEvent::TouchEnd)
            contacts.append(QJsonObject{{"id",0},{"x",release.x()},{"y",release.y()},{"released",true}});
    }
    const int tap=m_input.touchTap(phase==QEvent::TouchBegin?0:phase==QEvent::TouchEnd?2:phase==QEvent::TouchCancel?3:1,timestamp,contacts);
    // Diagnostic playback uses the same legacy touch routing as a
    // recording; neither can silently acquire this page-only gesture.
    auto pageSwipe=PageSwipe::Outcome::Pass;
    if(m_threeFingerPageSwipe&&!m_diagnosticRecording&&!m_nativeReplay)
        pageSwipe=m_pageSwipe.update(phase,timestamp,contacts,width());
    else m_pageSwipe.reset();
    if(terminal || points.size()>1)m_hold.stop();
    if(tap>=2 && phase==QEvent::TouchEnd){
        if(m_touchDrawing)cancel();
        m_navigating=false;m_navCount=0;
        m_input.touchCommand(tap,modifiers);routeInput();
        m_input.touch(modifiers);routeInput(); // pulse release
        return;
    }
    if(pageSwipe!=PageSwipe::Outcome::Pass){
        if(m_touchDrawing)cancel();
        m_navigating=false;m_navCount=0;
        if((pageSwipe==PageSwipe::Outcome::Previous&&stepNotebookPage(-1))||
           (pageSwipe==PageSwipe::Outcome::Next&&turnNotebookPage(1,true)))emit notebookPageSwiped();
        return;
    }
    if(points.size()==1 && QLineF(points.first(),m_holdOrigin).length()>8){m_holdMoved=true;m_hold.stop();}
    if (phase==QEvent::TouchCancel) { if(m_touchDrawing)cancel();m_navigating=false;m_navCount=0;return; }
    if (m_drawing && !m_touchDrawing) return;
    if (m_touchDrawing) {
        if (phase==QEvent::TouchEnd && points.isEmpty()) {append(pointerSample(release,1,timestamp));finish();return;}
        if (points.size()!=1) cancel();
        else {append(pointerSample(points.first(),1,timestamp));return;}
    }
    if (phase==QEvent::TouchBegin && points.size()==1) {
        inputPrecision(1.5);
        forceActiveFocus();m_input.touch(modifiers);
        const auto route=routeInput();
        const auto tool=route.value("tool").toString(m_tool);
        m_holdOrigin=points.first();m_holdMoved=false;
        m_hold.start();
        if(fingerGesture(tool,points.first())&&pageAcceptsInput(points.first(),tool)){
            m_touchDrawing=true;
            begin(pointerSample(points.first(),1,timestamp),tool,route.value("hold_input").toObject());
            if(m_drawing)return;
            m_touchDrawing=false;
        }
    }
    if(points.isEmpty()||points.size()>2){m_navigating=false;m_navCount=0;return;}
    const int count=int(points.size());
    const QPointF center=count==1?points.first():(points[0]+points[1])/2;
    const double span=count==1?1.:QLineF(points[0],points[1]).length();
    // Sort by stable contact identity, never by event list order.
    QList<qint64> ids;
    QPointF first,second;
    if(count==2){
        for(const auto &value:contacts){
            const auto c=value.toObject();
            if(c.value("released").toBool())continue;
            const auto id=c.value("id").toInteger();
            const QPointF at(c.value("x").toDouble(),c.value("y").toDouble());
            if(ids.isEmpty()){ids.append(id);first=at;}
            else if(id<ids.first()){ids.prepend(id);second=first;first=at;}
            else{ids.append(id);second=at;}
        }
        if(ids.size()!=2||ids[0]==ids[1]||span<1.){m_navCount=0;endRotationGesture();endZoomGesture();return;}
    }
    const double angle=count==2?std::atan2(second.y()-first.y(),second.x()-first.x()):0.;
    if(!m_navigating||m_navCount!=count||m_navIds!=ids){
        m_navigating=true;m_navCount=count;m_navCenter=center;m_navSpan=span;m_navBase=m_view;
        m_navIds=ids;m_navRotationAcquired=false;m_navZoomAcquired=false;
        m_navSampleTime=timestamp;m_navLastSpan=span;m_navLastAngle=angle;m_navLastCenter=center;m_navRawRotation=m_navTwistOffset=0.;
        endRotationGesture();endZoomGesture();endPanGesture();
        if(count==2&&!terminal)showZoomGesture(center,span/2.,false);
        return;
    }
    // Accumulate against gesture start, never the displayed angle.
    // The tap recognizer gates camera motion.
    constexpr double pi=3.14159265358979323846;
    const auto dt=timestamp>m_navSampleTime?timestamp-m_navSampleTime:0;
    const double angularDelta=std::remainder(angle-m_navLastAngle,2.*pi);
    const double rotationSpeed=canvas_zoom::speed(angularDelta,dt);
    const double zoomSpeed=canvas_zoom::speed(std::log(span/m_navLastSpan),dt);
    const auto motion=center-m_navLastCenter;
    const QPointF panSpeed(canvas_zoom::speed(motion.x(),dt),canvas_zoom::speed(motion.y(),dt));
    m_navRawRotation+=angularDelta;
    m_navSampleTime=timestamp;m_navLastSpan=span;m_navLastAngle=angle;m_navLastCenter=center;
    // A pinch always twists a little. The page turns only after a clear
    // twist and starts from its current angle, without catching up.
    if(tap==1)m_navTwistOffset=m_navRawRotation; // Withheld until the tap is ruled out.
    else if(count==2&&m_rotationEnabled&&!m_navRotationAcquired&&std::abs(m_navRawRotation)>canvas_zoom::twistThreshold){
        m_navRotationAcquired=true;
        const double withheld=m_navTwistOffset*m_navRawRotation>0.?std::abs(m_navTwistOffset):0.;
        m_navTwistOffset=std::copysign(std::min(std::abs(m_navRawRotation),std::max(canvas_zoom::twistThreshold,withheld)),m_navRawRotation);
        // The stop where the page rests must not catch the turn that leaves it.
        const auto base=m_navBase.value("rotation").toDouble();
        const auto rest=std::round(base/canvas_zoom::rotationStep)*canvas_zoom::rotationStep;
        m_rotationMagnet.leave(rest,base);
    }
    const bool turning=count==2&&m_rotationEnabled&&m_navRotationAcquired;
    double rotation=turning?m_navRawRotation-m_navTwistOffset:0.;
    if(turning&&tap!=1&&!terminal){
        const auto baseRotation=m_navBase.value("rotation").toDouble();
        rotation=magneticRotation(baseRotation+rotation,rotationSpeed)-baseRotation;
    }
    // Small stationary movements must not pan/zoom before a tap
    // resolves. Once disqualified, use the original navigation anchor.
    if(tap!=1){
        m_pageSwipe.viewportMoved();
        double factor=span/m_navSpan;
        if(count==2&&!terminal){
            const auto start=m_navBase.value("scale").toDouble(1.);
            const auto raw=std::clamp(start*factor,.01,100.);
            // Do not arm zoom during pure pan, but keep it armed after
            // real pinch motion, including a return to the start scale.
            if(std::abs(std::log(factor))>=.012)m_navZoomAcquired=true;
            factor=m_zoomMagnet.apply(raw,zoomSnapAllowed()&&m_navZoomAcquired,zoomSpeed)/start;
            // The guide stays with the page while its position is held.
            const auto target=touchPanTarget(center,factor,rotation,panSpeed);
            if(turning)showRotationGesture(target,m_navBase.value("rotation").toDouble());
            if(navigate(m_navBase,m_navCenter,target,factor,true,rotation))
                showZoomGesture(target,m_navSpan/2.*viewScale()/start,m_navZoomAcquired);
        }else navigate(m_navBase,m_navCenter,touchPanTarget(center,factor,rotation,panSpeed),factor,true,rotation);
    }else if(count==2&&!terminal){
        // The tap recognizer can withhold camera motion on small drags.
        showZoomGesture(center,m_navSpan/2.,false);
    }
}

void CanvasItem::touchUngrabEvent() { if (m_touchDrawing) cancel(); endRotationGesture(); endZoomGesture(); endPanGesture(); m_input.touchTap(3,0,{});m_navigating = false; m_touchContacts=false; m_touchBlocked=false; m_pageSwipe.reset(); }

void CanvasItem::wheelEvent(QWheelEvent *e) {
    if(m_diagnosticRecording)diagnosticEvent("wheel",{{"source_ms",double(e->timestamp())},
        {"x",e->position().x()},{"y",e->position().y()},{"pixel_x",e->pixelDelta().x()},{"pixel_y",e->pixelDelta().y()},
        {"angle_x",e->angleDelta().x()},{"angle_y",e->angleDelta().y()},{"modifiers",int(e->modifiers())},
        {"phase",int(e->phase())},{"inverted",e->inverted()}});
    if (m_drawing || m_navigating || !m_open) { e->ignore(); return; }
    const auto pixels=e->pixelDelta();
    const auto pivot=e->position();
    if(!pixels.isNull() && !(e->modifiers()&Qt::ControlModifier))
        incrementalPan(pivot,QPointF(pixels),e->timestamp());
    else {
        const double delta=pixels.isNull()?e->angleDelta().y():pixels.y()*3.;
        if(delta!=0.)incrementalZoom(pivot,std::pow(1.0015,delta),ZoomInput::Wheel,e->timestamp());
    }
    e->accept();
}

// Qt Quick accepts a pen press anywhere in a popup without handing it to
// the controls inside. They do take a mouse press, so a pen contact that
// starts on a popup is replayed as one, and never draws on the page below.
bool CanvasItem::popupPen(QTabletEvent *e) {
    const auto device=e->pointingDevice()->systemId();
    const auto send=[&](QEvent::Type type,Qt::MouseButton button,Qt::MouseButtons buttons){
        QMouseEvent mouse(type,e->position(),e->position(),e->globalPosition(),button,buttons,
            e->modifiers(),Qt::MouseEventSynthesizedByApplication);
        mouse.setTimestamp(e->timestamp());
        QCoreApplication::sendEvent(m_window.data(),&mouse);
        e->accept();
    };
    if(m_popupPenDevice){
        if(device!=*m_popupPenDevice)return false;
        if(e->type()==QEvent::TabletMove&&e->buttons()&Qt::LeftButton){
            send(QEvent::MouseMove,Qt::NoButton,Qt::LeftButton);return true;
        }
        m_popupPenDevice.reset();
        if(e->type()==QEvent::TabletPress)return false;
        send(QEvent::MouseButtonRelease,Qt::LeftButton,Qt::NoButton);
        return true;
    }
    if(e->type()!=QEvent::TabletPress||e->button()!=Qt::LeftButton||m_tablet||m_drawing||!overPopup(e->position()))return false;
    m_popupPenDevice=device;
    send(QEvent::MouseButtonPress,Qt::LeftButton,Qt::LeftButton);
    return true;
}

bool CanvasItem::overPopup(QPointF scene) const {
    for(const auto *layer:m_window->contentItem()->childItems()){
        if(!layer->inherits("QQuickOverlay")||!layer->isVisible())continue;
        for(const auto *popup:layer->childItems())
            // A tooltip only informs. Drawing continues under it.
            if(popup->isVisible()&&popup->isEnabled()&&!(popup->parent()&&popup->parent()->inherits("QQuickToolTip"))&&
               popup->contains(popup->mapFromScene(scene)))return true;
    }
    return false;
}

bool CanvasItem::eventFilter(QObject *watched, QEvent *event) {
    if (watched != m_window.data()) return false;
    if((event->type()==QEvent::KeyRelease||event->type()==QEvent::KeyPress)&&m_acceptTabDown){
        auto *key=static_cast<QKeyEvent*>(event);
        if(key->key()==Qt::Key_Tab&&(event->type()==QEvent::KeyRelease||key->isAutoRepeat())){
            if(event->type()==QEvent::KeyRelease&&!key->isAutoRepeat()){
                m_acceptTabDown=false;
                if(m_diagnosticRecording)diagnosticKey(key);
            }
            key->accept();return true;
        }
    }
    // Tab is focus navigation when the drawing surface has no
    // actionable adjustment. Only a focused, idle canvas may take it.
    if(event->type()==QEvent::KeyPress&&hasActiveFocus()&&isEnabled()&&
       m_open&&!m_drawing&&!m_navigating){
        auto *key=static_cast<QKeyEvent*>(event);
        const auto accept=m_interaction.value("accept_adjustment");
        if(key->key()==Qt::Key_Tab&&key->modifiers()==Qt::NoModifier&&
           accept.isValid()&&!accept.isNull()){
            if(m_diagnosticRecording)diagnosticKey(key);
            if(!key->isAutoRepeat()){
                m_acceptTabDown=true;
                action(m_tool,accept);
            }
            key->accept();
            return true;
        }
    }
    if(m_diagnosticRecording){
        if(event->type()==QEvent::TabletPress||event->type()==QEvent::TabletMove||event->type()==QEvent::TabletRelease){
            const auto *e=static_cast<QTabletEvent*>(event);
            const auto pos=mapFromScene(e->position());
            diagnosticEvent("tablet",{{"phase",int(e->type())},{"source_ms",double(e->timestamp())},
                {"device",diagnosticDevice(e->pointingDevice())},{"x",pos.x()},{"y",pos.y()},
                {"pressure",e->pressure()},{"x_tilt",e->xTilt()},{"y_tilt",e->yTilt()},
                {"rotation",e->rotation()},{"buttons",int(e->buttons())},{"button",int(e->button())},
                {"modifiers",int(e->modifiers())},{"pointer_type",int(e->pointingDevice()->pointerType())},
                {"capabilities",int(e->pointingDevice()->capabilities())},
                {"over_chrome",overInputExclusion(e->position())},{"enabled",isEnabled()}});
        }else if(event->type()==QEvent::NativeGesture){
            const auto *e=static_cast<QNativeGestureEvent*>(event);
            const auto pos=mapFromScene(e->position());
            diagnosticEvent("native_gesture",{{"source_ms",double(e->timestamp())},{"gesture",int(e->gestureType())},
                {"x",pos.x()},{"y",pos.y()},{"value",e->value()},{"dx",e->delta().x()},{"dy",e->delta().y()}});
        }
    }
    if (event->type() == QEvent::WindowDeactivate) { cancel(); m_input.reset(); m_uiTabletDevice.reset();m_popupPenDevice.reset();m_contextPenDevice.reset();m_frontendPenTap.reset(); m_barrel.cancel();m_penHoverValid=false;m_nativePenHoverActive=false;m_acceptTabDown=false;return false; }
    const bool tabletEvent=event->type()==QEvent::TabletPress||event->type()==QEvent::TabletMove||event->type()==QEvent::TabletRelease;
    const auto tabletDevice=tabletEvent?static_cast<QTabletEvent*>(event)->pointingDevice()->systemId():-1;
    const bool consumedContact=tabletEvent&&((m_contextPenDevice&&tabletDevice==*m_contextPenDevice)||
        (m_frontendPenTap&&tabletDevice==m_frontendPenTap->device));
    if(tabletEvent&&!consumedContact&&popupPen(static_cast<QTabletEvent*>(event)))return true;
    if (!isEnabled()&&!consumedContact) {
        if(m_drawing)cancel();
        m_barrel.cancel();
        return false;
    }
    if(event->type()==QEvent::NativeGesture) {
        auto *e=static_cast<QNativeGestureEvent *>(event);
        const auto pos=mapFromScene(e->position());
        if(!m_open||m_drawing||!contains(pos)||overInputExclusion(e->position()))return false;
        if(handleNativeGesture(e->gestureType(),pos,e->value(),e->delta(),e->timestamp())){
            e->accept();return true;
        }
        return false;
    }
    if (event->type() != QEvent::TabletPress && event->type() != QEvent::TabletMove && event->type() != QEvent::TabletRelease) return false;
    auto *e = static_cast<QTabletEvent *>(event);
    NativePenContact native;
#ifdef Q_OS_ANDROID
    if(m_nativeBarrelBridge&&e->pointingDevice()->uniqueId().isValid()){
        native.flags=QJniObject::callStaticMethod<jint>(
            "dev/phenix/canvas/qtpreview/CanvasActivity","takePenContact","(JJ)I",
            jlong(e->pointingDevice()->uniqueId().numericId()),jlong(e->timestamp()));
    }
#endif
    return handleTablet(e,native);
}

bool CanvasItem::handleTablet(QTabletEvent *e,NativePenContact native){
    const QPointF pos = mapFromScene(e->position());
    const auto device=e->pointingDevice()->systemId();
    const bool tip=bool(e->buttons()&Qt::LeftButton);
    const bool barrel=native.valid()?native.barrel():bool(e->buttons()&Qt::RightButton);
    const bool contact=native.valid()||m_tablet||tip||e->pressure()>0.;
    const bool tipDown=native.valid()?native.start():e->type()==QEvent::TabletPress;
    const bool tipUp=native.valid()?native.end():e->type()==QEvent::TabletRelease&&(!tip||e->button()==Qt::LeftButton);
    if(m_frontendPenTap&&m_frontendPenTap->device==device){
        auto &tap=*m_frontendPenTap;
        tap.moved|=QLineF(pos,tap.origin).length()>8.||barrel||!isEnabled()||
            !contains(pos)||overInputExclusion(e->position())||m_tool!=tap.tool;
        const bool canceled=native.valid()&&native.cancelled();
        if(tipUp||canceled){
            const auto completed=tap;
            m_frontendPenTap.reset();m_tablet=false;m_input.pen(e,native);routeInput();
            if(!canceled&&!completed.moved)emit frontendPointTapped(completed.tool,completed.origin);
        }
        e->accept();return true;
    }
    if(m_contextPenDevice&&*m_contextPenDevice==device){
        // Opening the menu cancelled the edit, not the physical tip.
        // Neither the popup nor Qt's synthesized mouse may inherit it.
        if(tipUp||(native.valid()&&native.cancelled())){
            m_contextPenDevice.reset();
            m_input.pen(e,native);
        }
        e->accept();
        return true;
    }
    if(m_penHold.isActive()&&device==m_pointerDeviceId&&
        (tipUp||barrel||QLineF(pos,m_penHoldOrigin).length()>3.||
         !contains(pos)||overInputExclusion(e->position())))stopPenContext();
    if(native.valid()&&native.cancelled()){
        if(m_tablet&&device==m_pointerDeviceId)cancel();
        if(m_uiTabletDevice&&*m_uiTabletDevice==device)m_uiTabletDevice.reset();
        return false;
    }
    const bool pen=e->pointingDevice()->pointerType()==QPointingDevice::PointerType::Pen;
    if(pen&&!contact&&m_nativeBarrelBridge&&m_nativePenHoverActive){e->accept();return true;}
    if(contact)m_nativePenHoverActive=false;
    const bool eligible=hoverEligible(pos,e->position());
    // A tablet can move directly onto chrome or outside the canvas
    // without ever delivering a QHoverLeave to this QQuickItem.
    if(!contact&&!eligible)clearHover();
    if(pen){
        const bool wasDown=m_barrel.pressed();
        // The Android bridge owns its physical button stream when
        // installed; do not classify duplicate Qt hover edges.
        const bool click=!m_nativeBarrelBridge&&m_barrel.update(barrel,contact,eligible);
        if(!contact&&eligible){
            m_penHoverPosition=pos;m_penHoverValid=true;
            if(barrel||wasDown||e->button()==Qt::RightButton){
                m_input.pen(e,native);
                hover(pos,routeInput().value("tool").toString(m_tool));
                if(click)requestToolPopup(pos);
                e->accept();return true;
            }
        }
        // A non-contact side-button press is not a tip-down event.
        if(!contact&&(barrel||wasDown||e->button()==Qt::RightButton))return false;
    }
    // Ownership is latched at contact-down. Let Qt deliver or synthesize
    // the entire UI tablet sequence, even across a newly opened rail or
    // outside the original chrome bounds. Never reinterpret it as ink.
    if(tipDown && !m_tablet &&
        overInputExclusion(e->position())){
        m_uiTabletDevice=device;
        return false;
    }
    if(m_uiTabletDevice && *m_uiTabletDevice==device){
        if(tipUp)m_uiTabletDevice.reset();
        return false;
    }
    if (!m_open || (!m_tablet && (!contains(pos)||overInputExclusion(e->position())))) return false;
    if(m_drawing && !m_touchDrawing && (!m_tablet || e->pointingDevice()->systemId()!=m_pointerDeviceId)){
        e->accept();return true;
    }
    auto s=pointerSample(pos,e->pressure(),e->timestamp());
    canvas_detail::tabletTilt(*e,s);
    if (tipDown) {
        m_penHoverValid=false;
        if (m_touchContacts){
            // The pen takes over from a pinch, which shows nothing from here on.
            m_touchBlocked=true;m_pageSwipe.reset();
            endRotationGesture();endZoomGesture();endPanGesture();
        }
        if (m_touchDrawing) cancel();
        if (m_drawing) {e->accept();return true;}
        inputPrecision(1.);
        forceActiveFocus(); m_input.pen(e,native);
        const auto route=routeInput();
        const auto tool=route.value("tool").toString(m_tool);
        if(hasPointPresenter(tool)&&tool==m_tool&&!barrel){
            m_frontendPenTap=FrontendPenTap{device,pos,tool};
            m_navigating=false;m_tablet=true;
            e->accept();return true;
        }
        m_navigating = false;
        m_tablet = true;
        m_pointerDeviceId=e->pointingDevice()->systemId();
        begin(s,route.value("tool").toString(m_tool),route.value("hold_input").toObject());
        if(pen&&!barrel&&m_drawing){
            m_penHoldOrigin=pos;
            m_penHoldSections=object(canvas_pen_context_menu(
                m_gesture.tool().toUtf8().constData(),pos.x(),pos.y())).value("sections").toArray().toVariantList();
            if(!m_nativeReplay&&(!m_penHoldSections.isEmpty()||m_extensionContextProvider.isCallable()))m_penHold.start();
        }
    } else if (m_tablet && m_drawing) {
        m_input.pen(e,native); routeInput();
        if(m_drawing) {
            // A side-button release can itself be a TabletRelease
            // while the tip remains down. The contact owns its tool
            // until actual tip-up, including the rest of that stroke.
            if(!tipUp||s.pressure>0.)append(s);
            if(tipUp)finish();
        }
    } else if (m_tablet && e->type()==QEvent::TabletRelease) {
        m_tablet=false;m_input.pen(e,native);routeInput();
    } else if (e->type() == QEvent::TabletMove && !m_drawing && !m_navigating) { inputPrecision(1.); m_input.pen(e,native); hover(pos,routeInput().value("tool").toString(m_tool),&s); }
    else return false;
    e->accept();
    return true;
}
