#pragma once

// File decoding belongs to the platform adapter. The staged notebook is
// composed by the application and inserted media by the ordinary plugin.
#include <QFile>
#include <QFileInfo>
#include <QObject>
#include <QImageReader>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include "source_mime.h"
#include <QPainter>
#include <QTemporaryDir>
#include <QUrl>

namespace canvas_import {
inline constexpr qint64 maxSourceBytes=128*1024*1024;

inline bool copySource(const QUrl &url,const QString &path,QString &mime,QString &error){
    if(!url.isLocalFile()&&url.scheme()!=QStringLiteral("content")){
        error=QObject::tr("Choose a local file or a file from Android Files.");return false;
    }
    QFile input(url.isLocalFile()?url.toLocalFile():url.toString());
    QFile stage(path);
    if(!input.open(QIODevice::ReadOnly)||!stage.open(QIODevice::WriteOnly)){
        error=QObject::tr("Cannot read the selected file.");return false;
    }
    QByteArray chunk(65536,Qt::Uninitialized);
    qint64 total=0;
    for(;;){
        const auto count=input.read(chunk.data(),chunk.size());
        if(count<0){error=QObject::tr("Cannot read the selected file.");return false;}
        if(!count)break;
        if(!total)mime=canvas_source::inferMime(QByteArray::fromRawData(chunk.constData(),count));
        total+=count;
        if(total>maxSourceBytes){error=QObject::tr("The file exceeds the 128 MiB import limit.");return false;}
        if(stage.write(chunk.constData(),count)!=count){
            error=QObject::tr("Cannot stage the file. Check available storage.");return false;
        }
    }
    if(!total||!stage.flush()){error=QObject::tr("The file is empty or could not be staged.");return false;}
    return true;
}

inline QImage imagePreview(const QString &source,QString &error){
    QImageReader reader(source);
    reader.setAutoTransform(true);
    const auto original=reader.size();
    if(!original.isValid()||original.isEmpty()){
        error=QObject::tr("This image format is not supported on this device.");return {};
    }
    QSize scaled=original;
    if(scaled.width()>2048||scaled.height()>2048){
        scaled.scale(2048,2048,Qt::KeepAspectRatio);
        reader.setScaledSize(scaled.expandedTo(QSize(1,1)));
    }
    const auto image=reader.read();
    if(image.isNull())error=QObject::tr("Cannot decode the image.");
    return image;
}
}
