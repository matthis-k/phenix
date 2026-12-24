#include "media_frame_runtime.h"
#include "file_import.h"
#include "clipboard_snapshot.h"
#include <QDesktopServices>

using canvas_detail::viewTransform;

namespace {
QUrl resourceLink(const QString &input) {
    if(input.size()>2048)return {};
    const QUrl url(input.trimmed(),QUrl::StrictMode);
    if(!url.isValid()||url.host().isEmpty()||!url.userInfo().isEmpty()||url.authority().contains('@')||
        (url.scheme()!=QStringLiteral("https")&&url.scheme()!=QStringLiteral("http")))return {};
    return url;
}

bool textResourceMime(const QString &mime) {
    return mime.startsWith("text/") || mime=="application/json" || mime=="application/x-phenix-wireframe";
}
QString readResourceText(const QString &path) {
    QFile file(path);
    if(!file.open(QIODevice::ReadOnly)||file.size()>canvas_source::maxTextBytes)return {};
    return canvas_source::decodeText(file.read(canvas_source::maxTextBytes+1));
}
QString resourceName(const QUrl &url) {
    // Don't retain the source path or Android provider ID in the notebook.
    QString name;
    if(url.isLocalFile())name=QFileInfo(url.toLocalFile()).fileName();
#ifdef Q_OS_ANDROID
    else if(url.scheme()==QStringLiteral("content")){
        const QJniObject context=QNativeInterface::QAndroidApplication::context();
        if(context.isValid()){
            const auto uri=QJniObject::fromString(url.toString());
            name=QJniObject::callStaticObjectMethod("dev/phenix/canvas/qtpreview/ResourceFiles","displayName",
                "(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;",
                context.object(),uri.object()).toString();
        }
    }
#endif
    static const QRegularExpression controls(QStringLiteral("[\\p{Cc}\\p{Cf}]"));
    name=name.remove(controls).trimmed().left(120);
    if(!name.isEmpty()&&name.back().isHighSurrogate())name.chop(1);
    return name.isEmpty()?QObject::tr("Imported file"):name;
}
}

QVariantList MediaFrameRuntime::resources() const {
    if(!m_surface)return {};
    auto *raw=canvas_notebook_resources_json();
    if(!raw)return {};
    const auto list=QJsonDocument::fromJson(raw).array().toVariantList();
    canvas_free_string(raw);
    return list;
}

bool MediaFrameRuntime::addResourceFile(const QUrl &url) {
    if(busy()||resourceBusy())return false;
    if(!QFileInfo::exists(m_surface->extensionNotebookPath())&&!m_surface->save())return false;
    const auto notebook=m_surface->extensionNotebookPath();
    setResourceBusy(true);
    m_pdfWorkers.setMaxThreadCount(2);
    QPointer<MediaFrameRuntime> self(this);
    m_pdfWorkers.start([self,url,notebook]{
        QTemporaryDir stage;
        const auto path=stage.filePath(QStringLiteral("source"));
        QString mime,error,text;
        const auto name=resourceName(url);
        if(!stage.isValid())error=tr("Cannot make a temporary resource workspace.");
        else if(canvas_import::copySource(url,path,mime,error)){
            if(canvas_source::mayBeText(mime)){
                text=readResourceText(path);
                if(text.isEmpty())error=tr("This file is not a supported resource.");
            }else if(mime!="application/pdf"&&!mime.startsWith("image/")&&
                !mime.startsWith("audio/")&&!mime.startsWith("video/")&&mime!="application/ogg"){
                error=tr("Choose an image, PDF, audio, video, or text file.");
            }else if(!canvas_notebook_resource_add(notebook.toUtf8(),name.toUtf8(),mime.toUtf8(),"",path.toUtf8()))
                error=tr("Could not save this resource. The file or resource library may be too large.");
        }
        if(!self)return;
        QMetaObject::invokeMethod(self,[self,error,notebook,name,text]{
            if(!self)return;
            self->setResourceBusy(false);
            if(!self->m_surface||self->m_surface->extensionNotebookPath()!=notebook)return;
            if(!error.isEmpty())self->fail(error);
            else if(!text.isEmpty())emit self->resourceTextImported(name,text);
            else emit self->resourcesChanged();
        },Qt::QueuedConnection);
    });
    return true;
}

bool MediaFrameRuntime::resourceLinkSupported(const QString &url)const {
    return !resourceLink(url).isEmpty();
}

bool MediaFrameRuntime::addResourceSource(const QVariantMap &source) {
    if(busy()||resourceBusy())return false;
    const auto kind=source.value("kind").toString();
    if(kind=="file")return addResourceFile(source.value("url").toUrl());
    if(kind=="link")return addResourceLink(source.value("url").toString());
    const auto name=source.value("name",source.value("label")).toString();
    if(kind=="image"){
        const auto uri=source.value("imageUri").toUrl();
        if(uri.scheme()=="content"&&uri.isValid()&&!uri.authority().isEmpty())return addResourceFile(uri);
        const auto image=ClipboardSnapshot::takeImage(source.value("imageKey").toString());
        if(image.isNull())return fail(tr("The clipboard image is no longer available. Refresh and try again."));
        return addBufferedResource(name,"image/png",{},image);
    }
    const auto mime=source.value("mime").toString();
    const auto text=source.value("text").toString().toUtf8();
    if(kind=="text"&&textResourceMime(mime)&&!text.isEmpty()&&text.size()<=canvas_source::maxTextBytes)
        return addBufferedResource(name,mime,text,{});
    return fail(tr("This clipboard content cannot be saved as a resource."));
}

