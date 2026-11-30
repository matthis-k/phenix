#pragma once
// Native render-thread resource, independent of plugin semantics.
// The caller owns target identity, checkpoint publication, and the
// direct mesh fallback. Record at most one update per frame before the
// main scene render pass. No CPU rasterization or texture upload.
#include "canvas_app.h"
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
        // Initial integration uses a bounded expanded upload for only
        // newly accumulated chunks. Indexed multi-draw can follow.
        constexpr size_t maxBytes=16u*1024u*1024u;
        constexpr size_t maxVertices=maxBytes/sizeof(CanvasTexturedVertex);
        size_t count=0;
        for(const auto &chunk:chunks){
            if(chunk.index_count>maxVertices-count)return false;
            if(chunk.index_count&&(!chunk.indices||!chunk.vertices))return false;
            count+=chunk.index_count;
            for(size_t i=0;i<chunk.index_count;++i)if(chunk.indices[i]>=chunk.vertex_count)return false;
        }
        if(!clear&&!count)return true;
        std::vector<CanvasTexturedVertex> vertices;
        vertices.reserve(count);
        for(const auto &chunk:chunks)for(size_t i=0;i<chunk.index_count;++i)vertices.push_back(chunk.vertices[chunk.indices[i]]);
        const auto bytes=count*sizeof(CanvasTexturedVertex);
        if(bytes&&(!m_vertices||size_t(m_vertices->size())<bytes)){
            // Keep the previous resource on allocation failure.
            auto next=std::unique_ptr<QRhiBuffer>(m_rhi->newBuffer(QRhiBuffer::Dynamic,QRhiBuffer::VertexBuffer,int(bytes)));
            if(!next->create())return false;
            m_vertices=std::move(next);
        }
        auto *updates=m_rhi->nextResourceUpdateBatch();
        float uniforms[20]={};
        std::memcpy(uniforms,matrix.constData(),64);uniforms[16]=1.f;
        updates->updateDynamicBuffer(m_uniform.get(),0,sizeof(uniforms),uniforms);
        if(bytes)updates->updateDynamicBuffer(m_vertices.get(),0,int(bytes),vertices.data());
        cb->beginPass(clear?m_clear.get():m_load.get(),QColor(0,0,0,0),{1.f,0},updates);
        if(count){
            cb->setGraphicsPipeline(clear?m_clearPipeline.get():m_loadPipeline.get());
            cb->setViewport(QRhiViewport(0,0,float(m_size.width()),float(m_size.height())));
            cb->setShaderResources(m_bindings.get());
            const QRhiCommandBuffer::VertexInput binding(m_vertices.get(),0);
            cb->setVertexInput(0,1,&binding);
            cb->draw(quint32(count));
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
    std::unique_ptr<QRhiBuffer> m_uniform,m_vertices;
    std::unique_ptr<QRhiShaderResourceBindings> m_bindings;
    std::unique_ptr<QRhiGraphicsPipeline> m_clearPipeline,m_loadPipeline;
};
