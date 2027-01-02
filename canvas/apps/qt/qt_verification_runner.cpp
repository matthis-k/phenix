#include <QScopeGuard>
#include "canvas_item.h"
#include "media_frame_runtime.h"
#include "canvas_shell.h"
#include "textured_mesh_item.h"
#include "construction_icon_provider.h"
#include "system_appearance.h"
#include <QQuickStyle>
#include <QQmlEngine>
#include <QIcon>
#include <QJsonArray>
#include <QQmlError>
#include <QQmlExpression>
#include <QLibraryInfo>
#include <cstdio>
#include <QEventLoop>
#include <QTimer>
#include <QtMath>
#include <QPdfDocument>
#include <QPdfWriter>
#include <QMouseEvent>
#include <QStyleHints>
#include <QClipboard>
#include <QMimeData>
#include <QAccessible>
#include <qpa/qwindowsysteminterface.h>
#include <initializer_list>
#include <vector>
#include "construction_variant_verification.h"

#include "contact_accumulation.h"
#include "canvas_verification.h"

class TexturedMeshItem final : public QQuickItem {
public:
    explicit TexturedMeshItem(QQuickItem *parent=nullptr):QQuickItem(parent){setFlag(ItemHasContents,true);}
    bool appendPayload(const QByteArray &payload){
        auto *mesh=canvas_textured_mesh(payload.constData());
        if(!mesh)return false;
        size_t count=0;const auto *v=canvas_textured_vertices(mesh,&count);
        if(count>size_t(std::numeric_limits<int>::max()-vertices.size())){
            canvas_textured_free(mesh);return false;
        }
        const auto offset=vertices.size();
        vertices.resize(offset+qsizetype(count));
        if(count)std::memcpy(vertices.data()+offset,v,count*sizeof(CanvasTexturedVertex));
        canvas_textured_free(mesh);
        update();return true;
    }
protected:
    QSGNode *updatePaintNode(QSGNode *old,UpdatePaintNodeData *) override{
        static const QSGGeometry::Attribute attributes[]={
            QSGGeometry::Attribute::create(0,2,QSGGeometry::FloatType,true),
            QSGGeometry::Attribute::create(1,3,QSGGeometry::FloatType),
            QSGGeometry::Attribute::create(2,4,QSGGeometry::FloatType),
            QSGGeometry::Attribute::create(3,4,QSGGeometry::FloatType),
            QSGGeometry::Attribute::create(4,4,QSGGeometry::FloatType)
        };
        static const QSGGeometry::AttributeSet layout={5,sizeof(CanvasTexturedVertex),attributes};
        auto *node=static_cast<QSGGeometryNode *>(old);
        if(!node){
            node=new QSGGeometryNode;
            node->setGeometry(new QSGGeometry(layout,0));
            node->setFlag(QSGNode::OwnsGeometry);
            node->setMaterial(new TexturedMeshMaterial);
            node->setFlag(QSGNode::OwnsMaterial);
            node->geometry()->setDrawingMode(QSGGeometry::DrawTriangles);
        }
        node->geometry()->allocate(int(vertices.size()));
        if(!vertices.isEmpty())std::memcpy(node->geometry()->vertexData(),vertices.constData(),size_t(vertices.size())*sizeof(CanvasTexturedVertex));
        node->markDirty(QSGNode::DirtyGeometry);
        return node;
    }
private:
    QVector<CanvasTexturedVertex> vertices;
};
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
static MediaFrameRuntime *mediaRuntime(QQuickItem *item) {
    if (auto *found = item->findChild<MediaFrameRuntime *>("mediaFrameRuntime", Qt::FindDirectChildrenOnly)) return found;
    for (auto *child : item->childItems())
        if (auto *found = mediaRuntime(child)) return found;
    return nullptr;
}
std::optional<int> runCanvasVerification(const QStringList &args, SystemAppearance &appearance) {
    const int parityIndex=args.indexOf("--compare-contact-scenes");
    if(parityIndex>=0)return parityIndex+1<args.size()&&compareContactScenes(args.at(parityIndex+1))?0:9;
    if(args.contains("--contact-accumulation-probe")){
#ifndef Q_OS_ANDROID
        return accumulationProbe()?0:9;
#else
        std::fprintf(stderr,"Native accumulation probe requires desktop OpenGL\n");return 9;
#endif
    }
    const int largeIndex=args.indexOf("--large-canvas-bench");
    const int contactIndex=args.indexOf("--contact-scene-bench");
    const bool contactHistoryTest=args.contains("--contact-history-test");
    if(largeIndex>=0||contactIndex>=0||contactHistoryTest){
        const int benchmarkIndex=largeIndex>=0?largeIndex:contactIndex;
        if(!contactHistoryTest&&benchmarkIndex+1>=args.size())return 9;
        const auto mode=contactHistoryTest?QString("cpu"):args.at(benchmarkIndex+1);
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
        const auto output=qEnvironmentVariable("CANVAS_RENDER_ARTIFACT_DIR",contactHistoryTest?dir.path():QDir::currentPath());
        if(largeIndex>=0)return canvas->largeCanvasBench(dir.path(),output,mode=="gpu")?0:9;
        return canvas->contactSceneBench(dir.filePath("contact.canvas"),output,mode=="gpu",contactHistoryTest)?0:9;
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
    const bool paperTest=args.contains("--paper-test");
    const bool paletteTest=args.contains("--palette-test");
    const bool notebookTest=args.contains("--notebook-test");
    const bool notebookManagementTest=args.contains("--notebook-management-test");
    const bool menuTest=args.contains("--menus-test");
    const bool resourceTest=args.contains("--resources-test");
    const bool zoomUxTest=args.contains("--zoom-ux-test");
    const bool frameLayersTest=args.contains("--frame-layers-test");
    const bool liveViewportTest=args.contains("--live-viewports-test");
    const bool frameIndexTest=args.contains("--frames-index-test");
    const bool polishTest=args.contains("--tablet-ux-test")||zoomUxTest||frameLayersTest||frameIndexTest||liveViewportTest;
    const bool sidebarTest=args.contains("--sidebar-test");
    const bool themeTest=args.contains("--appearance-test");
    if(themeTest)appearance.setTestScheme(Qt::ColorScheme::Light);
    const bool shellTest=args.contains("--shell-test")||iconTest||paperTest||paletteTest||notebookTest||notebookManagementTest||menuTest||themeTest||sidebarTest||polishTest||resourceTest;
    const bool gallery=args.contains("--plugin-gallery");
    const int scenarioIndex=args.indexOf("--input-scenario");
    const bool scenario=scenarioIndex>=0 && scenarioIndex+1<args.size();
    const auto artifacts=qEnvironmentVariable("CANVAS_RENDER_ARTIFACT_DIR");
    if(args.contains("--video-poster-test")||args.contains("--diagram-test")||args.contains("--clipboard-test")||args.contains("--design-test")||args.contains("--mermaid-frame-test")||args.contains("--quick-inspector-test")){
        QTemporaryDir scratch;
        if(!scratch.isValid())return 8;
        QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,scratch.path());
        QSettings().setValue("ui/sidebarPins",QByteArray(R"(["phenix.ink.pen","phenix.diagram.edit"])"));
        QSettings().setValue("ui/namedPalettes","[]");
        appearance.setTestScheme(Qt::ColorScheme::Light);
        QQmlApplicationEngine engine;
        if(!loadShell(engine,appearance))return 8;
        auto *window=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
        auto *canvas=window?window->findChild<CanvasItem*>("canvasSurface"):nullptr;
        if(!canvas||!canvas->open(QUrl::fromLocalFile(scratch.filePath("diagram.canvas"))))return 8;
        window->resize(1160,760);
        const auto pause=[](int ms){QEventLoop loop;QTimer::singleShot(ms,&loop,&QEventLoop::quit);loop.exec();};
        const auto check=[](bool pass,const char *label){
            std::fprintf(stderr,"Diagram %s: %s\n",label,pass?"PASS":"FAIL");return pass;
        };
        const auto find=[&](auto &&self,QQuickItem *item,const QString &name)->QQuickItem*{
            if(item->objectName()==name&&item->isVisible())return item;
            for(auto *child:item->childItems())if(auto *result=self(self,child,name))return result;
            return nullptr;
        };
        const auto visual=[&](const QString &name){return find(find,window->contentItem(),name);};
        auto pointer=[&](QEvent::Type type,QPointF p,Qt::MouseButton button,Qt::MouseButtons buttons){
            static ulong time=2000;
            time+=type==QEvent::MouseButtonPress?600:24;
            QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                window,time,p,QPointF(window->mapToGlobal(p.toPoint())),buttons,button,type,Qt::NoModifier);
        };
        const auto gesture=[&](std::initializer_list<QPointF> points,int hold=0){
            if(!points.size())return;
            pointer(QEvent::MouseButtonPress,*points.begin(),Qt::LeftButton,Qt::LeftButton);
            if(hold)pause(hold);
            for(auto it=std::next(points.begin());it!=points.end();++it){
                pointer(QEvent::MouseMove,*it,Qt::NoButton,Qt::LeftButton);pause(22);
            }
            pointer(QEvent::MouseButtonRelease,*std::prev(points.end()),Qt::LeftButton,Qt::NoButton);
            pause(140);
        };
        const auto click=[&](const QString &name,int hold=0){
            auto *item=visual(name);
            if(!item){std::fprintf(stderr,"Diagram control missing: %s\n",qPrintable(name));return false;}
            const auto center=[&]{return item->mapToScene({item->width()/2.,item->height()/2.});};
            if(name.startsWith("toolRowAction-")){
                auto *scroll=visual("fullSettingsScroll");
                auto *view=scroll?qobject_cast<QQuickItem*>(scroll->property("contentItem").value<QObject*>()):nullptr;
                if(view){
                    const auto point=view->mapFromScene(center());
                    if(!view->contains(point)){
                        const auto y=view->property("contentY").toDouble();
                        const auto max=std::max(0.,view->property("contentHeight").toDouble()-view->height());
                        view->setProperty("contentY",std::clamp(y+point.y()-view->height()/2.,0.,max));
                        pause(100);
                    }
                }
            }
            gesture({center()},hold);
            return true;
        };
        const auto shot=[&](const QString &name){
            // A capture checkpoint is also a UI settle point. CI should
            // replay the same timing even when it does not save images.
            pause(200);
            if(artifacts.isEmpty())return true;
            QDir().mkpath(artifacts);
            return window->grabWindow().save(QDir(artifacts).filePath(name+".png"));
        };
        if(const auto i=args.indexOf("--video-poster-test");i>=0){
            if(i+1>=args.size())return 8;
            const auto file=QFileInfo(args.at(i+1)).absoluteFilePath().toUtf8();
            pause(150);
            const auto result=canvas_detail::pluginRequest("media.playback.create",{{"source_path",QString::fromUtf8(file)},
                {"kind","video"},{"mime","video/mp4"},{"label","Poster preview"},{"rect",QVariantList{365,138,430,292}}});
            if(!check(result.value("ok").toBool(),"seed a local video fixture")){qWarning()<<result;return 8;}
            canvas->extensionDocumentChanged();
            const auto posterReady=[&]{
                for(int attempt=0;attempt<65;++attempt){
                    const auto *poster=visual("multimedia-video-poster");
                    if(poster&&poster->property("status").toInt()==1){
                        const auto source=poster->property("source").toUrl();
                        return source.isLocalFile()&&!QImage(source.toLocalFile()).isNull();
                    }
                    pause(85);
                }
                return false;
            };
            if(!check(posterReady(),"a real local video decodes a still in the card without a click"))return 8;
            const auto *card=visual("multimedia-frame-view");
            if(!check(card&&card->property("localUrl").toUrl().isEmpty()&&visual("multimedia-thumbnail-action")&&
                      !visual("multimedia-activate")&&!visual("multimedia-play-toggle"),"the still does not start playback or acquire its lease"))return 8;
            if(!shot("Video - still on insert")||!canvas->save()||
               !canvas->open(QUrl::fromLocalFile(scratch.filePath("diagram.canvas"))))return 8;
            if(!check(posterReady(),"a saved local video previews again on reopen without pressing Play"))return 8;
            if(!click("multimedia-thumbnail-action"))return 8;
            for(int attempt=0;attempt<30&&!visual("multimedia-play-toggle");++attempt)pause(85);
            if(!check(visual("multimedia-play-toggle")&&!visual("multimedia-thumbnail-action"),
                      "tapping the thumbnail opens real playback controls"))return 8;
            return 0;
        }
        const QString pen="phenix.ink.pen",diagram="phenix.diagram.edit";
        if(args.contains("--quick-inspector-test")){
            const QString wire="phenix.wireframe.edit";
            const QString kind="phenix.wireframe.screen";
            const auto payload=[&]{
                return canvas->frameRows(kind).value(0).toMap().value("payload").toMap();
            };
            const auto component=[&](int i){
                return payload().value("root").toMap().value("children").toList().value(i).toMap();
            };
            const auto radius=[](const QVariantMap &node){return node.value("style").toMap().value("radius").toDouble();};
            const auto enter=[&](const QString &field,const QString &value){
                auto *found=visual("selectionProperty-"+field);
                if(!found){qWarning()<<"Missing selection property"<<field;return false;}
                found->forceActiveFocus();
                if(!found->setProperty("text",value))return false;
                QKeyEvent press(QEvent::KeyPress,Qt::Key_Return,Qt::NoModifier);
                QKeyEvent release(QEvent::KeyRelease,Qt::Key_Return,Qt::NoModifier);
                QCoreApplication::sendEvent(window,&press);
                QCoreApplication::sendEvent(window,&release);
                pause(160);return true;
            };
            canvas->setTool(wire);pause(160);
            gesture({{450,125},{620,275},{785,425},{950,590}});
            const auto inspectorReady = [&] { return visual("selectionProperty-corners") != nullptr; };
            for (int attempt = 0; attempt < 30 && !inspectorReady(); ++attempt) pause(20);
            const int screenCount = canvas->frameRows(kind).size();
            if (!check(screenCount == 1 && inspectorReady(), "drawing a screen opens its Quick Settings sidebar")) {
                qWarning() << "screens" << screenCount << "tool" << canvas->tool()
                           << "sidebar available" << window->property("inspectorAvailable")
                           << "selection" << window->property("inspectorSelection")
                           << "sidebar span" << window->property("sidebarSpan")
                           << "shown" << window->property("inspectorShown");
                if (auto *panel=window->findChild<QQuickItem*>("toolSettingsPanel")) {
                    QQmlExpression state(qmlContext(panel), panel, QStringLiteral(
                        "JSON.stringify({tool:toolId,opened:opened,contextual:contextual,keys:inlineKeys,"
                        "actions:rowActions.length,menuActions:menuData.rows_panel?.actions?.length,visible:visible})"));
                    qWarning() << "settings panel" << state.evaluate().toString();
                }
                return 8;
            }
            if(!enter("corners","18")||!check(radius(payload().value("root").toMap())==18.,
                      "inline radius edits the current screen"))return 8;
            if(!click("toolRowAction-Add button")||!check(visual("selectionProperty-label")&&component(0).value("kind")=="button",
                      "a new component is immediately selected in the same sidebar"))return 8;
            if(!enter("label","Save draft")||!enter("corners","12")||
                !check(component(0).value("label")=="Save draft"&&radius(component(0))==12.,
                       "inline edits reach only the button"))return 8;
            if(!click("toolRowAction-Add slider")||!check(component(1).value("kind")=="slider"&&radius(component(1))==0.&&
                    inspectorReady()&&visual("selectionProperty-corners")->property("text").toString()=="0",
                    "a new slider gets its own values, not the button's radius"))return 8;
            const auto row=canvas->frameRows(kind).value(0).toMap();
            const auto stale=canvas->actionResult(wire,QVariantMap{
                {"action","corners"},{"id",QVariant::fromValue(row.value("id").toString().toULongLong())},
                {"path",QVariantList{0}},{"selection_only",true},{"value","30"}});
            if(!check(!stale.value("ok").toBool()&&radius(component(0))==12.,
                      "a stale edit is rejected after changing selection"))return 8;
            gesture({{490,156}});
            auto *corners=visual("selectionProperty-corners");
            if(!check(corners&&corners->property("text").toString()=="12",
                      "tapping the button restores its own settings"))return 8;
            if(!shot("Quick Settings - selected button"))return 8;
            return 0;
        }
        if(args.contains("--design-test")||args.contains("--mermaid-frame-test")){
            const QString wire="phenix.wireframe.edit";
            const QString wireType="phenix.wireframe.screen";
            const QString diagramType="phenix.diagram.mermaid-frame";
            const auto one=[&](const QString &type){return canvas->frameRows(type).value(0).toMap();};
            const auto content=[&](const QString &type){return one(type).value("payload").toMap();};
            const auto act=[&](const QString &tool,const QVariantMap &input){
                auto result=canvas->actionResult(tool,input);
                if(!result.value("ok").toBool())qWarning()<<result;
                pause(160);return result.value("ok").toBool();
            };
            if(args.contains("--design-test")){
            canvas->setTool(wire);pause(160);
            if(!act(wire,{{"action","demo"},{"at",QVariantList{370.,105.}}})||
               !check(content(wireType).value("width").toDouble()==560.,"wireframe preset"))return 8;
            const auto wi=one(wireType).value("id").toString().toULongLong();
            const auto style=[&](QVariantList path,QString action,QString value){
                return act(wire,{{"id",QVariant::fromValue(wi)},{"path",path},{"action",action},{"value",value}});
            };
            for(const auto &[op,value]:std::initializer_list<std::pair<QString,QString>>{
                    {"corners","22"},{"fill","#F3F4FF"},{"border","#929BBC"}})
                if(!style({},op,value))return 8;
            for(const auto &path:QList<QVariantList>{{1,0},{1,1}}){
                if(!style(path,"corners","13")||!style(path,"fill","#FFFFFF")||
                   !style(path,"border","#BCC5DC")||!style(path,"margin","0, 3"))return 8;
            }
            if(!style({1,0,2},"corners","12")||!style({1,0,2},"fill","#395AA6")||
                !style({1,0,2},"text_color","#FFFFFF"))return 8;
            if(!shot("Wireframe - tablet width"))return 8;
            gesture({{930,345},{880,345},{820,345},{770,345},{730,345}});
            if(!check(std::abs(content(wireType).value("width").toDouble()-360.)<2.,
                "native resize handle reflows the screen at 360 px"))return 8;
            if(!shot("Wireframe - phone width"))return 8;
            canvas->undo();pause(160);
            if(!check(content(wireType).value("width").toDouble()==560.,"undo restores wireframe width"))return 8;
            if(!act(wire,{{"id",QVariant::fromValue(wi)},{"action","select"},{"path",QVariantList{}}}))return 8;
            const auto inspector=canvas_detail::object(canvas_menu(wire.toUtf8().constData()));
            if(!check(inspector.value("rows_panel").toObject().value("actions").toArray().size()>3,
                      "selected wireframe exposes styling and export controls"))return 8;
            QQmlExpression openWireSettings(qmlContext(window),window,"openSettings({id:'phenix.wireframe.edit'})");
            openWireSettings.evaluate();pause(250);
            if(openWireSettings.hasError())qWarning()<<openWireSettings.error();
            if(!click("toolRowAction-Copy design spec")||!click("rowActionCopy"))return 8;
            const auto spec=QJsonDocument::fromJson(QGuiApplication::clipboard()->text().toUtf8()).object();
            if(!check(spec.value("format").toString()=="phenix.canvas.wireframe-handoff"&&
                      spec.value("screen").toObject().value("root").toObject().value("style").toObject().value("radius").toDouble()==22.&&
                      spec.value("resolved_layout").toObject().value("elements").toArray().size()>6,
                      "clipboard export contains styled components and resolved bounds"))return 8;
            if(!artifacts.isEmpty()){
                QFile output(QDir(artifacts).filePath("Wireframe - design spec.json"));
                if(!output.open(QIODevice::WriteOnly)||output.write(QJsonDocument(spec).toJson())<0)return 8;
            }
            if(!click("rowActionClose"))return 8;
            QQmlExpression closeWireSettings(qmlContext(window),window,"resizeSidebar(0)");
            closeWireSettings.evaluate();pause(170);
            const QString figma=QString::fromUtf8(R"fig({"type":"FRAME","name":"Settings from Figma","layoutMode":"VERTICAL",
                "width":320,"height":480,"paddingTop":16,"paddingLeft":16,"paddingRight":16,"itemSpacing":10,
                "children":[{"type":"TEXT","characters":"Preferences"},{"type":"INSTANCE","name":"Slider / Brightness","layoutSizingHorizontal":"FILL"}]})fig");
            if(!act(wire,{{"action","import_figma"},{"source",figma},{"at",QVariantList{75.,105.}}})||
               !check(canvas->frameRows(wireType).size()==2,"Figma Auto Layout JSON creates a second editable screen"))return 8;
            }
            if(!canvas->open(QUrl::fromLocalFile(scratch.filePath("frame.canvas"))))return 8;
            canvas->setTool(pen);pause(160);
            const QString original="flowchart LR\n%% keep this comment\nA[Start] --> B[Next]\n";
            if(!act(diagram,{{"action","frame_create"},{"source",original},{"screen",QVariantMap{{"x",345.},{"y",160.}}}})||
               !check(content(diagramType).value("source").toString()==original,"Mermaid frame preserves source"))return 8;
            const auto graphPainted=[&]{
                const QImage actual=window->grabWindow();
                if(actual.isNull())return false;
                int shaded=0;
                for(int y=215;y<475;++y)for(int x=365;x<855;++x){
                    const auto c=actual.pixelColor(x,y);
                    if(c.blue()>c.red()+5&&c.red()<175)++shaded;
                }
                std::fprintf(stderr,"Mermaid pixels: %d; Canvas error: %s\n",shaded,qPrintable(canvas->error()));
                return shaded>150;
            };
            const auto rendered=canvas_detail::object(canvas_scene(pen.toUtf8().constData())).value("groups").toArray();
            if(!check(rendered.size()>=2,"Mermaid object has native paint groups"))return 8;
            if(!shot("Mermaid - diagram view")||!check(graphPainted(),"initial Diagram tab has visible node and edge pixels")){
                QImage direct(window->size(),QImage::Format_ARGB32_Premultiplied);
                direct.fill(canvas->fillColor());
                {QPainter draw(&direct);canvas->paint(&draw);}
                if(!artifacts.isEmpty())direct.save(QDir(artifacts).filePath("Mermaid - direct paint debug.png"));
                return 8;
            }
            if(!click("mermaidFrameEditLabels")||!click("mermaidLabelTarget-0"))return 8;
            auto *label=visual("mermaidNodeLabel");
            if(!label||!label->setProperty("text",QString("Review"))||!click("mermaidLabelApply")||
                !check(content(diagramType).value("source").toString().contains("Review"),"visual label edit updates Mermaid source"))return 8;
            const auto editedSource=content(diagramType).value("source").toString();
            if(!shot("Mermaid - edited diagram")||!click("mermaidFrameSourceTab"))return 8;
            auto *editor=visual("mermaidFrameSource");
            if(!editor)return 8;
            editor->forceActiveFocus();
            editor->setProperty("text",QString("flowchart LR\nA[unterminated"));
            pause(100);
            if(!click("mermaidFrameApply")||!visual("mermaidFrameError")||
               !check(content(diagramType).value("source").toString()==editedSource,"invalid source keeps the last good diagram"))return 8;
            editor->forceActiveFocus();
            const QString updated="classDiagram\nA <|-- B\n";
            editor->setProperty("text",updated);pause(100);
            const auto viewBeforePan=canvas->extensionView();
            auto viewAway=viewBeforePan;
            viewAway.insert("offset",QJsonObject{{"x",-9000},{"y",0}});
            auto setView=[&](const QJsonObject &view){
                const auto json=QJsonDocument(view).toJson(QJsonDocument::Compact);
                if(!canvas_view(json.constData()))return false;
                canvas->extensionViewChanged();pause(220);return true;
            };
            if(!setView(viewAway)||!check(!visual("mermaidFrameSource"),"offscreen Mermaid frame releases its UI")||
               !setView(viewBeforePan))return 8;
            editor=visual("mermaidFrameSource");
            if(!check(editor&&editor->property("visible").toBool()&&editor->property("text").toString()==updated&&
                      content(diagramType).value("source").toString()==editedSource,
                      "panning away and back preserves an unapplied draft without committing it"))return 8;
            if(!click("mermaidFrameApply")||!check(content(diagramType).value("source").toString()==updated,
                "Apply updates the native graph from the source editor"))return 8;
            if(!shot("Mermaid - source view")||!click("mermaidFrameDiagramTab")||!check(graphPainted(),"source edit repaints the diagram")||!shot("Mermaid - updated diagram"))return 8;
            return 0;
        }
        if(args.contains("--diagram-test")){
        bool finished=false;
        const auto evidence=qScopeGuard([&]{
            if(!finished&&!artifacts.isEmpty())
                window->grabWindow().save(QDir(artifacts).filePath("Diagram - first failure.png"));
        });
        const auto group=[&](int id)->QJsonObject{
            auto groups=canvas_detail::object(canvas_scene(diagram.toUtf8().constData())).value("groups").toArray();
            for(auto item:groups)if(item.toObject().value("object").toInt(-1)==id)return item.toObject();
            return {};
        };
        pause(280);
        if(!check(click("dockTool-"+diagram)&&canvas->tool()==diagram,"one tap opens Diagram mode"))return 8;
        gesture({{350,237},{480,319},{570,375}});
        gesture({{725,260},{820,345},{935,397}});
        gesture({{570,306},{650,318},{725,329}});
        if(!click("dockTool-"+pen))return 8;
        // A handwritten 'OK' in the first node, a check in the second and a
        // separate underline. The underline remains on the page.
        gesture({{405,292},{394,296},{391,307},{394,320},{402,324},{415,319},{419,306},{414,294},{405,292}});
        gesture({{434,290},{434,306},{435,323}});
        gesture({{452,290},{435,306},{453,323}});
        gesture({{804,325},{819,338},{845,313}});
        gesture({{368,428},{389,426},{414,423},{443,424}});
        if(!click("dockTool-"+diagram)||!shot("Diagram - before moving"))return 8;
        gesture({{475,340},{497,415},{536,480}});
        if(!check(shot("Diagram - handwriting moves with the node"),"native draw, connect and move frame"))return 8;
        const auto oldInk=group(4),oldConnector=group(3);
        const auto width=[](const QJsonObject &item){const auto b=item.value("bounds").toArray();return b.size()==4?b[2].toDouble()-b[0].toDouble():0.;};
        const auto oldWidth=width(group(1));
        gesture({{631,515},{648,539},{679,559}});
        if(!check(oldWidth>0.&&width(group(1))>oldWidth+40.&&group(4)==oldInk&&group(3)!=oldConnector,
                "dragging the corner resizes the frame and reroutes the connector without stretching ink"))return 8;
        if(!shot("Diagram - resized by corner"))return 8;
        // The row controls are the real inspector, including the actual text prompt and clipboard.
        if(!dragSidebarTo(window,"full",pointer))return 8;
        gesture({{825,283}});
        if(!click("toolRowAction-Edit node label"))return 8;
        auto *label=visual("rowActionLineInput");
        if(!label||!label->setProperty("text","Checked")||!click("rowActionApply"))return 8;
        pause(280);
        gesture({{520,432}});
        if(!click("toolRowAction-Edit node label"))return 8;
        label=visual("rowActionLineInput");
        if(label)std::fprintf(stderr,"Selected label is '%s'\n",qPrintable(label->property("text").toString()));
        if(!check(label&&label->property("text").toString().isEmpty()&&click("rowActionClose"),
                "label actions follow selection without reopening settings"))return 8;
        pause(280);
        if(!click("toolRowAction-Fit to content"))return 8;
        if(!check(width(group(1))<oldWidth-20.&&group(4)==oldInk,"fit to content snugs the frame around stationary handwriting"))return 8;
        if(!shot("Diagram - fit to handwriting"))return 8;
        if(!click("toolRowAction-Remove node"))return 8;
        if(!check(group(1).isEmpty()&&group(3).isEmpty()&&group(4).isEmpty()&&!group(2).isEmpty(),
                "removing a node removes its own ink and arrows, not the other node"))return 8;
        canvas->undo();pause(200);
        if(!check(!group(1).isEmpty()&&group(4)==oldInk,"undo restores the editable group"))return 8;
        if(!click("toolRowAction-Import Mermaid"))return 8;
        auto *area=visual("rowActionMultilineInput");
        if(!check(area&&area->setProperty("text",QString("flowchart LR\n A --> B\n click A invalid")),"the import dialog accepts multiline input"))return 8;
        if(!click("rowActionApply"))return 8;
        auto *errorLabel=visual("rowActionError");
        if(!check(errorLabel&&errorLabel->property("text").toString().contains("3")&&visual("rowActionMultilineInput"),
                "invalid source shows a line-specific error without dismissing the dialog"))return 8;
        area=visual("rowActionMultilineInput");
        if(!area||!area->setProperty("text",QString::fromUtf8(R"mermaid(flowchart LR
 A["Sketch"] --> B{"Ready?"}
 B -->|"Yes"| C("Ship")
 B -->|"Not yet"| D["Revise"]
)mermaid")))return 8;
        if(!click("rowActionApply"))return 8;
        pause(280);
        if(auto *error=visual("rowActionError"))std::fprintf(stderr,"Import response: %s\n",qPrintable(error->property("text").toString()));
        auto *dialog=window->findChild<QObject*>("rowActionDialog");
        if(!check(dialog&&!dialog->property("opened").toBool(),"valid Mermaid creates editable diagram objects"))return 8;
        if(!click("toolRowAction-Export Mermaid")||!click("rowActionCopy"))return 8;
        const auto copied=QGuiApplication::clipboard()->text();
        if(!check(copied.contains("Checked")&&copied.contains("Ready?")&&copied.contains("Not yet")&&copied.contains("Ship")&&copied.count("-->")==4,
                "copies both the pen-built and source-imported graph to the clipboard"))return 8;
        if(!check(shot("Diagram - copy Mermaid"),"capture Mermaid export dialog")||
           !check(click("rowActionClose")&&!dialog->property("opened").toBool(),"close Mermaid export dialog"))return 8;
        // A closing popup stops being opened before its modal blocker exits.
        for(int i=0;i<20&&dialog->property("visible").toBool();++i)pause(25);
        if(!check(!dialog->property("visible").toBool(),"wait for export dialog to release modal input")||
           !check(dragSidebarTo(window,"quick",pointer),"drag full Diagram inspector to Quick Settings"))return 8;
        QQmlExpression collapse(qmlContext(window),window,"resizeSidebar(0)");
        collapse.evaluate();
        if(!shot("Diagram - imported flowchart"))return 8;
        if(!artifacts.isEmpty()){
            const auto dst=QDir(artifacts).filePath("Phenix Canvas - Diagram demo.canvas");
            QFile::remove(dst);
            if(!canvas->save()||!QFile::copy(scratch.filePath("diagram.canvas"),dst))return 8;
        }
        auto fresh=[&](const QString& name){
            if(!canvas->open(QUrl::fromLocalFile(scratch.filePath(name+".canvas"))))return false;
            pause(250);
            return click("dockTool-"+diagram)&&dragSidebarTo(window,"full",pointer);
        };
        auto paste=[&](const QString& source){
            if(!click("toolRowAction-Import Mermaid"))return false;
            auto *input=visual("rowActionMultilineInput");
            if(!input||!input->setProperty("text",source)||!click("rowActionApply"))return false;
            pause(280);
            if(auto *error=visual("rowActionError"))std::fprintf(stderr,"Typed import: %s\n",qPrintable(error->property("text").toString()));
            return !dialog->property("opened").toBool();
        };
        auto copySource=[&]{
            if(!click("toolRowAction-Export Mermaid")||!click("rowActionCopy"))return QString();
            auto text=QGuiApplication::clipboard()->text();
            click("rowActionClose");pause(280);
            return text;
        };
        if(!fresh("classes")||!paste(QString::fromUtf8(R"mermaid(classDiagram
 direction LR
 class Cart {
   +String id
   +add(Item)
 }
 class Item {
   +String name
   +price()
 }
 Cart "1" *-- "0..*" Item : contains
)mermaid")))return 8;
        gesture({{448,147}});
        if(!click("toolRowAction-Edit class members"))return 8;
        auto *members=visual("rowActionMultilineInput");
        if(!members||!members->setProperty("text",QString("+String id\n+add(Item)\n+total()"))||!click("rowActionApply"))return 8;
        pause(280);
        if(!check(group(1).value("paths").toArray().size()>=7,
                "every edited class member has a rendered row"))return 8;
        const auto classSource=copySource();
        if(!check(classSource.startsWith("classDiagram")&&classSource.contains("total()")&&classSource.contains("0..*")&&
                  (classSource.contains("*--")||classSource.contains("--*")),
                  "UML class members remain editable and export with composition and multiplicity"))return 8;
        if(!shot("Diagram - editable UML classes"))return 8;
        if(!fresh("states")||!paste(QString::fromUtf8(R"mermaid(stateDiagram-v2
 direction TB
 [*] --> Draft
 Draft --> Review : Submit
 Review --> Draft : Revise
 Review --> [*] : Approve
)mermaid")))return 8;
        const auto stateSource=copySource();
        if(!check(stateSource.startsWith("stateDiagram-v2")&&stateSource.count("[*]")==2&&stateSource.contains("Approve")&&
                  stateSource.contains("Revise"),"state transitions and distinct start/end markers round-trip"))return 8;
        if(!shot("Diagram - editable state machine"))return 8;
            finished=true;
        return 0;
        }
        // Actual native long-press path and context controls, not a direct import.
        canvas->setTool(pen);
        pause(160);
        const QPointF pasteAt(570,280);
        QPointingDevice stylus("Clipboard test pen",9161,QInputDevice::DeviceType::Stylus,
            QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,1,1);
        ulong stamp=27000;
        const auto holdPaste=[&]{
            const auto scene=canvas->mapToScene(pasteAt);
            for(const auto type:{QEvent::TabletPress,QEvent::TabletRelease}){
                const bool down=type==QEvent::TabletPress;
                QTabletEvent event(type,&stylus,scene,window->mapToGlobal(scene),down?.45:0.,0,0,0.,0.,0,
                    Qt::NoModifier,Qt::LeftButton,down?Qt::LeftButton:Qt::NoButton);
                stamp+=down?40:720;event.setTimestamp(stamp);
                QCoreApplication::sendEvent(window,&event);
                pause(down?700:120);
            }
        };
        const auto row=[&](auto &&self,QQuickItem *item,const QString &label)->QQuickItem*{
            if(!item->isVisible())return nullptr;
            if(item->objectName()=="canvasContextAction"&&item->property("text").toString()==label)return item;
            for(auto *child:item->childItems())if(auto *result=self(self,child,label))return result;
            return nullptr;
        };
        const auto findChoice=[&](const QString &label){return row(row,window->contentItem(),label);};
        const auto choose=[&](const QString &label){
            auto *item=findChoice(label);
            if(!item)return false;
            gesture({item->mapToScene({item->width()/2.,item->height()/2.})});
            return true;
        };
        const auto sceneGroups=[&]{
            const auto payload=canvas_detail::object(canvas_scene(pen.toUtf8().constData())).value("groups").toArray();
            QJsonArray objects;
            for(const auto item:payload)
                if(item.toObject().value("object").toInt()>0)objects.append(item);
            return objects;
        };
        auto *touch=new QPointingDevice("Clipboard test touch",9162,QInputDevice::DeviceType::TouchScreen,
            QPointingDevice::PointerType::Finger,QInputDevice::Capability::Position,1,0,
            QString(),QPointingDeviceUniqueId(),QCoreApplication::instance());
        QWindowSystemInterface::registerInputDevice(touch);
        const auto contextClosed=[&]{
            const auto *bubble=window->findChild<QObject*>("canvasContextBubble");
            if(!bubble)return false;
            for(int i=0;i<50&&(bubble->property("visible").toBool()||!canvas->isEnabled());++i)pause(20);
            return !bubble->property("visible").toBool()&&canvas->isEnabled();
        };
        const auto holdTouch=[&]{
            if(!contextClosed()){
                std::fprintf(stderr,"Canvas touch target remains blocked after closing the context menu\n");
                return false;
            }
            for(const auto state:{QEventPoint::State::Pressed,QEventPoint::State::Released}){
                const auto scene=canvas->mapToScene(pasteAt);
                QWindowSystemInterface::TouchPoint contact;
                contact.id=1;contact.state=state;
                contact.area={QPointF(window->mapToGlobal(scene.toPoint()))-QPointF(5,5),QSizeF(10,10)};
                contact.normalPosition={scene.x()/window->width(),scene.y()/window->height()};
                contact.pressure=state==QEventPoint::State::Pressed?1.:0.;
                QWindowSystemInterface::handleTouchEvent<QWindowSystemInterface::SynchronousDelivery>(
                    window,stamp+=740,touch,{contact});
                pause(state==QEventPoint::State::Pressed?700:130);
            }
            return true;
        };
        const QString asDiagram="Paste as diagram",asText="Paste as text";
        const QString original="\x60\x60\x60mermaid\nflowchart LR\nA[Sketch] --> B[Review]\n\x60\x60\x60";
        auto *clipboard=QGuiApplication::clipboard();
        clipboard->clear();
        holdPaste();
        if(!check(!findChoice(asText)&&!findChoice(asDiagram),"empty clipboard offers no paste action"))return 8;
        // A stationary pen may make a dot when no menu is available.
        if(!sceneGroups().isEmpty())canvas->undo();
        clipboard->setText(original);
        holdPaste();
        if(!check(findChoice(asDiagram)&&findChoice(asText)&&sceneGroups().isEmpty(),
            "a stylus hold on blank canvas offers both interpretations without inking"))return 8;
        if(!shot("Clipboard - paste choice"))return 8;
        // The popup holds a snapshot: changing the OS clipboard must not
        // change what the already displayed action inserts.
        clipboard->setText(QStringLiteral("changed after opening"));
        if(!choose(asDiagram)||!check(sceneGroups().size()==1&&canvas->tool()==pen&&
            clipboard->text()=="changed after opening","diagram inserts a single editable Mermaid frame without switching tools"))return 8;
        if(!shot("Clipboard - editable diagram"))return 8;
        canvas->undo();pause(120);
        if(!check(sceneGroups().isEmpty(),"one undo removes the pasted diagram"))return 8;
        clipboard->setText(original);
        holdPaste();
        if(!choose(asText)||!check(sceneGroups().size()==1,"Paste as text inserts one editable text object"))return 8;
        canvas->undo();pause(120);
        clipboard->setText("flowchart LR\nA[unterminated");
        holdPaste();
        if(!check(!findChoice(asDiagram)&&findChoice(asText),
            "invalid Mermaid is only offered as text"))return 8;
        if(!choose(asText))return 8;
        canvas->undo();pause(120);
        QFile file(scratch.filePath("example.mmd"));
        if(!file.open(QIODevice::WriteOnly)||file.write(original.toUtf8())<0)return 8;
        file.close();
        auto *mmd=new QMimeData;
        mmd->setUrls({QUrl::fromLocalFile(file.fileName())});
        clipboard->setMimeData(mmd);
        holdPaste();
        if(!check(findChoice(asDiagram)&&findChoice(asText),"a copied .mmd file offers both choices"))return 8;
        if(!choose(asDiagram)||!check(sceneGroups().size()==1,"copied file imports as native Mermaid frame"))return 8;
        canvas->undo();pause(120);
        clipboard->clear();
        canvas->setTool("phenix.selection.select");pause(120);
        if(!holdTouch())return 8;
        if(!check(findChoice("Insert image…")&&findChoice("Insert PDF…")&&
                  findChoice("Insert audio or video…")&&findChoice("Insert Mermaid diagram")&&
                  !findChoice("Paste image"),
                  "a blank finger hold with Normal exposes inserts without a clipboard"))return 8;
        if(!shot("Context - blank canvas insert"))return 8;
        auto *insertBubble=window->findChild<QObject*>("canvasContextBubble");
        if(!insertBubble||!QMetaObject::invokeMethod(insertBubble,"close"))return 8;
        // Material's exit scale animation can retain its hit target after it
        // is visually faded. Send the next native touch once input is free.
        if(!check(contextClosed(),
                  "dismissing the context menu releases the canvas touch target"))return 8;
        canvas->setTool(pen);pause(80);
        QImage screenshot(64,48,QImage::Format_ARGB32_Premultiplied);
        screenshot.fill(Qt::cyan);
        clipboard->setImage(screenshot);
        if(!holdTouch())return 8;
        if(!check(findChoice("Paste image")&&!findChoice(asText)&&!findChoice(asDiagram),
                  "image-only clipboard offers paste image through a finger hold"))return 8;
        clipboard->setText("changed after opening");
        const QString raster="phenix.media.raster";
        if(!choose("Paste image")||!check(canvas->frameRows(raster).size()==1,
                  "image snapshot inserts one raster frame using normal image import")) {
            std::fprintf(stderr,"Image paste error: %s\n",qPrintable(canvas->error()));
            return 8;
        }
        canvas->undo();canvas->setTool(pen);pause(120);
        if(!check(canvas->frameRows(raster).isEmpty(),"undo removes one pasted raster frame"))return 8;
        const QString wireType="phenix.wireframe.screen";
        const QString asWireframe="Paste as wireframe", asFigma="Paste Figma wireframe";
        const QString wireSource=R"({"format":"phenix.canvas.wireframe-handoff","version":1,"screen":{"title":"Pasted specimen","width":380,"height":450,"root":{"kind":"column","children":[{"kind":"button","label":"Apply","style":{"radius":12,"fill":[42,90,120]}}]}}})";
        clipboard->setText(wireSource);
        holdPaste();
        if(!check(findChoice(asWireframe)&&findChoice(asText)&&!findChoice(asFigma)&&!findChoice(asDiagram),
            "valid Canvas design spec is offered as wireframe and text only"))return 8;
        clipboard->setText("changed after opening");
        if(!choose(asWireframe)||!check(canvas->frameRows(wireType).size()==1&&canvas->tool()==pen&&
            clipboard->text()=="changed after opening","wireframe paste retains the clipboard snapshot and active tool"))return 8;
        const auto wire=canvas->frameRows(wireType).value(0).toMap().value("payload").toMap();
        const auto child=wire.value("root").toMap().value("children").toList().value(0).toMap();
        if(!check(wire.value("title").toString()=="Pasted specimen"&&child.value("label").toString()=="Apply"&&
            child.value("style").toMap().value("radius").toDouble()==12.,"pasted wireframe keeps its editable tree and style"))return 8;
        canvas->undo();pause(120);
        if(!check(canvas->frameRows(wireType).isEmpty(),"one undo removes the pasted wireframe"))return 8;
        clipboard->setText(QString(wireSource).replace("\"version\":1","\"version\":2"));
        holdPaste();
        if(!check(!findChoice(asWireframe)&&findChoice(asText),"unsupported design spec offers only text"))return 8;
        if(!choose(asText))return 8;
        canvas->undo();pause(120);
        clipboard->setText(R"({"type":"FRAME","name":"Copied from Figma","layoutMode":"VERTICAL","children":[{"type":"TEXT","characters":"Preferences"}]})");
        holdPaste();
        if(!check(findChoice(asFigma)&&findChoice(asText)&&!findChoice(asWireframe),
            "valid Figma Auto Layout clipboard JSON offers a separate interpretation"))return 8;
        if(!choose(asFigma)||!check(canvas->frameRows(wireType).size()==1,
            "Figma JSON pastes as an editable wireframe"))return 8;
        canvas->undo();pause(120);
        clipboard->setText("https://example.invalid/preview.gif");
        if(!holdTouch())return 8;
        if(!check(findChoice("Paste as web image")&&findChoice(asText)&&!findChoice(asDiagram),
            "finger hold recognizes direct GIF links without probing a server"))return 8;
        if(!choose("Paste as web image"))return 8;
        auto *web=visual("multimedia-frame-view");
        if(!check(web&&web->property("status").toString().contains("public HTTPS"),
                  "pasting requests the preview once; the reserved test address is rejected without network"))return 8;
        if(!canvas->save()||!canvas->open(QUrl::fromLocalFile(scratch.filePath("diagram.canvas"))))return 8;
        pause(180);
        web=visual("multimedia-frame-view");
        if(!check(web&&web->property("status").toString().isEmpty()&&!web->property("loading").toBool(),
                  "reopening the pasted frame does not automatically retry the failed fetch"))return 8;
        if(!canvas->open(QUrl::fromLocalFile(scratch.filePath("keyboard-paste.canvas"))))return 8;
        canvas->setTool(pen);pause(140);
        const auto keyPaste=[&]{
            canvas->forceActiveFocus();
            for(const auto kind:{QEvent::KeyPress,QEvent::KeyRelease}){
                QKeyEvent key(kind,Qt::Key_V,Qt::ControlModifier,"v");
                key.setTimestamp(stamp+=20);
                QCoreApplication::sendEvent(window,&key);
            }
            pause(160);
        };
        const auto copiedFile=[&](const QString &path){
            auto *data=new QMimeData;
            data->setUrls({QUrl::fromLocalFile(path)});
            data->setText(path); // File managers often include a second, plain path flavor.
            clipboard->setMimeData(data);
        };
        const auto scenePoint=canvas->mapToScene(pasteAt);
        QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
            window,stamp+=20,scenePoint,window->mapToGlobal(scenePoint),Qt::NoButton,Qt::NoButton,
            QEvent::MouseMove,Qt::NoModifier);
        pause(40);
        clipboard->setImage(screenshot);
        keyPaste();
        if(!check(canvas->frameRows(raster).size()==1&&!findChoice("Paste image")&&
                  canvas->contextPlacement(pasteAt,false).value("type").toString()==raster,
            "Ctrl+V pastes a single screenshot directly at the pointer")){
            std::fprintf(stderr,"Ctrl+V screenshot: %lld raster(s), hit '%s', offered %d, error '%s'\n",
                static_cast<long long>(canvas->frameRows(raster).size()),
                qPrintable(canvas->contextPlacement(pasteAt,false).value("type").toString()),
                findChoice("Paste image")!=nullptr,qPrintable(canvas->error()));
            return 8;
        }
        canvas->undo();canvas->setTool(pen);pause(100);
        const auto imageFile=scratch.filePath("no-image-extension.data");
        if(!screenshot.save(imageFile,"PNG"))return 8;
        copiedFile(imageFile);
        keyPaste();
        if(!check(canvas->frameRows(raster).size()==1&&!findChoice("Paste image"),
                  "a copied file with only a URI is identified as PNG by its contents"))return 8;
        canvas->undo();canvas->setTool(pen);pause(100);
        const auto plainFile=scratch.filePath("no-diagram-extension");
        if(!QFile::copy(file.fileName(),plainFile))return 8;
        copiedFile(plainFile);
        keyPaste();
        if(!check(findChoice(asDiagram)&&findChoice(asText)&&!findChoice("Insert PDF…"),
                  "Ctrl+V offers the same valid diagram and text choices without unrelated actions"))return 8;
        if(!shot("Clipboard - Ctrl V paste choice")||
           !check(window->activeFocusItem()==findChoice(asDiagram),"keyboard paste focuses the first valid option"))return 8;
        for(const auto kind:{QEvent::KeyPress,QEvent::KeyRelease}){
            QKeyEvent key(kind,Qt::Key_Return,Qt::NoModifier);
            QCoreApplication::sendEvent(window,&key);
        }
        pause(160);
        if(!check(canvas->frameRows("phenix.diagram.mermaid-frame").size()==1,
                  "choosing Diagram from Ctrl+V inserts an editable frame"))return 8;
        canvas->undo();canvas->setTool(pen);pause(100);
        const auto pdfPath=scratch.filePath("manual-without-pdf-extension.data");
        {
            QPdfWriter writer(pdfPath);
            QPainter painter(&writer);
            if(!painter.isActive())return 8;
            painter.drawText(100,150,"Clipboard PDF fixture");
        }
        copiedFile(pdfPath);keyPaste();
        for(int i=0;i<30&&canvas->frameRows("phenix.media.pdf-frame").isEmpty();++i)pause(25);
        if(!check(canvas->frameRows("phenix.media.pdf-frame").size()==1,
                  "Ctrl+V recognizes a copied PDF file by its bytes and places a live frame"))return 8;
        canvas->undo();canvas->setTool(pen);pause(100);
        const QString artText="One clear text interpretation";
        clipboard->setText(artText);keyPaste();
        if(!check(canvas->frameRows("phenix.text.box").size()==1&&!findChoice(asText),
                  "plain text pastes directly without opening the chooser"))return 8;
        const auto invalidPath=scratch.filePath("not-an-image.png");
        QFile invalid(invalidPath);
        if(!invalid.open(QIODevice::WriteOnly)||invalid.write(QByteArray(32,'\0'))!=32)return 8;
        invalid.close();
        const auto previous=sceneGroups().size();
        copiedFile(invalidPath);keyPaste();
        if(!check(sceneGroups().size()==previous&&!findChoice(asText)&&!findChoice("Paste image"),
                  "an unsupported binary gets no paste choice, even with an image extension"))return 8;
        if(!canvas->open(QUrl::fromLocalFile(scratch.filePath("clipboard-objects.canvas"))))return 8;
        pause(100);
        clipboard->setText(artText);keyPaste();
        const QString select="phenix.selection.select";
        if(!canvas->action(select,QVariantMap{{"context","all"}})||
           !canvas->action(select,QVariantMap{{"context","copy"}}))return 8;
        clipboard->setText("A separate clipboard string");keyPaste();
        if(!check(findChoice(asText)&&findChoice("Paste Canvas objects"),
                  "OS content and an editable Canvas fragment are offered separately"))return 8;
        if(!choose("Paste Canvas objects")||
           !check(canvas->frameRows("phenix.text.box").size()==2,
                  "Ctrl+V preserves existing Canvas objects as editable fragments"))return 8;
        return 0;
    }
    if(args.contains("--radial-contrast-check")){
        QTemporaryDir scratch;
        if(!scratch.isValid())return 8;
        QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,scratch.path());
        QSettings().setValue("ui/namedPalettes","[]");
        const bool dark=args.contains("--dark");
        appearance.setTestScheme(dark?Qt::ColorScheme::Dark:Qt::ColorScheme::Light);
        QQmlApplicationEngine engine;
        if(!loadShell(engine,appearance))return 8;
        auto *window=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
        auto *canvas=window?window->findChild<CanvasItem*>("canvasSurface"):nullptr;
        if(!canvas||!canvas->open(QUrl::fromLocalFile(scratch.filePath("Layout notes.canvas"))))return 8;
        window->resize(1024,680);
        window->requestActivate();canvas->forceActiveFocus();
        const auto pause=[](int ms){QEventLoop loop;QTimer::singleShot(ms,&loop,&QEventLoop::quit);loop.exec();};
        pause(230);
        const auto text="phenix.text.edit";
        if(!canvas->setParameter(text,"size",24.))return 8;
        if(!canvas->setParameter(text,"color",dark?QVariantList{168,181,212}:QVariantList{45,62,90}))return 8;
        for(const auto &[point,caption]:std::vector<std::pair<QPointF,QString>>{
            {{220,135},"Field notes / layout pass"},
            {{262,227},"Keep this heading aligned with the diagram"},
            {{290,280},"Check the labels around the curve"},
            {{232,356},"Prefer one clear grouping over several boxes"},
            {{457,418},"Keep these notes readable while editing"},
            {{323,486},"Connect the sketch to the notes on the right"},
            {{535,563},"Review at real size before shipping"},
        }){
            if(!canvas->action(text,QVariantMap{{"action","paste"},
                {"screen",QVariantMap{{"x",point.x()},{"y",point.y()}}},{"text",caption}}))return 8;
        }
        canvas->activate("phenix.selection.select");pause(280);
        const QPointF at(560.,350.);
        if(!canvas->requestToolPopup(at))return 8;
        pause(300);
        auto *wheel=window->findChild<QObject*>("radialQuickSettings");
        if(!wheel||!wheel->property("visible").toBool())return 8;
        for(const auto phase:{QEvent::MouseButtonPress,QEvent::MouseButtonRelease}){
            const auto held=phase==QEvent::MouseButtonPress?Qt::LeftButton:Qt::NoButton;
            QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                window,phase==QEvent::MouseButtonPress?1100:1160,at,QPointF(window->mapToGlobal(at.toPoint())),
                held,Qt::LeftButton,phase,Qt::NoModifier);
        }
        pause(270);
        if(wheel->property("page").toInt()!=1||
           wheel->property("currentToolEntryKey").toString().isEmpty())return 8;
        if(!artifacts.isEmpty()&&!window->grabWindow().save(artifacts+(dark?"/Phenix-Radial-Rim-Dark.png":"/Phenix-Radial-Rim-Light.png")))return 8;
        std::fprintf(stderr,"Radial contrast: opened full Tools ring via pointer; active sector rendered on text fixture.\n");
        return 0;
    }
    if(args.contains("--chain-review-test")){
        QTemporaryDir scratch;
        QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,scratch.path());
        QQmlApplicationEngine engine;
        if(!scratch.isValid()||!loadShell(engine,appearance))return 8;
        auto *window=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
        auto *canvas=window?window->findChild<CanvasItem*>("canvasSurface"):nullptr;
        if(!canvas||!canvas->open(QUrl::fromLocalFile(scratch.filePath("Curve fit.canvas"))))return 8;
        window->resize(1024,680);
        window->requestActivate();canvas->forceActiveFocus();
        const auto pause=[](int ms){QEventLoop loop;QTimer::singleShot(ms,&loop,&QEventLoop::quit);loop.exec();};
        const QString pen="phenix.ink.pen",select="phenix.selection.select",fit="phenix.geometry.fit-bezier";
        canvas->setTool(pen);
        pause(280);
        auto event=[&](QEvent::Type phase,QPointF p,Qt::MouseButton trigger,Qt::MouseButtons held){
            static ulong time=2000;
            QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                window,time+=32,p,QPointF(window->mapToGlobal(p.toPoint())),held,trigger,phase,Qt::NoModifier);
        };
        const auto at=[](int i){ return QPointF(335.+i*8.,335.+80*qSin(i*.13)); };
        event(QEvent::MouseButtonPress,at(0),Qt::LeftButton,Qt::LeftButton);
        for(int i=1;i<=35;++i){event(QEvent::MouseMove,at(i),Qt::NoButton,Qt::LeftButton);pause(8);}
        event(QEvent::MouseButtonRelease,at(35),Qt::LeftButton,Qt::NoButton);
        pause(200);
        canvas->setTool(select);
        if(!canvas->action(select,QVariantMap{{"context","all"}}))return 8;
        const auto menu=canvas->menu(fit);
        QVariantMap payload;
        for(const auto &v:menu.value("choices").toList()){
            const auto row=v.toMap(), input=row.value("input").toMap();
            if(input.value("spans").toInt()==4){payload=input;break;}
        }
        if(payload.isEmpty()||!canvas->action(fit,payload))return 8;
        pause(250);
        auto strokes=[&]{
            const auto scene=canvas_detail::object(canvas_scene(select.toUtf8().constData()));
            int cubics=0;
            for(const auto value:scene.value("groups").toArray()){
                const auto group=value.toObject();
                if(group.value("object").toVariant().toULongLong()!=payload.value("object").toULongLong())continue;
                for(const auto path:group.value("paths").toArray()){
                    for(const auto command:path.toObject().value("commands").toArray())
                        if(command.toArray().first().toString()=="C")++cubics;
                }
            }
            return cubics;
        };
        const auto count=strokes();
        if(count!=4){qWarning()<<"Expected four cubic spans, got"<<count;return 8;}
        if(!artifacts.isEmpty()&&!window->grabWindow().save(artifacts+"/Phenix-Canvas-Bezier-Chain.png"))return 8;
        const auto check=[](bool pass,const char *label){
            std::fprintf(stderr,"Bézier app %s: %s\n",label,pass?"PASS":"FAIL");
            return pass;
        };
        const QString chain="phenix.geometry.bezier-chain";
        const auto row=[&]() -> QVariantMap {
            const auto objects=canvas->frameRows(chain);
            if(objects.size()!=1)return {};
            const auto result=objects.first().toMap();
            return result.value("id").toULongLong()==payload.value("object").toULongLong()?result:QVariantMap{};
        };
        const auto curve=[&]{return row().value("payload").toMap();};
        const auto spans=[&]{return curve().value("spans").toList();};
        const auto point=[](const QVariant &p){const auto v=p.toMap();return QPointF(v.value("x").toDouble(),v.value("y").toDouble());};
        const auto screen=[&](QPointF p){
            const auto object=QJsonArray::fromVariantList(row().value("transform").toList());
            const auto world=canvas_detail::decodeTransform(object).map(p);
            return canvas->mapToScene(canvas_detail::viewTransform(canvas->extensionView()).map(world));
        };
        const auto onFirst=[&](qreal t){
            const auto geometry=curve();
            const auto spans=geometry.value("spans").toList();
            if(spans.isEmpty())return QPointF();
            const auto first=spans.first().toMap();
            const auto start=point(geometry.value("start"));
            const auto end=point(first.value("end"));
            const auto out=point(first.value("out"));
            const auto in=point(first.value("incoming"));
            const qreal u=1.-t;
            return start*(u*u*u)+out*(3.*u*u*t)+in*(3.*u*t*t)+end*(t*t*t);
        };
        auto *finger=new QPointingDevice("Bézier test finger",9172,QInputDevice::DeviceType::TouchScreen,
            QPointingDevice::PointerType::Finger,QInputDevice::Capability::Position,1,0,
            QString(),QPointingDeviceUniqueId(),QCoreApplication::instance());
        QWindowSystemInterface::registerInputDevice(finger);
        const auto hold=[&](QPointF p){
            static ulong time=20000;
            for(const auto state:{QEventPoint::State::Pressed,QEventPoint::State::Released}){
                QWindowSystemInterface::TouchPoint contact;
                contact.id=1;contact.state=state;
                contact.area={QPointF(window->mapToGlobal(p.toPoint()))-QPointF(5,5),QSizeF(10,10)};
                contact.normalPosition={p.x()/window->width(),p.y()/window->height()};
                contact.pressure=state==QEventPoint::State::Pressed?1.:0.;
                QWindowSystemInterface::handleTouchEvent<QWindowSystemInterface::SynchronousDelivery>(
                    window,time+=740,finger,{contact});
                pause(state==QEventPoint::State::Pressed?700:160);
            }
        };
        const auto findAction=[&](auto &&self,QQuickItem *item,const QString &label)->QQuickItem*{
            if(!item->isVisible())return nullptr;
            if(item->objectName()=="canvasContextAction"&&item->property("text").toString()==label)return item;
            for(auto *child:item->childItems())if(auto *result=self(self,child,label))return result;
            return nullptr;
        };
        const auto clickAction=[&](const QString &label){
            auto *item=findAction(findAction,window->contentItem(),label);
            if(!item)return false;
            item->forceActiveFocus();
            pause(100); // Its focus handler scrolls it into view.
            const auto at=item->mapToScene({item->width()/2.,item->height()/2.});
            event(QEvent::MouseButtonPress,at,Qt::LeftButton,Qt::LeftButton);
            event(QEvent::MouseButtonRelease,at,Qt::LeftButton,Qt::NoButton);
            pause(240);
            return true;
        };
        if(!check(spans().size()==4,"fit creates four spans on the original object"))return 8;
        const auto before=curve();
        const auto firstBefore=spans().at(1);
        const auto atCurve=screen(onFirst(.36));
        hold(atCurve);
        if(!check(clickAction("Insert editable knot")&&spans().size()==5&&spans().at(2)==firstBefore,
                  "touch hold offers N+ and exact split leaves other spans unchanged"))return 8;
        hold(atCurve);
        if(!check(clickAction("Reduce by one span")&&spans().size()==4&&spans().at(1)==firstBefore,
                  "touch hold offers N− and removes only the exact split"))return 8;
        const auto beforePull=curve();
        const auto pullAt=screen(onFirst(.42));
        hold(pullAt);
        if(!check(clickAction("Pull curve here")&&curve()==beforePull,"arming the local pull does not write geometry"))return 8;
        const auto target=pullAt+QPointF(13,31);
        event(QEvent::MouseButtonPress,pullAt,Qt::LeftButton,Qt::LeftButton);
        for(int i=1;i<=5;++i){
            event(QEvent::MouseMove,pullAt+(target-pullAt)*(i/5.),Qt::NoButton,Qt::LeftButton);
            pause(28);
        }
        if(!check(curve()==beforePull,"live grip movement keeps the document unchanged until release"))return 8;
        event(QEvent::MouseButtonRelease,target,Qt::LeftButton,Qt::NoButton);
        pause(270);
        if(!check(curve()!=beforePull&&curve().value("start")==beforePull.value("start")&&spans().at(1)==firstBefore,
                  "native mouse drag edits only the chosen span"))return 8;
        if(!artifacts.isEmpty()&&!window->grabWindow().save(artifacts+"/Phenix-Canvas-Bezier-Pulled.png"))return 8;
        canvas->undo();pause(220);
        if(!check(curve()==beforePull&&curve().value("start")==before.value("start"),
                  "application undo returns to the preceding exact curve"))return 8;
        return 0;
    }
    if(args.contains("--construction-variants-test")){
        QTemporaryDir scratch;
        if(!scratch.isValid())return 8;
        QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,scratch.path());
        QSettings().setValue("ui/namedPalettes","[]");
        if(!artifacts.isEmpty())QDir().mkpath(artifacts);
        QQmlApplicationEngine engine;
        if(!loadShell(engine,appearance))return 8;
        auto *window=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
        auto *canvas=window?window->findChild<CanvasItem*>("canvasSurface"):nullptr;
        if(!canvas||!canvas->open(QUrl::fromLocalFile(scratch.filePath("variants.canvas"))))return 8;
        return constructionVariantsTest(window,canvas,artifacts)?0:8;
    }
    if(args.contains("--pdf-import-test")){
        QTemporaryDir scratch;
        if(!scratch.isValid())return 8;
        QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,scratch.path());
        QStandardPaths::setTestModeEnabled(true);
        QQmlApplicationEngine engine;
        if(!loadShell(engine,appearance))return 8;
        auto *window=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
        auto *canvas=window?window->findChild<CanvasItem*>("canvasSurface"):nullptr;
        if(!canvas||!canvas->open(QUrl::fromLocalFile(scratch.filePath("untouched.canvas"))))return 8;
        const auto check=[](bool pass,const char *label){
            std::fprintf(stderr,"PDF notebook: %s: %s\n",label,pass?"PASS":"FAIL");
            return pass;
        };
        auto *media=mediaRuntime(window->contentItem());
        if(!media)return 8;
        QString toolId;
        for(const auto &candidate:canvas->tools()){
            const auto tool=candidate.toMap();
            if(tool.value("file_input").toStringList().contains("application/pdf")){
                toolId=tool.value("id").toString();
                break;
            }
        }
        if(!check(!toolId.isEmpty(),"published a PDF import capability"))return 8;
        const auto source=scratch.filePath("Field notes.pdf");
        {
            QPdfWriter pdf(source);
            pdf.setResolution(72);
            pdf.setPageSize(QPageSize(QSizeF(110,155),QPageSize::Millimeter,"Portrait fixture",QPageSize::ExactMatch));
            pdf.setPageMargins(QMarginsF(),QPageLayout::Millimeter);
            QPainter paint(&pdf);
            if(!paint.isActive())return 8;
            paint.fillRect(QRect(55,80,130,100),QColor("#c54249"));
            paint.drawText(QPoint(50,45),"First PDF page");
            pdf.setPageSize(QPageSize(QSizeF(180,100),QPageSize::Millimeter,"Landscape fixture",QPageSize::ExactMatch));
            pdf.setPageMargins(QMarginsF(),QPageLayout::Millimeter);
            if(!pdf.newPage())return 8;
            paint.fillRect(QRect(55,80,130,100),QColor("#316c52"));
            paint.drawText(QPoint(50,45),"Second PDF page");
        }
        auto waitForImport=[&](const QString &file,bool expected,bool grid=false,const QString &pages=QString(),
                               bool intoCurrent=false,const std::function<bool()> &afterStart={}){
            bool finished=false,result=false;
            QEventLoop loop;
            const auto c=QObject::connect(canvas,&CanvasItem::fileImportFinished,&loop,[&](bool ok,const QString &){
                result=ok;finished=true;loop.quit();
            });
            QTimer::singleShot(20000,&loop,&QEventLoop::quit);
            const auto accepted=media->importPdf(QUrl::fromLocalFile(file),grid,pages,2,intoCurrent);
            const bool stayed=!(accepted&&afterStart)||afterStart();
            if(accepted&&!finished)loop.exec();
            QObject::disconnect(c);
            const bool pass=accepted&&stayed&&finished&&result==expected&&!canvas->fileImportBusy();
            if(!pass)qWarning()<<"PDF import outcome:"
                <<"accepted"<<accepted<<"stayed"<<stayed<<"finished"<<finished
                <<"result"<<result<<"expected"<<expected<<"busy"<<canvas->fileImportBusy()
                <<"error"<<canvas->error();
            return pass;
        };
        const auto file=scratch.filePath("Not a PDF.pdf");
        {QFile invalid(file);if(!invalid.open(QIODevice::WriteOnly)||invalid.write("not a PDF")<0)return 8;}
        if(!check(waitForImport(file,false)&&canvas->notebookName()=="untouched",
                  "reject mixed file type without modifying or replacing the current notebook")||
           !check(waitForImport(source,true)&&canvas->notebookName().startsWith("Field notes"),
                  "import native PDF through the file-dialog action and open the new notebook"))return 8;
        const auto pageHasSize=[&](int index,double w,double h){
            const auto pages=canvas->notebookPages().value("pages").toList();
            if(pages.size()!=2)return false;
            const auto page=pages.at(index).toMap();
            return qAbs(page.value("width_mm").toDouble()-w)<1&&qAbs(page.value("height_mm").toDouble()-h)<1;
        };
        const auto pen="phenix.ink.pen";
        const auto groups=[&]{
            const auto scene=canvas_detail::object(canvas_scene(pen)).value("groups").toArray();
            return std::count_if(scene.cbegin(),scene.cend(),[](const auto &entry){return entry.toObject().value("object").isDouble();});
        };
        const auto settle=[](){QEventLoop loop;QTimer::singleShot(250,&loop,&QEventLoop::quit);loop.exec();};
        const auto capture=[&](const QString &name,const QColor &sample){
            settle();
            const auto frame=window->grabWindow();
            if(frame.isNull())return false;
            int samples=0;
            const auto expected=sample.rgb();
            for(int y=0;y<frame.height();y+=4)for(int x=0;x<frame.width();x+=4)
                if(frame.pixel(x,y)==expected)++samples;
            return samples>100&&(artifacts.isEmpty()||(QDir().mkpath(artifacts)&&frame.save(artifacts+"/"+name+".png")));
        };
        if(!check(pageHasSize(0,110,155)&&pageHasSize(1,180,100)&&
                  canvas->notebookPages().value("active").toString()=="1"&&groups()==1,
                  "two differently sized PDF sheets have independent backgrounds and open on page one"))return 8;
        canvas->setTool(pen);
        window->requestActivate();canvas->forceActiveFocus();
        const auto evt=[&](QEvent::Type type,QPointF p,Qt::MouseButton trigger,Qt::MouseButtons held){
            static ulong time=49500;
            QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                window,time+=30,p,QPointF(window->mapToGlobal(p.toPoint())),held,trigger,type,Qt::NoModifier);
        };
        settle();
        evt(QEvent::MouseButtonPress,{480,465},Qt::LeftButton,Qt::LeftButton);
        for(int i=1;i<=12;++i){
            QCoreApplication::processEvents();
            evt(QEvent::MouseMove,{480.+i*12.,465.+qSin(i*.3)*18.},Qt::NoButton,Qt::LeftButton);
        }
        evt(QEvent::MouseButtonRelease,{630,461},Qt::LeftButton,Qt::NoButton);
        if(!check(groups()==2&&capture("pdf-import-first-annotated",QColor("#c54249")),
                  "ink draws above the PDF without editing the background"))return 8;
        if(!check(canvas->selectNotebookPage("2")&&groups()==1&&capture("pdf-import-second",QColor("#316c52")),
                  "a separate second page shows its own decoded raster without first-page ink"))return 8;
        if(!check(canvas->selectNotebookPage("1")&&groups()==2,"return to the annotated page without losing edits"))return 8;
        if(!check(!media->importPdf(QUrl::fromLocalFile(source),false,"2–1",2,false)&&groups()==2,
                  "reject reversed ranges before changing or writing the current notebook")||
           !check(waitForImport(source,false,false,"3")&&groups()==2,
                  "reject out-of-range pages without replacing the annotated notebook"))return 8;
        if(!check(waitForImport(source,true,false,"2")&&groups()==1&&
                  canvas->notebookPages().value("pages").toList().size()==1&&
                  capture("pdf-import-only-second",QColor("#316c52")),
                  "single-page selection imports only the second PDF page at native dimensions"))return 8;
        const auto uri=QJsonDocument(QJsonArray{QUrl::fromLocalFile(source).toString(),toolId}).toJson(QJsonDocument::Compact);
        const auto setup=QStringLiteral(
            "framePresenters.importFile(canvas.tools.find(t=>t.id===%1[1]),%1[0])").arg(QString::fromUtf8(uri));
        const auto choose=[&](const char *name,const char *property,const QVariant &value){
            auto *control=window->findChild<QObject*>(name);
            return control&&control->setProperty(property,value);
        };
        QQmlExpression options(qmlContext(window),window,setup);
        const bool panelOpened=options.evaluate().toBool();
        if(options.hasError())qWarning()<<options.error();
        settle();
        if(!check(panelOpened&&!options.hasError()&&choose("pdfImportLayout","currentIndex",1)&&choose("pdfImportColumns","value",2)&&
                  choose("pdfImportPageScope","currentIndex",1)&&choose("pdfImportPageRange","text",QStringLiteral("1–2")),
                  "PDF options expose the grid and range in the sidebar"))return 8;
        settle();
        if(!artifacts.isEmpty()&&!window->grabWindow().save(artifacts+"/pdf-import-options.png"))return 8;
        auto *confirm=window->findChild<QObject*>("confirmPdfImportButton");
        if(!confirm)return 8;
        bool gridOpened=false;
        QEventLoop gridImport;
        QObject::connect(canvas,&CanvasItem::fileImportFinished,&gridImport,[&](bool ok,const QString &){
            gridOpened=ok;gridImport.quit();
        });
        QTimer::singleShot(20000,&gridImport,&QEventLoop::quit);
        if(!QMetaObject::invokeMethod(confirm,"clicked"))return 8;
        gridImport.exec();
        if(!check(gridOpened&&groups()==2&&canvas->error().isEmpty(),"confirming the range in the sidebar creates a grid and clears the old error")||
           !check(canvas->notebookPages().value("pages").toList().size()==1&&
                  canvas->notebookPages().value("pages").toList().first().toMap().value("width_mm").toDouble()==0.&&
                  capture("pdf-import-infinite-grid",QColor("#316c52")),
                  "grid uses one unbounded page and shows both decoded pages"))return 8;
        const auto combined=QUrl::fromLocalFile(scratch.filePath("Combined notes.canvas"));
        if(!canvas->open(combined))return 8;
        settle();
        evt(QEvent::MouseButtonPress,{480,465},Qt::LeftButton,Qt::LeftButton);
        evt(QEvent::MouseMove,{555,476},Qt::NoButton,Qt::LeftButton);
        evt(QEvent::MouseButtonRelease,{630,461},Qt::LeftButton,Qt::NoButton);
        if(!check(groups()==1&&canvas->addNotebookPage({{"size","infinite"}})&&canvas->selectNotebookPage("1"),
                  "existing notebook has a drawing and a following page"))return 8;
        const auto order=[&]{
            QStringList result;
            for(const auto &item:canvas->notebookPages().value("pages").toList())
                result.push_back(item.toMap().value("id").toString());
            return result;
        };
        QQmlExpression destination(qmlContext(window),window,setup);
        const bool reopened=destination.evaluate().toBool();
        settle();
        if(!check(reopened&&!destination.hasError()&&choose("pdfImportDestination","currentIndex",1),
                  "the in-place destination can be chosen in the sidebar"))return 8;
        settle();
        confirm=window->findChild<QObject*>("confirmPdfImportButton");
        if(!confirm)return 8;
        if(!artifacts.isEmpty()&&!window->grabWindow().save(artifacts+"/pdf-import-into-current-options.png"))return 8;
        bool inserted=false;
        QEventLoop currentImport;
        QObject::connect(canvas,&CanvasItem::fileImportFinished,&currentImport,[&](bool ok,const QString &){
            inserted=ok;currentImport.quit();
        });
        QTimer::singleShot(20000,&currentImport,&QEventLoop::quit);
        if(!QMetaObject::invokeMethod(confirm,"clicked"))return 8;
        currentImport.exec();
        const auto combinedPages=canvas->notebookPages().value("pages").toList();
        if(!check(inserted&&canvas->notebookName()=="Combined notes"&&order()==QStringList{"1","3","4","2"}&&
                  canvas->notebookPages().value("active").toString()=="3"&&
                  qAbs(combinedPages.at(1).toMap().value("width_mm").toDouble()-110.)<1.&&
                  qAbs(combinedPages.at(2).toMap().value("height_mm").toDouble()-100.)<1.&&
                  groups()==1&&capture("pdf-import-into-current",QColor("#c54249")),
                  "Qt confirms an in-place import, inserts both native-sized pages after the active page, and opens the first"))return 8;
        if(!check(canvas->selectNotebookPage("1")&&groups()==1,"existing note ink survives in-place PDF import")||
           !check(waitForImport(source,true,true,"2",true)&&order()==QStringList{"1","5","3","4","2"}&&
                  canvas->notebookPages().value("active").toString()=="5"&&groups()==1&&
                  canvas->notebookPages().value("pages").toList().at(1).toMap().value("width_mm").toDouble()==0.&&
                  capture("pdf-import-current-single-grid",QColor("#316c52")),
                  "single selected PDF page can also become one infinite page in the current notebook"))return 8;
        const auto stagedOrder=order();
        if(!check(waitForImport(source,false,false,"1",true,[&]{return canvas->selectNotebookPage("2");})&&
                  order()==stagedOrder&&canvas->notebookPages().value("active").toString()=="2",
                  "switching pages while decoding prevents writing to the stale target")||
           !check(waitForImport(source,false,false,"1",true,[&]{
                      return canvas->open(QUrl::fromLocalFile(scratch.filePath("Another notebook.canvas")));
                  })&&order()==QStringList{"1"}&&canvas->open(combined)&&order()==stagedOrder,
                  "switching notebooks while decoding changes neither notebook"))return 8;
        return 0;
    }
    if(args.contains("--presenters-test")){
        QTemporaryDir scratch;
        if(!scratch.isValid())return 8;
        QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,scratch.path());
        if(!artifacts.isEmpty())QDir().mkpath(artifacts);
        const auto check=[](bool pass,const char *label){
            std::fprintf(stderr,"Frontend presenters: %s: %s\n",label,pass?"PASS":"FAIL");
            return pass;
        };
        auto settle=[](){QEventLoop loop;QTimer::singleShot(110,&loop,&QEventLoop::quit);loop.exec();};
        const auto install=[&](const QString &source,const QString &name){
            QFile example(":/qt/qml/Phenix/Canvas/examples/"+source);
            QFile local(scratch.filePath(name));
            if(!example.open(QIODevice::ReadOnly)||!local.open(QIODevice::WriteOnly))return QUrl{};
            const auto code=example.readAll();
            if(local.write(code)!=code.size())return QUrl{};
            local.close();
            return QUrl::fromLocalFile(local.fileName());
        };
        const auto popup=install("ToolPopup.qml","ThirdPartyPopup.qml");
        const auto sidebar=install("Sidebar.qml","ThirdPartySidebar.qml");
        QFile built(":/canvas/slots.json");
        if(popup.isEmpty()||sidebar.isEmpty()||!built.open(QIODevice::ReadOnly))return 8;
        const auto listed=QJsonDocument::fromJson(built.readAll()).object().toVariantMap();
        const auto fill=[&](const QString &slot,const QUrl &component){
            auto replaced=listed;
            replaced[slot]=component.isEmpty()?QVariantList{}:QVariantList{QVariantMap{{"plugin","example"},{"component",component}}};
            return replaced;
        };
        const auto alternate=fill("popup",popup);
        const auto sidebarAlternate=fill("sidebar",sidebar);
        const auto sidebarOmitted=fill("sidebar",{});
        const auto exercise=[&](int mode)->bool{
            QQmlApplicationEngine engine;
            const auto profile=(mode==0||mode==5)?std::optional<QVariantMap>{}:
                std::optional<QVariantMap>(mode==1?alternate:(mode==3||mode==6)?sidebarAlternate:mode==4?sidebarOmitted:QVariantMap{});
            if(!loadShell(engine,appearance,profile))return false;
            auto *window=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
            auto *canvas=window?window->findChild<CanvasItem*>("canvasSurface"):nullptr;
            if(!canvas||!canvas->open(QUrl::fromLocalFile(scratch.filePath(QString::number(mode)+".canvas"))))return false;
            const auto visible=[&](const char *name){
                if(const auto *item=window->findChild<QObject*>(name))return item->property("visible").toBool();
                return false;
            };
            const auto screenshot=[&](const QString &name){
                if(artifacts.isEmpty())return true;
                return window->grabWindow().save(artifacts+"/"+name+".png");
            };
            const QString ink="phenix.ink.pen";
            window->requestActivate();
            canvas->setTool(ink);canvas->forceActiveFocus();settle();
            static ulong time=35000;
            const auto send=[&](QEvent::Type phase,QPointF p,Qt::MouseButton trigger,Qt::MouseButtons held){
                QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                    window,time+=30,p,QPointF(window->mapToGlobal(p.toPoint())),held,trigger,phase,Qt::NoModifier);
            };
            const auto findVisual=[&](auto &&self,QQuickItem *parent,const QString &name)->QQuickItem*{
                if(parent->objectName()==name)return parent;
                for(auto *child:parent->childItems())if(auto *result=self(self,child,name))return result;
                return nullptr;
            };
            const auto hasArtwork=[&]{
                const auto scene=canvas_detail::object(canvas_scene(canvas->tool().toUtf8().constData())).value("groups").toArray();
                return std::any_of(scene.cbegin(),scene.cend(),[](const auto &group){return group.toObject().value("object").isDouble();});
            };
            const auto orderedRail=[&](const QString &prefix,const QStringList &ids){
                qreal previous=-1;
                for(const auto &id:ids){
                    auto *item=findVisual(findVisual,window->contentItem(),prefix+id);
                    if(!item||!item->isVisible())return false;
                    const qreal y=item->mapToScene(QPointF()).y();
                    if(y<=previous)return false;
                    previous=y;
                }
                return true;
            };
            const QString eraser="phenix.ink.eraser",guide="phenix.geometry.construct.line",
                selection="phenix.selection.select",layersId="phenix.layers.manage";
            if(mode==0||mode==3){
                const auto prefix=mode==0?QStringLiteral("dockTool-"):QStringLiteral("exampleSidebarPin-");
                auto *guideTile=findVisual(findVisual,window->contentItem(),prefix+guide);
                if(!check(orderedRail(prefix,{ink,eraser,guide,selection,layersId})&&guideTile&&
                          guideTile->property(mode==0?"label":"text").toString()=="Geometry",
                          "both presenters consume the standard pin order and compact caption"))return false;
            }
            if(mode==5){
                const QStringList expected{selection,eraser,guide,ink};
                if(!check(orderedRail("dockTool-",expected),"a saved custom pin order is kept"))return false;
                QMetaObject::invokeMethod(window,"togglePin",Qt::DirectConnection,Q_ARG(QVariant,QVariant(guide)));
                settle();
                return check(!findVisual(findVisual,window->contentItem(),"dockTool-"+guide)&&
                    orderedRail("dockTool-",{selection,eraser,ink}),"unpin removes Geometry without disturbing other pins");
            }
            if(mode==6)
                return check(!findVisual(findVisual,window->contentItem(),"exampleSidebarPin-"+guide)&&
                    orderedRail("exampleSidebarPin-",{selection,eraser,ink}),"the replacement sees the same custom order and saved unpin");
            if(mode==3){
                auto *replacement=findVisual(findVisual,window->contentItem(),"exampleSidebar");
                auto *tool=findVisual(findVisual,window->contentItem(),"exampleSidebarTool-phenix.ink.fineline");
                if(!check(replacement&&tool&&tool->isVisible()&&!visible("anchoredDock")&&
                          canvas->inputExclusion()==replacement&&screenshot("frontend-replacement-sidebar"),
                          "local sidebar replaces the bundled rail and owns its input footprint"))return false;
                const auto pos=tool->mapToScene(QPointF(tool->width()/2.,tool->height()/2.));
                send(QEvent::MouseButtonPress,pos,Qt::LeftButton,Qt::LeftButton);
                send(QEvent::MouseButtonRelease,pos,Qt::LeftButton,Qt::NoButton);
                if(!check(canvas->tool()=="phenix.ink.fineline","replacement sidebar activates the shared tool"))return false;
                auto *example=findVisual(findVisual,window->contentItem(),"exampleSidebar");
                if(!check(example&&example->property("usesNarrowApi").toBool(),
                          "replacement tool list sees the ordinary API without adaptive layout state"))return false;
                const auto layerCount=[&]{
                    return canvas->menu("phenix.layers.manage").value("rows_panel").toMap().value("rows").toList().size();
                };
                auto *addLayer=findVisual(findVisual,window->contentItem(),"exampleSidebarAddLayer");
                if(!check(addLayer&&addLayer->isVisible(),"replacement shows contributed layer action"))return false;
                const auto layerPos=addLayer->mapToScene(QPointF(addLayer->width()/2.,addLayer->height()/2.));
                const auto before=layerCount();
                send(QEvent::MouseButtonPress,layerPos,Qt::LeftButton,Qt::LeftButton);
                send(QEvent::MouseButtonRelease,layerPos,Qt::LeftButton,Qt::NoButton);
                if(!check(before>0&&layerCount()==before+1&&canvas->tool()=="phenix.ink.fineline",
                          "replacement runs a non-drawing tool action without changing the brush or requiring a panel mount"))return false;
                send(QEvent::MouseButtonPress,{480,360},Qt::LeftButton,Qt::LeftButton);
                send(QEvent::MouseMove,{620,430},Qt::NoButton,Qt::LeftButton);
                send(QEvent::MouseButtonRelease,{700,500},Qt::LeftButton,Qt::NoButton);
                settle();
                return check(hasArtwork()&&canvas->requestToolPopup({630,420})&&visible("radialQuickSettings"),
                    "drawing and the bundled wheel still work with the alternate sidebar");
            }
            if(mode==4){
                if(!check(!visible("anchoredDock")&&!visible("exampleSidebar")&&!canvas->inputExclusion(),
                          "omitting the sidebar creates no fallback rail or input exclusion"))return false;
                send(QEvent::MouseButtonPress,{25,360},Qt::LeftButton,Qt::LeftButton);
                send(QEvent::MouseMove,{37,430},Qt::NoButton,Qt::LeftButton);
                send(QEvent::MouseButtonRelease,{46,500},Qt::LeftButton,Qt::NoButton);
                settle();
                return check(hasArtwork()&&canvas->requestToolPopup({630,420})&&visible("radialQuickSettings"),
                    "the old rail footprint draws and the wheel works when the sidebar is disabled");
            }
            const auto opened=canvas->requestToolPopup({630,420});settle();
            if(mode==0){
                return check(opened&&visible("anchoredDock")&&visible("radialQuickSettings")&&!visible("exampleToolPopup")&&
                    screenshot("frontend-default-wheel"),"default profile loads both bundled presenters");
            }
            if(mode==1){
                if(!check(opened&&visible("exampleToolPopup")&&!visible("radialQuickSettings")&&
                          screenshot("frontend-replacement-wheel"),"an installed local presenter replaces the bundled wheel"))return false;
                auto *set=findVisual(findVisual,window->contentItem(),"exampleHalfOpacity");
                if(!set)set=window->findChild<QQuickItem*>("exampleHalfOpacity");
                if(!check(set&&set->isVisible(),"replacement action is reachable"))return false;
                const auto pos=set->mapToScene(QPointF(set->width()/2.,set->height()/2.));
                send(QEvent::MouseButtonPress,pos,Qt::LeftButton,Qt::LeftButton);
                send(QEvent::MouseButtonRelease,pos,Qt::LeftButton,Qt::NoButton);
                // The Material popup's exit animation can outlive a frame.
                for(int i=0;i<6&&(visible("exampleToolPopup")||!canvas->hasActiveFocus());++i)settle();
                const auto params=canvas->menu(ink).value("panel").toMap().value("values").toMap();
                if(!check(qAbs(params.value("opacity").toDouble()-.5)<1e-8,"replacement changes shared settings"))return false;
                if(!canvas->hasActiveFocus())qWarning()<<"Focus probe"<<window->isActive()<<canvas->isEnabled()
                    <<visible("exampleToolPopup")<<window->activeFocusItem();
                return check(!visible("exampleToolPopup")&&canvas->hasActiveFocus(),"host restores drawing focus after dismissal");
            }
            if(!check(!opened&&!visible("radialQuickSettings")&&!visible("exampleToolPopup"),"empty profile has no fallback wheel"))return false;
            if(!check(canvas->setParameter(ink,"opacity",.65),"opted-in tool remains usable without the surface"))return false;
            send(QEvent::MouseButtonPress,{480,360},Qt::LeftButton,Qt::LeftButton);
            send(QEvent::MouseMove,{620,430},Qt::NoButton,Qt::LeftButton);
            send(QEvent::MouseButtonRelease,{700,500},Qt::LeftButton,Qt::NoButton);
            settle();
            const auto scene=canvas_detail::object(canvas_scene(ink.toUtf8().constData())).value("groups").toArray();
            if(!check(std::any_of(scene.cbegin(),scene.cend(),[](const auto &group){return group.toObject().value("object").isDouble();}),
                      "drawing commits through the frontend without a tool popup"))return false;
            const auto tools=canvas->tools();
            const auto layers=std::find_if(tools.begin(),tools.end(),[](const auto &tool){
                return tool.toMap().value("id")=="phenix.layers.manage";});
            return check(layers!=tools.end()&&layers->toMap().value("surfaces").toStringList()==QStringList{"canvas.surface.sidebar"}&&
                         !canvas->menu("phenix.layers.manage").contains("radial"),"sidebar-only tool has no wheel data");
        };
        if(!(exercise(0)&&exercise(1)&&exercise(2)&&exercise(3)&&exercise(4)))return 8;
        QSettings().setValue("ui/sidebarPins",QByteArray(R"(["phenix.selection.select","phenix.ink.eraser","phenix.geometry.construct.line","phenix.ink.pen"])"));
        return exercise(5)&&exercise(6)?0:8;
    }
    if(args.contains("--pen-context-test")){
        QTemporaryDir scratch;
        if(!scratch.isValid())return 8;
        QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,scratch.path());
        QQmlApplicationEngine engine;
        if(!loadShell(engine,appearance))return 8;
        auto *window=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
        auto *canvas=window?window->findChild<CanvasItem*>("canvasSurface"):nullptr;
        auto *bubble=window?window->findChild<QObject*>("canvasContextBubble"):nullptr;
        if(!canvas||!bubble||!canvas->open(QUrl::fromLocalFile(scratch.filePath("hold.canvas"))))return 8;
        window->resize(1024,720);
        window->requestActivate();canvas->forceActiveFocus();
        const auto pause=[](int ms){QEventLoop loop;QTimer::singleShot(ms,&loop,&QEventLoop::quit);loop.exec();};
        const auto check=[](bool pass,const char *label){
            std::fprintf(stderr,"Pen context: %s: %s\n",label,pass?"PASS":"FAIL");return pass;
        };
        QPointingDevice pen("Context test pen",916,QInputDevice::DeviceType::Stylus,
            QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,1,3);
        quint64 stamp=1000;
        const auto tablet=[&](QEvent::Type type,QPointF p){
            const auto scene=canvas->mapToScene(p);
            const bool released=type==QEvent::TabletRelease,move=type==QEvent::TabletMove;
            QTabletEvent event(type,&pen,scene,window->mapToGlobal(scene),released?0.:.4,0,0,0.,0.,0,
                Qt::NoModifier,move?Qt::NoButton:Qt::LeftButton,released?Qt::NoButton:Qt::LeftButton);
            event.setTimestamp(stamp+=20);
            QCoreApplication::sendEvent(window,&event);
        };
        const QString guide="phenix.geometry.construct.line",select="phenix.selection.select";
        const QPointF endpoint(320,270),other(550,270),body(502,270);
        const auto capture=[&](QPointF a,QPointF b){
            return canvas->action(guide,QVariantMap{{"construction",QVariantMap{
                {"kind","capture"},{"points",QVariantList{
                    QVariantMap{{"x",a.x()},{"y",a.y()}},QVariantMap{{"x",b.x()},{"y",b.y()}}}}}}});
        };
        if(!capture(endpoint,other))return 8;
        canvas->setTool(select);
        if(!canvas->setParameter(select,"scope","construction")||
           !canvas->action(select,QVariantMap{{"context","clear"}}))return 8;
        // The guide recipe also creates movable defining points. Select
        // just the line, not the group made by Select All.
        tablet(QEvent::TabletPress,body);
        tablet(QEvent::TabletRelease,body);
        if(!check(canvas_detail::object(canvas_pen_context_menu(select.toUtf8().constData(),endpoint.x(),endpoint.y())).isEmpty(),
                  "fixture selects a guide with an editable endpoint"))return 8;
        int openings=0;QVariantList offered;
        QObject::connect(canvas,&CanvasItem::contextRequested,&engine,[&](const QVariantList &sections,QPointF){
            ++openings;offered=sections;});
        const auto shown=[&]{return bubble->property("visible").toBool();};
        const auto waitOpened=[&]{
            for(int i=0;i<30&&!bubble->property("opened").toBool();++i)pause(20);
            pause(20); // allow the popup's queued focus handoff
        };
        const auto scene=[&]{return canvas_detail::object(canvas_scene(select.toUtf8().constData())).value("groups").toArray();};
        const auto original=scene();
        pause(40);
        tablet(QEvent::TabletPress,body);
        pause(700);
        if(!check(openings==1&&shown()&&offered.value(0).toMap().value("tool")==select,
                  "stationary selection hold opens the real context bubble"))return 8;
        tablet(QEvent::TabletMove,{504,315});
        tablet(QEvent::TabletRelease,{504,315});
        pause(40);
        if(!check(shown()&&openings==1&&scene()==original,"hold consumes the original release without editing"))return 8;
        waitOpened();
        if(!artifacts.isEmpty()&&(!QDir().mkpath(artifacts)||
           !window->grabWindow().save(artifacts+"/qt-pen-selection-context.png")))return 8;
        auto key=[&](Qt::Key code,Qt::KeyboardModifiers mods=Qt::NoModifier){
            for(const auto type:{QEvent::KeyPress,QEvent::KeyRelease}){
                QKeyEvent event(type,code,mods);
                QCoreApplication::sendEvent(window,&event);
            }
            pause(30);
        };
        auto focusedAction=[&](const QString &label){
            auto *item=window->activeFocusItem();
            if(!item||item->objectName()!="canvasContextAction"||item->height()<48.){
                std::fprintf(stderr,"Context focus is %s '%s' (height %.1f, active window %d) instead of action '%s'\n",
                             item?item->metaObject()->className():"missing",item?qPrintable(item->objectName()):"",
                             item?item->height():0.,window->isActive(),qPrintable(label));
                return false;
            }
            auto *info=QAccessible::queryAccessibleInterface(item);
            if(!info)return false;
            const auto actions=info->actionInterface()?info->actionInterface()->actionNames():QStringList{};
            const bool valid=info->role()==QAccessible::Button&&info->text(QAccessible::Name)==label&&
                info->text(QAccessible::Description)=="Selection"&&info->state().focusable&&info->state().focused&&
                actions.count(QAccessibleActionInterface::pressAction())==1;
            if(!valid)std::fprintf(stderr,"Accessible role %d name '%s' description '%s' focused %d focusable %d actions '%s'\n",
                                  int(info->role()),qPrintable(info->text(QAccessible::Name)),qPrintable(info->text(QAccessible::Description)),
                                  int(info->state().focused),int(info->state().focusable),qPrintable(actions.join(",")));
            return valid;
        };
        if(!check(focusedAction("Properties"),"opens on a named, full-size, screen-reader actionable first row"))return 8;
        key(Qt::Key_Backtab,Qt::ShiftModifier);
        if(!check(focusedAction("Delete"),"Shift+Tab wraps to the last action"))return 8;
        key(Qt::Key_Tab);
        if(!check(focusedAction("Properties"),"Tab wraps to the first action"))return 8;
        key(Qt::Key_Up);
        if(!check(focusedAction("Delete"),"Up wraps to the last action"))return 8;
        key(Qt::Key_Down);
        if(!check(focusedAction("Properties"),"Down wraps to the first action"))return 8;
        key(Qt::Key_Escape);
        pause(320);
        if(!check(!shown()&&canvas->hasActiveFocus(),"Escape dismisses and restores drawing focus"))return 8;
        tablet(QEvent::TabletPress,endpoint);
        pause(700);
        if(!check(openings==1&&!shown(),"hold on a movable endpoint does not open actions"))return 8;
        tablet(QEvent::TabletMove,{320,311});
        tablet(QEvent::TabletRelease,{320,311});
        pause(40);
        const bool endpointMoved=scene()!=original;
        canvas->undo();
        tablet(QEvent::TabletPress,body);
        tablet(QEvent::TabletRelease,body);
        if(!check(endpointMoved&&scene()==original,"held endpoint still drags and undoes normally"))return 8;
        tablet(QEvent::TabletPress,body);
        tablet(QEvent::TabletMove,{body.x(),body.y()+5.});
        tablet(QEvent::TabletMove,body);
        pause(700);
        tablet(QEvent::TabletRelease,body);
        if(!check(openings==1&&!shown(),"movement cancels the hold even if the pen returns to its origin"))return 8;
        canvas->setTool("phenix.ink.pen");
        const QPointF blank(710,405);
        tablet(QEvent::TabletPress,blank);
        pause(700);
        tablet(QEvent::TabletRelease,blank);
        if(!check(openings==1&&!shown(),"holding the ink tool never invokes global selection actions"))return 8;
        QKeyEvent temporaryDown(QEvent::KeyPress,Qt::Key_Q,Qt::NoModifier);
        QCoreApplication::sendEvent(window,&temporaryDown);
        tablet(QEvent::TabletPress,body);
        pause(700);
        if(!check(openings==2&&shown()&&offered.value(0).toMap().value("tool")==select&&
                  canvas->tool()=="phenix.ink.pen","temporary selection owns the hold without switching the active pen"))return 8;
        tablet(QEvent::TabletRelease,body);
        QKeyEvent temporaryUp(QEvent::KeyRelease,Qt::Key_Q,Qt::NoModifier);
        QCoreApplication::sendEvent(window,&temporaryUp);
        window->resize(1024,265);waitOpened();
        key(Qt::Key_Up);
        key(Qt::Key_Up);
        const auto *compactAction=window->activeFocusItem();
        const auto compactBottom=compactAction?compactAction->mapToScene({0,compactAction->height()}).y():-1.;
        const auto bubbleBottom=bubble->property("y").toReal()+bubble->property("height").toReal();
        if(!check(focusedAction("Duplicate")&&compactBottom<=bubbleBottom-7.,
                  "arrow navigation scrolls the focused action into the compact bubble"))return 8;
        const auto beforeDuplicate=scene();
        key(Qt::Key_Return);
        pause(320);
        if(!check(!shown()&&canvas->hasActiveFocus()&&scene()!=beforeDuplicate,
                  "Return runs the focused action and returns focus to the canvas"))return 8;
        canvas->undo();
        window->resize(1024,720);pause(50);
        if(!canvas->showContext(body))return 8;
        waitOpened();
        key(Qt::Key_Up);
        key(Qt::Key_Up);
        auto *duplicate=window->activeFocusItem();
        if(!check(focusedAction("Duplicate"),"same action is available to screen readers"))return 8;
        const auto beforeAccessible=scene();
        QAccessible::queryAccessibleInterface(duplicate)->actionInterface()->doAction(QAccessibleActionInterface::pressAction());
        pause(320);
        if(!check(!shown()&&canvas->hasActiveFocus()&&scene()!=beforeAccessible,
                  "native accessibility press invokes the same action"))return 8;
        canvas->undo();
        canvas->setTool(select);
        canvas->forceActiveFocus();
        tablet(QEvent::TabletPress,body);
        tablet(QEvent::TabletRelease,body);
        const int beforeKey=openings;
        key(Qt::Key_F10,Qt::ShiftModifier);
        waitOpened();
        if(!check(openings==beforeKey+1&&shown()&&offered.value(0).toMap().value("tool")==select&&
                  focusedAction("Properties"),
                  "Shift+F10 opens and focuses the explicit selection menu without a pointer hit"))return 8;
        if(!QMetaObject::invokeMethod(bubble,"close"))return 8;
        pause(280);
        if(!check(!shown()&&canvas->isEnabled(),"the keyboard popup is closed before the finger fixture"))return 8;
        if(!canvas->open(QUrl::fromLocalFile(scratch.filePath("mixed-touch.canvas"))))return 8;
        window->requestActivate();
        canvas->forceActiveFocus();
        canvas->setTool(select);
        const auto pointMap=[](qreal x,qreal y){return QVariantMap{{"x",x},{"y",y}};};
        const auto camera=canvas_detail::viewTransform(canvas->extensionView());
        const auto textScreen=camera.map(QPointF(550,285));
        if(!canvas->setParameter(select,"scope","artwork")||
           !canvas->setParameter(select,"selection_frame","axis")||
           !canvas->action("phenix.diagram.edit",QVariantMap{{"start",pointMap(340,260)},{"end",pointMap(480,360)}})||
           !canvas->action("phenix.text.edit",QVariantMap{{"action","paste"},{"screen",pointMap(textScreen.x(),textScreen.y())},{"text","A typed note"}})||
           !canvas->action(select,QVariantMap{{"context","all"}})||
           !canvas->action(select,QVariantMap{{"context","copy"}}))return 8;
        const auto mixedBefore=scene();
        auto *finger=new QPointingDevice("Mixed context finger",9171,QInputDevice::DeviceType::TouchScreen,
            QPointingDevice::PointerType::Finger,QInputDevice::Capability::Position,1,0,
            QString(),QPointingDeviceUniqueId(),QCoreApplication::instance());
        QWindowSystemInterface::registerInputDevice(finger);
        const auto local=camera.map(QPointF(340,300))-QPointF(20,0);
        const auto expected=canvas_detail::object(canvas_context_menu(select.toUtf8().constData(),local.x(),local.y(),true));
        const auto hit=canvas->mapToScene(local);
        const int beforeTouch=openings;
        for(const auto state:{QEventPoint::State::Pressed,QEventPoint::State::Released}){
            QWindowSystemInterface::TouchPoint contact;
            contact.id=1;contact.state=state;
            contact.area={QPointF(window->mapToGlobal(hit.toPoint()))-QPointF(5,5),QSizeF(10,10)};
            contact.normalPosition={hit.x()/window->width(),hit.y()/window->height()};
            contact.pressure=state==QEventPoint::State::Pressed?1.:0.;
            QWindowSystemInterface::handleTouchEvent<QWindowSystemInterface::SynchronousDelivery>(
                window,stamp+=740,finger,{contact});
            pause(state==QEventPoint::State::Pressed?700:130);
        }
        QVariantMap actions;
        for(const auto &section:offered){
            if(section.toMap().value("tool")!=select)continue;
            for(const auto &choice:section.toMap().value("menu").toMap().value("choices").toList()){
                const auto row=choice.toMap();
                actions[row.value("label").toString()]=row.value("input");
            }
        }
        const auto targets=actions.value("Copy").toMap().value("ids").toList();
        if(!check(openings==beforeTouch+1&&shown()&&targets.size()==2&&
                  actions.value("Cut").toMap().value("ids").toList()==targets&&
                  actions.value("Delete").toMap().value("ids").toList()==targets&&
                  actions.contains("Paste here")&&scene()==mixedBefore,
                  "finger hold at the edge offers actions for the entire mixed selection without editing it")){
            qWarning()<<"Mixed touch menu"<<local<<expected<<QJsonDocument::fromVariant(offered).toJson(QJsonDocument::Compact)
                      <<(openings-beforeTouch)<<shown()<<(scene()==mixedBefore);
            return 8;
        }
        return 0;
    }
    if(args.contains("--shape-accept-test")){
        QTemporaryDir scratch;
        if(!scratch.isValid())return 8;
        QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,scratch.path());
        QQmlApplicationEngine engine;
        if(!loadShell(engine,appearance))return 8;
        auto *window=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
        auto *canvas=window?window->findChild<CanvasItem*>("canvasSurface"):nullptr;
        if(!canvas)return 8;
        auto settle=[](){QEventLoop loop;QTimer::singleShot(40,&loop,&QEventLoop::quit);loop.exec();};
        auto check=[](bool pass,const QString &label){
            std::fprintf(stderr,"Shape Tab: %s %s\n",qPrintable(label),pass?"PASS":"FAIL");
            return pass;
        };
        auto tab=[&]{
            static ulong time=20000;
            for(const auto type:{QEvent::KeyPress,QEvent::KeyRelease}){
                QWindowSystemInterface::handleKeyEvent<QWindowSystemInterface::SynchronousDelivery>(
                    window,time+=20,type,Qt::Key_Tab,Qt::NoModifier);
            }
            settle();
        };
        auto accepts=[&]{const auto input=canvas->interaction().value("accept_adjustment");return input.isValid()&&!input.isNull();};
        auto pending=[&]{return canvas->interaction().value("pending").toBool();};
        int serial=0;
        auto start=[&](const QString &tool){
            if(!canvas->open(QUrl::fromLocalFile(scratch.filePath(QString::number(++serial)+".canvas"))))return false;
            canvas->setTool(tool);canvas->forceActiveFocus();
            return canvas->tool()==tool&&canvas->hasActiveFocus();
        };
        auto capture=[&](const QString &tool,std::initializer_list<QPointF> points){
            QVariantList coords;
            for(const auto point:points)coords.push_back(QVariantMap{{"x",point.x()},{"y",point.y()}});
            return canvas->action(tool,QVariantMap{{"construction",QVariantMap{{"kind","capture"},{"points",coords}}}});
        };
        auto acceptsNow=[&](const QString &label){
            if(!check(accepts(),label+" offers an actionable adjustment"))return false;
            tab();
            return check(!accepts()&&!pending()&&canvas->hasActiveFocus(),label+" Tab accepts without leaving canvas focus");
        };

        // This fixture sends the physical drawing and Tab events through
        // the actual Qt window. The matrix below also exercises each
        // provider's completed capture independent of pointer style.
        const QString line="phenix.geometry.line-tool";
        if(!start(line))return 8;
        const QPointF a(300,220),b(390,260);
        static ulong t=12000;
        auto mouse=[&](QEvent::Type phase,QPointF p,Qt::MouseButton trigger,Qt::MouseButtons held){
            QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                window,t+=20,p,QPointF(window->mapToGlobal(p.toPoint())),held,trigger,phase,Qt::NoModifier);
        };
        mouse(QEvent::MouseButtonPress,a,Qt::LeftButton,Qt::LeftButton);
        mouse(QEvent::MouseMove,b,Qt::NoButton,Qt::LeftButton);
        mouse(QEvent::MouseButtonRelease,b,Qt::LeftButton,Qt::NoButton);
        if(!acceptsNow("Quick line after pointer draw"))return 8;

        auto stroke=[&](QPointF from,QPointF to){
            mouse(QEvent::MouseButtonPress,from,Qt::LeftButton,Qt::LeftButton);
            mouse(QEvent::MouseMove,to,Qt::NoButton,Qt::LeftButton);
            mouse(QEvent::MouseButtonRelease,to,Qt::LeftButton,Qt::NoButton);
            settle();
        };
        for(const auto &tool:{line,QString("phenix.geometry.construct.line")}){
            canvas->setQuickDraw(false);
            if(!start(tool))return 8;
            stroke(a,b);
            if(!check(accepts(),tool+" selects for adjustment with Quick draw off"))return 8;
            const QPointF outside(420,340);
            stroke(outside,outside);
            if(!check(!accepts()&&!pending(),tool+" outside tap dismisses without starting a draft"))return 8;
            stroke(outside,{480,385});
            if(!check(accepts()&&canvas_undo()&&canvas_undo()&&!canvas_undo(),tool+" outside tap creates no undo entry"))return 8;

            canvas->setQuickDraw(true);
            if(!check(start(tool)&&canvas->quickDraw()&&QSettings().value("input/quickDraw").toBool(),
                     tool+" shares the persisted preference"))return 8;
            stroke(a,b);
            if(!check(!accepts()&&!pending(),tool+" commits without selecting in Quick draw"))return 8;
            stroke(b,{465,305});
            if(!check(!accepts()&&!pending()&&canvas_undo()&&canvas_undo()&&!canvas_undo(),
                     tool+" next stroke from the previous endpoint creates separate geometry"))return 8;
        }
        canvas->setQuickDraw(false);

        for(const auto *id:{"phenix.geometry.line-tool","phenix.geometry.circle-tool","phenix.geometry.rectangle-tool",
            "phenix.geometry.ellipse-tool","phenix.geometry.oval-tool","phenix.geometry.construct.line",
            "phenix.geometry.construct.circle","phenix.geometry.construct.rectangle","phenix.geometry.construct.ellipse",
            "phenix.geometry.construct.oval","phenix.geometry.construct.infinite-line","phenix.geometry.construct.ray"}){
            const auto tool=QString::fromUtf8(id);
            if(!check(start(tool)&&capture(tool,{{60,60},{143,109}}),tool+" captures")||!acceptsNow(tool))return 8;
        }
        for(const auto *id:{"phenix.geometry.cubic-tool","phenix.geometry.construct.cubic"}){
            const auto tool=QString::fromUtf8(id);
            if(!check(start(tool)&&canvas->setParameter(tool,"cubic_method","control-points")&&
                      capture(tool,{{60,60},{90,28},{122,124},{156,81}}),tool+" captures")||!acceptsNow(tool))return 8;
        }

        const auto statusItem=window->findChild<QObject*>("interactionStatusText");
        const auto visibleHint=[&](const QString &fragment){
            return statusItem&&statusItem->property("visible").toBool()&&
                statusItem->property("text").toString().contains(fragment);
        };
        const auto snapshot=[&](const QString &name){
            settle();
            if(artifacts.isEmpty())return true;
            const auto frame=window->grabWindow();
            return !frame.isNull()&&QDir().mkpath(artifacts)&&frame.save(artifacts+"/"+name+".png");
        };
        const QString point="phenix.geometry.construct.point",angle="phenix.geometry.construct.angle";
        if(!start(point))return 8;
        settle();
        mouse(QEvent::MouseMove,a,Qt::NoButton,Qt::NoButton);
        if(!check(visibleHint("Tap to place a point"),"Point first step is visible before a capture")||
           !snapshot("qt-construction-point-first-step"))return 8;
        stroke(a,a);
        if(!check(visibleHint("tap away to finish"),"Point tap enters an explicit adjustment stage"))return 8;
        const auto initialPalette=canvas->paletteDrawingDefaults();
        auto testPointPaper=[&](const QString &paper,const QColor &expected,const QString &frameName){
            auto palette=initialPalette;
            palette["paper"]=paper;
            canvas->setPaletteDrawingDefaults(palette);
            settle();
            const auto frame=window->grabWindow();
            if(frame.isNull())return false;
            const auto scale=frame.devicePixelRatio();
            const auto color=frame.pixelColor(QPoint(qRound(scale*a.x()),qRound(scale*a.y())));
            return canvas->effectivePaperColor()==QColor(paper)&&
                std::abs(color.red()-expected.red())<=5&&std::abs(color.green()-expected.green())<=5&&
                std::abs(color.blue()-expected.blue())<=5&&snapshot(frameName);
        };
        if(!check(testPointPaper("#162238",QColor(163,203,255),"qt-construction-point-device-dark"),
                  "device dark paper changes the on-canvas point accent")||
           !check(testPointPaper("#f8fbff",QColor(28,73,165),"qt-construction-point-device-light"),
                  "device light paper changes the on-canvas point accent"))return 8;
        canvas->setPaletteDrawingDefaults(initialPalette);
        if(!snapshot("qt-construction-point-adjusting")||!acceptsNow("Construction Point")||!start(point))return 8;
        const QString guide="phenix.geometry.construct.line";
        const auto addGuide=[&](QPointF from,QPointF to){
            return canvas->action(guide,QVariantMap{{"start",QVariantMap{{"x",from.x()},{"y",from.y()}}},
                                                     {"end",QVariantMap{{"x",to.x()},{"y",to.y()}}}});
        };
        if(!addGuide({250,220},{415,220})||!addGuide({300,170},{300,300}))return 8;
        stroke(a,a);
        auto *detach=qobject_cast<QQuickItem*>(window->findChild<QObject*>("interactionStatusSecondary"));
        if(!check(detach&&detach->isVisible()&&detach->property("text")=="Detach"&&
                  detach->width()>=detach->property("implicitContentWidth").toDouble()+
                      detach->property("leftPadding").toDouble()+detach->property("rightPadding").toDouble()&&
                  visibleHint("Follows both guides"),"crossing exposes a visible Detach action")||
           !snapshot("qt-construction-crossing-attached"))return 8;
        const auto button=detach->mapToScene({detach->width()/2,detach->height()/2});
        stroke(button,button);
        if(!check(!detach->isVisible()&&visibleHint("Drag the point")&&accepts(),
                  "Detach leaves the point selected and independently draggable")||
           !snapshot("qt-construction-crossing-detached")||!start(angle)||
           !capture(angle,{{80,120},{156,120}})||!check(pending()&&!accepts(),"incomplete Angle stays a draft"))return 8;
        tab();
        if(!check(pending()&&!accepts(),"Tab does not commit incomplete geometry"))return 8;
        canvas->forceActiveFocus();
        if(!capture(angle,{{80,120},{156,120},{130,72}})||!acceptsNow("Construction Angle"))return 8;
        if(!start(angle)||!addGuide({250,220},{415,220}))return 8;
        stroke(a,a);
        if(!check(pending()&&visibleHint("Guide sets first arm")&&detach->isVisible()&&
                  detach->property("text")=="Position only",
                  "Angle tap borrows the guide and exposes Position only")||
           !snapshot("qt-angle-borrow-guide"))return 8;
        mouse(QEvent::MouseMove,{360,160},Qt::NoButton,Qt::NoButton);
        if(!snapshot("qt-angle-borrow-preview"))return 8;
        stroke({360,160},{360,160});
        if(!check(accepts()&&!detach->isVisible(),"Angle tap commits the second arm")||
           !snapshot("qt-angle-borrow-committed"))return 8;

        if(!start(angle)||!addGuide({250,220},{415,220}))return 8;
        stroke(a,{390,280});
        if(!check(pending()&&!detach->isVisible(),"Angle drag from the same guide draws an independent arm"))return 8;
        stroke({380,170},{380,170});
        if(!acceptsNow("Independent Angle"))return 8;
        const QString rectangle="phenix.geometry.construct.rectangle";
        if(!start(rectangle)||!canvas->setParameter(rectangle,"free_orientation",true)||
           !addGuide({250,220},{415,220}))return 8;
        stroke(a,a);
        if(!check(pending()&&visibleHint("Segment reused"),"Rectangle tap reuses the full segment")||
           !snapshot("qt-rectangle-segment-picked"))return 8;
        const QPointF side(350,292);
        mouse(QEvent::MouseButtonPress,a,Qt::LeftButton,Qt::LeftButton);
        mouse(QEvent::MouseMove,side,Qt::NoButton,Qt::LeftButton);
        if(!snapshot("qt-rectangle-segment-drag"))return 8;
        mouse(QEvent::MouseButtonRelease,side,Qt::LeftButton,Qt::NoButton);
        settle();
        if(!check(accepts()&&!pending(),"Rectangle sideways drag commits a shape")||
           !snapshot("qt-rectangle-segment-committed"))return 8;
        if(!check(detach->isVisible()&&detach->property("text")=="Detach base",
                  "Rectangle exposes one action for both base bindings"))return 8;
        const QString normalSelect="phenix.selection.select";
        if(!canvas->action(guide,QVariantMap{{"construction",QVariantMap{{"kind","select"},{"id",1}}}}))return 8;
        canvas->setTool(normalSelect);
        if(!canvas->setParameter(normalSelect,"scope","construction")||
           !canvas->setParameter(normalSelect,"alignment_distance",0.))return 8;
        const auto guidePixels=[&](int row){
            const auto frame=window->grabWindow();
            if(frame.isNull())return 0;
            const auto scale=frame.devicePixelRatio();
            int hits=0;
            for(int x=315;x<400;++x){
                for(int y=row-2;y<=row+2;++y){
                    const auto p=frame.pixelColor(QPoint(qRound(x*scale),qRound(y*scale)));
                    const auto background=canvas->effectivePaperColor();
                    // Idle guides use a light stroke at reduced opacity,
                    // antialiased across two rows at 1x.
                    if(p.blue()>background.blue()+12&&p.blue()-p.red()>background.blue()-background.red()+8){++hits;break;}
                }
            }
            return hits;
        };
        settle();
        if(!snapshot("qt-rectangle-base-before-slide")||
           !check(guidePixels(292)>30,"Rectangle boundary is at the original position"))return 8;
        const QPointF baseContact(380,220), firstSlide(395,244), secondSlide(410,257);
        mouse(QEvent::MouseButtonPress,baseContact,Qt::LeftButton,Qt::LeftButton);
        for(const auto &[contact,row]:{std::pair{firstSlide,316},std::pair{secondSlide,329}}){
            mouse(QEvent::MouseMove,contact,Qt::NoButton,Qt::LeftButton);
            bool updated=false;
            for(int sample=0;sample<8&&!updated;++sample){
                settle();
                updated=guidePixels(row)>30&&guidePixels(292)<10;
            }
            if(!check(updated,"Rectangle boundary follows a base drag before release"))return 8;
        }
        if(!snapshot("qt-rectangle-base-moves-while-held"))return 8;
        mouse(QEvent::MouseButtonRelease,secondSlide,Qt::LeftButton,Qt::NoButton);
        settle();
        if(!check(guidePixels(329)>30&&guidePixels(292)<10,"Release keeps the same dependent preview position"))return 8;
        if(!canvas->setParameter(normalSelect,"scope","auto"))return 8;
        canvas->setTool(guide);
        canvas->setTool("phenix.navigation.pan");
        canvas->setTool(normalSelect);
        settle();
        if(!check(visibleHint("Geometry ·"),"Normal Auto follows Guides through Pan")||
           !snapshot("qt-normal-auto-construction"))return 8;
        canvas->setTool("phenix.ink.pen");
        canvas->setTool(normalSelect);
        settle();
        if(!check(visibleHint("Drawing ·"),"Normal Auto follows the pen, not the previous guide")||
           !snapshot("qt-normal-auto-artwork"))return 8;
        if(!canvas->setParameter(normalSelect,"scope","both"))return 8;
        canvas->setTool(guide);
        canvas->setTool(normalSelect);
        settle();
        if(!check(visibleHint("Drawing and geometry ·"),"Explicit Both overrides the last tool")||
           !canvas->setParameter(normalSelect,"scope","auto"))return 8;
        settle();
        if(!check(visibleHint("Geometry ·"),"Auto resumes following the current context"))return 8;





        const QString circle="phenix.geometry.circle-tool";
        if(!start(circle)||!canvas->setParameter(circle,"circle_method","square_bounds")||
           !capture(circle,{{62,63},{62,63}}))return 8;
        settle();
        if(!check(pending()&&!accepts()&&visibleHint("Invalid draft"),"invalid draft is visible but cannot commit")||
           !snapshot("qt-construction-invalid-draft"))return 8;
        if(!start(circle)||!canvas->setParameter(circle,"circle_method","square_bounds")||
           !capture(circle,{{62,63},{124,130}})||!check(pending()&&accepts(),"complete square-bounds draft can commit"))return 8;
        QQuickItem field(window->contentItem());
        field.setActiveFocusOnTab(true);field.forceActiveFocus();
        if(canvas->hasActiveFocus())return 8;
        tab();
        if(!check(pending()&&accepts(),"Tab outside the canvas does not commit the draft"))return 8;
        canvas->forceActiveFocus();
        if(!acceptsNow("Square-bounds Circle"))return 8;
        return 0;
    }
    if(args.contains("--palette-drawing-test")){
        QTemporaryDir scratch;
        if(!scratch.isValid())return 8;
        QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,scratch.path());
        appearance.setTestScheme(Qt::ColorScheme::Light);
        QQmlApplicationEngine engine;
        if(!loadShell(engine,appearance))return 8;
        auto *window=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
        auto *canvas=window?window->findChild<CanvasItem*>("canvasSurface"):nullptr;
        if(!canvas)return 8;
        const QString pencil="phenix.ink.pencil";
        const QString marker="phenix.ink.highlighter";
        auto settle=[](){QEventLoop loop;QTimer::singleShot(180,&loop,&QEventLoop::quit);loop.exec();};
        auto rgb=[&](const QString &tool){return canvas->menu(tool).value("panel").toMap().value("values").toMap().value("color").toList();};
        auto paper=[&]{return canvas->documentPaint().value("paper_rgb").toList();};
        auto check=[](bool pass,const char *label){
            std::fprintf(stderr,"Palette drawing: %s %s\n",label,pass?"PASS":"FAIL");
            return pass;
        };
        const auto open=[&](const char *name){return canvas->open(QUrl::fromLocalFile(scratch.filePath(name)));};
        const auto shot=[&](const char *name,const QColor &expected,const QColor &panel,const QColor &rail,
                            const QColor &desk=QColor()){
            settle();
            const auto frame=window->grabWindow();
            if(frame.isNull())return false;
            const auto scale=frame.devicePixelRatio();
            const auto pixel=[&](int x,int y){return frame.pixelColor(qRound(x*scale),qRound(y*scale));};
            const auto paperPixel=pixel(desk.isValid()?670:800,420);
            const auto deskPixel=pixel(995,420);
            if(!check(paperPixel==expected&&pixel(125,510)==panel&&pixel(18,510)==rail&&
                      (!desk.isValid()||deskPixel==desk),
                      "rendered paper, pasteboard, settings, and rail match the palette")){
                qWarning()<<"Sampled paper/desk/settings/rail"<<paperPixel<<deskPixel<<pixel(125,510)<<pixel(18,510);
                return false;
            }
            if(artifacts.isEmpty())return true;
            QDir().mkpath(artifacts);
            return frame.save(artifacts+"/"+name+".png");
        };
        const QVariantList lattePaper{239,241,245},lattePencil{76,79,105};
        const QVariantList mochaPaper{30,30,46},mochaPencil{205,214,244};
        const auto fixedLatte=QJsonDocument::fromJson(R"({"presets":{},"active":null,"paper":{"slot":null,"fallback":[239,241,245]}})").object().toVariantMap();
        if(!open("plain.canvas"))return 8;
        const auto markerColor=rgb(marker);
        canvas->enablePaletteDrawingDefaults();
        settle();
        if(!check(paper().isEmpty()&&canvas->effectivePaperColor()==QColor("#eff1f5")&&rgb(pencil)==lattePencil,
                  "paper without a fixed color follows Latte")||
           !open("new.canvas")||!check(paper().isEmpty()&&canvas->effectivePaperColor()==QColor("#eff1f5")&&
                  rgb(pencil)==lattePencil&&rgb(marker)==markerColor,
                  "new notebook follows device paper and pencil without storing RGB; highlighter remains independent"))return 8;
        auto sketch=[&]{
            canvas->setTool(pencil);
            const QList<QPointF> points{{530,330},{555,314},{583,303},{615,300},{647,306},
                {674,320},{699,339},{725,353},{750,354},{775,344},{805,323},{835,304}};
            static ulong time=2000;
            auto pointer=[&](QEvent::Type type,QPointF p,Qt::MouseButton button,Qt::MouseButtons buttons){
                time+=12;
                QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                    window,time,p,QPointF(window->mapToGlobal(p.toPoint())),buttons,button,type,Qt::NoModifier);
            };
            pointer(QEvent::MouseButtonPress,points.first(),Qt::LeftButton,Qt::LeftButton);
            for(const auto point:points)pointer(QEvent::MouseMove,point,Qt::NoButton,Qt::LeftButton);
            pointer(QEvent::MouseButtonRelease,points.last(),Qt::LeftButton,Qt::NoButton);
            settle();
        };
        const auto openSettings=[&]{
            QQmlExpression reveal(qmlContext(window),window,QStringLiteral(
                "toggleDockSettings(activeToolDescriptor,false,false); requestSidebar('full'); syncToolSettings();"));
            reveal.evaluate();
            settle();
            return !reveal.hasError() && window->property("fullSettings").toBool();
        };
        sketch();
        if(!openSettings()||
           !shot("qt-latte-drawing-defaults",QColor("#eff1f5"),QColor("#e6e9ef"),QColor("#dce0e8")))return 8;
        appearance.setTestScheme(Qt::ColorScheme::Dark);
        settle();
        if(!check(paper().isEmpty()&&canvas->effectivePaperColor()==QColor("#1e1e2e")&&rgb(pencil)==mochaPencil,
                  "infinite paper changes to Mocha without editing the notebook")||
           !canvas->setDocumentPaint(fixedLatte))return 8;
        settle();
        if(!check(paper()==lattePaper&&canvas->effectivePaperColor()==QColor("#eff1f5")&&rgb(pencil)==mochaPaper,
                  "fixed light paper stays light and receives a contrasting pencil")||
           !canvas->addNotebookPage({{"size","iso"},{"number",4}})||
           !check(paper().isEmpty()&&canvas->effectivePaperColor()==QColor("#1e1e2e")&&rgb(pencil)==mochaPencil,
                  "new A4 page uses the device theme, not the other page's fixed color"))return 8;
        if(!openSettings()||
           !shot("qt-mocha-finite-paper",QColor("#1e1e2e"),QColor("#181825"),QColor("#11111b"),QColor("#11111b")))return 8;
        if(!canvas->setParameter(pencil,"color",mochaPencil)||
           !check(QSettings().value("ui/explicitBrushColors").toMap().value(pencil).toList()==mochaPencil,
               "same-value pencil choice is saved as explicit"))return 8;
        appearance.setTestScheme(Qt::ColorScheme::Light);
        settle();
        if(!check(paper().isEmpty()&&canvas->effectivePaperColor()==QColor("#eff1f5")&&rgb(pencil)==mochaPencil,
                  "finite paper follows Latte while the explicit pencil color remains saved")||
           !shot("qt-latte-finite-paper",QColor("#eff1f5"),QColor("#e6e9ef"),QColor("#dce0e8"),QColor("#ccd0da"))||
           !canvas->selectNotebookPage("1")||
           !check(paper()==lattePaper&&rgb(pencil)==mochaPencil,"explicit pencil survives page switch")||
           !open("new.canvas")||
           !check(paper()==lattePaper&&rgb(pencil)==mochaPencil,"paper and chosen pencil survive reopening")||
           !canvas->usePaletteForeground(pencil,"color")||
           !check(rgb(pencil)==lattePencil,"explicit pencil choice can return to the palette default"))return 8;
        QQmlExpression optIn(qmlContext(window),window,QStringLiteral(
            "(()=>{const name='Drawing colors'; if(!createPalette(name,[]))return false;"
            " const variant=Object.assign({},themeRoles,{paper:'#203336',pencil:'#f6eadb'});"
            " setPaletteTheme(name,{light:variant,dark:variant}); selectThemePalette(name);"
            " return themePaletteName===name})()"));
        if(!optIn.evaluate().toBool()||!open("custom.canvas")||
           !check(paper().isEmpty()&&canvas->effectivePaperColor()==QColor("#203336")&&rgb(pencil)==QVariantList{246,234,219},
               "custom paper and pencil roles are independent of chrome"))return 8;
        return 0;
    }
    if(args.contains("--rotation-sweep-test")){
        QTemporaryDir scratch;
        if(!scratch.isValid())return 8;
        QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,scratch.path());
        if(qEnvironmentVariableIsSet("CANVAS_RECORD_LIGHT_THEME"))
            appearance.setTestScheme(Qt::ColorScheme::Light);
        QQmlApplicationEngine engine;
        if(!loadShell(engine,appearance))return 8;
        auto *window=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
        auto *canvas=window?window->findChild<CanvasItem*>("canvasSurface"):nullptr;
        if(!canvas||!canvas->open(QUrl::fromLocalFile(scratch.filePath("rotation.canvas"))))return 8;
        canvas->setFingerDraw(false);
        canvas->setRotationEnabled(true);
        canvas->setSnapViewPan(false);
        canvas->setSnapViewZoom(false);
        canvas->setSnapViewRotation(true);
        window->requestActivate();canvas->forceActiveFocus();
        const auto settle=[](int ms=20){QEventLoop loop;QTimer::singleShot(ms,&loop,&QEventLoop::quit);loop.exec();};
        settle(90);
        const auto check=[](bool pass,const char *label){
            std::fprintf(stderr,"Rotation sweep: %s: %s\n",label,pass?"PASS":"FAIL");
            return pass;
        };
        auto *device=new QPointingDevice("Rotation sweep touchscreen",3951,QInputDevice::DeviceType::TouchScreen,
            QPointingDevice::PointerType::Finger,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,
            2,0,QString(),QPointingDeviceUniqueId(),QCoreApplication::instance());
        QWindowSystemInterface::registerInputDevice(device);
        using State=QEventPoint::State;
        const QPointF pivot{canvas->width()*.54,canvas->height()*.52};
        const auto points=[&](double angle,double ratio,QPointF center){
            const auto rad=angle*canvas_zoom::degree;
            const QPointF h(ratio*118.*std::cos(rad),ratio*118.*std::sin(rad));
            return std::array<QPointF,2>{center-h,center+h};
        };
        const auto matrix=[&]{
            const auto m=canvas->documentToItem();
            return QTransform(m[0].toDouble(),m[1].toDouble(),m[2].toDouble(),m[3].toDouble(),m[4].toDouble(),m[5].toDouble());
        };
        ulong time=9000;
        const auto recording=qEnvironmentVariable("CANVAS_RECORD_ROTATION_DIR");
        if(!recording.isEmpty()&&!QDir().mkpath(recording))return 8;
        if(!recording.isEmpty()){
            // Draw directly on the real surface for the recorded overlay replay.
            const auto ink=[&](std::initializer_list<QPointF> offsets){
                const auto send=[&](QEvent::Type phase,QPointF offset,Qt::MouseButton trigger,Qt::MouseButtons held){
                    const auto at=canvas->mapToScene(pivot+offset);
                    QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                        window,time+=20,at,QPointF(window->mapToGlobal(at.toPoint())),held,trigger,phase,Qt::NoModifier);
                };
                send(QEvent::MouseButtonPress,*offsets.begin(),Qt::LeftButton,Qt::LeftButton);
                for(const auto offset:offsets)send(QEvent::MouseMove,offset,Qt::NoButton,Qt::LeftButton);
                send(QEvent::MouseButtonRelease,*std::prev(offsets.end()),Qt::LeftButton,Qt::NoButton);
            };
            ink({{-142,8},{-104,-74},{-66,-36},{-14,-104},{16,-72},{53,-103},{97,-40},{135,-74},{160,4}});
            ink({{-151,21},{-90,31},{-52,16},{-7,36},{41,21},{87,33},{131,16},{165,22}});
            ink({{-123,57},{-76,46},{-25,59},{20,46},{71,58},{113,43},{143,58}});
            settle();
        }

        const auto frame=[&](State state,double angle,double ratio,QPointF center,ulong delay){
            QList<QWindowSystemInterface::TouchPoint> input;
            int id=0;
            for(const auto &at:points(angle,ratio,center)){
                QWindowSystemInterface::TouchPoint contact;
                const auto scene=canvas->mapToScene(at);
                contact.id=++id;
                contact.area=QRectF(QPointF(window->mapToGlobal(QPoint(0,0)))+scene-QPointF(5,5),QSizeF(10,10));
                contact.normalPosition=QPointF(scene.x()/window->width(),scene.y()/window->height());
                contact.pressure=1.;contact.state=state;
                input.append(contact);
            }
            QWindowSystemInterface::handleTouchEvent<QWindowSystemInterface::SynchronousDelivery>(
                window,time+=delay,device,input);
            settle();
        };
        const auto cancel=[&]{
            QWindowSystemInterface::handleTouchCancelEvent(window,time+=60,device);
            QWindowSystemInterface::flushWindowSystemEvents();settle();
        };
        const auto nearAngle=[&](double degrees,double margin=.17){
            return std::abs(std::remainder(canvas->viewRotation()/canvas_zoom::degree-degrees,360.))<margin;
        };
        // The page follows a twist only after these first degrees.
        constexpr double twist=canvas_zoom::twistThreshold/canvas_zoom::degree;
        const auto prepare=[&](double initial){
            if(!canvas->resetViewRotation()||!canvas->resetViewZoom())return false;
            if(initial==0.)return true;
            frame(State::Pressed,0.,1.,pivot,35);
            // Set the reference angle without arming a detent.
            frame(State::Updated,initial+std::copysign(twist,std::remainder(initial,360.)),1.,pivot,8);
            cancel();
            return nearAngle(initial);
        };
        for(bool reverse:{false,true})for(bool fast:{false,true}){
            const auto start=reverse?295.:65., sign=reverse?-1.:1.;
            if(!check(prepare(start),"preparation keeps the requested initial angle"))return 8;
            frame(State::Pressed,0.,1.,pivot,35);
            std::vector<int> catches;
            bool held=false,freeTracks=true;
            for(int i=2;i<=230;i+=2){
                frame(State::Updated,sign*(i+twist),1.,pivot,fast?8:118);
                const auto now=canvas->viewRotationSnapLatched();
                if(now&&!held)catches.push_back((int(std::lround(canvas->viewRotation()/canvas_zoom::degree))+360)%360);
                held=now;
                if(fast&&i>8)freeTracks=freeTracks&&nearAngle(start+sign*i);
                if(!recording.isEmpty()&&!window->grabWindow().save(QString("%1/%2-%3-%4.png")
                    .arg(recording,reverse?"reverse":"forward",fast?"fast":"slow")
                    .arg(i/2,4,10,QChar('0'))))return 8;
            }
            const auto expected=fast?std::vector<int>{}:reverse?std::vector<int>{270,225,180,135,90}
                                                             :std::vector<int>{90,135,180,225,270};
            const bool pass=catches==expected&&!held&&freeTracks&&nearAngle(start+sign*230);
            if(!pass){
                std::fprintf(stderr,"  Capture order:");
                for(int value:catches)std::fprintf(stderr," %d",value);
                std::fprintf(stderr,"; end angle %.2f, held %d, free tracks %d\n",
                             canvas->viewRotation()/canvas_zoom::degree,held,freeTracks);
            }
            if(!check(pass,fast?(reverse?"fast reverse stays free":"fast clockwise stays free"):
                   (reverse?"slow reverse catches and releases all five":"slow clockwise catches and releases all five")))return 8;
            cancel();
        }

        for(const double start:{0.,4.}){
            if(!prepare(start))return 8;
            frame(State::Pressed,0.,1.,pivot,35);
            double turned=start;
            bool forward=true;
            for(double i=.5;i<=12.;i+=.5){
                frame(State::Updated,i,1.,pivot,60);
                const auto now=canvas->viewRotation()/canvas_zoom::degree;
                forward=forward&&now>=turned-1.e-6;
                turned=now;
            }
            if(!check(forward&&nearAngle(start+12.-twist,.6),"a slow twist leaves the angle it starts at without a catch or a jump back"))return 8;
            cancel();
        }
        canvas->setSnapViewRotation(false);
        if(!prepare(0.))return 8;
        auto *guide=window->findChild<QObject*>("viewportGuide");
        auto *angles=window->findChild<QQuickItem*>("viewportAngleScale");
        if(!guide||!angles)return 8;
        settle(260); // The last sweep's marks have faded.
        const auto pinched=matrix().inverted().map(pivot);
        frame(State::Pressed,0.,1.,pivot,40);
        frame(State::Updated,4.,.89,pivot,150);
        if(!check(nearAngle(0.,1.e-6)&&std::abs(canvas->viewScale()-.89)<.003&&!angles->isVisible()&&
                  QLineF(matrix().map(pinched),pivot).length()<.5,
                  "the small twist in a pinch neither turns the page nor shows the angles"))return 8;
        frame(State::Updated,25.,.89,pivot,150);
        const auto label=[&](const char *name){
            const auto find=[&](auto &&self,QQuickItem *item)->QQuickItem*{
                if(item->objectName()==QLatin1String(name))return item;
                for(auto *child:item->childItems())if(auto *found=self(self,child))return found;
                return nullptr;
            };
            return find(find,window->contentItem());
        };
        const auto *value=label("viewportAngleValue");
        const auto *ahead=label("viewportAngleLabel-45"),*behind=label("viewportAngleLabel--45");
        if(!check(nearAngle(20.)&&angles->isVisible()&&value&&value->property("text").toString()==QStringLiteral("20°")&&
                  ahead&&ahead->property("text").toString()==QStringLiteral("−45°")&&
                  behind&&behind->property("text").toString()==QStringLiteral("45°"),
                  "a clear twist turns the page and reads positive when clockwise"))return 8;
        // Each mark sits on a line through the pivot, at its page angle.
        const auto offset=[&](const QQuickItem *item){
            return item->mapToScene({item->width()/2.,item->height()/2.})-canvas->mapToScene(pivot);
        };
        const auto *line=label("viewportAngleMark-45");
        const auto direction=[&](const QQuickItem *item){
            const auto at=offset(item);
            return std::atan2(at.y(),at.x())/canvas_zoom::degree;
        };
        const bool marks=std::abs(direction(behind)+25.)<1.&&std::abs(direction(ahead)-65.)<1.&&line&&std::abs(direction(line)-65.)<1.&&std::abs(offset(value).y())<1.;
        if(!marks)std::fprintf(stderr,"  marks at %.2f and %.2f, value %.2f off the horizontal\n",
            direction(behind),direction(ahead),offset(value).y());
        if(!check(marks,"marks turn with the page while the horizontal stays level"))return 8;
        if(!artifacts.isEmpty()){
            QDir().mkpath(artifacts);
            if(!window->grabWindow().save(artifacts+"/qt-rotation-20.png"))return 8;
        }
        cancel();

        canvas->setSnapViewRotation(true);
        canvas->setSnapViewZoom(true);
        if(!prepare(0.))return 8;
        const auto startMatrix=matrix().inverted();
        const auto midpoint=startMatrix.map(pivot);
        const QPointF moved=pivot+QPointF(16.,-11.);
        const auto midAt=[&](QPointF p){return QLineF(matrix().map(midpoint),p).length()<.5;};
        const auto nearZoom=[&](double s){return std::abs(canvas->viewScale()-s)<.003;};
        frame(State::Pressed,0.,1.,pivot,40);
        frame(State::Updated,55.,.82,pivot,9);
        frame(State::Updated,89.,.86,pivot,9);
        frame(State::Updated,93.,.88,pivot,250);
        frame(State::Updated,96.,.94,pivot,200);
        if(!check(canvas->viewRotationSnapLatched()&&nearAngle(90.)&&nearZoom(.94)&&!canvas->viewZoomSnapLatched()&&midAt(pivot),
                  "zoom continues independently while the angle is held"))return 8;
        frame(State::Updated,97.,.994,pivot,450);
        frame(State::Updated,97.2,.995,moved,110);
        const bool both=canvas->viewRotationSnapLatched()&&canvas->viewZoomSnapLatched()&&nearAngle(90.)&&nearZoom(1.)&&midAt(moved);
        if(!both)std::fprintf(stderr,"  angle %.3f (held %d), zoom %.5f (held %d), midpoint error %.3f\n",
            canvas->viewRotation()/canvas_zoom::degree,canvas->viewRotationSnapLatched(),
            canvas->viewScale(),canvas->viewZoomSnapLatched(),QLineF(matrix().map(midpoint),moved).length());
        const auto circle=[&](double zoom){
            return std::abs(guide->property("activeRadius").toDouble()-118.*zoom)<.4;
        };
        if(!check(both&&circle(1.),"the circle rests on the held zoom, not on the fingers"))return 8;
        if(!check(both,"returning to the starting zoom can hold both snaps while midpoint pans"))return 8;
        frame(State::Updated,107.,.995,moved,150);
        frame(State::Updated,113.,1.005,moved,200);
        if(!check(!canvas->viewRotationSnapLatched()&&canvas->viewZoomSnapLatched()&&nearAngle(108.)&&nearZoom(1.)&&midAt(moved),
                  "rotation releases and turns while zoom stays held"))return 8;
        frame(State::Updated,113.,1.08,moved,500);
        if(!check(!canvas->viewRotationSnapLatched()&&!canvas->viewZoomSnapLatched()&&nearAngle(108.)&&nearZoom(1.08)&&midAt(moved),
                  "after release both follow the fingers again around their midpoint"))return 8;
        cancel();
        return 0;
    }
    if(args.contains("--page-swipe-test")){
        QTemporaryDir scratch;
        if(!scratch.isValid())return 8;
        QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,scratch.path());
        QQmlApplicationEngine engine;
        if(!loadShell(engine,appearance))return 8;
        auto *window=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
        auto *canvas=window?window->findChild<CanvasItem*>("canvasSurface"):nullptr;
        if(!canvas||!canvas->open(QUrl::fromLocalFile(scratch.filePath("pages.canvas"))))return 8;
        canvas->setFingerDraw(false);
        canvas->setTool("phenix.ink.pen");
        const auto settle=[](){QEventLoop loop;QTimer::singleShot(70,&loop,&QEventLoop::quit);loop.exec();};
        const auto check=[](bool pass,const char *label){
            std::fprintf(stderr,"Page swipe: %s: %s\n",label,pass?"PASS":"FAIL");
            return pass;
        };
        auto active=[&]{return canvas->notebookPages().value("active").toString();};
        auto *device=new QPointingDevice("Page turn touchscreen",3950,QInputDevice::DeviceType::TouchScreen,
            QPointingDevice::PointerType::Finger,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,
            5,0,QString(),QPointingDeviceUniqueId(),QCoreApplication::instance());
        QWindowSystemInterface::registerInputDevice(device);
        using State=QEventPoint::State;
        struct Point {int id;State state;QPointF delta;};
        ulong time=9000;
        auto frame=[&](std::initializer_list<Point> contacts,ulong delay=35){
            QList<QWindowSystemInterface::TouchPoint> points;
            for(const auto &[id,state,delta]:contacts){
                const QPointF at=QPointF(620+36*id,340+18*id)+delta;
                QWindowSystemInterface::TouchPoint contact;
                contact.id=id;
                contact.area={QPointF(window->mapToGlobal(at.toPoint()))-QPointF(5,5),QSizeF(10,10)};
                contact.normalPosition={at.x()/window->width(),at.y()/window->height()};
                contact.pressure=state==State::Released?0.:1.;
                contact.state=state;
                points.append(contact);
            }
            QWindowSystemInterface::handleTouchEvent<QWindowSystemInterface::SynchronousDelivery>(
                window,time+=delay,device,points);
            // Qt Quick coalesces updates before a frame. Let it process
            // each sample so a later valid-looking frame cannot hide the
            // intermediate pinch or divergent contact in this replay.
            settle();
        };
        auto together=[&](State state,QPointF delta){
            frame({{1,state,delta},{2,state,delta},{3,state,delta}});
        };
        auto swipe=[&](QPointF delta){
            together(State::Pressed,{});
            together(State::Updated,delta*.45);
            together(State::Updated,delta);
            together(State::Released,delta);
            settle();
        };
        window->requestActivate();canvas->forceActiveFocus();
        const auto key=[&](int code,Qt::KeyboardModifiers modifiers=Qt::NoModifier,bool repeat=false){
            QKeyEvent press(QEvent::KeyPress,code,modifiers,QString(),repeat);
            QCoreApplication::sendEvent(window,&press);
            QKeyEvent release(QEvent::KeyRelease,code,modifiers);
            QCoreApplication::sendEvent(window,&release);
            settle();
        };
        auto *pageSize=window->findChild<QObject*>("notebookPageSizeDialog");
        const auto addOpen=[&]{return pageSize&&pageSize->property("opened").toBool();};
        const auto pageCount=[&]{return canvas->notebookPages().value("pages").toList().size();};
        const QPointF left(-170,5),right(175,4);
        if(!check(canvas->threeFingerPageSwipe()&&pageSize&&pageCount()==1,"page swipe is enabled by default on a new single-page notebook"))return 8;
        swipe(right);
        if(!check(active()=="1"&&!addOpen(),"right swipe at the first page never opens Add page"))return 8;
        swipe(left);
        if(!check(active()=="1"&&pageCount()==1&&addOpen()&&pageSize->property("adding").toBool(),
                  "left swipe on a single page opens Add page without appending"))return 8;
        key(Qt::Key_Escape);
        if(!check(active()=="1"&&pageCount()==1&&!addOpen(),"cancel leaves the single-page notebook untouched"))return 8;
        for(int i=0;i<3;++i)if(!canvas->addNotebookPage({{"size","infinite"}}))return 8;
        if(!canvas->selectNotebookPage("1"))return 8;
        key(Qt::Key_PageUp);
        if(!check(active()=="1","Page Up at the first page leaves the notebook in place"))return 8;
        key(Qt::Key_PageDown);
        auto *notice=window->findChild<QObject*>("pageTurnNotice");
        if(!check(active()=="2"&&notice&&notice->property("visible").toBool()&&
                  notice->property("text").toString()=="Page 2 of 4","Page Down advances with visible confirmation"))return 8;
        key(Qt::Key_PageDown,Qt::NoModifier,true);
        key(Qt::Key_PageDown,Qt::ControlModifier);
        if(!check(active()=="2","holding or modifying Page Down does not skip pages"))return 8;
        key(Qt::Key_PageUp);
        if(!check(active()=="1","Page Up goes back one page"))return 8;
        if(!canvas->selectNotebookPage("2"))return 8;
        settle();
        together(State::Pressed,{});
        together(State::Updated,left*.5);
        together(State::Updated,left);
        together(State::Updated,left*1.25);
        if(!check(active()=="2","no page turn while fingers are still down"))return 8;
        together(State::Released,left*1.25);
        settle();
        if(!check(active()=="3"&&notice&&notice->property("visible").toBool()&&
                  notice->property("text").toString()=="Page 3 of 4","left turn advances one page and announces position"))return 8;
        if(!artifacts.isEmpty()){
            QDir().mkpath(artifacts);
            if(!window->grabWindow().save(artifacts+"/qt-page-swipe-confirmation.png"))return 8;
        }

        // Natural staggered placement and lift, with contact list reordered.
        frame({{1,State::Pressed,{}}});
        frame({{2,State::Pressed,{}},{1,State::Stationary,{}}});
        frame({{3,State::Pressed,{}},{1,State::Stationary,{}},{2,State::Stationary,{}}});
        together(State::Updated,right);
        frame({{3,State::Released,right},{2,State::Stationary,right},{1,State::Stationary,right}});
        frame({{1,State::Stationary,right},{2,State::Released,right}});
        frame({{1,State::Released,right}});
        settle();
        if(!check(active()=="2","staggered right swipe goes back exactly one page"))return 8;

        swipe({2,170});
        if(!check(active()=="2","vertical swipe is rejected"))return 8;
        together(State::Pressed,{});
        frame({{1,State::Updated,left},{2,State::Updated,{}},{3,State::Updated,left}});
        together(State::Updated,left);together(State::Released,left);
        if(!check(active()=="2","spread contacts cannot rearm as a swipe"))return 8;
        frame({{1,State::Pressed,{}},{2,State::Pressed,{}},{3,State::Pressed,{}},{4,State::Pressed,{}}});
        frame({{1,State::Updated,left},{2,State::Updated,left},{3,State::Updated,left},{4,State::Updated,left}});
        frame({{1,State::Released,left},{2,State::Released,left},{3,State::Released,left},{4,State::Released,left}});
        if(!check(active()=="2","four fingers cannot turn a page"))return 8;

        // In a pure two-finger pan nothing zooms, so the circle stays as wide
        // as the contacts and follows their midpoint.
        const auto panScale=canvas->viewScale();
        const auto panRotation=canvas->viewRotation();
        auto *guide=window->findChild<QQuickItem*>("viewportZoomActiveRing");
        auto *rings=window->findChild<QQuickItem*>("viewportZoomRings");
        const auto guideTracks=[&](QPointF one,QPointF two){
            return guide&&guide->isVisible()&&
                std::abs(guide->width()-QLineF(one,two).length())<4.1&&
                QLineF(guide->mapToScene({guide->width()/2,guide->height()/2}),(one+two)*.5).length()<2.1;
        };
        const auto recording=qEnvironmentVariable("CANVAS_RECORD_FRAMES_DIR");
        if(!recording.isEmpty()){
            // Draw a real sample on the active page so proof shows how the
            // translucent guides compose over ink, not only a blank view.
            auto draw=[&](std::initializer_list<QPointF> points){
                auto mouse=[&](QEvent::Type phase,QPointF at,Qt::MouseButton trigger,Qt::MouseButtons held){
                    QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                        window,time+=20,at,QPointF(window->mapToGlobal(at.toPoint())),held,trigger,phase,Qt::NoModifier);
                };
                mouse(QEvent::MouseButtonPress,*points.begin(),Qt::LeftButton,Qt::LeftButton);
                for(const auto at:points)mouse(QEvent::MouseMove,at,Qt::NoButton,Qt::LeftButton);
                mouse(QEvent::MouseButtonRelease,*std::prev(points.end()),Qt::LeftButton,Qt::NoButton);
            };
            draw({{484,369},{520,320},{561,349},{616,280},{648,311},{688,276},{735,339},{779,297},{810,356},{852,320},{888,365}});
            draw({{473,408},{514,419},{559,401},{613,421},{661,409},{707,424},{754,407},{810,411},{853,398},{899,412}});
            draw({{498,452},{547,442},{588,463},{644,446},{686,459},{737,440},{791,458},{835,453}});
            settle();
        }
        int recordingFrame=0;
        const auto record=[&]{
            if(recording.isEmpty())return true;
            QDir().mkpath(recording);
            return window->grabWindow().save(QString("%1/frame-%2.png").arg(recording).arg(recordingFrame++,4,10,QChar('0')));
        };
        const QPointF one{656.,358.},two{692.,376.},pan{34.,-48.};
        frame({{1,State::Pressed,{}},{2,State::Pressed,{}}});
        if(!check(rings&&!rings->isVisible()&&guideTracks(one,two),
                  "a narrow start shows a narrow circle and no zoom levels yet"))return 8;
        if(!artifacts.isEmpty()){
            QDir().mkpath(artifacts);
            if(!window->grabWindow().save(artifacts+"/qt-navigation-narrow-start.png"))return 8;
        }
        QWindowSystemInterface::handleTouchCancelEvent(window,time+=35,device);
        QWindowSystemInterface::flushWindowSystemEvents();settle();
        const QPointF wideLeft{-50.,0.},wideRight{50.,0.};
        frame({{1,State::Pressed,wideLeft},{2,State::Pressed,wideRight}});
        if(!check(guideTracks(one+wideLeft,two+wideRight)&&!rings->isVisible(),
                  "a wider start shows a wider circle"))return 8;
        if(!artifacts.isEmpty()&&!window->grabWindow().save(artifacts+"/qt-navigation-wide-start.png"))return 8;
        if(!record())return 8;
        QWindowSystemInterface::handleTouchCancelEvent(window,time+=35,device);
        QWindowSystemInterface::flushWindowSystemEvents();settle();
        frame({{1,State::Pressed,{}},{2,State::Pressed,{}}});
        if(!record())return 8;
        frame({{1,State::Updated,pan},{2,State::Updated,pan}},180);
        if(!check(guideTracks(one+pan,two+pan)&&std::abs(canvas->viewScale()-panScale)<1.e-8&&
                std::abs(canvas->viewRotation()-panRotation)<1.e-8,
                "pure two-finger pan follows physical contacts without zooming or rotating"))return 8;
        if(!artifacts.isEmpty()){
            QDir().mkpath(artifacts);
            if(!window->grabWindow().save(artifacts+"/qt-navigation-contact-guide.png"))return 8;
        }
        if(!record())return 8;
        const auto scaleBeforeMotion=canvas->viewScale();
        const auto viewBeforeMotion=canvas->extensionView();
        QWindowSystemInterface::handleTouchCancelEvent(window,time+=35,device);
        QWindowSystemInterface::flushWindowSystemEvents();
        {QEventLoop fade;QTimer::singleShot(320,&fade,&QEventLoop::quit);fade.exec();}
        if(!check(!guide->isVisible(),"touch cancellation removes the guide and releases the gesture"))return 8;
        // Stationary midpoint isolates ring movement from translation. Start
        // wide enough that there is ample physical separation in both paths.
        auto pinch=[&](double factor,const std::string &chapter){
            const auto center=(one+two)*.5;
            const auto half=(two-one)*1.6;
            frame({{1,State::Pressed,center-half-one},{2,State::Pressed,center+half-two}});
            const auto before=canvas->viewScale();
            const auto startWidth=guide->width();
            if(!record())return false;
            const auto limit=recording.isEmpty()?3:18;
            for(int i=1;i<=limit;++i){
                const auto spread=1.+(factor-1.)*i/limit;
                frame({{1,State::Updated,center-half*spread-one},{2,State::Updated,center+half*spread-two}},70);
                const auto applied=canvas->viewScale()/before;
                if(std::abs(guide->width()-startWidth*applied)>4.||!rings->isVisible()||!record())return false;
            }
            const auto after=canvas->viewScale();
            if(!check(active()=="2"&&pageCount()==4&&
                      (factor>1.?after>before:after<before),
                      chapter.c_str()))return false;
            if(!artifacts.isEmpty()&&!window->grabWindow().save(artifacts+
                (factor>1.?"/qt-navigation-pinch-out.png":"/qt-navigation-pinch-in.png")))return false;
            QWindowSystemInterface::handleTouchCancelEvent(window,time+=35,device);
            QWindowSystemInterface::flushWindowSystemEvents();settle();
            if(!canvas_view(QJsonDocument(viewBeforeMotion).toJson(QJsonDocument::Compact).constData()))return false;
            canvas->extensionViewChanged();
            return std::abs(canvas->viewScale()-scaleBeforeMotion)<1e-8;
        };
        if(!pinch(1.85,"pinching out grows the circle with the applied zoom")||
           !pinch(.60,"pinching in shrinks the circle with the applied zoom"))return 8;

        const auto scale=canvas->viewScale();
        frame({{1,State::Pressed,{}},{2,State::Pressed,{}}});
        frame({{1,State::Updated,{-48,0}},{2,State::Updated,{48,0}}},180);
        if(!check(active()=="2"&&canvas->viewScale()>scale*1.3,"two fingers retain normal pinch zoom"))return 8;
        frame({{1,State::Stationary,{-48,0}},{2,State::Stationary,{48,0}},{3,State::Pressed,{}}});
        together(State::Updated,left);together(State::Released,left);
        if(!check(active()=="2","adding a late finger to a pinch cannot turn a page"))return 8;
        frame({{1,State::Pressed,{}},{2,State::Pressed,{}}});
        frame({{1,State::Updated,{11,0}},{2,State::Updated,{11,0}}});
        frame({{1,State::Stationary,{11,0}},{2,State::Stationary,{11,0}},{3,State::Pressed,{}}});
        together(State::Updated,left);together(State::Released,left);
        if(!check(active()=="2","even a quick third finger cannot take over a pan already in progress"))return 8;

        together(State::Pressed,{});together(State::Updated,left);
        QWindowSystemInterface::handleTouchCancelEvent(window,time+=35,device);
        QWindowSystemInterface::flushWindowSystemEvents();
        if(!check(active()=="2","native touch cancellation cannot turn a page"))return 8;
        if(!canvas->selectNotebookPage("4"))return 8;
        key(Qt::Key_PageDown);
        if(!check(active()=="4"&&!addOpen(),"Page Down at the last page does not open Add page"))return 8;
        swipe(left);
        if(!check(active()=="4"&&pageCount()==4&&addOpen(),"left swipe at the last page opens Add page without wrapping or appending"))return 8;
        if(!artifacts.isEmpty()&&!window->grabWindow().save(artifacts+"/qt-page-swipe-add-page.png"))return 8;
        key(Qt::Key_Escape);
        if(!check(active()=="4"&&pageCount()==4&&!addOpen(),"cancel leaves the last page selected"))return 8;
        if(!canvas->selectNotebookPage("1"))return 8;
        swipe(right);
        if(!check(active()=="1"&&!addOpen(),"first page does not wrap or open Add page"))return 8;
        auto *notebookButton=window->findChild<QObject*>("notebooksActionsButton");
        auto *notebook=window->findChild<QObject*>("notebookSidebar");
        if(!notebookButton||!notebook||!QMetaObject::invokeMethod(notebookButton,"clicked",Qt::DirectConnection))return 8;
        settle();
        swipe(left);
        if(!check(active()=="2"&&notebook->property("opened").toBool(),
                  "three-finger swipe on the canvas also updates the open Notebook list"))return 8;
        auto *pageList=window->findChild<QObject*>("notebookPageList");
        if(!check(pageList&&pageList->property("currentIndex").toInt()==1,
                  "the thumbnail list selects the page reached by swiping"))return 8;
        if(!artifacts.isEmpty()&&!window->grabWindow().save(artifacts+"/qt-page-swipe-notebook.png"))return 8;
        const auto findVisual=[&](auto &&self,QQuickItem *item,const QString &name) -> QQuickItem* {
            if(item->objectName()==name&&item->isVisible())return item;
            for(auto *child:item->childItems())if(auto *result=self(self,child,name))return result;
            return nullptr;
        };
        const auto visual=[&](const QString &name){return findVisual(findVisual,window->contentItem(),name);};
        const auto sceneCenter=[](QQuickItem *item){return item->mapToScene({item->width()/2.,item->height()/2.});};
        const auto mouse=[&](QEvent::Type phase,QPointF at,Qt::MouseButton trigger,Qt::MouseButtons held){
            QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                window,time+=35,at,QPointF(window->mapToGlobal(at.toPoint())),held,trigger,phase,Qt::NoModifier);
            settle();
        };
        const auto pageOrder=[&]{
            QStringList result;
            for(const auto &row:canvas->notebookPages().value("pages").toList())
                result.append(row.toMap().value("id").toString());
            return result;
        };
        const auto initialOrder=pageOrder();
        auto *firstGrip=visual("notebookPageGrip-1");
        auto *secondGrip=visual("notebookPageGrip-2");
        if(!check(firstGrip&&secondGrip,"page grips are visible before reordering"))return 8;
        const auto dragFrom=sceneCenter(firstGrip), dragTo=sceneCenter(secondGrip);
        if(!record())return 8;
        mouse(QEvent::MouseButtonPress,dragFrom,Qt::LeftButton,Qt::LeftButton);
        const int dragSamples=recording.isEmpty()?3:16;
        for(int i=1;i<=dragSamples;++i){
            mouse(QEvent::MouseMove,dragFrom+(dragTo-dragFrom)*(double(i)/dragSamples),Qt::NoButton,Qt::LeftButton);
            if(!record())return 8;
        }
        if(!check(pageList->property("reordering").toBool()&&pageList->property("dragTarget").toInt()==1&&pageOrder()==initialOrder,
                  "neighbor moves in the preview without mutating saved page order"))return 8;
        if(!artifacts.isEmpty()&&!window->grabWindow().save(artifacts+"/qt-page-reorder-preview.png"))return 8;
        mouse(QEvent::MouseButtonRelease,dragTo,Qt::LeftButton,Qt::NoButton);
        if(!record())return 8;
        auto reordered=initialOrder;
        reordered.swapItemsAt(0,1);
        if(!check(pageOrder()==reordered&&active()=="2","release saves exactly one move and preserves the active page"))return 8;
        firstGrip=visual("notebookPageGrip-1");
        secondGrip=visual("notebookPageGrip-2");
        if(!firstGrip||!secondGrip)return 8;
        const auto touchFrom=sceneCenter(firstGrip)-QPointF(656,358),touchTo=sceneCenter(secondGrip)-QPointF(656,358);
        frame({{1,State::Pressed,touchFrom}});
        frame({{1,State::Updated,touchFrom+(touchTo-touchFrom)*.35}});
        frame({{1,State::Updated,touchTo}});
        if(!check(pageList->property("reordering").toBool(),"touch can start a reorder in the opposite direction"))return 8;
        QWindowSystemInterface::handleTouchCancelEvent(window,time+=35,device);
        QWindowSystemInterface::flushWindowSystemEvents();
        settle();
        if(!check(!pageList->property("reordering").toBool()&&pageOrder()==reordered,
                  "a cancelled touch drag leaves the preview and saves no move"))return 8;
        if(!canvas->selectNotebookPage("4"))return 8;
        swipe(left);
        if(!check(addOpen()&&pageCount()==4,"last swipe opens Add page from the open Notebook view"))return 8;
        key(Qt::Key_Escape);
        if(!check(!addOpen()&&notebook->property("opened").toBool()&&active()=="4"&&pageCount()==4,
                  "cancel returns to the same Notebook list without creating a page"))return 8;
        QMetaObject::invokeMethod(notebook,"close",Qt::DirectConnection);
        if(!canvas->selectNotebookPage("1"))return 8;
        canvas->setThreeFingerPageSwipe(false);swipe(left);
        if(!check(active()=="1"&&!QSettings().value("input/threeFingerPageSwipe",true).toBool(),
                  "opt-out persists and leaves the notebook on its current page"))return 8;
        canvas->setThreeFingerPageSwipe(true);
        if(!canvas->startDiagnostic())return 8;
        swipe(left);
        key(Qt::Key_PageDown);
        if(!check(active()=="1"&&canvas->diagnosticRecording(),"page gestures and keys cannot switch during a diagnostic capture")||
           !canvas->stopDiagnostic())return 8;
        canvas->discardDiagnostic();

        auto *pen=new QPointingDevice("Page turn test stylus",3951,QInputDevice::DeviceType::Stylus,
            QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,
            1,1,QString(),QPointingDeviceUniqueId(),QCoreApplication::instance());
        QWindowSystemInterface::registerInputDevice(pen);
        auto tablet=[&](QPointF p,bool pressed){
            QWindowSystemInterface::handleTabletEvent(window,time+=35,pen,p,
                QPointF(window->mapToGlobal(p.toPoint())),pressed?Qt::LeftButton:Qt::NoButton,
                pressed?.5:0.,0,0,0.,0.,0);
            QWindowSystemInterface::flushWindowSystemEvents();
        };
        auto count=[&]{
            const auto groups=canvas_detail::object(canvas_scene("phenix.ink.pen")).value("groups").toArray();
            return std::count_if(groups.cbegin(),groups.cend(),[](const auto &entry){
                return entry.toObject().value("object").isDouble();
            });
        };
        const auto original=count();
        tablet({330,229},true);
        swipe(left);
        key(Qt::Key_PageDown);
        tablet({430,270},true);tablet({460,270},false);settle();
        if(!check(active()=="1"&&count()>original,"touch and page keys cannot interrupt an in-flight stylus stroke"))return 8;
        const auto ink=count();
        frame({{1,State::Pressed,{}},{2,State::Pressed,{}}});
        frame({{1,State::Released,{}},{2,State::Released,{}}});
        if(!check(active()=="1"&&count()==original,"two-finger tap still undoes drawing"))return 8;
        together(State::Pressed,{});together(State::Released,{});
        if(!check(active()=="1"&&count()==ink,"three-finger tap still redoes without a page turn"))return 8;
        // Hold blank paper by touch, then use the real context action.
        const QPointF paperAt{790,520},paperDelta=paperAt-QPointF(656,358);
        frame({{1,State::Pressed,paperDelta}});
        QEventLoop hold;QTimer::singleShot(700,&hold,&QEventLoop::quit);hold.exec();
        frame({{1,State::Released,paperDelta}});
        auto *paperAction=visual("canvasPagePaperAction");
        if(!check(paperAction,"touch-hold on empty paper offers background settings"))return 8;
        const auto paperButton=sceneCenter(paperAction);
        mouse(QEvent::MouseButtonPress,paperButton,Qt::LeftButton,Qt::LeftButton);
        mouse(QEvent::MouseButtonRelease,paperButton,Qt::LeftButton,Qt::NoButton);
        if(!check(visual("paperPattern"),"background action opens the page pattern picker"))return 8;
        if(!artifacts.isEmpty()&&!window->grabWindow().save(artifacts+"/qt-touch-page-paper.png"))return 8;
        return 0;
    }
    const int nativeReplayIndex=args.indexOf("--diagnostic-native-replay");
    if(nativeReplayIndex>=0){
        if(nativeReplayIndex+1>=args.size())return 9;
        QTemporaryDir scratch;
        QFile file(args.at(nativeReplayIndex+1));
        if(!scratch.isValid()||!file.open(QIODevice::ReadOnly)||file.size()>64*1024*1024)return 9;
        const auto bytes=file.read(64*1024*1024+1);
        if(bytes.size()>64*1024*1024)return 9;
        QQuickWindow window;window.resize(640,480);
        auto *canvas=new CanvasItem(window.contentItem());
        canvas->setSize({640,480});
        if(!canvas->nativeDiagnosticReplay(bytes,scratch.filePath("replay.canvas"))){
            std::fprintf(stderr,"Native diagnostic replay: %s\n",qPrintable(canvas->error()));return 9;
        }
        return 0;
    }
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
        if(menuTest||themeTest||sidebarTest||paletteTest||polishTest||args.contains("--shell-test")){
            QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,dir.path());
            if(!menuTest&&!themeTest&&!sidebarTest){
                // Established color fixture pixels intentionally use contributed presets.
                QSettings().setValue("ui/activePaletteName",QString{});
            }
            if(sidebarTest){
                QSettings().setValue("ui/namedPalettes",QStringLiteral(
                    R"json([{"name":"Review swatches","colors":[[36,39,58],[202,211,245],[237,135,150],[245,169,127],[238,212,159],[166,218,149],[139,213,202],[138,173,244],[198,160,246],[183,189,248],[145,215,227],[240,198,198]]}])json"));
            }
        }
        QQmlApplicationEngine engine;
        if(!loadShell(engine,appearance))return 1;
        auto *canvas=engine.rootObjects().first()->findChild<CanvasItem *>("canvasSurface");
        if(!canvas){std::fprintf(stderr,"Canvas surface missing\n");return 2;}
        if(!polishTest&&!resourceTest&&!canvas->smoke(dir.filePath("shell.canvas")))return 3;
        QCoreApplication::processEvents();
        if(paperTest||notebookTest||menuTest||themeTest||sidebarTest||polishTest||resourceTest||!artifacts.isEmpty()){
            if(!artifacts.isEmpty())QDir().mkpath(artifacts);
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
#include "live_viewport_test.inc"
                if(frameIndexTest){
                    constexpr auto layers="phenix.layers.manage";
                    constexpr auto board="phenix.layers.canvas-frame";
                    constexpr auto diagram="phenix.diagram.mermaid-frame";
                    const auto fixture=QUrl::fromLocalFile(dir.filePath("Frame collection.canvas"));
                    if(!canvas->open(fixture))return 8;
                    auto check=[](bool pass,const char *label){
                        std::fprintf(stderr,"Frames index: %s: %s\n",label,pass?"PASS":"FAIL");return pass;
                    };
                    auto click=[&](const QByteArray &name){
                        auto *item=qobject_cast<QQuickItem *>(findUi(name.constData()));
                        if(!item||!item->isVisible())return false;
                        const QPointF p=item->mapToScene({item->width()/2.,item->height()/2.});
                        static ulong t=56000;
                        QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                            window,t+=30,p,QPointF(window->mapToGlobal(p.toPoint())),Qt::LeftButton,Qt::LeftButton,QEvent::MouseButtonPress,Qt::NoModifier);
                        QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                            window,t+=30,p,QPointF(window->mapToGlobal(p.toPoint())),Qt::NoButton,Qt::LeftButton,QEvent::MouseButtonRelease,Qt::NoModifier);
                        settle();return true;
                    };
                    auto enter=[&]{return click("notebooksActionsButton")&&click("moreNotebookActionsButton")&&click("openFramesIndex")&&visible("framesIndexPanel");};
                    auto rows=[&]{return canvas->indexPlacements({board,diagram});};
                    auto shot=[&](const char *name){return artifacts.isEmpty()||capture(name);};
                    settle();
                    auto draw=[&](QPointF a,QPointF b,Qt::MouseButton button=Qt::LeftButton){
                        static ulong t=66000;
                        auto event=[&](QPointF p,QEvent::Type phase,Qt::MouseButton trigger,Qt::MouseButtons held){
                            QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                                window,t+=30,p,QPointF(window->mapToGlobal(p.toPoint())),held,trigger,phase,Qt::NoModifier);
                        };
                        event(a,QEvent::MouseMove,Qt::NoButton,Qt::NoButton);
                        event(a,QEvent::MouseButtonPress,button,button);
                        if(a!=b)for(int i=1;i<=8;++i)event(a+(b-a)*i/8.,QEvent::MouseMove,Qt::NoButton,button);
                        event(b,QEvent::MouseButtonRelease,button,Qt::NoButton);settle();
                    };
                    auto choose=[&](const QString &label){
                        auto *overlay=qobject_cast<QQuickItem*>(window->contentItem());
                        auto find=[&](auto &&self,QQuickItem *parent)->QQuickItem*{
                            if(parent->isVisible()&&parent->objectName()=="canvasContextAction"&&parent->property("text")==label)return parent;
                            for(auto *child:parent->childItems())if(auto *result=self(self,child))return result;
                            return nullptr;
                        };
                        auto *item=find(find,overlay);
                        if(!item)return false;
                        const auto p=item->mapToScene({item->width()/2.,item->height()/2.});
                        draw(p,p);return true;
                    };
                    if(!canvas_view(R"({"scale":1,"offset":{"x":0,"y":0}})"))return 8;
                    canvas->extensionViewChanged();
                    if(!check(enter()&&click("addIndexedFrame")&&rows().isEmpty()&&canvas->tool()=="phenix.layers.frame",
                              "Notebook → Frames → Draw arms the ordinary frame gesture"))return 8;
                    draw({465,180},{465,180});
                    if(!check(rows().isEmpty(),"a tap does not create an accidental board"))return 8;
                    draw({465,180},{695,395});
                    if(!check(rows().size()==1,"drag creates the board at the drawn bounds"))return 8;
                    canvas->setTool("phenix.ink.pen");
                    if(!canvas->action(layers,QVariantMap{{"op","page"}}))return 8;
                    draw({465,235},{465,235},Qt::RightButton);
                    if(!check(visible("canvasContextBubble")&&shot("qt-board-context")&&choose("Edit inside")&&
                              canvas->menu(layers).value("rows_panel").toMap().value("title")=="Layers · Frame 1",
                              "right-click board border enters its layers without switching tools"))return 8;
                    draw({465,235},{465,235},Qt::RightButton);
                    if(!check(choose("Back to page")&&canvas->menu(layers).value("rows_panel").toMap().value("title")=="Layers · Page",
                              "the focused board's border offers a direct return to the page"))return 8;
                    draw({465,235},{465,235},Qt::RightButton);
                    if(!choose("Edit inside"))return 8;
                    const auto id=rows().first().toMap().value("id").toString();
                    auto key=[&](const char *prefix){return QByteArray(prefix)+id.toUtf8();};
                    if(!enter()||!check(visible(key("glyph-renameIndexFrame-"))&&visible(key("glyph-duplicateIndexFrame-")),
                        "frame actions render bundled vector glyphs instead of font symbols")||
                       !click(key("renameIndexFrame-")))return 8;
                    auto *name=findUi("indexedFrameRenameField");
                    if(!name||!name->setProperty("text","Rising")||!click("saveIndexedFrameName"))return 8;
                    if(!check(rows().first().toMap().value("name").toString()=="Rising"&&
                              canvas->menu(layers).value("rows_panel").toMap().value("title")=="Layers · Rising",
                              "renaming updates both the index and the layer scope title"))return 8;
                    if(!check(click(key("duplicateIndexFrame-"))&&rows().size()==2&&
                              rows().last().toMap().value("name").toString()=="Rising copy",
                              "Duplicate creates a separately named drawing board"))return 8;
                    if(!canvas->action("phenix.diagram.edit",QVariantMap{{"action","frame_create"},{"screen",QVariantMap{{"x",780},{"y",160}}},
                        {"source","flowchart LR\n    A[Start] --> B[Next]\n"}}))return 8;
                    if(!check(rows().size()==3&&shot("qt-frames-index"),
                              "drawing boards and a plugin diagram share the same index"))return 8;
                    auto *search=findUi("framesIndexSearch");
                    if(!search||!search->setProperty("text","Rising")||!click(key("indexFrame-")))return 8;
                    if(!check(visible("framesIndexPanel")&&canvas->extensionView().value("scale").isDouble(),
                              "a search result reveals its frame without leaving the index"))return 8;
                    if(!click("frameViewsTab"))return 8;
                    auto *view=findUi("newIndexedViewName");
                    if(!view||!view->setProperty("text","Review viewport")||!click("addIndexedView"))return 8;
                    const auto views=canvas->savedDestinations();
                    if(views.size()!=1)return 8;
                    const auto vid=views.first().toMap().value("id").toString().toUtf8();
                    if(!check(click("duplicateIndexFrame-"+vid)&&canvas->savedDestinations().size()==2&&shot("qt-frames-index-views"),
                              "a saved view is created and duplicated as a shortcut, not a placement"))return 8;
#include "mixed_frames_test.inc"
                    return canvas->save()?0:8;
                }
                if(frameLayersTest){
                    constexpr auto layers="phenix.layers.manage";
                    constexpr auto frameTool="phenix.layers.frame";
                    constexpr auto frameObject="phenix.layers.canvas-frame";
                    constexpr auto pen="phenix.ink.pen";
                    constexpr auto select="phenix.selection.select";
                    const auto fixture=QUrl::fromLocalFile(dir.filePath("Phoenix frames.canvas"));
                    if(!canvas->open(fixture)||!canvas_view(R"({"scale":1,"offset":{"x":0,"y":0}})"))return 8;
                    canvas->extensionViewChanged();
                    auto check=[](bool pass,const char *label){
                        std::fprintf(stderr,"Frame layers: %s: %s\n",label,pass?"PASS":"FAIL");return pass;
                    };
                    auto mouse=[&](QEvent::Type phase,QPointF p,Qt::MouseButton trigger,Qt::MouseButtons held){
                        static ulong t=48000;
                        QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                            window,t+=30,p,QPointF(window->mapToGlobal(p.toPoint())),held,trigger,phase,Qt::NoModifier);
                    };
                    auto drag=[&](QPointF a,QPointF b){
                        mouse(QEvent::MouseMove,a,Qt::NoButton,Qt::NoButton);
                        mouse(QEvent::MouseButtonPress,a,Qt::LeftButton,Qt::LeftButton);
                        if(a!=b)for(int i=1;i<=8;++i)mouse(QEvent::MouseMove,a+(b-a)*i/8.,Qt::NoButton,Qt::LeftButton);
                        mouse(QEvent::MouseButtonRelease,b,Qt::LeftButton,Qt::NoButton);
                        settle();
                    };
                    auto click=[&](const char *name){
                        auto *item=qobject_cast<QQuickItem *>(findUi(name));
                        if(!item||!item->isVisible())return false;
                        drag(item->mapToScene({item->width()/2.,item->height()/2.}),
                             item->mapToScene({item->width()/2.,item->height()/2.}));
                        return true;
                    };
                    auto menu=[&]{return canvas->menu(layers).value("rows_panel").toMap();};
                    auto title=[&]{return menu().value("title").toString();};
                    auto shot=[&](const char *name){return artifacts.isEmpty()||capture(name);};
                    auto tag=[&](const char *name){
                        const auto rows=canvas->frameRows(frameObject);
                        if(rows.isEmpty())return false;
                        bool ok=false;
                        const auto id=rows.last().toMap().value("id").toString().toLongLong(&ok);
                        return ok&&canvas->action(layers,QVariantMap{{"op","rename_frame"},{"id",id},{"name",name}});
                    };
                    auto layer=[](const QString &name){return QVariantMap{{"op","add"},{"name",name}};};
                    auto count=[&]{return canvas->frameRows("phenix.ink.stroke").size();};
                    settle();
                    canvas->setTool(frameTool);drag({470,180},{760,455});
                    if(!check(title()=="Layers · Frame 1"&&tag("Rising")&&canvas->action(layers,layer("Feathers")),
                              "dragging a freeform frame creates and focuses its layer stack"))return 8;
                    canvas->setTool(pen);drag({510,305},{715,250});
                    if(!check(count()==1,"drawing uses the focused frame's layer"))return 8;
                    canvas->setTool(select);drag({800,510},{800,510});
                    if(!check(title()=="Layers · Page","Select tap outside returns to the page stack"))return 8;
                    canvas->setTool(frameTool);drag({840,180},{1130,455});
                    if(!check(tag("Turning")&&canvas->action(layers,layer("Feathers")),
                              "a second frame can reuse the same layer name"))return 8;
                    canvas->setTool(pen);drag({880,310},{1080,252});
                    if(!check(count()==2,"both frame strokes render together"))return 8;
                    canvas->setTool(select);drag({800,510},{800,510});
                    if(!click("dockTool-phenix.layers.manage")||!visible("sidebarToolSettingsHost"))return 8;
                    drag({575,180},{575,180});
                    const auto *panel=findUi("toolSettingsPanel");
                    if(!check(title()=="Layers · Rising"&&panel&&panel->property("title").toString()==title()&&
                              visible("sidebarToolSettingsHost")&&shot("qt-frame-layer-both"),
                              "border tap updates the open Layers sidebar from Page to Rising"))return 8;
                    const auto beforeImage=window->grabWindow();
                    const QRect risingInk(500,237,226,86),turningInk(870,237,230,92);
                    const auto rows=menu().value("rows").toList();
                    if(rows.size()!=2||rows.first().toMap().value("label")!="Feathers")return 8;
                    const auto key=rows.first().toMap().value("key").toString();
                    auto command=QString("rowAction-%1-visible").arg(key).toUtf8();
                    if(!click(command.constData())||count()!=1)return 8;
                    const auto afterImage=window->grabWindow();
                    if(!check(afterImage.copy(risingInk)!=beforeImage.copy(risingInk)&&
                              afterImage.copy(turningInk)==beforeImage.copy(turningInk)&&shot("qt-frame-layer-rising-hidden"),
                              "the eye button hides Rising's Feathers and leaves Turning pixel-identical"))return 8;
                    if(!check(click("toolRowAction-Page")&&title()=="Layers · Page"&&shot("qt-frame-layer-page"),
                              "the sidebar's Page action returns to root layers"))return 8;
                    if(!canvas->save())return 8;
                    return 0;
                }
                if(themeTest){
                    auto check=[](bool ok,const char *label){
                        std::fprintf(stderr,"Appearance %s: %s\n",label,ok?"PASS":"FAIL");return ok;
                    };
                    auto swatches=[&]{
                        QQmlExpression expr(qmlContext(window),window,
                            QStringLiteral("JSON.stringify(paletteEntries(activeColorParameter))"));
                        return expr.evaluate().toString();
                    };
                    auto completeFlavor=[&](const QString &first,const QString &last){
                        const auto colors=QJsonDocument::fromJson(swatches().toUtf8()).array();
                        return colors.size()==26 && colors.first().toArray().at(0).toString()==first &&
                            colors.last().toArray().at(0).toString()==last;
                    };
                    auto chrome=[&]{return window->property("uiSurface").value<QColor>().name();};
                    auto select=[&](const char *name,int index){
                        auto *item=findUi(name);
                        if(!item||!item->setProperty("currentIndex",index))return false;
                        const bool ok=QMetaObject::invokeMethod(item,"activated",Qt::DirectConnection,Q_ARG(int,index));
                        settle();return ok;
                    };
                    auto shot=[&](const char *name){return artifacts.isEmpty()||capture(name);};
                    canvas->setTool("phenix.ink.pen");
                    const auto authored=QJsonDocument::fromJson(R"json({
                      "presets":{
                        "Day":{"Line":{"label":"Line","rgb":[41,93,155]},"Paper":{"label":"Paper","rgb":[249,244,232]}},
                        "Night":{"Line":{"label":"Line","rgb":[201,197,245]},"Paper":{"label":"Paper","rgb":[45,49,58]}}},
                      "active":"Day","paper":{"slot":"Paper","fallback":[249,244,232]}
                    })json").object();
                    if(!canvas->setDocumentPaint(authored.toVariantMap())||
                       !canvas->selectNamedBrushColor("phenix.ink.pen","Line"))return 8;
                    const auto document=canvas->documentPaint();
                    const auto color=window->property("activeColorHex");
                    auto inkUntouched=[&]{return canvas->documentPaint()==document &&
                        window->property("activeColorHex")==color && canvas->tool()=="phenix.ink.pen";};
                    settle();
                    if(!check(chrome()=="#e6e9ef"&&completeFlavor("#dc8a78","#dce0e8")&&
                              window->property("activePaletteName").toString()=="@system","fresh light shows all 26 Latte colors")||
                       !invoke("appSettingsSidebarButton","clicked")||!shot("qt-appearance-latte"))return 8;
                    appearance.setTestScheme(Qt::ColorScheme::Dark);settle();
                    if(!check(chrome()=="#181825"&&completeFlavor("#f5e0dc","#11111b")&&inkUntouched(),
                              "all 26 Mocha colors follow a live OS change without recoloring ink or document")||
                       !shot("qt-appearance-mocha"))return 8;
                    if(!invoke("notebooksActionsButton","clicked")||
                       !invoke("moreNotebookActionsButton","clicked")||
                       !invoke("notebookPalettesButton","clicked"))return 8;
                    auto *name=findUi("paletteNameField");
                    if(!name||!name->setProperty("text","Studio")||!invoke("duplicatePaletteButton","clicked"))return 8;
                    const auto chosen=swatches();
                    appearance.setTestScheme(Qt::ColorScheme::Light);settle();
                    if(!check(chosen==swatches()&&window->property("activePaletteName").toString()=="Studio"&&chrome()=="#e6e9ef",
                              "explicit swatch selection does not follow system changes or affect UI"))return 8;
                    if(!invoke("editThemeVariants","clicked"))return 8;
                    auto edit=[&](const char *value){
                        auto *field=findUi("themeRole-surface");
                        return field&&field->setProperty("text",value)&&invoke("themeRole-surface","textEdited");
                    };
                    if(!edit("#14171b")||!check(findUi("saveThemeVariants")&&!findUi("saveThemeVariants")->property("enabled").toBool(),
                               "unreadable custom colors rejected")||
                       !edit("#dbe5ed")||!select("themeVariantEditorMode",1)||!edit("#191f30")||
                       !invoke("saveThemeVariants","clicked")||!check(chrome()=="#e6e9ef","theme-capable swatch palette does not opt in automatically")||
                       !shot("qt-appearance-theme-variants")||
                       !invoke("paletteManager","close")||!invoke("appSettingsSidebarButton","clicked")||
                       !select("appAppearancePalette",1)||!check(chrome()=="#dbe5ed"&&chosen==swatches()&&inkUntouched(),
                           "custom palette opt-in applies its light UI variant only")||
                       !shot("qt-appearance-custom-light"))return 8;
                    appearance.setTestScheme(Qt::ColorScheme::Dark);settle();
                    if(!check(chrome()=="#191f30"&&chosen==swatches()&&inkUntouched()&&
                       QSettings().value("ui/themePaletteName").toString()=="Studio"&&
                       QSettings().value("ui/activePaletteName").toString()=="Studio"&&
                       QSettings().value("ui/namedPalettes").toString().contains("#191f30"),
                       "dark variant live switch, independent brush/document, and preferences stored")||
                       !shot("qt-appearance-custom-dark"))return 8;
                    {
                        QQmlApplicationEngine reopened;
                        if(!loadShell(reopened,appearance))return 8;
                        settle();
                        auto *root=reopened.rootObjects().first();
                        auto *reopenedCanvas=root->findChild<CanvasItem *>("canvasSurface");
                        if(!reopenedCanvas||!reopenedCanvas->open(QUrl::fromLocalFile(dir.filePath("appearance-reopen.canvas"))))return 8;
                        settle();
                        if(!check(root->property("uiSurface").value<QColor>().name()=="#191f30" &&
                                  root->property("themePaletteName").toString()=="Studio" &&
                                  root->property("activePaletteName").toString()=="Studio",
                                  "app opt-in and explicit swatches reload"))return 8;
                    }
                    if(!select("appAppearancePalette",0)||
                       !check(chrome()=="#181825"&&chosen==swatches(),"built-in UI restored without changing explicit swatches"))return 8;
                    return 0;
                }
                if(sidebarTest){
                    auto check=[](bool pass,const char *label) {
                        std::fprintf(stderr,"Sidebar %s: %s\n",label,pass?"PASS":"FAIL");
                        return pass;
                    };
                    auto point=[&](const char *name) {
                        auto *item=qobject_cast<QQuickItem*>(findUi(name));
                        return item&&item->isVisible()?item->mapToScene({item->width()/2,item->height()/2}):QPointF(-1,-1);
                    };
                    auto event=[&](QEvent::Type type,QPointF p,Qt::MouseButton button,Qt::MouseButtons buttons){
                        static ulong time=2000;
                        time+=type==QEvent::MouseButtonPress?500:32;
                        QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                          window,time,p,QPointF(window->mapToGlobal(p.toPoint())),buttons,button,type,Qt::NoModifier);
                    };
                    auto pause=[](int ms){
                        QEventLoop loop;QTimer::singleShot(ms,&loop,&QEventLoop::quit);loop.exec();
                    };
                    auto clickAt=[&](QPointF p){
                        if(!QRectF(0,0,window->width(),window->height()).contains(p))return false;
                        event(QEvent::MouseButtonPress,p,Qt::LeftButton,Qt::LeftButton);
                        event(QEvent::MouseButtonRelease,p,Qt::LeftButton,Qt::NoButton);
                        event(QEvent::MouseMove,{window->width()/2.,window->height()/2.},Qt::NoButton,Qt::NoButton);
                        settle();
                        return true;
                    };
                    auto click=[&](const char *name){return clickAt(point(name));};
                    auto paletteOption=[&](const char *selector,int index){
                        auto *control=findUi(selector);
                        if(!control)return false;
                        QQmlExpression option(qmlContext(control),control,
                            QStringLiteral("popup.contentItem.itemAtIndex(%1)").arg(index));
                        auto *row=qobject_cast<QQuickItem*>(option.evaluate().value<QObject*>());
                        return row&&row->isVisible()&&clickAt(row->mapToScene({row->width()/2,row->height()/2}));
                    };
                    auto image=[&](const char *name){return artifacts.isEmpty()||capture(name);};

                    auto drag=[&](const char *which,qreal dx,int dwell=0,qreal expectedPreview=-1,
                                  const char *capture=nullptr,qreal startFraction=.5) {
                        auto *target=qobject_cast<QQuickItem*>(findUi(which));
                        if(!target||!target->isVisible())return false;
                        const auto from=target->mapToScene({target->width()/2.,target->height()*startFraction});
                        if(from.x()<0)return false;
                        const auto committed=window->property("sidebarExtent").toDouble();
                        // Utility panels keep their old commit-only behavior;
                        // tool columns preview the complete matching layout.
                        const auto *panel=qobject_cast<QQuickItem*>(findUi("colorsSidebar"));
                        if(panel&&!panel->isVisible())panel=nullptr;
                        const auto panelWidth=panel?panel->width():0.;
                        const auto panelVisible=panel&&panel->isVisible();
                        bool stable=true;
                        event(QEvent::MouseButtonPress,from,Qt::LeftButton,Qt::LeftButton);
                        for(int i=1;i<=5;++i){
                            pause(8);
                            event(QEvent::MouseMove,from+QPointF(dx*i/5.,0),Qt::NoButton,Qt::LeftButton);
                            stable &= window->property("sidebarExtent").toDouble()==committed &&
                                (!panel||(panel->width()==panelWidth&&panel->isVisible()==panelVisible));
                        }
                        if(dwell>0)pause(dwell);
                        const auto *preview=qobject_cast<QQuickItem*>(findUi("sidebarSnapPreview"));
                        const auto predicted=window->property("sidebarSnapWidth").toDouble();
                        const auto rail=window->property("compactRailWidth").toDouble();
                        const bool right=window->property("dockX").toDouble()>0.5;
                        const auto edge=right?window->width()-rail-predicted:rail+predicted;
                        const bool show=preview&&preview->isVisible()&&
                            std::abs(preview->mapToScene({right?0.:preview->width(),0.}).x()-edge)<1.&&
                            (expectedPreview<0||predicted==expectedPreview)&&(!capture||image(capture));
                        event(QEvent::MouseButtonRelease,from+QPointF(dx,0),Qt::LeftButton,Qt::NoButton);
                        settle();
                        return stable&&show&&!visible("sidebarSnapPreview");
                    };
                    auto stop=[&](const char *mode) {
                        const auto widths=window->property("sidebarLayouts").value<QJSValue>();
                        for(int i=0;i<widths.property("length").toInt();++i){
                            const auto variant=widths.property(i);
                            if(variant.property("mode").toString()==QString::fromUtf8(mode))
                                return variant.property("minimum").toNumber();
                        }
                        return -1.;
                    };
                    auto width=[&]{return window->property("sidebarExtent").toDouble();};
                    auto state=[&](bool family,bool quick,bool full){
                        const bool ok=visible("toolFamilyRail")==family&&visible("compactSettingsPanel")==quick&&
                            visible("toolSettingsPanel")==full;
                        if(!ok)std::fprintf(stderr,"Sidebar state: family %d quick %d full %d span %.1f\n",
                            int(visible("toolFamilyRail")),int(visible("compactSettingsPanel")),int(visible("toolSettingsPanel")),width());
                        return ok;
                    };
                    const auto markerOnDivider=[&](bool right) {
                        auto *marker=qobject_cast<QQuickItem*>(findUi("sidebarWidthGripMarker"));
                        auto *divider=qobject_cast<QQuickItem*>(findUi("sidebarCanvasDivider"));
                        auto *target=qobject_cast<QQuickItem*>(findUi("sidebarWidthGrip"));
                        if(!marker||!divider||!target||!marker->isVisible()||target->width()<12.||
                           qAbs(target->height()-divider->height())>.5)return false;
                        const auto border=divider->mapToScene(QPointF(right?0.:divider->width(),0.)).x();
                        const auto visibleEdge=marker->mapToScene(QPointF(marker->width()/2.,0.)).x();
                        return qAbs(border-visibleEdge)<.5&&marker->width()==12.;
                    };
                    canvas->setTool("phenix.ink.pen");
                    settle();
                    if(!check(visible("variantLabel-notebooksActionsButton")&&visible("variantLabel-allToolsButton"),
                              "Notebook and Tools have visible rail labels"))return 8;
                    auto fingerCaption=[&](const char *expected){
                        const auto *label=findUi("variantLabel-fingerDrawButton");
                        return label&&label->property("visible").toBool()&&!label->property("truncated").toBool()&&
                            label->property("text").toString()==QString::fromUtf8(expected);
                    };
                    if(!check(!visible("firstDrawingTip")&&visible("viewportRotationLock")&&fingerCaption("Pan")&&
                              click("fingerDrawButton")&&canvas->fingerDraw()&&fingerCaption("Draw")&&
                              click("fingerDrawButton")&&!canvas->fingerDraw()&&fingerCaption("Pan"),
                              "brush touch mode follows the saved toggle and no empty hint blocks the canvas"))return 8;
                    if(!check(click("appSettingsSidebarButton")&&click("openDrawingTips")&&visible("drawingTips")&&
                              image("qt-drawing-tips")&&click("tipsFingerDrawing")&&canvas->fingerDraw()&&fingerCaption("Draw")&&
                              click("tipsFingerDrawing")&&!canvas->fingerDraw()&&invoke("notebookSidebar","close"),
                              "Settings reopens the guide with the same live finger drawing switch"))return 8;
                    if(!check(state(false,false,false)&&click("dockTool-phenix.ink.eraser")&&
                              canvas->tool()=="phenix.ink.eraser"&&click("dockTool-phenix.ink.pen")&&
                              canvas->tool()=="phenix.ink.pen"&&state(true,false,false)&&
                              click("dockTool-phenix.ink.pen")&&state(false,false,false),
                              "the opening Ink tool can be recalled before choosing a brush from the picker"))return 8;
                    if(!check(click("dockTool-phenix.ink.pen")&&
                              state(true,false,false)&&image("qt-sidebar-two-columns"),
                              "tap explores icon family without opening settings"))return 8;
                    if(!check(click("familyTool-phenix.ink.pencil")&&canvas->tool()=="phenix.ink.pencil"&&
                              click("dockTool-phenix.ink.eraser")&&canvas->tool()=="phenix.ink.eraser"&&
                              click("dockTool-phenix.ink.pen")&&canvas->tool()=="phenix.ink.pencil"&&state(true,false,false),
                              "one Brushes tap after Erase restores Graphite and shows the picker, not settings"))return 8;
                    if(!check(click("dockTool-phenix.ink.pen")&&canvas->tool()=="phenix.ink.pencil"&&state(false,false,false)&&
                              click("dockTool-phenix.ink.pen")&&state(true,false,false),
                              "the selected Brushes tile still folds and unfolds the picker"))return 8;
                    if(!check(click("dockTool-phenix.geometry.construct.line")&&
                              canvas->tool()=="phenix.ink.pencil"&&state(true,false,false)&&
                              click("dockGeometryMode-draw")&&canvas->tool()=="phenix.ink.pencil"&&
                              visible("familyTool-phenix.geometry.line-tool")&&!visible("familyTool-phenix.geometry.construct.point")&&
                              click("dockGeometryMode-construct")&&!visible("familyTool-phenix.geometry.line-tool")&&
                              click("familyTool-phenix.geometry.construct.point")&&
                              canvas->tool()=="phenix.geometry.construct.point"&&click("dockTool-phenix.ink.eraser")&&
                              click("dockTool-phenix.geometry.construct.line")&&
                              canvas->tool()=="phenix.geometry.construct.point"&&state(true,false,false)&&
                              click("dockTool-phenix.ink.pen")&&click("familyTool-phenix.ink.pen")&&
                              click("dockTool-phenix.ink.pen")&&click("dockTool-phenix.ink.pen")&&state(true,false,false),
                              "unvisited Geometry browses first and later recalls the selected Point"))return 8;
                    if(!check(markerOnDivider(false)&&!findUi("fullSettingsToggle")&&!findUi("collapseFullSettings"),
                              "full-height divider is the only settings width control; blue cue stays flush"))return 8;
                    const auto cue=[&]{
                        auto *grip=findUi("sidebarWidthGrip");
                        return grip?grip->property("cue").toString():QString();
                    };
                    if(!check(!findUi("sidebarFamilyGrip")&&!findUi("sidebarSettingsGrip")&&cue()=="both",
                              "only the moving boundary has a grip; the two fixed dividers are plain"))return 8;
                    const auto family=stop("family"),quick=stop("quick"),full=stop("full");
                    if(!check(family>0&&quick>family&&full>quick,"declared detents increase by actual layout width"))return 8;
                    if(!check(visible("sidebarStepArrow")&&click("sidebarWidthGrip")&&state(true,true,false)&&
                              click("sidebarWidthGrip")&&state(true,false,true)&&click("sidebarWidthGrip")&&
                              state(true,true,false)&&canvas->tool()=="phenix.ink.pen"&&
                              click("dockTool-phenix.ink.pen")&&click("dockTool-phenix.ink.pen")&&state(true,false,false),
                              "tapping the divider steps through Quick and Full without changing the brush"))return 8;
                    // A single held drag crosses both thresholds in both
                    // directions. Each layout appears immediately while its
                    // actual controls retain their declared width.
                    const auto dragOrigin=point("sidebarWidthGrip");
                    if(dragOrigin.x()<0)return 8;
                    const auto tool=canvas->tool();
                    auto duringDrag=[&](qreal span,bool showQuick,bool showFull){
                        event(QEvent::MouseMove,dragOrigin+QPointF(span-family,0),Qt::NoButton,Qt::LeftButton);
                        pause(30);
                        auto *panel=findUi("dockSettingsContainer");
                        const auto shown=window->property("displayedSidebarExtent").toDouble();
                        return width()==family&&canvas->tool()==tool&&state(true,showQuick,showFull)&&
                            shown==(showFull?full:showQuick?quick:family)&&
                            (!showQuick&&!showFull||(panel&&std::abs(panel->property("width").toDouble()-(shown-family))<1.));
                    };
                    event(QEvent::MouseButtonPress,dragOrigin,Qt::LeftButton,Qt::LeftButton);
                    if(!check(duringDrag(quick+2,true,false)&&
                              duringDrag((quick+full)/2,true,false)&&
                              duringDrag(full+2,false,true)&&
                              duringDrag(full-2,false,true)&&
                              duringDrag(full-13,true,false)&&
                              duringDrag(quick-2,true,false)&&
                              duringDrag(quick-13,false,false),
                              "held drag swaps visible tool settings in both directions without stretching them"))return 8;
                    event(QEvent::MouseButtonRelease,dragOrigin,Qt::LeftButton,Qt::NoButton);
                    settle();
                    if(!check(state(true,false,false)&&width()==family,
                              "releasing the preview back at the start leaves the original layout"))return 8;
                    const auto partialQuick=std::ceil((quick-family)*.62);
                    if(!check(drag("sidebarWidthGrip",partialQuick,145,family)&&state(true,false,false)&&width()==family,
                              "pause above midpoint still settles to the smaller fitting width")||
                       !check(drag("sidebarWidthGrip",partialQuick,0,family,nullptr,.04)&&state(true,false,false)&&width()==family&&
                              drag("sidebarWidthGrip",quick-family,0,quick,nullptr,.04)&&state(true,true,false)&&width()==quick&&
                              image("qt-sidebar-compact-vertical"),
                              "fast and slow drags at the same width stay put; crossing opens Quick"))return 8;
                    const auto partialFull=std::ceil((full-quick)*.54);
                    if(!check(drag("sidebarWidthGrip",partialFull,145,quick)&&state(true,true,false)&&width()==quick,
                              "a paused drag previews Quick without reflowing the sidebar")||
                       !check(drag("sidebarWidthGrip",partialFull,0,quick,nullptr,.96)&&state(true,true,false)&&width()==quick&&
                              drag("sidebarWidthGrip",full-quick,0,full,nullptr,.96)&&state(true,false,true)&&width()==full&&
                              !visible("advancedSettingsHeading")&&visible("full-live-stroke")&&
                              cue()=="left"&&image("qt-sidebar-full-settings"),"Full shows only the collapse direction"))return 8;
                    const auto previousInk=window->property("activeColorHex");
                    if(!check(window->property("activePaletteName").toString()=="@system"&&
                              visible("full-swatch-color-25")&&!findUi("full-swatch-color-26")&&
                              image("qt-inline-system-palette")&&click("full-color-palette-color")&&
                              image("qt-inline-palette-menu")&&paletteOption("full-color-palette-color",5)&&
                              window->property("activePaletteName").toString()=="@catppuccin/macchiato"&&
                              visible("full-swatch-color-25")&&window->property("activeColorHex")==previousInk&&
                              click("full-color-palette-color")&&paletteOption("full-color-palette-color",1)&&
                              window->property("activePaletteName").toString()=="@system"&&
                              window->property("activeColorHex")==previousInk,
                              "inline menu switches entire palettes without recoloring the brush or leaving settings"))return 8;
                    if(!check(drag("sidebarWidthGrip",-(full-family)+4,145,family,"qt-sidebar-snap-preview")&&state(true,false,false)&&width()==family,
                              "shrink previews the tool picker and settles at the same stop")||
                       !check(drag("sidebarWidthGrip",quick-family,145,quick)&&state(true,true,false)&&width()==quick,
                              "a crossed detent stays open without release velocity"))return 8;
                    if(!check(click("quick-color")&&visible("quickSettingsPopup")&&
                              visible("preset-color-25")&&!findUi("preset-color-26")&&
                              image("qt-quick-system-palette")&&click("paletteSelector")&&
                              paletteOption("paletteSelector",5)&&
                              window->property("activePaletteName").toString()=="@catppuccin/macchiato"&&
                              window->property("activeColorHex")==previousInk&&
                              click("paletteSelector")&&paletteOption("paletteSelector",1)&&
                              invoke("quickSettingsPopup","close")&&state(true,true,false),
                              "compact color menu previews and selects the same full palette"))return 8;
                    const auto activeColor=[&]{
                        QQmlExpression expr(qmlContext(window),window,QStringLiteral("JSON.stringify(activeColor)"));
                        return expr.evaluate().toString();
                    };
                    auto showColorCardChip=[&](const char *name){
                        auto *scroll=findUi("colorsPaletteScroll");
                        auto *flick=scroll?qobject_cast<QQuickItem*>(scroll->property("contentItem").value<QObject*>()):nullptr;
                        if(!flick)return false;
                        const auto local=flick->mapFromScene(point(name));
                        if(local.y()>=flick->height()||local.y()<0){
                            const auto y=flick->property("contentY").toDouble();
                            const auto max=std::max(0.,flick->property("contentHeight").toDouble()-flick->height());
                            flick->setProperty("contentY",std::clamp(y+local.y()-flick->height()/2,0.,max));
                            settle();
                        }
                        return flick->contains(flick->mapFromScene(point(name)));
                    };
                    const auto colorBefore=activeColor();
                    if(!check(click("colorsSidebarButton")&&visible("colorsSidebar")&&canvas->tool()=="phenix.ink.pen"&&
                              visible("sidebar-palette-color-2-0")&&visible("sidebar-palette-color-2-11")&&
                              point("sidebar-palette-color-2-11").y()>point("sidebar-palette-color-2-0").y()&&
                              click("sidebar-palette-select-2")&&
                              visible("sidebar-palette-color-3-25")&&visible("sidebar-palette-color-4-25")&&
                              visible("sidebar-palette-color-5-25")&&visible("sidebar-palette-color-6-25")&&
                              !findUi("sidebar-palette-color-5-26")&&
                              window->property("activePaletteName").toString()=="Review swatches"&&
                              activeColor()==colorBefore&&image("qt-sidebar-colors")&&
                              click("sidebar-palette-select-0")&&window->property("activePaletteName").toString().isEmpty()&&
                              showColorCardChip("sidebar-palette-color-2-11")&&
                              click("sidebar-palette-color-2-11")&&activeColor()=="[240,198,198]"&&
                              window->property("activePaletteName").toString()=="Review swatches",
                              "Palette cards wrap every chip; headers select a collection without painting; chips set the tool color"))return 8;
                    const auto wideColors=width(),compactColors=stop("utility");
                    if(!check(wideColors>compactColors&&
                              drag("sidebarWidthGrip",(compactColors-wideColors),145,compactColors)&&
                              visible("colorsSidebar")&&width()==compactColors&&
                              drag("sidebarWidthGrip",wideColors-compactColors,145,wideColors)&&width()==wideColors,
                              "utility panels also keep their original width until release"))return 8;
                    if(!check(click("sidebarManageSwatches")&&visible("paletteManager")&&
                              canvas->tool()=="phenix.ink.pen"&&image("qt-sidebar-manage-swatches")&&invoke("paletteManager","close")&&
                              state(true,true,false),"Colors and its editor do not change tools or discard the sidebar size"))return 8;
                    if(!QMetaObject::invokeMethod(window,"changeDockSide",Qt::DirectConnection))return 8;
                    settle();
                    if(!check(markerOnDivider(true),"right resize marker mirrors exactly to the border"))return 8;
                    if(!check(drag("sidebarWidthGrip",-((full-quick)+4))&&state(true,false,true)&&width()==full&&
                              cue()=="right"&&image("qt-sidebar-right-full"),"right-edge resize and collapse cue mirror"))return 8;
                    // Deliver fingers through Qt's platform input path.
                    // This is not a QML click or synthesized mouse drag.
                    const auto *touch=new QPointingDevice("Sidebar test touch",7899,QInputDevice::DeviceType::TouchScreen,
                        QPointingDevice::PointerType::Finger,QInputDevice::Capability::Position,1,0,QString(),
                        QPointingDeviceUniqueId(),QCoreApplication::instance());
                    QWindowSystemInterface::registerInputDevice(touch);
                    auto touchEvent=[&](QEventPoint::State state,QPointF p) {
                        static ulong time=8000;
                        QWindowSystemInterface::TouchPoint contact;
                        contact.id=1;
                        contact.area=QRectF(QPointF(window->mapToGlobal(p.toPoint()))-QPointF(3,3),QSizeF(6,6));
                        contact.normalPosition={p.x()/window->width(),p.y()/window->height()};
                        contact.pressure=state==QEventPoint::State::Released?0.:1.;
                        contact.state=state;
                        return QWindowSystemInterface::handleTouchEvent<QWindowSystemInterface::SynchronousDelivery>(
                            window,time+=32,touch,{contact});
                    };
                    auto *fullHeightGrip=qobject_cast<QQuickItem*>(findUi("sidebarWidthGrip"));
                    if(!fullHeightGrip)return 8;
                    const auto from=fullHeightGrip->mapToScene({fullHeightGrip->width()/2.,fullHeightGrip->height()*.94});
                    if(!touchEvent(QEventPoint::State::Pressed,from))return 8;
                    for(int i=1;i<=5;++i){
                        pause(16);
                        touchEvent(QEventPoint::State::Updated,from+QPointF((full-family-7)*i/5.,0));
                    }
                    touchEvent(QEventPoint::State::Released,from+QPointF(full-family-7,0));
                    settle();
                    if(!check(state(true,false,false)&&width()==family,"real Qt touch input folds Full and Quick from below the marker"))return 8;

                    if(!QMetaObject::invokeMethod(window,"changeDockSide",Qt::DirectConnection))return 8;
                    QQmlExpression reveal(qmlContext(window),window,QStringLiteral("(requestSidebar('full'),syncToolSettings())"));
                    reveal.evaluate();settle();
                    auto *scroll=qobject_cast<QQuickItem*>(findUi("fullSettingsScroll"));
                    auto *viewport=scroll?scroll->property("contentItem").value<QQuickItem*>():nullptr;
                    if(!check(!reveal.hasError()&&viewport&&viewport->height()>260&&
                              viewport->property("contentHeight").toDouble()>viewport->height()&&
                              !findUi("inspectorScrollbar"),"sidebar can overflow without a scrollbar"))return 8;
                    const auto availableBottom=[&]{
                        return viewport->mapToScene({0.,viewport->height()}).y();
                    };
                    const auto bottom=availableBottom();
                    if(!check(window->height()-bottom<30.,"full settings reaches ordinary bottom padding"))return 8;
                    canvas->setSystemBottomInsetPixels(qRound(32.*window->devicePixelRatio()));settle();
                    if(!check(std::abs(availableBottom()-(bottom-32.))<1.,"native bottom inset reserves only the measured space"))return 8;
                    canvas->setSystemBottomInsetPixels(0);settle();
                    const auto origin=viewport->property("originY").toDouble();
                    auto offset=[&]{return viewport->property("contentY").toDouble()-origin;};
                    const auto start=viewport->mapToScene({8.,viewport->height()-50});
                    const QPointF delta(0,-205);
                    if(!touchEvent(QEventPoint::State::Pressed,start))return 8;
                    for(int i=1;i<=5;++i){
                        pause(14);touchEvent(QEventPoint::State::Updated,start+delta*i/5.);
                    }
                    touchEvent(QEventPoint::State::Released,start+delta);settle();
                    if(!check(offset()>70,"finger drag scrolls full settings"))return 8;
                    QMetaObject::invokeMethod(viewport,"cancelFlick");
                    viewport->setProperty("contentY",origin);settle();

                    const auto *pen=new QPointingDevice("Sidebar test pen",7900,QInputDevice::DeviceType::Stylus,
                        QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,
                        1,1,QString(),QPointingDeviceUniqueId(),QCoreApplication::instance());
                    QWindowSystemInterface::registerInputDevice(pen);
                    auto tablet=[&](QPointF p,bool pressed){
                        static ulong time=12000;
                        QWindowSystemInterface::handleTabletEvent(window,time+=20,pen,p,
                            QPointF(window->mapToGlobal(p.toPoint())),pressed?Qt::LeftButton:Qt::NoButton,
                            pressed?.35:0.,0,0,0.,0.,0);
                        QWindowSystemInterface::flushWindowSystemEvents();
                    };
                    tablet(start,true);
                    for(int i=1;i<=6;++i){pause(18);tablet(start+delta*i/6.,true);}
                    tablet(start+delta,false);settle();
                    if(!check(offset()>70,"native pen drag scrolls full settings"))return 8;
                    viewport->setProperty("contentY",origin);settle();

                    auto widthValue=[&]{return canvas->menu(canvas->tool()).value("panel").toMap()
                        .value("values").toMap().value("width").toDouble();};
                    if(!check(!findUi("full-value-width")&&click("full-tick-width-5")&&
                              qAbs(widthValue()-7.)<1e-6&&qAbs(offset())<1.&&
                              !visible("quickSettingsPopup")&&image("qt-sidebar-inline-presets"),
                              "tap the inline tick to choose 7 without scrolling or opening a menu"))return 8;
                    const auto frame=window->grabWindow();
                    const auto s=frame.devicePixelRatio();
                    const auto headerX=viewport->mapToScene({140.,0.}).x();
                    if(!check(!frame.isNull()&&frame.pixelColor(qRound(headerX*s),qRound(2*s))==
                              window->property("uiSurface").value<QColor>(),
                              "scrolled sliders do not overpaint the fixed header"))return 8;
                    const auto slider=point("full-slider-width");
                    const auto oldTick=point("full-tick-width-5");
                    const auto newTick=point("full-tick-width-7");
                    if(slider.x()<0||oldTick.x()<0||newTick.x()<=oldTick.x())return 8;
                    const QPointF slideFrom(oldTick.x(),slider.y()),slideTo(newTick.x(),slider.y());
                    tablet(slideFrom,true);
                    for(int i=1;i<=5;++i){pause(15);tablet(slideFrom+(slideTo-slideFrom)*i/5.,true);}
                    tablet(slideTo,false);settle();
                    if(!check(qAbs(widthValue()-16.)<1e-6&&qAbs(offset())<1.,
                              "horizontal pen drag adjusts the slider without scrolling the panel")){
                        qWarning()<<"Sidebar width and vertical scroll offset"<<widthValue()<<offset();
                        return 8;
                    }
                    // Android may synthesize a mouse sequence when a pen
                    // event hits a Qt control. The fallback must accept a
                    // vertical drag without changing ordinary taps/sliders.
                    if(!scroll->setProperty("penMouseFallback",true))return 8;
                    const auto fromControl=point("full-swatch-color-3");
                    if(!check(viewport->contains(viewport->mapFromScene(fromControl)),
                              "a color button is visible within the settings viewport"))return 8;
                    const auto colorValue=[&]{
                        return canvas->menu(canvas->tool()).value("panel").toMap()
                            .value("values").toMap().value("color");
                    };
                    const auto beforeColor=colorValue();
                    event(QEvent::MouseButtonPress,fromControl,Qt::LeftButton,Qt::LeftButton);
                    for(int i=1;i<=5;++i){
                        pause(15);
                        event(QEvent::MouseMove,fromControl+QPointF(0,-100.*i/5.),
                              Qt::NoButton,Qt::LeftButton);
                    }
                    event(QEvent::MouseButtonRelease,fromControl+QPointF(0,-100.),Qt::LeftButton,Qt::NoButton);settle();
                    if(!check(offset()>50.&&colorValue()==beforeColor,
                              "vertical stylus-to-mouse drag scrolls over a color button without selecting it")){
                        qWarning()<<"Sidebar fallback scroll and swatch values"<<offset()<<beforeColor<<colorValue();
                        return 8;
                    }
                    // Begin on the canvas half of the edge target: this must resize, not ink.
                    const auto fromPen=fullHeightGrip->mapToScene({fullHeightGrip->width()/2.+3.,fullHeightGrip->height()*.08});
                    const QPointF penDelta(quick-full,0.);
                    tablet(fromPen,true);
                    for(int i=1;i<=5;++i){
                        pause(15);tablet(fromPen+penDelta*i/5.,true);
                        if(width()!=full||!visible("sidebarSnapPreview"))return 8;
                    }
                    tablet(fromPen+penDelta,false);settle();
                    if(!check(state(true,true,false)&&width()==quick,
                              "native pen near the top previews and folds settings through the divider"))return 8;
                    QQmlExpression choosePalette(qmlContext(window),window,
                        QStringLiteral("selectSwatchPalette('@catppuccin/macchiato'); requestSidebar('rail'); syncToolSettings()"));
                    choosePalette.evaluate();
                    if(choosePalette.hasError())return 8;
                    // Use the real wheel input even on a compact desktop viewport.
                    window->resize(760,520);settle();
                    const auto openWheel=[&]{
                        const bool ok=canvas->requestToolPopup({window->width()/2.,window->height()/2.});
                        settle();
                        return ok&&visible("radialQuickSettings");
                    };
                    if(!openWheel())return 8;
                    auto *wheel=findUi("radialQuickSettings");
                    auto *wheelInput=qobject_cast<QQuickItem*>(findUi("radialSectorInput"));
                    if(!wheel||!wheelInput)return 8;
                    auto evalWheel=[&](const QString &code){
                        QQmlExpression expr(qmlContext(wheel),wheel,code);
                        return expr.evaluate();
                    };
                    auto atAngle=[&](double angle,double radius){
                        const auto theta=qDegreesToRadians(angle-90.);
                        const auto center=wheel->property("center").toDouble();
                        const auto scale=wheel->property("wheelScale").toDouble();
                        return wheelInput->mapToScene({(center+radius*std::cos(theta))*scale,
                                                       (center+radius*std::sin(theta))*scale});
                    };
                    const auto hub=atAngle(0.,0.);
                    const auto isQuick=[&]{return wheel->property("page").toInt()==0;};
                    const auto palette=[&]{return wheel->property("paletteOpen").toBool();};
                    auto ringPoint=[&](const QString &key,const QString &items=QStringLiteral("paletteItems")){
                        const auto item=items+QStringLiteral(".find(s=>s.key==='%1')").arg(key);
                        return atAngle(evalWheel(item+QStringLiteral(".mid")).toDouble(),
                                       evalWheel(item+QStringLiteral(".inner+ringThickness/2")).toDouble());
                    };
                    auto press=[&](QPointF pos){event(QEvent::MouseButtonPress,pos,Qt::LeftButton,Qt::LeftButton);};
                    auto move=[&](QPointF pos){event(QEvent::MouseMove,pos,Qt::NoButton,Qt::LeftButton);};
                    auto lift=[&](QPointF pos){event(QEvent::MouseButtonRelease,pos,Qt::LeftButton,Qt::NoButton);settle();};
                    const auto colorBeforeWheel=window->property("activeColorHex");
                    if(!check(isQuick()&&palette()&&evalWheel(QStringLiteral(
                            "paletteItems.length===28 && swatches.length===26 &&"
                            "paletteItems.every(s=>{const t=(s.mid-90)*Math.PI/180,r=(s.inner+s.outer)/2;"
                            "return currentHit(polarPosition(Math.cos(t)*r,Math.sin(t)*r))?.key===s.key})")).toBool()&&
                              image("qt-radial-palette-first"),
                              "the whole palette is immediately available in Quick Settings"))return 8;
                    const auto *hubStroke=findUi("radialLiveStroke");
                    if(!check(hubStroke&&hubStroke->property("renderedPreview").toBool()&&
                              !hubStroke->property("showFrame").toBool()&&!hubStroke->property("showFitMarker").toBool(),
                              "the hub keeps a rendered live stroke without a frame or fit marker"))return 8;
                    press(hub);
                    if(!check(isQuick()&&palette(),"touch-down in the hub does not switch modes"))return 8;
                    lift(hub);
                    if(!check(!isQuick()&&!palette()&&image("qt-radial-explicit-tools"),
                              "a deliberate center tap switches to Tools"))return 8;
                    const auto wheelTool=canvas->tool();
                    const auto compactScale=wheel->property("wheelScale").toDouble();
                    const auto tapGeometry=[&](const QString &nodeId,int depth){
                        const auto entry=QStringLiteral("rings[%1].find(e=>e.node.id==='%2')").arg(depth).arg(nodeId);
                        const auto mid=evalWheel(entry+QStringLiteral("?.mid ?? -999")).toDouble();
                        const auto radius=evalWheel(entry+QStringLiteral(" ? (%1.inner+%1.outer)/2 : 0").arg(entry)).toDouble();
                        return radius>0.&&mid!=-999.&&clickAt(atAngle(mid,radius));
                    };
                    if(!check(wheel->property("navigationDepth").toInt()==2&&
                              visible("radialLabel-group:phenix.geometry.tools")&&
                              tapGeometry("group:phenix.geometry.tools",0)&&
                              visible("radialLabel-phenix.geometry.construct.point")&&
                              tapGeometry("group:phenix.geometry.tools:switch-draw",1)&&
                              visible("radialLabel-phenix.geometry.line-tool")&&
                              !visible("radialLabel-phenix.geometry.construct.point")&&
                              wheel->property("page").toInt()==2&&canvas->tool()==wheelTool&&
                              wheel->property("wheelScale").toDouble()==compactScale&&
                              image("qt-radial-geometry-draw")&&
                              tapGeometry("group:phenix.geometry.tools:switch-construct",1)&&
                              visible("radialLabel-phenix.geometry.construct.point")&&
                              image("qt-radial-geometry-construct")&&
                              clickAt(hub)&&isQuick()&&clickAt(hub)&&!isQuick(),
                              "Geometry switches modes inside the same two radial bands at 760x520"))return 8;
                    press(hub);move(atAngle(120.,36.));move(hub);lift(hub);
                    if(!check(!isQuick()&&!palette()&&clickAt(hub)&&isQuick()&&palette(),
                              "a hub drag stays in Tools; another tap returns to Quick Settings"))return 8;
                    const auto choiceAngle=evalWheel(QStringLiteral(
                        "sectors.find(s=>s.parameter.key==='snap_property').mid")).toDouble();
                    const auto choice=atAngle(choiceAngle,(wheel->property("innerRadius").toDouble()+
                                                           wheel->property("outerRadius").toDouble())/2.);
                    if(!check(clickAt(choice)&&isQuick()&&!palette()&&
                              evalWheel(QStringLiteral("outerChoiceItems.length===3")).toBool()&&
                              image("qt-radial-option-replaces-palette"),
                              "a multi-option setting temporarily takes the outer ring"))return 8;
                    press(ringPoint("choice-1","outerChoiceItems"));move(hub);lift(hub);
                    if(!check(isQuick()&&palette()&&window->property("activeColorHex")==colorBeforeWheel&&clickAt(choice)&&!palette(),
                              "returning to the hub restores the palette without switching modes"))return 8;
                    const auto choiceTarget=ringPoint("choice-1","outerChoiceItems");
                    const auto choiceValue=evalWheel(QStringLiteral("outerChoiceItems[1].value"));
                    press(hub);move(choiceTarget);
                    if(!check(isQuick()&&!palette(),"a drag can also start in the hub with options already open"))return 8;
                    lift(choiceTarget);
                    if(!check(isQuick()&&palette()&&canvas->menu(canvas->tool()).value("panel").toMap()
                              .value("values").toMap().value("snap_property")==choiceValue,
                              "choosing from the outer ring commits the option and restores the palette"))return 8;
                    const auto lastSwatch=ringPoint("swatch-25");
                    press(hub);move(lastSwatch);
                    if(!check(isQuick()&&palette()&&window->property("activeColorHex")==colorBeforeWheel,
                              "dragging outward from the hub previews color without switching or committing"))return 8;
                    lift(lastSwatch);
                    if(!check(!visible("radialQuickSettings")&&window->property("activeColorHex").toString()=="#181926",
                              "a center-to-ring drag selects the last swatch on release"))return 8;
                    if(!check(openWheel()&&palette()&&clickAt(ringPoint("menu"))&&visible("quickSettingsPopup")&&
                              visible("paletteSelector")&&!visible("radialQuickSettings"),
                              "the radial Palette wedge opens the shared palette menu"))return 8;
                    return 0;
                }
                if(polishTest){
                    auto check=[](bool pass,const char *label){
                        std::fprintf(stderr,"Tablet UX: %s: %s\n",label,pass?"PASS":"FAIL");
                        return pass;
                    };
                    auto point=[&](const char *name){
                        auto *q=qobject_cast<QQuickItem*>(findUi(name));
                        return q&&q->isVisible()?q->mapToScene(QPointF(q->width()/2,q->height()/2)):QPointF(-1,-1);
                    };
                    auto m=[&](QEvent::Type phase,QPointF p,Qt::MouseButton trigger,Qt::MouseButtons held){
                        static ulong t=12000;
                        QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                            window,t+=20,p,QPointF(window->mapToGlobal(p.toPoint())),held,trigger,phase,Qt::NoModifier);
                    };
                    auto drag=[&](QPointF a,QPointF b){
                        m(QEvent::MouseButtonPress,a,Qt::LeftButton,Qt::LeftButton);
                        for(int i=1;i<=8;++i)m(QEvent::MouseMove,a+(b-a)*i/8.,Qt::NoButton,Qt::LeftButton);
                        m(QEvent::MouseButtonRelease,b,Qt::LeftButton,Qt::NoButton);
                        settle();
                    };
                    auto click=[&](const char *name){
                        const auto p=point(name);if(p.x()<0)return false;drag(p,p);return true;
                    };
                    auto shot=[&](const char *name){return artifacts.isEmpty()||capture(name);};
                    const auto fixture=QUrl::fromLocalFile(dir.filePath("Design notebook.canvas"));
                    if(!canvas->open(fixture)||!canvas->setNotebookPageSize({{"size","iso"},{"number",4},{"pattern",1},{"x",32},{"y",32}}))
                        return 8;
                    canvas->setTool("phenix.ink.pen");
                    const auto rotateAt=canvas->mapToScene({canvas->width()/2.,canvas->height()/2.});
                    ulong nativeStamp=100000;
                    const auto rotate=[&](Qt::NativeGestureType kind,double amount){
                        QNativeGestureEvent event(kind,QPointingDevice::primaryPointingDevice(),2,rotateAt,rotateAt,
                                                  QPointF(window->mapToGlobal(rotateAt.toPoint())),amount,{});
                        event.setTimestamp(nativeStamp+=10000); // deterministic low-velocity fixture
                        QCoreApplication::sendEvent(window,&event);
                    };
                    const auto originalScale=canvas->viewScale();
                    settle();
                    rotate(Qt::BeginNativeGesture,0.);
                    rotate(Qt::RotateNativeGesture,27.);
                    if(!check(visible("viewportAngleScale"),"the angle marks appear while twisting")||
                       (!artifacts.isEmpty()&&!window->grabWindow().save(artifacts+"/tablet-ux-rotation-level.png")))return 8;
                    rotate(Qt::EndNativeGesture,0.);
                    settle();
                    const auto previousRotation=canvas->viewRotation();
                    if(!check(visible("viewportRotationLock")&&click("viewportRotationLock")&&
                              !canvas->rotationEnabled()&&canvas->viewRotation()==previousRotation&&
                              click("viewportRotationLock")&&canvas->rotationEnabled()&&
                              canvas->viewRotation()==previousRotation,
                              "rotation lock is reachable and preserves the current angle"))return 8;
                    auto *rotationReadout=findUi("viewportRotationReadout");
                    if(!check(!visible("viewportAngleScale")&&rotationReadout&&visible("viewportRotationReadout")&&
                              rotationReadout->property("text").toString().contains("27°")&&shot("tablet-ux-rotation-readout"),
                              "canvas status shows the current free rotation")||
                       !check(click("viewportRotationReadout")&&qAbs(canvas->viewRotation())<1.e-8&&
                              qAbs(canvas->viewScale()-originalScale)<1.e-8&&!visible("viewportRotationReadout"),
                              "tapping rotation status resets only the angle"))return 8;
                    const auto priorView=canvas->extensionView();
                    const auto near=[](double a,double b){return qAbs(a-b)<1.e-8;};
                    const auto setView=[&](const QJsonObject &v){
                        if(!canvas_view(QJsonDocument(v).toJson(QJsonDocument::Compact).constData()))return false;
                        canvas->extensionViewChanged();return true;
                    };
                    const QJsonObject zoomView{{"scale",1.},{"offset",QJsonObject{{"x",0.},{"y",0.}}}};
                    const QJsonObject originView{{"scale",1.7},{"rotation",.4},{"offset",QJsonObject{{"x",600.},{"y",300.}}}};
                    if(!setView(originView))return 8;
                    auto *originMarker=findUi("canvasOriginMarker");
                    const auto originPoint=originMarker?originMarker->property("origin").toPointF():QPointF();
                    if(!check(originMarker&&originMarker->property("onScreen").toBool()&&
                              qAbs(originPoint.x()+originMarker->property("x").toDouble()-600.)<.1&&
                              qAbs(originPoint.y()+originMarker->property("y").toDouble()-300.)<.1,
                              "origin marker uses the true translated and rotated page transform"))return 8;
                    const auto zoomShot=[&](const QString &file){
                        QEventLoop frame;QTimer::singleShot(45,&frame,&QEventLoop::quit);frame.exec();
                        return artifacts.isEmpty()||window->grabWindow().save(artifacts+'/'+file+".png");
                    };
                    canvas->setSnapViewZoom(true);
                    if(!setView(zoomView))return 8;
                    rotate(Qt::BeginNativeGesture,0.);
                    rotate(Qt::ZoomNativeGesture,-.06); // 94%, before any snap.
                    const auto *zoomRing=findUi("viewportZoomActiveRing");
                    const double fixedSize=zoomRing?zoomRing->property("width").toDouble():0.;
                    const auto zoomValue=[&](const char *text){
                        const auto *value=findUi("viewportZoomValue");
                        return value&&value->property("text").toString()==QLatin1String(text);
                    };
                    // Wheel and trackpad have no finger distance: the circle
                    // keeps its size and the levels move past it.
                    const auto ringAt=[&](const char *name,double stop){
                        const auto *ring=findUi(name);
                        return ring&&visible(name)&&near(ring->property("width").toDouble(),88.*stop/canvas->viewScale());
                    };
                    const auto opacityOf=[&](const char *name){
                        const auto *item=findUi(name);
                        return item?item->property("opacity").toDouble():0.;
                    };
                    if(!check(near(fixedSize,90.)&&ringAt("viewportZoomGuide-0.75",.75)&&ringAt("viewportZoomGuide-1",1.)&&
                              ringAt("viewportZoomGuide-1.25",1.25)&&ringAt("viewportZoomGuide-1.5",1.5)&&
                              opacityOf("viewportZoomGuide-1.5")<opacityOf("viewportZoomGuide-1.25")&&
                              opacityOf("viewportZoomGuide-1.5")>0.&&near(canvas->viewScale(),.94)&&
                              zoomShot("tablet-ux-zoom-free-near-unity"),
                              "free zoom retains more landmarks with progressively fading opacity"))return 8;
                    rotate(Qt::ZoomNativeGesture,.5/.94-1.);
                    if(!check(canvas->viewZoomSnapLatched()&&near(canvas->viewScale(),.5)&&visible("viewportZoomGuide-0.75")&&
                              opacityOf("viewportZoomGuide-0.5")<1.e-6&&
                              zoomValue("50%")&&zoomShot("tablet-ux-zoom-50"),
                              "a held level retains faded neighbours without duplicating the active circle"))return 8;
                    rotate(Qt::ZoomNativeGesture,-.26); // 50% × .74 = 37%.
                    if(!check(ringAt("viewportZoomGuide-0.3333333333333333",1./3.)&&ringAt("viewportZoomGuide-0.5",.5)&&
                              near(zoomRing->property("width").toDouble(),fixedSize)&&
                              zoomShot("tablet-ux-zoom-37-and-33"),
                              "leaving a level brings back its neighbours"))return 8;
                    rotate(Qt::EndNativeGesture,0.);
                    if(!setView(zoomView))return 8;
                    rotate(Qt::BeginNativeGesture,0.);
                    rotate(Qt::ZoomNativeGesture,.324); // 132.4% raw, 4/3 exact.
                    auto *zoomCenter=findUi("viewportZoomValue");
                    if(!check(canvas->viewZoomSnapLatched()&&near(canvas->viewScale(),4./3.)&&
                              visible("viewportZoomRings")&&zoomCenter&&zoomCenter->property("text").toString()=="133.3%"&&
                              zoomShot("tablet-ux-zoom-rings"),
                              "zoom shows rings and the actual percent at an exact 4:3 stop"))return 8;
                    rotate(Qt::ZoomNativeGesture,.013);
                    if(!check(canvas->viewZoomSnapLatched()&&near(canvas->viewScale(),4./3.),
                              "small movement near the guide does not flicker"))return 8;
                    rotate(Qt::RotateNativeGesture,24.);
                    if(!check(visible("viewportAngleScale")&&visible("viewportZoomRings")&&zoomShot("tablet-ux-zoom-and-rotation"),
                              "one guide shows both zoom and rotation"))return 8;
                    rotate(Qt::ZoomNativeGesture,.035);
                    if(!check(!canvas->viewZoomSnapLatched()&&near(canvas->viewScale(),1.324*1.013*1.035),
                              "incremental zoom escapes the guide without trapping the camera"))return 8;
                    rotate(Qt::EndNativeGesture,0.);
                    settle();
                    if(!check(!visible("viewportZoomRings")&&visible("viewportZoomReadout")&&
                              click("viewportZoomReadout")&&near(canvas->viewScale(),1.)&&qAbs(canvas->viewRotation())>.1,
                              "zoom status resets the scale without resetting the angle"))return 8;
                    canvas->setSnapViewZoom(false);
                    if(!setView(zoomView))return 8;
                    rotate(Qt::BeginNativeGesture,0.);rotate(Qt::ZoomNativeGesture,.324);
                    zoomRing=findUi("viewportZoomActiveRing");
                    if(!check(!canvas->viewZoomSnapLatched()&&near(canvas->viewScale(),1.324)&&visible("viewportZoomRings")&&
                              zoomRing&&ringAt("viewportZoomGuide-1.25",1.25),
                              "free zoom keeps the true guide proportions when snapping is off"))return 8;
                    rotate(Qt::EndNativeGesture,0.);
                    canvas->setSnapViewZoom(true);
                    auto wheelView=zoomView;wheelView["scale"]=.99;
                    if(!setView(wheelView))return 8;
                    ulong wheelStamp=500000;
                    const auto zoomWheel=[&](int delta){
                        QWheelEvent event(rotateAt,QPointF(window->mapToGlobal(rotateAt.toPoint())),{},QPoint(0,delta),
                                          Qt::NoButton,Qt::NoModifier,Qt::NoScrollPhase,false);
                        event.setTimestamp(wheelStamp+=100);
                        QCoreApplication::sendEvent(canvas,&event);
                    };
                    zoomWheel(7);zoomWheel(7);
                    if(!check(canvas->viewZoomSnapLatched()&&near(canvas->viewScale(),1.)&&visible("viewportZoomRings"),
                              "small wheel events acquire a 100% stop without hiding the HUD"))return 8;
                    zoomWheel(30);
                    if(!check(!canvas->viewZoomSnapLatched()&&near(canvas->viewScale(),.99*std::pow(1.0015,44)),
                              "wheel zoom releases from accumulated raw motion"))return 8;
                    settle();settle(); // Idle, then faded.
                    if(!check(!visible("viewportZoomRings"),"wheel feedback clears after the gesture becomes idle"))return 8;
                    if(zoomUxTest)return 0;
                    if(!setView(priorView))return 8;
                    drag({450,210},{755,340});
                    drag({470,255},{720,520});
                    if(!canvas->renameNotebookPage("1","Lecture notes")||
                       !canvas->addNotebookPage({{"size","infinite"},{"pattern",4},{"x",32},{"y",32}}))return 8;
                    drag({770,180},{980,290});
                    drag({815,363},{983,208});
                    if(!canvas->renameNotebookPage("2","Idea board")||
                       !canvas->addNotebookPage({{"size","iso"},{"number",2},{"landscape",true},{"pattern",2},{"x",32},{"y",32}}))return 8;
                    drag({570,420},{862,520});
                    if(!canvas->renameNotebookPage("3","Diagram")||!canvas->save())return 8;
                    if(!check(click("notebooksActionsButton")&&visible("currentNotebookName")&&shot("tablet-ux-notebook"),
                              "notebook title and document actions are visible")||
                       !check(visible("notebookPagePicker")&&visible("quickNotebookPage")&&!visible("previousNotebookPage")&&
                              !visible("addNotebookPageButton"),"expanded notebook defaults to the list and the single add action"))return 8;
                    // Search is view-only and understands names, ordinal positions,
                    // and DIN paper sizes. Ordinary grips remain reorder handles.
                    auto *pageSearch=findUi("notebookPageSearch");
                    auto *grip=findUi("notebookPageGrip-1");
                    if(!check(pageSearch&&grip&&grip->property("glyph").toString().contains("M 9 6")&&
                              click("notebookPageGrip-1")&&
                              !findUi("notebookPagePicker")->property("selectionMode").toBool(),
                              "a normal grip depicts reordering and a tap does not enter selection"))return 8;
                    const auto query=[&](const QString &value){
                        if(!pageSearch->setProperty("text",value))return false;
                        settle();return true;
                    };
                    if(!check(query("  IDEA BOARD ")&&visible("notebookPage-2")&&!visible("notebookPage-1"),
                              "page title search ignores case and outer whitespace")||
                       !check(query("1")&&visible("notebookPage-1")&&!visible("notebookPage-2"),
                              "numeric page search uses notebook order")||
                       !check(query("DIN A4")&&visible("notebookPage-1")&&!visible("notebookPage-3")&&
                              canvas->notebookPages().value("active").toString()=="3",
                              "paper size search does not turn the page")||
                       !check(query("missing page")&&visible("emptyPageBookmarks")&&query("")&&visible("notebookPage-3"),
                              "empty search has feedback and clearing restores the list"))return 8;
                    if(!check(visible("dockTool-phenix.ink.pen")&&visible("dockTool-phenix.ink.eraser"),
                              "pen family and eraser remain in the rail while Notebook is open"))return 8;
                    if(!check(click("pageFilterButton")&&click("showPageControls")&&visible("addNotebookPageButton")&&
                              visible("previousNotebookPage"),"optional navigation tools remain available"))return 8;
                    const auto pageView=[&]{
                        return canvas_detail::object(canvas_scene("phenix.ink.pen")).value("view").toObject();
                    };
                    const auto projectedPaper=[&](double w,double h){
                        const auto v=pageView();
                        const auto origin=v.value("offset").toObject();
                        const auto scale=v.value("scale").toDouble()*96./25.4;
                        return QRectF(origin.value("x").toDouble(),origin.value("y").toDouble(),w*scale,h*scale);
                    };
                    const auto edge=[&](const char *name){return window->property(name).toReal();};
                    const auto widthMatches=[&](QRectF paper){
                        return qAbs(paper.left()-edge("guidanceLeft")-16.)<1.&&
                               qAbs(paper.right()-edge("guidanceRight")+16.)<1.;
                    };
                    if(!check(click("fitNotebookPage")&&widthMatches(projectedPaper(594.,420.))&&
                              projectedPaper(594.,420.).bottom()<canvas->height(),
                              "Fit page contains an A2 landscape page in the dock-adjusted canvas"))return 8;
                    if(!canvas->selectNotebookPage("1"))return 8;
                    settle();
                    if(!canvas_view(R"({"offset":{"x":200,"y":110},"scale":2,"rotation":0.65})"))return 8;
                    if(!check(click("fitNotebookPage")&&qAbs(canvas->viewRotation())<1.e-6&&
                              projectedPaper(210.,297.).right()<edge("guidanceRight")&&
                              projectedPaper(210.,297.).bottom()<canvas->height(),
                              "Fit page restores an upright A4 page after zoom and rotation"))return 8;
                    const double a4FitScale=canvas->viewScale();
                    // A zoom status tab can be visible even on an upright page.
                    // Fit Width starts below that actual chrome, not an assumed top.
                    const auto *status=findUi("interactionStatusStrip");
                    const double statusHeight=visible("interactionStatusStrip")&&status?status->property("height").toReal():0.;
                    const double fitWidthTop=std::max(edge("safeMargin"),edge("guidanceTop")+edge("guidanceContentInset")+statusHeight)+16.;
                    if(!check(click("fitNotebookWidth")&&canvas->viewScale()>a4FitScale&&
                              widthMatches(projectedPaper(210.,297.))&&
                              qAbs(projectedPaper(210.,297.).top()-fitWidthTop)<1.&&
                              projectedPaper(210.,297.).bottom()>canvas->height(),
                              "Fit width leaves the top of a tall page visible at reading width")||
                       !shot("tablet-ux-fit-width"))return 8;
                    const auto a4ReadingView=pageView();
                    if(!click("nextNotebookPage")||
                       !check(!visible("fitNotebookPage")&&!visible("fitNotebookWidth"),
                              "Infinite pages offer neither finite-paper action")||
                       !click("previousNotebookPage")||
                       !check(pageView()==a4ReadingView,"Fitted viewport is restored when revisiting its page")||
                       !canvas->selectNotebookPage("3"))return 8;
                    settle();
                    for(int i=0;i<20;++i){
                        auto *one=findUi("notebookThumbnail-1");
                        auto *two=findUi("notebookThumbnail-2");
                        if(one&&two&&one->property("status").toInt()==1&&two->property("status").toInt()==1)break;
                        settle();
                    }
                    const auto thumb=[&](const char *id){
                        if(auto *item=findUi(id))return item->property("source").toUrl().toString();
                        return QString{};
                    };
                    const auto first=thumb("notebookThumbnail-1"),second=thumb("notebookThumbnail-2");
                    if(!check(first.startsWith("data:image/png")&&second.startsWith("data:image/png")&&first!=second,
                              "stored pages have distinct thumbnail images")||
                       !check(canvas->notebookPages().value("active").toString()=="3","thumbnails do not switch pages"))return 8;
                    if(!click("notebookPage-2")||
                       !check(visible("notebookPagePicker")&&canvas->notebookPages().value("active").toString()=="2",
                              "wide sidebar stays open while navigating")||!shot("tablet-ux-pages")||
                       !invoke("notebookPagePicker","close"))return 8;
                    if(!click("notebooksActionsButton")||!click("moreNotebookActionsButton")||!click("shareNotebookButton")||
                       !check(visible("shareNotebookPanel")&&shot("tablet-ux-share"),"Share is in the Notebook panel"))return 8;
                    if(!click("chooseExportRegion")||!visible("exportFrameArea"))return 8;
                    m(QEvent::MouseButtonPress,{718,150},Qt::LeftButton,Qt::LeftButton);
                    m(QEvent::MouseMove,{1070,465},Qt::NoButton,Qt::LeftButton);
                    if(!shot("tablet-ux-export-frame"))return 8;
                    m(QEvent::MouseButtonRelease,{1070,465},Qt::LeftButton,Qt::NoButton);
                    settle();
                    auto *share=findUi("shareNotebookPanel");
                    const auto frame=share?share->property("frame").toRectF():QRectF{};
                    if(!check(!frame.isEmpty()&&visible("shareNotebookPanel")&&shot("tablet-ux-selected-region"),"region drag returns to Share with a frame"))return 8;
                    const auto out=artifacts.isEmpty()?dir.path():artifacts;
                    const auto png=out+"/tablet-ux-output-region.png";
                    const auto whole=out+"/tablet-ux-output-page.png";
                    const auto awaitOutput=[&]{
                        for(int i=0;i<30&&canvas->pageExportBusy();++i)settle();
                        return !canvas->pageExportBusy();
                    };
                    if(!canvas->exportPages(QUrl::fromLocalFile(png),"png",{},frame,false)||!awaitOutput())return 8;
                    const QImage exported(png);
                    if(!check(!exported.isNull()&&exported.width()==2400&&exported.height()>1500&&
                              exported.pixelColor(0,0).alpha()==0,"framed output PNG has the requested ratio and transparent paper"))return 8;
                    qsizetype painted=0;
                    for(int y=0;y<exported.height();y+=9)for(int x=0;x<exported.width();x+=9)
                        if(exported.pixelColor(x,y).alpha()>100)++painted;
                    if(!check(painted>25,"export contains actual ink"))return 8;
                    auto *format=findUi("exportFormat");
                    auto *scope=findUi("exportPageScope");
                    const auto jpeg=out+"/tablet-ux-output-region.jpg";
                    if(!format||!scope||!format->setProperty("currentIndex",1)||
                       !canvas->exportPages(QUrl::fromLocalFile(jpeg),"jpeg",{},frame,false)||!awaitOutput())return 8;
                    const QImage lossy(jpeg);
                    if(!check(!lossy.isNull()&&lossy.size()==exported.size()&&!lossy.hasAlphaChannel()&&
                              qGray(lossy.pixel(0,0))>245,"JPEG matches the selected region and uses a white matte"))return 8;
                    if(!format->setProperty("currentIndex",2)||!scope->setProperty("currentIndex",1)||
                       !check(!visible("chooseExportRegion")&&click("chooseExportPages")&&visible("exportPagePicker"),
                              "PDF selection exposes page scope instead of region controls")||
                       !click("exportPageChoice-3")||!click("exportPageChoice-1")||
                       !invoke("exportPagePicker","accept")||
                       !check(share->property("selectedIds").toList().size()==2&&shot("tablet-ux-pdf-selected"),
                              "selection from the PDF page picker appears in the export panel"))return 8;
#ifndef Q_OS_ANDROID
                    const auto selectedPdf=out+"/tablet-ux-selected-pages.pdf";
                    const auto completePdf=out+"/tablet-ux-notebook.pdf";
                    if(!canvas->exportPages(QUrl::fromLocalFile(selectedPdf),"pdf",{"3","1"},{},false)||!awaitOutput()||
                       !canvas->exportPages(QUrl::fromLocalFile(completePdf),"pdf",{"1","2","3"},{},false)||!awaitOutput())return 8;
                    QPdfDocument picked(nullptr),book(nullptr);
                    const auto pageSize=[&](QPdfDocument &pdf,int n,double w,double h){
                        const auto size=pdf.pagePointSize(n);
                        return std::abs(size.width()-w*72/25.4)<2&&std::abs(size.height()-h*72/25.4)<2;
                    };
                    if(!check(picked.load(selectedPdf)==QPdfDocument::Error::None&&picked.pageCount()==2&&
                              pageSize(picked,0,210,297)&&pageSize(picked,1,594,420),
                              "selected PDF follows notebook order and preserves both physical sheet sizes")||
                       !check(book.load(completePdf)==QPdfDocument::Error::None&&book.pageCount()==3&&
                              pageSize(book,0,210,297)&&pageSize(book,1,297,210)&&pageSize(book,2,594,420),
                              "whole notebook PDF fits infinite artwork to landscape A4 among fixed pages"))return 8;
                    for(int i=0;i<book.pageCount();++i){
                        const auto size=book.pagePointSize(i);
                        const auto preview=book.render(i,(size*(480/qMax(size.width(),size.height()))).toSize());
                        int inkPixels=0;
                        if(!preview.isNull())for(int y=0;y<preview.height();++y)for(int x=0;x<preview.width();++x)
                            if(auto pixel=preview.pixel(x,y);qAlpha(pixel)>128&&qGray(pixel)<170)++inkPixels;
                        if(!check(inkPixels>20,"PDF page contains the committed drawing"))return 8;
                        if(!artifacts.isEmpty()&&!preview.save(out+QString("/tablet-ux-pdf-page-%1.png").arg(i+1)))return 8;
                    }
#endif
                    if(!invoke("shareNotebookPanel","close")||!canvas->selectNotebookPage("1")||!canvas->exportPages(QUrl::fromLocalFile(whole),"png",{},{},true)||!awaitOutput())return 8;
                    const QImage page(whole);
                    if(!check(page.height()==2400&&page.width()==1697&&page.pixelColor(0,0).alpha()==255,
                              "A4 export uses sheet proportions independent of view"))return 8;
                    canvas->setTool("phenix.geometry.line-tool");
                    settle(); // The status strip has a new control; wait for its layout before hit testing.
                    if(!click("paperSnapToggle")||!check(visible("paperSnapChoice-lines")&&!visible("paperSnapChoice-points"),"ruled paper limits the picker to supported targets")||
                       !shot("tablet-ux-snap")||!invoke("paperSnapMenu","close"))return 8;
                    if(!canvas->action(canvas->tool(),QVariantMap{{"construction",QVariantMap{{"kind","capture"},
                          {"points",QVariantList{QVariantMap{{"x",90},{"y",140}},QVariantMap{{"x",315},{"y",280}}}}}}}))return 8;
                    settle();
                    const auto *touchDevice=new QPointingDevice("UX tablet touch",12345,QInputDevice::DeviceType::TouchScreen,
                        QPointingDevice::PointerType::Finger,QInputDevice::Capability::Position,1,0,QString(),
                        QPointingDeviceUniqueId(),QCoreApplication::instance());
                    QWindowSystemInterface::registerInputDevice(touchDevice);
                    const auto tap=[&](const char *name){
                        const auto p=point(name);if(p.x()<0)return false;
                        static ulong t=24000;
                        for(const auto state:{QEventPoint::Pressed,QEventPoint::Released}){
                            QWindowSystemInterface::TouchPoint contact;
                            contact.id=1;contact.area={QPointF(window->mapToGlobal(p.toPoint()))-QPointF(5,5),QSizeF(10,10)};
                            contact.normalPosition={p.x()/window->width(),p.y()/window->height()};
                            contact.pressure=state==QEventPoint::Pressed?1.:0.;
                            contact.state=state;
                            QWindowSystemInterface::handleTouchEvent<QWindowSystemInterface::SynchronousDelivery>(
                                window,t+=30,touchDevice,{contact});
                        }
                        settle();return true;
                    };
                    auto *done=findUi("interactionStatusConfirm");
                    if(!check(done&&done->property("text").toString()=="Done"&&done->property("height").toReal()>=48&&
                              shot("tablet-ux-done"),"Done is visible with a 48-unit target"))return 8;
                    if(!tap("interactionStatusConfirm"))return 8;
                    const auto adjustment=canvas->interaction().value("accept_adjustment");
                    if(!check(!adjustment.isValid()||adjustment.isNull(),"finger tap accepts geometry without Tab"))return 8;
                    const auto title="Field notes "+QFileInfo(dir.path()).fileName().right(6);
                    if(!click("notebooksActionsButton")||!click("moreNotebookActionsButton")||!click("openNotebookSidebarButton")||!click("newNotebookSidebarButton")||
                       !findUi("notebookNameInput")||!findUi("notebookNameInput")->setProperty("text",title)||
                       !click("createNotebookButton")||!check(canvas->notebookName()==title&&canvas->recentNotebooks().size()>0,
                                                            "new notebook is independent and previous notebook is recent"))return 8;
                    if(!click("notebooksActionsButton")||!click("moreNotebookActionsButton")||!click("openNotebookSidebarButton")||
                       !check(visible("notebookExplorer")&&!visible("notebookPagePicker")&&
                              visible("explorerCurrentNotebook")&&shot("tablet-ux-notebook-explorer"),
                              "the notebook explorer is separate from the current page order"))return 8;
                    const auto previousBook=point("notebookSearchResult-Design notebook");
                    if(previousBook.x()<0)return 8;
                    m(QEvent::MouseButtonPress,previousBook,Qt::LeftButton,Qt::LeftButton);
                    QEventLoop notebookHold;
                    QTimer::singleShot(1050,&notebookHold,&QEventLoop::quit);notebookHold.exec();
                    m(QEvent::MouseButtonRelease,previousBook,Qt::LeftButton,Qt::NoButton);
                    settle();
                    if(!check(canvas->notebookName()==title&&visible("notebookExplorerContext")&&
                              shot("tablet-ux-notebook-context")&&click("notebookContextOpen")&&
                              canvas->notebookName()=="Design notebook"&&canvas->pageTitle("2")=="Idea board",
                              "hold shows notebook actions without switching; Open restores its existing pages"))return 8;
                    // Push the managed note out of the recent list. Title search should still find it.
                    for(int i=0;i<8;++i)
                        if(!canvas->open(QUrl::fromLocalFile(dir.filePath(QString("Scratch %1.canvas").arg(i)))))return 8;
                    const auto resultName=QString("notebookSearchResult-%1").arg(title).toUtf8();
                    if(!click("notebooksActionsButton")||!click("moreNotebookActionsButton")||!click("openNotebookSidebarButton")||
                       !click("notebookSearchField"))return 8;
                    auto *notebookSearch=findUi("notebookSearchField");
                    if(!notebookSearch||!notebookSearch->property("activeFocus").toBool())return 8;
                    auto typeSearch=[&](const QString &value){
                        QKeyEvent key(QEvent::KeyPress,0,Qt::NoModifier,value);
                        QCoreApplication::sendEvent(window,&key);
                        settle();
                    };
                    typeSearch("no match xyz");
                    if(!check(visible("emptyNotebookSearch")&&visible("browseNotebookButton")&&
                              shot("tablet-ux-notebook-search-empty"),"unmatched notebook search keeps Browse files available")||
                       !click("clearNotebookSearch")||
                       !check(notebookSearch->property("text").toString().isEmpty()&&!visible("emptyNotebookSearch"),
                              "clearing notebook search restores all entries"))return 8;
                    typeSearch("  FiELD NoTeS  ");
                    if(!check(visible(resultName.constData())&&!visible("notebookSearchResult-Scratch 0")&&
                              shot("tablet-ux-notebook-search"),"case-insensitive title search includes managed notebooks beyond recents")||
                       !click(resultName.constData())||!check(canvas->notebookName()==title&&!visible("notebookSidebar")&&!visible("notebookExplorer"),
                              "title search opens the matching notebook and returns to the canvas")||
                       !canvas->open(fixture))return 8;
                    const auto ids=[&]{
                        QStringList order;
                        for(const auto &value:canvas->notebookPages().value("pages").toList())
                            order.append(value.toMap().value("id").toString());
                        return order;
                    };
                    const auto active=[&]{return canvas->notebookPages().value("active").toString();};
                    if(!canvas->selectNotebookPage("1")||!click("notebooksActionsButton")||!click("quickNotebookPage")||
                        !check(ids()==QStringList{"1","4","2","3"}&&active()=="4"&&canvas->pagePaperStyle().value("pattern")==1,
                               "one-tap matching page preserves ruled layout and inserts after current"))return 8;
                    if((!visible("notebookPagePicker")&&!click("notebooksActionsButton"))||
                        !click("previousNotebookPage")||!check(active()=="1"&&visible("notebookPagePicker"),"previous page keeps page navigation in place")||
                        !click("nextNotebookPage")||!check(active()=="4","next page follows the displayed order")||
                        !click("previousNotebookPage")||!click("notebookPageMore-1")||!click("duplicateNotebookPage")||
                        !check(ids()==QStringList{"1","5","4","2","3"}&&active()=="5"&&canvas->pageTitle("5")=="Lecture notes (copy)",
                               "duplicate selects an independent copy after the original"))return 8;
                    if(!shot("tablet-ux-ordered-pages"))return 8;
                    auto from=point("notebookPageGrip-5"),to=point("notebookPageGrip-2");
                    if(from.x()<0||to.x()<0)return 8;
                    drag(from,to);
                    if(!check(ids()==QStringList{"1","4","2","5","3"}&&active()=="5",
                              "dragging the grip changes order without losing the active page")||
                       !invoke("notebookPagePicker","close")||!canvas->openRecentNotebook(fixture)||
                       !check(ids()==QStringList{"1","4","2","5","3"}&&active()=="5",
                              "order, local labels and active page survive reopening"))return 8;
                    if(!click("notebooksActionsButton")||
                       !click("pageFilterButton")||!click("showBookmarkedPages")||
                       !check(visible("emptyPageBookmarks"),"empty bookmarks filter explains how to add one")||
                       !click("pageFilterButton")||!click("bookmarkCurrentPage")||
                       !check(!visible("emptyPageBookmarks")&&visible("notebookPage-5")&&
                              !visible("notebookPage-4"),"bookmark filter shows only the bookmarked page"))return 8;
                    if(!click("previousNotebookPage")||
                       !check(active()=="2"&&visible("notebookPage-5"),"previous page still follows notebook order while filtering"))return 8;
                    if(!shot("tablet-ux-bookmarked-pages")||
                       !click("notebookPage-5")||!check(active()=="5","tapping a bookmark jumps to its page"))return 8;
                    if(!invoke("notebookPagePicker","close")||!canvas->open(fixture)||
                       !click("notebooksActionsButton")||
                       !click("pageFilterButton")||!click("showBookmarkedPages")||
                       !check(visible("notebookPage-5"),"bookmark survives reopening the notebook")||
                       !click("pageFilterButton")||!click("bookmarkCurrentPage")||
                       !check(visible("emptyPageBookmarks"),"removing a bookmark updates the filtered list")||
                       !click("pageFilterButton")||!click("showBookmarkedPages")||
                       !check(visible("notebookPage-5"),"clearing the bookmark filter shows all pages again"))return 8;
                    const auto renameNotebook=[&](const QString &name){
                        return click("moreNotebookActionsButton")&&click("renameNotebookButton")&&
                            findUi("pageTitleInput")&&findUi("pageTitleInput")->setProperty("text",name)&&
                            invoke("renamePageDialog","accept");
                    };
                    if(!renameNotebook("Design book")||!canvas->open(fixture)||
                       !check(canvas->notebookName()=="Design book"&&canvas->pageTitle("2")=="Idea board",
                              "a notebook title is stored in the file")||
                       !click("notebooksActionsButton")||!renameNotebook("")||
                       !check(canvas->notebookName()=="Design notebook","without a title a notebook has its file name"))return 8;
                    const auto foreign=dir.filePath("Not a notebook.canvas");
                    {QFile file(foreign);if(!file.open(QIODevice::WriteOnly)||file.write(QByteArray(8192,'x'))!=8192)return 8;}
                    if(!check(!canvas->openRecentNotebook(QUrl::fromLocalFile(foreign))&&canvas->notebookName()=="Design notebook"&&
                              canvas->error()=="This file is not a Canvas notebook."&&canvas->save()&&QFileInfo(foreign).size()==8192,
                              "a file in another format is refused with the reason and stays as it is")||
                       !click("notebooksActionsButton"))return 8;
                    // Add enough pages that the destination cannot be reached on the visible list.
                    for(int i=0;i<10;++i)if(!canvas->addNotebookPage({{"size","infinite"}}))return 8;
                    const auto destination=ids().last();
                    if(!canvas->selectNotebookPage("5")||!click("pageFilterButton")||!click("bookmarkCurrentPage")||
                       !click("pageFilterButton")||!click("showBookmarkedPages")||!click("openPageJump"))return 8;
                    auto *jumpInput=findUi("pageNumberInput");
                    auto *jumpConfirm=findUi("confirmPageJump");
                    if(!jumpInput||!jumpConfirm||!jumpInput->property("activeFocus").toBool())return 8;
                    QKeyEvent pageDown(QEvent::KeyPress,Qt::Key_PageDown,Qt::NoModifier);
                    QCoreApplication::sendEvent(window,&pageDown);
                    if(!check(active()=="5"&&jumpInput->property("activeFocus").toBool(),
                              "page keys do not hijack a focused number field"))return 8;
                    typeSearch("0");
                    if(!check(!jumpConfirm->property("enabled").toBool()&&active()=="5",
                              "invalid page number cannot navigate"))return 8;
                    QKeyEvent backspace(QEvent::KeyPress,Qt::Key_Backspace,Qt::NoModifier);
                    QCoreApplication::sendEvent(window,&backspace);
                    typeSearch("15");
                    if(!check(jumpConfirm->property("enabled").toBool()&&shot("tablet-ux-page-jump"),
                              "page count opens a numeric jump with the correct range"))return 8;
                    QKeyEvent enter(QEvent::KeyPress,Qt::Key_Return,Qt::NoModifier);
                    QCoreApplication::sendEvent(window,&enter);
                    settle();
                    if(!check(active()==destination&&visible("notebookPage-5")&&
                              visible("returnFromPageJump")&&!visible("pageNumberInput"),
                              "Enter jumps to an offscreen page without losing the Bookmarks filter"))return 8;
                    if(!canvas->moveNotebookPage("5","1"))return 8;
                    settle();
                    auto *jumpBack=findUi("returnFromPageJump");
                    if(!check(jumpBack&&jumpBack->property("text").toString()=="Back to page 1"&&
                              click("returnFromPageJump")&&active()=="5"&&!visible("returnFromPageJump"),
                              "one-tap return follows the original page after reorder"))return 8;
                    const auto originalOrder=ids();
                    const auto originalActive=active();
                    const auto originalPaper=canvas->pagePaperStyle();
                    const auto editablePath=dir.filePath("Portable review notes.canvas");
                    if(!invoke("notebookPagePicker","close")||!click("notebooksActionsButton")||!click("moreNotebookActionsButton")||!click("shareNotebookButton")||
                       !check(click("saveNotebookCopyButton")&&visible("notebookCopyFileDialog"),
                              "editable notebook copy is available from Share / Export")||
                       !invoke("notebookCopyFileDialog","reject"))return 8;
                    if(!check(!canvas->saveNotebookCopy(fixture),
                              "saving a copy cannot replace its original notebook")||
                       !canvas->saveNotebookCopy(QUrl::fromLocalFile(editablePath))||
                       !check(canvas->error().isEmpty(),"retrying a copy clears the previous file error")||
                       !awaitOutput()||!QFileInfo::exists(editablePath))return 8;
                    const auto waitImport=[&]{
                        for(int i=0;i<30&&canvas->fileImportBusy();++i)settle();
                        return !canvas->fileImportBusy();
                    };
                    if(!canvas->openNotebookFile(QUrl::fromLocalFile(editablePath),true)||!waitImport()||
                       !check(canvas->notebookName()=="Portable review notes"&&ids()==originalOrder&&
                              active()==originalActive&&canvas->pagePaperStyle()==originalPaper,
                              "an editable copy reopens with the same page order, active page and paper"))return 8;
                    if(!canvas->addNotebookPage({{"size","infinite"}})||!canvas->save()||
                       !check(ids().size()==originalOrder.size()+1,
                              "the imported notebook copy can be edited")||
                       !canvas->openRecentNotebook(fixture)||
                       !check(ids()==originalOrder&&active()==originalActive&&canvas->pagePaperStyle()==originalPaper,
                              "editing the copy leaves the original mixed-page notebook untouched"))return 8;
                    window->resize(800,600);
                    if(!window->setProperty("dockX",1.))return 8;
                    settle();
                    if(!click("notebooksActionsButton"))return 8;
                    auto *fitWidth=findUi("fitNotebookWidth");
                    if(!check(fitWidth&&visible("fitNotebookWidth")&&
                              fitWidth->property("width").toDouble()>=48.&&
                              fitWidth->property("height").toDouble()>=48.,
                              "compact right-sidebar reading controls retain a 48-unit target")||
                       !check(tap("fitNotebookWidth")&&widthMatches(projectedPaper(210.,297.))&&
                              projectedPaper(210.,297.).right()<edge("guidanceRight"),
                              "touch fits the sheet in the visible area when the sidebar is on the right")||
                       !shot("tablet-ux-fit-width-compact")||!invoke("notebookPagePicker","close"))return 8;
                    const auto corrupt=dir.filePath("Not a notebook.canvas");
                    {QFile invalid(corrupt);if(!invalid.open(QIODevice::WriteOnly)||invalid.write("invalid")!=7)return 8;}
                    if(!canvas->openNotebookFile(QUrl::fromLocalFile(corrupt),true)||!waitImport()||
                       !check(ids()==originalOrder&&active()==originalActive,
                              "an invalid provider copy never replaces the open notebook"))return 8;
                    return 0;
                }
                if(menuTest||resourceTest||notebookManagementTest){
                    auto check=[](bool ok,const char *label){
                        std::fprintf(stderr,"Menus %s: %s\n",label,ok?"PASS":"FAIL");return ok;
                    };
                    auto point=[&](const char *name){
                        auto *item=qobject_cast<QQuickItem*>(findUi(name));
                        if(!item||!item->isVisible()){
                            std::fprintf(stderr,"Menus control unavailable: %s\n",name);
                            return QPointF(-1,-1);
                        }
                        auto center=[&]{return item->mapToScene(QPointF(item->width()/2,item->height()/2));};
                        // The scroll area now includes frame and import actions;
                        // a visible delegate may still be clipped below the screen.
                        for(auto *ancestor=item->parentItem();ancestor;ancestor=ancestor->parentItem()){
                            if(!ancestor->clip()||!ancestor->property("contentY").isValid())continue;
                            const auto at=ancestor->mapFromScene(center());
                            if(!ancestor->contains(at)){
                                const auto y=ancestor->property("contentY").toDouble();
                                const auto min=ancestor->property("originY").toDouble();
                                const auto max=min+std::max(0.,ancestor->property("contentHeight").toDouble()-ancestor->height());
                                ancestor->setProperty("contentY",std::clamp(y+at.y()-ancestor->height()/2.,min,max));
                                settle();
                            }
                            if(!ancestor->contains(ancestor->mapFromScene(center()))){
                                std::fprintf(stderr,"Menus control remains outside its scroll viewport: %s\n",name);
                                return QPointF(-1,-1);
                            }
                        }
                        return center();
                    };
                    auto event=[&](QEvent::Type type,QPointF p,Qt::MouseButton button,Qt::MouseButtons buttons){
                        static ulong time=2000;
                        time+=32;
                        QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                          window,time,p,QPointF(window->mapToGlobal(p.toPoint())),buttons,button,type,Qt::NoModifier);
                    };
                    auto click=[&](const char *name){
                        settle();
                        const auto p=point(name);
                        if(p.x()<0)return false;
                        event(QEvent::MouseButtonPress,p,Qt::LeftButton,Qt::LeftButton);
                        event(QEvent::MouseButtonRelease,p,Qt::LeftButton,Qt::NoButton);
                        settle();
                        return true;
                    };
                    auto drag=[&](QPointF start,QPointF end){
                        event(QEvent::MouseButtonPress,start,Qt::LeftButton,Qt::LeftButton);
                        for(int i=1;i<=8;++i)
                            event(QEvent::MouseMove,start+(end-start)*(i/8.),Qt::NoButton,Qt::LeftButton);
                        event(QEvent::MouseButtonRelease,end,Qt::LeftButton,Qt::NoButton);
                        settle();
                    };
                    auto attached=[&](const char *name,bool right){
                        auto *dock=qobject_cast<QQuickItem*>(findUi("anchoredDock"));
                        auto *panel=qobject_cast<QQuickItem*>(findUi(name));
                        if(!dock||!panel||!panel->isVisible())return false;
                        bool child=false;
                        for(auto *parent=panel->parentItem();parent;parent=parent->parentItem())
                            if(parent==dock){child=true;break;}
                        const auto local=panel->mapToItem(dock,QPointF());
                        const auto gutter=0.;
                        return child&&local.x()>=0&&local.x()+panel->width()<=dock->width()+1&&
                            qAbs((right?local.x():local.x()+panel->width())-(right?gutter:dock->width()-gutter))<1;
                    };
                    auto image=[&](const char *name){return artifacts.isEmpty()||capture(name);};
                    if(notebookManagementTest){
                        const auto pageCount=[&]{return canvas->notebookPages().value("pages").toList().size();};
                        const auto active=[&]{return canvas->notebookPages().value("active").toString();};
                        const auto visibleCount=[&]{
                            const auto pages=canvas->notebookPages().value("pages").toList();
                            return std::count_if(pages.cbegin(),pages.cend(),[](const auto &row){return !row.toMap().value("hidden").toBool();});
                        };
                        const auto inkCount=[&]{
                            return canvas->visibleState().value("objects").toObject().value("count").toInt();
                        };
                        const auto wait=[](int ms){QEventLoop loop;QTimer::singleShot(ms,&loop,&QEventLoop::quit);loop.exec();};
                        const auto longPress=[&](const char *name){
                            const auto p=point(name);
                            if(p.x()<0)return false;
                            event(QEvent::MouseButtonPress,p,Qt::LeftButton,Qt::LeftButton);
                            wait(QGuiApplication::styleHints()->mousePressAndHoldInterval()+150);
                            event(QEvent::MouseButtonRelease,p,Qt::LeftButton,Qt::NoButton);
                            settle();return true;
                        };
                        // Press a vertical slider at a fraction of its track.
                        const auto slideTo=[&](const char *name,double fraction){
                            settle();
                            auto *slider=qobject_cast<QQuickItem*>(findUi(name));
                            if(!slider||!slider->isVisible())return false;
                            const auto p=slider->mapToScene({slider->width()/2,10+(slider->height()-20)*(1-fraction)});
                            event(QEvent::MouseButtonPress,p,Qt::LeftButton,Qt::LeftButton);
                            event(QEvent::MouseButtonRelease,p,Qt::LeftButton,Qt::NoButton);
                            settle();return true;
                        };
                        auto *pen=new QPointingDevice("Notebook management stylus",7951,QInputDevice::DeviceType::Stylus,
                            QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,
                            1,1,QString(),QPointingDeviceUniqueId(),QCoreApplication::instance());
                        QWindowSystemInterface::registerInputDevice(pen);
                        const auto penClick=[&](const char *name){
                            const auto p=point(name);if(p.x()<0)return false;
                            static ulong time=14000;
                            for(bool down:{true,false}){
                                QWindowSystemInterface::handleTabletEvent(window,time+=35,pen,p,
                                    QPointF(window->mapToGlobal(p.toPoint())),down?Qt::LeftButton:Qt::NoButton,
                                    down?.5:0.,0,0,0.,0.,0);
                                QWindowSystemInterface::flushWindowSystemEvents();
                            }
                            settle();return true;
                        };
                        for(bool right:{false,true}){
                            window->resize(right?800:1280,right?600:800);
                            if(!window->setProperty("dockX",right?1.:0.)||
                               !canvas->open(QUrl::fromLocalFile(dir.filePath(right?"notebook-right.canvas":"notebook-left.canvas"))))return 8;
                            settle();
                            if(!canvas->setNotebookPageSize({{"size","iso"},{"number",4},{"pattern",2},{"x",32},{"y",32}})||
                               !canvas->continueNotebook()||!canvas->continueNotebook()||!click("notebooksActionsButton"))return 8;
                            auto *panel=findUi("notebookSidebar");
                            if(!check(panel&&panel->property("expanded").toBool()&&attached("notebookSidebar",right),
                                      "notebook management opens on the configured dock side"))return 8;
                            const auto resizeTo=[&](const char *width){
                                const auto target=panel->property(width).toDouble();
                                const auto current=window->property("sidebarExtent").toDouble();
                                const auto from=point("sidebarWidthGrip");
                                if(from.x()<0)return false;
                                drag(from,from+QPointF((target-current)*(right?-1.:1.),0));
                                return qAbs(window->property("sidebarExtent").toDouble()-target)<1.;
                            };
                            if(!check(resizeTo("quickWidth")&&panel->property("quick").toBool()&&
                                      visible("quickNotebookAppearance")&&!visible("notebookPageList")&&
                                      image(right?"qt-notebook-quick-right":"qt-notebook-quick-left"),
                                      "the shared grip exposes only current-page quick controls")||
                               !check(slideTo("quickNotebookSpacing",std::log(7./3.)/std::log(40./3.))&&
                                      qAbs(canvas->pagePaperStyle().value("x").toDouble()-7.*96./25.4)<.01&&
                                      qAbs(canvas->pagePaperStyle().value("y").toDouble()-7.*96./25.4)<.01&&
                                      canvas->pagePaperStyle().value("pattern").toInt()==2,
                                      "7 mm spacing preserves the grid and uses physical units")||
                               !check(penClick("quickPreviousPage")&&active()=="2"&&inkCount()==0&&
                                      canvas->pagePaperStyle().value("x").toDouble()==32.,
                                      "pen page turn preserves the other page's spacing without marking paper")||
                               !check(penClick("quickNextPage")&&active()=="3"&&inkCount()==0&&
                                      penClick("quickPreviousPage")&&active()=="2"&&inkCount()==0,
                                      "both quick page turns accept pen without marking paper")||
                               !check(click("quickNotebook-pattern")&&visible("pagePatternChoices")&&
                                      !visible("pageContextPattern")&&!visible("pageAppearanceBack")&&
                                      penClick("pagePatternChoice-4")&&canvas->pagePaperStyle().value("pattern").toInt()==4&&
                                      penClick("pagePatternChoice-2")&&canvas->pagePaperStyle().value("pattern").toInt()==2&&
                                      inkCount()==0&&click("quickNotebook-pattern")&&!visible("pagePatternChoices")&&
                                      !findUi("notebookPageActions")->property("opened").toBool()&&click("quickNotebook-pattern")&&visible("pagePatternChoices")&&
                                      click("quickNotebook-pattern")&&!findUi("notebookPageActions")->property("opened").toBool(),
                                      "a quick tile opens one editor, pen choices apply at once and the tile closes it")||
                               !check(resizeTo("expandedWidth")&&panel->property("expanded").toBool()&&
                                      visible("notebookPageList"),"the same grip restores management"))return 8;
                            if(!check(!visible("notebookTransferTab")&&!visible("notebookResourcesTab")&&
                                      !visible("shareNotebookButton")&&click("notebookPageMore-1")&&
                                      visible("notebookPageActions")&&active()=="2"&&
                                      findUi("pageContextPaste")&&!findUi("pageContextPaste")->property("enabled").toBool()&&
                                      image(right?"qt-notebook-context-right":"qt-notebook-context-left")&&
                                      click("pageContextHidden")&&visibleCount()==2&&pageCount()==3&&active()=="2",
                                      "per-page context hides the targeted page without navigating or deleting it")||
                               !check(!canvas->stepNotebookPage(-1)&&active()=="2",
                                      "ordinary page turn skips the hidden first row"))return 8;
#ifndef Q_OS_ANDROID
                            if(!right){
                                const auto path=dir.filePath("visible-notebook-pages.pdf");
                                if(!canvas->exportPages(QUrl::fromLocalFile(path),"pdf",{"1","2","3"},{},false))return 8;
                                for(int i=0;i<200&&canvas->pageExportBusy();++i)wait(25);
                                QPdfDocument pdf(nullptr);
                                if(!check(!canvas->pageExportBusy()&&pdf.load(path)==QPdfDocument::Error::None&&pdf.pageCount()==2,
                                          "rendered PDF omits hidden pages even when explicitly passed"))return 8;
                                settle();
                            }
#endif
                            if(!check(click("notebookPage-1")&&click("unhideSelectedNotebookPages")&&visibleCount()==3,
                                      "hidden rows remain selectable in management")||
                               !check(longPress("notebookPage-1")&&findUi("notebookPageGrip-1")&&
                                      findUi("notebookPageGrip-1")->property("checkable").toBool()&&
                                      findUi("notebookPageGrip-1")->property("checked").toBool()&&
                                      click("cutSelectedNotebookPages")&&pageCount()==3,
                                      "cut is pending without deleting the original")||
                               !check(click("pasteNotebookPages")&&pageCount()==3&&active()=="2",
                                      "pasting a pending cut preserves page identities and active editor"))return 8;
                            const auto rows=canvas->notebookPages().value("pages").toList();
                            if(!check(rows[0].toMap().value("id")=="2"&&rows[1].toMap().value("id")=="1"&&
                                      rows[2].toMap().value("id")=="3","cut preserves ordered identities"))return 8;
                            // The cut reordered the model while the active editor stayed
                            // on its first row. The compact viewport can virtualize the
                            // moved delegate until the list is scrolled to its new index.
                            // Position the viewport, then exercise the actual pointer and
                            // undo controls rather than invoking page commands.
                            auto *list=qobject_cast<QQuickItem*>(findUi("notebookPageList"));
                            if(!list||!list->isVisible()||list->height()<=0)return 8;
                            const auto reveal=[&]{
                                QQmlExpression position(qmlContext(list),list,
                                    QStringLiteral("forceLayout(); positionViewAtIndex(1,ListView.Center)"));
                                position.evaluate();
                                settle();
                                return !position.hasError()&&point("notebookPage-1").x()>=0;
                            };
                            if(!check(reveal(),"the reordered page is reachable in the compact list"))return 8;
                            if(!check(longPress("notebookPage-1")&&image(right?"qt-page-management-right":"qt-page-management-left")&&
                                      click("deleteSelectedNotebookPages")&&pageCount()==2&&active()=="2",
                                      "delete acts at once and keeps the active page")||
                               !check(click("undoDeletePages")&&canvas->notebookPages().value("pages").toList()==rows&&active()=="2"&&
                                      !visible("undoDeletePages"),
                                      "undo restores every page in place")||
                               !check(reveal()&&longPress("notebookPage-1")&&click("deleteSelectedNotebookPages")&&
                                      pageCount()==2&&active()=="2"&&
                                      canvas->notebookPages().value("pages").toList()[1].toMap().value("id")=="3",
                                      "a second delete preserves the remaining active page")||
                               !invoke("notebookSidebar","close"))return 8;
                        }
                        return 0;
                    }
                    if(resourceTest){
                        appearance.setTestScheme(Qt::ColorScheme::Dark);
                        if(!canvas->open(QUrl::fromLocalFile(dir.filePath("resources-review.canvas"))))return 8;
                        settle();
                        auto *resources=mediaRuntime(window->contentItem());
                        QImage sample(72,52,QImage::Format_ARGB32_Premultiplied);
                        sample.fill(QColor("#779fba"));
                        const auto source=dir.filePath("Palette sample.payload");
                        if(!check(resources!=nullptr,"the real notebook resource runtime is loaded")||
                           !check(sample.save(source,"PNG"),"create an image for resource testing")||
                           !check(resources->addResourceSource(QVariantMap{{"kind","file"},{"url",QUrl::fromLocalFile(source)}}),
                                  "save an image in Resources without placing it")){
                            std::fprintf(stderr,"Resource fixture: canvas error '%s', diag %d, editing busy %d\n",
                                qPrintable(canvas->error()),canvas->diagnosticRecording(),canvas->extensionEditingBusy());
                            return 8;
                        }
                        for(int i=0;i<20&&resources->resourceBusy();++i)settle();
                        if(!check(!resources->resourceBusy()&&QFile::remove(source)&&
                                  resources->addResourceLink("https://example.com/notes")&&resources->resources().size()==2&&
                                  click("notebooksActionsButton")&&click("moreNotebookActionsButton")&&click("notebookResourcesTab")&&visible("resourceSearch"),
                                  "resource rows include saved files and separate links"))return 8;
                        const auto imageEntry=resources->resources().at(1).toMap();
                        if(!check(imageEntry.value("mime")=="image/png",
                                  "File import detects the actual PNG despite an unknown extension"))return 8;
                        const auto rowName=("resourceRow-"+imageEntry.value("id").toString()).toUtf8();
                        auto *search=findUi("resourceSearch");
                        if(!check(search&&search->setProperty("text","palette"),"search resource names"))return 8;
                        settle();
                        if(!check(visible(rowName.constData())&&image("qt-notebook-resources-populated")&&
                                  invoke("notebookSidebar","close"),"the named resource is found without its original file"))return 8;
                        canvas->setTool("phenix.media.resources");
                        settle();
                        const QPointF insertion(870,405);
                        const auto *resourceTouch=new QPointingDevice("Resource tablet touch",39473,QInputDevice::DeviceType::TouchScreen,
                            QPointingDevice::PointerType::Finger,QInputDevice::Capability::Position,1,0,QString(),
                            QPointingDeviceUniqueId(),QCoreApplication::instance());
                        QWindowSystemInterface::registerInputDevice(resourceTouch);
                        const auto tapResource=[&](QPointF at){
                            static ulong t=36000;
                            for(const auto state:{QEventPoint::Pressed,QEventPoint::Released}){
                                QWindowSystemInterface::TouchPoint contact;
                                contact.id=1;contact.area={QPointF(window->mapToGlobal(at.toPoint()))-QPointF(5,5),QSizeF(10,10)};
                                contact.normalPosition={at.x()/window->width(),at.y()/window->height()};
                                contact.pressure=state==QEventPoint::Pressed?1.:0.;contact.state=state;
                                QWindowSystemInterface::handleTouchEvent<QWindowSystemInterface::SynchronousDelivery>(
                                    window,t+=30,resourceTouch,{contact});
                            }
                            settle();
                        };
                        tapResource(insertion);
                        auto *resourceMenu=findUi("canvasContextBubble");
                        if(!check(canvas->tool()=="phenix.media.resources"&&visible("canvasContextBubble")&&resourceMenu&&
                                  resourceMenu->property("at").toPointF()==insertion&&image("qt-resources-insert-here"),
                                  "finger tap opens the Resources insert menu at the input point"))return 8;
                        if(!invoke("canvasContextBubble","close"))return 8;
                        auto *pen=new QPointingDevice("Resource tablet pen",39474,QInputDevice::DeviceType::Stylus,
                            QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,
                            1,3,QString(),QPointingDeviceUniqueId(),QCoreApplication::instance());
                        QWindowSystemInterface::registerInputDevice(pen);
                        for(int i=0;i<2;++i){
                            QWindowSystemInterface::handleTabletEvent(window,ulong(36100+i*30),pen,insertion,
                                window->mapToGlobal(insertion),i==0?Qt::LeftButton:Qt::NoButton,
                                i==0?.5:0.,0,0,0.,0.,0);
                        }
                        settle();
                        if(!check(visible("canvasContextBubble")&&resourceMenu->property("at").toPointF()==insertion,
                                  "pen tip opens the same anchored menu"))return 8;
                        const auto linkEntry=resources->resources().front().toMap();
                        const auto linkRow=("resourceRow-"+linkEntry.value("id").toString()).toUtf8();
                        if(!check(click("canvasContextAction")&&visible("resourceSearch")&&
                                  visible(rowName.constData())&&!visible(linkRow.constData())&&!visible("resourceAdd")&&
                                  image("qt-resources-placement-picker"),
                                  "place picker shows compatible items and no management actions"))return 8;
                        auto *placeSearch=findUi("resourceSearch");
                        if(!check(placeSearch&&placeSearch->setProperty("text","no matching resource"),
                                  "filter the placement list"))return 8;
                        settle();
                        if(!check(!visible(rowName.constData())&&click("resourceClearSearch")&&visible(rowName.constData()),
                                  "clear search restores matching resources")||
                           !check(click("resourcePlacementClose")&&!visible("resourcePlacementTitle")&&
                                  canvas->contextPlacement(insertion,false).value("type").toString().isEmpty(),
                                  "closing the picker does not insert anything"))return 8;
                        tapResource(insertion);
                        if(!check(click("canvasContextAction")&&visible("resourceSearch")&&click(rowName.constData()),
                                  "choose a saved image from the anchored menu after deleting the original"))return 8;
                        for(int i=0;i<20&&resources->resourceBusy();++i)settle();
                        settle();
                        if(!check(canvas->contextPlacement(insertion,false).value("type")=="phenix.media.raster"&&
                                  !canvas->contextPlacement(QPointF(0,0),false).contains("type")&&image("qt-resource-placed-at-tap"),
                                  "placed at the held document coordinate, not the origin"))return 8;
                        if(!check(resources->removeResource(imageEntry.value("id").toString())&&
                                  canvas->contextPlacement(insertion,false).value("type")=="phenix.media.raster",
                                  "removing a saved source never deletes existing placements"))return 8;
                        canvas->undo();
                        settle();
                        if(!check(canvas->contextPlacement(insertion,false).value("type").toString().isEmpty(),
                                  "undo removes the placement without changing Resources"))return 8;
                        const QString diagram="flowchart LR\nStart[Capture] --> End[Reuse]";
                        auto *clipboard=QGuiApplication::clipboard();
                        clipboard->setText(diagram);
                        if(!check(click("notebooksActionsButton")&&click("moreNotebookActionsButton")&&click("notebookResourcesTab")&&
                                  visible("resourceAdd")&&!visible("resourceAddFile")&&!visible("resourceAddLink")&&
                                  image("qt-resources-add-button")&&click("resourceAdd")&&
                                  visible("resourceSourcePicker")&&visible("resourceBrowseFile"),
                                  "one bottom-of-panel Add opens the File and Clipboard chooser"))return 8;
                        if(!check(visible("resourceClipboardChoice-text/x-mermaid")&&
                                  visible("resourceClipboardChoice-text/plain")&&image("qt-resources-add-chooser"),
                                  "the chooser offers both valid clipboard interpretations")||
                           !check(click("resourceSourceBack")&&visible("resourceSearch")&&visible("resourceAdd")&&
                                  !visible("resourceSourcePicker"),"Back returns to the saved resource list"))return 8;
                        auto *addFill=findUi("resourceAddFill");
                        auto *addAction=findUi("resourceAdd");
                        const auto diameter=addFill ? addFill->property("width").toDouble() : 0.;
                        const auto reverseAccent=[&]{
                            const auto fill=addFill->property("color").value<QColor>();
                            const auto ink=addAction->property("iconColor").value<QColor>();
                            return fill.isValid()&&ink.isValid()&&fill.blue()>fill.red()&&
                                qGray(fill.rgb())-qGray(ink.rgb())>90;
                        };
                        if(!check(addAction&&diameter>=48&&addFill->property("height").toDouble()==diameter&&
                                  addFill->property("radius").toDouble()==diameter/2&&reverseAccent(),
                                  "the Add action uses a blue circular fill and dark glyph with a full touch target"))return 8;
                        appearance.setTestScheme(Qt::ColorScheme::Light);
                        settle();
                        if(!check(reverseAccent()&&image("qt-resources-light"),
                                  "the reverse accent remains readable in light mode"))return 8;
                        appearance.setTestScheme(Qt::ColorScheme::Dark);
                        settle();
                        clipboard->clear();
                        if(!check(click("resourceAdd")&&!visible("resourceClipboardChoice-text/x-mermaid")&&
                                  visible("resourceBrowseFile")&&image("qt-resources-empty-clipboard"),
                                  "empty clipboard leaves the File action available"))return 8;
                        clipboard->setText(diagram);
                        if(!check(click("resourceRefreshClipboard")&&visible("resourceClipboardChoice-text/x-mermaid"),
                                  "Refresh updates the visible clipboard choices without closing the picker"))return 8;
                        clipboard->setText("Clipboard changed after opening");
                        if(!check(click("resourceClipboardChoice-text/x-mermaid"),"save the selected clipboard interpretation"))return 8;
                        for(int i=0;i<20&&resources->resourceBusy();++i)settle();
                        const auto fromClipboard=resources->resources().front().toMap();
                        if(!check(!visible("resourceSourcePicker")&&fromClipboard.value("mime")=="text/x-mermaid"&&
                                  canvas->frameRows("phenix.diagram.mermaid-frame").isEmpty(),
                                  "saving Clipboard into Resources does not place it on the canvas")||
                           !invoke("notebookSidebar","close"))return 8;
                        if(!check(resources->placeResource(fromClipboard,QRectF(100,30,1000,700),
                                    resources->captureResourcePlacement(insertion)),
                                  "place the saved Mermaid source through its contributing provider"))return 8;
                        for(int i=0;i<20&&resources->resourceBusy();++i)settle();
                        const auto placed=canvas->frameRows("phenix.diagram.mermaid-frame").value(0).toMap();
                        if(!check(placed.value("payload").toMap().value("source").toString().contains("Start[Capture]"),
                                  "the saved diagram uses the original clipboard snapshot"))return 8;
                        canvas->undo();settle();
                        QFile mmd(dir.filePath("Mermaid without extension"));
                        const auto secondDiagram=diagram+"\nEnd --> Archive";
                        if(!mmd.open(QIODevice::WriteOnly)||mmd.write(secondDiagram.toUtf8())<=0)return 8;
                        mmd.close();
                        if(!resources->addResourceSource(QVariantMap{{"kind","file"},{"url",QUrl::fromLocalFile(mmd.fileName())}}))return 8;
                        for(int i=0;i<20&&resources->resourceBusy();++i)settle();
                        const auto fromFile=resources->resources().front().toMap();
                        if(!check(fromFile.value("name")=="Mermaid without extension"&&fromFile.value("mime")=="text/x-mermaid",
                                  "file source automatically selects Mermaid over its plain text fallback"))return 8;
                        clipboard->setImage(sample);
                        if(!check(click("notebooksActionsButton")&&click("moreNotebookActionsButton")&&click("notebookResourcesTab")&&click("resourceAdd")&&
                                  visible("resourceClipboardChoice-image")&&click("resourceClipboardChoice-image"),
                                  "choose the image interpretation of a clipboard bitmap"))return 8;
                        for(int i=0;i<20&&resources->resourceBusy();++i)settle();
                        if(!check(resources->resources().front().toMap().value("mime")=="image/png"&&
                                  canvas->frameRows("phenix.media.raster").isEmpty(),
                                  "the clipboard bitmap is saved inside the notebook without placing it"))return 8;
                        clipboard->setText("https://example.invalid/research");
                        if(!check(click("resourceAdd")&&visible("resourceClipboardChoice-link")&&
                                  visible("resourceClipboardChoice-text/plain")&&click("resourceClipboardChoice-link")&&
                                  resources->resources().front().toMap().value("url")=="https://example.invalid/research",
                                  "offer Link and Text separately and save the link without fetching it")||
                           !check(image("qt-resources-saved-mixed"),"render the saved resources with mixed source types"))return 8;
                        return 0;
                    }

                    if(!check(canvas->setNotebookPageSize({{"size","iso"},{"number",4},{"pattern",1},{"x",32},{"y",32}})&&
                              canvas->addNotebookPage({{"size","infinite"},{"pattern",4},{"x",32},{"y",32}})&&
                              canvas->addNotebookPage({{"size","iso"},{"number",2},{"landscape",true},{"pattern",2},{"x",32},{"y",32}}),
                              "create three notebook pages with distinct layouts")||
                       !check(click("notebooksActionsButton"),"open Notebook from its dock action"))return 8;
                    const auto previewSource=[&](const char *name){
                        if(auto *item=findUi(name))return item->property("source").toUrl().toString();
                        return QString{};
                    };
                    for(int i=0;i<20&&previewSource("notebookThumbnail-3").isEmpty();++i)settle();
                    if(!check(attached("notebookSidebar",false)&&
                              visible("notebookPageSearch")&&visible("notebookHeaderSave")&&visible("notebookHeaderShare")&&
                              !visible("openNotebookSidebarButton")&&!visible("saveNotebookSidebarButton")&&
                              !visible("shareNotebookButton")&&!visible("notebookTransferTab")&&!visible("notebookResourcesTab")&&
                              visible("notebookPageMore-3")&&previewSource("notebookThumbnail-3").startsWith("data:image/png")&&image("qt-notebook-sidebar"),
                              "notebook opens as a page list with compact file actions, not dashboard tabs")||
                       !check(click("moreNotebookActionsButton")&&visible("saveNotebookSidebarButton")&&visible("shareNotebookButton")&&
                              click("notebookTransferTab")&&visible("exportFromNotebookTab")&&!visible("notebookPagePicker")&&image("qt-notebook-import-export")&&
                              click("notebookPagesTab")&&click("moreNotebookActionsButton")&&click("notebookResourcesTab")&&
                              visible("notebookResourceLibrary")&&visible("resourceSearch")&&
                              !visible("exportFromNotebookTab")&&image("qt-notebook-resources")&&
                              click("notebookPagesTab")&&visible("notebookPagePicker"),
                              "optional transfer and resources are reached from notebook actions, not the page list")||
                       !check(click("notebookPage-1")&&canvas->notebookPages().value("active").toString()=="1"&&
                              visible("notebookPagePicker"),
                              "the unified Notebook list switches pages directly")||
                       !check(click("moreNotebookActionsButton")&&click("openNotebookSidebarButton")&&visible("notebookExplorer")&&visible("browseNotebookButton")&&
                              !visible("notebookPagePicker")&&image("qt-open-notebook-sidebar")&&
                              invoke("notebookExplorer","close"),"the explorer has its own attached sidebar until Browse")||
                       !check(click("notebooksActionsButton")&&attached("notebookSidebar",false)&&visible("notebookPagePicker")&&
                              image("qt-notebook-pages-sidebar")&&click("notebookPage-2"),"page list is attached")||
                       !check(window->property("activePaletteName").toString()=="@system","system palette is the clean default")||
                       !check(click("moreNotebookActionsButton"),"open More notebook actions")||
                       !check(click("notebookPalettesButton")&&attached("paletteManager",false)&&
                              image("qt-swatches-sidebar")&&invoke("paletteManager","close"),"starter swatches are discoverable from Notebook")||
                       !check(click("appSettingsSidebarButton")&&
                              attached("notebookSidebar",false)&&!visible("diagnosticRecordButton")&&image("qt-app-settings-sidebar")&&
                              invoke("notebookSidebar","close"),"app settings have a dedicated section")||
                       !check(click("appSettingsSidebarButton")&&click("openDiagnosticsSidebarButton")&&
                              visible("diagnosticRecordButton")&&image("qt-diagnostics-sidebar")&&
                              invoke("notebookSidebar","close"),"diagnostics have a dedicated section")||
                       !check(click("allToolsButton")&&attached("toolLibraryPopup",false)&&image("qt-tools-sidebar")&&
                              invoke("toolLibraryPopup","close"),"tools are attached"))return 8;
                    const auto diagnostics=[&]{
                        return click("appSettingsSidebarButton")&&click("openDiagnosticsSidebarButton")&&visible("diagnosticRecordButton");
                    };
                    const auto beginRecording=[&]{
                        return diagnostics()&&click("diagnosticRecordButton")&&
                            invoke("diagnosticConsentDialog","accept")&&canvas->diagnosticRecording();
                    };
                    const auto stopRecording=[&]{
                        return diagnostics()&&click("diagnosticRecordButton")&&
                            invoke("diagnosticSaveFileDialog","reject")&&!canvas->diagnosticRecording()&&canvas->diagnosticAvailable();
                    };
                    if(!check(beginRecording(),"diagnostics starts a recording through consent"))return 8;
                    if(!click("notebooksActionsButton"))return 8;
                    auto *lockedPage=findUi("notebookPage-1");
                    if(!check(lockedPage&&!lockedPage->property("enabled").toBool()&&
                              canvas->notebookPages().value("active").toString()=="2"&&
                              invoke("notebookPagePicker","close"),"active recording preserves the page baseline"))return 8;
                    canvas->setTool("phenix.ink.pen");
                    drag({600,230},{700,230});
                    if(!check(stopRecording(),"cancelling Save keeps the stopped recording pending")||
                       !check(click("notebooksActionsButton")&&click("notebookPage-1")&&
                              canvas->notebookPages().value("active").toString()=="1"&&canvas->diagnosticAvailable(),
                              "a pending recording survives changing pages")||
                       !check(diagnostics()&&click("discardDiagnosticSidebarButton")&&
                              invoke("diagnosticDiscardDialog","reject")&&canvas->diagnosticAvailable(),
                              "cancelling Discard keeps the pending capture")||
                       !check(diagnostics()&&click("discardDiagnosticSidebarButton")&&click("confirmDiscardDiagnosticButton")&&
                              !canvas->diagnosticAvailable()&&beginRecording(),
                              "explicit discard clears the pending capture and allows restarting"))return 8;
                    if(!stopRecording()||!diagnostics()||!click("discardDiagnosticSidebarButton")||
                       !click("confirmDiscardDiagnosticButton")||!click("notebooksActionsButton")||
                       !click("notebookPage-2"))return 8;
                    constexpr auto layers="phenix.layers.manage";
                    auto names=[&]{
                        QStringList result;
                        for(const auto &row:canvas->menu(layers).value("rows_panel").toMap().value("rows").toList())
                            result.append(row.toMap().value("label").toString());
                        return result;
                    };
                    if(!canvas->action(layers,QVariantMap{{"op","add"},{"name","Upper test layer"}})||
                       !check(click("dockTool-phenix.layers.manage")&&attached("sidebarToolSettingsHost",false)&&
                              names().size()>=2,"layers open in the sidebar"))return 8;
                    const auto rows=canvas->menu(layers).value("rows_panel").toMap().value("rows").toList();
                    auto gripName=[&](int i){return QString("reorderGrip-%1").arg(rows.at(i).toMap().value("key").toString()).toUtf8();};
                    const auto before=names();
                    const auto from=point(gripName(0).constData());
                    const auto to=point(gripName(1).constData());
                    if(!check(from.x()>=0&&to.y()>from.y(),"layer grips are visible"))return 8;
                    drag(from,to);
                    const auto after=names();
                    if(!check(after.size()==before.size()&&after[0]==before[1]&&after[1]==before[0]&&image("qt-layers-sidebar"),
                              "native pointer drag updates the layer order")||
                       !invoke("sidebarToolSettingsHost","close"))return 8;
                    // Request real plugin actions from a stroke rather than
                    // constructing an artificial context menu fixture.
                    canvas->setTool("phenix.ink.pen");
                    drag({810,685},{1030,685});
                    const QPointF at(980,685);
                    if(!check(canvas->showContext(at),"a stroke offers context actions"))return 8;
                    settle();
                    auto *bubble=findUi("canvasContextBubble");
                    if(!check(bubble&&visible("canvasContextBubble")&&!bubble->property("modal").toBool()&&
                              qAbs(bubble->property("x").toDouble()+bubble->property("width").toDouble()/2-at.x())<2&&
                              bubble->property("y").toDouble()<at.y()&&image("qt-context-speech-bubble"),
                              "context bubble anchors and flips near the bottom")||
                       !invoke("canvasContextBubble","close"))return 8;
                    window->resize(800,600);
                    if(!window->setProperty("dockX",1.0)||!check(click("notebooksActionsButton")&&
                        attached("notebookSidebar",true)&&image("qt-notebook-sidebar-mirrored"),"mirrored compact sidebar"))return 8;
                    return 0;
                }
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
                if(notebookTest){
                    constexpr auto pen="phenix.ink.pen";
                    const auto file=QUrl::fromLocalFile(dir.filePath("mixed-pages.canvas"));
                    auto check=[](bool ok,const char *what){
                        std::fprintf(stderr,"Notebook %s: %s\n",what,ok?"PASS":"FAIL");return ok;
                    };
                    auto picker=[&]{
                        return visible("notebookPagePicker")||
                            (invoke("notebooksActionsButton","clicked")&&visible("notebookPagePicker"));
                    };
                    auto menu=[&](const char *name){return picker()&&invoke(name,"clicked");};
                    auto select=[&](const char *id){return picker()&&invoke(id,"clicked");};
                    auto page=[&](const char *id,double width,double height,int pattern,double x=32.){
                        const auto catalog=canvas->notebookPages();
                        if(catalog.value("active").toString()!=id)return false;
                        for(const auto &item:catalog.value("pages").toList()){
                            const auto row=item.toMap();
                            if(row.value("id").toString()==id)return row.value("width_mm").toDouble()==width&&
                                row.value("height_mm").toDouble()==height&&row.value("pattern").toInt()==pattern&&
                                row.value("x").toDouble()==x;
                        }
                        return false;
                    };
                    auto paper=[&](int pattern,int spacing){
                        if(!menu("moreNotebookActionsButton")||!invoke("paperSettingsButton","clicked"))return false;
                        auto *type=findUi("paperPattern");auto *x=findUi("paperX");
                        return type&&x&&type->setProperty("currentIndex",pattern)&&x->setProperty("value",spacing)&&invoke("applyPaperSettings","clicked");
                    };
                    auto size=[&](const char *button,int index,int orientation){
                        if(!picker())return false;
                        if(qstrcmp(button,"editNotebookPageButton")==0){
                            const auto active=canvas->notebookPages().value("active").toString();
                            const auto more=("notebookPageMore-"+active).toUtf8();
                            if(!invoke(more.constData(),"clicked")||!invoke(button,"clicked")||
                               !invoke("pageSizeChoice-5","clicked"))return false;
                        }else if(qstrcmp(button,"addNotebookPageButton")==0){
                            if(!invoke("quickNotebookPage","pressAndHold")||!invoke("pageSizeChoice-5","clicked"))return false;
                        }else if(!invoke(button,"clicked"))return false;
                        auto *model=findUi("notebookSheetSize"),*direction=findUi("notebookSheetOrientation");
                        return model&&direction&&model->setProperty("currentIndex",index)&&direction->setProperty("currentIndex",orientation)&&invoke("applyNotebookSheetSize","clicked");
                    };
                    auto view=[]{
                        return canvas_detail::object(canvas_scene("phenix.ink.pen")).value("view").toObject();
                    };
                    auto count=[]{
                        int n=0;
                        for(const auto &group:canvas_detail::object(canvas_scene("phenix.ink.pen")).value("groups").toArray()){
                            const auto id=group.toObject().value("object");
                            if(!id.isUndefined()&&!id.isNull())++n;
                        }
                        return n;
                    };
                    auto stroke=[&](QPointF start,QPointF end){
                        static ulong time=2000;
                        auto event=[&](QEvent::Type type,QPointF p,Qt::MouseButton button,Qt::MouseButtons buttons){
                            time+=32;
                            QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                              window,time,p,QPointF(window->mapToGlobal(p.toPoint())),buttons,button,type,Qt::NoModifier);
                        };
                        event(QEvent::MouseButtonPress,start,Qt::LeftButton,Qt::LeftButton);
                        event(QEvent::MouseMove,end,Qt::NoButton,Qt::LeftButton);
                        event(QEvent::MouseButtonRelease,end,Qt::LeftButton,Qt::NoButton);
                    };
                    auto saveShot=[&](const char *name){return artifacts.isEmpty()||capture(name);};
                    // A page's layout and palette are persisted separately.
                    // Exercise the color API with real shell layout changes
                    // and inspect the committed rendering, not just labels.
                    auto linkedPaint=QJsonDocument::fromJson(R"json({
                      "presets":{
                        "Day":{"Ink":{"label":"Ink","rgb":[27,49,90]},"Paper":{"label":"Paper","rgb":[241,226,189]}},
                        "Night":{"Ink":{"label":"Ink","rgb":[28,96,43]},"Paper":{"label":"Paper","rgb":[205,225,215]}}},
                      "active":"Day","paper":{"slot":"Paper","fallback":[241,226,189]}
                    })json").object();
                    const auto fixedPaint=QJsonDocument::fromJson(R"json({
                      "presets":{},"active":null,"paper":{"slot":null,"fallback":[213,235,250]}
                    })json").object();
                    auto paperRgb=[&](const QJsonObject &expected,const QJsonArray &rgb){
                        const auto state=QJsonDocument::fromVariant(canvas->documentPaint()).object();
                        return state.value("catalog").toObject()==expected&&state.value("paper_rgb").toArray()==rgb;
                    };
                    auto inkRgb=[&](const QJsonArray &rgb){
                        for(const auto &entry:canvas_detail::object(canvas_scene(pen)).value("groups").toArray()){
                            const auto group=entry.toObject();
                            if(group.value("object").isNull()||group.value("object").isUndefined())continue;
                            for(const auto &item:group.value("paths").toArray()){
                                const auto path=item.toObject();
                                if(path.value("color").toArray()==rgb||path.value("stroke").toObject().value("color").toArray()==rgb)
                                    return true;
                            }
                        }
                        return false;
                    };
                    if(!check(canvas->open(file)&&size("editNotebookPageButton",5,0)&&
                              canvas->setDocumentPaint(linkedPaint.toVariantMap())&&paper(1,32)&&page("1",210,297,1)&&
                              paperRgb(linkedPaint,{241,226,189}),"create A4 ruled without replacing linked paper"))return 8;
                    canvas->setTool(pen);
                    if(!canvas->selectNamedBrushColor(pen,"Ink"))return 8;
                    const auto a4View=view();
                    const auto a4=canvas_detail::viewTransform(a4View);
                    stroke(a4.map(QPointF(200,180)),a4.map(QPointF(950,180)));
                    if(!check(count()==1&&inkRgb({27,49,90}),"linked ink starts inside and crosses the edge"))return 8;
                    const auto outside=a4.map(QPointF(835,180)).toPoint();
                    const auto inside=a4.map(QPointF(700,180)).toPoint();
                    stroke(outside,QPointF(outside)+QPointF(20,30));
                    if(!check(count()==1,"reject a press outside the sheet"))return 8;
                    settle();
                    const auto frame=window->grabWindow();
                    const auto dpr=frame.devicePixelRatio();
                    if(!check(frame.rect().contains(outside*dpr)&&frame.rect().contains(inside*dpr)&&
                            frame.pixelColor(outside*dpr)==window->property("uiPasteboard").value<QColor>()&&
                            qGray(frame.pixel(inside*dpr))<120,"clip crossing ink on screen")||
                        !saveShot("qt-notebook-a4"))return 8;
                    // Rotate and zoom around the same on-sheet anchor, then
                    // sample opposite sides along the same retained stroke.
                    const auto anchor=QPointF(700,180);
                    auto rotated=a4View;
                    rotated["scale"]=a4View.value("scale").toDouble()*1.12;
                    rotated["rotation"]=.32;
                    const auto origin=a4.map(anchor)-canvas_detail::viewTransform(rotated).map(anchor)+
                        canvas_detail::viewTransform(rotated).map(QPointF());
                    rotated["offset"]=QJsonObject{{"x",origin.x()},{"y",origin.y()}};
                    auto setView=[&](const QJsonObject &data){
                        if(!canvas_view(QJsonDocument(data).toJson(QJsonDocument::Compact).constData()))return false;
                        canvas->setTool("phenix.navigation.pan");canvas->setTool(pen);settle();return true;
                    };
                    if(!setView(rotated))return 8;
                    const auto posed=canvas_detail::viewTransform(rotated);
                    const auto turned=window->grabWindow();
                    const auto turnInside=posed.map(QPointF(700,180)).toPoint()*turned.devicePixelRatio();
                    const auto turnOutside=posed.map(QPointF(835,180)).toPoint()*turned.devicePixelRatio();
                    if(!check(turned.rect().contains(turnInside)&&turned.rect().contains(turnOutside)&&
                        qGray(turned.pixel(turnInside))<120&&turned.pixelColor(turnOutside)==window->property("uiPasteboard").value<QColor>(),"clip paper and crossing ink under zoom and rotation")||
                        !saveShot("qt-notebook-a4-rotated"))return 8;
                    canvas->setTool("phenix.navigation.pan");
                    stroke(turnOutside,turnOutside+QPoint(42,35));
                    if(!check(view()!=rotated&&count()==1,"allow navigation starting beyond paper")||!setView(a4View))return 8;
                    if(!check(size("addNotebookPageButton",0,0)&&paper(4,24)&&page("2",0,0,4,24)&&count()==0,"append isolated infinite dots page"))return 8;
                    canvas->undo();
                    if(!check(count()==0,"must not undo previous-page ink"))return 8;
                    if(!canvas->setDocumentPaint(fixedPaint.toVariantMap())||!paper(4,24)||
                       !canvas->setParameter(pen,"color",QVariantList{103,35,20}))return 8;
                    stroke({380,365},{640,365});
                    if(!check(count()==1&&inkRgb({103,35,20})&&paperRgb(fixedPaint,{213,235,250}),"store literal ink and fixed paper on infinite page")||
                       !saveShot("qt-notebook-infinite"))return 8;
                    if(!check(size("addNotebookPageButton",3,1)&&paper(2,40)&&page("3",594,420,2,40)&&count()==0,"append A2 landscape rectangular grid"))return 8;
                    const auto a2View=view();
                    const auto sheet=canvas_detail::viewTransform(a2View);
                    stroke(sheet.map(QPointF(500,400)),sheet.map(QPointF(900,440)));
                    if(!check(count()==1,"paint distinct ink on A2")||!saveShot("qt-notebook-a2"))return 8;
                    if(!check(select("notebookPage-1")&&page("1",210,297,1)&&view()==a4View&&count()==1,"return to A4 with its ink, pattern and view"))return 8;
                    canvas->undo();
                    if(!check(count()==0,"undo uses the reopened page’s own in-session history"))return 8;
                    canvas->redo();
                    if(!check(count()==1,"redo restores only the active page’s ink"))return 8;
                    linkedPaint["active"]="Night";
                    if(!check(canvas->setDocumentPaint(linkedPaint.toVariantMap())&&page("1",210,297,1)&&
                        paperRgb(linkedPaint,{205,225,215})&&inkRgb({28,96,43}),"palette switch recolors only the linked finite page"))return 8;
                    if(!check(select("notebookPage-2")&&page("2",0,0,4,24)&&count()==1&&
                        paperRgb(fixedPaint,{213,235,250})&&inkRgb({103,35,20}),"other page retains its own layout and literal colors"))return 8;
                    if(!check(select("notebookPage-3")&&canvas->save()&&canvas->open(file)&&page("3",594,420,2,40)&&view()==a2View&&count()==1,"reopen restores A2 active page and its local view"))return 8;
                    if(!check(select("notebookPage-2")&&page("2",0,0,4,24)&&count()==1&&
                        paperRgb(fixedPaint,{213,235,250})&&inkRgb({103,35,20}),"reopen restores infinite page layout and literal colors"))return 8;
                    if(!check(select("notebookPage-1")&&page("1",210,297,1)&&count()==1&&
                        paperRgb(linkedPaint,{205,225,215})&&inkRgb({28,96,43}),"reopen restores finite page layout, links and fallbacks")||
                        !picker()||!saveShot("qt-notebook-pages"))return 8;
                    return 0;
                }
                if(paletteTest){
                    constexpr auto pen="phenix.ink.pen";
                    const auto file=QUrl::fromLocalFile(dir.filePath("paint.canvas"));
                    if(!canvas->open(file))return 8;
                    canvas->setTool(pen);
                    if(!canvas->setParameter(pen,"width",16.))return 8;
                    auto field=[&](const char *name,const char *value){
                        auto *item=findUi(name);return item&&item->setProperty("text",QString::fromUtf8(value));
                    };
                    auto openPalette=[&]{
                        return invoke("notebooksActionsButton","clicked")&&invoke("moreNotebookActionsButton","clicked")&&
                               invoke("documentPalettesButton","clicked")&&visible("documentPaletteEditor");
                    };
                    auto create=[&](const char *name){
                        return field("documentPaletteName",name)&&invoke("createDocumentPalette","clicked");
                    };
                    auto swatch=[&](const char *key,const char *rgb,bool edit){
                        if(edit){const auto name=QByteArray("editDocumentSwatch-")+key;if(!invoke(name.constData(),"clicked"))return false;}
                        else if(!field("documentSwatchKey",key))return false;
                        return field("documentSwatchHex",rgb)&&invoke("storeDocumentSwatch","clicked");
                    };
                    auto activate=[&](const char *box,int index){
                        auto *item=findUi(box);
                        return item&&item->setProperty("currentIndex",index)&&
                            QMetaObject::invokeMethod(item,"activated",Qt::DirectConnection,Q_ARG(int,index));
                    };
                    auto openPaper=[&]{
                        return invoke("notebooksActionsButton","clicked")&&invoke("moreNotebookActionsButton","clicked")&&
                               invoke("paperSettingsButton","clicked")&&visible("paperSettings");
                    };
                    auto stroke=[&](int y){
                        QPointF start(380,y),end(650,y);
                        static ulong time=1000;
                        auto event=[&](QEvent::Type type,QPointF p,Qt::MouseButton button,Qt::MouseButtons buttons){
                            time+=32;
                            QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                              window,time,p,QPointF(window->mapToGlobal(p.toPoint())),buttons,button,type,Qt::NoModifier);
                        };
                        event(QEvent::MouseButtonPress,start,Qt::LeftButton,Qt::LeftButton);
                        event(QEvent::MouseMove,end,Qt::NoButton,Qt::LeftButton);
                        event(QEvent::MouseButtonRelease,end,Qt::LeftButton,Qt::NoButton);
                        settle();
                    };
                    auto pixel=[&](QPoint p,const char *rgb){
                        const auto img=window->grabWindow();
                        if(img.isNull())return false;
                        p=QPoint(p.x()*img.width()/window->width(),p.y()*img.height()/window->height());
                        const auto color=img.pixelColor(p),expected=QColor(rgb);
                        if(std::abs(color.red()-expected.red())<=4&&std::abs(color.green()-expected.green())<=4&&std::abs(color.blue()-expected.blue())<=4)return true;
                        std::fprintf(stderr,"Document color pixel %d,%d: expected %s got %s\n",p.x(),p.y(),rgb,qPrintable(color.name()));
                        return false;
                    };
                    if(!openPalette()||!create("Day")||!swatch("A","#b92d2d",false)||!swatch("B","#3852ad",false)||!swatch("C","#faf0d0",false)||
                       !capture("qt-document-colors-editor")||!invoke("applyDocumentPalette","clicked"))return 8;
                    if(!openPaper()||!activate("paperPaintSource",4)||!invoke("applyPaperSettings","clicked"))return 8;
                    if(!invoke("quick-color","clicked")||!invoke("namedBrushSwatch-A","clicked"))return 8;
                    stroke(250);
                    if(!invoke("quick-color","clicked")||!capture("qt-document-colors-brush-choices")||
                       !invoke("preset-color-2","clicked"))return 8;
                    stroke(330);
                    if(!pixel({500,250},"#b92d2d")||!pixel({500,330},"#b92d2d")||!pixel({800,210},"#faf0d0")||
                       !capture("qt-document-colors-day"))return 8;
                    const auto beforeDraft=canvas->documentPaint();
                    if(!openPalette()||!create("Discard me")||!invoke("cancelDocumentPalette","clicked")||
                       canvas->documentPaint()!=beforeDraft)return 8;
                    // Keep the brush bound across the Day -> Night switch.
                    // The wheel must use the resolved RGB, not its saved fallback.
                    if(!invoke("quick-color","clicked")||!invoke("namedBrushSwatch-A","clicked"))return 8;
                    if(!invoke("quick-color","clicked")||!invoke("manageLinkedPalettesButton","clicked")||
                       !visible("documentPaletteEditor")||!create("Night")||!swatch("A","#329b55",true)||!swatch("C","#24385b",true)||
                       !invoke("applyDocumentPalette","clicked"))return 8;
                    if(!pixel({500,250},"#329b55")||!pixel({500,330},"#b92d2d")||!pixel({800,210},"#24385b")||
                       !capture("qt-document-colors-night"))return 8;
                    if(!canvas->requestToolPopup({700,450}))return 8;
                    settle();
                    auto *wheel=findUi("radialQuickSettings");
                    if(!wheel||!visible("radialQuickSettings"))return 8;
                    QQmlExpression rgb(qmlContext(wheel),wheel,QStringLiteral("JSON.stringify(currentPaletteRgb)"));
                    if(rgb.evaluate().toString()!="[50,155,85]"||!capture("qt-document-colors-linked-radial")||
                       !invoke("radialQuickSettings","close"))return 8;
                    canvas->undo();settle();
                    const bool undoInk=pixel({500,250},"#b92d2d"),undoPaper=pixel({800,210},"#faf0d0");
                    if(!undoInk||!undoPaper){
                        QImage probe(window->size(),QImage::Format_ARGB32_Premultiplied);probe.fill(canvas->fillColor());
                        {QPainter painter(&probe);canvas->paint(&painter);}
                        std::fprintf(stderr,"Palette undo painter ink=%s paper=%s snapshot: %s\n",
                            qPrintable(probe.pixelColor(500,250).name()),qPrintable(probe.pixelColor(800,210).name()),
                            canvas_detail::payload(canvas->documentPaint()).constData());return 8;
                    }
                    canvas->redo();settle();
                    if(!openPaper()||!activate("paperPaintSource",1)||!field("paperColor","#ffffff")||
                       !invoke("applyPaperSettings","clicked")||!pixel({800,210},"#ffffff"))return 8;
                    if(!canvas->save()||!canvas->open(file))return 8;
                    settle();
                    if(!pixel({500,250},"#329b55")||!pixel({500,330},"#b92d2d")||!pixel({800,210},"#ffffff"))return 8;
                    if(!capture("qt-document-colors-fixed-paper-reopened"))return 8;
                    std::fprintf(stderr,"Document palette and paper UI replay: PASS\n");return 0;
                }
                if(paperTest) {
                    using namespace canvas_paper;
                    // Verify pattern phase stays in document space under a
                    // rotated/panned view, including negative coordinates.
                    const auto view=QTransform::fromTranslate(90,60).rotate(27).scale(1.5,1.5);
                    const QRectF sampleBounds(0,0,200,180);
                    Layer probe;probe.pattern=Pattern::Dots;probe.x=24.;probe.y=16.;
                    int dotted=0,lined=0;
                    bool expectedMark=false;
                    auto inspectDot=[&](QPointF p){
                        ++dotted;
                        expectedMark|=QLineF(p,view.map(QPointF(-24,16))).length()<1e-8;
                    };
                    auto inspectLine=[&](QPointF,QPointF){++lined;};
                    visit(probe,view,sampleBounds,inspectLine,inspectDot);
                    if(!expectedMark||dotted<10||lined)return 8;
                    dotted=0;
                    visit(probe,QTransform::fromScale(.1,.1),sampleBounds,inspectLine,inspectDot);
                    if(dotted||lined)return 8;
                    probe.pattern=Pattern::Ruled;
                    visit(probe,view,sampleBounds,[&](QPointF a,QPointF b){
                        const auto inv=view.inverted();
                        if(std::abs(inv.map(a).y()-inv.map(b).y())>1e-8)expectedMark=false;
                        ++lined;
                    },inspectDot);
                    if(dotted||lined<3||!expectedMark)return 8;
                    // Drive the production dialog, then check the persisted
                    // preference and rendered scene (not only a model value).
                    const QVariant previous=canvas->uiPreference("paperStyle",QString("{}"));
                    const auto restore=qScopeGuard([&]{canvas->setUiPreference("paperStyle",previous);});
                    auto openPaper=[&]{
                        return invoke("notebooksActionsButton","clicked")&&invoke("moreNotebookActionsButton","clicked")&&
                               invoke("paperSettingsButton","clicked")&&visible("paperSettings");
                    };
                    if(!openPaper())return 8;
                    if(!artifacts.isEmpty()&&!capture("qt-canvas-paper-settings"))return 8;
                    auto *pattern=findUi("paperPattern");
                    auto *customPaper=findUi("customPaper");
                    auto *paperColor=findUi("paperColor");
                    if(!pattern||!customPaper||!paperColor||!customPaper->setProperty("checked",true)||
                       !paperColor->setProperty("text","#384c6a"))return 8;
                    for(const auto &[index,name]:std::vector<std::pair<int,QString>>{
                            {1,"ruled"},{2,"rectangular"},{3,"hexagonal"},{4,"dots"}}) {
                        if(index!=1&&!openPaper())return 8;
                        if(!pattern->setProperty("currentIndex",index)||!invoke("applyPaperSettings","clicked"))return 8;
                        const auto style=QJsonObject::fromVariantMap(canvas->pagePaperStyle());
                        if(style.value("pattern").toInt()!=index)return 8;
                        // The generic tool controls consume this descriptor.
                        // It must offer only modes supported by the selected paper.
                        const QString lineTool="phenix.geometry.line-tool";
                        const auto params=canvas->menu(lineTool).value("panel").toMap().value("parameters").toList();
                        QStringList modes;
                        for(const auto &parameter:params){
                            const auto p=parameter.toMap();
                            if(p.value("key").toString()!="snap_to_paper")continue;
                            for(const auto &choice:p.value("kind").toMap().value("choices").toList())
                                modes.append(choice.toList().value(1).toString());
                        }
                        const QStringList expected=index==1?QStringList{"off","lines"}:
                            index==4?QStringList{"off","points"}:QStringList{"off","lines","points","both"};
                        if(modes!=expected){
                            std::fprintf(stderr,"Paper snap descriptor mismatch for %s: %s\n",qPrintable(name),qPrintable(modes.join(",")));
                            return 8;
                        }
                        const auto frame=window->grabWindow();
                        if(frame.isNull())return 8;
                        const QRect region=frame.rect().adjusted(frame.width()/3,frame.height()/3,
                                                               -frame.width()/3,-frame.height()/3);
                        const auto applied=canvas_paper::Style::fromPreferences(style.toVariantMap());
                        if(applied.color!=QColor("#384c6a"))return 8;
                        const int delta=canvas_paper::Layer{}.on(applied.color).red()-applied.color.red();
                        int marks=0,base=0;
                        for(int y=region.top();y<=region.bottom();++y)
                            for(int x=region.left();x<=region.right();++x)
                                {
                                    const auto pixel=frame.pixelColor(x,y);
                                    const int diff=pixel.red()-applied.color.red();
                                    if(pixel==applied.color)++base;
                                    else if(diff>=delta/4&&diff<=delta &&
                                            pixel.blue()-applied.color.blue()>0 &&
                                            pixel.blue()-applied.color.blue()<=delta)++marks;
                                }
                        if(marks<20||base<region.width()*region.height()/2){
                            std::fprintf(stderr,"Paper did not paint %s: %d mark pixels\n",qPrintable(name),marks);
                            return 8;
                        }
                        if(!artifacts.isEmpty()&&!capture(QString("qt-canvas-paper-")+name))return 8;
                    }
                    // Render an uncommitted paper color against the existing
                    // page and its real marks. Both the painter and scene graph
                    // run this same check; the document and undo state are inert.
                    {
                        const auto committed=canvas->documentPaint();
                        const auto style=canvas->pagePaperStyle();
                        const auto original=canvas->effectivePaperColor();
                        const bool undo=canvas->canUndo(),redo=canvas->canRedo();
                        const QColor preview("#a6c4df");
                        const auto hasPaperPixels=[&](const QColor &color){
                            settle();
                            const auto frame=window->grabWindow();
                            const auto region=frame.rect().adjusted(frame.width()/3,frame.height()/3,
                                                                   -frame.width()/3,-frame.height()/3);
                            int base=0;
                            for(int y=region.top();y<=region.bottom();++y)
                                for(int x=region.left();x<=region.right();++x)
                                    if(frame.pixelColor(x,y)==color)++base;
                            return !frame.isNull()&&base>region.width()*region.height()/2;
                        };
                        const auto unchanged=[&]{
                            return canvas->documentPaint()==committed&&canvas->pagePaperStyle()==style&&
                                   canvas->effectivePaperColor()==original&&canvas->canUndo()==undo&&canvas->canRedo()==redo;
                        };
                        canvas->previewPaperColor(preview);
                        if(!hasPaperPixels(preview)||!unchanged()||
                           (!artifacts.isEmpty()&&!capture("qt-canvas-paper-live-preview")))return 8;
                        canvas->clearPaperColorPreview();
                        if(!hasPaperPixels(original)||!unchanged()||
                           (!artifacts.isEmpty()&&!capture("qt-canvas-paper-preview-canceled")))return 8;
                    }
                    // Exercise the named chip and the live Qt pointer route,
                    // not a programmatically pre-enabled parameter. Check a
                    // finite first page, an infinite second page, and return.
                    constexpr auto lineTool="phenix.geometry.line-tool";
                    constexpr auto penTool="phenix.ink.pen";
                    const auto patternStyle=[](int kind){return QVariantMap{{"pattern",kind},{"x",32.},{"y",32.}};};
                    auto paperMode=[&]{return window->property("paperSnapMode").toString();};
                    auto setIdentity=[&]{
                        if(!canvas_view("{\"offset\":{\"x\":0,\"y\":0},\"scale\":1}"))return false;
                        canvas->setTool(penTool);
                        settle();
                        if(visible("paperSnapToggle"))return false; // no freehand snap control
                        canvas->setTool(lineTool); settle();
                        return visible("paperSnapToggle");
                    };
                    auto choose=[&](const QString &mode){
                        if(paperMode()==mode)return true;
                        const auto item=QString("paperSnapChoice-%1").arg(mode).toUtf8();
                        if(!invoke("paperSnapToggle","clicked")||!visible("paperSnapMenu")||
                           !visible(item.constData())||!invoke(item.constData(),"triggered")||
                           !invoke("paperSnapMenu","close"))return false;
                        return paperMode()==mode;
                    };
                    QPointingDevice pen("Paper test pen",4567,QInputDevice::DeviceType::Stylus,
                        QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,1,1);
                    auto line=[&](QPointF from,QPointF to,QPointF expectedStart,QPointF expectedEnd,bool stylus,bool checkMarker){
                        static ulong ms=1500;
                        auto send=[&](QPointF point,QEvent::Type mouse,QEvent::Type tablet,Qt::MouseButton button,Qt::MouseButtons buttons){
                            const auto pos=canvas->mapToScene(point);
                            const auto global=QPointF(window->mapToGlobal(pos.toPoint()));
                            ms+=40;
                            if(stylus){
                                QTabletEvent event(tablet,&pen,pos,global,buttons?0.65:0.,0,0,0,0,0,Qt::NoModifier,button,buttons);
                                event.setTimestamp(ms);
                                QCoreApplication::sendEvent(window,&event);
                            }else{
                                QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
                                    window,ms,pos,global,buttons,button,mouse,Qt::NoModifier);
                            }
                            QCoreApplication::processEvents();
                        };
                        if(!stylus)send(from,QEvent::MouseMove,QEvent::TabletMove,Qt::NoButton,Qt::NoButton);
                        send(from,QEvent::MouseButtonPress,QEvent::TabletPress,Qt::LeftButton,Qt::LeftButton);
                        send(to,QEvent::MouseMove,QEvent::TabletMove,Qt::NoButton,Qt::LeftButton);
                        settle();
                        bool marker=true;
                        if(checkMarker){
                            const auto frame=window->grabWindow();
                            const auto spot=canvas->mapToScene(expectedEnd);
                            const double ratio=frame.devicePixelRatio();
                            const QPoint pixel(qRound(spot.x()*ratio),qRound(spot.y()*ratio));
                            const auto area=QRect(pixel-QPoint(10,10),QSize(21,21)).intersected(frame.rect());
                            marker=false;
                            for(int y=area.top();y<=area.bottom()&&!marker;++y)
                                for(int x=area.left();x<=area.right()&&!marker;++x){
                                    const auto c=frame.pixelColor(x,y);
                                    // Match the construction accent, not a coincident ink
                                    // line or the previous green snap theme.
                                    const auto close=[&](const QColor &tone){
                                        return std::abs(c.red()-tone.red())<=10&&std::abs(c.green()-tone.green())<=10&&
                                            std::abs(c.blue()-tone.blue())<=10;
                                    };
                                    marker=close(QColor(28,73,165))||close(QColor(163,203,255))||
                                        close(QColor(9,24,65))||close(QColor(232,242,255));
                                }
                            if(!artifacts.isEmpty()&&!capture("qt-canvas-paper-snap-target"))return false;
                            if(!marker)std::fprintf(stderr,"Paper snap target marker absent at %d,%d\n",pixel.x(),pixel.y());
                        }
                        send(to,QEvent::MouseButtonRelease,QEvent::TabletRelease,Qt::LeftButton,Qt::NoButton);
                        settle();
                        const auto scene=canvas_detail::object(canvas_scene(lineTool));
                        auto pointMatches=[](const QJsonArray &cmd,const QString &verb,const QPointF &expected){
                            return cmd.size()==3&&cmd.at(0).toString()==verb&&
                                QLineF({cmd.at(1).toDouble(),cmd.at(2).toDouble()},expected).length()<.05;
                        };
                        for(const auto &group:scene.value("groups").toArray()){
                            if(group.toObject().value("object").isNull())continue;
                            for(const auto &path:group.toObject().value("paths").toArray()){
                                const auto commands=path.toObject().value("commands").toArray();
                                if(commands.size()==2&&pointMatches(commands.at(0).toArray(),"M",expectedStart)&&
                                    pointMatches(commands.at(1).toArray(),"L",expectedEnd))return marker;
                            }
                        }
                        std::fprintf(stderr,"Paper snap %s failed: %s to %s (marker %d, enabled %d): %s\n",qPrintable(paperMode()),
                            qPrintable(QString::number(expectedStart.x())),qPrintable(QString::number(expectedEnd.x())),int(marker),
                            int(canvas->isEnabled()),QJsonDocument(scene).toJson(QJsonDocument::Compact).constData());
                        return false;
                    };
                    if(!canvas->setNotebookPageSize({{"size","iso"},{"number",4}})||
                       !canvas->setPaperStyle(patternStyle(4))||!setIdentity()||paperMode()!="off"){
                        std::fprintf(stderr,"Finite dotted page setup failed (mode %s): %s\n",
                            qPrintable(paperMode()),qPrintable(canvas->error()));return 8;
                    }
                    if(!choose("points")){
                        std::fprintf(stderr,"Dotted opt-in control didn't select Points (mode %s): %s\n",
                            qPrintable(paperMode()),qPrintable(canvas->error()));return 8;
                    }
                    if(!line({98,98},{194,162},{96,96},{192,160},true,true)){
                        std::fprintf(stderr,"Finite dotted stylus snap or indicator failed\n");return 8;
                    }
                    if(!canvas->addNotebookPage({{"size","infinite"},{"pattern",1},{"x",32.},{"y",32.}})||
                       !setIdentity()||paperMode()!="off"||!canvas->selectNotebookPage("1")||
                       !setIdentity()||paperMode()!="points"||!canvas->selectNotebookPage("2")||
                       !setIdentity()||!choose("lines")||!line({250,354},{410,354},{250,352},{410,352},false,false)){
                        std::fprintf(stderr,"Paper mode filtering/restoration or ruled capture failed\n");return 8;
                    }
                    if(!canvas->setPaperStyle(patternStyle(2))||!choose("both")||
                       !line({258,226},{418,258},{256,224},{416,256},false,false)){
                        std::fprintf(stderr,"Rectangular grid Both capture failed\n");return 8;
                    }
                    // Two distant hex edge midpoints verify nearby projection
                    // without an existing artwork target nearby.
                    if(!canvas->setPaperStyle(patternStyle(3))||!choose("lines")||
                       !line({288,307},{384,307},{288,176.*std::sqrt(3.)},{384,176.*std::sqrt(3.)},false,false)){
                        std::fprintf(stderr,"Hex edge capture failed\n");return 8;
                    }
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
                auto shellStep=[&](bool pass,const char *label){
                    std::fprintf(stderr,"Shell %s: %s\n",label,pass?"PASS":"FAIL");
                    if(!pass&&!artifacts.isEmpty())capture("qt-shell-first-failure");
                    return pass;
                };
                if(!shellStep(capture("qt-material-shell")&&visible("mainToolRail")&&
                   !visible("toolFamilyRail")&&!visible("compactSettingsPanel")&&!visible("toolSettingsPanel"),
                   "collapsed start shows only the root tool rail"))return 8;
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
                auto centerOf=[&](const char *name){
                    auto *item=qobject_cast<QQuickItem*>(findUi(name));
                    return item&&item->isVisible()?item->mapToScene(QPointF(item->width()/2,item->height()/2)):QPointF(-1,-1);
                };
                auto pointerClick=[&](const char *name){
                    settle();
                    const auto p=centerOf(name);
                    if(p.x()<0)return false;
                    event(QEvent::MouseMove,p,Qt::NoButton,Qt::NoButton);
                    event(QEvent::MouseButtonPress,p,Qt::LeftButton,Qt::LeftButton);
                    event(QEvent::MouseButtonRelease,p,Qt::LeftButton,Qt::NoButton);
                    settle();
                    return true;
                };
                auto pointerHold=[&](const char *name){
                    const auto p=centerOf(name);
                    if(p.x()<0)return false;
                    event(QEvent::MouseMove,p,Qt::NoButton,Qt::NoButton);
                    event(QEvent::MouseButtonPress,p,Qt::LeftButton,Qt::LeftButton);
                    QEventLoop wait;QTimer::singleShot(1050,&wait,&QEventLoop::quit);wait.exec();
                    event(QEvent::MouseButtonRelease,p,Qt::LeftButton,Qt::NoButton);
                    event(QEvent::MouseMove,QPointF(window->width()/2,window->height()/2),Qt::NoButton,Qt::NoButton);
                    settle();
                    return true;
                };
                auto closeDock=[&]{
                    return !visible("toolFamilyRail")&&!visible("compactSettingsPanel")&&!visible("toolSettingsPanel")
                        ?true:pointerSwipe("sidebarWidthGrip",{QPointF(-32,0),QPointF(-150,0),QPointF(-450,0)});
                };
                if(!pointerSwipe("dockTool-phenix.ink.pen",{QPointF(18,0),QPointF(42,0),QPointF(72,0)})||
                   visible("toolFamilyRail")||visible("compactSettingsPanel")||
                   !pointerClick("dockTool-phenix.ink.pen")||!visible("toolFamilyRail")||
                   visible("compactSettingsPanel")||canvas->tool()!="phenix.ink.pen"||
                   !capture("qt-dock-tap-family")){
                    std::fprintf(stderr,"Tap navigation or swipe separation failed\n");return 8;
                }
                // Each brush publishes a distinct vector body and in-place color
                // sample. Live color writes must only affect that brush.
                const QList<QString> brushIds{"phenix.ink.pen","phenix.ink.fineline","phenix.ink.highlighter","phenix.ink.pencil"};
                const auto backdrop=window->property("uiSurface").value<QColor>();
                const QList<QVariantList> brushColors{{171,23,96},{24,113,179},
                    {backdrop.red(),backdrop.green(),backdrop.blue()},{41,47,51}};
                QList<QVariant> previousColors;
                for(qsizetype i=0;i<brushIds.size();++i){
                    previousColors.push_back(canvas->menu(brushIds[i]).value("panel").toMap().value("values").toMap().value("color"));
                    if(!canvas->setParameter(brushIds[i],"color",brushColors[i]))return 8;
                }
                settle();
                QSet<QString> bodies,samples;
                bool sawLowContrastBrush=false;
                auto checkBrushGlyph=[&](const QString &name,const QVariantList &rgb){
                    auto *glyph=qobject_cast<QQuickItem*>(findUi(qPrintable(name)));
                    const QColor color(rgb[0].toInt(),rgb[1].toInt(),rgb[2].toInt());
                    const int dockSize=name.startsWith("glyph-familyTool-")?30:name.startsWith("glyph-dockTool-")?24:0;
                    if(!glyph||!glyph->isVisible()||!glyph->property("colorSampleVisible").toBool()||
                       (dockSize&&glyph->width()!=dockSize)||glyph->property("sampleColorHex").toString()!=color.name()||
                       glyph->property("sampleInk").value<QColor>()!=color){
                        std::fprintf(stderr,"Brush glyph %s did not retain its selected color\n",qPrintable(name));
                        return false;
                    }
                    const auto backdrop=glyph->property("sampleBackdrop").value<QColor>();
                    const auto sampleLum=luminance(color), backLum=luminance(backdrop);
                    const bool needsOutline=(std::max(sampleLum,backLum)+.05)/(std::min(sampleLum,backLum)+.05)<2.2;
                    if(!backdrop.isValid()||glyph->property("sampleOutline").toBool()!=needsOutline){
                        std::fprintf(stderr,"Brush glyph %s keyline does not match the actual chrome contrast\n",qPrintable(name));
                        return false;
                    }
                    sawLowContrastBrush|=needsOutline;
                    bodies.insert(glyph->property("svg").toString());samples.insert(glyph->property("colorSample").toString());
                    for(auto *child:glyph->parentItem()->childItems()){
                        if(child->objectName()=="toolColorIndicator"&&child->isVisible()){
                            std::fprintf(stderr,"Brush glyph %s unexpectedly kept an independent color badge\n",qPrintable(name));
                            return false;
                        }
                    }
                    return true;
                };
                for(qsizetype i=0;i<brushIds.size();++i){
                    if(!checkBrushGlyph("glyph-familyTool-"+brushIds[i],brushColors[i]))return 8;
                }
                if(bodies.size()!=4||samples.size()!=4||!sawLowContrastBrush||
                   !checkBrushGlyph("glyph-dockTool-phenix.ink.pen",brushColors[0])||!capture("qt-colored-brush-glyphs")){
                    std::fprintf(stderr,"Distinct brush glyphs or contrasting color accents missing\n");return 8;
                }
                for(qsizetype i=0;i<brushIds.size();++i)
                    if(!canvas->setParameter(brushIds[i],"color",previousColors[i]))return 8;
                settle();
                auto *graphiteLabel=qobject_cast<QQuickItem*>(findUi("variantLabel-familyTool-phenix.ink.pencil"));
                auto *family=qobject_cast<QQuickItem*>(findUi("toolFamilyRail"));
                auto *graphiteTile=qobject_cast<QQuickItem*>(findUi("familyTool-phenix.ink.pencil"));
                if(centerOf("familyTool-phenix.ink.pencil").x()<0||!graphiteLabel||!graphiteLabel->isVisible()||
                   graphiteLabel->property("truncated").toBool()||!family||family->width()!=68.||
                   !graphiteTile||graphiteTile->width()!=64.||graphiteTile->height()!=76.||
                   graphiteLabel->mapToItem(graphiteTile,QPointF()).y()<46.||
                   graphiteLabel->mapToItem(graphiteTile,QPointF(0,graphiteLabel->height())).y()>graphiteTile->height()){
                    std::fprintf(stderr,"Stacked variant tile label geometry invalid\n");return 8;
                }
                if(!pointerClick("familyTool-phenix.ink.pencil")||canvas->tool()!="phenix.ink.pencil"||
                   !visible("toolFamilyRail")||!visible("compactSettingsPanel")||!capture("qt-dock-graphite-quick")||
                   !pointerClick("familyTool-phenix.ink.highlighter")||canvas->tool()!="phenix.ink.highlighter"||
                   !visible("toolFamilyRail")||!visible("compactSettingsPanel")||!capture("qt-dock-highlighter-quick"))return 8;
                // The construction family remains discoverable without selecting a guide.
                if(visible("interactionProfileButton")||!visible("dockTool-phenix.geometry.construct.line")||
                   !pointerClick("dockTool-phenix.geometry.construct.line")||canvas->tool()!="phenix.ink.highlighter"||
                   !visible("familyTool-phenix.geometry.construct.point")||visible("compactSettingsPanel")||
                   !pointerClick("familyTool-phenix.geometry.construct.point")||
                   canvas->tool()!="phenix.geometry.construct.point"||!capture("qt-dock-construction-family")||
                   !pointerClick("dockTool-phenix.ink.pen")||canvas->tool()!="phenix.ink.highlighter"||
                   !pointerClick("familyTool-phenix.ink.pen")||
                   canvas->tool()!="phenix.ink.pen"||!visible("compactSettingsPanel"))return 8;
                if(!pointerHold("familyTool-phenix.ink.pen")||visible("compactSettingsPanel")||
                   !visible("toolFamilyRail")||!pointerHold("familyTool-phenix.ink.pen")||
                   !visible("compactSettingsPanel")||!capture("qt-dock-pointer-hold"))return 8;
                // A width gesture must never commit a canvas stroke.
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
                    if(!pointerSwipe("sidebarWidthGrip",{QPointF(direction*110,0),QPointF(direction*210,0),QPointF(direction*360,0)})||
                       !visible("toolSettingsPanel")||!unchangedDisclosure()||!capture(right?"qt-settings-width-expanded-right":"qt-settings-width-expanded-left")||
                       !dragSidebarTo(window,"quick")||visible("toolSettingsPanel")||
                       !visible("compactSettingsPanel")||!unchangedDisclosure()||
                       !capture(right?"qt-settings-width-compact-right":"qt-settings-width-compact-left")){
                        std::fprintf(stderr,"Settings width gesture failed (%s dock)\n",right?"right":"left");return 8;
                    }
                    if(right){if(!QMetaObject::invokeMethod(window,"changeDockSide",Qt::DirectConnection))return 8;settle();}
                }
                if(!closeDock()||visible("toolFamilyRail")||visible("compactSettingsPanel")||
                   canvas->tool()!="phenix.ink.pen"||!capture("qt-dock-branch-closed")||
                   !pointerClick("dockTool-phenix.ink.pen")||!pointerClick("familyTool-phenix.ink.pen")||
                   !visible("toolFamilyRail")||!visible("compactSettingsPanel"))return 8;
                auto checkTouchTarget=[&](const char *name){
                    auto *item=findUi(name);
                    const bool ok=item&&item->property("width").toDouble()>=48&&item->property("height").toDouble()>=48;
                    if(!ok)std::fprintf(stderr,"Material touch target below 48dp: %s\n",name);
                    return ok;
                };
                if(!checkTouchTarget("allToolsButton")||!checkTouchTarget("dockTool-phenix.ink.pen")||
                   !checkTouchTarget("familyTool-phenix.ink.pen")||!checkTouchTarget("fingerDrawButton")||findUi("fullSettingsToggle")||findUi("collapseFullSettings")||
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
                   !pointerClick("tool-category-Geometry")||visible("tool-category-Shapes")||
                   visible("tool-category-Construction guides")||!visible("libraryGeometryModes")||
                   !pointerClick("libraryGeometryMode-draw")||!visible("library-tool-phenix.geometry.line-tool")||
                   visible("library-tool-phenix.geometry.construct.point")||canvas->tool()!="phenix.ink.pen"||
                   !capture("qt-tool-library-geometry-draw")||
                   !pointerClick("libraryGeometryMode-construct")||!visible("library-tool-phenix.geometry.construct.point")||
                   visible("library-tool-phenix.geometry.line-tool")||canvas->tool()!="phenix.ink.pen"||
                   !capture("qt-tool-library-geometry-construct")||!invoke("toolLibraryPopup","close"))return 8;
                canvas->setTool("phenix.ink.pen");
                if(!visible("compactSettingsPanel")||!dragSidebarTo(window,"full")||
                   !capture("qt-brush-options")||!visible("toolSettingsPanel")||
                   visible("inspectorVariants")||visible("compactSettingsPanel")||visible("quickPaletteSection")||findUi("toolOptionsPopup"))return 8;
                if(!invoke("full-palette-color","clicked")||!capture("qt-layered-palette")||visible("toolSettingsPanel")||!visible("quickSettingsPopup"))return 8;
                if(!invoke("customColorButton","clicked")||!capture("qt-layered-custom-color")||visible("toolSettingsPanel")||!visible("quickSettingsPopup")||!visible("advancedColorPopup"))return 8;
                if(!invoke("advancedColorPopup","close")||!visible("quickSettingsPopup")||visible("toolSettingsPanel"))return 8;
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
                if(!capture("qt-brush-settings")||!dragSidebarTo(window,"quick")||visible("toolSettingsPanel"))return 8;
                if(!invoke("quick-width","clicked")||!capture("qt-quick-size")||!pointerClick("popup-tick-width-6")||
                   !checkValue("width",12.)||!invoke("quickSettingsPopup","close"))return 8;
                if(!invoke("quick-opacity","clicked")||!capture("qt-quick-opacity"))return 8;
                if(auto *slider=findUi("quickParameterSlider");!slider||
                   !slider->setProperty("value",(.8-.01)/.99)||
                   !invoke("quickParameterSlider","moved")||!checkValue("opacity",.75))return 8;
                if(!pointerClick("popup-tick-opacity-2")||!checkValue("opacity",0.5)||
                   !invoke("quickSettingsPopup","close"))return 8;
                if(!canvas->shellParameterStroke()||!capture("qt-adjusted-stroke"))return 8;
                if(!invoke("quick-color","clicked")||!capture("qt-quick-color")||!invoke("customColorButton","clicked"))return 8;
                auto *hex=qobject_cast<QObject*>(findUi("customColorEditor"))->findChild<QObject*>("colorHex");
                if(!hex||!hex->setProperty("text","#36965c")||!QMetaObject::invokeMethod(hex,"accepted")||!invoke("advancedColorPopup","accept")||!checkValue("color",QVariantList{54,150,92}))return 8;
                if(!invoke("quickSettingsPopup","close")||!capture("qt-applied-custom-color"))return 8;
                // Exercise the real popup and pointer dispatch, including
                // crossing the sector boundary after a slider is latched.
                const auto beforeRadialWidth=value("width"),beforeRadialOpacity=value("opacity");
                // Exercise the wheel in its intended drawing context, with
                // the dock closed; restore the separate dock fixture below.
                if(!visible("compactSettingsPanel")||!closeDock()||
                   visible("compactSettingsPanel")||visible("toolFamilyRail")||visible("toolSettingsPanel"))return 8;
                settle();
                const auto bareRadialCanvas=window->grabWindow();
                if(!canvas->requestToolPopup({window->width()/2.,window->height()/2.})||
                   !capture("qt-radial-quick-settings")||!visible("radialQuickSettings"))return 8;
                auto *radialInput=qobject_cast<QQuickItem*>(findUi("radialSectorInput"));
                auto *radialPopup=findUi("radialQuickSettings");
                if(!radialInput||!radialPopup)return 8;
                const auto radialInner=radialPopup->property("innerRadius").toDouble();
                const auto radialOuter=radialPopup->property("outerRadius").toDouble();
                const auto radialThickness=radialPopup->property("ringThickness").toDouble();
                const auto designCenter=radialPopup->property("center").toDouble();
                const auto radialScale=radialPopup->property("wheelScale").toDouble();
                auto radialPoint=[&](double angle,double radius){
                    const double a=(angle-90.)*3.14159265358979323846/180.;
                    return radialInput->mapToScene({(designCenter+radius*std::cos(a))*radialScale,
                                                   (designCenter+radius*std::sin(a))*radialScale});
                };
                QQmlExpression evenHome(qmlContext(radialPopup),radialPopup,QStringLiteral(
                    "(() => {"
                    "const close=(a,b)=>Math.abs(a-b)<.001;"
                    "return sectors.length===5 && paletteOpen && close(quickStep,72) &&"
                    " sectors.every((s,i)=>close(s.start,i*quickStep)&&close(s.end,(i+1)*quickStep));"
                    "})()"));
                if(!evenHome.evaluate().toBool()||evenHome.hasError()){
                    std::fprintf(stderr,"Radial home sectors do not divide the full ring evenly\n");return 8;
                }
                const auto quickStep=radialPopup->property("quickStep").toDouble();
                const auto first=radialPoint(quickStep/2.,(radialInner+radialOuter)/2.),
                    second=radialPoint(quickStep*1.5,radialInner+(radialOuter-radialInner)*(102./114.));
                event(QEvent::MouseButtonPress,first,Qt::LeftButton,Qt::LeftButton);
                event(QEvent::MouseMove,second,Qt::NoButton,Qt::LeftButton);
                event(QEvent::MouseButtonRelease,second,Qt::LeftButton,Qt::NoButton);
                settle();
                if(value("width").toDouble()!=40.||
                   value("opacity")!=beforeRadialOpacity||!visible("radialQuickSettings")){
                    std::fprintf(stderr,"Radial value or latched-sector isolation failed\n");return 8;
                }
                if(!capture("qt-radial-adjusted"))return 8;
                // Each grip uses the same scale, but retains its independent
                // pointer identity even when both share one pressure value.
                auto evalRadial=[&](const QString &code){
                    QQmlExpression expression(qmlContext(radialPopup),radialPopup,code);
                    return expression.evaluate();
                };
                const auto rangeIndex=evalRadial(QStringLiteral(
                    "sectors.findIndex(s=>s.parameter.key==='pressure_range')")).toInt();
                if(rangeIndex<0||radialPopup->property("page").toInt()!=0)return 8;
                const auto rangeLabelWidth=evalRadial(QStringLiteral(
                    "sectorTextBox(sectors[%1].start,sectors[%1].end,10,rangeEnd+8,outerRadius).halfWidth"
                ).arg(rangeIndex)).toDouble();
                if(rangeLabelWidth<20.){
                    std::fprintf(stderr,"Radial pressure labels do not fit\n");return 8;
                }
                const auto rangeAngle=quickStep*(rangeIndex+.5);
                const auto rangeStart=radialPopup->property("rangeStart").toDouble();
                const auto rangeEnd=radialPopup->property("rangeEnd").toDouble();
                auto rangePoint=[&](int thumb){
                    const auto point=evalRadial(QStringLiteral("rangeHandle(sectors[%1],%2)").arg(rangeIndex).arg(thumb)).toPointF();
                    return radialInput->mapToScene((point+QPointF(designCenter,designCenter))*radialScale);
                };
                auto moveRange=[&](int thumb,double from,double to){
                    const auto start=rangePoint(thumb);
                    const auto at=radialPoint(rangeAngle,rangeStart);
                    const auto end=start+(radialPoint(rangeAngle,rangeEnd)-at)*(to-from);
                    event(QEvent::MouseButtonPress,start,Qt::LeftButton,Qt::LeftButton);
                    if(radialPopup->property("activeThumb").toInt()!=thumb)return false;
                    event(QEvent::MouseMove,end,Qt::NoButton,Qt::LeftButton);
                    event(QEvent::MouseMove,end,Qt::NoButton,Qt::LeftButton);
                    event(QEvent::MouseButtonRelease,end,Qt::LeftButton,Qt::NoButton);
                    settle();
                    return true;
                };
                auto hasRange=[&](double lo,double hi){
                    const auto pair=value("pressure_range").toList();
                    return pair.size()==2&&std::abs(pair[0].toDouble()-lo)<.015&&std::abs(pair[1].toDouble()-hi)<.015;
                };
                auto *rangePreview=findUi("radialLiveStroke");
                const auto initialRangePreview=rangePreview?rangePreview->property("rendered").value<QImage>():QImage();
                QObject rangeObservation;
                int rangeWrites=0;
                QObject::connect(canvas,&CanvasItem::toolSettingsChanged,&rangeObservation,[&]{++rangeWrites;});
                if(!hasRange(0.,1.)||!moveRange(0,0.,.25)||!hasRange(.25,1.)||
                   !moveRange(1,1.,.75)||!hasRange(.25,.75)||rangeWrites!=2||
                   !moveRange(0,.25,.95)||!hasRange(.75,.75)||rangeWrites!=3||
                   QLineF(rangePoint(0),rangePoint(1)).length()<8.||
                   !moveRange(1,.75,.9)||!hasRange(.75,.9)||rangeWrites!=4||
                   !moveRange(1,.9,.4)||!hasRange(.75,.75)||rangeWrites!=5||
                   !moveRange(0,.75,.2)||!hasRange(.2,.75)||rangeWrites!=6||
                   !visible("radialQuickSettings")||radialPopup->property("page").toInt()!=0||
                   value("opacity")!=beforeRadialOpacity||
                   !rangePreview||initialRangePreview.isNull()||
                   rangePreview->property("rendered").value<QImage>()==initialRangePreview||
                   !capture("qt-radial-pressure-range")){
                    std::fprintf(stderr,"Ordered radial pressure range gesture, preview or deduplication failed (writes %d)\n",rangeWrites);
                    return 8;
                }
                std::fprintf(stderr,"Ordered radial pressure range and equal-handle separation: PASS\n");
                if(!moveRange(0,.2,-.01)||!moveRange(1,.75,1.01)||!hasRange(0.,1.))return 8;
                const auto markerSectors=canvas->menu("phenix.ink.highlighter").value("radial").toMap().value("sectors").toList();
                if(std::any_of(markerSectors.begin(),markerSectors.end(),[](const QVariant &entry){
                    return entry.toMap().value("parameter").toMap().value("key")=="pressure_range";
                }))return 8;
                QQmlExpression snapPolicy(qmlContext(window),window,QStringLiteral(
                    "(() => {"
                    "const fixed={kind:{min:0,max:10,choices:[3,7,5]}};"
                    "const integer={integer:true,kind:{min:1,max:10,choices:[]}};"
                    "const continuous={kind:{min:0,max:1,choices:[]}};"
                    "return sliderValue(fixed,.37)===3 && sliderValue(fixed,.53)===5 &&"
                    " sliderValue(fixed,.9)===7 && sliderValue(integer,.56)===6 &&"
                    " sliderValue(continuous,.625)===.625;"
                    "})()"));
                if(!snapPolicy.evaluate().toBool()||snapPolicy.hasError()){
                    std::fprintf(stderr,"Shared slider snap policy failed: %s\n",qPrintable(snapPolicy.error().toString()));return 8;
                }
                // Use the popup's real geometry and event target, including
                // release-only commitment and the shared return guard.
                const auto colorBeforeArc=value("color");
                QQmlExpression swatches(qmlContext(radialPopup),radialPopup,QStringLiteral("JSON.stringify(swatches[0][1])"));
                const auto firstSwatch=QJsonDocument::fromJson(swatches.evaluate().toString().toUtf8()).array().toVariantList();
                if(firstSwatch.isEmpty()||swatches.hasError())return 8;
                const auto colorParentAngle=radialPopup->property("paletteAngle").toDouble();
                auto palettePoint=[&](const QString &key){
                    const auto item=QStringLiteral("paletteItems.find(s=>s.key==='%1')").arg(key);
                    return radialPoint(evalRadial(item+QStringLiteral(".mid")).toDouble(),
                                       evalRadial(item+QStringLiteral(".inner+ringThickness/2")).toDouble());
                };
                const auto swatchPoint=palettePoint("swatch-0"),customPoint=palettePoint("custom");
                const auto swatchRadius=radialOuter+radialThickness/2.;
                auto colorPress=[&](QPointF p){event(QEvent::MouseButtonPress,p,Qt::LeftButton,Qt::LeftButton);};
                auto colorMove=[&](QPointF p){event(QEvent::MouseMove,p,Qt::NoButton,Qt::LeftButton);};
                auto colorRelease=[&](QPointF p){event(QEvent::MouseButtonRelease,p,Qt::LeftButton,Qt::NoButton);settle();};
                auto expandedPalette=[&]{return radialPopup->property("paletteOpen").toBool();};
                if(!expandedPalette()||!capture("qt-radial-color-arc"))return 8;
                colorPress(radialPoint(0.,0.));colorMove(swatchPoint);
                if(!expandedPalette()||value("color")!=colorBeforeArc)return 8;
                colorRelease(swatchPoint);
                if(visible("radialQuickSettings")||!checkValue("color",firstSwatch))return 8;
                // Custom replaces the home ring at the same anchor.
                const QPointF wheelOrigin(window->width()/2.,window->height()/2.);
                if(!canvas->requestToolPopup(wheelOrigin))return 8;
                settle();
                if(!expandedPalette())return 8;
                auto chooseCustom=[&]{
                    colorPress(customPoint);colorRelease(customPoint);
                    return visible("radialCustomPicker")&&visible("radialQuickSettings");
                };
                if(!chooseCustom()||!capture("qt-radial-color-custom")||
                   !checkValue("color",firstSwatch))return 8;
                auto *picker=findUi("radialCustomPicker");
                if(!picker||QLineF(radialPoint(0.,0.),wheelOrigin).length()>1.)return 8;
                const auto huePoint=radialPoint(115.,170.);
                const auto shadePoint=radialPoint(59.,75.);
                const auto backPoint=radialPoint(207.,221.);
                const auto hexPoint=radialPoint(180.,221.);
                const auto applyPoint=radialPoint(153.,221.);
                const auto saturationBeforeHue=picker->property("saturation").toDouble();
                colorPress(huePoint);colorMove(shadePoint);colorRelease(shadePoint);
                if(picker->property("saturation").toDouble()!=saturationBeforeHue||
                   !checkValue("color",firstSwatch))return 8;
                colorPress(shadePoint);colorRelease(shadePoint);
                if(picker->property("saturation").toDouble()==saturationBeforeHue||
                   !checkValue("color",firstSwatch)||!capture("qt-radial-color-draft"))return 8;
                colorPress(backPoint);colorRelease(backPoint);
                if(visible("radialCustomPicker")||!expandedPalette()||
                   !checkValue("color",firstSwatch)||!chooseCustom())return 8;
                colorPress(hexPoint);colorRelease(hexPoint);
                auto *radialHex=findUi("radialPickerHex");
                if(!visible("radialPickerHex")||!radialHex||
                   !radialHex->setProperty("text","#248E74")||
                   !invoke("radialPickerHex","accepted")||!checkValue("color",firstSwatch))return 8;
                colorPress(applyPoint);colorRelease(applyPoint);
                if(visible("radialQuickSettings")||!checkValue("color",QVariantList{36,142,116}))return 8;
                if(!canvas->setParameter("phenix.ink.pen","color",colorBeforeArc)||
                   !canvas->requestToolPopup(wheelOrigin))return 8;
                settle();

                const auto choiceBefore=value("snap_property");
                const auto choiceAngle=evalRadial(QStringLiteral(
                    "sectors.find(s=>s.parameter.key==='snap_property').mid")).toDouble();
                const auto choiceParent=radialPoint(choiceAngle,(radialInner+radialOuter)/2.);
                colorPress(choiceParent);colorRelease(choiceParent);
                const auto expectedModeIndex=evalRadial(QStringLiteral(
                    "services.choiceIndex(expandedChoice.parameter,panel.values.snap_property)===0?1:0")).toInt();
                const auto expectedMode=evalRadial(QStringLiteral("outerChoiceItems[%1].value").arg(expectedModeIndex));
                const auto modeTarget=radialPoint(evalRadial(QStringLiteral("outerChoiceItems[%1].mid").arg(expectedModeIndex)).toDouble(),swatchRadius);
                if(expandedPalette()||!expectedMode.isValid()||!capture("qt-radial-toggle-states"))return 8;
                colorPress(modeTarget);colorMove(radialPoint(0.,0.));colorRelease(radialPoint(0.,0.));
                if(!expandedPalette()||!checkValue("snap_property",choiceBefore))return 8;
                colorPress(choiceParent);colorMove(modeTarget);colorRelease(modeTarget);
                if(!checkValue("snap_property",expectedMode)||!expandedPalette()||
                   !invoke("radialQuickSettings","close")||
                   !canvas->setParameter("phenix.ink.pen","snap_property",choiceBefore)||
                   !canvas->requestToolPopup(wheelOrigin))return 8;
                settle();
                QQmlExpression wheelGroups(qmlContext(radialPopup),radialPopup,QStringLiteral("JSON.stringify(groups)"));
                const auto groups=QJsonDocument::fromJson(wheelGroups.evaluate().toString().toUtf8()).array().toVariantList();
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
                const auto productTools=canvas->tools();
                const auto splitId=QStringLiteral("phenix.ink.split");
                const auto isSplit=[&](const QVariant &entry){return entry.toMap().value("id").toString()==splitId;};
                if(std::any_of(productTools.begin(),productTools.end(),isSplit)||
                   std::any_of(groups.begin(),groups.end(),[&](const QVariant &group){
                       const auto children=group.toMap().value("members").toList();
                       return isSplit(group)||std::any_of(children.begin(),children.end(),isSplit);
                   })){
                    std::fprintf(stderr,"Split nib leaked into the product tools or radial menu\n");return 8;
                }
                std::fprintf(stderr,"Split nib absent from product tools and radial menu: PASS\n");
                const auto centerTap=radialPoint(0.,0.);
                // The production catalog currently has two levels; the
                // child arc is centered on its root folder, not the screen.
                const double groupAngle=(groupIndex+.5)*360./groups.size();
                const double navThickness=radialPopup->property("navigationThickness").toDouble();
                const double boundary=radialInner+navThickness, childRadius=boundary+navThickness/2.;
                const double target=radialPopup->property("navigationTarget").toDouble();
                const double childStep=std::min(360./members.size(),std::max(24.,2.*std::asin(std::min(1.,target/(2.*childRadius)))*180./3.14159265358979323846));
                const double rootRadius=radialInner+navThickness/2.;
                const auto groupTap=radialPoint(groupAngle,rootRadius);
                const auto childCenter=radialPoint(groupAngle,childRadius);
                const auto pencilTap=radialPoint(groupAngle+(pencilIndex-(members.size()-1)/2.)*childStep,childRadius);
                // The production catalog has two levels; exercise a real
                // third-level layout in the same live popup at all headings.
                QQmlExpression deepRadialLabel(qmlContext(radialPopup),radialPopup,QStringLiteral(
                    "[0, 90, 180, 270].every(angle => {"
                    "const deep = layoutRing([{}, {}], 2, { mid: angle });"
                    "return Math.abs((deep[0].start + deep[1].end)/2 - angle) < 0.01 && deep.every(entry => {"
                    "const box = navigationTextBox(entry);"
                    "const glyphBottom = box.glyphCenter + box.glyphSize/2;"
                    "return entry.outer-entry.inner === navigationThickness && box.glyphSize === 20 &&"
                    "box.halfWidth >= 10 && box.firstBaseline - 10 - glyphBottom >= 2.9;"
                    "});"
                    "})"));
                if(!deepRadialLabel.evaluate().toBool()||deepRadialLabel.hasError()){
                    std::fprintf(stderr,"Deep radial sectors lost their glyph and label\n");return 8;
                }
                auto state=[&](int depth){
                    const auto centerNow=radialPoint(0.,0.);
                    return visible("radialQuickSettings")&&radialPopup->property("page").toInt()==depth&&
                        canvas->tool()=="phenix.ink.pen"&&QLineF(centerNow,centerTap).length()<.5;
                };
                auto press=[&](QPointF p){event(QEvent::MouseButtonPress,p,Qt::LeftButton,Qt::LeftButton);};
                auto move=[&](QPointF p){event(QEvent::MouseMove,p,Qt::NoButton,Qt::LeftButton);};
                auto release=[&](QPointF p){event(QEvent::MouseButtonRelease,p,Qt::LeftButton,Qt::NoButton);settle();};
                // Only an explicit tap may switch the view; down is still Quick Settings.
                press(centerTap);
                if(!state(0))return 8;
                release(centerTap);
                if(!state(1)||!capture("qt-radial-tool-groups"))return 8;
                for(const auto &group:groups){
                    const auto name=("radialLabel-"+group.toMap().value("id").toString()).toUtf8();
                    const auto *label=findUi(name.constData());
                    if(!visible(name.constData())||label->property("truncated").toBool()||
                       label->property("text").toString().isEmpty()){
                        std::fprintf(stderr,"Unreadable tool wheel label: %s\n",name.constData());return 8;
                    }
                }
                // Compare two open-wheel captures so the intentional modal
                // scrim isn't mistaken for paint from an unused child sector.
                const auto rootRadialCanvas=window->grabWindow();
                // A folder opens during contact; releasing on it does not
                // select or close. Ancestor sectors remain rendered.
                press(groupTap);
                if(!state(2)||!capture("qt-radial-tool-family"))return 8;
                const auto radialFamily=window->grabWindow();
                const auto sameBackgroundAt=[&](QPointF scene){
                    if(radialFamily.isNull()||radialFamily.size()!=rootRadialCanvas.size()||
                        radialFamily.size()!=bareRadialCanvas.size())return false;
                    const QPoint pixel(qRound(scene.x()*radialFamily.width()/window->width()),
                                       qRound(scene.y()*radialFamily.height()/window->height()));
                    return radialFamily.rect().contains(pixel)&&
                        radialFamily.pixel(pixel)==rootRadialCanvas.pixel(pixel)&&
                        rootRadialCanvas.pixel(pixel)!=bareRadialCanvas.pixel(pixel);
                };
                if(!sameBackgroundAt(radialPoint(groupAngle+180.,childRadius))){
                    std::fprintf(stderr,"Unused radial space painted over the canvas\n");return 8;
                }
                for(const auto &brushId:brushIds){
                    const auto rgb=canvas->menu(brushId).value("panel").toMap().value("values").toMap().value("color").toList();
                    if(rgb.size()!=3||!checkBrushGlyph("radialGlyph-"+brushId,rgb))return 8;
                }
                release(groupTap);
                if(!state(2))return 8;
                // The selected tool keeps the strong accent, distinct from
                // both the live hover target and the muted ancestor tint.
                const auto penMember=std::find_if(members.begin(),members.end(),[](const QVariant &entry){
                    return entry.toMap().value("id").toString()=="phenix.ink.pen";
                });
                if(penMember==members.end())return 8;
                const auto memberAngle=[&](int index){
                    return groupAngle+(index-(members.size()-1)/2.)*childStep;
                };
                const auto penAngle=memberAngle(std::distance(members.begin(),penMember));
                const auto pencilAngle=memberAngle(pencilIndex);
                const auto frameColor=[&](const QImage &frame,double angle,double radius){
                    const auto point=radialPoint(angle,radius);
                    return frame.pixelColor(qRound(point.x()*frame.width()/window->width()),
                                            qRound(point.y()*frame.height()/window->height()));
                };
                const auto surface=window->property("uiSurface").value<QColor>();
                const auto hot=window->property("uiSelected").value<QColor>();
                press(childCenter);
                move(pencilTap);
                if(!state(2)||!capture("qt-radial-single-hover"))return 8;
                const auto hoverFrame=window->grabWindow();
                if(hoverFrame.isNull())return 8;
                // Sample a small interior patch rather than a single pixel:
                // icon edges can overlap the nominal center at a smaller scale.
                const auto matchingPixels=[&](double angle,double inner,const QColor &expected){
                    int matched=0;
                    for(double da:{-6.,-3.,0.,3.,6.})
                        for(double dr:{9.,13.,17.}){
                            const auto pixel=frameColor(hoverFrame,angle+da,inner+dr);
                            // The Qt Canvas and the window grab quantize separately.
                            if(std::max({std::abs(pixel.red()-expected.red()),
                                         std::abs(pixel.green()-expected.green()),
                                         std::abs(pixel.blue()-expected.blue())})<=2)++matched;
                        }
                    return matched;
                };
                const auto tint=[](double base,double hover){return base+(hover-base)*.45;};
                const auto groupTint=QColor::fromRgbF(tint(surface.redF(),hot.redF()),
                    tint(surface.greenF(),hot.greenF()),tint(surface.blueF(),hot.blueF()));
                const auto activeFill=window->property("uiFocus").value<QColor>();
                const auto folderFill=matchingPixels(groupAngle,radialInner,QColor(groupTint.name()));
                const auto currentFill=matchingPixels(penAngle,boundary,activeFill);
                const auto targetFill=matchingPixels(pencilAngle,boundary,hot);
                if(!surface.isValid()||!hot.isValid()||!activeFill.isValid()||
                   surface==hot||surface==activeFill||activeFill==hot||
                   folderFill<8||currentFill<8||targetFill<8){
                    std::fprintf(stderr,"Radial highlight interior color matches: folder=%d/15 current=%d/15 target=%d/15 (accent %s, sample %s)\n",
                                 folderFill,currentFill,targetFill,qPrintable(activeFill.name()),
                                 qPrintable(frameColor(hoverFrame,penAngle,boundary+13).name()));
                    return 8;
                }
                std::fprintf(stderr,"Radial group tint, readable selected accent and distinct hover highlight: PASS\n");
                // Cross shallowly into the entry sector and immediately
                // correct; a deep inward crossing closes only that ring.
                move(childCenter);
                move(radialPoint(groupAngle,boundary-2.));
                if(!shellStep(state(2),"shallow entry keeps child open"))return 8;
                move(childCenter);
                if(!shellStep(state(2),"return to child cancels shallow backtracking"))return 8;
                // A shallow return that settles can pop via the grace
                // timer. It still needs meaningful outward travel to reopen,
                // even when that travel has to continue past the old rim.
                move(radialPoint(groupAngle,boundary-2.));
                {
                    QEventLoop grace;
                    QTimer::singleShot(130,&grace,&QEventLoop::quit);
                    grace.exec();
                }
                if(!shellStep(state(1),"stationary shallow entry closes child after grace"))return 8;
                move(radialPoint(groupAngle,boundary+2.));
                if(!shellStep(state(1),"small outward motion does not reopen child"))return 8;
                move(childCenter);
                if(!shellStep(state(2),"outward motion beyond the rim reopens child"))return 8;
                // Travel tangentially in the outer ring, then cross inward
                // through a different root sector: no sibling switch/pop.
                for(int i=1;i<=12;++i)move(radialPoint(groupAngle+15.*i,childRadius));
                move(radialPoint(groupAngle+180.,rootRadius));
                if(!shellStep(state(2),"crossing through a sibling does not switch parent"))return 8;
                // Sweep sideways at the parent radius. Entering the
                // original parent from either side must close the child.
                for(double angle=165.;angle>0.;angle-=15.)
                    move(radialPoint(groupAngle+angle,rootRadius));
                move(groupTap);
                if(!state(1)){
                    std::fprintf(stderr,"Radial backtracking through a side of the parent failed\n");return 8;
                }
                // A tiny outward turn at the middle of the parent must not
                // reopen the child, even if it is made across several events.
                for(int i=1;i<=4;++i){
                    move(radialPoint(groupAngle+.15*i,rootRadius+i));
                    if(!state(1)){
                        std::fprintf(stderr,"Radial child reopened on outward jitter\n");return 8;
                    }
                }
                move(radialPoint(groupAngle,boundary-2.));
                if(!state(2)){
                    std::fprintf(stderr,"Radial child did not reopen on deliberate outward travel\n");return 8;
                }
                move(childCenter);
                move(groupTap);
                if(!shellStep(state(1),"deep drag to parent closes child ring"))return 8;
                release(groupTap);
                if(!shellStep(state(1),"releasing on parent keeps root visible"))return 8;
                // A new press is deliberate and need not travel first.
                press(groupTap);
                if(!shellStep(state(2),"fresh press opens the parent without dwell"))return 8;
                move(childCenter);
                move(radialPoint(groupAngle+180./groups.size()+8.,childRadius));
                move(radialPoint(groupAngle+180./groups.size()+8.,rootRadius));
                if(!shellStep(state(2),"deep trip through a sibling retains the open child"))return 8;
                move(groupTap);
                if(!shellStep(state(1),"explicit return to original parent closes child"))return 8;
                release(centerTap);
                if(!shellStep(state(1),"hub release after backtracking preserves tool view"))return 8;
                // Empty angular space inside the wheel's bounding rectangle
                // is outside. A tap dismisses without selecting or drawing.
                const auto transparentGap=radialPoint(groupAngle+180.,childRadius);
                press(groupTap);release(groupTap);
                if(!shellStep(state(2),"a separate tap opens the child ring"))return 8;
                press(transparentGap);release(transparentGap);
                if(visible("radialQuickSettings")||canvas->tool()!="phenix.ink.pen"){
                    std::fprintf(stderr,"Outside tap in the transparent child-ring gap failed to dismiss\n");return 8;
                }
                if(!canvas->requestToolPopup(wheelOrigin))return 8;
                settle();
                // Check just beyond the quick ring too, not only outside
                // the whole popup. A tap in either place dismisses it.
                const auto nearQuickOutside=radialPoint(colorParentAngle+165.,radialOuter+4.);
                press(nearQuickOutside);release(nearQuickOutside);
                if(visible("radialQuickSettings"))return 8;
                if(!canvas->requestToolPopup(wheelOrigin))return 8;
                settle();
                press(centerTap);
                if(!shellStep(expandedPalette(),"quick wheel opens with palette"))return 8;
                move(swatchPoint);move(centerTap);
                if(!shellStep(expandedPalette()&&state(0),"return from a palette swatch preserves Quick Settings"))return 8;
                release(centerTap);
                if(!shellStep(state(0),"palette hub release does not toggle the view"))return 8;
                press(centerTap);release(centerTap);
                press(groupTap);
                if(!shellStep(state(2),"tap on the tool group expands it during press"))return 8;
                move(childCenter);
                // Crossing empty space on an active drag is not dismissal.
                for(int i=1;i<=12;++i)move(radialPoint(groupAngle+15.*i,childRadius));
                move(radialPoint(groupAngle+180.,rootRadius));
                if(!shellStep(state(2),"drag through empty space retains the child ring"))return 8;
                move(centerTap);
                if(!state(1)){
                    std::fprintf(stderr,"Hub return through another angle did not reset to tool root\n");return 8;
                }
                move(radialPoint(groupAngle,3.));
                if(!shellStep(state(1),"move within the hub keeps root visible"))return 8;
                move(groupTap); // Explore again without lifting.
                if(!shellStep(state(2),"drag out again opens the group"))return 8;
                move(centerTap);
                release(centerTap);
                if(!shellStep(state(1),"releasing after hub return keeps root visible"))return 8;
                std::fprintf(stderr,"Radial outside taps and mode-preserving hub return: PASS\n");
                // Select a leaf by the original contact across both rings,
                // using the same stable anchor; no activation until release.
                press(centerTap);
                move(groupTap);
                if(!state(2))return 8;
                move(pencilTap);
                if(!state(2))return 8;
                release(pencilTap);
                if(canvas->tool()!="phenix.ink.pencil"||visible("radialQuickSettings")){
                    std::fprintf(stderr,"Continuous radial leaf selection failed\\n");return 8;
                }
                if(!canvas->requestToolPopup({window->width()/2.,window->height()/2.})||
                   !capture("qt-radial-pencil-settings")||!visible("radialQuickSettings")||
                   radialPopup->property("page").toInt()!=0||
                   radialPopup->property("toolId").toString()!="phenix.ink.pencil")return 8;
                // Normal is a root leaf, and its four scope choices use the
                // outer band just like every other four-choice quick control.
                auto liveWheelPoint=[&](double angle,double radius){
                    const double a=qDegreesToRadians(angle-90.);
                    const double center=radialPopup->property("center").toDouble();
                    const double scale=radialPopup->property("wheelScale").toDouble();
                    return radialInput->mapToScene({(center+radius*std::cos(a))*scale,
                                                   (center+radius*std::sin(a))*scale});
                };
                const auto penHub=liveWheelPoint(0.,0.);
                press(penHub);release(penHub);
                const auto normalNode=std::find_if(groups.begin(),groups.end(),[](const QVariant &entry){
                    return entry.toMap().value("id").toString()=="phenix.selection.select";
                });
                if(!shellStep(normalNode!=groups.end(),"Normal is a direct tool entry"))return 8;
                const auto normalPoint=liveWheelPoint((std::distance(groups.begin(),normalNode)+.5)*360./groups.size(),rootRadius);
                press(normalPoint);
                if(!shellStep(radialPopup->property("page").toInt()==1&&canvas->tool()=="phenix.ink.pencil",
                              "holding Normal does not activate or open a nested group"))return 8;
                release(normalPoint);
                if(!shellStep(canvas->tool()=="phenix.selection.select"&&!visible("radialQuickSettings")&&
                              canvas->requestToolPopup(wheelOrigin),"reopen the wheel for active Normal"))return 8;
                settle();
                const auto normalSettings=canvas->menu("phenix.selection.select").value("panel").toMap().value("values").toMap();
                QQmlExpression scopeSector(qmlContext(radialPopup),radialPopup,
                    QStringLiteral("sectors.find(entry => entry.parameter.key === 'scope')?.mid"));
                const auto scopeMid=scopeSector.evaluate();
                if(!shellStep(radialPopup->property("page").toInt()==0&&scopeMid.isValid()&&!scopeSector.hasError(),
                              "Normal opens its own Scope quick setting"))return 8;
                const auto scopePoint=liveWheelPoint(scopeMid.toDouble(),(radialInner+radialOuter)/2.);
                press(scopePoint);release(scopePoint);
                QQmlExpression scopeChoices(qmlContext(radialPopup),radialPopup,
                    QStringLiteral("JSON.stringify(outerChoiceItems)"));
                const auto scopeItems=QJsonDocument::fromJson(scopeChoices.evaluate().toString().toUtf8()).array();
                if(!shellStep(scopeItems.size()==4&&radialPopup->property("expandedChoiceKey").toString()=="scope",
                              "Scope opens four choices on the outer ring"))return 8;
                const auto scopeChoice=std::find_if(scopeItems.begin(),scopeItems.end(),[&](const QJsonValue &item){
                    return item.toObject().value("value").toVariant()!=normalSettings.value("scope");
                });
                if(scopeChoice==scopeItems.end())return 8;
                const auto nextScope=(*scopeChoice).toObject();
                const auto nextScopePoint=liveWheelPoint(nextScope.value("mid").toDouble(),
                    (nextScope.value("inner").toDouble()+nextScope.value("outer").toDouble())/2.);
                press(nextScopePoint);release(nextScopePoint);
                if(!shellStep(canvas->menu("phenix.selection.select").value("panel").toMap().value("values")
                                  .toMap().value("scope")==nextScope.value("value").toVariant()&&
                              invoke("radialQuickSettings","close")&&
                              canvas->setParameter("phenix.selection.select","scope",normalSettings.value("scope")),
                              "choosing Scope applies to Normal and the wheel dismisses"))return 8;
                std::fprintf(stderr,"Normal is a direct radial choice with its own quick settings: PASS\n");
                if(visible("compactSettingsPanel")||visible("toolFamilyRail")||visible("toolSettingsPanel")){
                    std::fprintf(stderr,"Radial tool selection opened the closed dock\n");return 8;
                }
                canvas->setTool("phenix.ink.pen");
                if(!canvas->setParameter("phenix.ink.pen","width",beforeRadialWidth))return 8;
                settle();
                if(visible("compactSettingsPanel")||visible("toolFamilyRail")||visible("toolSettingsPanel")||
                   !pointerHold("dockTool-phenix.ink.pen")||!visible("compactSettingsPanel")||
                   !visible("toolFamilyRail")||visible("toolSettingsPanel")||canvas->tool()!="phenix.ink.pen"){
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
                // A worker can return the right image while the QML item is
                // hidden. Sample inside the preview border on the actual window.
                const auto compactPixels=[&]() -> QImage {
                    auto *track=qobject_cast<QQuickItem*>(findUi("compact-live-stroke"));
                    if(!track||!track->isVisible())return {};
                    const auto area=track->mapRectToScene(track->boundingRect().adjusted(5,5,-5,-5));
                    const auto frame=window->grabWindow();
                    const auto scale=frame.devicePixelRatio();
                    const QRect pixels(qRound(area.x()*scale),qRound(area.y()*scale),
                                       qRound(area.width()*scale),qRound(area.height()*scale));
                    return frame.rect().contains(pixels)?frame.copy(pixels):QImage{};
                };
                const auto initialCompact=compactPixels();
                if(initialCompact.isNull()){
                    std::fprintf(stderr,"Compact stroke preview is offscreen or hidden\n");return 8;
                }
                auto semanticTrack=[&](const char *name,const char *style){
                    auto *track=findUi(name);
                    if(!track)return false;
                    const auto descriptor=track->property("descriptor");
                    const auto field=descriptor.toMap().value("slider_style");
                    return (field.isValid()?field.toString():descriptor.value<QJSValue>().property("slider_style").toString())==style;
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
                const auto adjustedCompact=compactPixels();
                if(adjustedCompact.size()!=initialCompact.size()||adjustedCompact==initialCompact){
                    std::fprintf(stderr,"Visible compact preview did not update with opacity\n");return 8;
                }
                std::fprintf(stderr,"Latest-value slider burst and preview: PASS\n");
                if(!invoke("direct-color-2","clicked")||!checkValue("color",QVariantList{185,45,45}))return 8;
                auto *selectedSwatch=findUi("direct-color-2");
                auto *otherSwatch=findUi("direct-color-1");
                if(!selectedSwatch||!otherSwatch||!selectedSwatch->property("selected").toBool()||
                   otherSwatch->property("selected").toBool())return 8;
                if(!canvas->shellDeferredParameter()||!capture("qt-tablet-direct-adjustments")||
                   !capture("qt-tablet-semantic-rail-adjusted"))return 8;
                if(!visible("compactSettingsPanel")||findUi("compactSettingsToggle"))return 8;
                if(!dragSidebarTo(window,"full")||!visible("toolSettingsPanel")||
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
                const QImage sampleBefore=findUi("full-live-stroke")->property("rendered").value<QImage>();
                const auto beforeValues=canvas->menu("phenix.ink.pen").value("panel").toMap().value("values").toMap();
                auto changedValues=beforeValues;changedValues.insert("opacity",.2);
                const auto previewWidth=qRound(widthTrack->property("width").toDouble());
                const auto previewHeight=qRound(widthTrack->property("height").toDouble());
                auto previewSource=[&](const QVariantMap &v){return canvas->parameterPreview("phenix.ink.pen","width",v,previewWidth,previewHeight).value("frame").value<QImage>();};
                const auto widthActual=previewSource(beforeValues);
                const auto widthOther=previewSource(changedValues);
                changedValues=beforeValues;changedValues.insert("width",18.);
                if(widthActual.isNull()||sampleBefore.isNull()||widthOther.isNull()||widthOther==widthActual||
                   previewSource(changedValues)!=widthActual||
                   !checkValue("opacity",.75)){
                    std::fprintf(stderr,"Context-dependent preview cache or non-mutating settings invariant failed\n");return 8;
                }
                const auto liveSource=[&](const QVariantMap &v){return canvas->parameterPreview("phenix.ink.pen","",v,previewWidth,64).value("frame").value<QImage>();};
                if(liveSource(beforeValues).isNull()||liveSource(changedValues)==liveSource(beforeValues))return 8;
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
                    if(liveTrack->property("signature")!=signature||liveTrack->property("rendered").value<QImage>()!=sampleBefore||
                       liveTrack->property("previewScale")!=sampleScale||!liveTrack->property("renderedPreview").toBool())return 8;
                }
                if(std::abs(canvas->viewScale()-initialScale)>1e-8||!previewReady("full-live-stroke")||
                   liveTrack->property("rendered").value<QImage>()!=sampleBefore){
                    std::fprintf(stderr,"Settings preview changed during navigation\n");return 8;
                }
                std::fprintf(stderr,"Viewport-independent settings preview: PASS\n");
                // Verify continuity using the in-memory renderer output.
                const auto sampleImage=liveSource(beforeValues);
                if(sampleImage.isNull())return 8;
                for(int x=sampleImage.width()/4;x<sampleImage.width()*3/4;++x){
                    bool covered=false;
                    for(int y=0;y<sampleImage.height();++y){
                        if(qAlpha(sampleImage.pixel(x,y))>16){covered=true;break;}
                    }
                    if(!covered){std::fprintf(stderr,"Normal pen reference has an empty column at %d\n",x);return 8;}
                }
                auto *opacitySlider=findUi("full-slider-opacity");
                if(!opacitySlider||!opacitySlider->setProperty("value",(.55-.01)/.99)||!invoke("full-slider-opacity","moved")||!checkValue("opacity",.5)||!previewReady("full-live-stroke"))return 8;
                if(findUi("full-live-stroke")->property("rendered").value<QImage>()==sampleBefore)return 8;
                if(!opacitySlider->setProperty("value",(.8-.01)/.99)||!invoke("full-slider-opacity","moved")||!checkValue("opacity",.75))return 8;
                if(!invoke("parameter-help-opacity","clicked")||!previewReady("help-preview-opacity")||
                   !capture("qt-opacity-visual-help"))return 8;
                if(!invoke("parameter-help-opacity","clicked"))return 8;
                auto *range=findUi("full-range-pressure_range");
                if(!range||!visible("full-range-pressure_range")||!visible("full-slider-pressure_opacity"))return 8;
                auto pressure=range->property("first").value<QObject*>();
                auto pressureUpper=range->property("second").value<QObject*>();
                const auto moveEndpoint=[&](QObject *endpoint,double at){
                    if(!endpoint||!endpoint->setProperty("value",at)||!QMetaObject::invokeMethod(endpoint,"moved",Qt::DirectConnection))return false;
                    settle();return true;
                };
                if(!moveEndpoint(pressure,.25)||!moveEndpoint(pressureUpper,.75))return 8;
                const auto limits=value("pressure_range").toList();
                if(limits.size()!=2||std::abs(limits[0].toDouble()-.25)>1e-8||std::abs(limits[1].toDouble()-.75)>1e-8)return 8;
                if(!previewReady("full-live-stroke")||!capture("qt-pressure-effect-range"))return 8;
                if(!moveEndpoint(pressure,0.)||!moveEndpoint(pressureUpper,1.))return 8;
                if(visible("advancedSettingsHeading")||!visible("full-slider-pressure_opacity")||
                   !capture("qt-advanced-ink-settings"))return 8;
                const char *brushRows[]={"full-slider-width","full-slider-opacity",
                    "full-color-swatches-color","brushBasicSettingsDivider-color","full-range-pressure_range"};
                const QQuickItem *previousRow=nullptr;
                for(const char *name:brushRows){
                    const auto *row=qobject_cast<QQuickItem*>(findUi(name));
                    if(!row||!row->isVisible()||
                       (previousRow&&previousRow->mapToScene(QPointF()).y()>=row->mapToScene(QPointF()).y())){
                        std::fprintf(stderr,"Brush basics out of order or missing at %s\n",name);return 8;
                    }
                    previousRow=row;
                }
                auto *fullSwatch=qobject_cast<QQuickItem*>(findUi("full-swatch-color-0"));
                auto *lastSwatch=qobject_cast<QQuickItem*>(findUi("full-swatch-color-7"));
                if(!fullSwatch||!lastSwatch||!visible("full-palette-color")||
                   lastSwatch->mapToScene(QPointF()).y()<=fullSwatch->mapToScene(QPointF()).y()||
                   !pointerClick("full-swatch-color-7")||!checkValue("color",QVariantList{255,255,255})){
                    std::fprintf(stderr,"Every contributed swatch must be selectable in the wrapping inline palette\n");return 8;
                }
                auto *settingsScroll=findUi("fullSettingsScroll");
                if(findUi("inspectorScrollbar")){
                    std::fprintf(stderr,"Inspector must not paint an overlaid scrollbar\n");return 8;
                }
                if(!settingsScroll||settingsScroll->property("height").toDouble()<=420){
                    std::fprintf(stderr,"Tablet inspector did not use available vertical space\n");return 8;
                }
                auto *inlineValue=qobject_cast<QQuickItem*>(findUi("full-input-opacity"));
                auto *inlineSlider=qobject_cast<QQuickItem*>(findUi("full-slider-opacity"));
                auto *opacityLabel=qobject_cast<QQuickItem*>(findUi("full-label-opacity"));
                auto *colorLabel=qobject_cast<QQuickItem*>(findUi("full-label-color"));
                if(!inlineValue||!inlineSlider||!opacityLabel||!colorLabel)return 8;
                const auto topLeft=[](const QQuickItem *item){return item->mapToScene(QPointF());};
                const auto fieldPos=topLeft(inlineValue);
                const auto sliderPos=topLeft(inlineSlider);
                const double labelGap=sliderPos.y()-(topLeft(opacityLabel).y()+opacityLabel->height());
                const double nextGap=topLeft(colorLabel).y()-(sliderPos.y()+inlineSlider->height());
                if(std::abs(fieldPos.y()+inlineValue->height()/2-sliderPos.y()-inlineSlider->height()/2)>1.||
                   fieldPos.x()<sliderPos.x()+inlineSlider->width()||
                   inlineSlider->width()<90.||inlineValue->height()<48.||
                   labelGap>=nextGap){
                    std::fprintf(stderr,"Opacity slider, exact value and label aren't one visual group\n");return 8;
                }
                if(!inlineValue->setProperty("text","60")||!invoke("full-input-opacity","accepted")||!checkValue("opacity",.6))return 8;
                if(!inlineValue->setProperty("text","75")||!invoke("full-input-opacity","accepted")||!checkValue("opacity",.75))return 8;
                if(inlineValue->property("text").toString()!="75"||findUi("full-value-opacity"))return 8;
                if(!invoke("full-swatch-color-3","clicked")||!checkValue("color",QVariantList{36,107,93})||!visible("toolSettingsPanel"))return 8;
                if(!pointerClick("full-tick-opacity-2")||!checkValue("opacity",.5)||!visible("toolSettingsPanel")||
                   visible("quickSettingsPopup")||!capture("qt-full-opacity-ticks"))return 8;
                if(!invoke("full-palette-color","clicked")||!visible("quickSettingsPopup")||
                   visible("toolSettingsPanel")||!capture("qt-full-color-palette")||
                   !invoke("preset-color-2","clicked")||!checkValue("color",QVariantList{185,45,45})||!visible("toolSettingsPanel"))return 8;
                if(!capture("qt-full-settings-applied"))return 8;
                if(findUi("full-value-flow"))return 8;
                if(inlineValue->property("text").toString()!="50"||
                   !inlineValue->setProperty("text","62.5")||
                   !invoke("full-input-opacity","accepted")||!checkValue("opacity",.625)||
                   !visible("toolSettingsPanel")||!capture("qt-full-precise-percent")||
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
                // Width is a property of the column, not of individual tools.
                canvas->setTool("phenix.ink.highlighter");
                settle();
                if(canvas->tool()!="phenix.ink.highlighter"||!visible("toolSettingsPanel")||
                   !checkSettingsWidth("highlighter")||!capture("qt-tablet-highlighter-full")||
                   !dragSidebarTo(window,"quick")||
                   !visible("compactSettingsPanel")||!capture("qt-tablet-highlighter-compact"))return 8;
                if(window->property("activeColorHex").toString()!=colorHex(highlighterColor)||
                   !invoke("direct-color-1","clicked")||!checkValue("color",penColor)||
                   !capture("qt-tablet-highlighter-palette")){
                    std::fprintf(stderr,"Highlighter palette followed the wrong tool\n");return 8;
                }
                canvas->setTool("phenix.ink.pen");
                settle();
                if(window->property("activeColorHex").toString()!=colorHex(penColor)||!checkValue("color",penColor)||
                   visible("toolSettingsPanel")||!visible("compactSettingsPanel"))return 8;
                window->resize(800,1280);
                if(!capture("qt-tablet-portrait-shell"))return 8;
                if(!dragSidebarTo(window,"full")||!checkSettingsWidth("portrait tablet 800")||
                   !capture("qt-tablet-portrait-full-settings")||!dragSidebarTo(window,"quick"))return 8;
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
                if(!dragSidebarTo(window,"full")||!previewReady("full-live-stroke")||
                   !semanticTrack("preview-track-width","width")||!semanticTrack("preview-track-opacity","opacity")||!capture("qt-contextual-graphite-sliders"))return 8;
                auto *hardnessMarks=findUi("full-marks-hardness");
                auto *hardnessSlider=findUi("full-slider-hardness");
                if(!hardnessMarks||!visible("full-marks-hardness")||!hardnessSlider)return 8;
                if(!hardnessSlider->setProperty("value",.37)||!invoke("full-slider-hardness","moved"))return 8;
                auto graphiteHardness=[&]{return canvas->menu("phenix.ink.pencil").value("panel").toMap().value("values").toMap().value("hardness").toDouble();};
                if(std::abs(graphiteHardness()-.25)>1e-8||!previewReady("full-live-stroke")||!capture("qt-graphite-hardness-markers")){
                    std::fprintf(stderr,"Graphite slider did not snap to 3B\n");return 8;
                }
                auto *hardnessValue=findUi("full-input-hardness");
                if(!hardnessValue||!hardnessValue->setProperty("text","37")||
                   !invoke("full-input-hardness","accepted")||std::abs(graphiteHardness()-.37)>1e-8){
                    std::fprintf(stderr,"Typed graphite hardness did not retain its exact value\n");return 8;
                }
                auto setCrisp=[&](bool enabled){
                    auto *control=findUi("full-toggle-crisp");
                    return control&&control->setProperty("checked",enabled)&&invoke("full-toggle-crisp","toggled")&&
                        canvas->menu("phenix.ink.pencil").value("panel").toMap().value("values").toMap().value("crisp").toBool()==enabled;
                };
                if(!visible("full-toggle-crisp")||!setCrisp(true)||!previewReady("full-live-stroke")||
                   !capture("qt-graphite-crisp")||!setCrisp(false)){
                    std::fprintf(stderr,"Graphite crisp switch did not update settings and preview\n");return 8;
                }
                const auto graphiteValues=canvas->menu("phenix.ink.pencil").value("panel").toMap().value("values");
                const auto grain=canvas->parameterPreview("phenix.ink.pencil","grain",graphiteValues,192,40).value("frame").value<QImage>();
                if(grain.isNull()||
                   !dragSidebarTo(window,"quick"))return 8;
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
                        std::abs(statusStrip->y()-window->property("guidanceTop").toDouble()-window->property("guidanceContentInset").toDouble())<1.&&
                        statusStrip->property("radius").toDouble()>0.;
                };
                if(!centeredStatus()||
                   !QMetaObject::invokeMethod(window,"changeDockSide",Qt::DirectConnection))return 8;
                settle();
                if(!centeredStatus()||
                   !QMetaObject::invokeMethod(window,"changeDockSide",Qt::DirectConnection))return 8;
                settle();
                if(!centeredStatus()||dockItem->width()>120.||!visible("interactionStatusStrip")||
                   !dragSidebarTo(window,"full")||dockItem->width()>444.||
                   !visible("inspectorReadiness")||!capture("qt-selection-bounded-inspector")||
                   !dragSidebarTo(window,"quick")){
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
                    if(!visible("toolSettingsPanel")&&!dragSidebarTo(window,"full"))return 8;
                    if(!visible("constructionModeStrip"))return 8;
                    for(int i=0;i<entry.second;++i){
                        const auto name=QString("construction-glyph-%1").arg(i).toUtf8();
                        auto *glyph=findUi(name.constData());
                        // Image.Ready == 1. Check the actual image-provider
                        // output rather than just the existence of a button.
                        if(!glyph||glyph->property("status").toInt()!=1)return 8;
                    }
                    if(!capture(QString("qt-methods-")+entry.first))return 8;
                    if(!dragSidebarTo(window,"quick"))return 8;
                }
                for(const auto *tool:{"phenix.ink.eraser","phenix.selection.select","phenix.geometry.line-tool"}){
                    canvas->setTool(tool);settle();
                    if(!visible("toolSettingsPanel")&&!dragSidebarTo(window,"full"))return 8;
                    const char *key=QString(tool).contains("eraser")?"full-choice-grid-mode":QString(tool).contains("selection")?"full-choice-grid-strategy":"full-choice-grid-snap_property";
                    if(!visible(key)||!capture(QString("qt-mode-icons-")+tool)||!dragSidebarTo(window,"quick"))return 8;
                }
            }
        }
        return 0;
    }
    return std::nullopt;
}
