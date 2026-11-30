#pragma once
#include "canvas_app.h"
#include <QQuickItem>
#include <QSGGeometryNode>
#include <QSGTransformNode>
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
    void sync(std::shared_ptr<const Chunks> chunks,const QTransform &transform){
        setMatrix(QMatrix4x4(transform));
        if(chunks==m_chunks)return;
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
            auto *node=m_nodes.back();removeChildNode(node);delete node;m_nodes.pop_back();
        }
        for(size_t i=keep;i<chunks->meshes.size();++i){
            const auto mesh=canvas_contact_chunk_view(chunks->meshes[i].get());
            QSGGeometryNode *node=nullptr;
            bool allocated=true;
            if(i<m_nodes.size()){
                // The live suffix usually changes on every input frame;
                // preserve the node/material and resize only when needed.
                node=m_nodes[i];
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
                appendChildNode(node);m_nodes.push_back(node);
            }
            if(mesh.vertex_count)std::memcpy(node->geometry()->vertexData(),mesh.vertices,mesh.vertex_count*sizeof(CanvasTexturedVertex));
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
        }
        m_chunks=std::move(chunks);
    }
private:
    std::vector<QSGGeometryNode*> m_nodes;
    std::shared_ptr<const Chunks> m_chunks;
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
