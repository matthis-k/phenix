#include "canvas_item.h"

#include <iterator>
#include <QUuid>
#include "notebook_provider.h"

extern "C" char *phenix_media_stage_pdf_notebook(const char *path,const char *input_json);
// Native file-provider, thumbnail and export jobs. Each worker uses a
// staged source or immutable page snapshot; only the UI publishes results.

namespace {
QString providerFileName(const QUrl &url) {
    return url.isLocalFile()?url.toLocalFile():url.toString();
}

bool acceptsFileMime(const QVariantMap &tool,const QString &mime) {
    // The Rust JSON catalog arrives as a QVariantList, not a QStringList.
    for(const auto &candidate:tool.value("file_input").toList())
        if(candidate.toString()==mime)return true;
    return false;
}
bool copyNotebookBytes(QFile &source,QIODevice &output,const std::atomic_bool &stopping) {
    QByteArray bytes(256*1024,Qt::Uninitialized);
    while(!stopping.load(std::memory_order_relaxed)){
        const auto count=source.read(bytes.data(),bytes.size());
        if(count==0)return true;
        if(count<0||output.write(bytes.constData(),count)!=count)return false;
    }
    return false;
}

bool stageNotebook(const QString &snapshot, bool &recovery) {
    const auto path = snapshot.toUtf8();
    if (!recovery && canvas_export_notebook(path.constData())) return true;
    recovery = true;
    return canvas_recover_notebook(path.constData());
}

bool publishNotebook(const QString &snapshot, const QUrl &destination, const std::atomic_bool &stopping) {
    QFile staged(snapshot);
    if (stopping.load() || !staged.open(QIODevice::ReadOnly) || staged.size() <= 0) return false;
    if (destination.isLocalFile()) {
        QSaveFile target(destination.toLocalFile());
        return target.open(QIODevice::WriteOnly) && copyNotebookBytes(staged, target, stopping) && target.commit();
    }
    if (destination.scheme() != QStringLiteral("content")) return false;
    const auto openProvider = [&](QIODevice::OpenMode mode) {
        auto file = std::make_unique<QFile>(providerFileName(destination));
        if (!file->open(mode)) file.reset();
        return file;
    };
    return canvas_notebook::publishNew(staged, openProvider, stopping);
}
}

bool CanvasItem::beginNotebookCopy(bool recovery) {
    if (!m_open || m_pageExportBusy || m_fileImportBusy || m_drawing || m_navigating ||
        m_tablet || m_diagnosticRecording) return false;
    emit inlineEditCommitRequested();
    if (m_inlineInputExclusion && m_inlineInputExclusion->isVisible()) return false;
    if (!recovery) savePageView();
    if (!m_error.isEmpty()) { m_error.clear(); emit errorChanged(); }
    m_pageExportBusy = true;
    emit pageExportBusyChanged();
    return true;
}

void CanvasItem::finishNotebookCopy(bool ok, const QUrl &destination, bool recovery,
                                    std::optional<quint64> revision, bool canceled) {
    m_pageExportBusy = false;
    emit pageExportBusyChanged();
    if (!ok && !canceled)
        fail(tr("Could not save or verify the notebook copy. Choose a new, empty file and retry."));
    if (ok) qInfo("Canvas notebook copy verified");
    // A restarted Android process may have opened a different notebook.
    // Publishing the staged file cannot mark that editor saved or close it.
    const bool current = revision && *revision == m_saveRevision;
    if (ok && current) {
        if (recovery) setNotebookStatus(tr("Separate copy saved. Check the original notebook."));
        else reportSaveSuccess();
    }
    if (ok && recovery && !current) fail(tr("The copy was saved. Newer edits are still open."));
    emit notebookCopyFinished(ok && (!recovery || current), destination);
}

bool CanvasItem::saveNotebookCopy(const QUrl &destination, bool recovery) {
    if (!destination.isLocalFile() && destination.scheme() != QStringLiteral("content"))
        return fail(tr("Choose where to save the notebook copy."));
    if (destination.isLocalFile()) {
        const QFileInfo target(destination.toLocalFile()), source(m_notebookPath);
        if (target.suffix().compare("canvas", Qt::CaseInsensitive) != 0 ||
            target.absoluteFilePath() == source.absoluteFilePath() ||
            (target.exists() && target.canonicalFilePath() == source.canonicalFilePath()))
            return fail(tr("Choose a different .canvas file for the copy."));
    }
    if (!beginNotebookCopy(recovery)) return false;
    m_pageWorkers.start([this, destination, recovery, revision = m_saveRevision]() mutable {
        QTemporaryDir staging;
        const auto snapshot = staging.filePath("notebook.canvas");
        const bool ok = !m_pageStopping.load() && staging.isValid() && stageNotebook(snapshot, recovery)
            && publishNotebook(snapshot, destination, m_pageStopping);
        QMetaObject::invokeMethod(this, [this, ok, destination, recovery, revision] {
            finishNotebookCopy(ok, destination, recovery, revision);
        }, Qt::QueuedConnection);
    });
    return true;
}

