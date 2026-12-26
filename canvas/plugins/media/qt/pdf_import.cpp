#include "media_frame_runtime.h"
#include <QRegularExpression>
#include <QtNumeric>
#ifdef Q_OS_ANDROID
#include <QJniObject>
#else
#include <QPdfDocument>
#endif

// Turn a PDF into notebook pages, or into one infinite page with a grid.
extern "C" char *phenix_media_stage_pdf_notebook(const char *path,const char *input_json);

namespace {
constexpr qint64 maxPreviewBytes=256*1024*1024;
QString tr(const char *text){return MediaFrameRuntime::tr(text);}

struct PdfRange {int first=-1,last=-1;};
std::optional<PdfRange> parsePdfRange(const QString &text){
    if(text.trimmed().isEmpty())return PdfRange{};
    const auto match=QRegularExpression(QStringLiteral(R"(^\s*([0-9]{1,9})(?:\s*[-–]\s*([0-9]{1,9}))?\s*$)")).match(text);
    if(!match.hasMatch())return std::nullopt;
    const auto first=match.captured(1).toInt();
    const auto last=match.captured(2).isEmpty()?first:match.captured(2).toInt();
    if(first<1||last<first||last-first>=64)return std::nullopt;
    return PdfRange{first-1,last-1};
}

bool pdfPreviews(const QString &source,const QTemporaryDir &scratch,PdfRange range,QJsonArray &pages,QString &error){
#ifdef Q_OS_ANDROID
    const auto result=QJniObject::callStaticObjectMethod("dev/phenix/canvas/qtpreview/PdfPreview","render",
        "(Ljava/lang/String;Ljava/lang/String;II)Ljava/lang/String;",
        QJniObject::fromString(source).object<jstring>(),QJniObject::fromString(scratch.path()).object<jstring>(),
        jint(range.first),jint(range.last));
    const auto response=QJsonDocument::fromJson(result.toString().toUtf8()).object();
    pages=response.value("pages").toArray();
    if(pages.isEmpty()){
        error=response.value("error").toString(tr("Cannot render the PDF."));return false;
    }
#else
    QPdfDocument pdf(nullptr);
    const auto opened=pdf.load(source);
    if(opened!=QPdfDocument::Error::None){
        error=opened==QPdfDocument::Error::IncorrectPassword?tr("Password-protected PDFs are not supported yet.")
            :tr("Cannot open the PDF.");
        return false;
    }
    const int first=range.first<0?0:range.first,last=range.last<0?pdf.pageCount()-1:range.last;
    if(first>last||last>=pdf.pageCount()){
        error=tr("The selected range is outside this PDF.");return false;
    }
    if(last-first>=64){error=tr("Select no more than 64 pages per import.");return false;}
    qint64 total=0;
    for(int i=first;i<=last;++i){
        const auto extent=pdf.pagePointSize(i);
        if(!qIsFinite(extent.width())||!qIsFinite(extent.height())||
           extent.width()<3.||extent.height()<3.||extent.width()>7500.||extent.height()>7500.){
            error=tr("Unsupported PDF page dimensions.");return false;
        }
        QSize pixels=(extent*2.).toSize();
        if(pixels.width()>2048||pixels.height()>2048)pixels.scale(2048,2048,Qt::KeepAspectRatio);
        pixels=pixels.expandedTo(QSize(1,1));
        const auto rendered=pdf.render(i,pixels);
        if(rendered.isNull()){error=tr("Cannot render a PDF page.");return false;}
        // Preserve the PDF's paper, independent of the app's dark mode.
        QImage sheet(pixels,QImage::Format_RGB32);
        if(sheet.isNull()){error=tr("Not enough memory to render the PDF page.");return false;}
        sheet.fill(Qt::white);
        {QPainter draw(&sheet);draw.drawImage(0,0,rendered);}
        const auto path=scratch.filePath(QStringLiteral("preview-%1.png").arg(i));
        if(!sheet.save(path,"PNG")){error=tr("Cannot stage a rendered PDF page.");return false;}
        total+=QFileInfo(path).size();
        if(total>maxPreviewBytes){error=tr("The PDF exceeds the rendered import size limit.");return false;}
        pages.append(QJsonObject{{"path",path},{"width",extent.width()},{"height",extent.height()},{"page",i}});
    }
#endif
    return true;
}
}

bool MediaFrameRuntime::importPdf(const QUrl &url,bool grid,const QString &pages,int columns,bool intoCurrent) {
    if(busy())return false;
    const auto range=parsePdfRange(pages);
    if(!range)return fail(tr("Enter one page or a range of up to 64 pages, such as 4 or 2–8."));
    if(grid&&(columns<1||columns>6))return fail(tr("Choose 1–6 grid columns."));
    return m_surface->importNotebook(url,tr("Imported PDF"),
        [range=*range,grid,columns](const QString &source,const QString &mime,const QTemporaryDir &scratch,const QString &target)->QString{
            if(mime!="application/pdf")return tr("Select a PDF file.");
            QJsonArray previews;
            QString error;
            if(!pdfPreviews(source,scratch,range,previews,error))return error;
            const auto input=canvas_detail::json(QJsonObject{{"source",source},{"pages",previews},
                {"grid_columns",grid?QJsonValue(columns):QJsonValue(QJsonValue::Null)}});
            if(char *reason=phenix_media_stage_pdf_notebook(target.toUtf8().constData(),input.constData())){
                error=QString::fromUtf8(reason);canvas_free_string(reason);
            }
            return error;
        },grid,intoCurrent);
}
