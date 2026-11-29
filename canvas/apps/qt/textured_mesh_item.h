#pragma once
#include "canvas_app.h"
#include <QQuickItem>
#include <QSGGeometryNode>
#include <QSGTransformNode>
#include <QMatrix4x4>
#include <memory>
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
        // The material interprets vertices and endpoints in the same local
        // coordinate system. Qt must not pretransform only the positions.
        setFlag(RequiresFullMatrix,true);
    }
    QSGMaterialType *type() const override{static QSGMaterialType type;return &type;}
    QSGMaterialShader *createShader(QSGRendererInterface::RenderMode) const override{return new TexturedMeshShader;}
};
// A scene-owned mesh node retains the upload when only its transform changes.
class TexturedContactNode final : public QSGTransformNode {
public:
    using Mesh=QVector<CanvasTexturedVertex>;
    void sync(std::shared_ptr<const Mesh> mesh,const QTransform &transform){
        setMatrix(QMatrix4x4(transform));
        if(mesh==m_mesh)return;
        m_mesh=std::move(mesh);
        if(!m_node){
            static const QSGGeometry::Attribute attributes[]={
                QSGGeometry::Attribute::create(0,2,QSGGeometry::FloatType,true),
                QSGGeometry::Attribute::create(1,4,QSGGeometry::FloatType),
                QSGGeometry::Attribute::create(2,4,QSGGeometry::FloatType),
                QSGGeometry::Attribute::create(3,4,QSGGeometry::FloatType),
                QSGGeometry::Attribute::create(4,4,QSGGeometry::FloatType),
                QSGGeometry::Attribute::create(5,4,QSGGeometry::FloatType)
            };
            static const QSGGeometry::AttributeSet layout={6,sizeof(CanvasTexturedVertex),attributes};
            m_node=new QSGGeometryNode;
            m_node->setGeometry(new QSGGeometry(layout,0));
            m_node->setFlag(QSGNode::OwnsGeometry);
            m_node->setMaterial(new TexturedMeshMaterial);
            m_node->setFlag(QSGNode::OwnsMaterial);
            m_node->geometry()->setDrawingMode(QSGGeometry::DrawTriangles);
            appendChildNode(m_node);
        }
        m_node->geometry()->allocate(int(m_mesh->size()));
        if(!m_mesh->isEmpty())std::memcpy(m_node->geometry()->vertexData(),m_mesh->constData(),size_t(m_mesh->size())*sizeof(CanvasTexturedVertex));
        m_node->markDirty(QSGNode::DirtyGeometry);
    }
private:
    QSGGeometryNode *m_node=nullptr;
    std::shared_ptr<const Mesh> m_mesh;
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
            QSGGeometry::Attribute::create(1,4,QSGGeometry::FloatType),
            QSGGeometry::Attribute::create(2,4,QSGGeometry::FloatType),
            QSGGeometry::Attribute::create(3,4,QSGGeometry::FloatType),
            QSGGeometry::Attribute::create(4,4,QSGGeometry::FloatType),
            QSGGeometry::Attribute::create(5,4,QSGGeometry::FloatType)
        };
        static const QSGGeometry::AttributeSet layout={6,sizeof(CanvasTexturedVertex),attributes};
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
