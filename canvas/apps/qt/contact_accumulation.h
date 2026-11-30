#pragma once
// Native render-thread resource, independent of plugin semantics.
// The caller owns target identity, checkpoint publication, and the
// direct mesh fallback. Record at most one update per frame before the
// main scene render pass. No CPU rasterization or texture upload.
#include "canvas_app.h"
#include "tile_cache.h"
#include <rhi/qrhi.h>
#include <rhi/qshader.h>
#include <QFile>
#include <QMatrix4x4>
#include <QColor>
#include <QSize>
#include <QQuickWindow>
#include <QSGTexture>
#include <memory>
#include <vector>
#include <cstddef>
#include <cstring>
#include <limits>
#include <cstdint>
#include <algorithm>
#include <variant>

// Pack canonical immutable contact meshes into ordered UInt16 draw batches.
// Vertex binding offsets avoid base-vertex and UInt32-index requirements.
// The same bounded staging budget covers both streams.
struct ContactUpload {
    struct Batch { size_t vertexFirst,vertexCount,indexFirst,indexCount; };
    std::vector<CanvasTexturedVertex> vertices;
    std::vector<uint16_t> indices;
    std::vector<Batch> batches;
    static constexpr size_t MaxBytes=16u*1024u*1024u;
    bool pack(const std::vector<CanvasContactChunkView> &chunks){
        vertices.clear();indices.clear();batches.clear();
        constexpr size_t maxBatchVertices=size_t(std::numeric_limits<uint16_t>::max())+1;
        // Validate and plan sizes first; no unbounded allocation on bad input.
        size_t nv=0,ni=0;
        for(const auto &chunk:chunks){
            if(!chunk.index_count)continue;
            if(!chunk.indices||!chunk.vertices||chunk.vertex_count>maxBatchVertices||
               chunk.index_count%3||chunk.vertex_count>(MaxBytes/sizeof(CanvasTexturedVertex))-nv)return false;
            if(batches.empty()||chunk.vertex_count>maxBatchVertices-batches.back().vertexCount){
                if(ni%2)++ni; // align each index binding to four bytes
                batches.push_back({nv,0,ni,0});
            }
            if(chunk.index_count>MaxBytes/sizeof(uint16_t)-ni)return false;
            for(size_t i=0;i<chunk.index_count;++i)if(chunk.indices[i]>=chunk.vertex_count)return false;
            nv+=chunk.vertex_count;ni+=chunk.index_count;
            if(nv*sizeof(CanvasTexturedVertex)+ni*sizeof(uint16_t)>MaxBytes)return false;
            batches.back().vertexCount+=chunk.vertex_count;batches.back().indexCount+=chunk.index_count;
        }
        vertices.reserve(nv);indices.reserve(ni);
        size_t batch=0;
        for(const auto &chunk:chunks){
            if(!chunk.index_count)continue;
            if(batch+1<batches.size()&&vertices.size()==batches[batch+1].vertexFirst)++batch;
            const auto &b=batches[batch];
            if(indices.size()<b.indexFirst)indices.resize(b.indexFirst,0);
            const size_t offset=vertices.size()-b.vertexFirst;
            vertices.insert(vertices.end(),chunk.vertices,chunk.vertices+chunk.vertex_count);
            for(size_t i=0;i<chunk.index_count;++i)indices.push_back(uint16_t(offset+chunk.indices[i]));
        }
        return true;
    }
};

