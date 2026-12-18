#include "canvas_item.h"
#include "textured_mesh_item.h"
#include "construction_icon_provider.h"
#include <QQuickStyle>
#include <QQmlError>
#include <QtQml/qqmlextensionplugin.h>
Q_IMPORT_QML_PLUGIN(Phenix_UiPlugin)
#include <QLibraryInfo>
#include <cstdio>
#include <QEventLoop>
#include <QTimer>
#include <QMouseEvent>
#include <qpa/qwindowsysteminterface.h>
#include <initializer_list>
#ifdef Q_OS_ANDROID
#include <QJniEnvironment>
namespace {
QPointer<CanvasItem> androidHoverCanvas;
void JNICALL nativeHoverButton(JNIEnv *,jclass,jfloat x,jfloat y){
    // Activity callbacks run on Android's UI thread, not Qt's GUI thread.
    if(auto *app=QCoreApplication::instance()){
        QMetaObject::invokeMethod(app,[x,y]{
            if(androidHoverCanvas)androidHoverCanvas->requestRadialFromNativeGlobal({x,y});
        },Qt::QueuedConnection);
    }
}
void installAndroidHoverBridge(CanvasItem *canvas){
    constexpr auto activity="dev/phenix/canvas/qtpreview/CanvasActivity";
    androidHoverCanvas=canvas;
    QJniEnvironment env;
    if(env.registerNativeMethods(activity,{{"nativeHoverButton","(FF)V",reinterpret_cast<void*>(&nativeHoverButton)}})){
        QJniObject::callStaticMethod<void>(activity,"setHoverBridgeReady","(Z)V",jboolean(true));
    }else{
        qWarning("Android native stylus hover bridge registration failed");
    }
}
}
#endif

#include "contact_accumulation.h"
#ifndef Q_OS_ANDROID
#include <rhi/qrhi_platform.h>
#include <QOffscreenSurface>

// Exercise the same native fragment shader in two persistent render
// passes and compare against one uninterrupted pass. Readback is only
// for verification, never part of the production accumulation target.
static bool accumulationProbe(){
    QRhiGles2InitParams params;
    std::unique_ptr<QOffscreenSurface> surface(QRhiGles2InitParams::newFallbackSurface());
    params.fallbackSurface=surface.get();
    std::unique_ptr<QRhi> rhi(QRhi::create(QRhi::OpenGLES2,&params));
    if(!rhi)return false;
    const QSize size(128,128);
    ContactAccumulationTarget incremental,reference;
    if(!incremental.create(rhi.get(),size,1024*1024)||!reference.create(rhi.get(),size,1024*1024))return false;
    QMatrix4x4 matrix;
    matrix.ortho(0.f,float(size.width()),float(size.height()),0.f,-1.f,1.f);
    matrix=rhi->clipSpaceCorrMatrix()*matrix;
    const double first[]={15,64,105,64,10,8,1,0,0.8,0.2,0.7,0.2,0.25,0.4,0,0,0.9,0.1,0.2,1};
    const double second[]={64,15,64,105,10,8,1,0,0.8,0.2,0.7,0.2,0.25,0.4,0,0,0.1,0.2,0.9,1};
    std::unique_ptr<CanvasContactChunk,decltype(&canvas_contact_chunk_free)> a(canvas_contact_chunk(first,20),canvas_contact_chunk_free),b(canvas_contact_chunk(second,20),canvas_contact_chunk_free);
    if(!a||!b)return false;
    const auto av=canvas_contact_chunk_view(a.get()),bv=canvas_contact_chunk_view(b.get());
    // Verify packing preserves exact triangle order across real chunks.
    ContactUpload packed;
    if(!packed.pack({av,bv})||packed.batches.size()!=1||
       packed.vertices.size()!=av.vertex_count+bv.vertex_count||
       packed.indices.size()!=av.index_count+bv.index_count)return false;
    size_t cursor=0;
    for(const auto &chunk:{av,bv})for(size_t i=0;i<chunk.index_count;++i){
        if(std::memcmp(&packed.vertices[packed.indices[cursor++]],&chunk.vertices[chunk.indices[i]],sizeof(CanvasTexturedVertex))!=0)return false;
    }
    // Cross the UInt16 boundary and exercise alignment and invalid indices.
    std::vector<CanvasTexturedVertex> boundary(65536);
    const uint16_t last[]={0,65535,1};
    const CanvasContactChunkView wide{boundary.data(),boundary.size(),last,3};
    if(!packed.pack({wide,av})||packed.batches.size()!=2||
       packed.batches[1].vertexFirst!=65536||packed.batches[1].indexFirst!=4||
       packed.indices[1]!=65535||packed.indices[4]!=av.indices[0])return false;
    const uint16_t invalid[]={0,1,9};
    if(packed.pack({CanvasContactChunkView{av.vertices,av.vertex_count,invalid,3}}))return false;
    if(!packed.pack({})||!packed.batches.empty())return false;
    // Actual GPU split-draw parity: the wide batch is degenerate, so the
    // subsequent real mesh must render identically to a single-batch pass.
    auto frame=[&](ContactAccumulationTarget &target,bool clear,const std::vector<CanvasContactChunkView>& chunks,QByteArray *pixels){
        QRhiCommandBuffer *cb=nullptr;
        if(rhi->beginOffscreenFrame(&cb)!=QRhi::FrameOpSuccess)return false;
        const bool recorded=target.record(cb,matrix,clear,chunks);
        QRhiReadbackResult readback;
        if(recorded&&pixels){
            auto *batch=rhi->nextResourceUpdateBatch();
            batch->readBackTexture(QRhiReadbackDescription(target.texture()),&readback);
            cb->resourceUpdate(batch);
        }
        const bool ended=rhi->endOffscreenFrame()==QRhi::FrameOpSuccess;
        if(recorded&&ended&&pixels)*pixels=readback.data;
        return recorded&&ended;
    };
    QByteArray prefix,actual,expected,reset,split;
    if(!frame(incremental,true,{av},&prefix)||!frame(incremental,false,{bv},&actual)||
       !frame(reference,true,{av,bv},&expected)||!frame(incremental,true,{av},&reset)||
       !frame(reference,true,{wide,av},&split)||split!=prefix)return false;
    std::fprintf(stderr,"native contact indexed upload: ordered packing and split-draw parity PASS\n");
    const bool nonempty=std::any_of(prefix.begin(),prefix.end(),[](char v){return v!=0;});
    const bool ok=prefix.size()==size.width()*size.height()*8&&nonempty&&actual!=prefix&&actual==expected&&reset==prefix;
    std::fprintf(stderr,"native contact accumulation: %s (ordered append and reset parity)\n",ok?"PASS":"FAIL");
    if(!ok)return false;
    // The production shader and target executor now consume the same
    // bounded spatial-cache API as ordinary native raster resources.
    // These are actual GPU readbacks, not a mock accumulation model.
    canvas_tiles::Cache<SceneTileResource> tiles(4u*1024u*1024u,128,8);
    const canvas_tiles::Key key{0,0};
    const std::string_view scope="contact/rgba16f/identity/1x";
    std::vector<CanvasCompositionMember> members{{1,1}};
    std::vector<std::vector<CanvasContactChunkView>> groups{{av}};
    ContactTileResource old;
    ContactTileWork work;
    uint8_t kind=255;
    std::vector<size_t> visitedMembers;
    auto tileFrame=[&](canvas_tiles::Key tile,std::string_view domain,QByteArray &pixels,ContactTileResource *lease=nullptr){
        QRhiCommandBuffer *cb=nullptr;
        if(rhi->beginOffscreenFrame(&cb)!=QRhi::FrameOpSuccess)return false;
        visitedMembers.clear();
        const auto visit=[&](size_t i,const auto &accept){
            visitedMembers.push_back(i);
            if(i>=groups.size())return false;
            for(const auto &chunk:groups[i])if(!accept(chunk))return false;
            return true;
        };
        const auto result=composeContactTile(tiles,tile,domain,members,visit,
            rhi.get(),cb,size,matrix,true,1024*1024,&kind,&work);
        QRhiReadbackResult readback;
        if(result){
            auto *batch=rhi->nextResourceUpdateBatch();
            batch->readBackTexture(QRhiReadbackDescription((*result)->texture()),&readback);
            cb->resourceUpdate(batch);
        }
        const bool ended=rhi->endOffscreenFrame()==QRhi::FrameOpSuccess;
        if(!result||!ended)return false;
        pixels=readback.data;
        if(lease)*lease=*result;
        return true;
    };
    QByteArray tilePrefix,tileAppend,tileReuse,tileRemove,tileOther;
    if(!tileFrame(key,scope,tilePrefix,&old)||kind!=2||tilePrefix!=prefix||
       work.members!=1||work.copies!=0||visitedMembers!=std::vector<size_t>{0})return false;
    members.push_back({2,1});groups.push_back({bv});work={};
    if(!tileFrame(key,scope,tileAppend)||kind!=1||tileAppend!=expected||
       work.members!=1||work.chunks!=1||work.copies!=1||visitedMembers!=std::vector<size_t>{1})return false;
    // No target update on a warm same-resolution revisit.
    work={};
    if(!tileFrame(key,scope,tileReuse)||kind!=0||tileReuse!=expected||
       work.members||work.chunks||work.copies||!visitedMembers.empty())return false;
    // A different tile/level does not inherit the previous tile's prefix.
    if(!tileFrame({1,0},scope,tileOther)||kind!=2||tileOther!=expected||work.members!=2||visitedMembers!=std::vector<size_t>{0,1})return false;
    members.pop_back();groups.pop_back();work={};
    if(!tileFrame(key,scope,tileRemove)||kind!=2||tileRemove!=prefix||
       work.members!=1||work.copies||visitedMembers!=std::vector<size_t>{0})return false;
    // An existing scene lease remains immutable even after append/replay.
    QRhiCommandBuffer *cb=nullptr;
    if(rhi->beginOffscreenFrame(&cb)!=QRhi::FrameOpSuccess)return false;
    QRhiReadbackResult leased;
    auto *updates=rhi->nextResourceUpdateBatch();
    updates->readBackTexture(QRhiReadbackDescription(old->texture()),&leased);
    cb->resourceUpdate(updates);
    if(rhi->endOffscreenFrame()!=QRhi::FrameOpSuccess||leased.data!=prefix)return false;
    if(tiles.bytes()>4u*1024u*1024u)return false;
    std::fprintf(stderr,"native spatial contact executor: exact append, warm reuse, local replay, immutable lease PASS\n");
    return true;
}
#endif

