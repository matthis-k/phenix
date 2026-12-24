#pragma once
#include <functional>

// Use the same non-marker part of the divider a user can drag.
static bool dragSidebarTo(QQuickWindow *window, const QString &mode,
                          const std::function<void(QEvent::Type,QPointF,Qt::MouseButton,Qt::MouseButtons)> &deliver={}) {
    const auto find=[&](auto &&self,QQuickItem *item)->QQuickItem* {
        if(item->objectName()=="sidebarWidthGrip")return item;
        for(auto *child:item->childItems())if(auto *result=self(self,child))return result;
        return nullptr;
    };
    auto *grip=find(find,window->contentItem());
    if(!grip||!grip->isVisible()){
        std::fprintf(stderr,"Sidebar resize to %s: grip unavailable\n",qPrintable(mode));
        return false;
    }
    const auto layouts=window->property("sidebarLayouts").value<QJSValue>();
    const auto current=window->property("sidebarExtent").toDouble();
    qreal target=-1, next=-1;
    for(int i=0;i<layouts.property("length").toInt();++i){
        const auto candidate=layouts.property(i);
        if(candidate.property("mode").toString()==mode){
            target=candidate.property("minimum").toNumber();
            if(i+1<layouts.property("length").toInt())next=layouts.property(i+1).property("minimum").toNumber();
            break;
        }
    }
    if(target<0){
        std::fprintf(stderr,"Sidebar resize to %s: no matching layout stop at extent %.2f\n",qPrintable(mode),current);
        return false;
    }
    if(target==current)return true;
    const auto from=grip->mapToScene({grip->width()/2,grip->height()*0.16});
    const bool right=window->property("dockX").toDouble()>0.5;
    // Aim inside the stop, not on its exact boundary (injected pointer
    // coordinates can round at non-integer device scales).
    const auto aim=next>target ? target+std::min(qreal(8),qreal((next-target)*.25)) : target+8.;
    const QPointF delta((aim-current)*(right?-1.:1.),0.);
    auto send=[&](QEvent::Type phase,QPointF p,Qt::MouseButton trigger,Qt::MouseButtons held){
        if(deliver)deliver(phase,p,trigger,held);
        else QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
            window,p,QPointF(window->mapToGlobal(p.toPoint())),held,trigger,phase,Qt::NoModifier);
    };
    send(QEvent::MouseMove,from,Qt::NoButton,Qt::NoButton);
    send(QEvent::MouseButtonPress,from,Qt::LeftButton,Qt::LeftButton);
    if(!grip->property("tracking").toBool()){
        send(QEvent::MouseButtonRelease,from,Qt::LeftButton,Qt::NoButton);
        std::fprintf(stderr,"Sidebar resize to %s: pointer press was not captured at %.1f,%.1f\n",
                     qPrintable(mode),from.x(),from.y());
        return false;
    }
    for(int i=1;i<=5;++i)send(QEvent::MouseMove,from+delta*i/5.,Qt::NoButton,Qt::LeftButton);
    QEventLoop pause;QTimer::singleShot(110,&pause,&QEventLoop::quit);pause.exec();
    send(QEvent::MouseButtonRelease,from+delta,Qt::LeftButton,Qt::NoButton);
    QEventLoop settle;QTimer::singleShot(120,&settle,&QEventLoop::quit);settle.exec();
    const auto actual=window->property("sidebarExtent").toDouble();
    if(std::abs(actual-target)<.5)return true;
    std::fprintf(stderr,"Sidebar resize to %s: started %.2f, aimed %.2f, settled %.2f (expected %.2f)\n",
                 qPrintable(mode),current,aim,actual,target);
    return false;
}