#ifdef Q_OS_ANDROID
namespace {
QString copyDirectory() {
    const QJniObject context = QNativeInterface::QAndroidApplication::context();
    if (!context.isValid()) return {};
    const auto root = context.callObjectMethod("getNoBackupFilesDir", "()Ljava/io/File;");
    if (!root.isValid()) return {};
    return root.callObjectMethod("getAbsolutePath", "()Ljava/lang/String;").toString() + "/notebook-copies";
}
}

bool CanvasItem::chooseNotebookCopy(bool recovery) {
    if (!beginNotebookCopy(recovery)) return false;
    m_copyToken = QUuid::createUuid().toString(QUuid::WithoutBraces);
    m_copyRevision = m_saveRevision;
    m_pageWorkers.start([this, token = m_copyToken, recovery]() mutable {
        const auto folder = copyDirectory();
        bool staged = false;
        if (!folder.isEmpty() && QDir().mkpath(folder) && !m_pageStopping.load()) {
            // Only one picker is active. Remove copies abandoned with an earlier task.
            QDir dir(folder);
            for (const auto &name : dir.entryList({"*.canvas"}, QDir::Files)) dir.remove(name);
            staged = stageNotebook(dir.filePath(token + ".canvas"), recovery);
        }
        QMetaObject::invokeMethod(this, [this, token, recovery, staged] {
            m_copyRecovery = recovery;
            const auto context = QNativeInterface::QAndroidApplication::context();
            if (!staged || !QJniObject::callStaticMethod<jboolean>(
                    "dev/phenix/canvas/qtpreview/NotebookCopyPicker", "launch",
                    "(Landroid/content/Context;Ljava/lang/String;)Z", context.object<jobject>(),
                    QJniObject::fromString(token).object<jstring>()))
                resumeNotebookCopy(token, {});
        }, Qt::QueuedConnection);
    });
    return true;
}

void CanvasItem::resumeNotebookCopy(const QString &token, const QString &uri) {
    if (QUuid(token).isNull() || QUuid(token).toString(QUuid::WithoutBraces) != token) return;
    if (!m_copyToken.isEmpty() && token != m_copyToken) return;
    const bool restored = m_copyToken.isEmpty();
    const auto revision = restored ? std::nullopt : std::optional<quint64>(m_copyRevision);
    const bool recovery = !restored && m_copyRecovery;
    if (restored) {
        m_pageExportBusy = true;
        emit pageExportBusyChanged();
    }
    m_copyToken.clear();
    const QUrl destination(uri);
    const bool canceled = !uri.isNull() && uri.isEmpty();
    m_pageWorkers.start([this, token, destination, recovery, revision, canceled] {
        const auto folder = copyDirectory();
        bool ok = false;
        if (!folder.isEmpty()) {
            const auto snapshot = QDir(folder).filePath(token + ".canvas");
            if (destination.scheme() == QStringLiteral("content"))
                ok = publishNotebook(snapshot, destination, m_pageStopping);
            QFile::remove(snapshot);
        }
        QMetaObject::invokeMethod(this, [this, ok, destination, recovery, revision, canceled] {
            finishNotebookCopy(ok, destination, recovery, revision, canceled);
        }, Qt::QueuedConnection);
    });
}
#endif