// Nix/Qt logging filters may suppress qWarning. Preserve the actual QML
// component error regardless of logging configuration.
static void diagnostics(QtMsgType type,const QMessageLogContext &,const QString &message) {
    std::fprintf(stderr,"Qt[%d]: %s\n",int(type),qPrintable(message));
    std::fflush(stderr);
}
static bool loadShell(QQmlApplicationEngine &engine) {
    auto *icons=new ConstructionIconProvider;
    engine.addImageProvider("construction-icons",icons);
    // Exercise the actual provider when running the shell/visual tests.
    if(QCoreApplication::arguments().contains("--shell-test")||QCoreApplication::arguments().contains("--icon-test")){
        const auto id=QJsonDocument(QJsonArray{QStringLiteral("M 3 12 H 21"),QStringLiteral("M 12 12 V 3")}).toJson(QJsonDocument::Compact).toBase64(QByteArray::Base64UrlEncoding|QByteArray::OmitTrailingEquals);
        QSize extent;
        const auto first=icons->requestImage(QString::fromLatin1(id),&extent,QSize(144,144));
        const auto second=icons->requestImage(QString::fromLatin1(id),nullptr,QSize(144,144));
        if(first.isNull()||extent!=QSize(144,144)||first.cacheKey()!=second.cacheKey()){
            std::fprintf(stderr,"Construction icon asset cache failed\n");return false;
        }
    }
    QObject::connect(&engine,&QQmlApplicationEngine::warnings, &engine,
        [](const QList<QQmlError> &errors){
            for(const auto &error:errors)std::fprintf(stderr,"QML: %s\n",qPrintable(error.toString()));
        });
    std::fprintf(stderr,"QML imports: %s\n",qPrintable(engine.importPathList().join("; ")));
    engine.loadFromModule("Phenix.Canvas","Main");
    if(engine.rootObjects().isEmpty()){
        std::fprintf(stderr,"QML root missing\n");return false;
    }
    return true;
}
// Compare actual native scene images. Ignore untouched background when
// reporting mean error: otherwise a large blank canvas can mask material
// differences. Use each backend's own blank as its optical baseline.
static bool compareContactScenes(const QString &dir){
    const auto load=[&](const QString &mode,const QString &stage){
        return QImage(dir+"/contact-"+mode+"-"+stage+".png").convertToFormat(QImage::Format_RGB32);
    };
    const auto cpuBlank=load("cpu","blank"),gpuBlank=load("gpu-accum","blank");
    if(cpuBlank.isNull()||gpuBlank.isNull()||cpuBlank.size()!=gpuBlank.size())return false;
    QFile report(dir+"/contact-backend-parity.tsv");
    if(!report.open(QIODevice::WriteOnly|QIODevice::Text))return false;
    QTextStream out(&report);
    out<<"stage\tink_union_pixels\tmask_iou\tcpu_mass\tgpu_mass\tmass_ratio\tmean_rgb_error\tmax_rgb_error\tstatus\n";
    bool ok=true;
    for(const QString &stage:QStringList{"live","committed","mixed","partial-live","partial","layers"}){
        const auto cpu=load("cpu",stage),gpu=load("gpu-accum",stage);
        if(cpu.isNull()||gpu.isNull()||cpu.size()!=cpuBlank.size()||gpu.size()!=gpuBlank.size()){
            std::fprintf(stderr,"Missing or incompatible backend fixture: %s\n",qPrintable(stage));ok=false;continue;
        }
        size_t both=0,either=0;double sum=0.,cm=0.,gm=0.;int maximum=0;
        QImage diff(cpu.size(),QImage::Format_RGB32);diff.fill(Qt::black);
        const auto delta=[](QRgb a,QRgb b){
            return std::abs(qRed(a)-qRed(b))+std::abs(qGreen(a)-qGreen(b))+std::abs(qBlue(a)-qBlue(b));
        };
        for(int y=0;y<cpu.height();++y){
            const auto *c=reinterpret_cast<const QRgb*>(cpu.constScanLine(y));
            const auto *g=reinterpret_cast<const QRgb*>(gpu.constScanLine(y));
            const auto *cb=reinterpret_cast<const QRgb*>(cpuBlank.constScanLine(y));
            const auto *gb=reinterpret_cast<const QRgb*>(gpuBlank.constScanLine(y));
            auto *d=reinterpret_cast<QRgb*>(diff.scanLine(y));
            for(int x=0;x<cpu.width();++x){
                const int cd=delta(c[x],cb[x]),gd=delta(g[x],gb[x]);
                const bool ci=cd>12,gi=gd>12;
                cm+=cd/3.;gm+=gd/3.;
                if(!ci&&!gi)continue;
                ++either;both+=ci&&gi;
                const int r=std::abs(qRed(c[x])-qRed(g[x])),gg=std::abs(qGreen(c[x])-qGreen(g[x])),b=std::abs(qBlue(c[x])-qBlue(g[x]));
                sum+=r+gg+b;maximum=std::max({maximum,r,gg,b});
                d[x]=qRgb(qMin(r*4,255),qMin(gg*4,255),qMin(b*4,255));
            }
        }
        const double iou=either?double(both)/either:0.;
        const double mean=either?sum/(3.*either):255.;
        const double ratio=gm>0.?cm/gm:0.;
        // Provisional broad regression gates, not a claim of calibrated
        // visual equivalence. CPU center samples and GPU rasterization/
        // half-float blending have distinct rounding and antialiasing.
        // Tighten after collecting native fixtures, never hide the metrics.
        const bool passed=either>100&&iou>=0.80&&ratio>=0.80&&ratio<=1.25&&mean<=20.;
        ok=passed&&ok;
        out<<stage<<'\t'<<either<<'\t'<<iou<<'\t'<<cm<<'\t'<<gm<<'\t'<<ratio<<'\t'<<mean<<'\t'<<maximum<<'\t'<<(passed?"pass":"fail")<<'\n';
        if(!diff.save(dir+"/contact-parity-"+stage+"-diff.png"))ok=false;
        std::fprintf(stderr,"contact parity %s: IoU %.4f, mass ratio %.4f, active RGB MAE %.4f, max %d: %s\n",
            qPrintable(stage),iou,ratio,mean,maximum,passed?"PASS":"FAIL");
    }
    out.flush();return ok&&out.status()==QTextStream::Ok;
}
int main(int argc,char **argv) {
    // Use Qt's normal synthesized pointer stream for controls that do not
    // consume raw tablet events. Ink accepts its native pressure/tilt stream.
    QCoreApplication::setAttribute(Qt::AA_SynthesizeMouseForUnhandledTabletEvents,true);
    QGuiApplication app(argc,argv);
    QCoreApplication::setOrganizationName("Phenix");
    QCoreApplication::setApplicationName("Canvas");
    QCoreApplication::setApplicationVersion(QStringLiteral(CANVAS_BUILD_REVISION));
    QQuickStyle::setStyle("Material");
    const auto args=app.arguments();
    const int parityIndex=args.indexOf("--compare-contact-scenes");
    if(parityIndex>=0)return parityIndex+1<args.size()&&compareContactScenes(args.at(parityIndex+1))?0:9;
    if(args.contains("--contact-accumulation-probe")){
#ifndef Q_OS_ANDROID
        return accumulationProbe()?0:9;
#else
        std::fprintf(stderr,"Native accumulation probe requires desktop OpenGL\n");return 9;
#endif
    }
    // Diagnostic opt-in only: keep the default accelerated backend on real
    // devices. Compare emulator screenshots using the software scenegraph.
    if(args.contains("--software-scenegraph")){
        QQuickWindow::setSceneGraphBackend(QStringLiteral("software"));
        qWarning("Canvas diagnostic: software scenegraph requested");
    }
    const int largeIndex=args.indexOf("--large-canvas-bench");
    const int contactIndex=args.indexOf("--contact-scene-bench");
    if(largeIndex>=0||contactIndex>=0){
        const int benchmarkIndex=largeIndex>=0?largeIndex:contactIndex;
        if(benchmarkIndex+1>=args.size())return 9;
        const auto mode=args.at(benchmarkIndex+1);
        if(mode!="cpu"&&mode!="gpu")return 9;
        if(mode=="cpu")QQuickWindow::setSceneGraphBackend(QStringLiteral("software"));
        qInstallMessageHandler(diagnostics);
        QTemporaryDir dir;
        if(!dir.isValid())return 9;
        QQuickWindow window;
        window.resize(640,480);
        auto *canvas=new CanvasItem(window.contentItem());
        canvas->setSize(QSizeF(640,480));
        window.show();
        QEventLoop loop;QTimer::singleShot(400,&loop,&QEventLoop::quit);loop.exec();
        if((window.rendererInterface()->graphicsApi()==QSGRendererInterface::Software)!=(mode=="cpu"))return 9;
        const auto output=qEnvironmentVariable("CANVAS_RENDER_ARTIFACT_DIR",QDir::currentPath());
        if(largeIndex>=0)return canvas->largeCanvasBench(dir.path(),output,mode=="gpu")?0:9;
        return canvas->contactSceneBench(dir.filePath("contact.canvas"),output,mode=="gpu")?0:9;
    }
    if(args.contains("--graphite-gpu-probe")){
        qInstallMessageHandler(diagnostics);
        QQuickWindow window;
        window.resize(640,640);window.setColor(Qt::white);
        auto *item=new TexturedMeshItem(window.contentItem());
        item->setSize(QSizeF(640,640));
        const auto stroke=[&](double y,double pressure,double tilt,bool softBlack=false){
            QJsonArray samples;
            for(int i=0;i<=50;++i){
                samples.append(QJsonObject{{"position",QJsonObject{{"x",40.+10.*i},{"y",y+8.*std::sin(i*0.15)}}},{"pressure",pressure},
                    {"tilt",QJsonObject{{"inclination",tilt},{"azimuth",1.0}}}});
            }
            const QJsonObject texture{{"strength",1.},{"grain",.32},{"coverage",.92},{"base",0.},{"edge",.25},{"variation",.55},{"seed",0},
                {"tilt_gain",2.8},{"pressure_width",.15},{"accumulation",1.},{"hardness",softBlack?0.:.25}};
            const QJsonObject ink{{"samples",samples},{"width",24.},{"smoothing",.35},{"color",softBlack?QJsonArray{0,0,0}:QJsonArray{90,90,90}},{"opacity",softBlack?1.:.95},{"pressure",false},{"pressure_opacity",1.},{"flow",softBlack?1.:.9},{"texture",texture}};
            return item->appendPayload(QJsonDocument(ink).toJson(QJsonDocument::Compact));
        };
        if(!stroke(90.,.2,0.)||!stroke(180.,.9,0.)||!stroke(270.,.9,1.)||!stroke(360.,.9,0.)||!stroke(360.,.9,0.))return 9;
        // Reference rows: maximum-pressure 6B with black pigment, one and five passes.
        if(!stroke(450.,1.,0.,true))return 9;
        for(int i=0;i<5;++i)if(!stroke(550.,1.,0.,true))return 9;
        window.show();
        QEventLoop loop;QTimer::singleShot(750,&loop,&QEventLoop::quit);loop.exec();
        if(window.rendererInterface()->graphicsApi()==QSGRendererInterface::Software){
            std::fprintf(stderr,"GPU probe requires an accelerated scene graph\n");return 9;
        }
        const auto image=window.grabWindow();
        if(image.isNull())return 9;
        // Inspect optical mass and repeated-pass buildup, not just an image
        // file's existence. Use a central region away from stroke endcaps.
        auto mass=[&](int y){
            const double sx=double(image.width())/640.,sy=double(image.height())/640.;
            double total=0.;
            for(int j=qRound((y-18)*sy);j<qRound((y+18)*sy);++j)for(int x=qRound(100*sx);x<qRound(500*sx);++x)
                total+=255-qGray(image.pixel(x,j));
            return total;
        };
        const double light=mass(90),heavy=mass(180),repeat=mass(360);
        std::fprintf(stderr,"Contact shader optical mass light %.0f heavy %.0f repeat %.0f\n",light,heavy,repeat);
        const auto output=qEnvironmentVariable("CANVAS_RENDER_ARTIFACT_DIR");
        if(!output.isEmpty()){QDir().mkpath(output);if(!image.save(output+"/graphite-gpu-probe.png"))return 9;}
        // Report coverage relative to actual pigment color. Visual target is
        // observational until reference calibration.
        auto coverage=[&](int y,int pigment,const char *label){
            const double sx=double(image.width())/640.,sy=double(image.height())/640.;
            double total=0.,holes=0.;int n=0;
            for(int x=100;x<500;++x){
                const double center=y+8.*std::sin((x-40.)*.015);
                for(int dy=-3;dy<=3;++dy){
                    const int gray=qGray(image.pixel(qRound(x*sx),qRound((center+dy)*sy)));
                    total+=qBound(0.,double(255-gray)/(255-pigment),1.);
                    if(gray>=250)holes+=1.;
                    ++n;
                }
            }
            std::fprintf(stderr,"graphite-reference %s center_coverage=%.4f paper_fraction=%.4f samples=%d\n",label,total/n,holes/n,n);
            return total/n;
        };
        coverage(90,90,"light");coverage(180,90,"heavy");coverage(360,90,"repeat");
        const double soft=coverage(450,0,"6B_max_one_pass"),softRepeat=coverage(550,0,"6B_max_five_passes");
        // Adjacent-pixel contrast in a narrow central strip, with neither
        // the footprint edge nor antialiased boundary in the measurement.
        // The default .32 document-unit grain is smaller than one pixel.
        // Verify that ordinary zoom retains visible paper texture rather
        // than collapsing to spatially uniform material transfer.
        auto toothContrast=[&](int y){
            const double sx=double(image.width())/640.,sy=double(image.height())/640.;
            double sum=0.,squared=0.;size_t n=0;
            for(int x=100;x<499;++x){
                const auto at=[&](int u,int dy){
                    const double center=y+8.*std::sin((u-40.)*.015);
                    return qGray(image.pixel(qRound(u*sx),qRound((center+dy)*sy)));
                };
                for(int dy=-2;dy<=2;++dy){
                    const double difference=at(x,dy)-at(x+1,dy);
                    sum+=std::abs(difference);squared+=difference*difference;++n;
                }
            }
            const double rms=std::sqrt(squared/double(n));
            std::fprintf(stderr,"graphite-tooth row=%d mean_neighbor_contrast=%.4f rms=%.4f samples=%zu\n",y,sum/double(n),rms,n);
            return rms;
        };
        const double lightTooth=toothContrast(90),heavyTooth=toothContrast(180);
        const double softTooth=toothContrast(450),softRepeatTooth=toothContrast(550);
        std::fprintf(stderr,"graphite-default-grain overview contrast light=%.4f heavy=%.4f\n",lightTooth,heavyTooth);
        // Inspect the darkest residual paper valley, not merely the mean.
        int maxResidual=0;
        for(int x=100;x<500;++x){
            const double center=550.+8.*std::sin((x-40.)*.015);
            for(int dy=-3;dy<=3;++dy)maxResidual=std::max(maxResidual,qGray(image.pixel(
                qRound(x*image.width()/640.),qRound((center+dy)*image.height()/640.))));
        }
        std::fprintf(stderr,"graphite-saturation five_pass_max_residual=%d neighbor_rms=%.4f one_pass_rms=%.4f\n",
            maxResidual,softRepeatTooth,softTooth);
        for(int dy=-16;dy<=16;++dy){
            double total=0.;
            for(int x=100;x<500;++x){
                const double center=450.+8.*std::sin((x-40.)*.015);
                total+=(255-qGray(image.pixel(qRound(x*image.width()/640.),qRound((center+dy)*image.height()/640.))))/255.;
            }
            std::fprintf(stderr,"graphite-profile 6B offset=%d coverage=%.4f\n",dy,total/400.);
        }
        std::fprintf(stderr,"graphite-reference 95pct_center_target %s\n",soft>=.95?"PASS":"FAIL");
        // This is a material-regression gate, not a claim that the
        // material matches an artist's graphite reference.
        return light>0.&&heavy>light&&repeat>heavy&&soft>=.95&&softRepeat>=soft&&lightTooth>0.5&&heavyTooth>0.5
            &&maxResidual<=3&&softRepeatTooth<=softTooth+0.01?0:9;
    }
    const bool smoke=args.contains("--smoke-test");
    const bool bench=args.contains("--benchmark");
    const bool iconTest=args.contains("--icon-test");
    const bool shellTest=args.contains("--shell-test")||iconTest;
    const bool gallery=args.contains("--plugin-gallery");
    const int scenarioIndex=args.indexOf("--input-scenario");
    const bool scenario=scenarioIndex>=0 && scenarioIndex+1<args.size();
    const auto artifacts=qEnvironmentVariable("CANVAS_RENDER_ARTIFACT_DIR");
    if(smoke||scenario||shellTest||bench||gallery) {
        qInstallMessageHandler(diagnostics);
        QTemporaryDir dir;
        if(!dir.isValid()){std::fprintf(stderr,"Temporary directory: %s\n",qPrintable(dir.errorString()));return 3;}
        if(QQuickStyle::name()!=QStringLiteral("Material")){
            std::fprintf(stderr,"Unexpected style: %s\n",qPrintable(QQuickStyle::name()));return 4;
        }
        // Test the actual canvas item independently of QML shell loading.
        // The shell is still a separate required test below.
        if(smoke||scenario||bench||gallery){
            QQuickWindow window;
            window.resize(640,480);
            auto *canvas=new CanvasItem(window.contentItem());
            canvas->setSize(QSizeF(640,480));
            // No event loop or window exposure is needed for direct event
            // scenarios. This avoids nondeterministic offscreen focus events.
            if(gallery)return canvas->pluginGallery(dir.filePath("gallery.canvas"),artifacts.isEmpty()?QDir::currentPath()+"/plugin-gallery":artifacts)?0:8;
            if(bench)return canvas->benchmark(dir.filePath("bench.canvas"),artifacts.isEmpty()?QDir::currentPath()+"/qt-bench":artifacts)?0:7;
            if(scenario)return canvas->inputScenario(args.at(scenarioIndex+1),dir.filePath("input.canvas"),artifacts)?0:6;
            std::fprintf(stderr,"Canvas smoke: document lifecycle\n");
            if(!canvas->smoke(dir.filePath("smoke.canvas")))return 3;
            std::fprintf(stderr,"Canvas smoke: rendering\n");
            return canvas->renderChecks(artifacts)?0:5;
        }
        QQmlApplicationEngine engine;
        if(!loadShell(engine))return 1;
        auto *canvas=engine.rootObjects().first()->findChild<CanvasItem *>("canvasSurface");
        if(!canvas){std::fprintf(stderr,"Canvas surface missing\n");return 2;}
        if(!canvas->smoke(dir.filePath("shell.canvas")))return 3;
        QCoreApplication::processEvents();
        if(!artifacts.isEmpty()){
            QDir().mkpath(artifacts);
            if(auto *window=qobject_cast<QQuickWindow *>(engine.rootObjects().first())){
                // Capture actual shell states, not just the primitive renderer.
                // Process animation frames and the render loop before
                // capture; processEvents alone does not advance transitions.
                auto settle=[](){
                    QEventLoop loop;QTimer::singleShot(350,&loop,&QEventLoop::quit);loop.exec();
                };
                auto capture=[&](const QString &name){
                    settle();
                    auto image=window->grabWindow();
                    if(image.isNull()||!image.save(artifacts+"/"+name+".png")){
                        std::fprintf(stderr,"Shell capture unavailable: %s\n",qPrintable(name));return false;
                    }
                    std::fprintf(stderr,"Shell capture: %s\n",qPrintable(name));
                    return true;
                };
                // Repeater delegates are visual children, not necessarily
                // QObject descendants of the window.
                auto findVisual=[&](auto &&self,QQuickItem *item,const QString &name)->QObject*{
                    if(item->objectName()==name)return item;
                    for(auto *child:item->childItems())if(auto *found=self(self,child,name))return found;
                    return nullptr;
                };
                auto findUi=[&](const char *name)->QObject*{
                    const auto key=QString::fromUtf8(name);
                    if(auto *found=window->findChild<QObject *>(key))return found;
                    return findVisual(findVisual,window->contentItem(),key);
                };
                auto invoke=[&](const char *name,const char *method){
                    settle();
                    auto *item=findUi(name);
                    if(!item){std::fprintf(stderr,"Missing UI: %s\n",name);return false;}
                    const bool ok=QMetaObject::invokeMethod(item,method,Qt::DirectConnection);
                    settle();
                    if(!ok)std::fprintf(stderr,"UI invocation failed: %s/%s\n",name,method);
                    return ok;
                };
                auto visible=[&](const char *name){
                    auto *item=findUi(name);
                    return item&&item->property("visible").toBool();
                };
                window->resize(1280,800);
                if(iconTest){
                    settle();
                    auto frame=window->grabWindow();
                    const double scale=double(frame.width())/window->width();
                    if(frame.isNull()||scale<1.9){
                        std::fprintf(stderr,"High-DPI icon capture unavailable (scale %.2f)\n",scale);return 8;
                    }
                    if(!frame.save(artifacts+"/qt-hidpi-dock.png"))return 8;
                    auto checkIcon=[&](const char *name,const char *file){
                        auto *item=qobject_cast<QQuickItem*>(findUi(name));
                        if(!item||!item->isVisible())return false;
                        const auto center=item->mapToScene(QPointF(item->width()/2,item->height()/2));
                        const int side=qRound(28*scale);
                        QRect rect(qRound(center.x()*scale)-side/2,qRound(center.y()*scale)-side/2,side,side);
                        if(!frame.rect().contains(rect))return false;
                        auto crop=frame.copy(rect);
                        int dark=0,edge=0;
                        for(int y=0;y<crop.height();++y)for(int x=0;x<crop.width();++x){
                            const auto color=crop.pixelColor(x,y);
                            const int gray=qGray(color.rgb());
                            if(gray<120)++dark;
                            else if(gray<205)++edge;
                        }
                        const bool ok=dark>8&&edge>8&&crop.save(artifacts+"/"+file+".png");
                        std::fprintf(stderr,"High-DPI icon %s: %s (%dx%d, ink %d, intermediate pixels %d)\n",name,ok?"PASS":"FAIL",side,side,dark,edge);
                        return ok;
                    };
                    if(!checkIcon("dockTool-phenix.ink.pen","qt-hidpi-pen")||
                       !checkIcon("allToolsButton","qt-hidpi-library-icon")||
                       !checkIcon("fingerDrawButton","qt-hidpi-touch-icon")||
                       !invoke("allToolsButton","clicked")||!capture("qt-hidpi-tool-library"))return 8;
                    return 0;
                }
                // Check semantic theme roles, not screenshot-dependent
                // antialiasing pixels. WCAG relative luminance.
                auto luminance=[](const QColor &c){
                    auto linear=[](double v){return v<=.04045?v/12.92:std::pow((v+.055)/1.055,2.4);};
                    return .2126*linear(c.redF())+.7152*linear(c.greenF())+.0722*linear(c.blueF());
                };
                auto contrast=[&](const char *a,const char *b,double minimum){
                    auto x=luminance(window->property(a).value<QColor>()),y=luminance(window->property(b).value<QColor>());
                    const auto ratio=(std::max(x,y)+.05)/(std::min(x,y)+.05);
                    std::fprintf(stderr,"Material contrast %s/%s %.2f: %s\n",a,b,ratio,ratio>=minimum?"PASS":"FAIL");
                    return ratio>=minimum;
                };
                if(!contrast("uiOnSurface","uiSurface",4.5)||!contrast("uiOnSurfaceVariant","uiContainer",4.5)||
                   !contrast("uiPrimary","uiSelected",4.5)||!contrast("uiFocus","uiSelected",3.)||
                   !contrast("uiIndicator","uiIndicatorTrack",3.))return 8;
                canvas->setTool("phenix.ink.pen");
                settle();
                if(!capture("qt-material-shell")||!visible("mainToolRail")||
                   visible("toolFamilyRail")||visible("compactSettingsPanel")||visible("toolSettingsPanel"))return 8;
                // Send real pointer events through the QQuickWindow, not just
                // invoke QML signals. Check opening and reversal from the
                // root on the left-docked desktop/tablet layout.
                auto event=[&](QEvent::Type type,QPointF position,Qt::MouseButton button,Qt::MouseButtons buttons){
                    // Use the same platform delivery path as QtTest. Raw sendEvent
                        // bypasses the GUI application's pressed-button and grab state.
                        static ulong timestamp=1000;
                        timestamp+=type==QEvent::MouseButtonPress?500:32;
                        QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                            window,timestamp,position,QPointF(window->mapToGlobal(position.toPoint())),
                            buttons,button,type,Qt::NoModifier);
                    QCoreApplication::processEvents();
                };
                auto pointerSwipe=[&](const char *name,std::initializer_list<QPointF> offsets){
                    settle();
                    auto *item=qobject_cast<QQuickItem*>(findUi(name));
                    if(!item||!item->isVisible())return false;
                    const auto start=item->mapToScene(QPointF(item->width()/2,item->height()/2));

                    event(QEvent::MouseMove,start,Qt::NoButton,Qt::NoButton);
                    event(QEvent::MouseButtonPress,start,Qt::LeftButton,Qt::LeftButton);
                    QPointF end=start;
                    for(const auto &offset:offsets){
                        end=start+offset;
                        event(QEvent::MouseMove,end,Qt::NoButton,Qt::LeftButton);
                    }
                    event(QEvent::MouseButtonRelease,end,Qt::LeftButton,Qt::NoButton);
                    event(QEvent::MouseMove,QPointF(window->width()/2,window->height()/2),Qt::NoButton,Qt::NoButton);
                    settle();
                    return true;
                };
                // Test actual gesture delivery independently of the semantic
                // transition scenarios; no native pen/touch validation implied.
                if(!pointerSwipe("dockTool-phenix.ink.pen",{QPointF(18,0),QPointF(42,0),QPointF(72,0)})||
                   !visible("toolFamilyRail")||visible("compactSettingsPanel")||
                   !capture("qt-dock-pointer-swipe")){
                    std::fprintf(stderr,"Root inward pointer swipe failed: family=%d settings=%d branch=%s\n",
                        int(visible("toolFamilyRail")),int(visible("compactSettingsPanel")),
                        qPrintable(window->property("openDockBranch").toString()));return 8;
                }
                if(!pointerSwipe("dockTool-phenix.ink.pen",{QPointF(18,0),QPointF(48,0),QPointF(2,0)})||
                   !visible("toolFamilyRail")||!pointerSwipe("familyTool-phenix.ink.pen",{QPointF(-18,0),QPointF(-42,0),QPointF(-100,0)})||
                   visible("toolFamilyRail")){
                    std::fprintf(stderr,"Root swipe reversal or hold toggle failed\n");return 8;
                }
                // A held pointer reveals the family provisionally, but must
                // not change the active tool until it is released over a choice.
                auto centerOf=[&](const char *name){
                    auto *item=qobject_cast<QQuickItem*>(findUi(name));
                    return item?item->mapToScene(QPointF(item->width()/2,item->height()/2)):QPointF(-1,-1);
                };
                auto start=centerOf("dockTool-phenix.ink.pen");
                if(start.x()<0)return 8;
                event(QEvent::MouseButtonPress,start,Qt::LeftButton,Qt::LeftButton);
                event(QEvent::MouseMove,start+QPointF(18,0),Qt::NoButton,Qt::LeftButton);
                event(QEvent::MouseMove,start+QPointF(38,0),Qt::NoButton,Qt::LeftButton);
                settle();
                if(!visible("toolFamilyRail")||canvas->tool()!="phenix.ink.pen"||
                   !window->property("openDockBranch").toString().isEmpty()||
                   window->property("dockPreviewBranch").toString().isEmpty()){
                    std::fprintf(stderr,"Continuous swipe did not expose a provisional family\n");return 8;
                }
                const auto graphite=centerOf("familyTool-phenix.ink.pencil");
                auto *graphiteLabel=qobject_cast<QQuickItem*>(findUi("variantLabel-familyTool-phenix.ink.pencil"));
                auto *family=qobject_cast<QQuickItem*>(findUi("toolFamilyRail"));
                auto *graphiteTile=qobject_cast<QQuickItem*>(findUi("familyTool-phenix.ink.pencil"));
                if(graphite.x()<0||!graphiteLabel||!graphiteLabel->isVisible()||
                   graphiteLabel->property("truncated").toBool()||!family||family->width()!=68.||
                   !graphiteTile||graphiteTile->width()!=64.||graphiteTile->height()!=76.||
                   graphiteLabel->mapToItem(graphiteTile,QPointF()).y()<46.||
                   graphiteLabel->mapToItem(graphiteTile,QPointF(0,graphiteLabel->height())).y()>graphiteTile->height()){
                    std::fprintf(stderr,"Stacked variant tile label geometry invalid\n");return 8;
                }
                // The graphite row can align with the root after removing the drag handle.
                // Explore along the child rail before returning to that row.
                event(QEvent::MouseMove,graphite+QPointF(0,-24),Qt::NoButton,Qt::LeftButton);
                event(QEvent::MouseMove,graphite,Qt::NoButton,Qt::LeftButton);
                settle();
                if(window->property("dockPreviewTarget").toString()!="phenix.ink.pencil"||
                   canvas->tool()!="phenix.ink.pen"||
                   !capture("qt-dock-continuous-preview")){
                    std::fprintf(stderr,"Continuous preview target mismatch: %s\n",qPrintable(window->property("dockPreviewTarget").toString()));return 8;
                }
                event(QEvent::MouseButtonRelease,graphite,Qt::LeftButton,Qt::NoButton);
                event(QEvent::MouseMove,QPointF(window->width()/2,window->height()/2),Qt::NoButton,Qt::NoButton);
                settle();
                if(canvas->tool()!="phenix.ink.pencil"||!visible("toolFamilyRail")||
                   !window->property("dockPreviewBranch").toString().isEmpty()||
                   !capture("qt-dock-continuous-commit")||
                   !invoke("familyTool-phenix.ink.pen","clicked")||
                   !pointerSwipe("familyTool-phenix.ink.pen",{QPointF(-18,0),QPointF(-42,0),QPointF(-100,0)})||visible("toolFamilyRail"))return 8;
                // One pointer may descend into settings before release.
                start=centerOf("dockTool-phenix.ink.pen");
                event(QEvent::MouseButtonPress,start,Qt::LeftButton,Qt::LeftButton);
                event(QEvent::MouseMove,start+QPointF(38,0),Qt::NoButton,Qt::LeftButton);
                settle();
                const auto nextGraphite=centerOf("familyTool-phenix.ink.pencil");
                if(nextGraphite.x()<0)return 8;
                event(QEvent::MouseMove,nextGraphite,Qt::NoButton,Qt::LeftButton);
                const auto beyondFamily=[&](QPointF row){
                    auto *rail=qobject_cast<QQuickItem*>(findUi("toolFamilyRail"));
                    return QPointF(rail->mapToScene(QPointF(rail->width()+8,0)).x(),row.y());
                };
                const auto graphiteSettings=beyondFamily(nextGraphite);
                event(QEvent::MouseMove,graphiteSettings,Qt::NoButton,Qt::LeftButton);
                settle();
                if(canvas->tool()!="phenix.ink.pencil"||!visible("compactSettingsPanel")||
                   !capture("qt-dock-continuous-settings"))return 8;
                event(QEvent::MouseButtonRelease,graphiteSettings,Qt::LeftButton,Qt::NoButton);
                settle();
                if(!visible("compactSettingsPanel")||!invoke("familyTool-phenix.ink.pen","clicked")||
                   !pointerSwipe("familyTool-phenix.ink.pen",{QPointF(-18,0),QPointF(-42,0),QPointF(-100,0)})||
                   visible("toolFamilyRail"))return 8;
                // Tablet feedback: enter pen family, move parallel to the
                // highlighter row while still near the root-side gutter,
                // then cross directly into its settings in one gesture.
                start=centerOf("dockTool-phenix.ink.pen");
                event(QEvent::MouseButtonPress,start,Qt::LeftButton,Qt::LeftButton);
                event(QEvent::MouseMove,start+QPointF(26,0),Qt::NoButton,Qt::LeftButton);
                settle();
                const auto highlighter=centerOf("familyTool-phenix.ink.highlighter");
                if(highlighter.x()<0)return 8;
                // The taller tiles can align the highlighter center with
                // the root. Explicitly explore the row before descending;
                // a straight root swipe must still open just the family.
                event(QEvent::MouseMove,QPointF(start.x()+26,highlighter.y()-20),Qt::NoButton,Qt::LeftButton);
                event(QEvent::MouseMove,QPointF(start.x()+26,highlighter.y()),Qt::NoButton,Qt::LeftButton);
                const auto highlighterSettings=beyondFamily(highlighter);
                event(QEvent::MouseMove,highlighterSettings,Qt::NoButton,Qt::LeftButton);
                event(QEvent::MouseButtonRelease,highlighterSettings,Qt::LeftButton,Qt::NoButton);
                settle();
                if(canvas->tool()!="phenix.ink.highlighter"||!visible("compactSettingsPanel")||
                   !capture("qt-dock-highlighter-continuous-settings")||
                   !invoke("familyTool-phenix.ink.pen","clicked")||
                   !pointerSwipe("familyTool-phenix.ink.pen",{QPointF(-18,0),QPointF(-42,0),QPointF(-100,0)})||
                   visible("toolFamilyRail"))return 8;
                // The construction family replaces the global profile toggle
                // and remains available without activating a guide first.
                if(visible("interactionProfileButton")||!visible("dockTool-phenix.geometry.construct.line"))return 8;
                if(!pointerSwipe("dockTool-phenix.geometry.construct.line",{QPointF(18,0),QPointF(42,0),QPointF(72,0)})||
                   !visible("familyTool-phenix.geometry.construct.point")||visible("compactSettingsPanel"))return 8;
                if(!invoke("familyTool-phenix.geometry.construct.point","clicked")||
                   canvas->tool()!="phenix.geometry.construct.point"||
                   !capture("qt-dock-construction-family")||
                   !pointerSwipe("familyTool-phenix.geometry.construct.point",{QPointF(-18,0),QPointF(-42,0),QPointF(-100,0)})||
                   !invoke("dockTool-phenix.ink.pen","clicked"))return 8;
                // Reverse a provisional opening gesture: no tool selection
                // and no permanently opened branch.
                if(!pointerSwipe("dockTool-phenix.ink.pen",{QPointF(18,0),QPointF(42,0),QPointF(2,0)})||
                   visible("toolFamilyRail")||canvas->tool()!="phenix.ink.pen"||
                   !window->property("dockPreviewBranch").toString().isEmpty())return 8;
                // Mirror the same real pointer gestures, not a second navigation policy.
                if(!QMetaObject::invokeMethod(window,"changeDockSide",Qt::DirectConnection))return 8;
                settle();
                auto *rightDock=qobject_cast<QQuickItem*>(findUi("anchoredDock"));
                if(!rightDock||std::abs(rightDock->x()+rightDock->width()-window->width())>1.||
                   !pointerSwipe("dockTool-phenix.ink.pen",{QPointF(-18,0),QPointF(-42,0),QPointF(-100,0)})||
                   !visible("toolFamilyRail")||visible("compactSettingsPanel"))return 8;
                auto *rightRoot=qobject_cast<QQuickItem*>(findUi("mainToolRail"));
                auto *rightFamily=qobject_cast<QQuickItem*>(findUi("toolFamilyRail"));
                if(!rightRoot||!rightFamily||std::abs(rightFamily->mapToScene(QPointF(rightFamily->width(),0)).x()-rightRoot->mapToScene(QPointF()).x())>1.||
                   !capture("qt-dock-right-anchor")||
                   !pointerSwipe("familyTool-phenix.ink.pen",{QPointF(18,0),QPointF(42,0),QPointF(100,0)})||
                   visible("toolFamilyRail")||
                   !QMetaObject::invokeMethod(window,"changeDockSide",Qt::DirectConnection))return 8;
                settle();
                // Exercise the real press/hold path independently of signals.
                auto pointerHold=[&](const char *name){
                    auto at=centerOf(name);
                    if(at.x()<0)return false;
                    event(QEvent::MouseMove,at,Qt::NoButton,Qt::NoButton);
                    event(QEvent::MouseButtonPress,at,Qt::LeftButton,Qt::LeftButton);
                    QEventLoop wait;QTimer::singleShot(750,&wait,&QEventLoop::quit);wait.exec();
                    event(QEvent::MouseButtonRelease,at,Qt::LeftButton,Qt::NoButton);
                    event(QEvent::MouseMove,QPointF(window->width()/2,window->height()/2),Qt::NoButton,Qt::NoButton);
                    settle();
                    return true;
                };
                if(!pointerHold("dockTool-phenix.ink.pen")||!visible("compactSettingsPanel")||
                   visible("toolFamilyRail")||!capture("qt-dock-pointer-hold")||
                   !pointerHold("dockTool-phenix.ink.pen")||visible("compactSettingsPanel")){
                    std::fprintf(stderr,"Root pointer hold failed to toggle only settings\n");return 8;
                }
                // Navigation signals also exercise transitions independently
                // of the pointer event recognizers.
                const auto swipe=[&](const char *name,double distance){
                    settle();
                    auto *item=findUi(name);
                    if(!item)return false;
                    const bool ok=QMetaObject::invokeMethod(item,"navigationSwiped",Qt::DirectConnection,Q_ARG(double,distance));
                    settle();
                    return ok;
                };
                if(!invoke("dockTool-phenix.ink.pen","clicked")||canvas->tool()!="phenix.ink.pen"||
                   visible("toolFamilyRail")||visible("compactSettingsPanel")||
                   !capture("qt-dock-tap-select"))return 8;
                if(!swipe("dockTool-phenix.ink.pen",48)||!visible("toolFamilyRail")||
                   visible("compactSettingsPanel")||!capture("qt-dock-swipe-family"))return 8;
                if(!invoke("familyTool-phenix.ink.pencil","clicked")||canvas->tool()!="phenix.ink.pencil"||
                   !visible("toolFamilyRail")||visible("compactSettingsPanel")||
                   !swipe("familyTool-phenix.ink.pencil",48)||!visible("compactSettingsPanel")||
                   !invoke("familyTool-phenix.ink.pencil","pressAndHold")||visible("compactSettingsPanel")||
                   !invoke("familyTool-phenix.ink.pencil","pressAndHold")||!visible("compactSettingsPanel")||
                   !capture("qt-dock-hold-settings"))return 8;
                // Exercise physical pointer dispatch on the disclosure
                // affordance and header, on both anchored dock sides.
                // Compare committed render groups independently of the visible
                // dock and overlays: moving the dock can uncover old ink,
                // but a navigation gesture must never add or change ink.
                auto committedGroups=[&]()->std::optional<QJsonArray>{
                    const QByteArray id=canvas->tool().toUtf8();
                    std::unique_ptr<char,decltype(&canvas_free_string)> raw(canvas_scene(id.constData()),canvas_free_string);
                    if(!raw)return std::nullopt;
                    const auto scene=QJsonDocument::fromJson(QByteArray(raw.get())).object();
                    if(!scene.value("groups").isArray())return std::nullopt;
                    QJsonArray groups;
                    for(const auto &value:scene.value("groups").toArray()){
                        const auto group=value.toObject();
                        if(!group.value("object").isNull()&&!group.value("object").isUndefined())groups.append(group);
                    }
                    return groups;
                };
                const auto beforeDisclosure=committedGroups();
                if(!beforeDisclosure)return 8;
                auto unchangedDisclosure=[&]{
                    if(committedGroups()==beforeDisclosure)return true;
                    std::fprintf(stderr,"Settings disclosure changed committed canvas content\n");return false;
                };
                for(bool right:{false,true}){
                    if(right){if(!QMetaObject::invokeMethod(window,"changeDockSide",Qt::DirectConnection))return 8;settle();}
                    const double direction=right?-1.:1.;
                    if(!pointerSwipe("fullSettingsToggle",{QPointF(direction*18,0),QPointF(direction*42,0),QPointF(direction*72,0)})||
                       !visible("toolSettingsPanel")||!unchangedDisclosure()||!capture(right?"qt-settings-swipe-expanded-right":"qt-settings-swipe-expanded-left")||
                       !pointerSwipe("collapseFullSettings",{QPointF(-direction*18,0),QPointF(-direction*42,0),QPointF(-direction*72,0)})||
                       visible("toolSettingsPanel")||!visible("compactSettingsPanel")||!unchangedDisclosure()||
                       !capture(right?"qt-settings-swipe-compact-right":"qt-settings-swipe-compact-left")){
                        std::fprintf(stderr,"Settings disclosure swipe failed (%s dock)\n",right?"right":"left");return 8;
                    }
                    if(right){if(!QMetaObject::invokeMethod(window,"changeDockSide",Qt::DirectConnection))return 8;settle();}
                }
                if(!invoke("fullSettingsToggle","clicked")||!visible("toolSettingsPanel")||
                   !swipe("familyTool-phenix.ink.pencil",-48)||!visible("mainToolRail")||
                   visible("toolFamilyRail")||visible("toolSettingsPanel")||visible("compactSettingsPanel")||
                   canvas->tool()!="phenix.ink.pencil"||!capture("qt-dock-branch-closed")||
                   !swipe("dockTool-phenix.ink.pen",48)||!visible("toolFamilyRail")||
                   visible("toolSettingsPanel")||visible("compactSettingsPanel")||
                   !invoke("familyTool-phenix.ink.pencil","pressAndHold")||!visible("toolSettingsPanel")||
                   !capture("qt-dock-branch-restored-expanded")||
                   !invoke("collapseFullSettings","clicked")||
                   !swipe("familyTool-phenix.ink.pencil",-48)||visible("toolFamilyRail")||
                   !invoke("dockTool-phenix.ink.pen","pressAndHold")||!visible("mainToolRail")||
                   visible("toolFamilyRail")||!visible("compactSettingsPanel")||
                   canvas->tool()!="phenix.ink.pencil"||!capture("qt-dock-direct-settings")||
                   !invoke("dockTool-phenix.ink.pen","pressAndHold")||visible("compactSettingsPanel")||
                   !swipe("dockTool-phenix.ink.pen",48)||!visible("toolFamilyRail")||
                   visible("compactSettingsPanel")||!invoke("familyTool-phenix.ink.pen","clicked")||
                   !invoke("familyTool-phenix.ink.pen","pressAndHold")||
                   canvas->tool()!="phenix.ink.pen"||!visible("compactSettingsPanel"))return 8;
                auto checkTouchTarget=[&](const char *name){
                    auto *item=findUi(name);
                    const bool ok=item&&item->property("width").toDouble()>=48&&item->property("height").toDouble()>=48;
                    if(!ok)std::fprintf(stderr,"Material touch target below 48dp: %s\n",name);
                    return ok;
                };
                if(!checkTouchTarget("allToolsButton")||!checkTouchTarget("dockTool-phenix.ink.pen")||
                   !checkTouchTarget("familyTool-phenix.ink.pen")||!checkTouchTarget("fingerDrawButton")||!checkTouchTarget("fullSettingsToggle")||
                   !checkTouchTarget("direct-color-2"))return 8;
                if(!invoke("allToolsButton","clicked")||!capture("qt-tool-library"))return 8;
                auto *tile=qobject_cast<QQuickItem*>(findUi("library-tool-phenix.ink.pen"));
                auto *pin=qobject_cast<QQuickItem*>(findUi("library-pin-phenix.ink.pen"));
                if(!tile||!pin||tile->height()<48||pin->height()<48||
                   tile->mapToScene(QPointF()).y()+.1<pin->mapToScene(QPointF(0,pin->height())).y()){
                    std::fprintf(stderr,"Library tool and pin targets overlap or are too small\n");return 8;
                }
                auto *search=findUi("toolSearchField");
                if(!search||!search->setProperty("text","rectangle")||!invoke("toolSearchField","textEdited")||
                   visible("toolCategoryScroll")||visible("emptyToolSearch")||!capture("qt-tool-search"))return 8;
                if(!search->setProperty("text","no-such-tool-123")||!invoke("toolSearchField","textEdited")||
                   !visible("emptyToolSearch")||!capture("qt-tool-search-empty"))return 8;
                if(!invoke("clearToolSearch","clicked")||!visible("toolCategoryScroll")||visible("emptyToolSearch")||
                   !invoke("toolLibraryPopup","close"))return 8;
                canvas->setTool("phenix.ink.pen");
                // Subsequent settings-specific checks use direct access without a family rail.
                if(!swipe("dockTool-phenix.ink.pen",-48)||visible("toolFamilyRail")||
                   !pointerHold("dockTool-phenix.ink.pen"))return 8;
                if(!visible("compactSettingsPanel")||!invoke("fullSettingsToggle","clicked")||
                   !capture("qt-brush-options")||!visible("toolSettingsPanel")||
                   visible("inspectorVariants")||visible("compactSettingsPanel")||visible("quickPaletteSection")||findUi("toolOptionsPopup"))return 8;
                if(!invoke("full-palette-color","clicked")||!capture("qt-layered-palette")||!visible("toolSettingsPanel")||!visible("quickSettingsPopup"))return 8;
                if(!invoke("customColorButton","clicked")||!capture("qt-layered-custom-color")||!visible("toolSettingsPanel")||!visible("quickSettingsPopup")||!visible("advancedColorPopup"))return 8;
                if(!invoke("advancedColorPopup","close")||!visible("quickSettingsPopup")||!visible("toolSettingsPanel"))return 8;
                auto value=[&](const QString &key){
                    return canvas->menu("phenix.ink.pen").value("panel").toMap().value("values").toMap().value(key);
                };
                auto colorHex=[](const QVariant &value){
                    const auto rgb=value.toList();
                    return rgb.size()==3?QColor(rgb[0].toInt(),rgb[1].toInt(),rgb[2].toInt()).name():QString();
                };
                const auto initialHighlighterColor=canvas->menu("phenix.ink.highlighter").value("panel").toMap().value("values").toMap().value("color");
                auto checkValue=[&](const char *key,const QVariant &expected){
                    const auto actual=value(key);
                    if(actual==expected)return true;
                    std::fprintf(stderr,"UI parameter mismatch %s: expected %s actual %s\n",key,
                        qPrintable(QString::fromUtf8(payload(expected))),qPrintable(QString::fromUtf8(payload(actual))));
                    return false;
                };
                if(!invoke("preset-color-2","clicked")||!checkValue("color",QVariantList{185,45,45})||!visible("toolSettingsPanel"))return 8;
                if(!capture("qt-applied-color"))return 8;
                if(!capture("qt-brush-settings")||!invoke("collapseFullSettings","clicked")||visible("toolSettingsPanel"))return 8;
                if(!invoke("quick-width","clicked")||!capture("qt-quick-size")||!invoke("preset-width-6","clicked")||!checkValue("width",12.))return 8;
                if(!invoke("quick-opacity","clicked")||!capture("qt-quick-opacity")||!invoke("preset-opacity-2","clicked")||!checkValue("opacity",0.5))return 8;
                if(!canvas->shellParameterStroke()||!capture("qt-adjusted-stroke"))return 8;
                if(!invoke("quick-color","clicked")||!capture("qt-quick-color")||!invoke("customColorButton","clicked"))return 8;
                auto *hex=findUi("customHexField");
                if(!hex||!hex->setProperty("text","#36965c")||!invoke("customHexField","accepted")||!invoke("advancedColorPopup","accept")||!checkValue("color",QVariantList{54,150,92}))return 8;
                if(!invoke("quickSettingsPopup","close")||!capture("qt-applied-custom-color"))return 8;
                // Exercise the real popup and pointer dispatch, including
                // crossing the sector boundary after a slider is latched.
                const auto beforeRadialWidth=value("width"),beforeRadialOpacity=value("opacity");
                // Exercise the wheel in its intended drawing context, with
                // the dock closed; restore the separate dock fixture below.
                if(!visible("compactSettingsPanel")||!swipe("dockTool-phenix.ink.pen",-48)||
                   visible("compactSettingsPanel")||visible("toolFamilyRail")||visible("toolSettingsPanel"))return 8;
                if(!canvas->requestRadial({window->width()/2.,window->height()/2.})||
                   !capture("qt-radial-quick-settings")||!visible("radialQuickSettings"))return 8;
                auto *radialInput=qobject_cast<QQuickItem*>(findUi("radialSectorInput"));
                if(!radialInput)return 8;
                auto radialPoint=[&](double angle,double radius){
                    const double a=(angle-90.)*3.14159265358979323846/180.;
                    return radialInput->mapToScene({(180.+radius*std::cos(a))*radialInput->width()/360.,
                                                   (180.+radius*std::sin(a))*radialInput->height()/360.});
                };
                const auto first=radialPoint(15.,105.),second=radialPoint(45.,150.);
                event(QEvent::MouseButtonPress,first,Qt::LeftButton,Qt::LeftButton);
                event(QEvent::MouseMove,second,Qt::NoButton,Qt::LeftButton);
                event(QEvent::MouseButtonRelease,second,Qt::LeftButton,Qt::NoButton);
                settle();
                if(std::abs(value("width").toDouble()-.1*std::pow(1000.,102./114.))>.05||
                   value("opacity")!=beforeRadialOpacity||!visible("radialQuickSettings")){
                    std::fprintf(stderr,"Radial value or latched-sector isolation failed\n");return 8;
                }
                if(!capture("qt-radial-adjusted"))return 8;
                const auto groups=canvas->menu(canvas->tool()).value("radial").toMap().value("groups").toList();
                qsizetype groupIndex=-1,pencilIndex=-1;QVariantList members;
                for(qsizetype i=0;i<groups.size();++i){
                    const auto candidates=groups[i].toMap().value("members").toList();
                    for(qsizetype j=0;j<candidates.size();++j){
                        if(candidates[j].toMap().value("id").toString()=="phenix.ink.pencil"){
                            groupIndex=i;pencilIndex=j;members=candidates;
                        }
                    }
                }
                if(groupIndex<0||pencilIndex<0||groups.size()<2||members.size()<2)return 8;
                const auto centerTap=radialPoint(0.,0.);
                const auto groupTap=radialPoint((groupIndex+.5)*360./groups.size(),115.);
                auto *radialPopup=findUi("radialQuickSettings");
                if(!radialPopup)return 8;
                auto sameRadialAnchor=[&](){
                    const auto centerNow=radialPoint(0.,0.);
                    const bool same=std::hypot(centerNow.x()-centerTap.x(),centerNow.y()-centerTap.y())<.5;
                    if(!same)std::fprintf(stderr,"Radial navigation moved the wheel\n");
                    return same;
                };
                auto navigationGesture=[&](QPointF from,QPointF to,int startPage,int endPage){
                    event(QEvent::MouseButtonPress,from,Qt::LeftButton,Qt::LeftButton);
                    const bool unchanged=visible("radialQuickSettings")&&
                        radialPopup->property("page").toInt()==startPage&&canvas->tool()=="phenix.ink.pen";
                    if(from!=to)event(QEvent::MouseMove,to,Qt::NoButton,Qt::LeftButton);
                    event(QEvent::MouseButtonRelease,to,Qt::LeftButton,Qt::NoButton);
                    settle();
                    const bool ok=unchanged&&visible("radialQuickSettings")&&
                        radialPopup->property("page").toInt()==endPage&&canvas->tool()=="phenix.ink.pen"&&sameRadialAnchor();
                    if(!ok)std::fprintf(stderr,"Radial navigation committed early or on a mismatched release\n");
                    return ok;
                };
                // A gesture leaving its original navigation target must not
                // navigate; successful navigation only commits on release.
                if(!navigationGesture(centerTap,groupTap,0,0)||
                   !navigationGesture(centerTap,centerTap,0,1)||
                   !capture("qt-radial-tool-groups"))return 8;
                if(!navigationGesture(groupTap,centerTap,1,1)||
                   !navigationGesture(groupTap,groupTap,1,2)||
                   !capture("qt-radial-tool-family"))return 8;
                // Each center tap backs out precisely one level; exploring
                // the tree never activates a different tool.
                const auto pencilTap=radialPoint((pencilIndex+.5)*360./members.size(),115.);
                if(!navigationGesture(pencilTap,centerTap,2,2)||
                   !navigationGesture(centerTap,centerTap,2,1)||
                   !navigationGesture(centerTap,centerTap,1,0)||
                   !navigationGesture(centerTap,centerTap,0,1)||
                   !navigationGesture(groupTap,groupTap,1,2))return 8;
                event(QEvent::MouseButtonPress,pencilTap,Qt::LeftButton,Qt::LeftButton);
                const bool stillPen=canvas->tool()=="phenix.ink.pen"&&
                    visible("radialQuickSettings")&&radialPopup->property("page").toInt()==2;
                event(QEvent::MouseButtonRelease,pencilTap,Qt::LeftButton,Qt::NoButton);
                settle();
                if(!stillPen){std::fprintf(stderr,"Radial tool activated before release\n");return 8;}
                if(canvas->tool()!="phenix.ink.pencil"||visible("radialQuickSettings")){
                    std::fprintf(stderr,"Radial family selection failed\n");return 8;
                }
                if(!canvas->requestRadial({window->width()/2.,window->height()/2.})||
                   !capture("qt-radial-pencil-settings")||!visible("radialQuickSettings")||
                   radialPopup->property("page").toInt()!=0||
                   radialPopup->property("toolId").toString()!="phenix.ink.pencil"||
                   !invoke("radialQuickSettings","close"))return 8;
                // The original tap path remains covered above. A center-out
                // flick previews a sector, commits only at release, and can
                // be canceled by returning to the center.
                canvas->setTool("phenix.ink.pen");settle();
                if(!canvas->requestRadial({window->width()/2.,window->height()/2.}))return 8;
                settle();
                if(!navigationGesture(centerTap,centerTap,0,1))return 8;
                event(QEvent::MouseButtonPress,centerTap,Qt::LeftButton,Qt::LeftButton);
                event(QEvent::MouseMove,groupTap,Qt::NoButton,Qt::LeftButton);
                if(radialPopup->property("page").toInt()!=1||
                   radialPopup->property("flickTarget").toInt()!=groupIndex||
                   canvas->tool()!="phenix.ink.pen")return 8;
                event(QEvent::MouseMove,centerTap,Qt::NoButton,Qt::LeftButton);
                event(QEvent::MouseButtonRelease,centerTap,Qt::LeftButton,Qt::NoButton);
                settle();
                if(radialPopup->property("page").toInt()!=1||!sameRadialAnchor())return 8;
                if(!navigationGesture(centerTap,groupTap,1,2))return 8;
                event(QEvent::MouseButtonPress,centerTap,Qt::LeftButton,Qt::LeftButton);
                event(QEvent::MouseMove,pencilTap,Qt::NoButton,Qt::LeftButton);
                if(radialPopup->property("page").toInt()!=2||
                   radialPopup->property("flickTarget").toInt()!=pencilIndex||
                   canvas->tool()!="phenix.ink.pen")return 8;
                event(QEvent::MouseButtonRelease,pencilTap,Qt::LeftButton,Qt::NoButton);
                settle();
                if(canvas->tool()!="phenix.ink.pencil"||visible("radialQuickSettings")){
                    std::fprintf(stderr,"Radial flick selection failed\n");return 8;
                }
                if(visible("compactSettingsPanel")||visible("toolFamilyRail")||visible("toolSettingsPanel")){
                    std::fprintf(stderr,"Radial tool selection opened the closed dock\n");return 8;
                }
                canvas->setTool("phenix.ink.pen");
                if(!canvas->setParameter("phenix.ink.pen","width",beforeRadialWidth))return 8;
                settle();
                if(visible("compactSettingsPanel")||visible("toolFamilyRail")||visible("toolSettingsPanel")||
                   !pointerHold("dockTool-phenix.ink.pen")||!visible("compactSettingsPanel")||
                   visible("toolFamilyRail")||visible("toolSettingsPanel")||canvas->tool()!="phenix.ink.pen"){
                    std::fprintf(stderr,"Could not restore compact pen dock after radial test\n");return 8;
                }
                if(!capture("qt-tablet-side-dock"))return 8;
                auto *compactRail=qobject_cast<QQuickItem*>(findUi("compactSettingsPanel"));
                auto *toolButton=qobject_cast<QQuickItem*>(findUi("dockTool-phenix.ink.pen"));
                auto *sizeSlider=qobject_cast<QQuickItem*>(findUi("direct-width"));
                if(!compactRail||!toolButton||!sizeSlider||
                   compactRail->width()>56||toolButton->width()!=48||sizeSlider->width()!=48||
                   !toolButton->property("hasVariants").toBool()){
                    std::fprintf(stderr,"Compact rail exceeds single-column width or variant indicator missing (rail %.1f, tool %.1f, slider %.1f, variants %d)\n",
                        compactRail?double(compactRail->width()):-1.,toolButton?double(toolButton->width()):-1.,
                        sizeSlider?double(sizeSlider->width()):-1.,int(toolButton&&toolButton->property("hasVariants").toBool()));return 8;
                }
                auto *palette=qobject_cast<QQuickItem*>(findUi("quickPaletteSection"));
                auto *colorButton=qobject_cast<QQuickItem*>(findUi("quick-color"));
                auto *dockItem=qobject_cast<QQuickItem*>(findUi("anchoredDock"));
                const auto isDescendant=[](QQuickItem *child,QQuickItem *parent){
                    for(auto *item=child;item;item=item->parentItem())if(item==parent)return true;
                    return false;
                };
                if(!palette||!colorButton||!palette->isVisible()||palette->width()>56||
                   !isDescendant(palette,compactRail)||isDescendant(toolButton,compactRail)){
                    std::fprintf(stderr,"Palette must belong to the tool-specific quick rail, not the main toolbar\n");return 8;
                }
                if(!dockItem||std::abs(dockItem->height()-window->height())>1.||
                   std::abs(dockItem->y())>1.||std::abs(dockItem->x())>1.){
                    std::fprintf(stderr,"Side dock chrome must reach the viewport edges\n");return 8;
                }
                if(toolButton->property("toolColorHex").toString()!=colorHex(value("color"))){
                    std::fprintf(stderr,"Dock indicator must reflect tool color\n");return 8;
                }
                auto *swatchScroll=qobject_cast<QQuickItem*>(findUi("quickSwatchScroll"));
                if(!swatchScroll||!palette||swatchScroll->height()<48||
                   std::abs(swatchScroll->height()+48+5-palette->height())>8){
                    std::fprintf(stderr,"Palette must fill the remaining quick lane\n");return 8;
                }
                auto previewReady=[&](const char *name){
                    QElapsedTimer deadline;deadline.start();
                    do{
                        settle();
                        auto *track=findUi(name);
                        if(track&&track->property("renderedPreview").toBool()&&
                           track->property("renderedSignature")==track->property("signature"))return true;
                    }while(deadline.elapsed()<5000);
                    std::fprintf(stderr,"Brush parameter track missing latest rendered preview: %s\n",name);return false;
                };
                QVariant previewPriority;
                if(!QMetaObject::invokeMethod(window,"previewPrioritySelfTest",Qt::DirectConnection,Q_RETURN_ARG(QVariant,previewPriority))||
                   !previewPriority.toBool()){
                    std::fprintf(stderr,"Live reference preview must outrank optional help sweeps\n");return 8;
                }
                if(!previewReady("compact-live-stroke"))return 8;
                auto semanticTrack=[&](const char *name,const char *style){
                    auto *track=findUi(name);
                    return track&&track->property("style").toString()==style;
                };
                if(!semanticTrack("direct-preview-width","width")||!semanticTrack("direct-preview-opacity","opacity"))return 8;
                if(!capture("qt-tablet-semantic-rail")||!capture("qt-tablet-dock-palette"))return 8;
                auto *direct=findUi("direct-opacity");
                if(!direct)return 8;
                // Simulate an input burst without delivering a display tick.
                // Intermediate values must not run native transactions.
                const auto opacityBeforeBurst=value("opacity");
                for(int i=0;i<100;++i){
                    if(!direct->setProperty("value",double(i)/100.)||
                       !QMetaObject::invokeMethod(direct,"moved",Qt::DirectConnection))return 8;
                }
                if(value("opacity")!=opacityBeforeBurst){
                    std::fprintf(stderr,"Slider burst applied unsampled intermediate values\n");return 8;
                }
                if(!direct->setProperty("value",(.75-.01)/(.99))||
                   !QMetaObject::invokeMethod(direct,"moved",Qt::DirectConnection))return 8;
                settle();
                if(std::abs(value("opacity").toDouble()-.75)>0.00001||!previewReady("compact-live-stroke"))return 8;
                std::fprintf(stderr,"Latest-value slider burst and preview: PASS\n");
                if(!invoke("direct-color-2","clicked")||!checkValue("color",QVariantList{185,45,45}))return 8;
                auto *selectedSwatch=findUi("direct-color-2");
                auto *otherSwatch=findUi("direct-color-1");
                if(!selectedSwatch||!otherSwatch||!selectedSwatch->property("selected").toBool()||
                   otherSwatch->property("selected").toBool())return 8;
                if(!canvas->shellDeferredParameter()||!capture("qt-tablet-direct-adjustments")||
                   !capture("qt-tablet-semantic-rail-adjusted"))return 8;
                if(!visible("compactSettingsPanel")||findUi("compactSettingsToggle"))return 8;
                if(!invoke("fullSettingsToggle","clicked")||!visible("toolSettingsPanel")||
                   visible("compactSettingsPanel")||!canvas->isEnabled()||!canvas->secondaryInputExclusion()||
                   !capture("qt-tablet-full-settings"))return 8;
                auto checkSettingsWidth=[&](const char *label){
                    auto *panel=findUi("toolSettingsPanel");
                    if(!panel||!visible("toolSettingsPanel"))return false;
                    const double w=panel->property("width").toDouble();
                    const double preferred=panel->property("preferredPanelWidth").toDouble();
                    const double maximum=panel->property("maximumPanelWidth").toDouble();
                    auto *panelItem=qobject_cast<QQuickItem*>(panel);
                    auto *slot=qobject_cast<QQuickItem*>(findUi("dockSettingsContainer"));
                    if(!panelItem||!slot||panelItem->parentItem()!=slot||!isDescendant(slot,dockItem)||
                       std::abs(panelItem->width()-slot->width())>1.||std::abs(panelItem->height()-slot->height())>1.)return false;
                    const double x=panelItem->mapToScene(QPointF()).x();
                    const bool ok=w>0&&w<=340&&std::abs(w-std::min(preferred,maximum))<1
                        &&x>=0&&x+w<=window->width()+1&&w<=window->width()-24;
                    std::fprintf(stderr,"Settings width %s: %s (viewport %d, panel %.1f, preferred %.1f, cap %.1f)\n",
                        label,ok?"PASS":"FAIL",window->width(),w,preferred,maximum);
                    return ok;
                };
                if(!checkSettingsWidth("tablet 1280")||!previewReady("full-live-stroke")||
                   !semanticTrack("preview-track-width","width")||!semanticTrack("preview-track-opacity","opacity")||findUi("full-value-flow")||
                   !capture("qt-contextual-ink-sliders"))return 8;
                auto *widthTrack=findUi("preview-track-width");
                if(!widthTrack)return 8;
                const QString sampleBefore=findUi("full-live-stroke")->property("rendered").toString();
                const auto beforeValues=canvas->menu("phenix.ink.pen").value("panel").toMap().value("values").toMap();
                auto changedValues=beforeValues;changedValues.insert("opacity",.2);
                const auto previewWidth=qRound(widthTrack->property("width").toDouble());
                const auto previewHeight=qRound(widthTrack->property("height").toDouble());
                auto previewSource=[&](const QVariantMap &v){return canvas->parameterPreview("phenix.ink.pen","width",v,previewWidth,previewHeight).value("source").toString();};
                const auto widthActual=previewSource(beforeValues);
                const auto widthOther=previewSource(changedValues);
                changedValues=beforeValues;changedValues.insert("width",18.);
                if(widthActual.isEmpty()||sampleBefore.isEmpty()||widthOther.isEmpty()||widthOther==widthActual||
                   previewSource(changedValues)!=widthActual||
                   !checkValue("opacity",.75)){
                    std::fprintf(stderr,"Context-dependent preview cache or non-mutating settings invariant failed\n");return 8;
                }
                const auto liveSource=[&](const QVariantMap &v){return canvas->parameterPreview("phenix.ink.pen","",v,previewWidth,64).value("source").toString();};
                if(liveSource(beforeValues).isEmpty()||liveSource(changedValues)==liveSource(beforeValues))return 8;
                // A settings sample must stay ready and unchanged during zoom.
                auto *liveTrack=findUi("full-live-stroke");
                const auto signature=liveTrack->property("signature");
                const auto sampleScale=liveTrack->property("previewScale");
                const auto baseline=liveSource(beforeValues);
                const double initialScale=canvas->viewScale();
                for(double factor:{2.,2.,.5,.5}){
                    const double previous=canvas->viewScale();
                    if(!canvas->shellPreviewNavigation(factor)||canvas->viewScale()==previous)return 8;
                    // Bypass the cache to verify the underlying plugin context too.
                    canvas->shellClearParameterPreviews();
                    if(liveSource(beforeValues)!=baseline)return 8;
                    QCoreApplication::processEvents();
                    if(liveTrack->property("signature")!=signature||liveTrack->property("rendered").toString()!=sampleBefore||
                       liveTrack->property("previewScale")!=sampleScale||!liveTrack->property("renderedPreview").toBool())return 8;
                }
                if(std::abs(canvas->viewScale()-initialScale)>1e-8||!previewReady("full-live-stroke")||
                   liveTrack->property("rendered").toString()!=sampleBefore){
                    std::fprintf(stderr,"Settings preview changed during navigation\n");return 8;
                }
                std::fprintf(stderr,"Viewport-independent settings preview: PASS\n");
                // Inspect the actual renderer output rather than trusting
                // that a nonempty PNG means the normal ink is continuous.
                const auto sampleImage=QImage::fromData(QByteArray::fromBase64(liveSource(beforeValues).section(',',1).toLatin1()),"PNG");
                if(sampleImage.isNull())return 8;
                for(int x=sampleImage.width()/4;x<sampleImage.width()*3/4;++x){
                    bool covered=false;
                    for(int y=0;y<sampleImage.height();++y){
                        if(qAlpha(sampleImage.pixel(x,y))>16){covered=true;break;}
                    }
                    if(!covered){std::fprintf(stderr,"Normal pen reference has an empty column at %d\n",x);return 8;}
                }
                auto *opacitySlider=findUi("full-slider-opacity");
                if(!opacitySlider||!opacitySlider->setProperty("value",(.5-.01)/.99)||!invoke("full-slider-opacity","moved")||!checkValue("opacity",.5)||!previewReady("full-live-stroke"))return 8;
                if(findUi("full-live-stroke")->property("rendered").toString()==sampleBefore)return 8;
                if(!opacitySlider->setProperty("value",(.75-.01)/.99)||!invoke("full-slider-opacity","moved")||!checkValue("opacity",.75))return 8;
                if(!invoke("parameter-help-opacity","clicked")||!previewReady("help-preview-opacity")||
                   !capture("qt-opacity-visual-help"))return 8;
                if(!invoke("parameter-help-opacity","clicked"))return 8;
                auto *range=findUi("full-range-pressure_range");
                if(!range||!visible("full-range-pressure_range")||visible("full-slider-pressure_opacity"))return 8;
                auto pressure=range->property("first").value<QObject*>();
                if(!pressure||!pressure->setProperty("value",.3)||!QMetaObject::invokeMethod(pressure,"moved",Qt::DirectConnection))return 8;
                settle();
                const auto limits=value("pressure_range").toList();
                if(limits.size()!=2||std::abs(limits[0].toDouble()-.3)>1e-8||std::abs(limits[1].toDouble()-1.)>1e-8)return 8;
                if(!previewReady("full-live-stroke")||!capture("qt-pressure-effect-range"))return 8;
                if(!pressure->setProperty("value",0.)||!QMetaObject::invokeMethod(pressure,"moved",Qt::DirectConnection))return 8;
                if(!invoke("advancedSettingsHeading","clicked")||!visible("full-slider-pressure_opacity")||
                   !capture("qt-advanced-ink-settings"))return 8;
                auto *fullSwatch=qobject_cast<QQuickItem*>(findUi("full-swatch-color-0"));
                auto *fullPalette=qobject_cast<QQuickItem*>(findUi("full-palette-color"));
                if(!fullSwatch||!fullPalette||
                   std::abs(fullSwatch->mapToScene(QPointF()).y()-fullPalette->mapToScene(QPointF()).y())>1){
                    std::fprintf(stderr,"Full settings palette must fit on one row\n");return 8;
                }
                auto *settingsScroll=findUi("fullSettingsScroll");
                auto *scrollbar=qobject_cast<QQuickItem*>(findUi("inspectorScrollbar"));
                auto *scroll=qobject_cast<QQuickItem*>(settingsScroll);
                if(!scroll||!scrollbar||scrollbar->x()<scroll->width()-12){
                    std::fprintf(stderr,"Inspector scrollbar must occupy trailing gutter\n");return 8;
                }
                if(!settingsScroll||settingsScroll->property("height").toDouble()<=420){
                    std::fprintf(stderr,"Tablet inspector did not use available vertical space\n");return 8;
                }
                if(!invoke("advancedSettingsHeading","clicked")||visible("full-slider-pressure_opacity"))return 8;
                auto *inlineValue=qobject_cast<QQuickItem*>(findUi("full-input-opacity"));
                auto *inlineSlider=qobject_cast<QQuickItem*>(findUi("full-slider-opacity"));
                if(!inlineValue||!inlineSlider||
                   inlineValue->mapToScene(QPointF(0,inlineValue->height())).y()>inlineSlider->mapToScene(QPointF()).y()+1.||
                   inlineSlider->width()<inlineValue->width()*2.)return 8;
                if(!inlineValue->setProperty("text","60")||!invoke("full-input-opacity","accepted")||!checkValue("opacity",.6))return 8;
                if(!inlineValue->setProperty("text","75")||!invoke("full-input-opacity","accepted")||!checkValue("opacity",.75))return 8;
                auto *opacityLabel=findUi("full-value-opacity");
                if(!opacityLabel||opacityLabel->property("text").toString()!="75%")return 8;
                if(!invoke("full-swatch-color-3","clicked")||!checkValue("color",QVariantList{36,107,93})||!visible("toolSettingsPanel"))return 8;
                if(!invoke("full-value-opacity","clicked")||!visible("quickSettingsPopup")||
                   !visible("toolSettingsPanel")||!capture("qt-full-opacity-popup")||
                   !invoke("preset-opacity-2","clicked")||!checkValue("opacity",0.5)||!visible("toolSettingsPanel"))return 8;
                if(!invoke("full-palette-color","clicked")||!visible("quickSettingsPopup")||
                   !visible("toolSettingsPanel")||!capture("qt-full-color-palette")||
                   !invoke("preset-color-2","clicked")||!checkValue("color",QVariantList{185,45,45})||!visible("toolSettingsPanel"))return 8;
                if(!capture("qt-full-settings-applied"))return 8;
                if(findUi("full-value-flow"))return 8;
                if(!invoke("full-value-opacity","clicked"))return 8;
                auto *numericValue=findUi("quickNumericValue");
                if(!numericValue||numericValue->property("text").toString()!="50"||
                   !numericValue->setProperty("text","62.5")||
                   !invoke("quickNumericValue","accepted")||!checkValue("opacity",.625)||
                   !visible("toolSettingsPanel")||!capture("qt-full-precise-percent"))return 8;
                // Dismissing an uncommitted adjustment must restore the
                // actual setting even when the same popup opens again.
                if(!invoke("full-value-opacity","clicked"))return 8;
                numericValue=findUi("quickNumericValue");
                if(!numericValue||numericValue->property("text").toString()!="62.5"||
                   !numericValue->setProperty("text","20")||
                   !invoke("quickSettingsPopup","close")||!checkValue("opacity",.625)||
                   !invoke("full-value-opacity","clicked"))return 8;
                numericValue=findUi("quickNumericValue");
                if(!numericValue||numericValue->property("text").toString()!="62.5"||
                   !invoke("quickSettingsPopup","close")||
                   !capture("qt-full-settings-grouped"))return 8;
                window->resize(1920,1080);
                settle();
                if(!checkSettingsWidth("desktop 1920")||!capture("qt-desktop-full-settings-bounded"))return 8;
                window->resize(900,600);
                settle();
                if(!checkSettingsWidth("tablet 900")||!capture("qt-tablet-full-settings-bounded"))return 8;
                window->resize(1280,800);
                settle();
                // The shared dock palette is a reference into each tool's own settings.
                const auto penColor=value("color");
                const auto highlighterColor=canvas->menu("phenix.ink.highlighter").value("panel").toMap().value("values").toMap().value("color");
                if(highlighterColor!=initialHighlighterColor){
                    std::fprintf(stderr,"Editing the pen must not change highlighter color\n");return 8;
                }
                // Different tools remember independent settings density.
                canvas->setTool("phenix.ink.highlighter");
                settle();
                if(canvas->tool()!="phenix.ink.highlighter"||visible("toolSettingsPanel")||
                   !visible("compactSettingsPanel")||!capture("qt-tablet-highlighter-compact")){
                    std::fprintf(stderr,"Highlighter density restore failed: tool=%s full=%d compact=%d branch=%s direct=%d settings=%d\n",
                        qPrintable(canvas->tool()),int(visible("toolSettingsPanel")),int(visible("compactSettingsPanel")),
                        qPrintable(window->property("openDockBranch").toString()),int(window->property("directDockAccess").toBool()),
                        int(window->property("settingsVisible").toBool()));return 8;
                }
                if(window->property("activeColorHex").toString()!=colorHex(highlighterColor)||
                   !invoke("direct-color-1","clicked")||!checkValue("color",penColor)||
                   !capture("qt-tablet-highlighter-palette")){
                    std::fprintf(stderr,"Highlighter palette restore failed: expected=%s actual=%s\n",qPrintable(colorHex(highlighterColor)),qPrintable(window->property("activeColorHex").toString()));return 8;
                }
                canvas->setTool("phenix.ink.pen");
                settle();
                if(window->property("activeColorHex").toString()!=colorHex(penColor)||!checkValue("color",penColor))return 8;
                settle();
                if(!visible("toolSettingsPanel")||visible("compactSettingsPanel")||
                   !capture("qt-tablet-pen-restored-full"))return 8;
                if(!invoke("collapseFullSettings","clicked")||visible("toolSettingsPanel")||
                   !visible("compactSettingsPanel")||canvas->secondaryInputExclusion())return 8;
                canvas->setTool("phenix.ink.highlighter");
                settle();
                if(!invoke("fullSettingsToggle","clicked")||!visible("toolSettingsPanel"))return 8;
                canvas->setTool("phenix.ink.pen");
                settle();
                if(visible("toolSettingsPanel")||!visible("compactSettingsPanel"))return 8;
                canvas->setTool("phenix.ink.highlighter");
                settle();
                if(!visible("toolSettingsPanel")||!checkSettingsWidth("highlighter")||
                   !capture("qt-tablet-highlighter-full")||!invoke("collapseFullSettings","clicked"))return 8;
                canvas->setTool("phenix.ink.pen");
                settle();
                window->resize(800,1280);
                if(!capture("qt-tablet-portrait-shell"))return 8;
                if(!invoke("fullSettingsToggle","clicked")||!checkSettingsWidth("portrait tablet 800")||
                   !capture("qt-tablet-portrait-full-settings")||!invoke("collapseFullSettings","clicked"))return 8;
                // Creating a palette must not set a tool color.
                if(!invoke("quick-color","clicked")||!invoke("managePalettesButton","clicked")||!visible("paletteManager")){
                    std::fprintf(stderr,"Palette manager did not open after portrait inspector collapse\n");return 8;
                }
                auto *name=findUi("paletteNameField");
                if(!name||!name->setProperty("text","CI palette")||!invoke("createPaletteButton","clicked")||
                   window->property("activePaletteName").toString()!="CI palette"||!checkValue("color",penColor)){
                    std::fprintf(stderr,"Palette creation failed: active=%s\n",qPrintable(window->property("activePaletteName").toString()));return 8;
                }
                auto *managerBody=qobject_cast<QQuickItem*>(findUi("paletteManagerBody"));
                for(const auto *buttonName:{"createPaletteButton","duplicatePaletteButton","renamePaletteButton","paletteAddSwatch","paletteEditSwatch","paletteRemoveSwatch"}){
                    auto *item=qobject_cast<QQuickItem*>(findUi(buttonName));
                    if(!managerBody||!item||item->mapToItem(managerBody,QPointF(item->width(),0)).x()>managerBody->width()+1){
                        std::fprintf(stderr,"Palette control clipped horizontally: %s\n",buttonName);return 8;
                    }
                }
                if(!invoke("paletteAddSwatch","clicked")||!checkValue("color",penColor)||
                   !capture("qt-palette-manager")||!invoke("paletteManager","close")||
                   !invoke("quickSettingsPopup","close"))return 8;
                // Textured brushes use their actual deposition model in previews.
                canvas->setTool("phenix.ink.pencil");
                settle();
                if(!invoke("fullSettingsToggle","clicked")||!previewReady("full-live-stroke")||
                   !semanticTrack("preview-track-width","width")||!semanticTrack("preview-track-opacity","opacity")||!capture("qt-contextual-graphite-sliders"))return 8;
                auto *hardnessMarks=findUi("full-marks-hardness");
                auto *hardnessSlider=findUi("full-slider-hardness");
                if(!hardnessMarks||!visible("full-marks-hardness")||!hardnessSlider)return 8;
                if(!hardnessSlider->setProperty("value",.37)||!invoke("full-slider-hardness","moved"))return 8;
                const auto hardness=canvas->menu("phenix.ink.pencil").value("panel").toMap().value("values").toMap().value("hardness").toDouble();
                if(std::abs(hardness-.37)>1e-8||!previewReady("full-live-stroke")||!capture("qt-graphite-hardness-markers"))return 8;
                const auto graphiteValues=canvas->menu("phenix.ink.pencil").value("panel").toMap().value("values");
                const auto grain=canvas->parameterPreview("phenix.ink.pencil","grain",graphiteValues,192,40).value("source").toString();
                if(grain.isEmpty()||!grain.startsWith("data:image/png;base64,")||
                   !invoke("collapseFullSettings","clicked"))return 8;
                // The following assertions measure the side dock, not the
                // portrait bottom dock left over from the earlier test.
                window->resize(1280,800);
                settle();
                // Selection quick settings are independent, contributed icon choices.
                canvas->setTool("phenix.selection.select");
                settle();
                auto selectionValue=[&](const char *key){
                    return canvas->menu("phenix.selection.select").value("panel").toMap().value("values").toMap().value(key);
                };
                auto *statusStrip=qobject_cast<QQuickItem*>(findUi("interactionStatusStrip"));
                auto centeredStatus=[&](){
                    if(!statusStrip||!statusStrip->isVisible())return false;
                    const bool right=dockItem->x()>1.;
                    const double left=right?0.:dockItem->x()+dockItem->width();
                    const double end=right?dockItem->x():window->width();
                    return std::abs(statusStrip->x()+statusStrip->width()/2.-(left+end)/2.)<1.&&
                        std::abs(statusStrip->y())<1.&&
                        statusStrip->property("topLeftRadius").toDouble()==0.&&
                        statusStrip->property("topRightRadius").toDouble()==0.&&
                        statusStrip->property("radius").toDouble()>0.;
                };
                if(!centeredStatus()||
                   !QMetaObject::invokeMethod(window,"changeDockSide",Qt::DirectConnection))return 8;
                settle();
                if(!centeredStatus()||
                   !QMetaObject::invokeMethod(window,"changeDockSide",Qt::DirectConnection))return 8;
                settle();
                if(!centeredStatus()||dockItem->width()>120.||!visible("interactionStatusStrip")||
                   !invoke("fullSettingsToggle","clicked")||dockItem->width()>444.||
                   !visible("inspectorReadiness")||!capture("qt-selection-bounded-inspector")||
                   !invoke("collapseFullSettings","clicked")){
                    std::fprintf(stderr,"Selection side-dock invariant failed: width=%.1f\n",dockItem->width());return 8;
                }
                if(visible("quickPaletteSection")||!visible("quick-segments-strategy")||!visible("quick-segments-operation")||
                   !visible("quick-segments-contained")||!capture("qt-selection-new-rectangle")){
                    std::fprintf(stderr,"Selection segmented controls missing\n");return 8;
                }
                if(!invoke("quick-segment-strategy-1","clicked")||selectionValue("strategy").toString()!="lasso"||
                   !invoke("quick-segment-operation-1","clicked")||selectionValue("operation").toString()!="add"||
                   !invoke("quick-segment-contained-1","clicked")||!selectionValue("contained").toBool()||
                   !capture("qt-selection-add-contained-lasso"))return 8;
                if(!invoke("quick-segment-operation-2","clicked")||selectionValue("operation").toString()!="subtract"||
                   selectionValue("strategy").toString()!="lasso"||!selectionValue("contained").toBool()||
                   !capture("qt-selection-subtract-lasso")||
                   !invoke("quick-segment-operation-0","clicked")||selectionValue("operation").toString()!="new")return 8;
                for(const auto *choice:{"quick-segment-strategy-0","quick-segment-strategy-1","quick-segment-operation-0","quick-segment-operation-1","quick-segment-operation-2","quick-segment-contained-0","quick-segment-contained-1"}){
                    if(!visible(choice))return 8;
                }
                if(!invoke("quick-segment-strategy-0","clicked")||selectionValue("strategy").toString()!="rectangle"||
                   !capture("qt-selection-strategy-choices"))return 8;
                // Real settings panels use the contributed icon assets.
                for(const auto &entry:std::vector<std::pair<const char*,int>>{
                    {"phenix.geometry.circle-tool",3},{"phenix.geometry.rectangle-tool",3},
                    {"phenix.geometry.ellipse-tool",4},{"phenix.geometry.oval-tool",4},
                    {"phenix.geometry.construct.circle",3},{"phenix.geometry.construct.rectangle",3},
                    {"phenix.geometry.construct.ellipse",4},{"phenix.geometry.construct.oval",4}}){
                    canvas->setTool(entry.first);settle();
                    if(!visible("toolSettingsPanel")&&!invoke("fullSettingsToggle","clicked"))return 8;
                    if(!visible("constructionModeStrip"))return 8;
                    for(int i=0;i<entry.second;++i){
                        const auto name=QString("construction-glyph-%1").arg(i).toUtf8();
                        auto *glyph=findUi(name.constData());
                        // Image.Ready == 1. Check the actual image-provider
                        // output rather than just the existence of a button.
                        if(!glyph||glyph->property("status").toInt()!=1)return 8;
                    }
                    if(!capture(QString("qt-methods-")+entry.first))return 8;
                    if(!invoke("collapseFullSettings","clicked"))return 8;
                }
                for(const auto *tool:{"phenix.ink.eraser","phenix.selection.select","phenix.geometry.line-tool"}){
                    canvas->setTool(tool);settle();
                    if(!visible("toolSettingsPanel")&&!invoke("fullSettingsToggle","clicked"))return 8;
                    const char *key=QString(tool).contains("eraser")?"full-choice-grid-mode":QString(tool).contains("selection")?"full-choice-grid-strategy":"full-choice-grid-snap_property";
                    if(!visible(key)||!capture(QString("qt-mode-icons-")+tool)||!invoke("collapseFullSettings","clicked"))return 8;
                }
            }
        }
        return 0;
    }
    QQmlApplicationEngine engine;
    if(!loadShell(engine))return 1;
    auto *canvas=engine.rootObjects().first()->findChild<CanvasItem *>("canvasSurface");
    if(!canvas){std::fprintf(stderr,"Canvas surface missing\n");return 2;}
    if(!canvas->openDefault()) qWarning("Could not open default notebook");
#ifdef Q_OS_ANDROID
    installAndroidHoverBridge(canvas);
#endif
    return app.exec();
}
