    if(args.contains("--frame-limits")){
        // Stable PRNG with one replayable operation log. Mix normal actions
        // with rejection cases; snapshots compare meaningful persisted state.
        bool seeded=false;
        const auto initial=qEnvironmentVariable("CANVAS_FRAME_SEED","314159").toUInt(&seeded);
        if(!seeded||!initial)return 8;
        quint32 seed=initial;
        auto next=[&](quint32 n){seed^=seed<<13;seed^=seed>>17;seed^=seed<<5;return int(seed%n);};
        auto waitTick=[](){
            QEventLoop loop;QTimer::singleShot(18,&loop,&QEventLoop::quit);loop.exec();
        };
        auto snapshot=[&]{
            auto items=rows();
            for(auto &value:items){auto map=value.toMap();map.remove("context");value=map;}
            return items;
        };
        auto manage=[&](const QVariantMap &at,const QString &op,const QString &label={}){
            return canvas->managePlacement(at.value("context").toString(),at.value("id").toString(),op,label).value("ok").toBool();
        };
        auto identity=[&]{
            const bool ok=canvas_view(R"({"scale":1,"offset":{"x":0,"y":0}})");
            canvas->extensionViewChanged();return ok;
        };
        auto note=[&](int step,const char *op,const char *reason){
            qCritical("Frame limits seed=%u step=%d op=%s: %s",initial,step,op,reason);
            return 8;
        };
        canvas->setTool(pen);settle();
        for(int i=0;i<5;++i){
            const auto x=440.+next(290),y=230.+next(190);
            drag({x,y},{x+25.+next(110),y+15.+next(60)});
        }
        if(canvas->frameRows("phenix.ink.stroke").size()!=5)return note(-1,"seed","pointer strokes not committed");
        if(!canvas->save()||!canvas->addNotebookPage({{"size","infinite"}})||!identity())return 8;
        const auto second=canvas->notebookPages().value("active").toString();
        const auto source=camera(first,585,370,455,360);
        if(!position("Stable source",{540,255},source))return 8;
        const auto oldRow=last();
        const auto original=image(await(oldRow));
        if(original.isNull())return note(-1,"seed","source preview missing");
        auto invalid=source;invalid["size"]=QVariantList{0.,360.};
        // A rejected camera must not navigate away or recenter the notebook.
        const auto oldView=canvas->extensionView();
        if(canvas->openViewport(invalid,QRectF(100,50,900,650))||
           canvas->notebookPages().value("active").toString()!=second||canvas->extensionView()!=oldView)
            return note(-1,"invalid source","failed Open source changed page or camera");
        // A stored viewport accepts both representations of a half turn.
        // Following it must use the editor's canonical [-pi, pi) camera.
        constexpr auto pi=3.14159265358979323846;
        const auto turned=camera(first,585,370,455,360,pi);
        if(!position("Half turn",{865,500},turned,165))return note(-1,"half turn","valid camera rejected at creation");
        const auto turnedRow=last();
        if(image(await(turnedRow)).isNull()||!canvas->openViewport(turned,QRectF(100,50,900,650))||
           canvas->notebookPages().value("active").toString()!=first||std::abs(canvas->viewRotation()+pi)>1e-8)
            return note(-1,"half turn","stored half-turn camera could not be followed");
        if(!canvas->selectNotebookPage(second)||!identity())return 8;
        const auto stale=oldRow;
        const auto sameState=snapshot();
        if(!canvas->save()||!canvas->open(fixture)||!canvas->selectNotebookPage(second)||!identity())return 8;
        if(manage(stale,"delete")||snapshot()!=sameState)return note(-1,"reopen","stale deletion changed the new session");
        if(image(await(rows().first().toMap()))!=original)return note(-1,"reopen","unchanged source rendered differently");
        auto keyed=[](const QVariantList &entries){
            QMap<QString,QVariantMap> result;
            for(const auto &item:entries){
                auto row=item.toMap();row.remove("order");
                result.insert(row.value("id").toString(),row);
            }
            return result;
        };
        QPointingDevice stylus("Frame limit test stylus",6137,QInputDevice::DeviceType::Stylus,
            QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,1,1);
        ulong penTime=400000;
        auto penDrag=[&](QPointF from,QPointF to){
            for(int j=0;j<=9;++j){
                const auto at=from+(to-from)*std::min(j,8)/8.;
                const auto phase=j==0?QEvent::TabletPress:j==9?QEvent::TabletRelease:QEvent::TabletMove;
                QTabletEvent event(phase,&stylus,at,window->mapToGlobal(at),
                    j==9?0.:.25+.06*j,0,0,0.,0.,0,Qt::NoModifier,
                    j==0||j==9?Qt::LeftButton:Qt::NoButton,j==9?Qt::NoButton:Qt::LeftButton);
                event.setTimestamp(penTime+=19);QCoreApplication::sendEvent(window,&event);
            }
            settle();
        };
        const char *names[]={"create","duplicate","rename","delete","retarget","render","reopen","input"};
        for(int i=0;i<72;++i){
            const auto before=snapshot();
            const auto all=rows();
            auto op=next(8);
            if(all.isEmpty())op=0;
            if(all.size()>9&&op<=1)op=3;
            const auto row=all.isEmpty()?QVariantMap{}:all.at(next(all.size())).toMap();
            const auto id=row.value("id").toString();
            const auto target=camera(next(4)==0?second:first,480.+next(380),190.+next(330),
                100.+next(710),95.+next(460),(next(7)-3)*.65);
            std::fprintf(stderr,"Frame limits replay: seed=%u step=%d op=%s id=%s\n",initial,i,names[op],qPrintable(id));
            if(op==0){
                if(!position("Generated view",{485.+next(530),170.+next(400)},target,120+next(320)))
                    return note(i,names[op],"valid placement rejected");
            }else if(op==1){
                if(!manage(row,"duplicate","Generated copy"))return note(i,names[op],"duplicate rejected");
            }else if(op==2){
                if(!manage(row,"rename",QString("Étude %1 · %2").arg(initial).arg(i)))return note(i,names[op],"rename rejected");
            }else if(op==3){
                if(!manage(row,"delete"))return note(i,names[op],"delete rejected");
            }else if(op==4){
                if(!canvas->action(layers,QVariantMap{{"op","retarget_viewport"},{"object",id},{"target",target}}))
                    return note(i,names[op],"retarget rejected");
            }else if(op==5){
                const auto a=await(row),b=await(row);
                const auto pa=image(a),pb=image(b);
                if(a.value("status")!="ready"||pa.isNull()||pa!=pb||pa.width()>640||pa.height()>640||
                   a.value("renders").toInt()<1||a.value("renders").toInt()>12||snapshot()!=before)
                    return note(i,names[op],"unstable, unbounded, or mutating render");
            }else if(op==6){
                if(!canvas->save()||!canvas->open(fixture)||!canvas->selectNotebookPage(second)||!identity()||
                   snapshot()!=before||manage(row,"delete")||snapshot()!=before)
                    return note(i,names[op],"persistence or stale-action mismatch");
            }else{
                // Inject actual Qt mouse or pressure-bearing tablet drags
                // across mostly empty canvas (viewport bodies may overlap).
                canvas->setTool(pen);waitTick();
                const auto count=canvas->frameRows("phenix.ink.stroke").size();
                const auto x=435.+next(265),y=710.+next(35);
                const QPointF from(x,y), to(x+25.+next(140),y+5.);
                if(next(2)==0)drag(from,to);else penDrag(from,to);
                if(canvas->frameRows("phenix.ink.stroke").size()!=count+1||snapshot()!=before)
                    return note(i,names[op],"pointer drag did not produce exactly one ink stroke without changing frames");
                canvas->undo();waitTick();
                if(canvas->frameRows("phenix.ink.stroke").size()!=count)
                    return note(i,names[op],"undo did not remove exactly that stroke");
            }
            if(op<=4){
                const auto after=snapshot();
                const auto delta=op<=1?1:op==3?-1:0;
                if(after.size()!=before.size()+delta||after==before)return note(i,names[op],"unexpected mutation");
                auto expected=keyed(before),actual=keyed(after);
                if(op<=1){
                    for(auto it=expected.cbegin();it!=expected.cend();++it)actual.remove(it.key());
                    if(actual.size()!=1)return note(i,names[op],"no unique new identity");
                    expected.insert(actual.firstKey(),actual.first());
                }else if(op==3){
                    expected.remove(id);
                    QStringList surviving,built;
                    for(const auto &item:before){
                        const auto survivor=item.toMap().value("id").toString();
                        if(survivor!=id)surviving<<survivor;
                    }
                    for(const auto &item:after)built<<item.toMap().value("id").toString();
                    if(surviving!=built)return note(i,names[op],"surviving paint order changed");
                }else{
                    auto change=expected[id];
                    if(op==2)change["name"]=QString("Étude %1 · %2").arg(initial).arg(i);
                    else {auto payload=change.value("payload").toMap();payload["target"]=target;change["payload"]=payload;}
                    expected[id]=change;
                }
                if(keyed(after)!=expected)return note(i,names[op],"mutation affected the wrong placement or payload");
                canvas->undo();waitTick();
                if(snapshot()!=before)return note(i,names[op],"undo changed unrelated placement state");
                canvas->redo();waitTick();
                if(snapshot()!=after)return note(i,names[op],"redo changed unrelated placement state");
            }
        }
        if(!canvas->selectNotebookPage(first)||canvas->frameRows("phenix.ink.stroke").size()!=5)
            return note(72,"source","original page artwork changed");
        std::fprintf(stderr,"Frame limits seed=%u: 72 actions and fixed edges PASS\n",initial);
        return 0;
    }