bool CanvasItem::openNotebookFile(const QUrl &url,bool importAsCopy) {
    if(url.isLocalFile()&&!importAsCopy)return openRecentNotebook(url);
    if((!url.isLocalFile()&&url.scheme()!=QStringLiteral("content"))||m_pageExportBusy||
       m_fileImportBusy||m_drawing||m_navigating||m_tablet||m_diagnosticRecording)return false;
    const auto folder=QFileInfo(defaultNotebookPath()).absolutePath()+"/notebooks";
    if(!QDir().mkpath(folder))return fail(tr("Could not create the notebooks folder."));
    if(!m_error.isEmpty()){m_error.clear();emit errorChanged();}
    auto label=QFileInfo(url.fileName(QUrl::FullyDecoded)).completeBaseName().left(64);
    label.replace(QRegularExpression(QStringLiteral(R"([^\p{L}\p{N} _.-])")),QStringLiteral("-"));
    label=label.trimmed();
    if(label.isEmpty()||label.startsWith('.'))label=tr("Imported notebook");
    const auto generation=m_notebookGeneration;
    m_fileImportBusy=true;emit fileImportBusyChanged();
    m_pageWorkers.start([this,url,folder,label,generation]{
        const QString path=[&]() -> QString {
            QTemporaryDir staging(folder+"/.incoming-XXXXXX");
            if(!staging.isValid())return {};
            const auto snapshot=staging.filePath("notebook.canvas");
            {
                QFile source(providerFileName(url)),target(snapshot);
                if(!source.open(QIODevice::ReadOnly)||!target.open(QIODevice::WriteOnly)||
                   !copyNotebookBytes(source,target,m_pageStopping)||!target.flush())return {};
            }
            if(m_pageStopping.load(std::memory_order_relaxed)||
               !canvas_notebook_check_open(snapshot.toUtf8().constData()))return {};
            for(int i=1;i<=100;++i){
                const auto name=i==1?label:label+QStringLiteral(" (%1)").arg(i);
                const auto destination=QDir(folder).filePath(name+".canvas");
                if(QFile::rename(snapshot,destination))return destination;
                if(!QFileInfo::exists(destination))return {};
            }
            return {};
        }();
        QMetaObject::invokeMethod(this,[this,path,generation]{
            m_fileImportBusy=false;emit fileImportBusyChanged();
            if(path.isEmpty()){
                fail(tr("Could not import the notebook copy. Choose an intact .canvas file."));
                emit fileImportFinished(false,QString());return;
            }
            // Never interrupt a gesture or switch away from a notebook the
            // person opened while the provider file was being copied.
            if(generation==m_notebookGeneration&&!m_drawing&&!m_navigating&&!m_tablet&&!m_diagnosticRecording){
                if(!open(QUrl::fromLocalFile(path))){
                    emit fileImportFinished(false,QString());return;
                }
            }else rememberNotebook(path);
            emit fileImportFinished(true,QFileInfo(path).completeBaseName());
        },Qt::QueuedConnection);
    });
    return true;
}

QStringList CanvasItem::imageImportFilters() const {
    QStringList patterns;
    for(const auto &format:QImageReader::supportedImageFormats())patterns.append("*."+QString::fromLatin1(format));
    return {tr("Images (%1)").arg(patterns.join(' ')),tr("All files (*)")};
}

bool CanvasItem::importFile(const QString &id,const QUrl &url) {
    return importFileAt(id,url,std::nullopt);
}

bool CanvasItem::importFileAt(const QString &id,const QUrl &url,std::optional<QPointF> anchor) {
    if(!m_open||url.isEmpty()||m_fileImportBusy||m_pageExportBusy||m_drawing||m_navigating)return false;
    const auto importer=std::find_if(m_tools.cbegin(),m_tools.cend(),[&](const auto &entry){
        const auto tool=entry.toMap();
        return tool.value("id").toString()==id&&!tool.value("file_input").toList().isEmpty();
    });
    if(importer==m_tools.cend())return fail(tr("Import tool is not enabled."));
    if(m_diagnosticRecording)return fail(tr("Stop diagnostic recording before importing files."));
    if(acceptsFileMime(importer->toMap(),QStringLiteral("application/pdf")))
        return startPdfImport(url,false,QString(),3,false,id);
    QTemporaryDir scratch;
    if(!scratch.isValid())return fail(tr("Cannot create the import workspace."));
    const auto source=scratch.filePath("source");
    QString mime,error;
    if(!canvas_import::copySource(url,source,mime,error))return fail(error);
    if(!mime.startsWith("image/"))return fail(tr("Select an image file."));
    const auto image=canvas_import::imagePreview(source,error);
    if(image.isNull())return fail(error);
    const auto preview=scratch.filePath("preview.png");
    if(!image.save(preview,"PNG"))return fail(tr("Cannot stage an image preview."));
    const auto view=viewTransform(m_view);
    const auto inverse=view.inverted();
    const auto viewCenter=QPointF(width()/2.,height()/2.);
    const auto visible=inverse.mapRect(boundingRect());
    const QSizeF room=m_sheet.isEmpty()?visible.size()*0.72:m_sheet.size()*0.82;
    QSizeF extent(image.size());
    if(extent.width()>room.width()||extent.height()>room.height())extent.scale(room,Qt::KeepAspectRatio);
    const auto center=anchor ? inverse.map(*anchor) : (m_sheet.isEmpty() ? inverse.map(viewCenter) : m_sheet.center());
    const auto origin=view.map(center-QPointF(extent.width()/2.,extent.height()/2.));
    const QJsonArray previews{QJsonObject{{"path",preview},{"width",qMax(1.,extent.width())},{"height",qMax(1.,extent.height())},{"page",QJsonValue(QJsonValue::Null)}}};
    return action(id,QJsonObject{{"source",source},{"mime",mime},{"previews",previews},
        {"origin",QJsonObject{{"x",origin.x()},{"y",origin.y()}}},{"place_here",anchor.has_value()}}.toVariantMap());
}

