#include "canvas_item.h"
#include <QCryptographicHash>
#include "canvas_verification.h"
#include <QSemaphore>

// Native replay, renderer parity, and benchmark entry points.
bool CanvasItem::smoke(const QString &path) {
    if (!open(QUrl::fromLocalFile(path))) return smokeFailure("open", error());
    const QString pen = "phenix.ink.pen";
    if (!isGesture(pen)) return smokeFailure("pen not registered", QString::number(m_tools.size()));
    setTool(pen);
    begin(sample({30, 40}, 0.3, 1));
    append(sample({65, 75}, 0.8, 2));
    preview();
    if (m_preview.value("groups").toArray().isEmpty()) return smokeFailure("preview", error());
    finish();
    if (m_order.size() != 1) return smokeFailure("commit", QString::number(m_order.size()) + " " + error());
    undo();
    if (!m_order.isEmpty()) return smokeFailure("undo", QString::number(m_order.size()));
    redo();
    if (m_order.size()!=1) return smokeFailure("redo",QString::number(m_order.size()));
    if(m_numericScene&&m_compactScene){
        const auto first=key(m_order.at(0));
        const auto appendInk=[this]{
            begin(sample({80,100},0.5,3));append(sample({115,135},0.7,4));finish();
            return m_order.size()==2&&m_liveIds==m_order&&m_sceneSlots.size()==2&&!m_sceneWireRevision.isEmpty();
        };
        const auto before=m_preparedGroups.value(first).generation;
        if(!appendInk()||m_preparedGroups.value(first).generation!=before)
            return smokeFailure("compact append","existing group rebuilt");
        undo();
        // A dropped count and a stale revision with the right count must
        // both recover from a snapshot when a real pen commit arrives.
        for(bool wrongCount:{true,false}){
            const auto prior=m_preparedGroups.value(first).generation;
            if(wrongCount)m_liveIds={};else m_sceneWireRevision=QStringLiteral("stale");
            if(!appendInk()||m_preparedGroups.value(first).generation==prior)
                return smokeFailure("append reset recovery","unmatched retained prefix");
            undo();
            if(m_order.size()!=1||m_liveIds!=m_order||m_sceneSlots.size()!=1)
                return smokeFailure("append undo recovery","unexpected retained order");
        }
        std::fprintf(stderr,"Compact scene append, mismatched prefix reset and undo: PASS\n");
    }
    // Stall the persistence lane while the event loop does more input work.
    // The second revision supersedes the first completion without dropping
    // either editor change; waiting here is only for the test's assertion.
    auto gate=std::make_shared<QSemaphore>();
    m_saveWorker.start([gate]{gate->acquire();});
    m_save.stop();autosave();
    int publications=0;
    const auto connection=connect(this,&CanvasItem::notebookPageSaved,this,[&]{++publications;});
    undo();redo();
    m_save.stop();autosave();
    const bool coalesced=m_autosaveRunning&&m_autosavePending;
    bool responsive=false;
    QEventLoop ready;
    QTimer::singleShot(0,&ready,[&]{responsive=m_autosaveRunning;ready.quit();});
    ready.exec();
    gate->release();
    const auto awaitSave=[this]{
        QElapsedTimer deadline;deadline.start();
        while(m_autosaveRunning&&deadline.elapsed()<5000){
            QEventLoop wait;
            QTimer::singleShot(5,&wait,&QEventLoop::quit);
            wait.exec();
        }
        return !m_autosaveRunning;
    };
    const bool completed=awaitSave();
    disconnect(connection);
    if(!coalesced||!responsive||!completed||publications!=1||notebookStatus()!=tr("Saved on this device"))
        return smokeFailure("ordered background autosave",notebookStatus());
    // Keep the readable backup while forcing a native file-open failure.
    // Retry must still save the edit instead of treating it as clean.
    const auto holding=path+".autosave-test";
    if(!QFile::rename(path,holding))return smokeFailure("autosave failure fixture","backup");
    if(!QDir().mkdir(path)){QFile::rename(holding,path);return smokeFailure("autosave failure fixture","directory");}
    undo();
    m_save.stop();autosave();
    const bool rejected=awaitSave()&&notebookStatus()==tr("Save failed")&&m_order.isEmpty();
    const bool restored=QDir().rmdir(path)&&QFile::rename(holding,path);
    if(!rejected||!restored)return smokeFailure("failed background autosave",notebookStatus());
    m_save.stop();autosave();
    if(!awaitSave()||notebookStatus()!=tr("Saved on this device"))
        return smokeFailure("retry background autosave",notebookStatus());
    // A vanished existing notebook is not permission to invent a new
    // file from the active page. Restoring it should let the same save retry.
    if(!QFile::rename(path,holding))return smokeFailure("missing notebook fixture","backup");
    redo();
    m_save.stop();autosave();
    const bool missingRejected=awaitSave()&&notebookStatus()==tr("Save failed")&&!QFileInfo::exists(path);
    const bool movedBack=QFile::rename(holding,path);
    if(!missingRejected||!movedBack)return smokeFailure("missing notebook autosave",notebookStatus());
    m_save.stop();autosave();
    if(!awaitSave()||notebookStatus()!=tr("Saved on this device")||m_order.size()!=1)
        return smokeFailure("restored notebook autosave",notebookStatus());
    undo();
    // Reopening while a save is still running must take an ordered
    // persistence barrier and not deliver its stale completion afterwards.
    redo();
    m_save.stop();autosave();
    if (!open(QUrl::fromLocalFile(path))) return smokeFailure("reopen after background autosave",error());
    std::fprintf(stderr,"Ordered background notebook autosave (coalesce, retry, reopen barrier): PASS\n");
    if (m_order.size()!=1) return smokeFailure("reopened objects",QString::number(m_order.size()));
    const auto originalView=m_view;
    if(!navigate(m_view,{40,60},{120,160},1.75)||m_view==originalView)return smokeFailure("navigate","view unchanged");
    const auto expectedView=m_view;
    QTemporaryDir other;
    if(!other.isValid()||!open(QUrl::fromLocalFile(other.filePath("other.canvas")))||
       m_view!=originalView||!m_order.isEmpty())return smokeFailure("independent notebook view","view leaked between notebooks");
    if(!open(QUrl::fromLocalFile(path))||m_view!=expectedView||m_order.size()!=1)
        return smokeFailure("restore notebook view","pan or zoom was lost");
    // Restore the original viewport so subsequent renderer fixtures
    // continue to test their existing world-space coordinates.
    if(!canvas_view(json(originalView).constData()))return smokeFailure("reset fixture view",error());
    reload();
    if(!save())return smokeFailure("save fixture view",error());
    std::fprintf(stderr,"Notebook viewport persistence: PASS\n");
    return true;
}
// Shell scenario: UI-selected parameters must reach the actual ink
// plugin and raster output, not merely update a label.
bool CanvasItem::shellDeferredParameter() {
    if(m_tool!="phenix.ink.pen")return false;
    const auto count=m_order.size();
    const auto value=[&]{return menu(m_tool).value("panel").toMap().value("values").toMap().value("width").toDouble();};
    const double previous=value();
    begin(sample({320,180},1.,10));append(sample({460,180},1.,20));
    if(!setParameter(m_tool,"width",7.)||!m_drawing||value()!=previous)return false;
    finish();
    return m_order.size()==count+1 && value()==7.;
}
// Exercise the same navigation path as a pinch while settings are open.
bool CanvasItem::shellPreviewNavigation(double factor) {
    return navigate(m_view,QPointF(400,240),QPointF(400,240),factor,true);
}
void CanvasItem::shellClearParameterPreviews() {m_parameterPreviews.clear();}
bool CanvasItem::shellParameterStroke() {
    if(m_tool!="phenix.ink.pen")return false;
    const auto count=m_order.size();
    begin(sample({80,120},1.,10));append(sample({240,120},1.,20));finish();
    if(m_order.size()!=count+1)return false;
    QImage image(320,200,QImage::Format_ARGB32_Premultiplied);image.fill(Qt::white);
    {QPainter painter(&image);paint(&painter);}
    const auto pixel=image.pixelColor(160,120);
    const auto expected=QColor(220,150,150);
    const bool ok=std::abs(pixel.red()-expected.red())<=2&&std::abs(pixel.green()-expected.green())<=2&&std::abs(pixel.blue()-expected.blue())<=2
        &&image.pixelColor(160,124)!=QColor(Qt::white)&&image.pixelColor(160,128)==QColor(Qt::white);
    std::fprintf(stderr,"UI parameter stroke: %s (%d,%d,%d)\n",ok?"PASS":"FAIL",pixel.red(),pixel.green(),pixel.blue());
    return ok;
}
bool CanvasItem::pluginGallery(const QString &path,const QString &artifactDir) {
    const auto cases=object(canvas_scenario_catalog()).value("cases").toArray();
    if(cases.isEmpty()||!QDir().mkpath(artifactDir))return false;
    QFile manifest(artifactDir+"/manifest.tsv");
    if(!manifest.open(QIODevice::WriteOnly|QIODevice::Text))return false;
    QTextStream out(&manifest);
    out<<"tool\tmethod\tdevice\tindex\tfile\tpixel_sha256\tblank\tvisible_objects\n";
    bool ok=true;size_t rendered=0;
    for(const auto &entry:cases){
        const auto row=entry.toObject();
        const auto tool=row.value("tool").toString();
        const auto index=row.value("index").toInteger(-1);
        if(tool.isEmpty()||index<0||!canvas_scenario_replay(tool.toUtf8().constData(),size_t(index),path.toUtf8().constData())){
            std::fprintf(stderr,"scenario replay failed: %s/%lld\n",qPrintable(tool),static_cast<long long>(index));ok=false;continue;
        }
        // Fresh editor and independent presentation cache for every case.
        cancel();m_save.stop();m_open=true;m_tool=tool;m_error.clear();
        m_groups.clear();m_preparedGroups.clear();m_preparedOverlay.clear();m_overlay={};
        m_images.clear();m_cache={};m_cachedCount=0;m_viewCache.clear();m_worldTiles.clear();m_tileAnchorValid=false;
        m_order={};m_liveIds={};m_view={};m_sceneBounds.reset();m_sceneSlots.clear();
        if(!canvas_contact_rendering(true)){ok=false;continue;}
        reload(true);
        if(!m_error.isEmpty()){ok=false;continue;}
        QImage image(640,480,QImage::Format_ARGB32_Premultiplied);
        const QColor paper("#faf9f4");image.fill(paper);
        {QPainter painter(&image);paint(&painter);}
        if(tool=="phenix.ink.highlighter"&&row.value("method").toString()=="overlapping-strokes"){
            const auto single=image.pixelColor(40,50);
            if(m_order.size()!=2||single==paper||single!=image.pixelColor(70,50)||single!=image.pixelColor(70,35)){
                std::fprintf(stderr,"Highlighter overlap must preserve opacity and two object identities\n");ok=false;
            }
        }
        if(tool=="phenix.ink.pencil"&&row.value("method").toString()=="pigment-buildup"){
            bool historyOk=m_order.size()==4;
            for(int pass=0;pass<3;++pass)historyOk=canvas_undo()&&historyOk;
            reload();
            QImage single(image.size(),image.format());single.fill(paper);
            {QPainter painter(&single);paint(&painter);}
            historyOk=historyOk&&m_order.size()==1;
            bool darker=false,monotonic=true;
            for(int y=0;y<image.height();++y){
                for(int x=0;x<image.width();++x){
                    const auto a=single.pixelColor(x,y),b=image.pixelColor(x,y);
                    darker|=b.red()<a.red();
                    // Allow one least-significant-bit rounding difference
                    // in the native premultiplied-alpha implementation.
                    monotonic&=b.red()<=a.red()+1&&b.green()<=a.green()+1&&b.blue()<=a.blue()+1;
                    monotonic&=b.red()>=89&&b.green()>=89&&b.blue()>=89;
                }
            }
            for(int pass=0;pass<3;++pass)historyOk=canvas_redo()&&historyOk;
            reload();
            QImage restored(image.size(),image.format());restored.fill(paper);
            {QPainter painter(&restored);paint(&painter);}
            if(!historyOk||!darker||!monotonic||restored!=image||m_order.size()!=4){
                std::fprintf(stderr,"Graphite buildup must darken toward pigment color and undo/redo exactly\n");ok=false;
            }
            if(!single.save(artifactDir+"/"+QString("%1-%2-single.png").arg(tool).arg(index)))ok=false;
        }
        const auto file=QString("%1-%2.png").arg(tool).arg(index);
        if(!image.save(artifactDir+"/"+file)){ok=false;continue;}
        const auto bytes=QByteArray::fromRawData(reinterpret_cast<const char*>(image.constBits()),image.sizeInBytes());
        const auto digest=QCryptographicHash::hash(bytes,QCryptographicHash::Sha256).toHex();
        bool blank=true;
        for(int y=0;y<image.height()&&blank;++y){
            const auto *pixels=reinterpret_cast<const QRgb*>(image.constScanLine(y));
            for(int x=0;x<image.width();++x)if(pixels[x]!=paper.rgba()){blank=false;break;}
        }
        out<<tool<<'\t'<<row.value("method").toString()<<'\t'<<row.value("device").toString()<<'\t'<<index<<'\t'<<file<<'\t'<<digest<<'\t'<<(blank?1:0)<<'\t'<<m_order.size()<<'\n';
        ++rendered;
    }
    out.flush();
    std::fprintf(stderr,"plugin gallery: %zu/%lld rendered\n",rendered,static_cast<long long>(cases.size()));
    return ok&&rendered==size_t(cases.size())&&out.status()==QTextStream::Ok;
}
// Standalone canvas-adapter replay. No QML shell, imported bindings,
// implicit notebook writes or arbitrary native action dispatch.
bool CanvasItem::nativeDiagnosticReplay(const QByteArray &bytes,const QString &scratch) {
    const auto parsed=QJsonDocument::fromJson(bytes);
    if(!parsed.isObject())return fail("Invalid diagnostic JSON");
    const auto bundle=parsed.object(),native=bundle.value("native").toObject();
    const auto meta=native.value("metadata").toObject();
    const auto events=native.value("events").toArray();
    if(native.value("truncated").toBool()||events.isEmpty()||events.size()>40000)
        return fail("Empty or truncated native trace");
    if(meta.value("bindings").toArray()!=InputAdapter::defaults())
        return fail("Native replay currently requires standard input bindings");
    const auto w=meta.value("width").toDouble(),h=meta.value("height").toDouble();
    if(w<1||h<1||w>8192||h>8192)return fail("Unsupported recorded viewport");
    auto last=0.;
    auto validPoint=[](const QJsonObject &e){
        return e.value("x").isDouble()&&e.value("y").isDouble()&&
            std::abs(e.value("x").toDouble())<=100000.&&std::abs(e.value("y").toDouble())<=100000.;
    };
    // Preflight unsupported operations before mutating even the scratch
    // editor. Timing capped at ten minutes; no event can run host code.
    for(const auto &value:events){
        const auto e=value.toObject();const auto kind=e.value("kind").toString();
        const auto elapsed=e.value("elapsed_us").toDouble(-1);
        if(elapsed<last||elapsed>600000000.)return fail("Native replay duration/order unsupported");
        last=elapsed;
        const auto phase=e.value("phase").toInt();
        if(kind=="tablet"){
            if(!validPoint(e)||e.value("over_chrome").toBool()||!e.value("enabled").toBool()||
                (phase!=QEvent::TabletPress&&phase!=QEvent::TabletMove&&phase!=QEvent::TabletRelease)||
                e.value("device").toInt(-1)<0||e.value("device").toInt()>63||
                (e.value("pointer_type").toInt()!=int(QPointingDevice::PointerType::Pen)&&
                 e.value("pointer_type").toInt()!=int(QPointingDevice::PointerType::Eraser))||
                e.value("pressure").toDouble(-1)<0||e.value("pressure").toDouble()>1||
                std::abs(e.value("x_tilt").toDouble())>90||std::abs(e.value("y_tilt").toDouble())>90)
                return fail("Unsupported tablet event in native replay");
        }else if(kind=="mouse"){
            if(!validPoint(e)||e.value("source").toInt()!=int(Qt::MouseEventNotSynthesized)||
                (phase!=QEvent::MouseButtonPress&&phase!=QEvent::MouseMove&&phase!=QEvent::MouseButtonRelease))
                return fail("Unsupported mouse event in native replay");
        }else if(kind=="touch"){
            return fail("Timed replay does not yet support touch events. Try semantic replay with the recorded build instead.");
        }else if(kind=="key"){
            if(e.value("key").toInt()!=Qt::Key_Escape||(phase!=QEvent::KeyPress&&phase!=QEvent::KeyRelease))
                return fail("Native replay currently supports only Escape key events");
        }else if(kind=="pen_context_hold"||kind=="parameter_apply"||kind=="tool_select"||kind=="undo"||kind=="redo"||
                 kind=="preview"||kind=="commit"||kind=="gesture_begin"||kind=="gesture_end"||
                 kind=="parameter_preview_request"||kind=="parameter_preview_busy"||
                 kind=="parameter_preview_result"||kind=="frame_swapped_notified"||kind=="error"){
            // Preview telemetry is observable but never dispatched in
            // the standalone adapter, which has no settings shell.
        }else return fail("Unsupported native event: "+kind);
        if((kind=="mouse"||kind=="tablet"||kind=="key")&&
            (e.value("source_ms").toDouble(-1)<0||e.value("source_ms").toDouble()>9007199254740991.))
            return fail("Invalid native source timestamp");
    }
    const auto &semantic=bundle.value("semantic").toObject();
    // Direct native command replay does not execute semantic actions.
    // Parameter/tool changes are routed through ordinary CanvasItem APIs.
    for(const auto &v:semantic.value("events").toArray()){
        const auto command=v.toObject().value("command").toObject();
        if(command.value("kind").toString()=="action")return fail("Native action replay is not yet supported");
    }
    const auto sheet=meta.value("sheet").toArray();
    const double paperWidth=sheet.size()==2?sheet.at(0).toDouble(-1.):-1.,
                 paperHeight=sheet.size()==2?sheet.at(1).toDouble(-1.):-1.;
    if(meta.contains("sheet")&&(sheet.size()!=2||
        !std::isfinite(paperWidth)||!std::isfinite(paperHeight)||
        !((paperWidth==0.&&paperHeight==0.)||(paperWidth>0.&&paperHeight>0.&&
            paperWidth<=10000.*UnitsPerMillimetre&&paperHeight<=10000.*UnitsPerMillimetre))))
        return fail("Invalid recorded page size");
    if(!canvas_diagnostic_native_start(canvas_build::revision(),bytes.constData(),scratch.toUtf8().constData()))
        return fail(nativeGestureError("Native replay initialization","failed"));
    m_nativeReplay=true;m_open=true;
    if(window())window()->resize(qRound(w),qRound(h));
    setSize({w,h});
    const auto catalog=object(canvas_tools());
    m_tools=catalog.value("tools").toArray().toVariantList();
    if(!installBindings(InputAdapter::defaults()))return false;
    m_input.reset();
    m_tool=meta.value("tool").toString();
    if(!isGesture(m_tool))return fail("Unknown recorded active tool");
    m_fingerDraw=meta.value("finger_draw").toBool();m_rotationEnabled=meta.value("rotation_enabled").toBool();m_snapViewRotation=meta.value("snap_view_rotation").toBool(false);
    const auto context=semantic.value("initial_context").toObject();
    m_quickDraw=context.value("quick_draw").toBool();
    m_precision=context.value("precision").toDouble(1.);
    const auto grid=context.value("paper_grid").toArray();
    if(grid.size()==3)m_paper=canvas_paper::Style::fromPreferences({
        {"pattern",grid[0].toInt()},{"x",grid[1].toDouble()},{"y",grid[2].toDouble()}
    });
    m_sheet=sheet.size()==2?QRectF(0.,0.,paperWidth,paperHeight):QRectF();
    const QColor fallback(meta.value("paper_fallback").toString());
    if(fallback.isValid()&&fallback.alpha()==255)m_paper.color=fallback;
    refreshDocumentPaint();
    if(!m_documentPaint.value("catalog").toMap().contains("page_pattern")){
        // The recording holds the lattice, the replayed notebook does not.
        m_patternLayers.reset();
        if(const auto rgb=m_documentPaint.value("pattern_rgb").toList();rgb.size()==3){
            auto layers=m_paper.layers();
            for(auto &layer:layers)layer.color=QColor(rgb[0].toInt(),rgb[1].toInt(),rgb[2].toInt());
            m_patternLayers=layers;
        }
    }
    syncPaperFill();
    reload(true);
    // Keep scoped synthetic devices alive across the entire replay.
    std::map<int,std::unique_ptr<QPointingDevice>> devices;
    QElapsedTimer clock;clock.start();
    for(const auto &value:events){
        const auto e=value.toObject();const auto kind=e.value("kind").toString();
        const auto target=qint64(e.value("elapsed_us").toDouble());
        while(clock.nsecsElapsed()/1000<target){
            const auto remaining=target-clock.nsecsElapsed()/1000;
            if(remaining<=0)break;
            QEventLoop loop;QTimer::singleShot(int(std::min<qint64>(20,(remaining+999)/1000)),&loop,&QEventLoop::quit);loop.exec();
        }
        const auto phase=QEvent::Type(e.value("phase").toInt());
        const QPointF pos(e.value("x").toDouble(),e.value("y").toDouble());
        const auto mods=Qt::KeyboardModifiers::fromInt(e.value("modifiers").toInt());
        const auto buttons=Qt::MouseButtons::fromInt(e.value("buttons").toInt());
        const auto button=Qt::MouseButton(e.value("button").toInt());
        const auto timestamp=ulong(e.value("source_ms").toDouble());
        if(kind=="tablet"){
            const int id=e.value("device").toInt();
            auto &device=devices[id];
            if(!device){
                auto caps=QInputDevice::Capabilities::fromInt(e.value("capabilities").toInt(
                    int(QInputDevice::Capability::Position|QInputDevice::Capability::Pressure|
                        QInputDevice::Capability::XTilt|QInputDevice::Capability::YTilt)));
                device=std::make_unique<QPointingDevice>("Diagnostic stylus",1000+id,QInputDevice::DeviceType::Stylus,
                    QPointingDevice::PointerType(e.value("pointer_type").toInt()),caps,1,3);
            }
            const auto scene=mapToScene(pos);
            QTabletEvent event(phase,device.get(),scene,scene,e.value("pressure").toDouble(),e.value("x_tilt").toDouble(),
                e.value("y_tilt").toDouble(),0,e.value("rotation").toDouble(),0,mods,button,buttons);
            event.setTimestamp(timestamp);eventFilter(m_window.data(),&event);
        }else if(kind=="mouse"){
            QMouseEvent event(phase,pos,pos,button,buttons,mods);event.setTimestamp(timestamp);
            if(phase==QEvent::MouseButtonPress)mousePressEvent(&event);
            else if(phase==QEvent::MouseButtonRelease)mouseReleaseEvent(&event);
            else mouseMoveEvent(&event);
        }else if(kind=="key"){
            QKeyEvent event(phase,e.value("key").toInt(),mods,QString(),e.value("repeat").toBool());
            event.setTimestamp(timestamp);
            if(phase==QEvent::KeyPress)keyPressEvent(&event);else keyReleaseEvent(&event);
        }else if(kind=="pen_context_hold"){
            if(!consumePenContext(false))return fail("Recorded pointer hold did not match a settings or selection target");
        }else if(kind=="parameter_apply"){
            if(!setParameter(e.value("tool").toString(),e.value("key").toString(),e.value("value").toVariant()))return false;
        }else if(kind=="tool_select"){
            if(!isGesture(e.value("tool").toString()))return fail("Unknown replay tool");
            setTool(e.value("tool").toString());
        }else if(kind=="undo"&&!e.value("routed").toBool())undo();
        else if(kind=="redo"&&!e.value("routed").toBool())redo();
        // Recorded preview and frame timings are observations; the Qt
        // timers run independently instead of forcing recorded frames.
    }
    if(m_drawing||m_navigating)return fail("Native replay ended during a gesture");
    if(!canvas_diagnostic_native_finish(bytes.constData()))return fail(nativeGestureError("Native replay verification","diverged"));
    std::fprintf(stderr,"Native diagnostic replay: PASS (%lld events)\n",static_cast<long long>(events.size()));
    return true;
}
bool CanvasItem::inputScenario(const QString &name,const QString &path,const QString &artifactDir) {
    auto check=[&](bool ok,const char *step){
        std::fprintf(stderr,"input/%s: %s: %s\n",qPrintable(name),step,ok?"PASS":"FAIL");
        return ok;
    };
    // A quick shape commits an unpainted mathematical definition and a
    // painted appearance. Test both storage and visible content.
    auto paintedIds=[&](){
        QStringList result;
        for(const auto &id:m_order){
            const auto k=key(id);
            const auto g=m_preparedGroups.constFind(k);
            if(g!=m_preparedGroups.cend()){
                if(!g->primitives.empty())result.append(k);
            }else if(!m_groups.value(k).value("paths").toArray().isEmpty())result.append(k);
        }
        return result;
    };
    if(!check(open(QUrl::fromLocalFile(path)),"open")) return false;
    if(!check(installBindings(InputAdapter::defaults()),"default profile")) return false;
    setTool("phenix.ink.pen");
    auto keyEvent=[&](int key,Qt::KeyboardModifiers mods,bool down){
        QKeyEvent event(down?QEvent::KeyPress:QEvent::KeyRelease,key,mods);
        if(down) keyPressEvent(&event);else keyReleaseEvent(&event);
    };
    auto mouse=[&](QEvent::Type type,QPointF p,Qt::MouseButton button,Qt::MouseButtons buttons,Qt::KeyboardModifiers mods=Qt::NoModifier){
        QMouseEvent event(type,p,p,button,buttons,mods);
        if(type==QEvent::MouseButtonPress)mousePressEvent(&event);
        else if(type==QEvent::MouseButtonRelease)mouseReleaseEvent(&event);
        else mouseMoveEvent(&event);
    };
    auto drag=[&](QPointF a,QPointF b,Qt::MouseButton button=Qt::LeftButton){
        mouse(QEvent::MouseButtonPress,a,button,button);
        mouse(QEvent::MouseMove,b,Qt::NoButton,button);
        mouse(QEvent::MouseButtonRelease,b,button,Qt::NoButton);
    };
    bool ok=true;
    if(name=="hover"){
        QPointingDevice pen("Hover edge pen",812,QInputDevice::DeviceType::Stylus,
            QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|
            QInputDevice::Capability::Pressure|QInputDevice::Capability::XTilt|QInputDevice::Capability::YTilt,1,3);
        auto tabletMove=[&](QPointF p){
            const auto scene=mapToScene(p);
            QTabletEvent event(QEvent::TabletMove,&pen,scene,scene,0.,15,20,0.,0.,0,Qt::NoModifier,Qt::NoButton,Qt::NoButton);
            QCoreApplication::sendEvent(m_window.data(),&event);
        };
        auto center=[&](){
            const auto groups=m_hover.value("groups").toArray();
            if(groups.isEmpty())return QPointF(qQNaN(),qQNaN());
            const auto bounds=groups.first().toObject().value("bounds").toArray();
            if(bounds.size()!=4)return QPointF(qQNaN(),qQNaN());
            const auto at=QPointF((bounds[0].toDouble()+bounds[2].toDouble())/2.,
                                  (bounds[1].toDouble()+bounds[3].toDouble())/2.);
            return viewTransform(m_view).map(at);
        };
        auto tracks=[&](QPointF pos,const char *label){
            tabletMove(pos);
            return check(QLineF(center(),pos).length()<0.02,label);
        };
        // A footprint can stay internally correct while the displayed
        // backing texture is stale. Wait for the update the event actually
        // schedules before grabbing the rendered window.
        // Avoid the offscreen fixture's separate synthetic mouse hovering
        // at (0,0), which would displace the injected tablet's cursor.
        setAcceptHoverEvents(false);
        m_window->show();
        QCoreApplication::processEvents();
        const auto bareFrame=m_window->grabWindow();
        ok &= check(!bareFrame.isNull(),"exposed Qt window for hover raster");
        int renderedFrames=0;
        const auto rendered=connect(m_window.data(),&QQuickWindow::afterRendering,this,[&]{++renderedFrames;});
        const auto frameRing=[&](QPointF p){
            const auto before=renderedFrames;
            tabletMove(p);
            QElapsedTimer timeout;timeout.start();
            while(renderedFrames==before&&timeout.elapsed()<1000)QCoreApplication::processEvents(QEventLoop::AllEvents,20);
            if(!check(renderedFrames>before,"each within-radius event schedules a real Qt frame"))return QRect();
            const auto frame=m_window->grabWindow();
            if(!artifactDir.isEmpty()){
                QDir().mkpath(artifactDir);
                bareFrame.save(artifactDir+"/hover-bare.png");
                frame.save(artifactDir+"/hover-"+QString::number(p.x())+".png");
            }
            if(frame.size()!=bareFrame.size())return QRect();
            QRect ring;
            const auto dpr=frame.devicePixelRatio();
            const auto region=QRectF(p-QPointF(64,64),QSizeF(128,128));
            const auto pixels=QRectF(region.topLeft()*dpr,region.size()*dpr).toAlignedRect().intersected(frame.rect());
            for(int y=pixels.top();y<=pixels.bottom();++y)for(int x=pixels.left();x<=pixels.right();++x)
                if(frame.pixel(x,y)!=bareFrame.pixel(x,y))ring=ring.united(QRect(x,y,1,1));
            return ring;
        };
        ok &= check(setParameter("phenix.ink.pen","width",80.),"wide brush for small event deltas");
        QCoreApplication::processEvents();
        const QPointF origin(300,215);
        const auto firstRing=frameRing(origin);
        std::fprintf(stderr,"input/hover: raster bounds (%d,%d) %dx%d (logical viewport %.0fx%.0f)\n",
            firstRing.x(),firstRing.y(),firstRing.width(),firstRing.height(),width(),height());
        ok &= check(firstRing.width()>22,"large hover ring really appears in window pixels");
        for(int dx=2;dx<=10;dx+=2){
            const auto moved=frameRing(origin+QPointF(dx,0));
            const auto pixels=qRound(dx*m_window->devicePixelRatio());
            ok &= check(!moved.isEmpty()&&moved==firstRing.translated(pixels,0),
                "rendered large ring follows each delivered 2px advance below its radius");
        }
        disconnect(rendered);
        setAcceptHoverEvents(true);

        ok &= check(setParameter("phenix.ink.pen","width",18.),"large brush size");
        for(int x:{253,255,257,259})ok &= tracks({double(x),210.},"equal hover increments across raster-tile coordinate");
        ok &= tracks({width()-3.,210.},"viewport edge does not clamp ring center");
        ok &= tracks({width()-1.,210.},"last inside viewport pixel remains centered");
        tabletMove({width()+1.,210.});
        ok &= check(m_hover.isEmpty()&&!m_penHoverValid,"outside viewport clears previous native ring and pen anchor");
        ok &= tracks({width()-1.,210.},"returning from outside correctly restores the ring");

        QQuickItem chrome(this);
        chrome.setPosition({400,100});chrome.setSize({100,180});
        setInputExclusion(&chrome);
        ok &= tracks({397,200},"sidebar proximity does not clamp ring center");
        ok &= tracks({399,200},"last inside sidebar boundary remains centered");
        tabletMove({401,200});
        ok &= check(m_hover.isEmpty()&&!m_penHoverValid,"sidebar clears previous native ring and pen anchor");
        ok &= tracks({399,200},"leaving sidebar restores the ring immediately");
        observeNativeBarrel({},false,false,true);
        ok &= check(m_hover.isEmpty()&&!m_penHoverValid,"native Android hover-exit reset clears the visible ring and anchor");
        setInputExclusion(nullptr);

        ok &= check(addNotebookPage({{"size","iso"},{"number",4}})&&!m_sheet.isEmpty(),
                    "finite page for paper clipping");
        const auto page=viewTransform(m_view).mapRect(m_sheet);
        const auto y=page.center().y();
        const auto edge=page.right();
        ok &= check(edge>5.&&edge<width()-5.,"finite page edge lies inside viewport");
        auto render=[&](){
            QImage image(size().toSize(),QImage::Format_ARGB32_Premultiplied);
            image.fill(Qt::transparent);
            QPainter painter(&image);
            paint(&painter);
            return image;
        };
        ok &= check(setParameter("phenix.ink.pen","width",80.),"wide enough for measurable finite paper clipping");
        const auto noRing=render();
        ok &= tracks({edge-3.,y},"finite paper edge does not clamp center");
        ok &= tracks({edge-1.,y},"inside finite paper edge remains centered");
        ok &= tracks({edge+1.,y},"paper clip does not move center back inside");
        const auto withRing=render();
        int insideDiff=0,outsideDiff=0;
        for(int py=qMax(0,qFloor(y)-20);py<qMin(withRing.height(),qCeil(y)+20);++py)
            for(int px=qMax(0,qFloor(edge)-20);px<qMin(withRing.width(),qCeil(edge)+20);++px)
                if(withRing.pixel(px,py)!=noRing.pixel(px,py)){
                    if(px+0.5<edge-1.)++insideDiff;
                    if(px+0.5>edge+1.)++outsideDiff;
                }
        ok &= check(insideDiff>0&&outsideDiff==0,"ring keeps its clipped arc inside finite paper only");
        return ok;
    }else if(name=="diagnostic"){
        if(!check(startDiagnostic(),"start opt-in recording"))return false;
        QPointingDevice pen("Diagnostic pen",777,QInputDevice::DeviceType::Stylus,
            QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure|
            QInputDevice::Capability::XTilt|QInputDevice::Capability::YTilt,1,3);
        auto tablet=[&](QEvent::Type type,QPointF p,double pressure,Qt::MouseButton button,Qt::MouseButtons buttons){
            auto scene=mapToScene(p);
            QTabletEvent event(type,&pen,scene,scene,pressure,15,20,0,0,0,Qt::NoModifier,button,buttons);
            eventFilter(m_window.data(),&event);
        };
        tablet(QEvent::TabletPress,{30,40},.25,Qt::LeftButton,Qt::LeftButton);
        tablet(QEvent::TabletMove,{90,50},.8,Qt::NoButton,Qt::LeftButton);
        preview();
        tablet(QEvent::TabletRelease,{120,90},0.,Qt::LeftButton,Qt::NoButton);
        ok &= check(m_order.size()==1,"pressure stroke committed once");
        for(int i=1;i<=16;++i)ok &= setParameter("phenix.ink.pen","width",double(i));
        {
            QEventLoop completion;
            const auto ready=connect(this,&CanvasItem::parameterPreviewsReady,&completion,&QEventLoop::quit,
                Qt::QueuedConnection);
            const QVariantList requests{QVariantMap{{"tool","phenix.ink.pen"},{"key","width"},
                {"width",160},{"height",64}}};
            const bool accepted=requestParameterPreviews(requests);
            ok &= check(accepted&&!requestParameterPreviews(requests),"record async preview request and backpressure");
            if(accepted){
                QTimer::singleShot(5000,&completion,&QEventLoop::quit);
                completion.exec();
            }
            disconnect(ready);
            ok &= check(!m_previewInFlight,"parameter preview completed");
        }
        drag({150,80},{220,110});
        mouse(QEvent::MouseButtonPress,{30,150},Qt::LeftButton,Qt::LeftButton);
        keyEvent(Qt::Key_Escape,Qt::NoModifier,true);keyEvent(Qt::Key_Escape,Qt::NoModifier,false);
        mouse(QEvent::MouseButtonRelease,{70,150},Qt::LeftButton,Qt::NoButton);
        ok &= check(m_order.size()==2&&!m_drawing,"canceled input adds no stroke");
        undo();redo();
        const auto before=m_order;
        ok &= check(stopDiagnostic()&&diagnosticAvailable()&&!diagnosticRecording(),"stop retains local bundle");
        if(!ok)return false;
        const auto bundle=QJsonDocument::fromJson(m_diagnosticBytes).object();
        const auto raw=bundle.value("native").toObject().value("events").toArray();
        auto countKind=[&](const QString &kind){
            return std::count_if(raw.begin(),raw.end(),[&](const auto &event){return event.toObject().value("kind").toString()==kind;});
        };
        ok &= check(countKind("tablet")==3&&countKind("preview")>=1&&countKind("commit")==2&&countKind("key")>=2&&countKind("parameter_apply")==16,
            "native input, preview, commit and cancellation recorded");
        ok &= check(countKind("parameter_preview_request")==1&&countKind("parameter_preview_busy")==1&&
            countKind("parameter_preview_result")==1,"native trace includes all settings preview stages");
        ok &= check(canvas_diagnostic_verify(canvas_build::revision(),m_diagnosticBytes.constData()),"bundle verifies in independent Rust editor");
        if(!ok)std::fprintf(stderr,"%s\n",qPrintable(nativeGestureError("Diagnostic replay","failed")));
        ok &= check(m_order==before,"replay leaves original notebook unchanged");
        const auto bytes=m_diagnosticBytes;
        ok &= check(!saveDiagnostic(QUrl::fromLocalFile(path+"/missing/trace.json"))&&m_diagnosticBytes==bytes,
            "failed export retains pending trace");
        const auto dest=artifactDir.isEmpty()?path+".diagnostic.json":artifactDir+"/qt-diagnostic.json";
        if(!artifactDir.isEmpty())QDir().mkpath(artifactDir);
        ok &= check(saveDiagnostic(QUrl::fromLocalFile(dest))&&!diagnosticAvailable(),"explicit local export");
        QFile exported(dest);
        ok &= check(exported.open(QIODevice::ReadOnly)&&exported.readAll()==bytes,"exported bytes equal verified bundle");
        const auto firstPage=m_pages.value("active").toString();
        ok &= check(addNotebookPage({{"size","iso"},{"number",4}})&&
                    m_pages.value("active").toString()!=firstPage&&!m_sheet.isEmpty(),"add finite second page");
        const auto finitePage=m_pages.value("active").toString();
        const auto mid=QPointF(width()/2.,height()/2.);
        ok &= check(startDiagnostic(),"start diagnostic on finite second page");
        ok &= check(!canvas_notebook_page_action(payload(QVariantMap{{"action","switch"},{"id",firstPage}}).constData()),
                    "native notebook API rejects switching an active capture");
        ok &= check(!selectNotebookPage(firstPage)&&!addNotebookPage({})&&
                    m_pages.value("active").toString()==finitePage&&diagnosticRecording(),"reject navigation while recording");
        drag(mid-QPointF(24,16),mid+QPointF(20,14));
        ok &= check(m_order.size()==1&&stopDiagnostic()&&diagnosticAvailable(),"stop finite-page capture");
        ok &= check(canvas_diagnostic_verify(canvas_build::revision(),m_diagnosticBytes.constData()),"replay finite capture after rejected navigation");
        const auto finiteBytes=m_diagnosticBytes;
        ok &= check(addNotebookPage({})&&m_sheet.isEmpty()&&m_diagnosticBytes==finiteBytes,
                    "pending capture survives switching to another page");
        ok &= check(!startDiagnostic()&&!m_error.isEmpty(),"new recording waits for pending decision");
        discardDiagnostic();
        ok &= check(!diagnosticAvailable()&&m_error.isEmpty(),"discard clears pending bytes and stale error");
        ok &= check(startDiagnostic(),"start again on non-first infinite page");
        drag(mid-QPointF(16,12),mid+QPointF(16,12));
        ok &= check(m_order.size()==1&&stopDiagnostic()&&
                    canvas_diagnostic_verify(canvas_build::revision(),m_diagnosticBytes.constData()),"new infinite capture is independently replayable");
        discardDiagnostic();
        ok &= check(startDiagnostic()&&setPaperStyle({{"pattern",2},{"x",32.},{"y",32.}})&&
                    stopDiagnostic()&&diagnosticAvailable()&&diagnosticPartial(),
                    "partial capture is disclosed after unsupported paper edit");
        discardDiagnostic();
        ok &= check(!diagnosticPartial(),"discard clears partial status");

    }else if(name=="mouse"){
        drag({30,40},{90,50});
        ok &= check(m_order.size()==1,"left drag creates ink");
        const auto before=m_view;
        drag({30,40},{80,80},Qt::MiddleButton);
        ok &= check(m_order.size()==1 && m_view!=before,"middle drag pans");
        mouse(QEvent::MouseButtonPress,{30,40},Qt::RightButton,Qt::RightButton);
        ok &= check(!m_drawing,"unbound right button does not draw");
        mouse(QEvent::MouseButtonRelease,{30,40},Qt::RightButton,Qt::NoButton);
    }else if(name=="keyboard"){
        drag({30,40},{90,50});
        keyEvent(Qt::Key_Z,Qt::ControlModifier,true);
        keyEvent(Qt::Key_Z,Qt::ControlModifier,false);
        ok &= check(m_order.isEmpty(),"Ctrl+Z undoes");
        keyEvent(Qt::Key_Y,Qt::ControlModifier,true);
        keyEvent(Qt::Key_Y,Qt::ControlModifier,false);
        ok &= check(m_order.size()==1,"Ctrl+Y redoes");
        keyEvent(Qt::Key_Space,Qt::NoModifier,true);
        mouse(QEvent::MouseButtonPress,{30,40},Qt::LeftButton,Qt::LeftButton);
        ok &= check(m_gesture.tool()=="phenix.navigation.pan","Space + drag resolves pan");
        keyEvent(Qt::Key_Space,Qt::NoModifier,false);
        mouse(QEvent::MouseMove,{80,80},Qt::NoButton,Qt::LeftButton);
        ok &= check(m_gesture.tool()=="phenix.navigation.pan","released modifier does not change gesture");
        mouse(QEvent::MouseButtonRelease,{80,80},Qt::LeftButton,Qt::NoButton);
        mouse(QEvent::MouseButtonPress,{40,60},Qt::LeftButton,Qt::LeftButton);
        keyEvent(Qt::Key_Escape,Qt::NoModifier,true);
        keyEvent(Qt::Key_Escape,Qt::NoModifier,false);
        mouse(QEvent::MouseButtonRelease,{90,80},Qt::LeftButton,Qt::NoButton);
        ok &= check(!m_drawing && m_order.size()==1,"Escape cancels without commit");
        // Reset the viewport for stable hit locations; verify the actual
        // Qt keyboard adapter plus selection plugin, not only Rust routing.
        canvas_view("{\"offset\":{\"x\":0,\"y\":0},\"scale\":1}");
        reload();
        drag({30,100},{90,100});
        keyEvent(Qt::Key_Q,Qt::NoModifier,true);
        mouse(QEvent::MouseButtonPress,{55,44},Qt::LeftButton,Qt::LeftButton);
        ok &= check(m_gesture.tool()=="phenix.selection.select"&&m_tool=="phenix.ink.pen",
            "Q temporarily selects without switching active ink");
        keyEvent(Qt::Key_Q,Qt::NoModifier,false);
        ok &= check(m_gesture.tool()=="phenix.selection.select","temporary selection stays latched through release");
        mouse(QEvent::MouseButtonRelease,{55,44},Qt::LeftButton,Qt::NoButton);
        ok &= check(m_order.size()==2&&m_tool=="phenix.ink.pen"&&!m_drawing,"temporary selection commits without adding ink");
        keyEvent(Qt::Key_Escape,Qt::NoModifier,true);
        keyEvent(Qt::Key_Escape,Qt::NoModifier,false);
        keyEvent(Qt::Key_V,Qt::NoModifier,true);
        keyEvent(Qt::Key_V,Qt::NoModifier,false);
        mouse(QEvent::MouseButtonPress,{55,44},Qt::LeftButton,Qt::LeftButton);
        mouse(QEvent::MouseButtonRelease,{55,44},Qt::LeftButton,Qt::NoButton);
        keyEvent(Qt::Key_Shift,Qt::ShiftModifier,true);
        mouse(QEvent::MouseButtonPress,{55,100},Qt::LeftButton,Qt::LeftButton,Qt::ShiftModifier);
        ok &= check(m_gesture.tool()=="phenix.selection.select"&&
            m_gesture.invocation().value("settings").toObject().value("operation").toString()=="add",
            "Shift invokes additive selection without switching tools");
        keyEvent(Qt::Key_Shift,Qt::NoModifier,false);
        mouse(QEvent::MouseButtonRelease,{55,100},Qt::LeftButton,Qt::NoButton);
        keyEvent(Qt::Key_Delete,Qt::NoModifier,true);
        keyEvent(Qt::Key_Delete,Qt::NoModifier,false);
        ok &= check(m_order.isEmpty(),"Delete removes both selected objects");
    }else if(name=="construction-adjust"){
        constexpr auto guide="phenix.geometry.construct.line";
        setTool(guide);
        setQuickDraw(false);
        ok &= check(setParameter(guide,"geometry_snap_distance",0.)&&setParameter(guide,"snap_property",QStringLiteral("off")),
                    "free segment without unrelated snaps");
        QPointingDevice device("Guide adjustment pen",1933,QInputDevice::DeviceType::Stylus,
            QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,1,3);
        auto tablet=[&](QEvent::Type type,QPointF p,double pressure,Qt::MouseButton trigger,Qt::MouseButtons held){
            const auto scene=mapToScene(p);
            QTabletEvent event(type,&device,scene,scene,pressure,0,0,0,0,0,Qt::NoModifier,trigger,held);
            eventFilter(m_window.data(),&event);
        };
        auto penDrag=[&](QPointF a,QPointF b){
            tablet(QEvent::TabletPress,a,.7,Qt::LeftButton,Qt::LeftButton);
            tablet(QEvent::TabletMove,b,.7,Qt::NoButton,Qt::LeftButton);
            preview();
            tablet(QEvent::TabletRelease,b,0.,Qt::LeftButton,Qt::NoButton);
        };
        const auto adjusting=[&](){return !m_interaction.value("accept_adjustment").toMap().isEmpty();};
        const QPointF a(95,150),b(260,150),moved(330,195);
        penDrag(a,b);
        const auto one=m_order;
        ok &= check(one.size()==3&&adjusting(),"normal pen placement leaves one guide and its endpoints pending");
        tablet(QEvent::TabletMove,b,0.,Qt::NoButton,Qt::NoButton);
        ok &= check(canvas_control_hit(guide,b.x(),b.y())&&!m_hover.value("groups").toArray().isEmpty(),
                    "pending endpoint is hittable by the host and responds to pen hover");
        penDrag(b,moved);
        ok &= check(m_order==one&&adjusting()&&!canvas_control_hit(guide,b.x(),b.y())&&canvas_control_hit(guide,moved.x(),moved.y()),
                    "dragging the endpoint edits the existing guide without switching tools");
        penDrag({440,250},moved);
        ok &= check(m_order==one&&!adjusting(),"blank pen stroke accepts without creating an extra guide");
        penDrag({455,240},{575,240});
        ok &= check(m_order.size()==6&&adjusting(),"next pen stroke can create another guide");
        penDrag({630,345},{630,345});
        ok &= check(m_order.size()==6&&!adjusting(),"blank pen tap still accepts");
        setQuickDraw(true);
        penDrag({100,345},{240,345});
        penDrag({100,410},{240,410});
        ok &= check(m_order.size()==12&&!adjusting(),"Quick Draw accepts automatically and draws consecutively");
    }else if(name=="construction-erase"){
        const QString guide="phenix.geometry.construct.line";
        const QString eraser="phenix.ink.eraser";
        setTool(guide);
        setQuickDraw(true);
        drag({58,60},{296,60});
        drag({58,141},{296,141});
        ok &= check(m_order.size()==6,"two guides and their endpoints drawn");
        ok &= check(canvas_contact_rendering(true),"accelerated native packet path");
        QPointingDevice device("Construction eraser pen",1932,QInputDevice::DeviceType::Stylus,
            QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,1,3);
        auto tablet=[&](QEvent::Type type,QPointF p,double pressure,Qt::MouseButton button,Qt::MouseButtons buttons,int native){
            const auto scene=mapToScene(p);
            QTabletEvent event(type,&device,scene,scene,pressure,0,0,0,0,0,Qt::NoModifier,button,buttons);
            handleTablet(&event,{native});
        };
        tablet(QEvent::TabletPress,{152,36},.7,Qt::ExtraButton3,Qt::ExtraButton3,3);
        tablet(QEvent::TabletMove,{152,87},.7,Qt::NoButton,Qt::LeftButton|Qt::ExtraButton3,1);
        preview();
        ok &= check(m_gesture.tool()==eraser&&m_tool==guide&&m_order.size()==6,"barrel activates Erase for one live stroke");
        const auto groups=m_preview.value("groups").toArray();
        const auto overlay=groups.isEmpty()?QJsonObject():groups.last().toObject();
        const auto bounds=overlay.value("bounds").toArray();
        ok &= check(m_preview.value("replace_overlay").toBool()&&
                    overlay.value("paths").toArray().size()>=2&&bounds.size()==4&&bounds[3].toDouble()>139.,
                    "eraser preview retains the untouched construction line and removes only its target");
        tablet(QEvent::TabletRelease,{152,87},0.,Qt::LeftButton,Qt::NoButton,4);
        ok &= check(!m_drawing&&m_order.size()==3&&m_tool==guide,"tip up commits and returns to the guide tool");
    }else if(name=="pen"){
        // Construct real Qt tablet event payloads; delivery is direct to
        // the same window filter used by platform tablet events.
        QPointingDevice device("Scenario pen",123,QInputDevice::DeviceType::Stylus,
            QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure|QInputDevice::Capability::XTilt|QInputDevice::Capability::YTilt,1,3);
        auto tablet=[&](QEvent::Type type,QPointF p,double pressure,Qt::MouseButton button,Qt::MouseButtons buttons,NativePenContact native={}){
            const auto scene=mapToScene(p);
            QTabletEvent event(type,&device,scene,scene,pressure,15,20,0,0,0,Qt::NoModifier,button,buttons);
            if(native.valid())handleTablet(&event,native);
            else eventFilter(m_window.data(),&event);
        };
        // Native tablet events over a floating panel belong to the UI,
        // not the canvas. This also exercises the window event filter.
        QQuickItem exclusion(this);
        exclusion.setPosition({10,10});exclusion.setSize({100,20});
        setInputExclusion(&exclusion);
        tablet(QEvent::TabletPress,{30,20},0.5,Qt::LeftButton,Qt::LeftButton);
        ok &= check(!m_drawing,"tablet press over dock is not ink");
        tablet(QEvent::TabletMove,{200,100},0.5,Qt::NoButton,Qt::LeftButton);
        ok &= check(!m_drawing && m_uiTabletDevice.has_value(),"dock pen drag retains UI ownership");
        tablet(QEvent::TabletRelease,{200,100},0.,Qt::LeftButton,Qt::NoButton);
        ok &= check(!m_drawing && !m_uiTabletDevice.has_value(),"dock pen release clears UI ownership");
        setInputExclusion(nullptr);
        setToolPopupCapability("canvas.surface.wheel");
        int radialRequests=0;QPointF radialAt;
        const auto radialConnection=connect(this,&CanvasItem::toolPopupRequested,this,[&](const QString &tool,QPointF pos){
            if(tool=="phenix.ink.pen"){++radialRequests;radialAt=mapFromScene(pos);}
        });
        tablet(QEvent::TabletMove,{220,160},0.,Qt::NoButton,Qt::NoButton);
        keyEvent(Qt::Key_E,Qt::NoModifier,true);keyEvent(Qt::Key_E,Qt::NoModifier,false);
        ok &= check(radialRequests==1&&QLineF(radialAt,{220,160}).length()<.01&&!m_drawing&&m_order.isEmpty()&&m_tool=="phenix.ink.pen","hover E opens radial settings without drawing or changing tool");
        tablet(QEvent::TabletPress,{230,170},0.,Qt::RightButton,Qt::RightButton);
        ok &= check(radialRequests==1&&m_barrel.pressed()&&!m_drawing,"barrel down arms temporary tool without opening wheel");
        tablet(QEvent::TabletMove,{250,170},0.,Qt::NoButton,Qt::RightButton);
        tablet(QEvent::TabletRelease,{250,170},0.,Qt::RightButton,Qt::NoButton);
        ok &= check(radialRequests==2&&QLineF(radialAt,{250,170}).length()<.01&&!m_drawing&&m_order.isEmpty()&&!m_barrel.pressed(),"barrel-only hover opens once on release");
        tablet(QEvent::TabletPress,{30,40},0.2,Qt::LeftButton,Qt::LeftButton);
        tablet(QEvent::TabletMove,{55,45},0.5,Qt::NoButton,Qt::LeftButton);
        const auto firstPreview=m_gesture.previewTail();
        preview();
        ok &= check(firstPreview.offset==0 && firstPreview.count==2 &&
            m_gesture.previewTail().offset==2 && m_preview.contains("groups"),
            "native preview accepts the initial pen samples");
        tablet(QEvent::TabletMove,{90,50},0.9,Qt::NoButton,Qt::LeftButton);
        ok &= check(m_tablet && m_gesture.samples().size()==3,"pressure samples routed");
        const auto delta=m_gesture.previewTail();
        preview();
        ok &= check(delta.epoch==firstPreview.epoch && delta.offset==2 && delta.count==1 &&
            m_gesture.previewTail().offset==3 && m_preview.contains("groups"),
            "native preview adopts the pen suffix without discarding commit samples");
        ok &= check((m_gesture.samples().front().flags&CANVAS_SAMPLE_TILT)!=0,"tilt normalized");
        const auto count=m_gesture.samples().size();
        handleTouch(QEvent::TouchBegin,{{10,10},{20,20}},{},1,Qt::NoModifier);
        ok &= check(m_tablet && m_gesture.samples().size()==count && !m_navigating,"palm contact cannot interrupt pen");
        tablet(QEvent::TabletRelease,{600,450},0.,Qt::LeftButton,Qt::NoButton);
        ok &= check(m_order.size()==1 && !m_drawing,"tablet release commits once");
        QImage releaseFrame(640,480,QImage::Format_ARGB32_Premultiplied);
        releaseFrame.fill(Qt::white);
        {QPainter p(&releaseFrame);paint(&p);}
        ok &= check(releaseFrame.pixelColor(400,300)==QColor(Qt::white),"zero-pressure release does not draw hover tail");
        const auto beforePalm=m_view;
        handleTouch(QEvent::TouchUpdate,{{10,10},{40,40}},{},2,Qt::NoModifier);
        handleTouch(QEvent::TouchUpdate,{{5,5},{70,70}},{},3,Qt::NoModifier);
        ok &= check(!m_navigating && m_view==beforePalm,"palm remains ignored after pen lift");
        handleTouch(QEvent::TouchEnd,{},QPointF(70,70),4,Qt::NoModifier);
        handleTouch(QEvent::TouchBegin,{{20,20},{50,50}},{},5,Qt::NoModifier);
        ok &= check(m_navigating,"new touch sequence can navigate");
        handleTouch(QEvent::TouchEnd,{},QPointF(50,50),6,Qt::NoModifier);
        tablet(QEvent::TabletPress,{55,40},0.,Qt::RightButton,Qt::RightButton);
        tablet(QEvent::TabletPress,{55,40},0.8,Qt::LeftButton,Qt::LeftButton|Qt::RightButton);
        const auto eraser=m_gesture.tool();
        ok &= check(eraser!=m_tool && eraser.startsWith("phenix.ink."),"barrel hold selects eraser");
        tablet(QEvent::TabletMove,{55,45},0.8,Qt::NoButton,Qt::LeftButton|Qt::RightButton);
        tablet(QEvent::TabletRelease,{55,50},0.8,Qt::RightButton,Qt::LeftButton);
        ok &= check(m_drawing&&m_tablet&&m_gesture.tool()==eraser&&radialRequests==2,"side-button up mid-stroke preserves eraser and contact");
        tablet(QEvent::TabletMove,{55,55},0.8,Qt::NoButton,Qt::LeftButton);
        tablet(QEvent::TabletRelease,{55,55},0.8,Qt::LeftButton,Qt::NoButton);
        ok &= check(m_order.isEmpty()&&!m_drawing&&m_tool=="phenix.ink.pen"&&radialRequests==2,"eraser removes stroke without opening menu");
        tablet(QEvent::TabletPress,{30,40},0.5,Qt::LeftButton,Qt::LeftButton);
        ok &= check(m_gesture.tool()==m_tool,"next stroke restores previous tool");
        tablet(QEvent::TabletMove,{90,50},0.5,Qt::NoButton,Qt::LeftButton);
        tablet(QEvent::TabletRelease,{90,50},0.,Qt::LeftButton,Qt::NoButton);
        tablet(QEvent::TabletPress,{55,45},0.,Qt::RightButton,Qt::RightButton);
        tablet(QEvent::TabletPress,{55,45},0.8,Qt::LeftButton,Qt::LeftButton|Qt::RightButton);
        tablet(QEvent::TabletRelease,{55,45},0.8,Qt::LeftButton,Qt::RightButton);
        tablet(QEvent::TabletPress,{56,46},0.8,Qt::LeftButton,Qt::LeftButton|Qt::RightButton);
        ok &= check(m_gesture.tool()==eraser,"button held across tip-up preserves temporary eraser for next stroke");
        tablet(QEvent::TabletRelease,{56,46},0.8,Qt::LeftButton,Qt::RightButton);
        tablet(QEvent::TabletRelease,{56,46},0.,Qt::RightButton,Qt::NoButton);
        ok &= check(m_order.isEmpty()&&!m_drawing&&!m_barrel.pressed()&&radialRequests==2,"release after multiple eraser strokes does not open menu");
        // Android's 0x20 stylus-primary flag reaches Qt as an
        // unrelated mouse button. Dropping it produces a Qt release
        // while Android still reports ACTION_MOVE.
        tablet(QEvent::TabletPress,{30,40},0.5,Qt::LeftButton,Qt::LeftButton,{2});
        tablet(QEvent::TabletMove,{90,50},0.5,Qt::NoButton,Qt::LeftButton,{0});
        tablet(QEvent::TabletRelease,{90,50},0.,Qt::LeftButton,Qt::NoButton,{4});
        tablet(QEvent::TabletPress,{55,40},0.8,Qt::ExtraButton3,Qt::ExtraButton3,{3});
        ok &= check(m_gesture.tool()==eraser,"Android native barrel state selects eraser without a Qt right button");
        tablet(QEvent::TabletRelease,{55,45},0.8,Qt::LeftButton,Qt::LeftButton,{0});
        ok &= check(m_drawing&&m_gesture.tool()==eraser,"Android button-mask release does not end continuous eraser contact");
        tablet(QEvent::TabletMove,{55,55},0.8,Qt::NoButton,Qt::LeftButton,{0});
        tablet(QEvent::TabletRelease,{55,55},0.,Qt::LeftButton,Qt::NoButton,{4});
        ok &= check(m_order.isEmpty()&&!m_drawing&&radialRequests==2,"Android eraser contact commits only on physical tip-up");
        disconnect(radialConnection);

        // Replay the Android Activity bridge's input using subpixel values
        // inside a large footprint. This does not claim Android JNI delivery.
        m_window->show();m_window->requestActivate();QCoreApplication::processEvents();
        ok &= check(m_window->isActive(),"active window for native hover bridge");
        ok &= check(setParameter(m_tool,"width",60.),"large brush for subpixel hover motion");
        setNativeBarrelBridge(true);
        const auto feedHover=[&](QPointF at){
            const auto global=m_window->mapToGlobal(mapToScene(at));
            observeNativeBarrel(global*m_window->devicePixelRatio(),false,false,false);
        };
        bool follows=true;
        const QPointF origin(238.25,172.5);
        for(int i=0;i<5;++i){
            const auto at=origin+QPointF(i*.75,i*.25);
            feedHover(at);
            const auto groups=m_hover.value("groups").toArray();
            if(groups.isEmpty()){follows=false;break;}
            const auto bounds=groups.first().toObject().value("bounds").toArray();
            if(bounds.size()!=4){follows=false;break;}
            const auto center=viewTransform(m_view).map(QPointF((bounds[0].toDouble()+bounds[2].toDouble())*.5,
                                                                (bounds[1].toDouble()+bounds[3].toDouble())*.5));
            follows&=m_penHoverValid&&QLineF(center,at).length()<.02;
        }
        ok &= check(follows&&!m_drawing,"Android bridge tracks every subpixel move below Qt's mouse threshold");
        const auto rawOverlay=m_hover;
        const auto rawPosition=m_penHoverPosition;
        QHoverEvent fallback(QEvent::HoverMove,origin,origin,origin);
        hoverMoveEvent(&fallback);
        QHoverEvent fallbackLeave(QEvent::HoverLeave,origin,origin,origin);
        hoverLeaveEvent(&fallbackLeave);
        ok &= check(m_hover==rawOverlay&&m_penHoverPosition==rawPosition&&m_penHoverValid,
                    "Qt synthetic mouse hover cannot move or clear the in-range native tip");
        observeNativeBarrel({},false,false,true);
        hoverMoveEvent(&fallback);
        ok &= check(!m_nativePenHoverActive&&m_hover!=rawOverlay,
                    "native proximity exit returns hover authority to Qt");
        setNativeBarrelBridge(false);
        // Exercise the real append path without timing a 20k-event
        // platform dispatch loop or committing an unrelated test stroke.
        auto longSample=canvas_detail::pointerSample(QPointF(30,40),0.5,0);
        begin(longSample);
        for(size_t i=1;i<=20000;++i){longSample.x=30.+double(i%200);longSample.time_ms=double(i);append(longSample);}
        ok &= check(m_gesture.samples().size()==20001 && m_gesture.samples().back().time_ms==20000.,"long gesture retains final sample");
        cancel();
    }else if(name=="symmetry-hold"){
        const QString tool="phenix.geometry.symmetry";
        const QByteArray id=tool.toUtf8();
        setTool(tool);
        setFingerDraw(false);
        const QPointF first(220,185),second(335,200);
        drag(first,first);
        if(!check(action(tool,QVariantMap{{"op","add"}}),"start second guide"))return false;
        drag(second,second);
        const auto target=[&](QPointF p){
            const auto response=object(canvas_hold_settings(id.constData(),p.x(),p.y()));
            return response.value("sections").toArray().at(0).toObject().value("open_settings").toObject();
        };
        const auto firstTarget=target(first),secondTarget=target(second);
        if(!check(!firstTarget.isEmpty()&&!secondTarget.isEmpty()&&firstTarget!=secondTarget,"two separate pivot targets"))return false;

        int holds=0;
        QJsonObject held;
        const auto connection=connect(this,&CanvasItem::contextRequested,this,[&](const QVariantList &sections,QPointF){
            ++holds;held=QJsonObject::fromVariantMap(sections.first().toMap().value("open_settings").toMap());
        });
        auto waitForHold=[&](){
            QEventLoop loop;
            QTimer::singleShot(m_hold.interval()+75,&loop,&QEventLoop::quit);
            loop.exec();
        };
        const auto order=m_order;
        handleTouch(QEvent::TouchBegin,{first},{},20,Qt::NoModifier);
        waitForHold();
        handleTouch(QEvent::TouchEnd,{},first,700,Qt::NoModifier);
        ok &= check(holds==1&&held==firstTarget&&!m_drawing&&m_order==order&&target(first)==firstTarget,
                    "finger hold requests matching settings and does not commit a drag");
        if(!check(action(tool,held.toVariantMap()),"open the targeted guide"))return false;
        ok &= check(menu(tool).value("panel").toMap().value("title").toString()=="Symmetry guide 1","settings title identifies guide 1");

        const auto moved=first+QPointF(37,14);
        handleTouch(QEvent::TouchBegin,{first},{},800,Qt::NoModifier);
        handleTouch(QEvent::TouchUpdate,{moved},{},825,Qt::NoModifier);
        waitForHold();
        handleTouch(QEvent::TouchEnd,{},moved,1500,Qt::NoModifier);
        ok &= check(holds==1&&target(moved)==firstTarget&&target(first).isEmpty()&&target(second)==secondTarget,
                    "a moving finger cancels the hold and moves only the grabbed pivot");
        drag(QPointF(505,330),QPointF(505,330));
        ok &= check(target(moved)==firstTarget&&target(QPointF(505,330)).isEmpty(),"empty-canvas tap never moves an existing pivot");

        if(!check(canvas_view("{\"offset\":{\"x\":20,\"y\":5},\"scale\":1.1,\"rotation\":0.2}"),"zoom and rotate the viewport"))return false;
        reload();
        const auto onScreen=viewTransform(m_view).map(second);
        handleTouch(QEvent::TouchBegin,{onScreen},{},1600,Qt::NoModifier);
        waitForHold();
        handleTouch(QEvent::TouchEnd,{},onScreen,2300,Qt::NoModifier);
        ok &= check(holds==2&&held==secondTarget,"finger hold resolves the same numbered pivot after canvas rotation");
        disconnect(connection);
    }else if(name=="touch"){
        setFingerDraw(false);
        const auto before=m_view;
        handleTouch(QEvent::TouchBegin,{{30,40}},{},1,Qt::NoModifier);
        handleTouch(QEvent::TouchUpdate,{{80,50}},{},2,Qt::NoModifier);
        handleTouch(QEvent::TouchEnd,{},QPointF(80,50),3,Qt::NoModifier);
        ok &= check(m_order.isEmpty() && !m_drawing && m_view.value("offset")!=before.value("offset"),"finger pans without drawing by default");
        setFingerDraw(true);
        handleTouch(QEvent::TouchBegin,{{30,40}},{},4,Qt::NoModifier);
        handleTouch(QEvent::TouchUpdate,{{80,50}},{},5,Qt::NoModifier);
        handleTouch(QEvent::TouchEnd,{},QPointF(80,50),6,Qt::NoModifier);
        ok &= check(m_order.size()==1 && !m_drawing,"optional finger drawing commits once");
        // Native-equivalent stable contact IDs, simultaneous and staggered releases.
        const auto contacts=[](int count,bool released){
            QJsonArray out;
            for(int i=0;i<count;++i)out.append(QJsonObject{{"id",i+10},{"x",30.+i*40.},{"y",60.},{"released",released}});
            return out;
        };
        const auto tapView=m_view;
        handleTouch(QEvent::TouchBegin,{{30,60},{70,60}},{},20,Qt::NoModifier,contacts(2,false));
        ok &= check(m_order.size()==1,"two-finger tap does not undo before release");
        handleTouch(QEvent::TouchEnd,{},QPointF(70,60),60,Qt::NoModifier,contacts(2,true));
        ok &= check(m_order.isEmpty()&&m_view==tapView&&m_tool=="phenix.ink.pen","two-finger tap undoes once without navigation");
        handleTouch(QEvent::TouchBegin,{{30,60},{70,60},{110,60}},{},100,Qt::NoModifier,contacts(3,false));
        handleTouch(QEvent::TouchEnd,{},QPointF(110,60),140,Qt::NoModifier,contacts(3,true));
        ok &= check(m_order.size()==1&&m_view==tapView&&m_tool=="phenix.ink.pen","three-finger tap redoes once without navigation");
        auto profile=InputAdapter::defaults();
        for(int i=0;i<profile.size();++i){
            auto b=profile[i].toObject();
            if(b.value("chord").toArray()==QJsonArray{"touch.tap2"}){profile.removeAt(i);break;}
        }
        ok &= check(installBindings(profile),"touch command binding can be removed");
        handleTouch(QEvent::TouchBegin,{{30,60},{70,60}},{},150,Qt::NoModifier,contacts(2,false));
        handleTouch(QEvent::TouchEnd,{},QPointF(70,60),190,Qt::NoModifier,contacts(2,true));
        ok &= check(m_order.size()==1,"unbound touch tap does not edit");
        ok &= check(installBindings(InputAdapter::defaults()),"restore default touch bindings");
        handleTouch(QEvent::TouchBegin,{{30,60}},{},7,Qt::NoModifier);
        handleTouch(QEvent::TouchUpdate,{{30,60},{80,60}},{},8,Qt::NoModifier);
        ok &= check(!m_drawing && m_navigating,"second contact cancels uncommitted ink");
        handleTouch(QEvent::TouchUpdate,{{20,70},{100,70}},{},9,Qt::NoModifier);
        ok &= check(m_view.value("scale").toDouble()>before.value("scale").toDouble() && m_order.size()==1,"pinch zooms without ink");
        handleTouch(QEvent::TouchEnd,{},QPointF(100,70),10,Qt::NoModifier);
        ok &= check(!m_navigating,"lift ends navigation");
        handleTouch(QEvent::TouchBegin,{{30,60}},{},11,Qt::NoModifier);
        handleTouch(QEvent::TouchCancel,{},{},12,Qt::NoModifier);
        ok &= check(!m_drawing && m_order.size()==1,"touch cancellation does not commit");
        setFingerDraw(false);
        canvas_view("{\"offset\":{\"x\":0,\"y\":0},\"scale\":1}");reload();
        setRotationEnabled(true);
        const auto pair=[](QPointF a,QPointF b,bool reversed){
            QJsonObject x{{"id",10},{"x",a.x()},{"y",a.y()},{"released",false}};
            QJsonObject y{{"id",20},{"x",b.x()},{"y",b.y()},{"released",false}};
            return reversed?QJsonArray{y,x}:QJsonArray{x,y};
        };
        const auto start=QPointF(80,100),end=QPointF(120,100);
        // A quarter turn of the page, after the twist that starts it.
        const auto quarter=90.*canvas_zoom::degree+canvas_zoom::twistThreshold;
        const QPointF arm(20.*std::cos(quarter),20.*std::sin(quarter));
        const auto rotatedA=QPointF(100,100)-arm,rotatedB=QPointF(100,100)+arm;
        handleTouch(QEvent::TouchBegin,{start,end},{},1000,Qt::NoModifier,pair(start,end,false));
        handleTouch(QEvent::TouchUpdate,{rotatedB,rotatedA},{},1040,Qt::NoModifier,pair(rotatedA,rotatedB,true));
        ok &= check(std::abs(viewRotation()-3.14159265358979323846/2.)<1e-8&&
            QLineF(canvas_detail::viewTransform(m_view).map(QPointF(100,100)),QPointF(100,100)).length()<1e-6&&m_order.size()==1,
            "touch rotation keeps centroid fixed despite reversed contact order");
        handleTouch(QEvent::TouchCancel,{},{},1050,Qt::NoModifier);
        ok &= check(resetViewRotation()&&viewRotation()==0.,"touch rotation reset");
        canvas_view(R"({"offset":{"x":0,"y":0},"scale":1})");reload();
        setSnapViewRotation(true);
        const auto makeTouchPair=[](double degrees){
            const auto theta=degrees*3.14159265358979323846/180.;
            const QPointF center(100,100),delta(25.*std::cos(theta),25.*std::sin(theta));
            return std::pair(center-delta,center+delta);
        };
        handleTouch(QEvent::TouchBegin,{start,end},{},1100,Qt::NoModifier,pair(start,end,false));
        int turnTimestamp=1140;
        struct MagnetFrame {double angle,expected;bool latched;int dt;};
        for(const auto &[angle,expected,latched,dt]:{
            MagnetFrame{33.,33.,false,25},MagnetFrame{86.,86.,false,25},MagnetFrame{87.,90.,true,100},
            MagnetFrame{85.,90.,true,400},MagnetFrame{80.,999.,false,1000},MagnetFrame{178.,178.,false,25},
            MagnetFrame{179.,180.,true,100},MagnetFrame{-94.,-94.,false,25},MagnetFrame{-93.,-90.,true,100},
            MagnetFrame{-6.,-6.,false,25},MagnetFrame{-4.,0.,true,250}}){
            // The first degrees of a twist do not turn the page.
            const auto [a,b]=makeTouchPair(angle+canvas_zoom::twistThreshold/canvas_zoom::degree);
            handleTouch(QEvent::TouchUpdate,{a,b},{},turnTimestamp+=dt,Qt::NoModifier,pair(a,b,false));
            const auto wanted=expected*3.14159265358979323846/180.;
            ok &= check((expected==999.||(std::abs(std::remainder(viewRotation()-wanted,2.*3.14159265358979323846))<1.e-8))&&
                QLineF(canvas_detail::viewTransform(m_view).map(QPointF(100,100)),QPointF(100,100)).length()<1.e-6&&
                std::abs(viewScale()-1.25)<1.e-6&&viewRotationGestureActive()&&
                QLineF(viewRotationGestureCenter(),QPointF(100,100)).length()<1.e-6&&viewRotationSnapLatched()==latched,
                "touch magnet tracks free, acquired and release angles at the pinch centroid");
        }
        handleTouch(QEvent::TouchCancel,{},{},turnTimestamp+10,Qt::NoModifier);
        ok &= check(!viewRotationGestureActive()&&!viewRotationSnapLatched()&&resetViewRotation()&&viewRotation()==0.,
            "ending a touch twist clears the level and keeps reset available");
        // Fingers close together can twist far before the tap is ruled out.
        handleTouch(QEvent::TouchBegin,{start,end},{},turnTimestamp+=500,Qt::NoModifier,pair(start,end,false));
        double turnedBefore=0.,largestStep=0.;
        for(double degrees=2.;degrees<=40.;degrees+=2.){
            const auto [a,b]=makeTouchPair(degrees);
            handleTouch(QEvent::TouchUpdate,{a,b},{},turnTimestamp+=8,Qt::NoModifier,pair(a,b,false));
            largestStep=std::max(largestStep,std::abs(viewRotation()-turnedBefore));turnedBefore=viewRotation();
        }
        handleTouch(QEvent::TouchCancel,{},{},turnTimestamp+10,Qt::NoModifier);
        ok &= check(turnedBefore>.1&&largestStep<2.5*canvas_zoom::degree,"the page starts to turn without a jump");
        ok &= resetViewRotation();
        canvas_view(R"({"offset":{"x":0,"y":0},"scale":1})");reload();
        setSnapViewRotation(false);
        const auto savedZoomPreference=snapViewZoom();
        setSnapViewZoom(true);
        canvas_view(R"({"offset":{"x":0,"y":0},"scale":1})");reload();
        // Exercise the normalized touchscreen path separately from Qt's
        // incremental trackpad events, including centroid movement.
        const QPointF pivot(100,100),movedPivot(130,123);
        handleTouch(QEvent::TouchBegin,{start,end},{},1500,Qt::NoModifier,pair(start,end,false));
        const auto pinch=[&](double raw,quint64 tick){
            const auto delta=QPointF(20.*raw,0.);
            handleTouch(QEvent::TouchUpdate,{movedPivot+delta,movedPivot-delta},{},tick,Qt::NoModifier,
                pair(movedPivot-delta,movedPivot+delta,true));
        };
        pinch(1.324,1550);
        ok &= check(!viewZoomSnapLatched()&&std::abs(viewScale()-1.324)<1.e-8,"fast pinch crosses a zoom landmark freely");
        pinch(1.325,1650);
        ok &= check(viewZoomGestureActive()&&viewZoomSnapLatched()&&std::abs(viewScale()-4./3.)<1.e-8&&
            !viewRotationGestureActive()&&viewZoomGestureCenter()==movedPivot&&
            QLineF(canvas_detail::viewTransform(m_view).map(pivot),movedPivot).length()<1.e-6&&m_order.size()==1,
            "touch zoom snaps while centering the same document point and painting no ink");
        pinch(1.36,2150);
        ok &= check(viewZoomSnapLatched()&&std::abs(viewScale()-4./3.)<1.e-8,"touch zoom holds a contacted guide");
        pinch(1.40,2160);
        ok &= check(!viewZoomSnapLatched()&&viewScale()>4./3.&&viewScale()<=1.40+1.e-8,"touch zoom breaks free smoothly");
        pinch(1.45,2170);
        ok &= check(std::abs(viewScale()-1.45)<1.e-8,"zoom recovery ends after sufficient movement");
        handleTouch(QEvent::TouchEnd,{},movedPivot,2200,Qt::NoModifier);
        ok &= check(!viewZoomGestureActive()&&!viewZoomSnapLatched()&&resetViewZoom()&&viewScale()==1.,
            "ending a touch zoom clears the rings and preserves tap-to-reset availability");
        setSnapViewZoom(savedZoomPreference);
        canvas_view("{\"offset\":{\"x\":0,\"y\":0},\"scale\":1}");reload();
        const auto earlierInk=m_order;
        setTool("phenix.geometry.rectangle-tool");
        handleTouch(QEvent::TouchBegin,{{100,90}},{},13,Qt::NoModifier);
        handleTouch(QEvent::TouchUpdate,{{180,150}},{},14,Qt::NoModifier);
        handleTouch(QEvent::TouchEnd,{},QPointF(180,150),15,Qt::NoModifier);
        ok &= check(m_order.size()==3 && paintedIds().size()==2,"touch construction works with finger ink disabled");
        setTool("phenix.selection.select");
        handleTouch(QEvent::TouchBegin,{{140,90}},{},16,Qt::NoModifier);
        handleTouch(QEvent::TouchEnd,{},QPointF(140,90),17,Qt::NoModifier);
        action("phenix.selection.delete",QVariant());
        ok &= check(earlierInk.size()==1 && m_order==earlierInk && paintedIds().size()==1,
            "touch selection deletes the quick shape and its private guide but preserves earlier ink");
    }else if(name=="trackpad"){
        // Rotation-ready cache math: a quarter turn must retain its
        // uniform scale but never alias unrotated or reflected tiles.
        const QTransform straight(2.,0.,0.,2.,10.,20.);
        const QTransform quarter(0.,2.,-2.,0.,10.,20.);
        const QTransform moved(0.,2.,-2.,0.,40.,70.);
        const QTransform half(-2.,0.,0.,-2.,10.,20.);
        ok &= check(canvas_detail::cameraScale(quarter)==2.&&canvas_detail::cameraScale(half)==2.,
            "camera scale survives quarter and half turns");
        ok &= check(!canvas_detail::sameCameraLinear(straight,quarter)&&canvas_detail::sameCameraLinear(quarter,moved),
            "only translation permits pan-only prefetch");
        ok &= check(canvas_detail::rasterLinearKey(straight,.5)!=canvas_detail::rasterLinearKey(quarter,.5)&&
            canvas_detail::rasterLinearKey(quarter,.5)!=canvas_detail::rasterLinearKey(half,.5)&&
            canvas_detail::rasterLinearKey(quarter,.5)==canvas_detail::rasterLinearKey(moved,.5),
            "raster orientation is part of tile identity, translation is separate");
        drag({30,40},{90,50});
        auto scroll=[&](QPoint pixels,QPoint angles,Qt::KeyboardModifiers mods){
            QWheelEvent event(QPointF(50,50),QPointF(50,50),pixels,angles,Qt::NoButton,mods,Qt::ScrollUpdate,false);
            wheelEvent(&event);
        };
        const auto before=m_view;
        scroll({14,-25},{},Qt::NoModifier);
        ok &= check(m_view.value("scale")==before.value("scale") && m_view.value("offset")!=before.value("offset"),"precise scroll pans");
        scroll({0,25},{},Qt::ControlModifier);
        const double zoomed=m_view.value("scale").toDouble();
        ok &= check(zoomed>before.value("scale").toDouble(),"Ctrl + precise scroll zooms");
        scroll({},{0,120},Qt::NoModifier);
        ok &= check(m_view.value("scale").toDouble()>zoomed && m_order.size()==1,"wheel zooms without ink");
        const auto beforePinch=m_view;
        ok &= check(handleNativeGesture(Qt::ZoomNativeGesture,{50,50},0.2,{}),"native pinch handled");
        ok &= check(m_view.value("scale").toDouble()>beforePinch.value("scale").toDouble(),"native pinch zooms");
        const auto beforePan=m_view;
        ok &= check(handleNativeGesture(Qt::PanNativeGesture,{50,50},0,{12,-8}),"native pan handled");
        ok &= check(m_view.value("offset")!=beforePan.value("offset"),"native pan translates");
        setRotationEnabled(true);
        const auto beforeRotate=m_view;
        const auto anchor=canvas_detail::viewTransform(beforeRotate).inverted().map(QPointF(50,50));
        ok &= check(handleNativeGesture(Qt::RotateNativeGesture,{50,50},20,{}),"native rotation handled");
        ok &= check(std::abs(viewRotation()-20.*3.14159265358979323846/180.)<1e-8&&
            QLineF(canvas_detail::viewTransform(m_view).map(anchor),QPointF(50,50)).length()<1e-6&&m_order.size()==1,
            "native rotation preserves anchor and document");
        setRotationEnabled(false);const auto locked=m_view;
        ok &= check(handleNativeGesture(Qt::RotateNativeGesture,{50,50},30,{})&&m_view==locked,"rotation lock consumes twist without changing view");
        const auto lockedAngle=viewRotation();
        ok &= check(handleNativeGesture(Qt::PanNativeGesture,{50,50},0,{8,3})&&
            viewRotation()==lockedAngle&&m_view.value("offset")!=locked.value("offset"),
            "rotation lock permits pan without changing angle");
        ok &= check(handleNativeGesture(Qt::ZoomNativeGesture,{50,50},0.1,{})&&
            viewRotation()==lockedAngle&&viewScale()>locked.value("scale").toDouble(),
            "rotation lock permits zoom without changing angle");
        const auto lockedScale=viewScale();
        ok &= check(resetViewRotation()&&viewRotation()==0.&&viewScale()==lockedScale&&!rotationEnabled(),
            "explicit reset preserves zoom and leaves the rotation lock on");
        setRotationEnabled(true);
        setSnapViewRotation(true);
        const auto beforeSnap=m_view;
        quint64 turnTime=2000;
        handleNativeGesture(Qt::BeginNativeGesture,{50,50},0,{},turnTime);
        for(int i=0;i<6;i++)handleNativeGesture(Qt::RotateNativeGesture,{50,50},5,{},turnTime+=500);
        constexpr double degrees=3.14159265358979323846/180.;
        ok &= check(std::abs(viewRotation()-30.*degrees)<1.e-8&&viewRotationGestureActive()&&!viewRotationSnapLatched(),
            "trackpad rotates freely between the magnets");
        for(int i=0;i<6;i++)handleNativeGesture(Qt::RotateNativeGesture,{50,50},9.5,{},turnTime+=1000);
        const auto snappedAt=canvas_detail::viewTransform(beforeSnap).inverted().map(QPointF(50,50));
        ok &= check(std::abs(viewRotation()-90.*degrees)<1.e-8&&viewRotationSnapLatched()&&
            QLineF(canvas_detail::viewTransform(m_view).map(snappedAt),QPointF(50,50)).length()<1.e-6,
            "trackpad acquires the quadrant at the gesture anchor");
        handleNativeGesture(Qt::RotateNativeGesture,{50,50},-2,{},turnTime+=200);
        ok &= check(std::abs(viewRotation()-90.*degrees)<1.e-8&&viewRotationSnapLatched(),
            "trackpad holds the snap until leaving the wider release range");
        handleNativeGesture(Qt::RotateNativeGesture,{50,50},-3,{},turnTime+=10);
        ok &= check(!viewRotationSnapLatched()&&viewRotation()<90.*degrees&&viewRotation()>82.*degrees,
            "trackpad releases smoothly toward the accumulated angle");
        handleNativeGesture(Qt::RotateNativeGesture,{50,50},-32,{},turnTime+=10);
        ok &= check(std::abs(viewRotation()-50.*degrees)<1.e-8,"trackpad recovery finishes after movement");
        handleNativeGesture(Qt::EndNativeGesture,{50,50},0,{});
        ok &= check(!viewRotationGestureActive()&&resetViewRotation()&&viewRotation()==0.,"trackpad snap resets to upright");
        setSnapViewRotation(false);
        mouse(QEvent::MouseButtonPress,{30,80},Qt::LeftButton,Qt::LeftButton);
        const auto during=m_view;
        scroll({10,10},{},Qt::NoModifier);
        ok &= check(m_view==during,"scroll cannot interrupt active ink");
        ok &= check(!handleNativeGesture(Qt::ZoomNativeGesture,{50,50},0.2,{}) && m_view==during,"pinch cannot interrupt ink");
        mouse(QEvent::MouseButtonRelease,{60,90},Qt::LeftButton,Qt::NoButton);
    }else if(name=="parity"){
        // Same construction result through each frontend adapter, using
        // both capture gestures for the same representation.
        QPointingDevice penDevice("Parity pen",987,QInputDevice::DeviceType::Stylus,QPointingDevice::PointerType::Pen,
            QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,1,3);
        QPointingDevice padDevice("Parity pad",988,QInputDevice::DeviceType::TouchPad,QPointingDevice::PointerType::Finger,
            QInputDevice::Capability::Position,2,3);
        QJsonObject reference;
        auto gesture=[&](const QString &kind,QPointF a,QPointF b){
            if(kind=="touch"){
                handleTouch(QEvent::TouchBegin,{a},{},1,Qt::NoModifier);
                if(a!=b)handleTouch(QEvent::TouchUpdate,{b},{},2,Qt::NoModifier);
                handleTouch(QEvent::TouchEnd,{},b,3,Qt::NoModifier);
            }else if(kind=="pen"){
                auto tablet=[&](QEvent::Type type,QPointF p,Qt::MouseButton button,Qt::MouseButtons buttons){
                    const auto scene=mapToScene(p);
                    QTabletEvent event(type,&penDevice,scene,scene,0.6,15,20,0,0,0,Qt::NoModifier,button,buttons);
                    eventFilter(m_window.data(),&event);
                };
                tablet(QEvent::TabletPress,a,Qt::LeftButton,Qt::LeftButton);
                if(a!=b)tablet(QEvent::TabletMove,b,Qt::NoButton,Qt::LeftButton);
                tablet(QEvent::TabletRelease,b,Qt::LeftButton,Qt::NoButton);
            }else if(kind=="trackpad"){
                QMouseEvent press(QEvent::MouseButtonPress,a,a,a,Qt::LeftButton,Qt::LeftButton,Qt::NoModifier,&padDevice);
                mousePressEvent(&press);
                if(a!=b){QMouseEvent move(QEvent::MouseMove,b,b,b,Qt::NoButton,Qt::LeftButton,Qt::NoModifier,&padDevice);mouseMoveEvent(&move);}
                QMouseEvent release(QEvent::MouseButtonRelease,b,b,b,Qt::LeftButton,Qt::NoButton,Qt::NoModifier,&padDevice);
                mouseReleaseEvent(&release);
            }else drag(a,b);
        };
        for(const auto &kind:QStringList{"mouse","pen","touch","trackpad"}){
            for(int taps=0;taps<2;++taps){
                if(!open(QUrl::fromLocalFile(path+"-"+kind+QString::number(taps))))return false;
                setFingerDraw(false);setTool("phenix.geometry.rectangle-tool");
                if(taps){gesture(kind,{100,80},{100,80});ok &= check(m_order.isEmpty() && m_interaction.value("pending").toBool(),"first point remains pending");gesture(kind,{220,170},{220,170});}
                else gesture(kind,{100,80},{220,170});
                const auto painted=paintedIds();
                const bool committed=m_order.size()==2 && painted.size()==1;
                ok &= check(committed,"rectangle and definition commit through device adapter");
                if(!committed)continue;
                const auto definition=key(m_order.first());
                ok &= check(painted.first()!=definition,"definition is unpainted");
                // Compare native geometry by rendering the painted group,
                // independent of the chosen transport representation.
                QImage image(640,480,QImage::Format_ARGB32_Premultiplied);image.fill(Qt::white);
                {QPainter painter(&image);painter.setRenderHint(QPainter::Antialiasing);drawCommitted(&painter,painted.first());}
                QByteArray pixels(reinterpret_cast<const char *>(image.constBits()),image.sizeInBytes());
                QJsonObject group{{"pixels",QString::fromLatin1(QCryptographicHash::hash(pixels,QCryptographicHash::Sha256).toHex())}};
                if(reference.isEmpty())reference=group;
                else ok &= check(reference==group,"same rectangle render geometry across devices and capture methods");
                setTool("phenix.selection.select");
                gesture(kind,{160,80},{160,80});
                action("phenix.selection.delete",QVariant());
                ok &= check(m_order.isEmpty() && paintedIds().isEmpty(),"deleting quick artwork removes its private guide across devices");
                undo();
                ok &= check(m_order.size()==2 && paintedIds()==painted && key(m_order.first())==definition,
                    "one undo restores the artwork and its guide together");
            }
        }
    }else if(name=="media"){
        QTemporaryDir files;
        QImage img(64,32,QImage::Format_ARGB32);img.fill(QColor("#4477aa"));
        const auto source=files.filePath("image.png");
        ok &= check(img.save(source),"create image fixture");
        bool registered=false;
        for(const auto &entry:m_tools)if(entry.toMap().value("id").toString()=="phenix.media.import")registered=true;
        ok &= check(registered,"image import available in tool catalog");
        ok &= check(importFile("phenix.media.import",QUrl::fromLocalFile(source))&&m_order.size()==1,"PNG imports as an editable object");
        const auto jpeg=files.filePath("photo.JPG");
        ok &= check(img.save(jpeg,"JPEG")&&importFile("phenix.media.import",QUrl::fromLocalFile(jpeg))&&m_order.size()==2,
            "JPEG imports by content with a mixed-case extension");
        if(QImageReader::supportedImageFormats().contains("webp")){
            const auto webp=files.filePath("photo.webp");
            ok &= check(img.save(webp,"WEBP")&&importFile("phenix.media.import",QUrl::fromLocalFile(webp))&&m_order.size()==3,
                "WebP imports when the codec is installed");
        }
        ok &= check(!isGesture("phenix.media.import-pdf"),"PDF import is a file action, not a canvas gesture");
        const auto objectsBeforeInk=m_order.size();
        setTool("phenix.ink.pen");
        drag({30,35},{60,45});
        ok &= check(m_order.size()==objectsBeforeInk+1,"can draw after image import");
        ok &= check(!isGesture("phenix.table.create"),"deferred table creation absent");
    }else if(name=="mixed"){
        drag({30,40},{90,50});
        mouse(QEvent::MouseButtonPress,{40,65},Qt::LeftButton,Qt::LeftButton);
        QFocusEvent lost(QEvent::FocusOut,Qt::OtherFocusReason);focusOutEvent(&lost);
        mouse(QEvent::MouseButtonRelease,{90,80},Qt::LeftButton,Qt::NoButton);
        ok &= check(!m_drawing && m_order.size()==1,"focus loss cancels gesture");
        drag({30,80},{90,90});
        ok &= check(m_order.size()==2,"next gesture recovers");
        mouse(QEvent::MouseButtonPress,{30,110},Qt::LeftButton,Qt::LeftButton);
        const auto before=m_gesture.samples().size();
        QPointingDevice otherPen("Other pen",456,QInputDevice::DeviceType::Stylus,
            QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,1,3);
        QTabletEvent foreign(QEvent::TabletPress,&otherPen,mapToScene({50,120}),mapToScene({50,120}),0.5,0,0,0,0,0,Qt::NoModifier,Qt::LeftButton,Qt::LeftButton);
        eventFilter(m_window.data(),&foreign);
        ok &= check(m_drawing && !m_tablet && m_gesture.samples().size()==before,"pen cannot steal mouse gesture");
        handleTouch(QEvent::TouchBegin,{{20,20},{40,40}},{},1,Qt::NoModifier);
        mouse(QEvent::MouseButtonRelease,{90,115},Qt::LeftButton,Qt::NoButton);
        handleTouch(QEvent::TouchUpdate,{{15,15},{50,50}},{},2,Qt::NoModifier);
        ok &= check(!m_navigating && m_order.size()==3,"foreign touch cannot resume after mouse release");
        handleTouch(QEvent::TouchEnd,{},QPointF(50,50),3,Qt::NoModifier);
    }else return false;
    if(!artifactDir.isEmpty()){
        QDir().mkpath(artifactDir);
        QImage image(240,180,QImage::Format_ARGB32_Premultiplied);
        image.fill(QColor("#faf9f4"));
        {QPainter painter(&image);paint(&painter);}
        ok &= check(image.save(artifactDir+"/input-"+name+".png"),"capture render");
    }
    return ok;
}
// Exercise the real window, not an isolated shader or an offscreen
// QPainter substitute. grabWindow includes synchronous frame readback;
// report it separately from CPU preview preparation.
bool CanvasItem::contactSceneBench(const QString &path,const QString &artifactDir,bool expectGpu,bool historyOnly) {
    if(m_hybrid!=expectGpu||!open(QUrl::fromLocalFile(path))||!window())return false;
    QDir().mkpath(artifactDir);
    const QString mode=expectGpu?"gpu-accum":"cpu";
    auto capture=[&]{
        QCoreApplication::processEvents();
        return window()->grabWindow();
    };
    auto check=[&](bool passed,const char *what){
        std::fprintf(stderr,"contact-scene/%s %s: %s\n",qPrintable(mode),what,passed?"PASS":"FAIL");return passed;
    };
    auto stroke=[&](const QString &tool,QPointF a,QPointF b){
        setTool(tool);begin(sample(a,.9,0));append(sample(b,.9,8));preview();m_frame.stop();finish();
    };
    const QString pencil="phenix.ink.pencil",pen="phenix.ink.pen",highlighter="phenix.ink.highlighter";
    setTool(pencil);
    if(!setParameter(pencil,"width",24.))return false;
    const auto blank=capture();
    if(blank.isNull()||!blank.save(artifactDir+"/contact-"+mode+"-blank.png"))return false;
    const auto priorDamage=m_partialFrameUpdates;
    begin(sample({60,150},.9,0));append(sample({580,150},.9,8));preview();m_frame.stop();
    if(!expectGpu&&!check(m_partialFrameUpdates>priorDamage,"contact-only preview schedules software damage"))return false;
    const auto live=capture();
    const bool liveMesh=std::any_of(m_preparedPreview.begin(),m_preparedPreview.end(),[](const auto &g){return bool(g.contact);});
    // Preserve the actual failed frame for diagnosis, too.
    if(!live.isNull()&&!live.save(artifactDir+"/contact-"+mode+"-live.png"))return false;
    if(!check(liveMesh&&!live.isNull()&&live!=blank,"live preview uses shared analytic contacts")){
        std::fprintf(stderr,"contact live diagnostic: mesh=%d null=%d equal_blank=%d software_damage_updates=%llu\n",
            int(liveMesh),int(live.isNull()),int(live==blank),static_cast<unsigned long long>(m_partialFrameUpdates-priorDamage));
        return false;
    }
    finish();
    const auto committed=capture();
    if(!check(m_order.size()==1&&!committed.isNull()&&committed!=blank,"commit retains graphite"))return false;
    const auto first=m_preparedGroups.constFind(key(m_order.first()));
    if(!check(first!=m_preparedGroups.cend()&&bool(first->contact),"committed analytic representation"))return false;
    // Ordinary content after graphite must remain above it, not behind
    // a global GPU overlay. Verify actual visible pixel color.
    setTool(pen);
    if(!setParameter(pen,"width",20.)||!setParameter(pen,"color",QVariantList{220,30,30})||!setParameter(pen,"pressure_range",QVariantList{1.,1.}))return false;
    stroke(pen,{300,80},{300,220});
    const auto mixed=capture();
    auto at=[&](const QImage &im,int x,int y){return im.pixelColor(qBound(0,qRound(x*double(im.width())/width()),im.width()-1),qBound(0,qRound(y*double(im.height())/height()),im.height()-1));};
    if(mixed.isNull())return false;
    const auto overlap=at(mixed,300,150);
    if(!check(m_order.size()==2&&overlap.red()>overlap.green()+90,"document stacking"))return false;
    // Same-layer highlighter union must remain idempotent.
    setTool(highlighter);
    stroke(highlighter,{260,150},{340,150});const auto highlighted=capture();
    stroke(highlighter,{260,150},{340,150});const auto repeated=capture();
    if(!check(m_order.size()==4&&at(highlighted,300,150)==at(repeated,300,150),"highlighter union"))return false;
    if(!live.save(artifactDir+"/contact-"+mode+"-live.png")||
       !committed.save(artifactDir+"/contact-"+mode+"-committed.png")||
       !repeated.save(artifactDir+"/contact-"+mode+"-mixed.png"))return false;
    undo();undo();undo();
    // A tool change may redraw the brush affordance around the window
    // origin. Compare the artwork and its surrounding paper, rather than
    // conflating this transient UI decoration with retained scene pixels.
    const auto sameArt=[](const QImage &frame,const QImage &reference){
        if(frame.isNull()||frame.size()!=reference.size()||frame.devicePixelRatio()!=reference.devicePixelRatio())return false;
        const int margin=qCeil(32*frame.devicePixelRatio());
        const QRect right(margin,0,frame.width()-margin,frame.height());
        const QRect below(0,margin,margin,frame.height()-margin);
        return frame.copy(right)==reference.copy(right)&&frame.copy(below)==reference.copy(below);
    };
    const auto undone=capture();
    if(!check(m_order.size()==1&&sameArt(undone,committed),"undo restores graphite")){
        undone.save(artifactDir+"/contact-"+mode+"-undo.png");
        return false;
    }
    redo();if(!check(m_order.size()==2&&sameArt(capture(),mixed),"redo restores stacking"))return false;
    if(historyOnly){
        // Keep a populated cache between each action as well as testing
        // the three coalesced history updates above.
        redo();if(!check(m_order.size()==3&&sameArt(capture(),highlighted),"warm redo restores the highlight"))return false;
        redo();if(!check(m_order.size()==4&&sameArt(capture(),repeated),"warm redo restores highlight union"))return false;
        undo();if(!check(m_order.size()==3&&sameArt(capture(),highlighted),"warm undo removes one highlight"))return false;
        undo();if(!check(m_order.size()==2&&sameArt(capture(),mixed),"warm undo restores the red crossing"))return false;
        undo();return check(m_order.size()==1&&sameArt(capture(),committed),"warm undo removes the red crossing");
    }
    {
        setTool("phenix.ink.eraser");
        if(!setParameter("phenix.ink.eraser","mode","partial")||!setParameter("phenix.ink.eraser","radius",12.))return false;
        begin(sample({190,100},.9,0));append(sample({190,230},.9,8));preview();m_frame.stop();
        const auto replacement=std::find_if(m_preparedPreview.begin(),m_preparedPreview.end(),[&](const auto &g){return bool(g.contact)&&!g.replacement.isEmpty();});
        const auto partialLive=capture();
        if(!check(replacement!=m_preparedPreview.end()&&!partialLive.isNull(),"partial erase uses negotiated fragment material"))return false;
        finish();const auto partialCommit=capture();
        // Exclude cursor feedback at the end of the eraser gesture.
        const QRect contentBand(0,120,partialCommit.width(),60);
        if(!partialLive.save(artifactDir+"/contact-"+mode+"-partial-live.png")||
           !partialCommit.save(artifactDir+"/contact-"+mode+"-partial.png"))return false;
        if(!check(m_order.size()==3,"partial erase creates two fragments")||
           !check(at(partialCommit,300,150)==overlap,"partial erase preserves stacking")||
           !check(partialLive.copy(contentBand)==partialCommit.copy(contentBand),"partial erase preview and commit match"))return false;
        undo();if(!check(m_order.size()==2&&capture()==mixed,"partial erase undo"))return false;
        if(!setParameter("phenix.ink.eraser","mode","stroke"))return false;
    }
    undo();setTool("phenix.ink.eraser");
    stroke("phenix.ink.eraser",{100,120},{100,180});
    if(!check(m_order.isEmpty()&&capture()==blank,"whole stroke erase"))return false;
    undo();if(!check(m_order.size()==1&&capture()==committed,"eraser undo"))return false;
    if(expectGpu){
        // Distinct small raster runs separated by analytic contacts.
        // Removing the first raster run renumbers every later run,
        // but their content, physical phase and bounds are unchanged.
        stroke(pen,{80,300},{120,300});
        stroke(pencil,{170,300},{210,300});
        stroke(pen,{260,300},{300,300});
        stroke(pencil,{350,300},{390,300});
        stroke(pen,{440,300},{480,300});
        setTool("phenix.ink.eraser");
        const auto before=capture();
        const auto builds=m_hybridFullRasterBuilds.load();
        begin(sample({100,280},.9,0));append(sample({100,320},.9,8));preview();m_frame.stop();
        const auto erased=capture();
        const auto delta=m_hybridFullRasterBuilds.load()-builds;
        if(!check(!before.isNull()&&!erased.isNull()&&at(erased,100,300)==at(blank,100,300)&&
            at(erased,280,300)==at(before,280,300)&&at(erased,460,300)==at(before,460,300),
            "erasing early run preserves downstream composition"))return false;
        if(!check(delta<=1,"unchanged downstream raster runs retain textures during erase"))return false;
        cancel();
        if(!check(capture()==before,"stable raster reuse restores exact pixels after cancel"))return false;
        for(int i=0;i<5;++i)undo();
        if(!check(m_order.size()==1&&capture()==committed,"mixed raster reuse fixture undo"))return false;
    }
    setTool(pencil);
    if(expectGpu){
        const auto base=m_view;
        m_measureContactCull=true;
        // Compare identical scene renders with and without culling:
        // fully offscreen, partly visible, then restored.
        for(const auto offset:{QPointF(8192.,8192.),QPointF(-280.,0.),QPointF(0.,0.)}){
            if(!navigate(base,{0,0},offset,1.))return false;
            m_contactCull=false;m_contactVisibleChunks.store(0);update();
            const auto reference=capture();const auto all=m_contactVisibleChunks.load();
            m_contactCull=true;m_contactVisibleChunks.store(0);update();
            const auto culled=capture();const auto visible=m_contactVisibleChunks.load();
            if(!check(!reference.isNull()&&reference==culled,"contact viewport culling pixel parity"))return false;
            if(offset.x()==8192.&&!check(all>0&&visible==0,"offscreen contact chunks excluded"))return false;
            std::fprintf(stderr,"contact-culling all=%zu visible=%zu\n",all,visible);
        }
        m_measureContactCull=false;
        if(!check(capture()==committed,"contact culling restores visible stroke"))return false;
        // Crossing the three-member tile-run threshold on pen-up must
        // not move graphite. Exercise rotation, non-unit zoom, and
        // fractional translation together, rather than only identity
        // cameras where discarding the off-diagonal terms is invisible.
        const QPointF pivot(width()/2.,height()/2.);
        if(!navigate(base,pivot,pivot+QPointF(.375,.625),1.25,false,.47))return false;
        const auto priorCount=m_order.size();
        stroke(pencil,{70,260},{570,260});
        const auto two=capture();
        begin(sample({70,350},.9,0));append(sample({570,350},.9,8));preview();m_frame.stop();
        const auto rotatedLive=capture();finish();const auto rotatedCommit=capture();
        if(two.isNull()||rotatedLive.size()!=two.size()||rotatedCommit.size()!=two.size())return false;
        if(!rotatedLive.save(artifactDir+"/contact-"+mode+"-rotated-pen-up-live.png")||
           !rotatedCommit.save(artifactDir+"/contact-"+mode+"-rotated-pen-up-committed.png"))return false;
        // Tile/direct paths can differ slightly at antialiased edges.
        // Compare changed-pixel support, not exact optical intensity.
        size_t both=0,either=0;
        const auto changed=[](QRgb a,QRgb b){
            return std::abs(qRed(a)-qRed(b))+std::abs(qGreen(a)-qGreen(b))+std::abs(qBlue(a)-qBlue(b))>96;
        };
        for(int y=0;y<two.height();++y)for(int x=0;x<two.width();++x){
            const auto b=two.pixel(x,y);
            const bool l=changed(b,rotatedLive.pixel(x,y)),r=changed(b,rotatedCommit.pixel(x,y));
            both+=l&&r;either+=l||r;
        }
        std::fprintf(stderr,"rotated graphite pen-up support intersection=%zu union=%zu\\n",both,either);
        if(!check(m_order.size()==priorCount+2&&either>100&&double(both)/double(either)>.85,
            "rotated graphite pen-up preserves pixel placement"))return false;
        undo();undo();
        if(!navigate(base,{0,0},{0,0},1.)||!check(capture()==committed,"rotated graphite fixture restores baseline"))return false;
    }
    QFile file(artifactDir+"/contact-"+mode+"-performance.tsv");
    if(!file.open(QIODevice::WriteOnly|QIODevice::Text))return false;
    QTextStream out(&file);out<<"backend\tsamples\tstage\tn\tp50_ms\tp95_ms\tmax_ms\n";
    auto report=[&](int n,const QString &stage,std::vector<double> times){
        if(times.empty())return;
        std::sort(times.begin(),times.end());
        auto percentile=[&](double p){return times[size_t(std::ceil(p*times.size()))-1];};
        out<<mode<<'\t'<<n<<'\t'<<stage<<'\t'<<times.size()<<'\t'<<percentile(.5)<<'\t'<<percentile(.95)<<'\t'<<times.back()<<'\n';out.flush();
    };
    QElapsedTimer timer;
    // Long eraser gestures on the same committed graphite stroke.
    // Separate CPU preview preparation, synchronous frame readback,
    // and commit; compare the early and late parts of the gesture.
    // A second cut after many gap retraces exercises retained fragments.
    {
        const QString eraser="phenix.ink.eraser";
        setTool(eraser);
        if(!setParameter(eraser,"radius",12.))return false;
        for(const QString &eraseMode:QStringList{"stroke","partial"}){
            if(!setParameter(eraser,"mode",eraseMode))return false;
            for(int count:{256,1024}){
                std::vector<double> early,late,frames,commits;
                const auto pos=[&](int i){
                    const int third=count*3/4;
                    if(i<third){
                        const double wave=1.-std::abs(std::fmod(double(i)/8.,2.)-1.);
                        return QPointF(190.,100.+130.*wave);
                    }
                    if(i==third)return QPointF(190.,100.);
                    if(i==third+1)return QPointF(430.,100.);
                    const double wave=1.-std::abs(std::fmod(double(i-third-1)/8.,2.)-1.);
                    return QPointF(430.,100.+130.*wave);
                };
                begin(sample(pos(0),.9,0));
                QImage last;
                for(int i=1;i<=count;++i){
                    append(sample(pos(i),.9,i*4));
                    if(i%16==0){
                        timer.start();preview();m_frame.stop();
                        (i<=count/2?early:late).push_back(timer.nsecsElapsed()/1e6);
                        timer.restart();last=capture();frames.push_back(timer.nsecsElapsed()/1e6);
                        if(last.isNull())return false;
                    }
                }
                timer.restart();finish();commits.push_back(timer.nsecsElapsed()/1e6);
                const auto erased=capture();
                const auto tag=QString("eraser_%1_").arg(eraseMode);
                report(count,tag+"early_prepare",early);report(count,tag+"late_prepare",late);
                report(count,tag+"frame_readback",frames);report(count,tag+"commit",commits);
                if(!check(m_order.size()==(eraseMode=="partial"?3:0),"long eraser preserves expected fragments")||
                   !check(!erased.isNull(),"long eraser produces image")||
                   !erased.save(artifactDir+"/contact-"+mode+"-"+eraseMode+"-erase-"+QString::number(count)+".png"))return false;
                undo();if(!check(m_order.size()==1&&capture()==committed,"long eraser undo restores original pigment"))return false;
            }
        }
        if(!setParameter(eraser,"mode","stroke"))return false;
        setTool(pencil);
    }
    for(int count:{256,1024,4096}){
        std::vector<double> prepare,frame,commit,growing,growingFrames;
        size_t retainedChunkUpdates=0;
        std::shared_ptr<const TexturedContactNode::Chunks> lastCapturedChunks;
        for(int repeat=0;repeat<7;++repeat){
            const auto pos=[&](int i){
                const double t=double(i)/(count-1),distance=count/256.;
                return QPointF(320.+240.*std::sin(t*distance*3.0),285.+75.*std::sin(t*distance*5.0));
            };
            begin(sample(pos(0),.3,0));
            for(int i=1;i<count;++i)append(sample(pos(i),.3+.6*double(i)/(count-1),i*4));
            timer.start();preview();m_frame.stop();const double prep=timer.nsecsElapsed()/1e6;
            timer.restart();const auto image=capture();const double read=timer.nsecsElapsed()/1e6;
            if(image.isNull()||!m_preview.contains("groups"))return false;
            timer.restart();finish();const double committedMs=timer.nsecsElapsed()/1e6;
            if(m_order.size()!=2)return false;
            if(repeat){prepare.push_back(prep);frame.push_back(read);commit.push_back(committedMs);}
            undo();capture();
        }
        // The growing trace measures the tail update cost at fixed
        // lengths, including the existing full-prefix work in the candidate.
        begin(sample({40,280},.4,0));
        for(int i=1;i<=count;++i){
            append(sample({40.+(i%500),280.+20.*std::sin(i*.03)},.6,i*4));
            if(i%32==0){
                const auto previous=std::find_if(m_preparedPreview.begin(),m_preparedPreview.end(),[](const auto &g){return bool(g.contact);});
                auto prior=previous==m_preparedPreview.end()?nullptr:previous->contact;
                timer.start();preview();m_frame.stop();if(i>count/2)growing.push_back(timer.nsecsElapsed()/1e6);
                if(expectGpu&&prior&&!prior->meshes.empty()&&!m_preparedPreview.empty()){
                    const auto match=std::find_if(m_preparedPreview.begin(),m_preparedPreview.end(),[](const auto &g){return bool(g.contact);});
                    if(match!=m_preparedPreview.end()){
                        const auto current=match->contact;
                        if(!current->meshes.empty()&&prior->meshes.front()==current->meshes.front())++retainedChunkUpdates;
                        // Check the fast path and the fallback after
                        // skipped GUI updates against the actual prefix.
                        for(const auto &base:{prior,lastCapturedChunks}){
                            size_t expected=0;
                            if(base)while(expected<base->meshes.size()&&expected<current->meshes.size()&&base->meshes[expected]==current->meshes[expected])++expected;
                            if(!check(current->sharedPrefix(base)==expected,"contact retained prefix matches scene version"))return false;
                        }
                        if(i%128==0)lastCapturedChunks=current;
                    }
                }
                // Previously this loop prepared packets without drawing
                // them. Exercise the retained scene while the trace grows.
                if(i%128==0){
                    timer.restart();const auto image=capture();
                    if(image.isNull())return false;
                    if(i>count/2)growingFrames.push_back(timer.nsecsElapsed()/1e6);
                }
            }
        }
        if(!expectGpu&&count==4096){
            const auto reuses=m_cpuContactPrefixReuses,sceneReuses=m_cpuContactSceneReuses;
            update();const auto accumulated=capture();
            if(!check(!accumulated.isNull()&&m_cpuContactPrefixReuses>reuses&&m_cpuContactSceneReuses>sceneReuses,
                "CPU live stroke reuses stable pigment and committed scene"))return false;
            m_contactReferenceReplay=true;update();const auto direct=capture();
            m_contactReferenceReplay=false;update();const auto rebuilt=capture();
            if(!check(direct==accumulated&&rebuilt==accumulated,"CPU live prefix matches full replay"))return false;
            if(!check(m_cpuContactPrefixTiles.bytes()<=8u*1024u*1024u,"CPU prefix cache budget"))return false;
            std::fprintf(stderr,"CPU contact stable chunk draws=%zu prefix hits=%zu scene hits=%zu\n",
                m_cpuContactStableDraws,m_cpuContactPrefixReuses,m_cpuContactSceneReuses);
            if(!accumulated.save(artifactDir+"/contact-cpu-accum-live.png"))return false;
        }
        if(expectGpu&&count==4096){
            const auto accumulated=capture();
            const auto checkpoint=m_contactAccumulationCheckpoint->load();
            if(!check(checkpoint>0,"live native accumulation publishes stable chunks"))return false;
            m_contactReferenceReplay=true;update();
            const auto direct=capture();
            m_contactReferenceReplay=false;update();
            const auto rebuilt=capture();
            if(!check(!direct.isNull()&&direct.size()==accumulated.size()&&rebuilt==accumulated,"live accumulation rebuild parity"))return false;
            const auto a=accumulated.convertToFormat(QImage::Format_RGB32);
            const auto b=direct.convertToFormat(QImage::Format_RGB32);
            double sum=0.;int maximum=0;
            for(int y=0;y<a.height();++y){
                const auto *pa=reinterpret_cast<const QRgb*>(a.constScanLine(y));
                const auto *pb=reinterpret_cast<const QRgb*>(b.constScanLine(y));
                for(int x=0;x<a.width();++x)for(int d:{std::abs(qRed(pa[x])-qRed(pb[x])),std::abs(qGreen(pa[x])-qGreen(pb[x])),std::abs(qBlue(pa[x])-qBlue(pb[x]))}){
                    sum+=d;maximum=std::max(maximum,d);
                }
            }
            const double mean=sum/(3.*a.width()*a.height());
            std::fprintf(stderr,"live accumulation chunks=%zu mean_rgb_error=%f max_rgb_error=%d\n",checkpoint,mean,maximum);
            if(!accumulated.save(artifactDir+"/contact-accum-live.png")||
               !direct.save(artifactDir+"/contact-accum-reference.png"))return false;
            // Both paths now render all pigment in the same native
            // half-float format before the final window composite.
            // Require exact parity, not a relaxed RGB error limit.
            if(!check(direct==accumulated,"incremental accumulation matches full precision replay"))return false;
            finish();
            const auto finalStroke=capture();
            if(!finalStroke.save(artifactDir+"/contact-accum-committed.png")||
               !check(finalStroke==accumulated,"long stroke preview matches commit"))return false;
            undo();
            if(!check(capture()==committed,"long stroke undo restores scene"))return false;
            redo();
            if(!check(capture()==finalStroke,"long stroke redo restores pigment"))return false;
            // Force the native accumulation path to rebuild at deep
            // zoom. Compare identical half-float targets, not direct
            // window blending, to isolate geometric culling.
            const auto overview=m_view;
            m_contactCull=false;
            if(!navigate(overview,{40,280},{320,240},8.,false))return false;
            timer.restart();const auto exhaustive=capture();const double exhaustiveMs=timer.nsecsElapsed()/1e6;
            const auto beforeCull=m_contactAccumulationCulled->load();
            const auto beforeAllocations=m_contactTargetAllocations->load();
            m_contactCull=true;update();
            timer.restart();const auto culled=capture();const double culledMs=timer.nsecsElapsed()/1e6;
            const auto skipped=m_contactAccumulationCulled->load()-beforeCull;
            if(!check(!exhaustive.isNull()&&culled==exhaustive,"native accumulation culling pixel parity")||
               !check(skipped>0,"native accumulation omits offscreen chunks")||
               !check(m_contactTargetAllocations->load()==beforeAllocations,"native accumulation reuses compatible target after invalidation"))return false;
            std::fprintf(stderr,"native accumulation culling skipped=%zu exhaustive_ms=%.4f culled_ms=%.4f\n",skipped,exhaustiveMs,culledMs);
            if(!navigate(overview,{0,0},{0,0},1.,false)||
               !check(capture()==finalStroke,"native accumulation zoom restores pigment"))return false;
            undo();
        }
        cancel();
        if(expectGpu&&!check(capture()==committed&&m_contactAccumulationCheckpoint->load()==0,"live accumulation cancel restores scene"))return false;
        if(expectGpu&&count>=1024&&!check(retainedChunkUpdates>0,"growing preview retains GPU chunks"))return false;
        report(count,"preview_prepare",prepare);report(count,"frame_readback",frame);report(count,"commit",commit);report(count,"growing_preview_prepare",growing);report(count,"growing_frame_readback",growingFrames);
    }
    // Isolate graphite zoom from mixed raster-tile navigation. Use the
    // already committed long horizontal graphite stroke, keeping the
    // view anchored on its center. Vary scale for every measured frame.
    if(expectGpu){
        const auto graphiteBase=m_view;
        for(int scale:{1,2,4,8}){
            std::vector<double> nav,frames,total;
            QImage last;
            for(int i=0;i<13;++i){
                timer.restart();
                if(!navigate(graphiteBase,{320,150},{320,150},scale*(1.+.004*i),true))return false;
                const double navigation=timer.nsecsElapsed()/1e6;
                timer.restart();last=capture();
                const double frameMs=timer.nsecsElapsed()/1e6;
                if(last.isNull())return false;
                if(i){nav.push_back(navigation);frames.push_back(frameMs);total.push_back(navigation+frameMs);}
            }
            const auto tag=QString::number(scale)+"x";
            report(scale,"graphite_zoom_"+tag+"_navigation",nav);
            report(scale,"graphite_zoom_"+tag+"_frame_readback",frames);
            report(scale,"graphite_zoom_"+tag+"_combined",total);
            if(!last.save(artifactDir+"/graphite-zoom-"+tag+".png"))return false;
        }
        m_zoomSettle.stop();m_zoomPreview=false;m_rasterInteractive=false;
        if(!navigate(graphiteBase,{320,150},{320,150},1.,false))return false;
        update();
        if(!check(capture()==committed,"graphite zoom restores original pixels"))return false;
        // Dense and overlapping graphite, including long curved
        // strokes. Keep the content under the zoom anchor so this
        // measures fragment overdraw rather than merely offscreen culling.
        for(int j=0;j<32;++j){
            const double y=150.+(j%8-3.5)*4.;
            const double pressure=.25+.7*double(j%5)/4.;
            begin(sample({60.,y},pressure,0));
            for(int i=1;i<=128;++i){
                const double t=double(i)/128.;
                append(sample({60.+520.*t,y+8.*std::sin(t*12.+j*.7)},pressure,i*4));
            }
            preview();m_frame.stop();finish();
        }
        const auto denseReference=capture();
        if(!check(m_order.size()==33&&!denseReference.isNull()&&denseReference!=committed,"dense graphite zoom fixture"))return false;
        size_t boundGroups=0,boundChunks=0;
        for(const auto &id:m_order){
            const auto g=m_preparedGroups.constFind(key(id));
            if(g==m_preparedGroups.cend()||!g->contact||!g->hasBounds)continue;
            auto reference=g->bounds;
            for(const auto &b:g->contact->meshBounds)if(b)reference=reference.united(*b);
            if(!check(g->committedContactBounds==reference,"retained contact bounds match exhaustive mesh bounds"))return false;
            ++boundGroups;boundChunks+=g->contact->meshBounds.size();
        }
        if(!check(boundGroups==33&&boundChunks>=boundGroups,"dense retained bounds cover committed contacts"))return false;
        std::fprintf(stderr,"dense retained bounds groups=%zu chunks=%zu\n",boundGroups,boundChunks);
        if(!denseReference.save(artifactDir+"/graphite-dense-overview.png"))return false;
        // A committed suffix must update only its affected tiles. The
        // cold dense fixture has already populated the shared cache.
        const auto appendBefore=m_contactRunCounters->appended.load();
        const auto replayBefore=m_contactRunCounters->replayed.load();
        const auto membersBefore=m_contactRunCounters->members.load();
        stroke(pencil,{300,146},{340,152});
        const auto appended=capture();
        const auto appendDelta=m_contactRunCounters->appended.load()-appendBefore;
        const auto memberDelta=m_contactRunCounters->members.load()-membersBefore;
        if(!check(!appended.isNull()&&m_order.size()==34&&appendDelta>0&&
            m_contactRunCounters->replayed.load()==replayBefore&&memberDelta==appendDelta,
            "dense scene appends only new tile members"))return false;
        std::fprintf(stderr,"dense contact append tiles=%zu members=%zu\\n",appendDelta,memberDelta);
        undo();
        if(!check(capture()==denseReference,"dense tile replay after undo restores scene"))return false;
        for(int scale:{1,2,4,8}){
            std::vector<double> nav,frames,total;
            QImage last;
            const auto allocations=m_contactTargetAllocations->load();
            const auto reused=m_contactRunCounters->reused.load(),replayed=m_contactRunCounters->replayed.load();
            const auto fallbacks=m_contactRunCounters->fallbacks.load();
            for(int i=0;i<13;++i){
                timer.restart();
                if(!navigate(graphiteBase,{320,150},{320,150},scale*(1.+.004*i),true))return false;
                const double navigation=timer.nsecsElapsed()/1e6;
                timer.restart();last=capture();
                const double frameMs=timer.nsecsElapsed()/1e6;
                if(last.isNull())return false;
                if(i){nav.push_back(navigation);frames.push_back(frameMs);total.push_back(navigation+frameMs);}
            }
            std::fprintf(stderr,"dense graphite target allocations scale=%d count=%zu\n",scale,m_contactTargetAllocations->load()-allocations);
            std::fprintf(stderr,"dense spatial composition scale=%d reused=%zu replayed=%zu fallbacks=%zu\n",scale,
                m_contactRunCounters->reused.load()-reused,m_contactRunCounters->replayed.load()-replayed,
                m_contactRunCounters->fallbacks.load()-fallbacks);
            if(!check(m_contactRunCounters->reused.load()>reused&&m_contactRunCounters->fallbacks.load()==fallbacks,
                "dense interactive zoom reuses composed document tiles"))return false;
            const auto tag=QString::number(scale)+"x";
            report(33,"graphite_dense_zoom_"+tag+"_navigation",nav);
            report(33,"graphite_dense_zoom_"+tag+"_frame_readback",frames);
            report(33,"graphite_dense_zoom_"+tag+"_combined",total);
            if(!last.save(artifactDir+"/graphite-dense-zoom-"+tag+".png"))return false;
        }
        m_zoomSettle.stop();m_zoomPreview=false;m_rasterInteractive=false;
        if(!navigate(graphiteBase,{320,150},{320,150},1.,false))return false;
        update();
        if(!check(capture()==denseReference,"dense graphite zoom restores original pixels"))return false;
        // Fractional pan offsets must not produce a new composition
        // domain on every frame. Keep the zoom fixed and restore exact
        // settled pixels when returning to the baseline.
        {
            const auto reused=m_contactRunCounters->reused.load();
            const auto fallbacks=m_contactRunCounters->fallbacks.load();
            std::vector<double> elapsed;
            QImage last;
            for(int i=1;i<=12;++i){
                timer.restart();
                if(!navigate(graphiteBase,{320,150},{320.+.125*i,150.+.25*i},1.,true))return false;
                last=capture();
                elapsed.push_back(timer.nsecsElapsed()/1e6);
                if(last.isNull())return false;
            }
            if(!check(m_contactRunCounters->reused.load()>reused&&m_contactRunCounters->fallbacks.load()==fallbacks,
                "dense fractional pan reuses composed tiles"))return false;
            report(33,"graphite_dense_fractional_pan_combined",elapsed);
            if(!last.save(artifactDir+"/graphite-dense-fractional-pan.png"))return false;
            m_zoomSettle.stop();m_zoomPreview=false;m_rasterInteractive=false;
            if(!navigate(graphiteBase,{320,150},{320,150},1.,false))return false;
            update();
            if(!check(capture()==denseReference,"dense graphite pan restores original pixels"))return false;
        }
        for(int j=0;j<32;++j)undo();
        if(!check(m_order.size()==1&&capture()==committed,"dense fixture undo restores original scene"))return false;
    }
    {
        // New, empty layer underneath existing content. Verify the
        // preview is obscured by upper-layer ink, just like the commit.
        const QString layers="phenix.layers.manage";
        if(!action(layers,QVariantMap{{"op","add"},{"name","Upper ink"}}))return false;
        stroke(pen,{300,260},{300,400});
        const auto upper=capture();
        if(upper.isNull())return false;
        const auto red=at(upper,300,330);
        if(!check(red.red()>red.green()+90,"upper layer fixture"))return false;
        if(!action(layers,QVariantMap{{"op","add"},{"name","Empty lower layer"}}))return false;
        if(m_layerOrder.size()!=3)return false;
        const auto lowerId=m_layerOrder.last().toVariant(),bottomId=m_layerOrder.first().toVariant();
        if(!check(action(layers,QVariantMap{{"op","reorder"},{"id",lowerId},{"target",bottomId}}),"reorder empty layer"))return false;
        setTool(pencil);
        begin(sample({60,330},.9,0));append(sample({580,330},.9,8));preview();m_frame.stop();
        const auto lowerLive=capture();
        if(!check(!lowerLive.isNull()&&lowerLive!=upper&&at(lowerLive,300,330)==red,"lower empty layer preview ordering"))return false;
        finish();const auto lowerCommit=capture();
        if(!check(!lowerCommit.isNull()&&lowerLive==lowerCommit,"lower layer preview matches commit"))return false;
        if(!lowerCommit.save(artifactDir+"/contact-"+mode+"-layers.png"))return false;
    }
    {
        // Exercise a real document edit while a rotated view is warm,
        // then compare against direct paint with raster reuse disabled.
        setTool(pen);
        const auto base=m_view;
        const QPointF pivot(width()/2.,height()/2.);
        if(!navigate(base,pivot,pivot,1.,false,.35))return false;
        const auto rotated=m_view;
        const auto before=capture();
        const auto count=m_order.size();
        if(before.isNull())return false;
        auto direct=[&]{
            const bool tiles=m_hybridTiles,views=m_reuseViews,world=m_reuseTiles,pan=m_reusePan;
            m_hybridTiles=false;m_reuseViews=false;m_reuseTiles=false;m_reusePan=false;
            m_cache={};m_cachedCount=0;update();
            const auto image=capture();
            m_hybridTiles=tiles;m_reuseViews=views;m_reuseTiles=world;m_reusePan=pan;
            update();return image;
        };
        // Draw in display coordinates; rotated projection and damage
        // calculation must agree about the changed document region.
        stroke(pen,pivot+QPointF(-72.,-34.),pivot+QPointF(64.,23.));
        const auto edited=capture();
        if(!check(m_order.size()==count+1&&m_view==rotated&&!edited.isNull()&&edited!=before,
            "rotated edit changes pixels without changing camera"))return false;
        if(!edited.save(artifactDir+"/contact-"+mode+"-rotated-edit.png"))return false;
        if(!check(edited==direct(),"rotated edit matches full raster repaint"))return false;
        if(!navigate(rotated,{0,0},{8192,8192},1.)||capture().isNull())return false;
        if(!navigate(rotated,{0,0},{0,0},1.)||!check(capture()==edited,"rotated edit survives cached revisit"))return false;
        undo();
        if(!check(m_order.size()==count&&m_view==rotated&&capture()==before,"rotated undo restores prior pixels"))return false;
        if(!check(direct()==before,"rotated undo matches full raster repaint"))return false;
        redo();
        if(!check(m_order.size()==count+1&&capture()==edited,"rotated redo restores edited pixels"))return false;
        undo();
        if(!check(capture()==before,"rotated edit fixture restores baseline"))return false;
        if(!navigate(base,{0,0},{0,0},1.))return false;
    }
    if(expectGpu){
        // Dense ordinary content in the mixed renderer. Measure cold
        // whole-run raster vs warm world tiles on nonidentical views.
        for(int i=0;i<48;++i)stroke(pen,{30.+i%8*72.,30.+i/8*56.},{85.+i%8*72.,75.+i/8*56.});
        const auto base=m_view;
        auto pan=[&](int i){return navigate(base,{0,0},{double(i%4)*32.,double(i%3)*16.},1.);};
        std::vector<QImage> reference;
        std::vector<double> cold,warm;
        m_hybridTiles=false;
        for(int i=0;i<12;++i){
            if(!pan(i))return false;
            timer.restart();reference.push_back(capture());cold.push_back(timer.nsecsElapsed()/1e6);
        }
        m_hybridTiles=true;
        const auto hits=m_hybridTileHits.load();
        const auto rasters=m_hybridTileRasters.load();
        for(int i=0;i<12;++i){
            if(!pan(i))return false;
            timer.restart();const auto image=capture();warm.push_back(timer.nsecsElapsed()/1e6);
            // The same physical pixel lattice at integer translation
            // must match the untiled reference exactly.
            if(!check(image==reference[size_t(i)],"hybrid tile pan matches reference"))return false;
        }
        if(!check(m_hybridTileHits.load()>hits&&m_hybridTileRasters.load()>rasters,"hybrid tile pan retains raster work"))return false;
        report(48,"hybrid_pan_uncached",cold);report(48,"hybrid_pan_tiles",warm);
        // Compare settled rotated tile paint against whole-run paint
        // on the same backend and physical pixel lattice. Revisit
        // angles and translate without changing their linear transform.
        {
            const QPointF pivot(width()/2.,height()/2.);
            const double angles[]={.35,1.5707963267948966,-.6,.35,.35};
            const QPointF offsets[]={{0,0},{0,0},{0,0},{0,0},{32,16}};
            std::vector<QImage> rotatedReference;
            std::vector<double> directTimes,tiledTimes;
            m_hybridTiles=false;
            for(int i=0;i<5;++i){
                if(!navigate(base,pivot,pivot+offsets[i],1.,false,angles[i]))return false;
                timer.restart();const auto image=capture();directTimes.push_back(timer.nsecsElapsed()/1e6);
                if(image.isNull())return false;
                rotatedReference.push_back(image);
            }
            m_hybridTiles=true;
            const auto rotationHits=m_hybridTileHits.load();
            const auto rotationRasters=m_hybridTileRasters.load();
            for(int i=0;i<5;++i){
                if(!navigate(base,pivot,pivot+offsets[i],1.,false,angles[i]))return false;
                timer.restart();const auto image=capture();tiledTimes.push_back(timer.nsecsElapsed()/1e6);
                if(!image.save(artifactDir+"/contact-"+mode+"-rotated-"+QString::number(i)+".png"))return false;
                if(!check(image==rotatedReference[size_t(i)],"rotated hybrid tiles match direct paint")){
                    rotatedReference[size_t(i)].save(artifactDir+"/contact-"+mode+"-rotated-reference-"+QString::number(i)+".png");
                    return false;
                }
            }
            if(!check(m_hybridTileHits.load()>rotationHits&&m_hybridTileRasters.load()>rotationRasters,
                "rotated hybrid tiles build distinct lattices and reuse revisits"))return false;
            report(48,"hybrid_rotation_direct",directTimes);report(48,"hybrid_rotation_tiles",tiledTimes);
            if(!pan(0)||!check(capture()==reference[0],"rotation reset restores original mixed pixels"))return false;
        }
        // Several nearby zoom factors share a raster resolution
        // during interaction; settling returns exact pixels.
        std::vector<double> exactZoom,interactiveZoom;
        const auto zoom=[&](int i,bool interactive){
            return navigate(base,{320,240},{320,240},1.01+0.004*i,interactive);
        };
        for(int i=0;i<12;++i){
            if(!zoom(i,false))return false;
            timer.restart();const auto image=capture();exactZoom.push_back(timer.nsecsElapsed()/1e6);
            if(image.isNull())return false;
        }
        const auto exactFinal=capture();
        if(!navigate(base,{320,240},{320,240},1.))return false;
        if(capture().isNull())return false;
        const auto zoomHits=m_hybridTileHits.load();
        for(int i=0;i<12;++i){
            if(!zoom(i,true))return false;
            timer.restart();const auto image=capture();interactiveZoom.push_back(timer.nsecsElapsed()/1e6);
            if(image.isNull())return false;
        }
        if(!check(m_hybridTileHits.load()>zoomHits,"interactive zoom reuses resolution tiles"))return false;
        m_zoomSettle.stop();m_zoomPreview=false;m_rasterInteractive=false;update();
        if(!check(capture()==exactFinal,"interactive zoom settles to exact pixels"))return false;
        report(48,"hybrid_zoom_exact",exactZoom);report(48,"hybrid_zoom_interactive",interactiveZoom);
        // A genuinely cold zoom bucket must populate reusable tiles
        // rather than repeatedly falling back to exact whole-run paint.
        // Use an integral device origin for comparison against the
        // untiled path (fractional translations resample world tiles).
        const auto coldBase=QJsonObject{{"scale",1.},{"offset",QJsonObject{{"x",0.},{"y",0.}}}};
        if(!navigate(coldBase,{0,0},{0,0},2.301,false))return false;
        const auto exactColdReference=capture();
        const auto coldZoomFallbacks=m_hybridBudgetFallbacks.load();
        const auto coldZoomRasters=m_hybridTileRasters.load();
        if(!navigate(coldBase,{0,0},{0,0},2.3,true)||capture().isNull())return false;
        const auto coldZoomHits=m_hybridTileHits.load();
        if(!navigate(coldBase,{0,0},{0,0},2.301,true)||capture().isNull())return false;
        if(!check(m_hybridBudgetFallbacks.load()==coldZoomFallbacks&&
            m_hybridTileRasters.load()>coldZoomRasters&&m_hybridTileHits.load()>coldZoomHits,
            "cold zoom populates and reuses raster bucket without budget fallback"))return false;
        m_zoomSettle.stop();m_zoomPreview=false;m_rasterInteractive=false;update();
        const auto coldZoomSettled=capture();
        m_hybridTiles=false;update();
        if(!check(!coldZoomSettled.isNull()&&coldZoomSettled==exactColdReference&&capture()==coldZoomSettled,"cold zoom settles to exact reference at integral origin"))return false;
        // A fractional-origin settled tile must match ordinary
        // rasterization rather than filtering an already sampled tile.
        const auto fractional=QPointF(0.375,-0.625);
        if(!navigate(coldBase,{0,0},fractional,2.301,false))return false;
        const auto fractionalReference=capture();
        m_hybridTiles=true;update();
        const auto fractionalTiled=capture();
        if(!check(!fractionalReference.isNull()&&fractionalTiled==fractionalReference,"fractional settled tiles match exact raster reference"))return false;
        if(!navigate(coldBase,{0,0},fractional+QPointF(32.,16.),2.301,false)||capture().isNull())return false;
        const auto fractionalHits=m_hybridTileHits.load();
        if(!navigate(coldBase,{0,0},fractional,2.301,false)||
            !check(capture()==fractionalReference&&m_hybridTileHits.load()>fractionalHits,"fractional phase retains integer-pan tile reuse"))return false;
        // A distant pan detaches all original raster nodes. Returning
        // must reuse the texture resource rather than raster or upload.
        if(!pan(0))return false;
        const auto revisitReference=capture();
        if(revisitReference.isNull())return false;
        std::vector<double> revisit;
        for(int i=0;i<12;++i){
            if(!navigate(base,{0,0},{8192.,8192.},1.))return false;
            if(capture().isNull())return false;
            const auto uploads=m_hybridTextureUploads.load();
            const auto reuses=m_hybridTextureReuses.load();
            if(!pan(0))return false;
            timer.restart();const auto returned=capture();revisit.push_back(timer.nsecsElapsed()/1e6);
            if(!check(returned==revisitReference,"offscreen texture revisit matches reference"))return false;
            if(!check(m_hybridTextureUploads.load()==uploads&&m_hybridTextureReuses.load()>reuses,"offscreen texture revisit avoids upload"))return false;
        }
        report(48,"hybrid_texture_revisit",revisit);
        // A new physical scale gives a genuinely cold lattice.
        // Use the exact non-tiled frame as reference, then exercise
        // automatic budget admission with an integral pan.
        const auto coldPanBase=m_view;
        m_hybridTiles=false;
        if(!navigate(coldPanBase,{0,0},{0,0},1.5))return false;
        const auto scaled=m_view;
        if(!navigate(scaled,{0,0},{32,16},1.))return false;
        const auto budgetReference=capture();
        if(budgetReference.isNull())return false;
        m_hybridTiles=true;
        const auto fallbacks=m_hybridBudgetFallbacks.load();
        std::vector<double> budgetFrames;
        for(int i=0;i<12;++i){
            if(!navigate(scaled,{0,0},{32,16},1.,true))return false;
            timer.restart();const auto image=capture();budgetFrames.push_back(timer.nsecsElapsed()/1e6);
            if(!check(image==budgetReference,"budgeted navigation preserves complete paint"))return false;
        }
        if(!check(m_hybridBudgetFallbacks.load()>fallbacks,"cold raster admission uses complete fallback"))return false;
        m_zoomSettle.stop();m_zoomPreview=false;m_rasterInteractive=false;update();
        if(!check(capture()==budgetReference,"budgeted raster settles exactly"))return false;
        report(48,"hybrid_budgeted_pan",budgetFrames);
        // Exercise directional prefetch at a fresh resolution.
        // A completed idle pass must never alter the visible pixels.
        if(!navigate(coldPanBase,{0,0},{-320,0},1.75))return false;
        if(!navigate(m_view,{0,0},{64,0},1.,true))return false;
        m_zoomSettle.stop();m_zoomPreview=false;m_rasterInteractive=false;
        const auto beforePrefetch=capture();
        const auto prepared=m_hybridPrefetchPrepared.load();
        const auto prefetchedHits=m_hybridPrefetchHits.load();
        m_prefetchRequested=true;update();
        if(!check(capture()==beforePrefetch,"idle prefetch preserves visible pixels"))return false;
        const auto newPrepared=m_hybridPrefetchPrepared.load()-prepared;
        if(!navigate(m_view,{0,0},{256,0},1.))return false;
        timer.restart();const auto predictedPan=capture();const auto predictedMs=timer.nsecsElapsed()/1e6;
        m_hybridTiles=false;update();
        if(!check(capture()==predictedPan,"prefetched pan matches direct paint"))return false;
        m_hybridTiles=true;update();
        // The deterministic core test checks direction and membership.
        // The host soft deadline can legitimately decline every task.
        std::fprintf(stderr,"prefetch prepared=%llu promoted=%llu pan_ms=%.4f\n",
            static_cast<unsigned long long>(newPrepared),
            static_cast<unsigned long long>(m_hybridPrefetchHits.load()-prefetchedHits),predictedMs);
    }
    return true;
}
// Observational benchmark: identical visible fixtures at different
// document sizes, plus dense, long-stroke and seeded mixed documents.
// No timing threshold determines correctness.
bool CanvasItem::largeCanvasBench(const QString &directory,const QString &artifactDir,bool expectGpu) {
    if(m_hybrid!=expectGpu||!window())return false;
    QDir().mkpath(artifactDir);
    QFile raw(artifactDir+"/large-canvas-"+QString(expectGpu?"gpu":"cpu")+"-raw.tsv");
    QFile summary(artifactDir+"/large-canvas-"+QString(expectGpu?"gpu":"cpu")+"-summary.tsv");
    if(!raw.open(QIODevice::WriteOnly|QIODevice::Text)||!summary.open(QIODevice::WriteOnly|QIODevice::Text))return false;
    m_measureFrameStages=true;
    QFile stageFile(artifactDir+"/large-canvas-"+QString(expectGpu?"gpu":"cpu")+"-scene-stages.tsv");
    if(!stageFile.open(QIODevice::WriteOnly|QIODevice::Text))return false;
    QTextStream stageRows(&stageFile);
    stageRows<<"backend\tfixture\tstage\titeration\tvisited_groups\traster_entries\tordered_traversal_inclusive_ms\traster_flush_inclusive_ms\tcontact_flush_inclusive_ms\tcoverage_flush_inclusive_ms\traster_plan_ms\n";
    QFile workFile(artifactDir+"/large-canvas-"+QString(expectGpu?"gpu":"cpu")+"-frame-work.tsv");
    if(!workFile.open(QIODevice::WriteOnly|QIODevice::Text))return false;
    QTextStream rows(&raw),stats(&summary),workRows(&workFile);
    const QString fields="backend\tfixture\tseed\tvisible_objects\tremote_objects\tsamples_per_stroke\trandomized\tmixed_remote\tstage";
    rows<<fields<<"\titeration\tms\n";
    stats<<fields<<"\titerations\tp50_ms\tp95_ms\tmax_ms\n";
    workRows<<fields<<"\titeration\tms\traster_hits\traster_builds\ttexture_uploads\tbudget_fallbacks\tfull_raster_builds\tfull_raster_paint_ms\tcontact_reuses\tcontact_appends\tcontact_replays\tcontact_members\tcontact_fallbacks\tcontact_target_allocations\tcoverage_compiles\tcoverage_reuses\n";
    struct Case{const char *name;size_t local,remote,detail;uint64_t seed;bool random,mixed;};
    bool seedOk=false;
    const auto rotatingSeed=qEnvironmentVariable("CANVAS_BENCH_SEED").toULongLong(&seedOk);
    const std::vector<Case> cases={
        {"scale-128",128,0,8,42,false,false},
        {"scale-1128",128,1000,8,42,false,false},
        {"scale-10128",128,10000,8,42,false,false},
        {"scale-100128",128,100000,8,42,false,false},
        {"sparse",16,1000,8,42,false,false},
        {"dense",512,1000,8,42,false,false},
        {"detailed",128,1000,64,42,false,false},
        {"long-strokes",32,1000,256,42,false,false},
        {"random-mixed-fixed",128,1000,24,20261130,true,true},
        {"random-mixed-rotating",128,1000,24,seedOk?rotatingSeed:uint64_t(987654321),true,true}
    };
    const QString mode=expectGpu?"gpu":"cpu";
    const auto suite=qEnvironmentVariable("CANVAS_BENCH_GROUP","all");
    if(suite!="all"&&suite!="scale"&&suite!="workload"&&suite!="mixed")return false;
    size_t completed=0;
    QElapsedTimer clock;
    auto capture=[&]{
        QCoreApplication::processEvents();
        return window()->grabWindow();
    };
    auto rss=[]()->QString{
        QFile status("/proc/self/status");
        if(!status.open(QIODevice::ReadOnly))return "unavailable";
        for(auto line:status.readAll().split('\n'))if(line.startsWith("VmRSS:"))return QString::fromUtf8(line.mid(6).trimmed());
        return "unavailable";
    };
    QImage baseline,rotatedBaseline;
    for(const auto &c:cases){
        const QString name=QString::fromLatin1(c.name);
        const QString group=name.startsWith("scale-")?"scale":name.startsWith("random-")?"mixed":"workload";
        if(suite!="all"&&suite!=group)continue;
        const auto prefix=QString("%1\t%2\t%3\t%4\t%5\t%6\t%7\t%8\t").arg(mode).arg(name)
            .arg(qulonglong(c.seed)).arg(qulonglong(c.local)).arg(qulonglong(c.remote)).arg(qulonglong(c.detail)).arg(int(c.random)).arg(int(c.mixed));
        QMap<QString,std::vector<double>> timings;
        auto record=[&](const QString &stage,double elapsed,int i){
            rows<<prefix<<stage<<'\t'<<i<<'\t'<<elapsed<<'\n';
            timings[stage].push_back(elapsed);
            rows.flush(); // retain completed samples even on interruption
        };
        // Sample monotonic render-thread counters around each readback,
        // not around navigation packet preparation. Preserve the timing
        // schema consumed by existing CI and write attribution separately.
        auto snapshotWork=[&]{
            return std::array<quint64,14>{
                m_hybridTileHits.load(),m_hybridTileRasters.load(),
                m_hybridTextureUploads.load(),m_hybridBudgetFallbacks.load(),
                m_hybridFullRasterBuilds.load(),m_hybridFullRasterPaintNs.load(),
                quint64(m_contactRunCounters->reused.load()),quint64(m_contactRunCounters->appended.load()),
                quint64(m_contactRunCounters->replayed.load()),quint64(m_contactRunCounters->members.load()),
                quint64(m_contactRunCounters->fallbacks.load()),quint64(m_contactTargetAllocations->load()),
                m_hybridCoverageCompiles.load(),m_hybridCoverageReuses.load()};
        };
        auto timed=[&](const QString &stage,int i,auto work){
            const bool frame=stage.endsWith("_frame_readback")||stage=="prefetch_idle";
            const auto before=frame?snapshotWork():std::array<quint64,14>{};
            auto stageSnapshot=[&]{return std::array<quint64,7>{m_sceneVisited.load(),m_sceneRasterEntries.load(),
                m_sceneTraversalNs.load(),m_sceneRasterFlushNs.load(),m_sceneContactFlushNs.load(),m_sceneCoverageFlushNs.load(),m_scenePlanNs.load()};};
            const auto stagesBefore=frame?stageSnapshot():std::array<quint64,7>{};
            clock.restart();const bool ok=work();const double elapsed=clock.nsecsElapsed()/1e6;
            const auto after=frame?snapshotWork():std::array<quint64,14>{};
            if(frame){
                const auto stagesAfter=stageSnapshot();
                stageRows<<mode<<'\t'<<name<<'\t'<<stage<<'\t'<<i;
                for(size_t n=0;n<stagesBefore.size();++n){
                    stageRows<<'\t';
                    if(n<2)stageRows<<qulonglong(stagesAfter[n]-stagesBefore[n]);
                    else stageRows<<double(stagesAfter[n]-stagesBefore[n])/1e6;
                }
                stageRows<<'\n';stageRows.flush();
            }
            record(stage,elapsed,i);
            if(frame){
                workRows<<prefix<<stage<<'\t'<<i<<'\t'<<elapsed;
                for(size_t n=0;n<before.size();++n){
                    workRows<<'\t';
                    if(n==5)workRows<<double(after[n]-before[n])/1e6;
                    else workRows<<qulonglong(after[n]-before[n]);
                }
                workRows<<'\n';workRows.flush();
            }
            return ok;
        };
        const auto path=QDir(directory).filePath(name+".canvas");
        clock.start();
        if(!canvas_benchmark_fixture(path.toUtf8().constData(),c.local,c.remote,c.detail,c.seed,c.random,c.mixed))return false;
        record("fixture_generation",clock.nsecsElapsed()/1e6,0);
        if(!timed("open_and_prepare",0,[&]{return open(QUrl::fromLocalFile(path));}))return false;
        m_prefetchIdle.stop();m_prefetchRequested=false;m_prefetchDelta={};
        const auto home=QJsonObject{{"scale",1.},{"offset",QJsonObject{{"x",0.},{"y",0.}}}};
        if(!canvas_view(json(home).constData()))return false;
        reload();
        QImage initial;
        const auto firstVisited=m_sceneVisited.load();
        if(!timed("first_frame_readback",0,[&]{initial=capture();return !initial.isNull();}))return false;
        const auto initialVisited=m_sceneVisited.load()-firstVisited;
        if(m_order.size()!=qsizetype(c.local+c.remote))return false;
        // Scale fixtures place every remote ordinary path beyond
        // (4096,4096); the local prefix is identical. At most the
        // first remote slot can be an unconditional contact barrier.
        // Count work, not elapsed time: a cold viewport may run more
        // than one paint during readback, but must not scan 100k.
        const auto checkLocalWork=[&](quint64 visited,const char *stage){
            if(!name.startsWith("scale-")||c.remote==0)return true;
            const auto bound=quint64(4*(c.local+1));
            const bool ok=visited<=bound;
            std::fprintf(stderr,"viewport-bounded work %s %s %s visited=%llu bound=%llu %s\n",
                qPrintable(mode),qPrintable(name),stage,
                static_cast<unsigned long long>(visited),static_cast<unsigned long long>(bound),ok?"PASS":"FAIL");
            return ok;
        };
        if(!checkLocalWork(initialVisited,"cold-local-frame"))return false;
        if(name=="scale-128")baseline=initial;
        // Correctness is mandatory; timing thresholds remain observational.
        if(name.startsWith("scale-")){
            const bool same=initial==baseline;
            std::fprintf(stderr,"large canvas %s visible-prefix parity: %s\n",qPrintable(name),same?"match":"DIFF");
            if(!same)return false;
        }
        std::fprintf(stderr,"large canvas %s backend=%s seed=%llu objects=%lld RSS=%s\n",qPrintable(name),qPrintable(mode),
            static_cast<unsigned long long>(c.seed),static_cast<long long>(m_order.size()),qPrintable(rss()));
        if(!initial.save(artifactDir+"/large-"+mode+"-"+name+".png"))return false;
        auto viewFrame=[&](const QString &stage,int i,QPointF delta,double scale,bool interactive){
            if(!timed(stage+"_navigation",i,[&]{return navigate(home,{0,0},delta,scale,interactive);}))return false;
            // Keep speculative work separate from measured navigation.
            m_prefetchIdle.stop();m_prefetchRequested=false;m_prefetchDelta={};
            return timed(stage+"_frame_readback",i,[&]{return !capture().isNull();});
        };
        // Independent traces, not a random walk which might drift
        // entirely away from the local fixture.
        for(int i=0;i<16;++i){
            if(!viewFrame("small_pan",i,{double((i%5)*17-34),double((i%3)*13-13)},1.,true))return false;
        }
        for(int i=0;i<8;++i){
            const auto delta=i%2?QPointF(0.,0.):QPointF(-4096.-(i/2)*384.,-4096.);
            if(!viewFrame("far_pan_revisit",i,delta,1.,false))return false;
        }
        for(int i=0;i<12;++i){
            if(!viewFrame("zoom",i,{0.,0.},0.8+0.06*i,true))return false;
        }
        if(!viewFrame("zoom_settle",0,{0.,0.},1.,false))return false;
        // Rotation trace measures navigation and rendered frames on
        // both backends. Preserve the same local/remote fixture and
        // include repeated angles and combined zoom/rotation.
        const QPointF pivot(width()/2.,height()/2.);
        const double angles[]={0.,.12,.35,.7,1.5707963267948966,-.35,.35,.12};
        for(int i=0;i<8;++i){
            const double scale=i%2?1.15:1.;
            if(!timed("rotate_zoom_navigation",i,[&]{return navigate(home,pivot,pivot,scale,true,angles[i]);}))return false;
            m_prefetchIdle.stop();m_prefetchRequested=false;m_prefetchDelta={};
            if(!timed("rotate_zoom_frame_readback",i,[&]{return !capture().isNull();}))return false;
        }
        if(!timed("rotation_settle_navigation",0,[&]{return navigate(home,pivot,pivot,1.,false,.35);}))return false;
        QImage rotated;
        const auto rotatedVisited=m_sceneVisited.load();
        if(!timed("rotation_settle_frame_readback",0,[&]{rotated=capture();return !rotated.isNull();}))return false;
        if(!checkLocalWork(m_sceneVisited.load()-rotatedVisited,"settled-rotated-frame"))return false;
        if(name.startsWith("scale-")){
            // Inspect the actual shared index as well as traversal
            // counters, independently of exact-view cache hits.
            const auto device=viewTransform(m_view)*QTransform::fromScale(window()->devicePixelRatio(),window()->devicePixelRatio());
            const double pad=2.*CANVAS_RASTER_TILE_SIDE+2.*CANVAS_RASTER_TILE_GUTTER+8.;
            const QRectF extent(0.,0.,width()*window()->devicePixelRatio(),height()*window()->devicePixelRatio());
            const auto candidates=sceneCandidates(device,extent,pad,true);
            const auto query=canvas_ordered_query_view(candidates.get());
            if(!candidates||query.count==0||query.count>c.local+1){
                std::fprintf(stderr,"viewport-bounded index %s %s candidates=%zu local=%zu FAIL\n",
                    qPrintable(mode),qPrintable(name),query.count,c.local);return false;
            }
            std::fprintf(stderr,"viewport-bounded index %s %s candidates=%zu local=%zu PASS\n",
                qPrintable(mode),qPrintable(name),query.count,c.local);
        }
        if(!rotated.save(artifactDir+"/large-"+mode+"-"+name+"-rotated.png"))return false;
        if(name=="scale-128")rotatedBaseline=rotated;
        if(name.startsWith("scale-")&&rotated!=rotatedBaseline){
            std::fprintf(stderr,"large canvas %s rotated visible-prefix parity: DIFF\n",qPrintable(name));return false;
        }
        // Revisit an exact settled rotated view after another angle.
        if(!navigate(home,pivot,pivot,1.,false,-.6)||capture().isNull()||
            !navigate(home,pivot,pivot,1.,false,.35)||capture()!=rotated){
            std::fprintf(stderr,"large canvas %s rotated revisit parity: DIFF\n",qPrintable(name));return false;
        }
        if(!navigate(home,pivot,pivot,1.,false,0.)||capture()!=initial){
            std::fprintf(stderr,"large canvas %s rotation reset parity: DIFF\n",qPrintable(name));return false;
        }
        std::fprintf(stderr,"large canvas %s rotation parity: match\n",qPrintable(name));
        // Replay normal production input over the local viewport.
        for(const QString &tool:QStringList{"phenix.ink.pen","phenix.ink.pencil","phenix.ink.eraser"}){
            setTool(tool);
            for(int i=0;i<3;++i){
                const auto pos=[&](int j){return QPointF(60.+j*5.,220.+18.*std::sin(j*0.18+i));};
                begin(sample(pos(0),.7,0));
                for(int j=1;j<64;++j)append(sample(pos(j),.7,j*4));
                if(!timed(tool+"_preview",i,[&]{preview();m_frame.stop();return true;}))return false;
                const auto previewVisited=m_sceneVisited.load();
                if(!timed(tool+"_live_frame_readback",i,[&]{return !capture().isNull();}))return false;
                if(!checkLocalWork(m_sceneVisited.load()-previewVisited,"live-edit-preview"))return false;
                if(tool=="phenix.ink.eraser"){
                    if(!timed(tool+"_cancel",i,[&]{cancel();return true;}))return false;
                    continue;
                }
                if(!timed(tool+"_commit",i,[&]{finish();return true;}))return false;
                if(!timed(tool+"_committed_frame_readback",i,[&]{return !capture().isNull();}))return false;
                if(!timed(tool+"_undo",i,[&]{undo();return true;}))return false;
                if(!timed(tool+"_undo_frame_readback",i,[&]{return !capture().isNull();}))return false;
            }
        }
        // Prefetch is measured separately from normal navigation.
        if(expectGpu){
            if(!viewFrame("prefetch_prepare",0,{0.,0.},1.25,false))return false;
            m_prefetchIdle.stop();
            const auto before=m_hybridPrefetchPrepared.load(),hits=m_hybridPrefetchHits.load();
            m_prefetchDelta={-256.,0.};
            m_prefetchRequested=true;update();
            if(!timed("prefetch_idle",0,[&]{return !capture().isNull();}))return false;
            if(!viewFrame("prefetch_next_pan",0,{-256.,0.},1.25,false))return false;
            std::fprintf(stderr,"large canvas %s prefetch generated=%llu consumed=%llu\n",qPrintable(name),
                static_cast<unsigned long long>(m_hybridPrefetchPrepared.load()-before),
                static_cast<unsigned long long>(m_hybridPrefetchHits.load()-hits));
            m_prefetchIdle.stop();m_prefetchRequested=false;m_prefetchDelta={};
        }
        for(auto it=timings.begin();it!=timings.end();++it){
            auto &values=it.value();std::sort(values.begin(),values.end());
            const auto at=[&](double p){return values[size_t(std::ceil(p*values.size()))-1];};
            stats<<prefix<<it.key()<<'\t'<<values.size()<<'\t'<<at(.5)<<'\t'<<at(.95)<<'\t'<<values.back()<<'\n';
        }
        rows.flush();stats.flush();
        ++completed;
        std::fprintf(stderr,"large canvas fixture complete: %s %s\n",qPrintable(mode),qPrintable(name));
    }
    m_prefetchIdle.stop();m_prefetchRequested=false;m_prefetchDelta={};
    m_measureFrameStages=false;
    const size_t expected=suite=="all"?10:suite=="mixed"?2:4;
    return completed==expected;
}
bool CanvasItem::benchmark(const QString &path,const QString &artifactDir) {
    if(!open(QUrl::fromLocalFile(path))||!installBindings(InputAdapter::defaults()))return false;
    // Transport-only comparison fixture: both encodings must use
    // identical primitives, not compare two different material models.
    // Production and contactSceneBench always negotiate contacts.
    if(!canvas_contact_rendering(false))return false;
    reload(true);
    QDir().mkpath(artifactDir);
    QFile file(artifactDir+"/performance.tsv");
    if(!file.open(QIODevice::WriteOnly|QIODevice::Text))return false;
    QTextStream report(&file);
    report<<"workload\tobjects\tsamples\titerations\tp50_ms\tp95_ms\tmax_ms\n";
    auto measure=[&](const QString &name,int objects,int samples,int iterations,auto operation){
        std::vector<double> times;times.reserve(iterations);
        operation(-1); // untimed warmup
        for(int i=0;i<iterations;++i){
            QElapsedTimer timer;timer.start();operation(i);times.push_back(timer.nsecsElapsed()/1e6);
        }
        std::sort(times.begin(),times.end());
        const auto at=[&](double q){return times[std::min(times.size()-1,size_t(std::ceil(q*times.size())-1))];};
        report<<name<<'\t'<<objects<<'\t'<<samples<<'\t'<<iterations<<'\t'<<at(.50)<<'\t'<<at(.95)<<'\t'<<times.back()<<'\n';
        report.flush();
        std::fprintf(stderr,"bench %s objects=%d samples=%d p50=%.4fms p95=%.4fms max=%.4fms\n",qPrintable(name),objects,samples,at(.5),at(.95),times.back());
    };
    bool ok=true;
    auto benchCheck=[](bool value,const char *expression,int line){if(!value)std::fprintf(stderr,"benchmark invariant failed line %d: %s\n",line,expression);return value;};
    // Cold includes Rust geometry, transport, native raster and PNG;
    // warm measures dependency-aware cache lookup without rerendering.
    for(const auto &tool:QStringList{"phenix.ink.pen","phenix.ink.pencil"}){
        const auto panel=menu(tool).value("panel").toMap();
        const auto values=panel.value("values");
        QStringList keys;
        for(const auto &entry:panel.value("parameters").toList()){
            const auto descriptor=entry.toMap(),kind=descriptor.value("kind").toMap();
            if(kind.value("type")=="number"&&kind.value("max").toDouble()>kind.value("min").toDouble()){
                const auto key=descriptor.value("key").toString();
                // Numeric settings need not provide a visual sweep.
                if(!parameterPreview(tool,key,values,160,36).value("frame").value<QImage>().isNull())
                    keys.append(key);
            }
        }
        if(keys.isEmpty())return false;
        for(int count:{1,10,20}){
            QVariantList requests;
            for(int i=0;i<count;++i)requests.append(QVariantMap{{"tool",tool},{"key",keys[i%keys.size()]},{"values",values},{"width",160+i},{"height",36}});
            m_parameterPreviews.clear();
            const auto serialReference=parameterPreviewsImpl(requests,false);
            m_parameterPreviews.clear();
            const auto parallelReference=parameterPreviewsImpl(requests,true);
            ok &= benchCheck(bool(serialReference==parallelReference),"serialReference==parallelReference",__LINE__);
            measure("parameter_previews_serial_raster/"+tool,0,count,11,[&](int){
                m_parameterPreviews.clear();
                ok &= benchCheck(bool(parameterPreviewsImpl(requests,false)==serialReference),"parameterPreviewsImpl(requests,false)==serialReference",__LINE__);
            });
            for(bool cold:{true,false}){
                m_parameterPreviews.clear();
                measure((cold?"parameter_previews_cold/":"parameter_previews_warm/")+tool,0,count,11,[&](int){
                    if(cold)m_parameterPreviews.clear();
                    auto results=parameterPreviews(requests);
                    ok &= benchCheck(bool(results.size()==count),"results.size()==count",__LINE__);
                    for(const auto &result:results)ok &= benchCheck(bool(!result.toMap().value("frame").value<QImage>().isNull()),"parameter preview returns pixels",__LINE__);
                });
            }
        }
    }
    m_parameterPreviews.clear();
    m_reuseTiles=false;
    // Preserve the exhaustive decoder reference for the existing
    // raster benchmarks; compare numeric transport separately below.
    m_numericScene=false;reload(true);
    // Compare the same live gesture across full and compact transport.
    // Prepare the preceding samples outside the measured tail update.
    for(const auto &tool:QStringList{"phenix.ink.pen","phenix.ink.pencil","phenix.ink.highlighter"}){
        for(int count:{256,1024,4096}){
            QJsonArray prefix,tail;
            for(int i=0;i<count;++i){
                auto s=sample({20+i*.6,120+10*std::sin(i*.06)},.2+.65*(.5+.5*std::sin(i*.019)),i*4);
                if(i<count-16)prefix.append(s);else tail.append(s);
            }
            const auto prefixWire=json(prefix),tailWire=json(tail);
            const auto toolWire=tool.toUtf8();
            QJsonObject expected,actual;
            qint64 fullBytes=0,compactBytes=0;
            auto packet=[&](bool compact,const QByteArray &samples,size_t start,qint64 &bytes){
                auto *raw=compact?canvas_preview_delta(toolWire.constData(),samples.constData(),m_gesture.epoch(),start):canvas_preview(toolWire.constData(),samples.constData(),m_gesture.epoch(),start);
                bytes=raw?qint64(qstrlen(raw)):0;
                return object(raw);
            };
            for(bool compact:{false,true}){
                std::vector<double> times;
                for(int n=0;n<=15;++n){
                    m_gesture.nextEpoch();qint64 initialBytes=0;
                    auto initial=packet(compact,prefixWire,0,initialBytes);
                    if(!initial.contains("groups"))return false;
                    QElapsedTimer timer;timer.start();
                    qint64 bytes=0;
                    auto final=packet(compact,tailWire,size_t(count-16),bytes);
                    if(!expandPreview(final,initial))return false;
                    const double ms=timer.nsecsElapsed()/1e6;
                    if(n>0)times.push_back(ms);
                    if(compact){actual=final;compactBytes=bytes;}
                    else{expected=final;fullBytes=bytes;}
                }
                std::sort(times.begin(),times.end());
                const auto at=[&](double q){return times[std::min(times.size()-1,size_t(std::ceil(q*times.size())-1))];};
                const auto name=QString("preview_wire_%1/%2").arg(compact?"compact":"full",tool);
                report<<name<<'\t'<<0<<'\t'<<count<<'\t'<<times.size()<<'\t'<<at(.5)<<'\t'<<at(.95)<<'\t'<<times.back()<<'\n';
                report.flush();
                std::fprintf(stderr,"bench %s objects=0 samples=%d p50=%.4fms p95=%.4fms max=%.4fms\n",qPrintable(name),count,at(.5),at(.95),times.back());
            }
            if(expected!=actual)return smokeFailure("preview wire","reconstructed scene differs");
            std::fprintf(stderr,"preview wire %s samples=%d full=%lld bytes compact=%lld bytes\n",qPrintable(tool),count,(long long)fullBytes,(long long)compactBytes);
        }
    }
    // Compare both input encodings with identical sample records and
    // the same compact output. Include serialization in the JSON path.
    for(int count:{256,1024,4096}){
        QJsonArray samples;
        std::vector<CanvasPointerSample> typed;
        typed.reserve(count);
        for(int i=0;i<count;++i){
            auto s=sample({20+i*.625,120+(i%17)*.125},.25+(i%9)/16.,i*4);
            if(i%2==0)s["tilt"]=QJsonObject{{"inclination",.375},{"azimuth",-.75}};
            samples.append(s);typed.push_back(typedSample(s));
        }
        const auto tool=QByteArray("phenix.ink.pen");
        QJsonObject jsonResult,typedResult;
        measure("pointer_json_preview",0,count,15,[&](int){
            jsonResult=object(canvas_preview_delta(tool.constData(),json(samples).constData(),m_gesture.nextEpoch(),0));
        });
        measure("pointer_typed_preview",0,count,15,[&](int){
            typedResult=object(canvas_preview_samples(tool.constData(),typed.data(),typed.size(),m_gesture.nextEpoch(),0));
        });
        ok &= benchCheck(bool(jsonResult.contains("groups")&&jsonResult==typedResult),"jsonResult.contains(\"groups\")&&jsonResult==typedResult",__LINE__);
    }
    // Identical typed input on both paths: only output transport and
    // decoding differ. Verify the incremental result by rendering it.
    for(const auto &tool:QStringList{"phenix.ink.pen","phenix.ink.pencil","phenix.ink.highlighter"}){
        const auto toolWire=tool.toUtf8();
        for(int count:{256,1024}){
            std::vector<CanvasPointerSample> samples;
            for(int i=0;i<count;++i)samples.push_back(pointerSample({20+i*.625,120+(i%17)*.125},.25+(i%9)/16.,i*4));
            const size_t prefix=samples.size()-16;
            std::vector<PreparedGroup> reference;
            measure("preview_geometry_json/"+tool,0,count,11,[&](int){
                const auto initial=object(canvas_preview_samples(toolWire.constData(),samples.data(),prefix,m_gesture.nextEpoch(),0));
                auto next=object(canvas_preview_samples(toolWire.constData(),samples.data()+prefix,16,m_gesture.epoch(),prefix));
                const auto wire=next;
                if(!expandPreview(next,initial)){ok=false;return;}
                const auto old=initial.value("groups").toArray(),groups=next.value("groups").toArray(),patches=wire.value("groups").toArray();
                std::vector<PreparedGroup> prior;
                for(const auto &group:old)prior.push_back(prepareGroup(group.toObject(),nullptr,{},true));
                reference.clear();
                for(qsizetype i=0;i<groups.size();++i)reference.push_back(prepareGroup(groups.at(i).toObject(),size_t(i)<prior.size()?&prior[size_t(i)]:nullptr,patches.at(i).toObject(),true));
            });
            measure("preview_geometry_numeric/"+tool,0,count,11,[&](int){
                using Packet=std::unique_ptr<CanvasGeometryPacket,decltype(&canvas_geometry_free)>;
                m_gesture.nextEpoch();
                for(size_t start:{size_t(0),prefix}){
                    Packet packet(canvas_preview_geometry(toolWire.constData(),samples.data()+start,start?16:prefix,m_gesture.epoch(),start),canvas_geometry_free);
                    if(!packet){ok=false;return;}
                    const auto *meta=canvas_geometry_metadata(packet.get());
                    const auto next=QJsonDocument::fromJson(QByteArray::fromRawData(meta,qsizetype(std::strlen(meta)))).object();
                    if(!prepareTypedPreview(next,canvas_geometry_data(packet.get()),canvas_geometry_count(packet.get()),start!=0)){ok=false;return;}
                }
            });
            auto renderPrepared=[&](const std::vector<PreparedGroup> &groups){
                QImage result(640,480,QImage::Format_ARGB32_Premultiplied);result.fill(Qt::white);
                QPainter painter(&result);painter.setRenderHint(QPainter::Antialiasing);
                for(const auto &group:groups)drawPreparedGroup(&painter,group);
                painter.end();return result;
            };
            ok &= benchCheck(bool(!reference.empty()&&reference.size()==m_preparedPreview.size()&&renderPrepared(reference)==renderPrepared(m_preparedPreview)),"!reference.empty()&&reference.size()==m_preparedPreview.size()&&renderPrepared(reference)==renderPrepared(m_preparedPreview)",__LINE__);
            m_preparedPreview.clear();
        }
    }
    // Media LOD is a rendering-adapter capability, not an import-tool
    // feature. Exercise it with an ordinary image primitive's footprint.
    QImage media(2048,2048,QImage::Format_ARGB32_Premultiplied);
    for(int y=0;y<media.height();++y){
        auto *line=reinterpret_cast<QRgb *>(media.scanLine(y));
        for(int x=0;x<media.width();++x)line[x]=qRgb(x/8,y/8,(x+y)/16);
    }
    canvas_media::Cache mediaCache;
    const QRectF mediaRect(0,0,128,128);
    const auto loader=[&](){return media;};
    QImage mediaFull(192,192,QImage::Format_ARGB32_Premultiplied),mediaLod(mediaFull.size(),mediaFull.format());
    auto mediaFrame=[&](QImage &target,bool adaptive){
        target.fill(Qt::white);QPainter p(&target);
        p.setRenderHint(QPainter::SmoothPixmapTransform);
        p.translate(20,20);
        p.drawImage(mediaRect,mediaCache.get(1,mediaRect,p.deviceTransform(),loader,adaptive));
    };
    measure("media_minify_full",1,0,31,[&](int){mediaFrame(mediaFull,false);});
    measure("media_minify_lod",1,0,31,[&](int){mediaFrame(mediaLod,true);});
    int maxError=0;
    for(int y=0;y<mediaFull.height();++y)for(int x=0;x<mediaFull.width();++x){
        const auto a=mediaFull.pixelColor(x,y),b=mediaLod.pixelColor(x,y);
        maxError=std::max({maxError,std::abs(a.red()-b.red()),std::abs(a.green()-b.green()),std::abs(a.blue()-b.blue())});
    }
    // Unlike geometry-preserving optimizations, minification is a
    // filtered approximation. Enforce a color-error bound on a smooth
    // fixture and explicitly test the chosen level and memory ceiling.
    const auto selected=mediaCache.get(1,mediaRect,QTransform(),loader);
    ok &= benchCheck(bool(maxError<=3&&selected.size()==QSize(256,256)),"maxError<=3&&selected.size()==QSize(256,256)",__LINE__);
    ok &= benchCheck(bool(canvas_media::levelFor(media.size(),mediaRect,QTransform::fromScale(16.,1.))==0),"canvas_media::levelFor(media.size(),mediaRect,QTransform::fromScale(16.,1.))==0",__LINE__);
    QTransform rotated;rotated.rotate(35.);
    ok &= benchCheck(bool(canvas_media::levelFor(media.size(),mediaRect,rotated)==3),"canvas_media::levelFor(media.size(),mediaRect,rotated)==3",__LINE__);
    ok &= benchCheck(bool(mediaCache.retainedBytes()<=48ll*1024*1024),"mediaCache.retainedBytes()<=48ll*1024*1024",__LINE__);
    canvas_media::Cache tiny(128*1024);
    for(int n=0;n<4;++n)ok &= benchCheck(bool(!tiny.get(n,mediaRect,QTransform(),loader).isNull()),"!tiny.get(n,mediaRect,QTransform(),loader).isNull()",__LINE__);
    ok &= benchCheck(bool(tiny.retainedBytes()<=128*1024),"tiny.retainedBytes()<=128*1024",__LINE__);
    std::fprintf(stderr,"media LOD source=2048x2048 selected=%dx%d max_channel_error=%d retained_bytes=%lld\n",selected.width(),selected.height(),maxError,(long long)mediaCache.retainedBytes());
    // Exercise encoded-media LOD independently of the import tools.
    // Compare a cold reduced decode with full-size decode and verify
    // repeated frames do not fetch compressed asset bytes again.
    QByteArray encoded;
    QBuffer encoder(&encoded);encoder.open(QIODevice::WriteOnly);
    if(!media.save(&encoder,"JPEG",95))return false;
    encoder.close();
    canvas_media::Cache decoded;
    int loads=0;
    auto loadBytes=[&](){++loads;return encoded;};
    QImage coldFull,coldLod;
    measure("media_decode_full",1,0,15,[&](int){
        decoded.clear();coldFull=decoded.getEncoded(42,mediaRect,QTransform(),loadBytes,false);
    });
    measure("media_decode_lod",1,0,15,[&](int){
        decoded.clear();coldLod=decoded.getEncoded(42,mediaRect,QTransform(),loadBytes,true);
    });
    const int priorLoads=loads;
    measure("media_decode_lod_cached",1,0,31,[&](int){
        coldLod=decoded.getEncoded(42,mediaRect,QTransform(),loadBytes,true);
    });
    ok &= benchCheck(bool(loads==priorLoads&&coldFull.size()==QSize(2048,2048)&&coldLod.size()==QSize(256,256)),"loads==priorLoads&&coldFull.size()==QSize(2048,2048)&&coldLod.size()==QSize(256,256)",__LINE__);
    ok &= benchCheck(bool(decoded.retainedBytes()<=48ll*1024*1024),"decoded.retainedBytes()<=48ll*1024*1024",__LINE__);
    const auto scaled=coldFull.scaled(coldLod.size(),Qt::IgnoreAspectRatio,Qt::SmoothTransformation);
    int decodeError=0;
    for(int y=0;y<scaled.height();++y)for(int x=0;x<scaled.width();++x){
        const auto a=scaled.pixelColor(x,y),b=coldLod.pixelColor(x,y);
        decodeError=std::max({decodeError,std::abs(a.red()-b.red()),std::abs(a.green()-b.green()),std::abs(a.blue()-b.blue())});
    }
    ok &= benchCheck(bool(decodeError<=12),"decodeError<=12",__LINE__);
    std::fprintf(stderr,"encoded media LOD max_channel_error=%d retained_bytes=%lld\n",decodeError,(long long)decoded.retainedBytes());
    InputAdapter reference,optimized;
    if(!reference.configure(InputAdapter::defaults())||!optimized.configure(InputAdapter::defaults()))return false;
    // Repeat unchanged physical input states at pen sampling rates; compare
    // to the original full serialization/router path on identical frames.
    QJsonObject baseline,fast;
    measure("route_uncached_batch_1000",0,1000,21,[&](int){for(int i=0;i<1000;++i)baseline=reference.route("phenix.ink.pen",true,false);});
    measure("route_cached_batch_1000",0,1000,21,[&](int){for(int i=0;i<1000;++i)fast=optimized.route("phenix.ink.pen",true);});
    ok &= benchCheck(bool(baseline==fast),"baseline==fast",__LINE__);
    // A thin varying-alpha path crossing tiles. Full-tile reference and
    // tight-tile raster must be bit-identical, not merely look similar.
    QJsonArray ribbon;
    for(int i=0;i<1024;++i){
        const double x=20+i*1.8,y=280+35*std::sin(i*.025);
        ribbon.append(x);ribbon.append(y-2.5);ribbon.append(x);ribbon.append(y+2.5);
        ribbon.append(.1+.85*(.5+.5*std::sin(i*.019)));
    }
    QImage oldRibbon(1920,1080,QImage::Format_ARGB32_Premultiplied),newRibbon(oldRibbon.size(),oldRibbon.format());
    auto raster=[&](QImage &image,bool tight){image.fill(Qt::white);QPainter p(&image);canvas_ribbon::paint(p,ribbon,Qt::black,tight);};
    raster(oldRibbon,false);raster(newRibbon,true);
    ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
    measure("ribbon_full_tiles",0,1024,21,[&](int){raster(oldRibbon,false);});
    measure("ribbon_tight_tiles",0,1024,21,[&](int){raster(newRibbon,true);});
    ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
    newRibbon.save(artifactDir+"/benchmark-ribbon.png");
    // Identical painter clip in both paths; the optimized renderer also
    // knows that clip while constructing and evaluating its triangles.
    const QRegion damage=QRegion(QRect(350,220,64,160)).united(QRect(1400,220,32,160));
    auto rasterDamage=[&](QImage &image,bool localized){
        image.fill(Qt::white);QPainter p(&image);p.setClipRegion(damage);
        canvas_ribbon::paint(p,ribbon,Qt::black,true,localized?&damage:nullptr);
    };
    measure("ribbon_dirty_full",0,1024,21,[&](int){rasterDamage(oldRibbon,false);});
    measure("ribbon_dirty_culled",0,1024,21,[&](int){rasterDamage(newRibbon,true);});
    ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
    // Dirty repaint must work for a transformed, fractional-position ribbon.
    QImage dirtyReference(400,240,QImage::Format_ARGB32_Premultiplied),dirtyActual(dirtyReference.size(),dirtyReference.format());
    const QRegion patch(QRect(21,30,100,70));
    for(bool optimized:{false,true}){
        auto &target=optimized?dirtyActual:dirtyReference;
        target.fill(Qt::white);
        QPainter p(&target);p.setClipRegion(patch);p.translate(-14.25,-35.5);p.scale(.65,.65);
        canvas_ribbon::paint(p,ribbon,Qt::black,true,optimized?&patch:nullptr);
    }
    ok &= benchCheck(bool(dirtyReference==dirtyActual),"dirtyReference==dirtyActual",__LINE__);
    const auto preparedRibbon=canvas_ribbon::prepare(ribbon);
    auto retainedDamage=[&](QImage &image,bool chunks){
        image.fill(Qt::white);QPainter p(&image);p.setClipRegion(damage);
        canvas_ribbon::paint(p,preparedRibbon,Qt::black,true,&damage,chunks);
    };
    measure("ribbon_dirty_prepared_exhaustive",0,1024,21,[&](int){retainedDamage(oldRibbon,false);});
    measure("ribbon_dirty_prepared_chunks",0,1024,21,[&](int){retainedDamage(newRibbon,true);});
    ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
    // The bounding hierarchy must not skip reflected or rotated
    // geometry, including the fractional clip used above.
    for(bool chunks:{false,true}){
        auto &target=chunks?dirtyActual:dirtyReference;
        target.fill(Qt::white);QPainter p(&target);p.setClipRegion(patch);
        p.translate(200.25,120.5);p.rotate(23);p.scale(-.65,.65);
        canvas_ribbon::paint(p,preparedRibbon,Qt::black,true,&patch,chunks);
    }
    ok &= benchCheck(bool(dirtyReference==dirtyActual),"dirtyReference==dirtyActual",__LINE__);
    // A wide ribbon activates the independent tile scheduler. The
    // optimized and serial paths must produce exactly the same pixels.
    QJsonArray wide;
    for(int i=0;i<1024;++i){
        const double x=20+i*1.8,y=350+50*std::sin(i*.025);
        wide.append(x);wide.append(y-42);wide.append(x);wide.append(y+42);
        wide.append(.1+.8*(.5+.5*std::sin(i*.019)));
    }
    const auto wideGeometry=canvas_ribbon::prepare(wide);
    auto wideFrame=[&](QImage &target,bool parallel){
        target.fill(Qt::white);QPainter painter(&target);
        canvas_ribbon::paint(painter,wideGeometry,Qt::black,true,nullptr,true,parallel);
    };
    measure("ribbon_wide_serial",0,1024,21,[&](int){wideFrame(oldRibbon,false);});
    measure("ribbon_wide_parallel",0,1024,21,[&](int){wideFrame(newRibbon,true);});
    ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
    // Retained live ribbon tiles must be pixel-identical to a fresh
    // raster even when the tail folds back over the retained prefix.
    auto liveRibbon=[&](int n,int changed){
        std::vector<double> values;values.reserve(size_t(n)*5);
        for(int i=0;i<n;++i){
            const double x=i<changed?20+i*1.5:20+changed*1.5-(i-changed)*2.5;
            const double y=280+30*std::sin(i*.025);
            values.insert(values.end(),{x,y-12.,x,y+12.,.25+.6*(.5+.5*std::sin(i*.019))});
        }
        return values;
    };
    const auto oldValues=liveRibbon(1008,1008);
    const auto nextValues=liveRibbon(1024,1008);
    auto prepareLive=[](const std::vector<double> &values,const canvas_ribbon::Geometry *prior,size_t keep,bool retain){
        return canvas_ribbon::prepareSequence(values.size(),[&](size_t i){return values[i];},prior,keep,retain);
    };
    auto drawLive=[](QImage &image,const canvas_ribbon::Geometry &g,const QColor &color=Qt::black){
        image.fill(Qt::white);QPainter p(&image);canvas_ribbon::paint(p,g,color);
    };
    auto livePrior=prepareLive(oldValues,nullptr,0,true);
    drawLive(oldRibbon,livePrior);
    size_t reused=0;
    measure("live_ribbon_full_raster",0,1024,21,[&](int){
        const auto full=prepareLive(nextValues,nullptr,0,false);drawLive(oldRibbon,full);
    });
    measure("live_ribbon_retained_tiles",0,1024,21,[&](int){
        const auto updated=prepareLive(nextValues,&livePrior,1008,true);
        const auto before=updated.raster->hits;
        drawLive(newRibbon,updated);
        reused=updated.raster->hits-before;
    });
    ok &= benchCheck(bool(oldRibbon==newRibbon&&reused>0),"oldRibbon==newRibbon&&reused>0",__LINE__);
    // Replacement, truncation, and color changes cannot retain stale
    // coverage. The repeated color frame may reuse its own tiles.
    auto liveNext=prepareLive(nextValues,&livePrior,1008,true);
    drawLive(newRibbon,liveNext);
    for(const auto &values:{liveRibbon(1024,600),liveRibbon(900,600),liveRibbon(1100,600)}){
        auto updated=prepareLive(values,&liveNext,600,true);
        const auto full=prepareLive(values,nullptr,0,false);
        drawLive(oldRibbon,full);drawLive(newRibbon,updated);ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
        drawLive(oldRibbon,full,Qt::red);drawLive(newRibbon,updated,Qt::red);ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
        liveNext=std::move(updated);
    }
    ok &= benchCheck(bool(liveNext.raster->bytes()<=canvas_ribbon::RasterCache::budget),"liveNext.raster->bytes()<=canvas_ribbon::RasterCache::budget",__LINE__);
    // Compare conservative point spans with an exhaustive draw under
    // translation, reflection, rotation and pressure-independent opacity.
    QJsonArray pointWire;
    for(int i=0;i<32768;++i){pointWire.append(i*.25);pointWire.append(120.+20.*std::sin(i*.025));}
    auto pointPrimitive=preparePrimitive(QJsonObject{
        {"points",pointWire},{"stroke",QJsonObject{{"color",QJsonArray{30,50,80}},{"width",2.5},{"opacity",.5}}}});
    auto pointFrame=[&](QImage &image,bool cull){
        image.fill(Qt::white);QPainter p(&image);p.setRenderHint(QPainter::Antialiasing);
        p.translate(1000.25,150.5);p.rotate(13);p.scale(-1.2,.8);
        const auto before=m_cull;m_cull=cull;
        paintPrepared(&p,pointPrimitive);m_cull=before;
    };
    measure("point_batch_exhaustive",0,32768,21,[&](int){pointFrame(oldRibbon,false);});
    measure("point_batch_visible_span",0,32768,21,[&](int){pointFrame(newRibbon,true);});
    ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
    // Real plugin strokes distributed over a large notebook; a viewport
    // contains both visible and off-screen objects. Commit, preview and
    // paint are timed independently, with cold and retained raster.
    QImage image(1920,1080,QImage::Format_ARGB32_Premultiplied);
    auto frame=[&](){image.fill(QColor("#faf9f4"));QPainter painter(&image);paint(&painter);};
    setTool("phenix.ink.pen");
    int seeded=0;
    for(int count:{100,1000,4000}){
        for(;seeded<count;++seeded){
            const double x=20+(seeded%24)*75,y=20+(seeded/24)*22;
            QJsonArray samples;
            for(int i=0;i<16;++i)samples.append(sample({x+i*3.,y+3*std::sin(i*.5)},.3+.6*i/15.,i*4));
            if(!canvas_commit(m_tool.toUtf8().constData(),json(samples).constData()))return false;
        }
        reload();
        if(m_order.size()!=count)return false;
        m_cull=false;
        measure("cold_paint_unculled_1080p",count,0,21,[&](int){m_cache={};m_cachedCount=0;frame();});
        const QImage reference=image.copy();
        m_cull=true;m_prepare=false;
        measure("cold_paint_decode_1080p",count,0,21,[&](int){m_cache={};m_cachedCount=0;frame();});
        ok &= benchCheck(bool(reference==image),"reference==image",__LINE__);
        m_prepare=true;
        measure("cold_paint_1080p",count,0,21,[&](int){m_cache={};m_cachedCount=0;frame();});
        ok &= benchCheck(bool(reference==image),"reference==image",__LINE__);
        frame();
        measure("warm_paint_1080p",count,0,31,[&](int){frame();});
        // Fresh previews of a pressure-sensitive pen, measuring exact
        // end-to-end JSON/brush tessellation and then raster separately.
        for(int length:{32,256,1024}){
            measure("ink_preview",count,length,11,[&](int){
                begin(sample({30,120},.2,0));
                for(int i=1;i<length;++i)append(sample({30+i*.8,120+10*std::sin(i*.05)},.2+.7*i/length,i*4));
                preview();
            });
            if(!m_preview.contains("groups"))return false;
            measure("ink_preview_paint_1080p",count,length,21,[&](int){frame();});
            cancel();
        }
        // Full resynchronization exercises committed geometry transport,
        // preparation and ownership for identical retained documents.
        m_numericScene=false;
        measure("scene_reload_json_geometry",count,0,11,[&](int){reload(true);});
        frame();const QImage jsonFrame=image.copy();
        m_numericScene=true;
        measure("scene_reload_numeric_geometry",count,0,11,[&](int){reload(true);});
        frame();ok &= benchCheck(bool(jsonFrame==image),"jsonFrame==image",__LINE__);
        // Remaining legacy comparison rows require the JSON reference.
        m_numericScene=false;reload(true);
        m_compactScene=false;
        measure("scene_reload_full_metadata",count,0,31,[&](int){reload();});
        m_compactScene=true;
        measure("scene_reload_unchanged",count,0,31,[&](int){reload();});
        // Navigation through the actual plugin transaction, not only
        // the lightweight native viewport adapter.
        const auto startView=m_view;
        const QJsonArray panSamples{sample({30,40},1,0),sample({46,64},1,8)};
        const auto panWire=json(panSamples);
        measure("pan_tool_commit",count,2,31,[&](int){
            ok &= benchCheck(bool(canvas_commit("phenix.navigation.pan",panWire.constData())),"canvas_commit(\"phenix.navigation.pan\",panWire.constData())",__LINE__);
        });
        ok &= benchCheck(bool(canvas_view(json(startView).constData())),"canvas_view(json(startView).constData())",__LINE__);reload();
        // Append a real stroke and undo it outside the timed segment.
        // Keep document size stable between measured transactions.
        QJsonArray commitSamples;
        for(int i=0;i<64;++i)commitSamples.append(sample({60+i*.8,160+4*std::sin(i*.1)},.3+.6*i/63.,i*4));
        const auto wire=json(commitSamples);
        measure("commit_and_undo_64",count,64,31,[&](int){
            ok &= benchCheck(bool(canvas_commit(m_tool.toUtf8().constData(),wire.constData())),"canvas_commit(m_tool.toUtf8().constData(),wire.constData())",__LINE__);
            ok &= benchCheck(bool(canvas_undo()),"canvas_undo()",__LINE__);
        });
        reload();
        if(m_order.size()!=count)return false;
        // Paired append + undo + scene synchronization + paint. The
        // reference invalidates the whole raster at undo; the optimized
        // path restores only dirty tiles from the committed change.
        const auto repairs=m_committedRepairs;
        for(bool localized:{false,true}){
            m_repairCommitted=localized;frame();
            measure(localized?"local_edit_dirty_tiles":"local_edit_full_redraw",count,64,21,[&](int){
                ok &= benchCheck(bool(canvas_commit(m_tool.toUtf8().constData(),wire.constData())),"canvas_commit(m_tool.toUtf8().constData(),wire.constData())",__LINE__);
                reload();frame();
                ok &= benchCheck(bool(canvas_undo()),"canvas_undo()",__LINE__);reload();frame();
            });
            if(!localized)m_referenceEdit=image.copy();
            else ok &= benchCheck(bool(m_referenceEdit==image),"m_referenceEdit==image",__LINE__);
        }
        ok &= benchCheck(bool(m_committedRepairs>repairs),"m_committedRepairs>repairs",__LINE__);
        m_referenceEdit={};
    }
    // Final image is a concrete visual fixture, not a screenshot of a
    // simulated FPS counter. These timings exclude the GPU/compositor.
    frame();ok &= benchCheck(bool(image.save(artifactDir+"/benchmark-notebook.png")),"image.save(artifactDir+\"/benchmark-notebook.png\")",__LINE__);
    // A mixed page, using actual contributed tools rather than synthetic
    // render primitives. Include active brush types, geometry and guides.
    if(!open(QUrl::fromLocalFile(path+"-mixed")))return false;
    const QStringList mix={"phenix.ink.pen","phenix.ink.pencil","phenix.ink.fineline","phenix.ink.highlighter","phenix.geometry.line-tool","phenix.geometry.rectangle-tool","phenix.geometry.ellipse-tool","phenix.geometry.oval-tool","phenix.geometry.construct.line"};
    int mixed=0;
    for(int count:{120,600}){
        for(;mixed<count;++mixed){
            const auto tool=mix.at(mixed%mix.size());
            const double x=30+(mixed%12)*150,y=30+(mixed/12)*105;
            QJsonArray samples;
            const int length=tool.startsWith("phenix.ink.")?32:2;
            for(int j=0;j<length;++j){
                const double t=double(j)/(length-1);
                samples.append(sample({x+80*t,y+55*t+std::sin(t*6)*3},.25+.65*t,j*4));
            }
            if(!canvas_commit(tool.toUtf8().constData(),json(samples).constData()))return false;
        }
        setTool("phenix.ink.pen");reload();
        // The workload count denotes tool invocations. A guide may
        // materialize several independent defining points, and a
        // painted quick shape may own an additional reference.
        qsizetype painted=0,definitions=0;
        for(const auto &id:m_order){
            const auto group=m_preparedGroups.constFind(key(id));
            if(group==m_preparedGroups.cend())return smokeFailure("mixed benchmark","missing prepared group");
            if(!group->primitives.empty()||group->contact)++painted;
            else ++definitions;
        }
        qsizetype expectedPainted=0;
        for(int i=0;i<count;++i)if(mix.at(i%mix.size())!="phenix.geometry.construct.line")++expectedPainted;
        std::fprintf(stderr,"mixed fixture invocations=%d stored=%lld painted=%lld definitions=%lld\n",count,
            static_cast<long long>(m_order.size()),static_cast<long long>(painted),static_cast<long long>(definitions));
        if(!benchCheck(painted==expectedPainted&&definitions>=count-expectedPainted,
            "mixed fixture preserves painted and guide workload",__LINE__))return false;
        m_cull=false;
        measure("mixed_cold_unculled_1080p",count,0,21,[&](int){m_cache={};m_cachedCount=0;frame();});
        const QImage full=image.copy();
        m_cull=true;m_prepare=false;
        measure("mixed_cold_decode_1080p",count,0,21,[&](int){m_cache={};m_cachedCount=0;frame();});
        ok &= benchCheck(bool(full==image),"full==image",__LINE__);
        m_prepare=true;
        measure("mixed_cold_culled_1080p",count,0,21,[&](int){m_cache={};m_cachedCount=0;frame();});
        ok &= benchCheck(bool(full==image),"full==image",__LINE__);
        measure("mixed_cached_1080p",count,0,31,[&](int){frame();});
        for(const auto &tool:QStringList{"phenix.ink.pen","phenix.ink.pencil","phenix.ink.highlighter","phenix.geometry.rectangle-tool","phenix.selection.select","phenix.ink.eraser"}){
            setTool(tool);
            measure("mixed_preview/"+tool,count,64,21,[&](int){
                begin(sample({35,35},.2,0));
                for(int j=1;j<64;++j)append(sample({35+j*1.5,35+j*.9},.2+.7*j/63.,j*4));
                preview();
                ok &= benchCheck(bool(m_preview.contains("groups")),"m_preview.contains(\"groups\")",__LINE__);
            });
            const bool editing=!m_preview.value("hidden_objects").toArray().isEmpty()||!m_preview.value("object_transforms").toObject().isEmpty();
            if(editing){
                m_damagePreview=false;
                measure("mixed_edit_full_paint/"+tool,count,64,21,[&](int){frame();});
                const auto fullEdit=image.copy();
                m_damagePreview=true;
                const auto reuses=m_damageReuses;
                measure("mixed_preview_paint/"+tool,count,64,21,[&](int){frame();});
                if(m_damageReuses>reuses)ok &= benchCheck(bool(fullEdit==image),"fullEdit==image",__LINE__);
            }else measure("mixed_preview_paint/"+tool,count,64,21,[&](int){frame();});
            cancel();
        }
        setTool("phenix.ink.pen");
        const auto base=m_view;
        auto panFrame=[&](int i){
            ok &= benchCheck(bool(navigate(base,{0,0},{double(i*16),-double(i*24)},1.)),"navigate(base,{0,0},{double(i*16),-double(i*24)},1.)",__LINE__);
            frame();
        };
        m_reuseViews=false;m_viewCache.clear();
        m_reusePan=false;
        measure("mixed_pan_full_redraw_1080p",count,0,31,panFrame);
        const auto referencePan=image.copy();
        // Validate the entire sequence, not only its final frame.
        std::vector<QImage> panReferences;
        for(int i=0;i<31;++i){panFrame(i);panReferences.push_back(image.copy());}
        m_reusePan=true;
        ok &= benchCheck(bool(navigate(base,{0,0},{0,0},1.)),"navigate(base,{0,0},{0,0},1.)",__LINE__);frame();
        const auto panReuses=m_panReuses;
        measure("mixed_pan_and_paint_1080p",count,0,31,panFrame);
        ok &= benchCheck(bool(m_panReuses>panReuses),"m_panReuses>panReuses",__LINE__);
        ok &= benchCheck(bool(referencePan==image),"referencePan==image",__LINE__);
        for(int i=0;i<31;++i){
            panFrame(i);
            if(image!=panReferences[size_t(i)]){
                std::fprintf(stderr,"pan pixel mismatch objects=%d frame=%d\n",count,i);
                image.save(artifactDir+"/pan-actual.png");
                panReferences[size_t(i)].save(artifactDir+"/pan-reference.png");
                ok=false;break;
            }
        }
        ok &= benchCheck(bool(navigate(base,{0,0},{0,0},1.)),"navigate(base,{0,0},{0,0},1.)",__LINE__);
        // Alternating exact zoom views: use identical anchor/scale and
        // compare the retained view with a fresh raster at every scale.
        auto zoomFrame=[&](int i){
            ok &= benchCheck(bool(navigate(base,{640,360},{640,360},i%2==0?1.25:0.8)),"navigate(base,{640,360},{640,360},i%2==0?1.25:0.8)",__LINE__);
            frame();
        };
        m_reuseViews=false;m_viewCache.clear();
        measure("mixed_zoom_revisit_full",count,0,21,zoomFrame);
        const auto zoomReference=image.copy();
        m_reuseViews=true;
        const auto reuse=m_viewReuses;
        measure("mixed_zoom_revisit_cached",count,0,21,zoomFrame);
        ok &= benchCheck(bool(m_viewReuses>reuse&&zoomReference==image),"m_viewReuses>reuse&&zoomReference==image",__LINE__);
        ok &= benchCheck(bool(navigate(base,{0,0},{0,0},1.)),"navigate(base,{0,0},{0,0},1.)",__LINE__);frame();
        // Return to nearby, but not identical, views after leaving the
        // viewport entirely. Exact-view caching cannot explain reuse.
        m_reuseViews=false;m_viewCache.clear();
        auto revisit=[&](int i){
            const int phase=(i+4)%4;
            const QPointF offsets[]={{0,0},{-2050,0},{24,0},{-2082,0}};
            ok &= benchCheck(bool(navigate(base,{0,0},offsets[phase],1.)),"navigate(base,{0,0},offsets[phase],1.)",__LINE__);frame();
        };
        std::vector<QImage> expected;
        m_reuseTiles=false;
        for(int i=0;i<4;++i){revisit(i);expected.push_back(image.copy());}
        measure("mixed_region_revisit_full",count,0,21,revisit);
        m_worldTiles.clear();m_tileAnchorValid=false;m_reuseTiles=true;
        const auto tileReuses=m_worldTileReuses;
        measure("mixed_region_revisit_tiles",count,0,21,revisit);
        for(int i=0;i<4;++i){revisit(i);ok &= benchCheck(bool(expected[size_t(i)]==image),"expected[size_t(i)]==image",__LINE__);}
        ok &= benchCheck(bool(m_worldTileReuses>tileReuses),"m_worldTileReuses>tileReuses",__LINE__);
        ok &= benchCheck(bool(m_worldTiles.bytes()<=8u*1024u*1024u),"m_worldTiles.bytes()<=8u*1024u*1024u",__LINE__);
        // Cache a view, leave it, edit its offscreen contents and return.
        // Both old and new pixels must agree with a full redraw, while
        // the unaffected tiles are still retained.
        revisit(0);revisit(1);
        const auto invalidations=m_worldTileInvalidations;
        const auto beforeBytes=m_worldTiles.bytes();
        // Input is in viewport coordinates; map the old visible
        // interior into the current, deliberately distant viewport.
        const QJsonArray offscreenStroke{sample({300-2050.,300},.6,0),sample({330-2050.,307},.8,8)};
        const auto offscreenWire=json(offscreenStroke);
        ok &= benchCheck(bool(canvas_commit("phenix.ink.pen",offscreenWire.constData())),"canvas_commit(\"phenix.ink.pen\",offscreenWire.constData())",__LINE__);
        reload();
        ok &= benchCheck(bool(m_worldTileInvalidations>invalidations&&m_worldTiles.bytes()>0&&m_worldTiles.bytes()<beforeBytes),"m_worldTileInvalidations>invalidations&&m_worldTiles.bytes()>0&&m_worldTiles.bytes()<beforeBytes",__LINE__);
        revisit(2);const auto edited=image.copy();
        m_reuseTiles=false;m_cache={};m_cachedCount=0;frame();
        ok &= benchCheck(bool(edited==image),"edited==image",__LINE__);
        m_reuseTiles=true;revisit(1);
        const auto undoInvalidations=m_worldTileInvalidations;
        ok &= benchCheck(bool(canvas_undo()),"canvas_undo()",__LINE__);reload();revisit(2);
        ok &= benchCheck(bool(expected[2]==image),"expected[2]==image",__LINE__);
        ok &= benchCheck(bool(m_worldTileInvalidations>undoInvalidations),"m_worldTileInvalidations>undoInvalidations",__LINE__);
        m_reuseTiles=false;m_worldTiles.clear();m_tileAnchorValid=false;
        m_reuseViews=true;ok &= benchCheck(bool(navigate(base,{0,0},{0,0},1.)),"navigate(base,{0,0},{0,0},1.)",__LINE__);frame();
    }
    m_reuseTiles=true;
    frame();ok &= benchCheck(bool(image.save(artifactDir+"/benchmark-mixed.png")),"image.save(artifactDir+\"/benchmark-mixed.png\")",__LINE__);
    return ok;
}
bool CanvasItem::renderChecks(const QString &artifactDir) {
    const QColor paper("#faf9f4");
    QImage ink(160, 120, QImage::Format_ARGB32_Premultiplied);
    ink.fill(paper);
    {
        QPainter p(&ink);
        paint(&p);
    }
    int changedPixels = 0;
    for (int y=0; y<ink.height(); ++y)
        for (int x=0; x<ink.width(); ++x)
            if (ink.pixelColor(x,y) != paper) ++changedPixels;
    QImage repeat(ink.size(),ink.format());
    repeat.fill(paper);
    {
        QPainter p(&repeat);
        paint(&p);
    }
    m_numericScene=false;reload(true);
    m_prepare=false;m_cache={};m_cachedCount=0;
    QImage decoded(ink.size(),ink.format());decoded.fill(paper);
    {QPainter p(&decoded);paint(&p);}
    m_numericScene=true;reload(true);
    m_prepare=true;m_cache={};m_cachedCount=0;
    repeat.fill(paper);{QPainter p(&repeat);paint(&p);}
    if (repeat!=ink || decoded!=ink || m_cachedCount!=m_order.size()) {
        qWarning("Committed raster cache differs on repeat paint");
        return false;
    }
    if (changedPixels < 10 || ink.pixelColor(159,119) != paper) {
        qWarning("Committed ink is missing or outside expected bounds");
        return false;
    }
    // Exercise the native coverage compositor independently of the
    // document transport, including different colors and opacities.
    {
        auto marker=[](const QColor &c,double x1,double y1,double x2,double y2){
            QJsonObject d{{"stroke",QJsonObject{{"color",QJsonArray{c.red(),c.green(),c.blue()}},{"width",16.},{"opacity",c.alphaF()}}},
                {"commands",QJsonArray{QJsonArray{"M",x1,y1},QJsonArray{"L",x2,y2}}}};
            return preparePrimitive(d);
        };
        auto yellow=QColor(244,207,45,82);
        auto horizontal=marker(yellow,20,50,130,50);
        auto vertical=marker(yellow,70,20,70,90);
        QImage coverage(160,120,QImage::Format_ARGB32_Premultiplied);coverage.fill(paper);
        {
            QPainter p(&coverage);p.setRenderHint(QPainter::Antialiasing);
            std::vector<CoverageColor> colors;
            if(!collectCoverage(horizontal,QTransform(),colors)||!collectCoverage(vertical,QTransform(),colors))return false;
            paintCoverage(&p,colors);
        }
        if(coverage.pixelColor(40,50)==paper||coverage.pixelColor(40,50)!=coverage.pixelColor(70,50))return false;
        auto blue=marker(QColor(65,155,230,82),70,20,70,90);
        coverage.fill(paper);
        {
            QPainter p(&coverage);p.setRenderHint(QPainter::Antialiasing);
            std::vector<CoverageColor> colors;
            if(!collectCoverage(horizontal,QTransform(),colors)||!collectCoverage(blue,QTransform(),colors)||!collectCoverage(horizontal,QTransform(),colors))return false;
            if(colors.size()!=2)return false;
            paintCoverage(&p,colors);
        }
        if(coverage.pixelColor(40,50)==coverage.pixelColor(70,50)||coverage.pixelColor(70,35)==coverage.pixelColor(70,50))return false;
        if(!artifactDir.isEmpty()&&(!QDir().mkpath(artifactDir)||!coverage.save(artifactDir+"/highlighter-coverage.png")))return false;
        // Keep overlapping strokes (including different opacities)
        // together, while distant content never enters their union.
        const auto strong=marker(QColor(244,207,45,150),70,20,70,90);
        auto fixture=[&](bool remote){
            QImage image(160,120,QImage::Format_ARGB32_Premultiplied);image.fill(paper);
            QPainter p(&image);p.setRenderHint(QPainter::Antialiasing);
            std::vector<CoverageColor> colors;
            collectCoverage(horizontal,QTransform(),colors);
            if(remote)for(int j=0;j<320;++j)
                collectCoverage(horizontal,QTransform::fromTranslate(4096.+j*200.,4096.+(j%7)*300.),colors);
            collectCoverage(strong,QTransform(),colors);
            collectCoverage(vertical,QTransform(),colors);
            const auto groups=coverageComponents(colors.front().shapes,p.deviceTransform());
            if(groups.size()!=(remote?321u:1u))return QImage{};
            paintCoverage(&p,colors);p.end();return image;
        };
        // The cache identity is insensitive to translation and to
        // scale changes preserving the exact partition. Different
        // membership or committed content must never reuse a plan.
        std::vector<CoverageColor> cacheColors;
        collectCoverage(horizontal,QTransform(),cacheColors,"committed-1");
        collectCoverage(vertical,QTransform(),cacheColors,"committed-2");
        const auto partitions=coveragePartitions(cacheColors,QTransform());
        const auto scaled=coveragePartitions(cacheColors,QTransform::fromScale(2.,2.));
        if(partitions.size()!=1||partitions[0].size()!=1||scaled!=partitions)return false;
        const auto planKey=coverageComponentKey(cacheColors[0],partitions[0][0]);
        CoveragePlanCache cache;
        const auto plan=std::make_shared<const CoverageFills>(prepareCoverage(cacheColors,partitions));
        cache.put(planKey,plan);
        // An unrelated dynamic component cannot invalidate this plan.
        collectCoverage(horizontal,QTransform::fromTranslate(4096.,4096.),cacheColors);
        const auto expanded=coveragePartitions(cacheColors,QTransform());
        if(expanded[0].size()!=2||coverageComponentKey(cacheColors[0],expanded[0][0])!=planKey||
            !coverageComponentKey(cacheColors[0],expanded[0][1]).isEmpty()||cache.get(planKey)!=plan)return false;
        cacheColors[0].shapes[0].identity="committed-3";
        if(cache.get(coverageComponentKey(cacheColors[0],expanded[0][0])))return false;
        if(coverageComponentKey(cacheColors[0],{1,0})==coverageComponentKey(cacheColors[0],{0,1}))return false;
        // A remote first occurrence of a color must not change its
        // stacking relative to other visible colors. Filter only after
        // globally ordered components have been constructed.
        std::vector<CoverageColor> ordered;
        collectCoverage(horizontal,QTransform::fromTranslate(4096.,4096.),ordered);
        collectCoverage(blue,QTransform(),ordered);
        collectCoverage(horizontal,QTransform(),ordered);
        if(ordered.size()!=2)return false;
        const auto orderedPartitions=coveragePartitions(ordered,QTransform());
        const QTransform identity;
        const auto full=prepareCoverage(ordered,orderedPartitions);
        const auto culled=prepareCoverage(ordered,orderedPartitions,&identity,QRectF(0,0,180,120));
        auto coverageImage=[&](const CoverageFills &fills){
            QImage result(180,120,QImage::Format_ARGB32_Premultiplied);result.fill(Qt::white);
            QPainter painter(&result);painter.setRenderHint(QPainter::Antialiasing);paintCoverageFills(&painter,fills);painter.end();return result;
        };
        if(culled.size()>=full.size()||coverageImage(culled)!=coverageImage(full))return false;
        std::vector<CoverageColor> incorrectlyReordered;
        collectCoverage(blue,QTransform(),incorrectlyReordered);
        collectCoverage(horizontal,QTransform(),incorrectlyReordered);
        if(coverageImage(prepareCoverage(incorrectlyReordered,identity))==coverageImage(full))return false;
        // Compare against the old sequential union on a dense
        // overlapping rectilinear fixture with holes and two alphas.
        CoverageColor dense{yellow.rgb(),{}};
        for(int j=0;j<192;++j){
            QPainterPath path;
            path.addRect(QRectF(8+(j%24)*5,8+(j/24)*9,12,12));
            if(j%7==0)path.addRect(QRectF(11+(j%24)*5,11+(j/24)*9,3,3));
            dense.shapes.push_back({j%5==0?150:82,path,{}});
        }
        std::vector<size_t> indices;
        for(size_t j=0;j<dense.shapes.size();++j)indices.push_back(j);
        QElapsedTimer unionClock;unionClock.start();
        QMap<int,QPainterPath> sequential;
        for(const auto &shape:dense.shapes)addCoveragePath(sequential[shape.alpha],shape.path);
        QPainterPath stronger;
        CoverageFills reference;
        for(auto it=sequential.constEnd();it!=sequential.constBegin();){
            --it;
            QColor color=QColor::fromRgb(dense.rgb);color.setAlpha(it.key());
            reference.emplace_back(color,stronger.isEmpty()?it.value():it.value().subtracted(stronger));
            addCoveragePath(stronger,it.value());
        }
        const double sequentialMs=unionClock.nsecsElapsed()/1e6;
        unionClock.restart();
        const auto balanced=prepareCoverageComponent(dense,indices);
        const double balancedMs=unionClock.nsecsElapsed()/1e6;
        const auto referenceImage=coverageImage(reference),balancedImage=coverageImage(balanced);
        size_t different=0;int maximum=0;
        for(int y=0;y<referenceImage.height();++y)for(int x=0;x<referenceImage.width();++x){
            const auto a=referenceImage.pixelColor(x,y),b=balancedImage.pixelColor(x,y);
            const int error=std::max({std::abs(a.red()-b.red()),std::abs(a.green()-b.green()),std::abs(a.blue()-b.blue()),std::abs(a.alpha()-b.alpha())});
            if(error){++different;maximum=std::max(maximum,error);}
        }
        std::fprintf(stderr,"dense coverage union sequential_ms=%.4f balanced_ms=%.4f differing_pixels=%zu max_channel_error=%d\n",
            sequentialMs,balancedMs,different,maximum);
        if(!artifactDir.isEmpty()){
            if(!referenceImage.save(artifactDir+"/coverage-union-sequential.png")||
               !balancedImage.save(artifactDir+"/coverage-union-balanced.png"))return false;
        }
        if(different)return false;
        // Retain intermediate immutable results across a local edit.
        // Compare cached execution with the identical uncached tree,
        // not a different union order. Remove two neighboring shapes
        // from the tail, then insert an uncached live shape.
        for(size_t i=0;i<dense.shapes.size();++i)dense.shapes[i].identity="dense-"+QString::number(qulonglong(i));
        CoverageUnionCache subtrees;
        const auto cold=prepareCoverageComponent(dense,indices,&subtrees);
        if(coverageImage(cold)!=balancedImage||!subtrees.builds)return false;
        indices.pop_back();indices.pop_back();
        const auto buildsBefore=subtrees.builds,hitsBefore=subtrees.hits;
        const auto edited=prepareCoverageComponent(dense,indices,&subtrees);
        if(coverageImage(edited)!=coverageImage(prepareCoverageComponent(dense,indices))||
           subtrees.hits==hitsBefore||subtrees.builds-buildsBefore>=indices.size()/2)return false;
        dense.shapes.back().identity.clear();
        indices.push_back(dense.shapes.size()-1);
        const auto live=prepareCoverageComponent(dense,indices,&subtrees);
        if(coverageImage(live)!=coverageImage(prepareCoverageComponent(dense,indices)))return false;
        std::fprintf(stderr,"coverage subtree reuse after edit: hits=%zu builds=%zu exact parity PASS\n",
            subtrees.hits-hitsBefore,subtrees.builds-buildsBefore);
        // Directly verify disjoint odd-even holes are retained, even
        // if both members arrived from a plugin as ordinary paths.
        QPainterPath holed;holed.addRect(QRectF(10,10,30,30));holed.addRect(QRectF(20,20,10,10));
        QPainterPath remoteHole=QTransform::fromTranslate(60,0).map(holed);
        addCoveragePath(holed,remoteHole);
        if(holed.contains(QPointF(25,25))||holed.contains(QPointF(85,25))||
           !holed.contains(QPointF(15,15))||!holed.contains(QPointF(75,15)))return false;
        const auto local=fixture(false),remote=fixture(true);
        if(local.isNull()||remote!=local||local.pixelColor(70,50)!=local.pixelColor(70,35)||
           local.pixelColor(70,50)==local.pixelColor(40,50))return false;
    }
    // Render a synthetic wire scene independently of plugin state. The
    // transform and fill-rule tests protect the Android/Qt adapter contract.
    const auto fixture = QJsonDocument::fromJson(R"json({
      "transform":[1,0,0,1,10,10],
      "paths":[
        {"fill":[30,100,180],"commands":[["M",10,10],["L",70,10],["L",70,55],["L",10,55],["Z"],["M",25,20],["L",55,20],["L",55,45],["L",25,45],["Z"]]},
        {"fill":null,"stroke":{"color":[180,30,70],"width":8,"opacity":0.5},"commands":[["M",90,20],["L",150,20],["C",165,20,165,50,180,50]]},
        {"fill":null,"stroke":{"color":[10,100,60],"width":8,"opacity":1},"points":[105,55,125,55]},
        {"color":[30,30,30],"ribbon":[10,80,10,100,0.2,60,80,60,100,0.6,110,80,110,100,1]},
        {"color":[20,120,160],"ribbon":[10,125,10,140,0.5,60,120,60,145,0.5,110,125,110,140,0.5]},
        {"label":"Guide","position":[165,95],"size":14,"color":[20,20,20]}
      ]
    })json").object();
    QImage image(220,175,QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::white);
    {
        QPainter p(&image);
        p.setRenderHint(QPainter::Antialiasing);
        drawGroup(&p,fixture);
    }
    auto check = [&](bool ok, const char *reason) {
        if (!ok) qWarning("Render contract: %s", reason);
        return ok;
    };
    bool ok = true;
    // A short reversal used to cancel the winding contour at the end
    // of handwritten strokes. Both opaque and translucent folds must
    // cover the retraced centerline, without double compositing.
    QImage folds(220,100,QImage::Format_ARGB32_Premultiplied);folds.fill(Qt::white);
    for(int i=0;i<2;++i){
        const double y=10.+i*45.,a=i==0?1.:.5;
        auto folded=preparePrimitive(QJsonObject{{"color",QJsonArray{0,0,0}},
            {"ribbon",QJsonArray{10,y,10,y+20,a,100,y,100,y+20,a,30,y,30,y+20,a}}});
        ok &= check(folded.ribbon.uniformAlpha()&&!folded.ribbon.contourSafe(),"fold detection");
        QPainter p(&folds);paintPrepared(&p,folded);
        p.end();
        const auto expected=i==0?0:127;
        ok &= check(std::abs(folds.pixelColor(70,int(y)+10).red()-expected)<=1,"retraced ink retains coverage once");
    }
    if(!artifactDir.isEmpty()){QDir().mkpath(artifactDir);ok &= folds.save(artifactDir+"/ribbon-folds.png");}
    ok &= check(image.pixelColor(50,40) == QColor(30,100,180),"nonzero fill or object transform");
    ok &= check(image.pixelColor(5,5) == QColor(Qt::white),"unexpected outside drawing");
    const auto half = image.pixelColor(130,30);
    ok &= check(half.red()>200 && half.green()>120 && half.green()<170 && half.blue()>140 && half.blue()<190,"stroke opacity");
    ok &= check(image.pixelColor(115,65) == QColor(10,100,60),"compact point batch");
    const int low=image.pixelColor(30,100).red(), mid=image.pixelColor(70,100).red(), high=image.pixelColor(110,100).red();
    ok &= check(low>mid && mid>high && high<90,"ribbon opacity progression");
    const auto uniform=image.pixelColor(60,143);
    ok &= check(uniform.red()>125 && uniform.red()<150 && uniform.blue()>195 && uniform.blue()<220,"uniform ribbon alpha");
    // A folded ribbon must not darken at shared or repeated triangles.
    // The slope crosses tile boundaries and has fractional outer edges.
    QImage seams(300,100,QImage::Format_ARGB32_Premultiplied);
    seams.fill(Qt::white);
    {
        QPainter p(&seams);
        const QJsonArray folded{10,20.5,10,40.5,0.5,
            145,20.5,145,40.5,0.5, 280,20.5,280,40.5,0.75,
            145,20.5,145,40.5,0.5, 10,20.5,10,40.5,0.5};
        canvas_ribbon::paint(p,folded,Qt::black);
    }
    for (int x=15;x<140;++x)
        ok &= check(std::abs(seams.pixelColor(x,30).red()-127)<=1,"triangle/tile seam or double blend");
    ok &= check(seams.pixelColor(75,20).red()>180 && seams.pixelColor(75,20).red()<205,"fractional edge coverage");
    ok &= check(seams.pixelColor(75,19)==QColor(Qt::white),"outside ribbon coverage");
    ok &= check(seams.pixelColor(260,30).red()<90,"variable opacity after tile boundary");
    // The physical-pixel path must respect device pixel ratio and world transform.
    QImage hidpi(200,100,QImage::Format_ARGB32_Premultiplied);
    hidpi.setDevicePixelRatio(2);
    hidpi.fill(Qt::white);
    {
        QPainter p(&hidpi);
        p.translate(5,5);
        canvas_ribbon::paint(p,QJsonArray{10,10,10,20,0.5,40,10,40,20,0.8},Qt::black);
    }
    ok &= check(hidpi.pixelColor(60,40).red()<110,"HiDPI transform");
    ok &= check(hidpi.pixelColor(10,10)==QColor(Qt::white),"HiDPI outside");
    // Exact pixel equivalence of incremental preparation, including
    // replacement tails, truncation, style changes and opacity transitions.
    auto preparedImage=[&](const PreparedGroup &group){
        QImage result(320,180,QImage::Format_ARGB32_Premultiplied);result.fill(Qt::white);
        QPainter p(&result);p.setRenderHint(QPainter::Antialiasing);
        drawPreparedGroup(&p,group);p.end();return result;
    };
    auto sequences=[](int count,bool variable){
        QJsonArray commands,points,ribbon;
        commands.append(QJsonArray{"M",10,20});
        for(int i=0;i<count;++i){
            const double x=10.+i*1.5,y=60.+std::sin(i*.12)*8.;
            if(i%3==0)commands.append(QJsonArray{"C",x-1,y-1,x-.5,y+.5,x,y});
            else commands.append(QJsonArray{"L",x,y});
            points.append(x);points.append(y+35.);
            ribbon.append(x);ribbon.append(y+65.);ribbon.append(x);ribbon.append(y+75.);
            ribbon.append(variable?0.2+0.6*(i%7)/6.:0.5);
        }
        return QJsonObject{{"transform",QJsonArray{1,0,0,1,0,0}},{"paths",QJsonArray{
            QJsonObject{{"commands",commands},{"stroke",QJsonObject{{"color",QJsonArray{60,30,90}},{"width",2},{"opacity",.7}}}},
            QJsonObject{{"points",points},{"stroke",QJsonObject{{"color",QJsonArray{10,80,70}},{"width",2},{"opacity",.6}}}},
            QJsonObject{{"ribbon",ribbon},{"color",QJsonArray{30,30,30}}}
        }}};
    };
    auto previous=sequences(128,false);
    auto prepared=prepareGroup(previous,nullptr,{},true);
    for(const int count:{160,96,192,192}){
        auto next=sequences(count,true);
        auto wire=next;
        const auto oldPaths=previous.value("paths").toArray();
        auto paths=wire.value("paths").toArray();
        for(qsizetype i=0;i<paths.size();++i){
            auto path=paths.at(i).toObject();
            const QString field=i==0?"commands":i==1?"points":"ribbon";
            const auto old=oldPaths.at(i).toObject().value(field).toArray(),now=path.value(field).toArray();
            const qsizetype stride=i==0?1:i==1?2:5;
            qsizetype keep=0;
            while(keep+stride<=std::min(old.size(),now.size())){
                bool same=true;for(qsizetype j=0;j<stride;++j)same&=old.at(keep+j)==now.at(keep+j);
                if(!same)break;keep+=stride;
            }
            QJsonArray tail;for(auto j=keep;j<now.size();++j)tail.append(now.at(j));
            path.remove(field);
            path.insert("sequence_patch",QJsonObject{{"field",field},{"base_len",qint64(old.size())},{"keep",qint64(keep)},{"tail",tail}});
            paths.replace(i,path);
        }
        wire.insert("paths",paths);
        auto retained=prepareGroup(next,&prepared,wire,true);
        if(next==previous){
            const auto oldView=canvas_render_geometry_view(prepared.primitives[0].geometry.get());
            const auto newView=canvas_render_geometry_view(retained.primitives[0].geometry.get());
            ok &= check(oldView.values==newView.values&&retained.primitives[0].pathReady,
                "unchanged path shares Rust geometry and native path");
            size_t oldCount=0,newCount=0;
            const auto *oldSections=prepared.primitives[2].ribbon.sections(oldCount);
            const auto *newSections=retained.primitives[2].ribbon.sections(newCount);
            ok &= check(oldCount==newCount&&oldSections==newSections,"unchanged ribbon shares Rust sections");
        }
        ok &= check(preparedImage(retained)==preparedImage(prepareGroup(next)),"incremental prepared geometry pixel equivalence");
        prepared=std::move(retained);previous=next;
    }
    // Recolor an unchanged uniform ribbon without rebuilding its
    // contour or changing its winding/overlap semantics.
    auto uniformGroup=prepareGroup(sequences(128,false),nullptr,{},true);
    preparedImage(uniformGroup);
    const auto &uniformGeometry=uniformGroup.primitives[2].ribbon;
    auto uniformReuse=canvas_ribbon::prepareTail(nullptr,0,&uniformGeometry,uniformGeometry.count(),true);
    ok &= check(uniformGeometry.nativeContour&&uniformReuse.nativeContour==uniformGeometry.nativeContour,
        "unchanged uniform ribbon retains native contour");
    uniformGroup.primitives[2].ribbon=std::move(uniformReuse);
    uniformGroup.primitives[2].ribbonColor=Qt::red;
    auto uniformReference=prepareGroup(sequences(128,false));
    uniformReference.primitives[2].ribbonColor=Qt::red;
    ok &= check(preparedImage(uniformGroup)==preparedImage(uniformReference),"recolored retained contour pixel equivalence");
    // Exercise cache invalidation, append-only reuse and undo using
    // actual plugin gestures, not just synthetic wire primitives.
    begin(sample({90,30},0.7,3));
    append(sample({120,35},0.7,4));
    finish();
    QImage appended(ink.size(),ink.format()); appended.fill(paper);
    { QPainter p(&appended); paint(&p); }
    ok &= check(m_cachedCount==2 && appended!=ink,"append cache update");
    // Small viewport means the 128px tile may cover most of the frame;
    // the reference remains exact even when the full fallback is chosen.
    undo();
    QImage undone(ink.size(),ink.format()); undone.fill(paper);
    { QPainter p(&undone); paint(&p); }
    ok &= check(m_cachedCount==1 && undone==ink,"undo invalidates cache");
    const auto originalView=m_view;
    m_reuseViews=false;m_viewCache.clear();m_reuseTiles=false;m_worldTiles.clear();m_tileAnchorValid=false;
    const auto panCount=m_panReuses;
    for(const QPointF delta:QList<QPointF>{{23,-11},{-17,19},{-8,-5},{0,0}}){
        ok &= navigate(originalView,{0,0},delta,1.);
        QImage shifted(ink.size(),ink.format());shifted.fill(paper);
        {QPainter p(&shifted);paint(&p);}
        m_reusePan=false;m_cache={};m_cachedCount=0;
        QImage full(ink.size(),ink.format());full.fill(paper);
        {QPainter p(&full);paint(&p);}
        m_reusePan=true;
        ok &= check(shifted==full,"integer pan strip repaint equals full redraw");
    }
    ok &= check(m_panReuses>panCount,"integer pan reused raster");
    const auto fractionalCount=m_panReuses;
    ok &= navigate(originalView,{0,0},{0.25,0.5},1.);
    repeat.fill(paper);{QPainter p(&repeat);paint(&p);}
    ok &= check(m_panReuses==fractionalCount,"fractional pan redraws");
    ok &= navigate(originalView,{0,0},{0,0},1.);
    m_reuseViews=true;m_viewCache.clear();m_reuseTiles=true;
    auto renderView=[&](double factor){
        ok &= navigate(originalView,{80,60},{80,60},factor);
        QImage result(ink.size(),ink.format());result.fill(paper);
        {QPainter p(&result);paint(&p);}return result;
    };
    const auto zoomA=renderView(1.25),zoomB=renderView(.8);
    const auto savedViews=m_viewReuses;
    ok &= check(renderView(1.25)==zoomA&&renderView(.8)==zoomB&&m_viewReuses>savedViews,"exact zoom view reuse");
    ok &= navigate(originalView,{0,0},{0,0},1.);
    if (!artifactDir.isEmpty()) {
        ok &= QDir().mkpath(artifactDir);
        ok &= seams.save(artifactDir+"/ribbon-seams.png");
        ok &= hidpi.save(artifactDir+"/ribbon-hidpi.png");
        ok &= ink.save(artifactDir+"/committed-ink.png");
        ok &= image.save(artifactDir+"/render-primitives.png");
    }
    return ok;
}