class ContactAccumulationTarget {
public:
    bool create(QRhi *rhi,QSize size,size_t budget){
        if(m_textureView||m_texture||!rhi||size.width()<=0||size.height()<=0)return false;
        // Half-float pigment avoids repeated 8-bit rounding of optical
        // mass in a transparent intermediate. If the native backend cannot
        // render this format within budget, draw the same geometry directly.
        if(!rhi->isTextureFormatSupported(QRhiTexture::RGBA16F,QRhiTexture::RenderTarget))return false;
        if(!canvas_contact_accumulation_bytes(uint32_t(size.width()),uint32_t(size.height()),8,budget))return false;
        if(size.width()>rhi->resourceLimit(QRhi::TextureSizeMax)||size.height()>rhi->resourceLimit(QRhi::TextureSizeMax))return false;
        m_rhi=rhi;m_size=size;
        m_texture.reset(rhi->newTexture(QRhiTexture::RGBA16F,size,1,QRhiTexture::RenderTarget|QRhiTexture::UsedAsTransferSource));
        if(!m_texture->create())return false;
        m_textureView=m_texture.get();
        const QRhiTextureRenderTargetDescription desc{QRhiColorAttachment(m_texture.get())};
        m_clear.reset(rhi->newTextureRenderTarget(desc));
        m_load.reset(rhi->newTextureRenderTarget(desc,QRhiTextureRenderTarget::PreserveColorContents));
        m_clearPass.reset(m_clear->newCompatibleRenderPassDescriptor());
        m_loadPass.reset(m_load->newCompatibleRenderPassDescriptor());
        m_clear->setRenderPassDescriptor(m_clearPass.get());
        m_load->setRenderPassDescriptor(m_loadPass.get());
        if(!m_clear->create()||!m_load->create())return false;
        m_uniform.reset(rhi->newBuffer(QRhiBuffer::Dynamic,QRhiBuffer::UniformBuffer,80));
        if(!m_uniform->create())return false;
        m_bindings.reset(rhi->newShaderResourceBindings());
        m_bindings->setBindings({QRhiShaderResourceBinding::uniformBuffer(0,QRhiShaderResourceBinding::VertexStage|QRhiShaderResourceBinding::FragmentStage,m_uniform.get())});
        if(!m_bindings->create())return false;
        const auto vert=shader(":/canvas/shaders/contact.vert.qsb");
        const auto frag=shader(":/canvas/shaders/contact.frag.qsb");
        if(!vert.isValid()||!frag.isValid())return false;
        m_clearPipeline=pipeline(m_clearPass.get(),vert,frag);
        m_loadPipeline=pipeline(m_loadPass.get(),vert,frag);
        m_ready=bool(m_clearPipeline&&m_loadPipeline);
        return m_ready;
    }
    QRhiTexture *texture()const{return m_ready&&m_initialized?m_textureView:nullptr;}
    // Count retained pixel and upload payloads. Driver/pipeline metadata
    // and externally leased scene resources are not part of this estimate.
    size_t retainedBytes()const{
        const auto bytes=[](const auto &buffer){return buffer?size_t(buffer->size()):size_t(0);};
        return size_t(m_size.width())*size_t(m_size.height())*8
            +bytes(m_uniform)+bytes(m_vertices)+bytes(m_indices);
    }
    // Qt's wrapper takes ownership of the native texture. Transfer once,
    // keeping the wrapper alive until both render targets are destroyed.
    // The display node must borrow (not own) this wrapper.
    QSGTexture *sceneTexture(QQuickWindow *window){
        if(!m_ready||!window)return nullptr;
        if(!m_sceneTexture){
            auto *wrapper=window->createTextureFromRhiTexture(m_texture.get(),QQuickWindow::TextureHasAlphaChannel);
            if(!wrapper)return nullptr;
            m_texture.release();
            m_sceneTexture.reset(wrapper);
        }
        return m_sceneTexture.get();
    }
    // Copy a completed prefix entirely on the GPU before appending a
    // mutable tail to a separate target. Source and destination use the
    // same format and size; neither target performs CPU pixel transfer.
    bool copyPrefix(QRhiCommandBuffer *cb,const ContactAccumulationTarget &source){
        if(!m_ready||!cb||!source.texture()||source.m_rhi!=m_rhi||source.m_size!=m_size||source.m_textureView==m_textureView)return false;
        auto *batch=m_rhi->nextResourceUpdateBatch();
        batch->copyTexture(m_textureView,source.texture());
        cb->resourceUpdate(batch);
        m_initialized=true;
        return true;
    }
    // Existing mesh order and material coefficients are authoritative.
    // A fixed-view matrix maps original paper coordinates to clip space,
    // including the backend's clip-space correction. Opacity is applied
    // once per contact by the existing shader.
    bool record(QRhiCommandBuffer *cb,const QMatrix4x4 &matrix,bool clear,const std::vector<CanvasContactChunkView> &chunks){
        if(!m_ready||!cb||(!clear&&!m_initialized))return false;
        ContactUpload upload;
        if(!upload.pack(chunks))return false;
        if(!clear&&upload.indices.empty())return true;
        const auto vertexBytes=upload.vertices.size()*sizeof(CanvasTexturedVertex);
        const auto indexBytes=upload.indices.size()*sizeof(uint16_t);
        const auto ensure=[&](std::unique_ptr<QRhiBuffer> &buffer,QRhiBuffer::UsageFlag usage,size_t bytes){
            if(!bytes||(buffer&&size_t(buffer->size())>=bytes))return true;
            auto next=std::unique_ptr<QRhiBuffer>(m_rhi->newBuffer(QRhiBuffer::Dynamic,usage,int(bytes)));
            if(!next->create())return false;
            buffer=std::move(next);
            return true;
        };
        if(!ensure(m_vertices,QRhiBuffer::VertexBuffer,vertexBytes)||
           !ensure(m_indices,QRhiBuffer::IndexBuffer,indexBytes))return false;
        auto *updates=m_rhi->nextResourceUpdateBatch();
        float uniforms[20]={};
        std::memcpy(uniforms,matrix.constData(),64);uniforms[16]=1.f;
        updates->updateDynamicBuffer(m_uniform.get(),0,sizeof(uniforms),uniforms);
        if(vertexBytes)updates->updateDynamicBuffer(m_vertices.get(),0,int(vertexBytes),upload.vertices.data());
        if(indexBytes)updates->updateDynamicBuffer(m_indices.get(),0,int(indexBytes),upload.indices.data());
        cb->beginPass(clear?m_clear.get():m_load.get(),QColor(0,0,0,0),{1.f,0},updates);
        if(!upload.batches.empty()){
            cb->setGraphicsPipeline(clear?m_clearPipeline.get():m_loadPipeline.get());
            cb->setViewport(QRhiViewport(0,0,float(m_size.width()),float(m_size.height())));
            cb->setShaderResources(m_bindings.get());
            for(const auto &batch:upload.batches){
                const QRhiCommandBuffer::VertexInput binding(m_vertices.get(),quint32(batch.vertexFirst*sizeof(CanvasTexturedVertex)));
                cb->setVertexInput(0,1,&binding,m_indices.get(),quint32(batch.indexFirst*sizeof(uint16_t)),QRhiCommandBuffer::IndexUInt16);
                cb->drawIndexed(quint32(batch.indexCount));
            }
        }
        cb->endPass();
        m_initialized=true;
        return true;
    }
private:
    static QShader shader(const char *path){
        QFile file(QString::fromUtf8(path));
        return file.open(QIODevice::ReadOnly)?QShader::fromSerialized(file.readAll()):QShader{};
    }
    std::unique_ptr<QRhiGraphicsPipeline> pipeline(QRhiRenderPassDescriptor *pass,const QShader &vert,const QShader &frag){
        auto p=std::unique_ptr<QRhiGraphicsPipeline>(m_rhi->newGraphicsPipeline());
        p->setShaderStages({{QRhiShaderStage::Vertex,vert},{QRhiShaderStage::Fragment,frag}});
        QRhiVertexInputLayout layout;
        layout.setBindings({{sizeof(CanvasTexturedVertex)}});
        layout.setAttributes({
            {0,0,QRhiVertexInputAttribute::Float2,offsetof(CanvasTexturedVertex,position)},
            {0,1,QRhiVertexInputAttribute::Float3,offsetof(CanvasTexturedVertex,sweep)},
            {0,2,QRhiVertexInputAttribute::Float4,offsetof(CanvasTexturedVertex,transfer)},
            {0,3,QRhiVertexInputAttribute::Float4,offsetof(CanvasTexturedVertex,grain)},
            {0,4,QRhiVertexInputAttribute::Float4,offsetof(CanvasTexturedVertex,material)}
        });
        p->setVertexInputLayout(layout);
        QRhiGraphicsPipeline::TargetBlend blend;
        blend.enable=true;
        p->setTargetBlends({blend});
        p->setShaderResourceBindings(m_bindings.get());
        p->setRenderPassDescriptor(pass);
        if(!p->create())return {};
        return p;
    }
    QRhi *m_rhi=nullptr;
    QSize m_size;
    bool m_ready=false,m_initialized=false;
    // Reverse destruction order: pipelines and bindings before buffers,
    // render targets before pass descriptors, texture last.
    QRhiTexture *m_textureView=nullptr;
    std::unique_ptr<QRhiTexture> m_texture;
    std::unique_ptr<QSGTexture> m_sceneTexture;
    std::unique_ptr<QRhiRenderPassDescriptor> m_clearPass,m_loadPass;
    std::unique_ptr<QRhiTextureRenderTarget> m_clear,m_load;
    std::unique_ptr<QRhiBuffer> m_uniform,m_vertices,m_indices;
    std::unique_ptr<QRhiShaderResourceBindings> m_bindings;
    std::unique_ptr<QRhiGraphicsPipeline> m_clearPipeline,m_loadPipeline;
};