bool CanvasItem::startPdfImport(const QUrl &url,bool grid,const QString &pages,int columns,bool intoCurrent,const QString &toolId) {
    if(!m_open||url.isEmpty()||m_fileImportBusy||m_pageExportBusy||m_drawing||m_navigating||m_diagnosticRecording)return false;
    const auto range=canvas_import::parsePdfRange(pages);
    if(!range)return fail(tr("Enter one page or a range of up to 64 pages, such as 4 or 2–8."));
    if(grid&&(columns<1||columns>6))return fail(tr("Choose 1–6 grid columns."));
    const auto canImportPdf=[&](const QVariant &entry){
        const auto tool=entry.toMap();
        return acceptsFileMime(tool,QStringLiteral("application/pdf"))&&
            (toolId.isEmpty()||tool.value("id").toString()==toolId);
    };
    const auto importer=std::find_if(m_tools.cbegin(),m_tools.cend(),canImportPdf);
    if(importer==m_tools.cend())return fail(tr("PDF import tool is not enabled."));
    if(toolId.isEmpty()&&std::find_if(std::next(importer),m_tools.cend(),canImportPdf)!=m_tools.cend())
        return fail(tr("Choose a PDF import tool."));
    return importPdfNotebook(url,grid,*range,columns,intoCurrent,importer->toMap().value("id").toString());
}

QString CanvasItem::pagePreview(const QString &id) {
    const auto key=pagePreviewKey(id);
    if(const auto *found=m_pagePreviews.object(key))return *found;
    if(m_pagePreviewPending.contains(key)||m_pagePreviewPending.size()>=24)return {};
    auto snapshot=pageOutput(id);
    if(!snapshot)return {};
    m_pagePreviewPending.insert(key);
    const auto fallback=devicePaperColor();
    m_pageWorkers.start([this,snapshot,key,id,fallback]{
        if(m_pageStopping.load(std::memory_order_relaxed))return;
        QString result;
        try{
            const auto image=renderPage(snapshot.get(),fallback,184,{},true);
            QByteArray bytes;QBuffer buffer(&bytes);
            if(!image.isNull()&&buffer.open(QIODevice::WriteOnly)&&image.save(&buffer,"PNG"))
                result="data:image/png;base64,"+QString::fromLatin1(bytes.toBase64());
        }catch(...){qWarning("Page thumbnail render failed");}
        QMetaObject::invokeMethod(this,[this,key,id,result]{
            m_pagePreviewPending.remove(key);
            if(key!=pagePreviewKey(id))return;
            m_pagePreviews.insert(key,new QString(result),std::max(1,int(result.size()*2)));
            emit pagePreviewReady(id,result);
        },Qt::QueuedConnection);
    },-1);
    return {};
}

QRectF CanvasItem::exportPlane(qreal x1,qreal y1,qreal x2,qreal y2)const {
    bool ok=false;
    const auto inverse=viewTransform(m_view).inverted(&ok);
    if(!ok)return {};
    const auto region=inverse.mapRect(QRectF(QPointF(x1,y1),QPointF(x2,y2)).normalized());
    return region;
}

