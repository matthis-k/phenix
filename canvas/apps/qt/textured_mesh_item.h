#pragma once
#include "canvas_app.h"
#include <QQuickItem>
#include <QSGGeometryNode>
#include <QSGTransformNode>
#include <QSGOpacityNode>
#include <QRectF>
#include <QTransform>
#include <cmath>
#include <algorithm>
#include <QMatrix4x4>
#include <memory>
#include <vector>
#include <QSGMaterial>
#include <QSGMaterialShader>
#include <QVector>
#include <cstring>
#include <limits>
#include "contact_accumulation.h"
#include <QSGSimpleTextureNode>
#include <QSGRendererInterface>
#include <QPointer>
#include <atomic>
#include <map>
#include <QString>
#include <QQuickWindow>

// Generic Qt adapter for swept-contact shader geometry. Plugin-specific
// pressure, tilt, and material policy is evaluated by Rust.
class TexturedMeshShader final : public QSGMaterialShader {
public:
    TexturedMeshShader(){
        setShaderFileName(VertexStage,QStringLiteral(":/canvas/shaders/contact.vert.qsb"));
        setShaderFileName(FragmentStage,QStringLiteral(":/canvas/shaders/contact.frag.qsb"));
    }
    bool updateUniformData(RenderState &state,QSGMaterial *,QSGMaterial *) override{
        auto *data=state.uniformData();
        if(data->size()<68)return false;
        const auto matrix=state.combinedMatrix();
        std::memcpy(data->data(),matrix.constData(),64);
        const float opacity=state.opacity();
        std::memcpy(data->data()+64,&opacity,4);
        return true;
    }
};
class TexturedMeshMaterial final : public QSGMaterial {
public:
    TexturedMeshMaterial(){
        setFlag(Blending,true);
        // The grain is anchored in the original paper coordinates.
        // Qt must not pretransform positions before the shader sees them.
        setFlag(RequiresFullMatrix,true);
    }
    QSGMaterialType *type() const override{static QSGMaterialType type;return &type;}
    QSGMaterialShader *createShader(QSGRendererInterface::RenderMode) const override{return new TexturedMeshShader;}
};
// A scene-owned mesh node retains the upload when only its transform changes.
class TexturedContactNode final : public QSGTransformNode {
public:
    // Immutable Rust allocation shared across GUI and scene graph
    // lifetimes. The borrowed view is valid as long as its owner lives.
    using Mesh=CanvasContactChunk;
    struct Chunks{
        size_t contacts=0;
        // Process-local immutable identities; never reuse an address as a cache key.
        uint64_t streamIdentity=0;
        bool live=false;
        std::vector<uint64_t> chunkIdentities;
        std::vector<std::shared_ptr<const Mesh>> meshes;
        // Actual triangle support, computed once per immutable chunk.
        std::vector<std::optional<QRectF>> meshBounds;
        static std::optional<QRectF> bounds(CanvasContactChunkView mesh){
            if(!mesh.vertex_count)return std::nullopt;
            double l=mesh.vertices[0].position[0],t=mesh.vertices[0].position[1],r=l,b=t;
            for(size_t j=1;j<mesh.vertex_count;++j){
                const double x=mesh.vertices[j].position[0],y=mesh.vertices[j].position[1];
                l=std::min(l,x);r=std::max(r,x);t=std::min(t,y);b=std::max(b,y);
            }
            if(!std::isfinite(l)||!std::isfinite(t)||!std::isfinite(r)||!std::isfinite(b))return std::nullopt;
            return QRectF(QPointF(l,t),QPointF(r,b));
        }
        // The validated wire patch already identifies its unchanged prefix.
        // A weak identity avoids retaining a chain of earlier live strokes.
        std::weak_ptr<const Chunks> predecessor;
        size_t retainedPrefix=0;
        size_t sharedPrefix(const std::shared_ptr<const Chunks> &previous)const{
            if(!previous)return 0;
            if(previous.get()==this)return meshes.size();
            if(predecessor.lock()==previous)return retainedPrefix;
            // The scene graph may skip GUI updates. In that case compare
            // immutable chunk identities against the actual rendered version.
            size_t keep=0;
            while(keep<previous->meshes.size()&&keep<meshes.size()&&previous->meshes[keep]==meshes[keep])++keep;
            return keep;
        }
    };
    void sync(std::shared_ptr<const Chunks> chunks,const QTransform &transform,const QRectF &viewport,bool cull=true){
        const bool changedView=transform!=m_transform||viewport!=m_viewport||cull!=m_cull;
        if(transform!=m_transform)setMatrix(QMatrix4x4(transform));
        m_transform=transform;m_viewport=viewport;m_cull=cull;
        if(chunks==m_chunks){
            if(changedView)for(size_t i=0;i<m_nodes.size();++i)updateVisibility(m_nodes[i],i);
            return;
        }
        static const QSGGeometry::Attribute attributes[]={
            QSGGeometry::Attribute::create(0,2,QSGGeometry::FloatType,true),
            QSGGeometry::Attribute::create(1,3,QSGGeometry::FloatType),
            QSGGeometry::Attribute::create(2,4,QSGGeometry::FloatType),
            QSGGeometry::Attribute::create(3,4,QSGGeometry::FloatType),
            QSGGeometry::Attribute::create(4,4,QSGGeometry::FloatType)
        };
        static const QSGGeometry::AttributeSet layout={5,sizeof(CanvasTexturedVertex),attributes};
        const size_t keep=chunks->sharedPrefix(m_chunks);
        while(m_nodes.size()>chunks->meshes.size()){
            auto *node=m_nodes.back().wrapper;removeChildNode(node);delete node;m_nodes.pop_back();
        }
        for(size_t i=keep;i<chunks->meshes.size();++i){
            const auto mesh=canvas_contact_chunk_view(chunks->meshes[i].get());
            QSGGeometryNode *node=nullptr;
            bool allocated=true;
            if(i<m_nodes.size()){
                // The live suffix usually changes on every input frame;
                // preserve the node/material and resize only when needed.
                node=m_nodes[i].geometry;
                allocated=node->geometry()->vertexCount()!=int(mesh.vertex_count)||node->geometry()->indexCount()!=int(mesh.index_count);
                if(allocated)
                    node->geometry()->allocate(int(mesh.vertex_count),int(mesh.index_count));
            }else{
                node=new QSGGeometryNode;
                node->setGeometry(new QSGGeometry(layout,int(mesh.vertex_count),int(mesh.index_count),QSGGeometry::UnsignedShortType));
                node->setFlag(QSGNode::OwnsGeometry);
                node->setMaterial(new TexturedMeshMaterial);
                node->setFlag(QSGNode::OwnsMaterial);
                node->geometry()->setDrawingMode(QSGGeometry::DrawTriangles);
                node->geometry()->setVertexDataPattern(QSGGeometry::StaticPattern);
                node->geometry()->setIndexDataPattern(QSGGeometry::StaticPattern);
                auto *wrapper=new QSGOpacityNode;
                wrapper->appendChildNode(node);appendChildNode(wrapper);
                m_nodes.push_back({wrapper,node,{},false});
            }
            auto &chunk=m_nodes[i];
            chunk.hasBounds=false;
            if(mesh.vertex_count){
                std::memcpy(node->geometry()->vertexData(),mesh.vertices,mesh.vertex_count*sizeof(CanvasTexturedVertex));
                // Use actual emitted vertex positions rather than a separate
                // brush model. The affine shader cannot paint outside these triangles.
                double l=mesh.vertices[0].position[0],t=mesh.vertices[0].position[1],r=l,b=t;
                for(size_t j=1;j<mesh.vertex_count;++j){
                    const double x=mesh.vertices[j].position[0],y=mesh.vertices[j].position[1];
                    l=std::min(l,x);r=std::max(r,x);t=std::min(t,y);b=std::max(b,y);
                }
                chunk.hasBounds=std::isfinite(l)&&std::isfinite(t)&&std::isfinite(r)&&std::isfinite(b);
                chunk.bounds=QRectF(QPointF(l,t),QPointF(r,b));
            }
            node->geometry()->markVertexDataDirty();
            // Reuse topology when the core returns the same immutable
            // index view. Never infer topology from brush-specific data.
            const auto prior=(!allocated&&m_chunks&&i<m_chunks->meshes.size())
                ?canvas_contact_chunk_view(m_chunks->meshes[i].get()):CanvasContactChunkView{};
            if(allocated||prior.indices!=mesh.indices||prior.index_count!=mesh.index_count){
                if(mesh.index_count)std::memcpy(node->geometry()->indexData(),mesh.indices,mesh.index_count*sizeof(uint16_t));
                node->geometry()->markIndexDataDirty();
            }
            node->markDirty(QSGNode::DirtyGeometry);
            updateVisibility(chunk,i);
        }
        m_accumulated=std::min(m_accumulated,m_nodes.size());
        if(changedView)for(size_t i=0;i<keep;++i)updateVisibility(m_nodes[i],i);
        m_chunks=std::move(chunks);
    }
    // The caller only publishes a prefix after its texture is ready.
    // Re-enable the old prefix when falling back or invalidating a target.
    void setAccumulatedPrefix(size_t prefix){
        prefix=std::min(prefix,m_nodes.size());
        if(prefix==m_accumulated)return;
        const auto first=std::min(prefix,m_accumulated),last=std::max(prefix,m_accumulated);
        m_accumulated=prefix;
        for(size_t i=first;i<last;++i)updateVisibility(m_nodes[i],i);
    }
    size_t visibleChunks()const{
        return std::count_if(m_nodes.begin(),m_nodes.end(),[](const auto &chunk){return chunk.wrapper->opacity()>0.;});
    }
    // Geometric visibility is independent of the accumulated prefix.
    // Both direct drawing and native accumulation use the same support.
    bool chunkInViewport(size_t index)const{
        return index>=m_nodes.size()||intersectsViewport(m_nodes[index]);
    }
private:
    struct ChunkNode{
        QSGOpacityNode *wrapper;
        QSGGeometryNode *geometry;
        QRectF bounds;
        bool hasBounds;
    };
    bool intersectsViewport(const ChunkNode &chunk)const{
        if(m_cull&&chunk.hasBounds&&m_transform.isAffine()&&!m_viewport.isEmpty()){
            // A conservative logical-pixel margin covers raster rounding.
            const auto b=m_transform.mapRect(chunk.bounds).adjusted(-4.,-4.,4.,4.);
            if(std::isfinite(b.left())&&std::isfinite(b.top())&&std::isfinite(b.right())&&std::isfinite(b.bottom()))
                return b.intersects(m_viewport);
        }
        return true;
    }
    void updateVisibility(ChunkNode &chunk,size_t index){
        const qreal opacity=intersectsViewport(chunk)&&index>=m_accumulated?1.:0.;
        if(chunk.wrapper->opacity()!=opacity)chunk.wrapper->setOpacity(opacity);
    }
    std::vector<ChunkNode> m_nodes;
    std::shared_ptr<const Chunks> m_chunks;
    QTransform m_transform;
    QRectF m_viewport;
    bool m_cull=true;
    size_t m_accumulated=0;
};
// Render-thread-owned display target for a contact group. A live stroke
// additionally retains its stable prefix; a committed group needs only
// the display target. The texture is
// in canvas logical coordinates, a sibling of the transformed mesh.
// BeforeRendering records offscreen passes before Qt's main pass begins.
class AccumulatedContactNode final : public QSGNode {
public:
    explicit AccumulatedContactNode(QQuickWindow *window,std::shared_ptr<std::atomic<size_t>> checkpoint,
                                    std::shared_ptr<std::atomic<size_t>> culled,
                                    std::shared_ptr<std::atomic<size_t>> allocations):m_window(window),m_reportedCheckpoint(std::move(checkpoint)),m_reportedCulled(std::move(culled)),m_reportedAllocations(std::move(allocations)){
        m_mesh=new TexturedContactNode;
        appendChildNode(m_mesh);
        m_connection=QObject::connect(window,&QQuickWindow::beforeRendering,window,[this]{prepare();},Qt::DirectConnection);
    }
    ~AccumulatedContactNode() override{
        QObject::disconnect(m_connection);
        dropTarget();
    }
    void sync(std::shared_ptr<const TexturedContactNode::Chunks> chunks,const QTransform &transform,const QRectF &viewport,double dpr,bool cull,bool referenceReplay=false){
        // Always keep the direct mesh ready, even when the texture is used.
        // Never modify the geometry until the previously hidden prefix is
        // restored, since a replacement can invalidate cached pigment.
        m_mesh->setAccumulatedPrefix(0);
        m_mesh->sync(chunks,transform,viewport,cull);
        m_chunks=std::move(chunks);
        m_transform=transform;m_viewport=viewport;m_dpr=dpr;m_referenceReplay=referenceReplay;m_cull=cull;
    }
    size_t visibleChunks()const{return m_mesh->visibleChunks();}
    size_t checkpoint()const{return m_checkpoint;}
private:
    void dropTarget(){
        m_mesh->setAccumulatedPrefix(0);
        if(m_image){removeChildNode(m_image);delete m_image;m_image=nullptr;}
        m_display.reset();m_target.reset();m_cached.reset();m_checkpoint=0;
        if(m_reportedCheckpoint)m_reportedCheckpoint->store(0);
    }
    void prepare(){
        m_mesh->setAccumulatedPrefix(0);
        if(!m_window||!m_chunks||m_chunks->meshes.size()<4||!m_transform.isAffine()||
           m_viewport.isEmpty()||m_dpr<=0.||!std::isfinite(m_dpr)){
            dropTarget();return;
        }
        const double w=std::ceil(m_viewport.width()*m_dpr),h=std::ceil(m_viewport.height()*m_dpr);
        if(!std::isfinite(w)||!std::isfinite(h)||w>std::numeric_limits<int>::max()||h>std::numeric_limits<int>::max()){
            dropTarget();return;
        }
        const QSize size{int(w),int(h)};
        auto *rhi=m_window->rhi();
        auto *iface=m_window->rendererInterface();
        auto *swapchain=static_cast<QRhiSwapChain*>(iface->getResource(m_window,QSGRendererInterface::RhiSwapchainResource));
        auto *cb=swapchain?swapchain->currentFrameCommandBuffer():static_cast<QRhiCommandBuffer*>(iface->getResource(m_window,QSGRendererInterface::RhiRedirectCommandBuffer));
        if(!rhi||!cb){dropTarget();return;}
        const bool live=bool(m_reportedCheckpoint);
        // Resource identity is independent of cached pigment identity.
        // View changes invalidate the contents, not the texture, pipeline,
        // render-pass descriptors, or upload buffers of a compatible target.
        const bool compatible=m_display&&rhi==m_rhi&&size==m_size;
        const bool same=compatible&&m_transform==m_cachedTransform&&m_viewport==m_cachedViewport&&m_dpr==m_cachedDpr&&m_cull==m_cachedCull;
        if(!compatible){
            dropTarget();
            if(live)m_target=std::make_unique<ContactAccumulationTarget>();
            m_display=std::make_unique<ContactAccumulationTarget>();
            // At most 64 MiB of RGBA16F textures for the single active
            // stroke. Supports 2560x1600 tablet framebuffers at native
            // resolution (31.25 MiB per target). Both targets must exist.
            constexpr size_t perTarget=32u*1024u*1024u;
            if((live&&!m_target->create(rhi,size,perTarget))||!m_display->create(rhi,size,perTarget)){dropTarget();return;}
            auto *texture=m_display->sceneTexture(m_window);
            if(!texture){dropTarget();return;}
            m_image=new QSGSimpleTextureNode;
            m_image->setOwnsTexture(false);m_image->setTexture(texture);
            m_image->setFiltering(QSGTexture::Nearest);
            m_image->setRect(m_viewport);
            if(rhi->isYUpInFramebuffer())m_image->setTextureCoordinatesTransform(QSGSimpleTextureNode::MirrorVertically);
            prependChildNode(m_image);
            m_rhi=rhi;m_size=size;
            if(m_reportedAllocations)m_reportedAllocations->fetch_add(live?2:1,std::memory_order_relaxed);
        }
        if(!same){
            // A failed recording drops the target below; no stale pigment
            // can be displayed. The next valid recording clears the target.
            m_cached.reset();m_checkpoint=0;
            if(m_reportedCheckpoint)m_reportedCheckpoint->store(0);
            m_image->setRect(m_viewport);
            m_cachedTransform=m_transform;m_cachedViewport=m_viewport;m_cachedDpr=m_dpr;m_cachedCull=m_cull;
        }
        const auto count=m_chunks->meshes.size();
        if(same&&m_cached==m_chunks&&!m_referenceReplay&&!m_lastReference){
            m_mesh->setAccumulatedPrefix(count);return;
        }
        // Last chunk is mutable even when it is exactly full.
        const auto plan=canvas_contact_accumulation_plan(bool(m_cached),m_checkpoint,same,m_chunks->sharedPrefix(m_cached),count-1,count);
        std::vector<CanvasContactChunkView> views;
        // Skip only chunks wholly outside this exact target viewport.
        // The logical checkpoint still advances across skipped chunks:
        // any view/culling change invalidates the entire cached prefix.
        size_t culled=0;
        const auto collect=[&](size_t first,size_t end){
            views.clear();views.reserve(end-first);
            for(size_t i=first;i<end;++i){
                if(m_mesh->chunkInViewport(i))
                    views.push_back(canvas_contact_chunk_view(m_chunks->meshes[i].get()));
                else ++culled;
            }
        };
        QMatrix4x4 matrix;
        matrix.ortho(float(m_viewport.left()),float(m_viewport.right()),float(m_viewport.bottom()),float(m_viewport.top()),-1.f,1.f);
        matrix=rhi->clipSpaceCorrMatrix()*matrix*QMatrix4x4(m_transform);
        if(!live||m_referenceReplay){
            // Committed content and test-only full replay use the same high-precision target,
            // shader, transform and final Qt texture compositor.
            collect(0,count);
            if(!m_display->record(cb,matrix,true,views)){dropTarget();return;}
            if(!live)m_cached=m_chunks;
        }else{
            collect(plan.first,plan.end);
            if(!m_target->record(cb,matrix,plan.clear,views)||!m_display->copyPrefix(cb,*m_target)){dropTarget();return;}
            collect(plan.live_first,plan.live_end);
            if(!m_display->record(cb,matrix,false,views)){dropTarget();return;}
            if(m_checkpoint==0&&plan.checkpoint>0)
                qInfo("Canvas native contact accumulation: active (%zu stable chunks, %dx%d RGBA16F)",plan.checkpoint,size.width(),size.height());
            m_checkpoint=plan.checkpoint;m_cached=m_chunks;
            if(m_reportedCheckpoint)m_reportedCheckpoint->store(m_checkpoint);
        }
        if(m_reportedCulled&&culled)m_reportedCulled->fetch_add(culled,std::memory_order_relaxed);
        m_lastReference=m_referenceReplay;
        // No remaining contacts are blended into the lower precision
        // window framebuffer; all pigment is in the display target.
        m_mesh->setAccumulatedPrefix(count);
        m_image->markDirty(QSGNode::DirtyMaterial);
    }
    QPointer<QQuickWindow> m_window;
    std::shared_ptr<std::atomic<size_t>> m_reportedCheckpoint,m_reportedCulled,m_reportedAllocations;
    QMetaObject::Connection m_connection;
    TexturedContactNode *m_mesh=nullptr;
    QSGSimpleTextureNode *m_image=nullptr;
    std::unique_ptr<ContactAccumulationTarget> m_target,m_display;
    bool m_referenceReplay=false,m_lastReference=false,m_cull=true,m_cachedCull=true;
    std::shared_ptr<const TexturedContactNode::Chunks> m_chunks,m_cached;
    size_t m_checkpoint=0;
    QRhi *m_rhi=nullptr;
    QSize m_size;
    QTransform m_transform,m_cachedTransform;
    QRectF m_viewport,m_cachedViewport;
    double m_dpr=1.,m_cachedDpr=1.;
};

