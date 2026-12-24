#pragma once

// File decoding belongs to the platform adapter. The staged notebook is
// composed by the application and inserted media by the ordinary plugin.
#include <QFile>
#include <QFileInfo>
#include <QObject>
#include <QRegularExpression>
#include <QtNumeric>
#include <optional>
#include <QImageReader>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include "source_mime.h"
#include <QPainter>
#include <QTemporaryDir>
#include <QUrl>
#ifdef Q_OS_ANDROID
#include <QJniObject>
#else
#include <QPdfDocument>
#endif

namespace canvas_import {
inline constexpr qint64 maxSourceBytes=128*1024*1024;
inline constexpr qint64 maxPreviewBytes=256*1024*1024;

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

struct PdfRange {int first=-1,last=-1;};
inline std::optional<PdfRange> parsePdfRange(const QString &text){
    if(text.trimmed().isEmpty())return PdfRange{};
    const auto match=QRegularExpression(QStringLiteral(R"(^\s*([0-9]{1,9})(?:\s*[-–]\s*([0-9]{1,9}))?\s*$)")).match(text);
    if(!match.hasMatch())return std::nullopt;
    const auto first=match.captured(1).toInt();
    const auto last=match.captured(2).isEmpty()?first:match.captured(2).toInt();
    if(first<1||last<first||last-first>=64)return std::nullopt;
    return PdfRange{first-1,last-1};
}

inline bool pdfPreviews(const QString &source,const QTemporaryDir &scratch,PdfRange range,QJsonArray &pages,QString &error){
#ifdef Q_OS_ANDROID
    const auto result=QJniObject::callStaticObjectMethod("dev/phenix/canvas/qtpreview/PdfPreview","render",
        "(Ljava/lang/String;Ljava/lang/String;II)Ljava/lang/String;",
        QJniObject::fromString(source).object<jstring>(),QJniObject::fromString(scratch.path()).object<jstring>(),
        jint(range.first),jint(range.last));
    const auto response=QJsonDocument::fromJson(result.toString().toUtf8()).object();
    pages=response.value("pages").toArray();
    if(pages.isEmpty()){
        error=response.value("error").toString(QObject::tr("Cannot render the PDF."));return false;
    }
#else
    QPdfDocument pdf(nullptr);
    const auto opened=pdf.load(source);
    if(opened!=QPdfDocument::Error::None){
        error=opened==QPdfDocument::Error::IncorrectPassword?QObject::tr("Password-protected PDFs are not supported yet.")
            :QObject::tr("Cannot open the PDF.");
        return false;
    }
    const int first=range.first<0?0:range.first,last=range.last<0?pdf.pageCount()-1:range.last;
    if(first>last||last>=pdf.pageCount()){
        error=QObject::tr("The selected range is outside this PDF.");return false;
    }
    if(last-first>=64){error=QObject::tr("Select no more than 64 pages per import.");return false;}
    qint64 total=0;
    for(int i=first;i<=last;++i){
        const auto extent=pdf.pagePointSize(i);
        if(!qIsFinite(extent.width())||!qIsFinite(extent.height())||
           extent.width()<3.||extent.height()<3.||extent.width()>7500.||extent.height()>7500.){
            error=QObject::tr("Unsupported PDF page dimensions.");return false;
        }
        QSize pixels=(extent*2.).toSize();
        if(pixels.width()>2048||pixels.height()>2048)pixels.scale(2048,2048,Qt::KeepAspectRatio);
        pixels=pixels.expandedTo(QSize(1,1));
        const auto rendered=pdf.render(i,pixels);
        if(rendered.isNull()){error=QObject::tr("Cannot render a PDF page.");return false;}
        // Preserve the PDF's paper, independent of the app's dark mode.
        QImage sheet(pixels,QImage::Format_RGB32);
        if(sheet.isNull()){error=QObject::tr("Not enough memory to render the PDF page.");return false;}
        sheet.fill(Qt::white);
        {QPainter draw(&sheet);draw.drawImage(0,0,rendered);}
        const auto path=scratch.filePath(QStringLiteral("preview-%1.png").arg(i));
        if(!sheet.save(path,"PNG")){error=QObject::tr("Cannot stage a rendered PDF page.");return false;}
        total+=QFileInfo(path).size();
        if(total>maxPreviewBytes){error=QObject::tr("The PDF exceeds the rendered import size limit.");return false;}
        pages.append(QJsonObject{{"path",path},{"width",extent.width()},{"height",extent.height()},{"page",i}});
    }
#endif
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