bool CanvasItem::exportPages(const QUrl &url,const QString &kind,const QStringList &ids,
                                 const QRectF &region,bool paper) {
    using canvas_page_export::Format;
    if(!m_open||m_pageExportBusy||m_drawing||m_navigating||m_diagnosticRecording)return false;
    Format format;
    if(kind=="png")format=Format::Png;
    else if(kind=="jpeg")format=Format::Jpeg;
    else if(kind=="pdf")format=Format::Pdf;
    else return fail(tr("Unsupported export format."));
    if(!url.isLocalFile() && url.scheme()!="content")return fail(tr("Choose a destination for the export."));
    if(url.isLocalFile()){
        const QFileInfo target(url.toLocalFile());
        const QFileInfo notebook(m_notebookPath);
        if(!canvas_page_export::matchesExtension(target.suffix(),format)||
           target.absoluteFilePath()==notebook.absoluteFilePath()||
           (target.exists()&&target.canonicalFilePath()==notebook.canonicalFilePath()))
            return fail(tr("Choose an export filename with the selected format's extension."));
    }
    if(!region.isNull()&&(region.isEmpty()||!std::isfinite(region.right())||!std::isfinite(region.bottom())))
        return fail(tr("Select a valid export region."));
    const auto active=m_pages.value("active").toString();
    QSet<QString> selected(ids.cbegin(),ids.cend());
    if(selected.isEmpty())selected.insert(active);
    if((format!=Format::Pdf||!region.isNull())&&(selected.size()!=1||!selected.contains(active)))
        return fail(tr("Image and region export use the current page."));
    std::vector<std::pair<QString,PageOutput>> snapshots;
    snapshots.reserve(size_t(selected.size()));
    // Use notebook row order, not creation IDs or the order in which
    // the picker was tapped. Every selected page shares one read revision.
    auto root=pageOutput(active);
    if(!root)return fail(tr("The notebook changed or could not be read. Save an editable copy and open it to export."));
    for(const auto &row:m_pages.value("pages").toList()){
        const auto id=row.toMap().value("id").toString();
        if(!selected.remove(id))continue;
        PageOutput snapshot(canvas_page_output_related(root.get(),id.toUtf8().constData()),canvas_page_output_free);
        if(!snapshot)return fail(tr("Could not read the selected pages."));
        snapshots.emplace_back(id,std::move(snapshot));
    }
    if(!selected.isEmpty()||snapshots.empty())return fail(tr("One or more selected pages no longer exist."));
    m_pageExportBusy=true;emit pageExportBusyChanged();
    const auto fallback=devicePaperColor();
    const auto title=notebookName();
    m_pageWorkers.start([this,snapshots=std::move(snapshots),url,format,fallback,region,paper,title]() mutable{
        bool ok=false;
        try{
            ok=canvas_page_export::toDestination(url,[&](QIODevice &file){
                if(m_pageStopping.load(std::memory_order_relaxed))return false;
                const auto render=[&](const auto &entry,QSizeF *size=nullptr){
                    ViewportComposition state;
                    state.stopping=&m_pageStopping;
                    auto *page=entry.second.get();
                    return renderViewportScene(page,page,entry.first,fallback,2400,region,paper,size,0.,-1,state);
                };
                if(format!=Format::Pdf)
                    return canvas_page_export::writeImage(file,render(snapshots.front()),format);
                return canvas_page_export::writePdf(file,qsizetype(snapshots.size()),title,[&](qsizetype i,QSizeF &size){
                    if(m_pageStopping.load(std::memory_order_relaxed))return QImage{};
                    // Retire each loaded page before decoding the next
                    // one, including its page-local assets.
                    const auto page=std::move(snapshots[size_t(i)]);
                    return render(page,&size);
                });
            });
        }catch(...){qWarning("Page export failed");}
        QMetaObject::invokeMethod(this,[this,ok,url]{
            m_pageExportBusy=false;emit pageExportBusyChanged();
            if(!ok)fail(tr("Could not export. Check the pages, selected region and available storage."));
            emit pageExportFinished(ok,url);
        },Qt::QueuedConnection);
    },1);
    return true;
}