// Exercised by --construction-variants-test on the ordinary Qt shell.
static bool constructionVariantsTest(QQuickWindow *window, CanvasItem *canvas,
                                     const QString &artifacts) {
    constexpr auto line="phenix.geometry.construct.line";
    constexpr auto ray="phenix.geometry.construct.ray";
    constexpr auto circle="phenix.geometry.construct.circle";
    constexpr auto ellipse="phenix.geometry.construct.ellipse";
    constexpr auto equalArc="phenix.geometry.construct.arc";
    constexpr auto arc="phenix.geometry.construct.elliptical-arc";
    constexpr auto normal="phenix.selection.select";
    constexpr auto rect="phenix.geometry.construct.rectangle";
    constexpr auto para="phenix.geometry.construct.parallelogram";
    const auto check=[](bool pass,const char *label){
        std::fprintf(stderr,"Construction variants: %s: %s\n",label,pass?"PASS":"FAIL");
        return pass;
    };
    const auto settle=[](){
        QEventLoop loop;QTimer::singleShot(135,&loop,&QEventLoop::quit);loop.exec();
    };
    const auto findVisual=[&](auto &&self,QQuickItem *parent,const QString &name)->QQuickItem*{
        if(parent->objectName()==name)return parent;
        for(auto *child:parent->childItems())if(auto *result=self(self,child,name))return result;
        return nullptr;
    };
    const auto find=[&](const char *name)->QObject*{
        if(auto *result=window->findChild<QObject*>(QString::fromUtf8(name)))return result;
        return findVisual(findVisual,window->contentItem(),QString::fromUtf8(name));
    };
    const auto evaluate=[](QObject *o,const QString &src){
        QQmlExpression expr(qmlContext(o),o,src);
        const auto result=expr.evaluate();
        if(expr.hasError())std::fprintf(stderr,"%s\n",qPrintable(expr.error().toString()));
        return result;
    };
    const auto visible=[&](const char *name){
        const auto *item=find(name);return item&&item->property("visible").toBool();
    };
    using Mark=std::pair<QPointF,QPointF>;
    const auto capture=[&](const char *name,std::initializer_list<Mark> strokes={},
                           std::initializer_list<std::pair<QString,QPointF>> labels={}){
        settle();
        if(artifacts.isEmpty())return true;
        auto frame=window->grabWindow();
        if(frame.isNull())return false;
        if(strokes.size()){
            // Draw the replay's input over the native Qt capture, offset
            // slightly when the resulting geometry follows the very same path.
            QPainter painter(&frame);
            painter.setRenderHint(QPainter::Antialiasing);
            const QColor pink("#ff8ead");
            painter.setPen(QPen(pink,2.6,Qt::SolidLine,Qt::RoundCap));
            int step=0;
            for(const auto &[a,b]:strokes){
                if(a!=b){
                    const auto angle=std::atan2(b.y()-a.y(),b.x()-a.x());
                    const auto head=[&](double t){return b-12.*QPointF(std::cos(angle+t),std::sin(angle+t));};
                    painter.drawLine(a,b);painter.drawLine(head(.5),b);painter.drawLine(head(-.5),b);
                }
                painter.setBrush(QColor("#1e1e2e"));painter.drawEllipse(a,6.,6.);painter.setBrush(Qt::NoBrush);
                painter.drawText(a+QPointF(-5,-12),QString::number(++step));
            }
            painter.setPen(QColor("#a5ccff"));
            painter.setFont(QFont(QStringLiteral("sans-serif"),13,QFont::DemiBold));
            for(const auto &[label,at]:labels)painter.drawText(at,label);
            painter.setFont(QFont());
            painter.setPen(Qt::NoPen);painter.setBrush(QColor("#242439"));
            painter.drawRoundedRect(QRectF(window->width()-198,window->height()-52,178,30),7,7);
            painter.setPen(pink);painter.drawText(QRectF(window->width()-198,window->height()-52,178,30),
                                               Qt::AlignCenter,QStringLiteral("Pink: drag or tap"));
        }
        return frame.save(artifacts+"/"+name+".png");
    };
    ulong time=24000;
    const auto send=[&](QEvent::Type phase,QPointF p,Qt::MouseButton trigger,Qt::MouseButtons held){
        QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
            window,time+=30,p,QPointF(window->mapToGlobal(p.toPoint())),held,trigger,phase,Qt::NoModifier);
    };
    const auto click=[&](QPointF p){
        send(QEvent::MouseButtonPress,p,Qt::LeftButton,Qt::LeftButton);
        send(QEvent::MouseButtonRelease,p,Qt::LeftButton,Qt::NoButton);
        settle();
    };
    const auto canvasEvent=[&](QEvent::Type phase,QPointF p,Qt::MouseButton trigger,Qt::MouseButtons held){
        // Use the ordinary CanvasItem pointer handler after the popup has
        // closed; offscreen QPA can retain the popup's old mouse grab.
        const auto local=canvas->mapFromScene(p);
        QMouseEvent event(phase,local,p,window->mapToGlobal(p.toPoint()),trigger,held,Qt::NoModifier);
        event.setTimestamp(time+=30);
        QCoreApplication::sendEvent(canvas,&event);
    };
    const auto drag=[&](QPointF a,QPointF b){
        canvasEvent(QEvent::MouseButtonPress,a,Qt::LeftButton,Qt::LeftButton);
        for(int i=1;i<=8;++i)canvasEvent(QEvent::MouseMove,a+(b-a)*i/8.,Qt::NoButton,Qt::LeftButton);
        canvasEvent(QEvent::MouseButtonRelease,b,Qt::LeftButton,Qt::NoButton);
        settle();
    };
    window->resize(1280,900);
    window->requestActivate();canvas->forceActiveFocus();
    canvas->activate(line);settle();
    auto *guides=qobject_cast<QQuickItem*>(find("dockTool-phenix.geometry.construct.line"));
    if(!check(guides!=nullptr,"Guides is reachable in the normal dock"))return false;
    click(guides->mapToScene({guides->width()/2,guides->height()/2}));
    if(!check(visible("toolFamilyRail")&&evaluate(window,"familyMembers.length").toInt()==9,
              "nine grouped entries in Guides")||!capture("01-grouped-sidebar"))return false;
    click(guides->mapToScene({guides->width()/2,guides->height()/2}));

    // The canvas stays disabled until the previous wheel has closed. On a busy
    // machine that takes longer than one settle.
    const auto openPopup=[&](QPointF at){
        QElapsedTimer waited;waited.start();
        while(!canvas->requestToolPopup(at)){
            if(waited.elapsed()>5000)return false;
            settle();
        }
        return true;
    };
    const auto choose=[&](const char *from,const char *target,const char *snapshot=nullptr,
                            const char *key="__tool_variant",bool keepOpen=false){
        canvas->activate(from);settle();
        if(!openPopup({604,443})){
            std::fprintf(stderr,"Could not open %s popup\n",from);return false;
        }
        settle();
        auto *wheel=find("radialQuickSettings");
        auto *input=qobject_cast<QQuickItem*>(find("radialSectorInput"));
        if(!wheel||!input)return false;
        const auto point=[&](double angle,double radius){
            const auto theta=(angle-90)*3.141592653589793/180.;
            const auto origin=wheel->property("center").toDouble();
            const auto scale=wheel->property("wheelScale").toDouble();
            return input->mapToScene(QPointF(origin+radius*std::cos(theta),origin+radius*std::sin(theta))*scale);
        };
        const auto caption=QString::fromLatin1(key);
        const auto sector=QString("sectors.find(e=>e.parameter.key==='%1')").arg(caption);
        if(evaluate(wheel,QString("usesOuterChoice(%1)").arg(sector)).toBool()){
            const auto inner=wheel->property("innerRadius").toDouble();
            const auto outer=wheel->property("outerRadius").toDouble();
            const auto angle=evaluate(wheel,sector+".mid");
            if(!angle.isValid())return false;
            click(point(angle.toDouble(),(inner+outer)/2.));
            if(!check(evaluate(wheel,"expandedChoiceKey").toString()==caption &&
                      !wheel->property("paletteOpen").toBool(),"large choices open in the outer ring"))return false;
            if(snapshot&&!capture(snapshot))return false;
            const auto i=evaluate(wheel,QString("outerChoiceItems.findIndex(x=>String(x.value)==='%1')")
                .arg(QString::fromLatin1(target)));
            if(!i.isValid()||i.toInt()<0)return false;
            const auto item=QString("outerChoiceItems[%1]").arg(i.toInt());
            const auto radius=(outer+evaluate(wheel,item+".outer").toDouble())/2.;
            click(point(evaluate(wheel,item+".mid").toDouble(),radius));
        }else{
            const auto name=QString("radialChoiceWedge-")+caption;
            auto *choice=find(name.toUtf8().constData());
            if(!choice||!choice->property("visible").toBool())return check(false,"inline radial selector exists");
            if(snapshot&&!capture(snapshot))return false;
            const auto index=evaluate(wheel,QString("%1.parameter.kind.choices.findIndex(c=>String(c[1])==='%2')")
                .arg(sector,QString::fromLatin1(target)));
            if(!index.isValid()||index.toInt()<0)return check(false,"inline radial option exists");
            const auto start=choice->property("bandStart").toDouble();
            const auto end=choice->property("bandEnd").toDouble();
            const auto step=choice->property("step").toDouble();
            const auto count=evaluate(choice,"segments.length").toInt();
            if(count<2||std::abs(start+step*count-end)>1e-8)return check(false,"inline choices fill their parent evenly");
            const auto middle=start+(index.toDouble()+.5)*step;
            const auto radius=(choice->property("bandInner").toDouble()+choice->property("bandOuter").toDouble())/2.;
            click(point(middle,radius));
        }
        if(QByteArray(key)=="__tool_variant"||QByteArray(key).startsWith("__preset_"))
            return canvas->tool()==QString::fromLatin1(target);
        if(QByteArray(key)=="line_method"){
            const bool shown=evaluate(wheel,"sectors.some(e=>e.parameter.key==='curve_angle')").toBool();
            const bool quickShown=evaluate(window,"quickParameters.some(p=>p.key==='curve_angle')").toBool();
            if(!check(shown==(QByteArray(target)!="free")&&shown==quickShown,
                "guide-angle slider visibility updates in the wheel and sidebar"))return false;
        }
        if(!keepOpen){
            QMetaObject::invokeMethod(wheel,"close",Qt::DirectConnection);
            settle();
        }
        return canvas->menu(from).value("panel").toMap().value("values").toMap().value(key).toString()==QString::fromLatin1(target);
    };
    if(!check(choose(line,ray,"02-radial-variant"),"inline Variant selects Ray in one click")||
       !check(choose(ray,line),"radial switches back to Segment"))return false;
    if(!check(choose(line,"on_guide",nullptr,"line_method",true),"Placement selects On guide"))return false;
    auto *angleWheel=find("radialQuickSettings");
    auto *angleInput=qobject_cast<QQuickItem*>(find("radialSectorInput"));
    if(!angleWheel||!angleInput)return false;
    const auto angle=evaluate(angleWheel,"sectors.find(e=>e.parameter.key==='curve_angle').mid");
    if(!angle.isValid())return check(false,"one guide-angle wedge is visible");
    const auto clickAngle=[&](double fraction){
        const auto radians=(angle.toDouble()-90.)*3.141592653589793/180.;
        const auto inner=angleWheel->property("innerRadius").toDouble();
        const auto radius=inner+(angleWheel->property("outerRadius").toDouble()-inner)*fraction;
        const auto center=angleWheel->property("center").toDouble();
        const auto scale=angleWheel->property("wheelScale").toDouble();
        click(angleInput->mapToScene(QPointF(center+radius*std::cos(radians),center+radius*std::sin(radians))*scale));
        return canvas->menu(line).value("panel").toMap().value("values").toMap().value("curve_angle").toDouble();
    };
    const auto middle=clickAngle(.59);
    const auto nearTangent=clickAngle(.515);
    const auto nearPerp=clickAngle(.76);
    std::fprintf(stderr,"Guide angle slider results: intermediate %.2f°, tangent %.2f°, perpendicular %.2f°\n",middle,nearTangent,nearPerp);
    if(!check(nearTangent==0.&&nearPerp==90.&&middle>25.&&middle<40.,
        "0° and 90° snap near the marks while intermediate angles stay continuous")||
       !capture("03-guide-angle-slider"))return false;
    QMetaObject::invokeMethod(angleWheel,"close",Qt::DirectConnection);
    settle();
    if(!check(choose(line,"through_point",nullptr,"line_method"),"Through point reuses the same slider"))return false;
    // The offscreen wheel may retain a mouse grab briefly after it
    // closes. Enter the already tested dock branch via its button signal.
    if(!visible("toolFamilyRail")){
        QMetaObject::invokeMethod(guides,"clicked",Qt::DirectConnection);
        settle();
    }
    auto *lineFamily=qobject_cast<QQuickItem*>(find("familyTool-phenix.geometry.construct.line"));
    if(!check(lineFamily&&lineFamily->isVisible(),"Line family tile opens compact settings"))return false;
    QMetaObject::invokeMethod(lineFamily,"clicked",Qt::DirectConnection);
    settle();
    auto *directAngle=qobject_cast<QQuickItem*>(find("direct-curve_angle"));
    auto *angleButton=qobject_cast<QQuickItem*>(find("quick-curve_angle"));
    if(!check(directAngle&&directAngle->isVisible()&&angleButton&&angleButton->isVisible(),
              "Guide angle is draggable directly in quick settings"))return false;
    const auto selectedGuideAngle=[&](){
        return canvas->menu(line).value("panel").toMap().value("values").toMap().value("curve_angle").toDouble();
    };
    const auto smallDialPoint=[&](double degrees){
        const double phi=degrees*3.141592653589793/180.;
        const double radius=directAngle->property("radius").toDouble();
        return directAngle->mapToScene({directAngle->width()/2+radius*std::sin(phi),
                                       directAngle->height()/2-radius*std::cos(phi)});
    };
    send(QEvent::MouseButtonPress,smallDialPoint(90.),Qt::LeftButton,Qt::LeftButton);
    send(QEvent::MouseMove,smallDialPoint(45.),Qt::NoButton,Qt::LeftButton);
    send(QEvent::MouseButtonRelease,smallDialPoint(45.),Qt::LeftButton,Qt::NoButton);
    settle();
    if(!check(selectedGuideAngle()==45.&&!visible("quickGuideAngleDial"),"Compact angle dial snaps to 45° without opening a panel")||
       !capture("03b-inline-guide-angle"))return false;
    click(angleButton->mapToScene({angleButton->width()/2,angleButton->height()/2}));
    auto *dial=qobject_cast<QQuickItem*>(find("quickGuideAngleDial"));
    if(!check(dial&&dial->isVisible(),"Angle button expands the guide-angle compass"))return false;
    const auto dialPoint=[&](double degrees){
        const double phi=degrees*3.141592653589793/180.;
        const double radius=dial->property("radius").toDouble();
        return dial->mapToScene({dial->width()/2+radius*std::sin(phi),dial->height()/2-radius*std::cos(phi)});
    };
    // Sweep from a noncardinal value to a major tick and verify that the
    // normal parameter queue updates even while the dial is still held.
    send(QEvent::MouseButtonPress,dialPoint(45.),Qt::LeftButton,Qt::LeftButton);
    send(QEvent::MouseMove,dialPoint(67.),Qt::NoButton,Qt::LeftButton);
    settle();
    const auto noncardinal=selectedGuideAngle();
    send(QEvent::MouseMove,dialPoint(136.),Qt::NoButton,Qt::LeftButton);
    send(QEvent::MouseButtonRelease,dialPoint(136.),Qt::LeftButton,Qt::NoButton);
    settle();
    if(!check(noncardinal>65.&&noncardinal<69.&&selectedGuideAngle()==135.,
              "Dial updates continuously during drag and snaps near 135°")||
       !capture("03c-guide-angle-compass"))return false;
    // The bottom cardinal tick is shared by the two signed half-turns.
    click(dialPoint(180.));
    if(!check(selectedGuideAngle()==180.,"Dial exposes the full signed angle range"))return false;
    auto *quickPopup=find("quickSettingsPopup");
    if(!quickPopup)return false;
    QMetaObject::invokeMethod(quickPopup,"close",Qt::DirectConnection);
    settle();
    if(!check(dragSidebarTo(window,"full"),"Divider opens full Guide settings"))return false;
    auto *fullDial=qobject_cast<QQuickItem*>(find("full-angle-dial-curve_angle"));
    if(!check(fullDial&&fullDial->isVisible()&&visible("full-inline-angle-curve_angle"),"Full Guide angle row also offers compact and expanded dials"))return false;
    auto *scroll=find("fullSettingsScroll");
    if(auto *content=scroll?scroll->property("contentItem").value<QQuickItem*>():nullptr){
        const auto center=fullDial->mapToItem(content,{fullDial->width()/2,fullDial->height()/2});
        const auto last=std::max(0.,content->property("contentHeight").toDouble()-content->height());
        content->setProperty("contentY",std::clamp(content->property("contentY").toDouble()+center.y()-content->height()/2,0.,last));
        settle();
    }
    click(fullDial->mapToScene({fullDial->width()/2,fullDial->height()/2}));
    auto *exactAngle=find("quickNumericValue");
    if(!check(visible("quickGuideAngleDial")&&exactAngle,"Full settings opens the same compass with exact entry"))return false;
    exactAngle->setProperty("text","-121.5");
    QMetaObject::invokeMethod(exactAngle,"accepted",Qt::DirectConnection);
    settle();
    if(!check(selectedGuideAngle()==-121.5&&!visible("quickGuideAngleDial"),"Exact signed values do not snap to ticks"))return false;
    if(!dragSidebarTo(window,"quick"))return false;
    if(!check(choose(line,"free",nullptr,"line_method"),"Free placement hides the guide angle"))return false;
    if(!check(choose(line,"true",nullptr,"arrow_start"),"radial toggles the Start arrow")||
       !check(choose(line,"true","03-radial-ends","arrow_end"),"radial toggles the End arrow independently"))return false;
    const auto ends=canvas->menu(line).value("panel").toMap().value("values").toMap();
    if(!check(ends.value("arrow_start").toBool()&&ends.value("arrow_end").toBool()&&!ends.contains("arrowheads"),
              "both finite endpoints retain their individual toggle values"))return false;
    drag({325,205},{950,205});
    if(!check(canvas->interaction().value("accept_adjustment").isValid(),"double-headed segment commits"))return false;
    if(!capture("04-double-headed-segment",{{{325,249},{950,249}}}))return false;

    if(!check(choose(ellipse,circle,"04a-ellipse-radii","__preset_radii"),
              "Equal radii selects the Circle preset")||
       !check(choose(circle,equalArc,"04b-circle-bounds","__preset_bounds"),
              "Arc bounds keep the radii equal")||
       !canvas->setParameter(equalArc,"start",12.)||
       !check(choose(equalArc,arc,"04c-arc-radii","__preset_radii"),
              "Independent radii keep the arc bounds"))return false;
    const auto copiedStart=canvas->menu(arc).value("panel").toMap().value("values").toMap().value("start").toDouble();
    if(!check(copiedStart==12.,"Switching arc radii preserves the numeric start angle")||
       !canvas->setParameter(arc,"start",0.)||
       !check(choose(arc,ellipse,nullptr,"__preset_bounds"),
              "Full bounds return to a full ellipse")||
       !canvas->setParameter("phenix.geometry.ellipse-tool","width",7.)||
       !canvas->setParameter("phenix.geometry.ellipse-tool","color",QVariantList{90,177,212})||
       !check(choose("phenix.geometry.ellipse-tool","phenix.geometry.circle-tool",
                     "04d-shapes-radii","__preset_radii"),"Shapes also offers Circle as an Ellipse preset"))return false;
    const auto circleStyle=canvas->menu("phenix.geometry.circle-tool").value("panel").toMap().value("values").toMap();
    if(!check(circleStyle.value("width").toDouble()==7.&&
              circleStyle.value("color").toList().value(0).toInt()==90,
              "Artwork presets keep the current paint settings")||
       !check(choose(ellipse,arc,nullptr,"__preset_bounds"),"Arc bounds keep the radii independent"))return false;
    const auto arcPanel=canvas->menu(arc).value("panel").toMap().value("parameters").toList();
    const auto unlockedBearing=[&](const QString &key){
        for(const auto &spec:arcPanel){
            const auto param=spec.toMap();
            if(param.value("key").toString()==key)return param.value("snap_marks").toBool()&&
                param.value("kind").toMap().value("choices").toList().isEmpty()&&param.value("marks").toList().size()==5;
        }
        return false;
    };
    if(!check(unlockedBearing("start")&&unlockedBearing("end"),"both arc bearings are continuous with cardinal ticks"))return false;
    drag({430,270},{830,650});
    canvas->activate(normal);settle();
    drag({771,594},{771,594});
    // Arc defaults to 0°–90°, center (630,460), then drag the lower end.
    drag({630,650},{753,607});
    const auto contextAt=[](QPointF at){
        const auto context=canvas_detail::object(canvas_context_menu("phenix.selection.select",at.x(),at.y(),false));
        for(const auto &section:context.value("sections").toArray())
            for(const auto &choice:section.toObject().value("menu").toObject().value("choices").toArray()){
                const auto input=choice.toObject().value("input").toObject();
                if(input.value("context").toString()=="properties")return input;
            }
        return QJsonObject{};
    };
    const auto arcInput=contextAt({803,560});
    const auto arcId=arcInput.value("object").toString();
    const auto arcFields=[&]{
        return canvas->objectProperties(normal,arcId).value("fields").toList();
    };
    const auto readField=[&](const QString &key){
        for(const auto &field:arcFields()){
            const auto v=field.toMap();
            if(v.value("key").toString()==key)return v.value("value").toDouble();
        }
        return -100.;
    };
    if(!check(!arcId.isEmpty()&&std::abs(readField("end")-50.)<10.,
              "arc handle drag updates its end angle")||
       !capture("05-elliptical-arc-handles",{{{635,672},{756,624}}}))return false;
    auto *inspector=find("objectPropertyInspector");
    if(!inspector||!QMetaObject::invokeMethod(inspector,"openFor",Qt::DirectConnection,
        Q_ARG(QVariant,QVariant(QString::fromLatin1(normal))),Q_ARG(QVariant,QVariant(arcInput.toVariantMap()))))
        return check(false,"arc Properties opens");
    settle();
    const auto enter=[&](const char *name,const QString &value){
        auto *field=find(name);
        if(!field||!field->setProperty("text",value)||
            !QMetaObject::invokeMethod(field,"accepted",Qt::DirectConnection))return false;
        settle();
        return true;
    };
    if(!check(visible("objectPropertyInspector")&&enter("object-property-start","10")&&
        enter("object-property-end","90")&&readField("start")==10.&&readField("end")==90.,
        "arc accepts exact 10° and 90° in Properties")||!capture("06-exact-arc-angles"))return false;
    QMetaObject::invokeMethod(inspector,"close",Qt::DirectConnection);
    settle();

    if(!check(choose(rect,para,"06a-polygon-outer-constraints"),
              "radial selects Parallelogram from the expanded constraints ring"))return false;
    const QPointF a(370,765),b(700,765),c(844,703);
    const QPointF d=a+c-b;
    drag(a,b);
    if(!check(canvas->interaction().value("pending").toBool()&&
              canvas->interaction().value("hint").toString().contains("Tap corner C"),
              "base drag leaves a tap-at-C prompt"))return false;
    drag(c,c);
    const auto accept=canvas->interaction().value("accept_adjustment");
    if(!check(!canvas->interaction().value("pending").toBool()&&accept.isValid()&&!accept.isNull(),
        "one drag and one tap commit the parallelogram"))return false;
    if(!capture("07-parallelogram-drag-ab-tap-c",{{a+QPointF(0,32),b+QPointF(0,32)},
               {c+QPointF(22,-12),c+QPointF(22,-12)}},
               {{QStringLiteral("A"),a+QPointF(-19,-8)},{QStringLiteral("B"),b+QPointF(11,10)},
                {QStringLiteral("C"),c+QPointF(4,-17)},{QStringLiteral("D (inferred)"),d+QPointF(-4,-13)}}))return false;

    constexpr auto symmetry="phenix.geometry.symmetry";
    canvas->activate(symmetry);
    if(!canvas->setParameter(symmetry,"mode","radial")||!canvas->setParameter(symmetry,"sectors",2))return false;
    settle();
    const auto panel=canvas->menu(symmetry).value("panel").toMap();
    bool threeOperations=false;
    for(const auto &spec:panel.value("parameters").toList()){
        const auto param=spec.toMap();
        if(param.value("key")=="mode")threeOperations=param.value("kind").toMap().value("choices").toList().size()==3;
    }
    if(!check(threeOperations&&panel.value("values").toMap().value("sectors").toInt()==2,
        "symmetry half-turn is a two-sector rotation, not a fourth mode"))return false;
    if(!openPopup({604,443})||!capture("08-two-sector-symmetry"))return false;
    if(auto *popup=find("radialQuickSettings"))QMetaObject::invokeMethod(popup,"close",Qt::DirectConnection);
    settle();

    constexpr auto polygon="phenix.geometry.construct.polygon";
    constexpr auto regular="phenix.geometry.construct.regular-polygon";
    canvas->activate(rect);settle();
    if(!openPopup({975,377}))return check(false,"Polygon settings open");
    settle();
    auto *polyWheel=find("radialQuickSettings");
    auto *polyInput=qobject_cast<QQuickItem*>(find("radialSectorInput"));
    if(!polyWheel||!polyInput)return false;
    const auto placementChoices=[&]{
        return evaluate(polyWheel,"JSON.stringify(sectors.find(x=>x.parameter.key==='__tool_variant').parameter.kind.choices.map(x=>x[0]))").toString();
    };
    if(!check(evaluate(polyWheel,"panel.values.__polygon_sides").toInt()==4&&
        placementChoices().contains("Rectangle")&&placementChoices().contains("Parallelogram")&&
        !placementChoices().contains("Equal angles"),"Polygon starts at 4 and shows only distinct rules")||
        !capture("09-polygon-default-four"))return false;
    const auto changeSides=[&](int count){
        const auto angle=evaluate(polyWheel,"sectors.find(x=>x.parameter.key==='__polygon_sides').mid");
        if(!angle.isValid())return false;
        const double radians=(angle.toDouble()-90.)*3.141592653589793/180.;
        const auto inner=polyWheel->property("innerRadius").toDouble();
        const auto outer=polyWheel->property("outerRadius").toDouble();
        const auto radius=inner+std::clamp((count-3.)/13.,.01,.99)*(outer-inner);
        const auto center=polyWheel->property("center").toDouble();
        const auto scale=polyWheel->property("wheelScale").toDouble();
        click(polyInput->mapToScene(QPointF(center+radius*std::cos(radians),center+radius*std::sin(radians))*scale));
        return true;
    };
    const auto sides=[&](const char *id){
        return canvas->menu(id).value("panel").toMap().value("values").toMap().value("polygon_sides").toInt();
    };
    if(!check(changeSides(6)&&canvas->tool()==QString::fromLatin1(polygon)&&sides(polygon)==6,
        "moving the Sides control off four activates the six-sided Polygon"))return false;
    if(!check(choose(polygon,regular,"10-polygon-six-variants")&&sides(regular)==6,
        "choosing Regular preserves the current side count"))return false;
    drag({886,520},{1000,520});
    const auto placed=canvas->interaction().value("accept_adjustment");
    if(!check(placed.isValid()&&!placed.isNull(),"regular hexagon commits through the normal draw gesture")||
       !capture("11-regular-hexagon",{{{886,557},{1000,557}}}))return false;
    auto *libraryButton=qobject_cast<QQuickItem*>(find("allToolsButton"));
    if(!libraryButton||!libraryButton->isVisible())return false;
    click(libraryButton->mapToScene({libraryButton->width()/2,libraryButton->height()/2}));
    auto *search=find("toolSearchField");
    if(!search||!search->setProperty("text","circle")||
       !QMetaObject::invokeMethod(search,"textEdited",Qt::DirectConnection))return false;
    settle();
    auto *circleTile=qobject_cast<QQuickItem*>(find("library-tool-phenix.geometry.construct.circle"));
    if(!check(circleTile&&circleTile->isVisible()&&visible("library-tool-phenix.geometry.circle-tool")&&
              !visible("library-tool-phenix.geometry.construct.ellipse"),
              "Circle search shows both exact presets, not a duplicate Ellipse")||
       !capture("12-circle-search-presets"))return false;
    click(circleTile->mapToScene({circleTile->width()/2,circleTile->height()/2}));
    if(!check(canvas->tool()==QString::fromLatin1(circle),"Choosing Guides / Circle activates the equal-radii full preset"))return false;
    if(!dragSidebarTo(window,"full")||
       !check(visible("full-choice-grid-__preset_radii")&&visible("full-choice-grid-__preset_bounds"),
              "Ellipse radii and bounds are both available in the sidebar")||
       !capture("13-ellipse-sidebar"))return false;
    const auto sceneY=[&](const char *name){
        auto *item=qobject_cast<QQuickItem*>(find(name));
        return item?item->mapToScene({0.,0.}).y():-1.;
    };
    if(!check(sceneY("full-choice-grid-__preset_radii")>=0.&&
              sceneY("full-choice-grid-__preset_radii")<sceneY("full-choice-grid-__preset_bounds")&&
              sceneY("full-choice-grid-__preset_bounds")<sceneY("constructionModeStrip"),
              "defining constraints are above gesture methods in full settings"))return false;
    canvas->activate(arc);settle();
    if(!dragSidebarTo(window,"quick"))return false;
    const auto startCaption=find("quick-caption-start"),endCaption=find("quick-caption-end");
    if(!check(startCaption&&endCaption&&startCaption->property("text").toString()=="Start\n0°"&&
              endCaption->property("text").toString()=="End\n90°"&&visible("quick-segment-sweep_direction-1"),
              "compact arc shows angle values with units and two sweep directions")||
       !capture("14-quick-arc-captions"))return false;
    return true;
}
