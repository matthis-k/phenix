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
    struct Mesh{
        QVector<CanvasTexturedVertex> vertices;
        QVector<uint16_t> indices;
        bool isEmpty() const{return indices.isEmpty();}
    };
    struct Chunks{
        size_t contacts=0;
        std::vector<std::shared_ptr<const Mesh>> meshes;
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
        size_t keep=0;
        if(m_chunks)while(keep<m_chunks->meshes.size()&&keep<chunks->meshes.size()&&m_chunks->meshes[keep]==chunks->meshes[keep])++keep;
        while(m_nodes.size()>chunks->meshes.size()){
            auto *node=m_nodes.back();removeChildNode(node);delete node;m_nodes.pop_back();
        }
        for(size_t i=keep;i<chunks->meshes.size();++i){
            const auto &mesh=*chunks->meshes[i];
            QSGGeometryNode *node=nullptr;
            if(i<m_nodes.size()){
                // The live suffix usually changes on every input frame;
                // preserve the node/material and resize only when needed.
                node=m_nodes[i];
                if(node->geometry()->vertexCount()!=int(mesh.vertices.size())||node->geometry()->indexCount()!=int(mesh.indices.size()))
                    node->geometry()->allocate(int(mesh.vertices.size()),int(mesh.indices.size()));
            }else{
                node=new QSGGeometryNode;
                node->setGeometry(new QSGGeometry(layout,int(mesh.vertices.size()),int(mesh.indices.size()),QSGGeometry::UnsignedShortType));
                node->setFlag(QSGNode::OwnsGeometry);
                node->setMaterial(new TexturedMeshMaterial);
                node->setFlag(QSGNode::OwnsMaterial);
                node->geometry()->setDrawingMode(QSGGeometry::DrawTriangles);
                node->geometry()->setVertexDataPattern(QSGGeometry::StaticPattern);
                node->geometry()->setIndexDataPattern(QSGGeometry::StaticPattern);
                appendChildNode(node);m_nodes.push_back(node);
            }
            if(!mesh.vertices.isEmpty())std::memcpy(node->geometry()->vertexData(),mesh.vertices.constData(),size_t(mesh.vertices.size())*sizeof(CanvasTexturedVertex));
            if(!mesh.indices.isEmpty())std::memcpy(node->geometry()->indexData(),mesh.indices.constData(),size_t(mesh.indices.size())*sizeof(uint16_t));
            node->geometry()->markVertexDataDirty();
            node->geometry()->markIndexDataDirty();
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
