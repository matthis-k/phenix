#pragma once
#include <QQuickImageProvider>
#include <QSvgRenderer>
#include <QCache>
#include <QMutex>
#include <QMutexLocker>
#include <QJsonArray>
#include <QJsonDocument>
#include <QPainter>

// Static plugin-contributed vector assets, rasterized on first use only.
// A fixed 144px source supports a 36 logical pixel glyph at up to 4x DPR.
// Shared by every panel and delegate; never invokes the canvas renderer.
class ConstructionIconProvider final:public QQuickImageProvider {
public:
    ConstructionIconProvider():QQuickImageProvider(QQuickImageProvider::Image),cache(16*1024*1024){}
    QImage requestImage(const QString &id,QSize *size,const QSize &requestedSize) override {
        Q_UNUSED(requestedSize);
        QMutexLocker lock(&mutex);
        if(auto *hit=cache.object(id)){if(size)*size=hit->size();return *hit;}
        const auto descriptor=QJsonDocument::fromJson(QByteArray::fromBase64(id.toLatin1(),QByteArray::Base64UrlEncoding)).array();
        if(descriptor.size()!=4)return {};
        const auto path=descriptor[0].toString();
        const auto accent=descriptor[1].toString();
        const QColor ink(descriptor[2].toString()),accentInk(descriptor[3].toString());
        if(!ink.isValid()||!accentInk.isValid())return {};
        if(path.size()>8192||accent.size()>8192)return {};
        const auto svg=QStringLiteral("<svg xmlns='http://www.w3.org/2000/svg' width='144' height='144' viewBox='0 0 24 24'>"
            "<g fill='none' stroke-linecap='round' stroke-linejoin='round'>"
            "<path stroke='%3' stroke-width='1.7' d=\"%1\"/>"
            "<path stroke='%4' stroke-width='2.05' d=\"%2\"/>"
            "</g></svg>").arg(path.toHtmlEscaped(),accent.toHtmlEscaped(),ink.name(),accentInk.name());
        QSvgRenderer renderer(svg.toUtf8());
        if(!renderer.isValid())return {};
        QImage image(144,144,QImage::Format_ARGB32_Premultiplied);
        image.fill(Qt::transparent);
        {QPainter painter(&image);painter.setRenderHint(QPainter::Antialiasing);renderer.render(&painter);}
        if(size)*size=image.size();
        cache.insert(id,new QImage(image),int(image.sizeInBytes()));
        return image;
    }
private:
    QMutex mutex;
    QCache<QString,QImage> cache;
};
