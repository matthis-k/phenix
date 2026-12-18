#pragma once

#include <QFile>
#include <QImage>
#include <QPageLayout>
#include <QPageSize>
#include <QPainter>
#include <QPdfWriter>
#include <QSaveFile>
#include <QTemporaryFile>
#include <QUrl>

namespace canvas_page_export {
enum class Format { Png, Jpeg, Pdf };

inline bool matchesExtension(const QString &suffix,Format format){
    const auto ext=suffix.toLower();
    switch(format){
    case Format::Png:return ext=="png";
    case Format::Jpeg:return ext=="jpg"||ext=="jpeg";
    case Format::Pdf:return ext=="pdf";
    }
    return false;
}

// Stage content-provider exports so a failed render never truncates the
// chosen destination. Android providers need not expose an atomic rename.
template<class Write>
bool toDestination(const QUrl &url,Write write){
    if(url.isLocalFile()){
        QSaveFile file(url.toLocalFile());
        return file.open(QIODevice::WriteOnly)&&write(file)&&file.commit();
    }
#ifdef Q_OS_ANDROID
    if(url.scheme()=="content"){
        QTemporaryFile encoded;
        if(!encoded.open()||!write(encoded)||!encoded.flush()||
           encoded.error()!=QFileDevice::NoError||!encoded.seek(0))return false;
        QFile file(url.toString());
        if(!file.open(QIODevice::WriteOnly|QIODevice::Truncate))return false;
        QByteArray bytes(256*1024,Qt::Uninitialized);
        for(;;){
            const auto count=encoded.read(bytes.data(),bytes.size());
            if(count<0)return false;
            if(count==0)break;
            if(file.write(bytes.constData(),count)!=count)return false;
        }
        return file.flush();
    }
#endif
    return false;
}

inline bool writeImage(QIODevice &file,const QImage &image,Format format){
    if(image.isNull())return false;
    if(format==Format::Png)return image.save(&file,"PNG");
    if(format!=Format::Jpeg)return false;
    QImage opaque(image.size(),QImage::Format_RGB32);
    if(opaque.isNull())return false;
    opaque.fill(Qt::white);
    QPainter painter(&opaque);
    painter.drawImage(0,0,image);
    return painter.end()&&opaque.save(&file,"JPEG",92);
}

// Each source page is rasterized by the normal renderer, including ink
// coverage and graphite. Fixed sheets keep physical size. Infinite pages
// and explicitly framed regions fit on an oriented A4 sheet, uncropped.
template<class Render>
bool writePdf(QIODevice &file,qsizetype count,const QString &title,Render render){
    QPdfWriter writer(&file);
    writer.setCreator("Phenix Canvas");
    writer.setTitle(title);
    writer.setResolution(150);
    QPainter painter;
    for(qsizetype i=0;i<count;++i){
        QSizeF millimetres;
        const QImage image=render(i,millimetres);
        if(image.isNull())return false;
        const bool fit=millimetres.isEmpty();
        if(fit)millimetres=image.width()>image.height()?QSizeF(297,210):QSizeF(210,297);
        QPageLayout layout(QPageSize(millimetres,QPageSize::Millimeter,{},QPageSize::ExactMatch),
                           QPageLayout::Portrait,QMarginsF{},QPageLayout::Millimeter);
        layout.setMode(QPageLayout::FullPageMode);
        if(!writer.setPageLayout(layout))return false;
        if(i==0){if(!painter.begin(&writer))return false;}
        else if(!writer.newPage())return false;
        painter.setRenderHint(QPainter::SmoothPixmapTransform);
        QRectF target(layout.fullRectPixels(writer.resolution()));
        painter.fillRect(target,Qt::white);
        if(fit){
            constexpr double marginMm=8.;
            const double margin=marginMm*writer.resolution()/25.4;
            target.adjust(margin,margin,-margin,-margin);
            const auto size=QSizeF(image.size()).scaled(target.size(),Qt::KeepAspectRatio);
            target=QRectF(target.center()-QPointF(size.width()/2.,size.height()/2.),size);
        }
        // Exports without paper are still readable in a normal PDF viewer
        // or on white printer stock. Transparent PNG is the alpha format.
        painter.drawImage(target,image,QRectF(image.rect()));
    }
    return count>0&&painter.end();
}
}  // namespace canvas_export