// Committed, contiguous source-over contact runs. The shared core tile
// planner owns ordered membership and the shared native cache owns updates,
// eviction and resource lifetime. This node only executes/presents a plan.
struct ContactRunCounters{
    std::atomic<size_t> appended{0},replayed{0},reused{0},members{0},chunks{0},fallbacks{0};
};
class ContactRunNode final : public QSGNode {
public:
    struct Member{
        CanvasCompositionMember identity;
        std::shared_ptr<const TexturedContactNode::Chunks> chunks;
        QRectF bounds;
    };
    ContactRunNode(QQuickWindow *window,canvas_tiles::Cache<SceneTileResource> *cache,
        std::shared_ptr<ContactRunCounters> counters):m_window(window),m_cache(cache),m_counters(std::move(counters)){
        m_tiles=new QSGOpacityNode;m_tiles->setOpacity(0.);appendChildNode(m_tiles);
        m_direct=new QSGOpacityNode;appendChildNode(m_direct);
        m_connection=QObject::connect(window,&QQuickWindow::beforeRendering,window,[this]{prepare();},Qt::DirectConnection);
    }
    ~ContactRunNode() override{QObject::disconnect(m_connection);}
    void sync(std::vector<Member> members,QString scope,QTransform transform,QTransform view,
        QRectF viewport,double dpr,bool interactive,bool coarseScale){
        m_members=std::move(members);m_scope=std::move(scope);m_transform=transform;
        m_view=view;m_viewport=viewport;m_dpr=dpr;m_interactive=interactive;m_coarseScale=coarseScale;m_dirty=true;
    }
private:
    struct Image{QSGSimpleTextureNode *node;ContactTileResource resource;};
    void clearDirect(){
        while(auto *child=m_direct->firstChild()){m_direct->removeChildNode(child);delete child;}
        m_directNodes.clear();
    }
    void fallback(){
        m_tiles->setOpacity(0.);m_direct->setOpacity(1.);
        for(auto &[key,image]:m_images){m_tiles->removeChildNode(image.node);delete image.node;}
        m_images.clear();
        while(m_directNodes.size()>m_members.size()){
            auto *node=m_directNodes.back();m_direct->removeChildNode(node);delete node;m_directNodes.pop_back();
        }
        for(size_t i=0;i<m_members.size();++i){
            if(i==m_directNodes.size()){
                auto *node=new TexturedContactNode;m_direct->appendChildNode(node);m_directNodes.push_back(node);
            }
            m_directNodes[i]->sync(m_members[i].chunks,m_transform*m_view,m_viewport,true);
        }
        ++m_counters->fallbacks;
    }
    void prepare(){
        if(!m_dirty)return;
        m_dirty=false;
        if(!m_window||!m_cache||m_members.empty()||!m_view.isAffine()||!m_transform.isAffine()||
           m_viewport.isEmpty()||!std::isfinite(m_dpr)||m_dpr<=0.){fallback();return;}
        auto *rhi=m_window->rhi();
        auto *iface=m_window->rendererInterface();
        auto *swapchain=static_cast<QRhiSwapChain*>(iface->getResource(m_window,QSGRendererInterface::RhiSwapchainResource));
        auto *cb=swapchain?swapchain->currentFrameCommandBuffer():static_cast<QRhiCommandBuffer*>(iface->getResource(m_window,QSGRendererInterface::RhiRedirectCommandBuffer));
        if(!rhi||!cb){fallback();return;}
        constexpr int side=CANVAS_RASTER_TILE_SIDE,gutter=CANVAS_RASTER_TILE_GUTTER;
        // A camera's m11 alone is not its scale once rotated. The
        // live mesh uses the entire affine, and committed tiles must
        // use the same linear map and physical sampling phase.
        const double cameraScale=std::hypot(m_view.m11(),m_view.m12())*m_dpr;
        if(!std::isfinite(cameraScale)||cameraScale<=0.){fallback();return;}
        const double scale=canvas_render_interactive_scale(cameraScale,m_coarseScale);
        const double ratio=scale/cameraScale;
        const double physical=m_dpr*ratio;
        const double rawX=m_view.dx()*physical,rawY=m_view.dy()*physical;
        if(!std::isfinite(scale)||!std::isfinite(ratio)||scale<=0.||ratio<=0.||
           !std::isfinite(rawX)||!std::isfinite(rawY)){fallback();return;}
        // Pan at the current resolution, reusing world-aligned tiles even
        // at fractional offsets. Zoom may additionally use a coarse scale.
        // Once navigation settles, restore exact physical sampling phase.
        const double ox=m_interactive?rawX:std::floor(rawX),oy=m_interactive?rawY:std::floor(rawY);
        const double phaseX=rawX-ox,phaseY=rawY-oy;
        const QTransform cameraPixels(m_view.m11()*physical,m_view.m12()*physical,
            m_view.m21()*physical,m_view.m22()*physical,rawX,rawY);
        const QTransform documentPixels=m_transform*cameraPixels;
        const CanvasDamageRect extent{m_viewport.left()*m_dpr*ratio,m_viewport.top()*m_dpr*ratio,
            m_viewport.right()*m_dpr*ratio,m_viewport.bottom()*m_dpr*ratio};
        std::vector<CanvasDamageRect> bounds;bounds.reserve(m_members.size());
        for(const auto &member:m_members){
            const auto b=documentPixels.mapRect(member.bounds).adjusted(-4,-4,4,4);
            bounds.push_back({b.left(),b.top(),b.right(),b.bottom()});
        }
        std::unique_ptr<CanvasRasterPlan,decltype(&canvas_raster_plan_free)> plan(
            canvas_raster_plan(extent,ox,oy,bounds.data(),bounds.size()),canvas_raster_plan_free);
        if(!plan){fallback();return;}
        const auto work=canvas_raster_plan_view(plan.get());
        // Stable domain and physical resolution; camera translation is not
        // part of identity. Local object transforms must match within a run.
        QString scope=m_scope+":"+QString::number(scale,'g',17);
        // Translation by whole physical pixels can reuse world tiles;
        // fractional settled phase and rotation change raster identity.
        for(double v:{cameraPixels.m11(),cameraPixels.m12(),cameraPixels.m21(),cameraPixels.m22(),phaseX,phaseY})
            scope+=":"+QString::number(v,'g',17);
        for(double v:{m_transform.m11(),m_transform.m12(),m_transform.m21(),m_transform.m22(),m_transform.dx(),m_transform.dy()})
            scope+=":"+QString::number(v,'g',17);
        const auto domain=scope.toStdString();
        struct Ready{canvas_tiles::Key key;QRectF rect;ContactTileResource resource;QSGTexture *texture;};
        std::vector<Ready> ready;ready.reserve(work.count);
        // All visible tiles are published together, never a partial cached
        // composition mixed with direct geometry. Eviction cannot destroy a
        // resource leased by a visible node.
        for(size_t i=0;i<work.count;++i){
            const auto &w=work.work[i];const auto &tile=w.tile;
            std::vector<CanvasCompositionMember> identities;
            identities.reserve(w.member_count);
            for(size_t j=0;j<w.member_count;++j)
                identities.push_back(m_members[work.members[w.member_start+j]].identity);
            const QRectF support(tile.screen_x-gutter-4,tile.screen_y-gutter-4,side+2*gutter+8,side+2*gutter+8);
            // Do not inspect immutable geometry until the shared cache
            // chooses replay or append. Reuse touches only member identities.
            const auto visitMember=[&](size_t j,const auto &accept){
                const auto &member=m_members[work.members[w.member_start+j]];
                for(size_t k=0;k<member.chunks->meshes.size();++k){
                    if(k<member.chunks->meshBounds.size()&&member.chunks->meshBounds[k]&&
                       !documentPixels.mapRect(*member.chunks->meshBounds[k]).intersects(support))continue;
                    if(!accept(canvas_contact_chunk_view(member.chunks->meshes[k].get())))return false;
                }
                return true;
            };
            const QSize size(side+2*gutter,side+2*gutter);
            const QTransform local=m_transform*QTransform(cameraPixels.m11(),cameraPixels.m12(),
                cameraPixels.m21(),cameraPixels.m22(),
                gutter-double(tile.key_x)*side+phaseX,gutter-double(tile.key_y)*side+phaseY);
            QMatrix4x4 projection;projection.ortho(0.f,float(size.width()),float(size.height()),0.f,-1.f,1.f);
            const auto matrix=rhi->clipSpaceCorrMatrix()*projection*QMatrix4x4(local);
            const canvas_tiles::Key key{tile.key_x,tile.key_y};
            ContactTileWork performed;uint8_t kind=255;
            const auto resource=composeContactTile(*m_cache,key,domain,identities,visitMember,rhi,cb,size,matrix,true,
                size_t(size.width())*size_t(size.height())*8,&kind,&performed);
            if(!resource||!*resource){fallback();return;}
            auto *texture=(*resource)->sceneTexture(m_window);
            if(!texture){fallback();return;}
            m_counters->members+=performed.members;m_counters->chunks+=performed.chunks;
            if(kind==0)++m_counters->reused;else if(kind==1)++m_counters->appended;else ++m_counters->replayed;
            ready.push_back({key,QRectF(tile.screen_x/(m_dpr*ratio),tile.screen_y/(m_dpr*ratio),
                side/(m_dpr*ratio),side/(m_dpr*ratio)),*resource,texture});
        }
        auto previous=std::move(m_images);m_images.clear();
        for(auto &tile:ready){
            QSGSimpleTextureNode *node=nullptr;
            const auto old=previous.find(tile.key);
            if(old!=previous.end()){
                node=old->second.node;node->setTexture(tile.texture);
                previous.erase(old);
            }else{
                node=new QSGSimpleTextureNode;node->setOwnsTexture(false);
                node->setTexture(tile.texture);m_tiles->appendChildNode(node);
            }
            node->setRect(tile.rect);node->setSourceRect(QRectF(gutter,gutter,side,side));
            node->setFiltering(QSGTexture::Linear);
            node->setTextureCoordinatesTransform(rhi->isYUpInFramebuffer()?QSGSimpleTextureNode::MirrorVertically:QSGSimpleTextureNode::NoTransform);
            m_images.emplace(tile.key,Image{node,std::move(tile.resource)});
        }
        for(auto &[key,image]:previous){m_tiles->removeChildNode(image.node);delete image.node;}
        clearDirect();m_direct->setOpacity(0.);m_tiles->setOpacity(1.);
    }
    QPointer<QQuickWindow> m_window;
    canvas_tiles::Cache<SceneTileResource> *m_cache;
    std::shared_ptr<ContactRunCounters> m_counters;
    QMetaObject::Connection m_connection;
    QSGOpacityNode *m_tiles=nullptr,*m_direct=nullptr;
    std::map<canvas_tiles::Key,Image> m_images;
    std::vector<TexturedContactNode*> m_directNodes;
    std::vector<Member> m_members;
    QString m_scope;
    QTransform m_transform,m_view;
    QRectF m_viewport;
    double m_dpr=1.;
    bool m_interactive=false,m_coarseScale=false,m_dirty=true;
};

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