bool CanvasItem::importPdfNotebook(const QUrl &url,bool grid,canvas_import::PdfRange range,int columns,bool intoCurrent,const QString &toolId) {
    const auto folder=QFileInfo(defaultNotebookPath()).absolutePath()+"/notebooks";
    if(!QDir().mkpath(folder))return fail(tr("Could not create the notebooks folder."));
    auto title=QFileInfo(url.fileName()).completeBaseName().trimmed().left(72);
    const QString invalid=QStringLiteral("/\\:*?\"<>|");
    for(qsizetype i=0;i<title.size();++i)
        if(title.at(i).unicode()<32||invalid.contains(title.at(i)))title[i]=QChar('_');
    if(title.isEmpty()||title=="."||title=="..")title=tr("Imported PDF");
    if(!m_error.isEmpty()){m_error.clear();emit errorChanged();}
    m_fileImportBusy=true;emit fileImportBusyChanged();
    const auto generation=m_notebookGeneration,pageEpoch=m_pageEpoch;
    const auto targetBook=m_notebookPath,targetPage=m_pages.value("active").toString();
    m_pageWorkers.start([this,url,folder,title,generation,pageEpoch,grid,range,columns,intoCurrent,targetBook,targetPage,toolId]{
        QString result,error;
        std::shared_ptr<QTemporaryDir> scratch;
        try {
            scratch=std::make_shared<QTemporaryDir>(QDir(folder).filePath(".pdf-import-XXXXXX"));
            if(!scratch->isValid())error=tr("Cannot create the import workspace.");
            else {
                const auto source=scratch->filePath("source");
                const auto staging=scratch->filePath("notebook.canvas");
                QString mime;QJsonArray pages;
                if(canvas_import::copySource(url,source,mime,error)){
                    if(mime!="application/pdf")error=tr("Select a PDF file.");
                    else if(canvas_import::pdfPreviews(source,*scratch,range,pages,error)){
                        const auto input=QJsonDocument(QJsonObject{{"source",source},{"pages",pages},
                            {"grid_columns",grid?QJsonValue(columns):QJsonValue(QJsonValue::Null)}}).toJson(QJsonDocument::Compact);
                        if(char *reason=phenix_media_stage_pdf_notebook(staging.toUtf8().constData(),input.constData())){
                            error=QString::fromUtf8(reason);canvas_free_string(reason);
                        }
                        else if(intoCurrent)result=staging;
                        else{
                            for(int i=1;i<=100&&result.isEmpty();++i){
                                const auto base=i==1?title:QString("%1 (%2)").arg(title).arg(i);
                                const auto candidate=QDir(folder).filePath(base+".canvas");
                                if(QFileInfo::exists(candidate))continue;
                                // Same directory tree. QFile::rename refuses an existing target.
                                if(QFile::rename(staging,candidate))result=candidate;
                                else if(!QFileInfo::exists(candidate))break;
                            }
                            if(result.isEmpty())error=tr("Cannot save the imported notebook.");
                        }
                    }
                }
            }
        }catch(...){error=tr("Cannot import the PDF.");}
        QMetaObject::invokeMethod(this,[this,result,error,generation,pageEpoch,grid,intoCurrent,targetBook,targetPage,title,scratch]{
            // Retain the staged notebook until the UI accepts or
            // rejects the commit. It never appears in recents.
            Q_UNUSED(scratch);
            m_fileImportBusy=false;emit fileImportBusyChanged();
            if(result.isEmpty()){
                fail(error);emit fileImportFinished(false,QString());return;
            }
            const bool stillHere=generation==m_notebookGeneration&&pageEpoch==m_pageEpoch&&
                !m_drawing&&!m_navigating&&!m_pageExportBusy&&!m_diagnosticRecording;
            if(intoCurrent){
                if(!stillHere){
                    fail(tr("The import target changed. No pages were added. Start the import again from the desired page."));
                    emit fileImportFinished(false,QString());return;
                }
                const bool ok=changeNotebookPage({{"action","import_staged"},{"staged",result},
                    {"notebook",targetBook},{"id",targetPage}});
                if(ok&&grid)fitPdfGrid();
                emit fileImportFinished(ok,ok?title:QString());
                return;
            }
            rememberNotebook(result);
            if(stillHere){
                if(open(QUrl::fromLocalFile(result))&&grid)fitPdfGrid();
            }else emit notebookChanged();
            emit fileImportFinished(true,QFileInfo(result).completeBaseName());
        },Qt::QueuedConnection);
    },1);
    return true;
}

void CanvasItem::fitPdfGrid() {
    QRectF bounds;
    for(const auto &group:m_preparedGroups)
        if(group.hasBounds)bounds=bounds.united(group.transform.mapRect(group.bounds));
    if(bounds.isEmpty())return;
    const double scale=std::clamp(std::min(std::max(width()-160.,1.)/bounds.width(),
                                           std::max(height()-96.,1.)/bounds.height()),.01,1.);
    const auto offset=QPointF((width()-bounds.width()*scale+55.)/2.,
                              (height()-bounds.height()*scale)/2.)-bounds.topLeft()*scale;
    if(canvas_view(json(QJsonObject{{"scale",scale},{"offset",QJsonObject{{"x",offset.x()},{"y",offset.y()}}}}).constData())){
        reload(true);savePageView();
    }
}