bool MediaFrameRuntime::addBufferedResource(const QString &name,const QString &mime,
                                             const QByteArray &text,const QImage &image) {
    if(!QFileInfo::exists(m_surface->extensionNotebookPath())&&!m_surface->save())return false;
    const auto notebook=m_surface->extensionNotebookPath();
    setResourceBusy(true);
    m_pdfWorkers.setMaxThreadCount(2);
    QPointer<MediaFrameRuntime> self(this);
    m_pdfWorkers.start([self,name,mime,text,image,notebook]{
        QTemporaryDir stage;
        const auto path=stage.filePath(QStringLiteral("source"));
        const bool ok=stage.isValid()&&[&]{
            if(!image.isNull())return image.save(path,"PNG");
            QFile file(path);
            return file.open(QIODevice::WriteOnly)&&file.write(text)==text.size()&&file.flush();
        }()&&canvas_notebook_resource_add(notebook.toUtf8(),name.toUtf8(),mime.toUtf8(),"",path.toUtf8());
        if(!self)return;
        QMetaObject::invokeMethod(self,[self,ok,notebook]{
            if(!self)return;
            self->setResourceBusy(false);
            if(!self->m_surface||self->m_surface->extensionNotebookPath()!=notebook)return;
            if(ok)emit self->resourcesChanged();
            else self->fail(tr("Could not save the clipboard resource."));
        },Qt::QueuedConnection);
    });
    return true;
}

bool MediaFrameRuntime::addResourceLink(const QString &text) {
    if(busy()||resourceBusy())return false;
    const auto url=resourceLink(text);
    if(url.isEmpty())return fail(tr("Enter a full HTTP or HTTPS address."));
    if(!QFileInfo::exists(m_surface->extensionNotebookPath())&&!m_surface->save())return false;
    QString name=url.host().left(120);
    const auto origin=url.toString(QUrl::FullyEncoded);
    if(!canvas_notebook_resource_add(m_surface->extensionNotebookPath().toUtf8(),name.toUtf8(),
        "text/uri-list",origin.toUtf8(),""))return fail(tr("Could not save this link."));
    emit resourcesChanged();
    return true;
}

bool MediaFrameRuntime::openResourceLink(const QString &text) {
    const auto url=resourceLink(text);
    return !url.isEmpty()&&QDesktopServices::openUrl(url);
}

bool MediaFrameRuntime::removeResource(const QString &id) {
    if(busy()||resourceBusy()||!canvas_notebook_resource_remove(id.toLongLong()))return false;
    emit resourcesChanged();
    return true;
}

QVariantMap MediaFrameRuntime::captureResourcePlacement(const QPointF &at) const {
    if(busy()||!m_surface->contains(at))return {};
    const auto scope=m_surface->contextPlacement(at,true);
    bool valid=false;
    const auto inverse=viewTransform(m_surface->extensionView()).inverted(&valid);
    if(!valid||scope.value("layer").toString().isEmpty())return {};
    return {{QStringLiteral("world"),inverse.map(at)}, {QStringLiteral("scope"),scope}};
}

QVariant MediaFrameRuntime::resourcePlacementPoint(const QVariantMap &target) {
    if(target.isEmpty()||busy())return {};
    const auto scope=target.value("scope").toMap();
    const auto at=viewTransform(m_surface->extensionView()).map(target.value("world").toPointF());
    const auto current=m_surface->contextPlacement(at,true);
    if(scope.value("context")!=current.value("context")||scope.value("layer")!=current.value("layer")){
        fail(tr("The page or layer changed. Choose a new insertion point."));
        return {};
    }
    return at;
}

bool MediaFrameRuntime::placeResource(const QVariantMap &entry,const QRectF &area,const QVariantMap &target) {
    if(busy()||resourceBusy())return false;
    const auto point=resourcePlacementPoint(target);
    if(!point.isValid())return false;
    const auto link=entry.value("url").toString();
    if(!link.isEmpty()) {
        if(clipboardLinkKind(link).isEmpty())return false;
        return pasteMediaLinkAt(m_surface->mapToScene(point.toPointF()),link);
    }
    const auto id=entry.value("id").toString().toLongLong();
    const auto mime=entry.value("mime").toString();
    if(id<=0||mime.isEmpty())return false;
    const auto notebook=m_surface->extensionNotebookPath();
    setResourceBusy(true);
    m_pdfWorkers.setMaxThreadCount(2);
    QPointer<MediaFrameRuntime> self(this);
    m_pdfWorkers.start([self,id,mime,area,target,notebook] {
        auto stage=std::make_shared<QTemporaryDir>();
        const auto path=stage->filePath(QStringLiteral("source"));
        const bool ok=stage->isValid()&&canvas_notebook_resource_materialize(notebook.toUtf8(),id,path.toUtf8());
        const bool textual=textResourceMime(mime);
        const auto text=ok&&textual?readResourceText(path):QString{};
        if(!self)return;
        QMetaObject::invokeMethod(self,[self,stage,path,ok,mime,area,target,textual,text]{
            if(!self)return;
            self->setResourceBusy(false);
            const auto at=self->resourcePlacementPoint(target);
            if(!at.isValid())return;
            if(!ok||(textual&&text.isEmpty())){self->fail(tr("Could not read the saved resource."));return;}
            if(textual){emit self->storedResourceTextReady(mime,text,at.toPointF());return;}
            const auto url=QUrl::fromLocalFile(path);
            if(mime.startsWith("image/"))self->placeImageFile(url,at);
            else if(mime==QStringLiteral("application/pdf"))self->placePdfSource(url,area,at,stage);
            else self->placeMultimediaSource(url,QString(),area,at,stage);
        },Qt::QueuedConnection);
    });
    return true;
}