// Backend executor for the core's existing incremental spatial cache.
// A scope must identify an exact document-space tile lattice, resolution,
// composition domain and shader/material revision, with no camera offset.
// The caller supplies authoritative member order and immutable revisions.
// Only the core determines which range needs execution.
using ContactTileResource=std::shared_ptr<ContactAccumulationTarget>;
// Raster and native contact resources compete in the same demand cache.
using SceneTileResource=std::variant<std::shared_ptr<QSGTexture>,ContactTileResource>;
struct ContactTileWork {
    size_t members=0;
    size_t chunks=0;
    size_t copies=0;
};
// Visit only the member range selected by the core. The provider must
// emit chunks in authoritative order and propagate a rejected visitor.
// A cache hit never requests geometry; append never requests old chunks.
template<class VisitMember>
inline std::optional<ContactTileResource> composeContactTile(
    canvas_tiles::Cache<SceneTileResource> &cache,canvas_tiles::Key tile,
    std::string_view scope,const std::vector<CanvasCompositionMember> &members,
    VisitMember visitMember,
    QRhi *rhi,QRhiCommandBuffer *cb,QSize size,const QMatrix4x4 &matrix,
    bool append,size_t targetBudget,uint8_t *kind=nullptr,ContactTileWork *work=nullptr)
{
    if(!rhi||!cb)return std::nullopt;
    auto resource=cache.compose(tile,scope,members,append,
        [&](const SceneTileResource *prior,size_t first,size_t count)
            ->std::optional<std::pair<SceneTileResource,size_t>>{
            const auto *base=prior?std::get_if<ContactTileResource>(prior):nullptr;
            if(prior&&!base)return std::nullopt;
            if(first>members.size()||count>members.size()-first)return std::nullopt;
            std::vector<CanvasContactChunkView> chunks;
            size_t vertices=0,indices=0;
            // Keep the staging bound even before packing native uploads.
            const auto collect=[&](const CanvasContactChunkView &chunk){
                if(!chunk.index_count)return true;
                if(chunk.vertex_count>ContactUpload::MaxBytes/sizeof(CanvasTexturedVertex)-vertices||
                   chunk.index_count>ContactUpload::MaxBytes/sizeof(uint16_t)-indices)return false;
                vertices+=chunk.vertex_count;indices+=chunk.index_count;
                if(vertices*sizeof(CanvasTexturedVertex)+indices*sizeof(uint16_t)>ContactUpload::MaxBytes)return false;
                chunks.push_back(chunk);
                return true;
            };
            for(size_t i=first;i<first+count;++i)
                if(!visitMember(i,collect))return std::nullopt;
            auto target=std::make_shared<ContactAccumulationTarget>();
            if(!target->create(rhi,size,targetBudget))return std::nullopt;
            if(base&&(!*base||!target->copyPrefix(cb,**base)))return std::nullopt;
            if(!target->record(cb,matrix,!base,chunks))return std::nullopt;
            // GPU command recording succeeded. Device loss must invalidate
            // the enclosing native cache, like any other QRhi resource.
            if(work){work->members+=count;work->chunks+=chunks.size();work->copies+=size_t(base!=nullptr);}
            const auto bytes=target->retainedBytes();
            return std::make_pair(SceneTileResource{std::move(target)},bytes);
        },kind);
    if(resource)if(auto *contact=std::get_if<ContactTileResource>(&*resource))return *contact;
    return std::nullopt;
}
