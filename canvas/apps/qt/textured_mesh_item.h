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
        std::vector<std::shared_ptr<const Mesh>> meshes;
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
            if(changedView)for(auto &chunk:m_nodes)updateVisibility(chunk);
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
            updateVisibility(chunk);
        }
        if(changedView)for(size_t i=0;i<keep;++i)updateVisibility(m_nodes[i]);
        m_chunks=std::move(chunks);
    }
    size_t visibleChunks()const{
        return std::count_if(m_nodes.begin(),m_nodes.end(),[](const auto &chunk){return chunk.wrapper->opacity()>0.;});
    }
private:
    struct ChunkNode{
        QSGOpacityNode *wrapper;
        QSGGeometryNode *geometry;
        QRectF bounds;
        bool hasBounds;
    };
    void updateVisibility(ChunkNode &chunk){
        bool visible=true;
        if(m_cull&&chunk.hasBounds&&m_transform.isAffine()&&!m_viewport.isEmpty()){
            // A conservative logical-pixel margin covers raster rounding.
            const auto b=m_transform.mapRect(chunk.bounds).adjusted(-4.,-4.,4.,4.);
            if(std::isfinite(b.left())&&std::isfinite(b.top())&&std::isfinite(b.right())&&std::isfinite(b.bottom()))
                visible=b.intersects(m_viewport);
        }
        const qreal opacity=visible?1.:0.;
        if(chunk.wrapper->opacity()!=opacity)chunk.wrapper->setOpacity(opacity);
    }
    std::vector<ChunkNode> m_nodes;
    std::shared_ptr<const Chunks> m_chunks;
    QTransform m_transform;
    QRectF m_viewport;
    bool m_cull=true;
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
