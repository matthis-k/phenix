#include "media_frame_runtime.h"
#include "pdf_frame_runtime.h"

#include <QClipboard>
#include <QDesktopServices>
#include <QUuid>

using canvas_detail::json;
using canvas_detail::object;
using canvas_detail::payload;
using canvas_detail::viewTransform;

namespace {
constexpr qsizetype PdfResourceLimit=32*1024*1024;
constexpr int PdfQueueLimit=8;

QVariantList ownedArray(char *raw) {
    if(!raw) return {};
    const auto value=QJsonDocument::fromJson(QByteArray(raw)).array().toVariantList();
    canvas_free_string(raw);
    return value;
}

QString idText(const QVariant &value) {
    if(value.metaType().id()==QMetaType::QString) return value.toString();
    return QString::number(value.toULongLong());
}

QVariantMap pdfError(const QString &text) { return {{"ok",false},{"error",text}}; }

}

bool MediaFrameRuntime::pdfTextSupported()const { return canvas_pdf_runtime::supportsText(); }

QString MediaFrameRuntime::pdfContextKey()const {
    return m_surface ? m_surface->extensionContextKey() : QString{};
}

void MediaFrameRuntime::refreshPdfFrames() {
    const auto context=pdfContextKey();
    auto rows=ownedArray(canvas_pdf_frames());
    for(auto &entry: rows) {
        auto row=entry.toMap();
        row["id"]=idText(row.value("id"));
        row["source"]=idText(row.value("source"));
        row["context"]=context;
        entry=row;
    }
    if(context!=m_pdfFrameContext) {
        m_pdfFrameContext=context;
        m_pdfImageCache.clear();
    }
    if(m_pdfFrames!=rows){m_pdfFrames=std::move(rows);emit pdfFramesChanged();}
}

QVariantMap MediaFrameRuntime::pdfFrame(const QString &id)const {
    for(const auto &candidate:m_pdfFrames) {
        const auto row=candidate.toMap();
        if(row.value("id").toString()==id)return row;
    }
    return {};
}

QByteArray MediaFrameRuntime::pdfResource(const QVariantMap &frame)const {
    bool valid=false;
    const auto asset=frame.value("source").toString().toULongLong(&valid);
    if(!valid||!asset)return {};
    const auto size=canvas_asset_len(asset);
    if(!size||size>size_t(PdfResourceLimit))return {};
    QByteArray bytes(qsizetype(size),Qt::Uninitialized);
    if(!canvas_asset_copy(asset,reinterpret_cast<uint8_t *>(bytes.data()),size))return {};
    return bytes;
}

bool MediaFrameRuntime::insertPdfFrame(const QUrl &url,const QRectF &area,const QVariant &position) {
    return placePdfSource(url,area,position,{});
}

bool MediaFrameRuntime::placePdfSource(const QUrl &url,const QRectF &area,const QVariant &position,
                                       std::shared_ptr<QTemporaryDir> inputStage) {
    if(busy()||m_pdfImportPending||!area.isValid())
        return fail(tr("Finish the current operation before adding a PDF."));
    const auto context=pdfContextKey();
    const auto layer=m_surface->contextPlacement({},true).value("layer");
    const auto view=viewTransform(m_surface->extensionView());
    bool valid=false;
    const auto inverse=view.inverted(&valid);
    if(!valid)return false;
    const double scale=canvas_detail::cameraScale(view);
    const int count=m_pdfFrames.size();
    const auto x=area.center().x()+(count%2==0?-.19:.19)*area.width();
    const auto world=inverse.map(position.canConvert<QPointF>()?position.toPointF():QPointF(x,area.center().y()));
    const auto w=std::clamp(area.width()*.34/scale,52.,15000.);
    const auto h=std::clamp(area.height()*.70/scale,72.,15000.);
    const QVariantList rect{world.x()-w/2,world.y()-h/2,w,h};
    m_pdfImportPending=true;
    m_pdfWorkers.setMaxThreadCount(2);
    QPointer<MediaFrameRuntime> self(this);
    m_pdfWorkers.start([self,url,rect,context,layer,inputStage=std::move(inputStage)]{
        const auto stage=std::make_shared<QTemporaryDir>();
        const auto path=stage->filePath("source.pdf");
        QString mime,error;
        QVariantMap result;
        if(!stage->isValid()||!canvas_import::copySource(url,path,mime,error)) {
            result=pdfError(error.isEmpty()?tr("Cannot stage the PDF."):error);
        } else {
            QFile file(path);
            if(!file.open(QIODevice::ReadOnly)||file.size()>PdfResourceLimit)
                result=pdfError(tr("PDF frames accept local PDFs up to 32 MiB."));
            else result=canvas_pdf_runtime::inspect(file.readAll());
        }
        if(!self)return;
        QMetaObject::invokeMethod(self,[self,context,stage,path,rect,result,layer]{
            if(!self)return;
            self->m_pdfImportPending=false;
            if(self->pdfContextKey()!=context)return;
            if(self->m_surface->contextPlacement({},true).value("layer")!=layer)return;
            if(!result.value("ok").toBool()){
                self->fail(result.value("error").toString());return;
            }
            if(self->busy())return;
            const auto frame=object(canvas_pdf_frame_create(path.toUtf8().constData(),payload(QVariantMap{
                {"rect",rect},{"page_count",result.value("page_count")},{"page",0}}).constData()));
            if(!frame.value("ok").toBool()){
                self->fail(frame.value("error").toString(tr("Could not place the PDF frame.")));return;
            }
            self->changed();
        },Qt::QueuedConnection);
    });
    return true;
}

bool MediaFrameRuntime::updatePdfFrame(const QString &id,QVariantMap request) {
    const auto frame=pdfFrame(id);
    if(frame.isEmpty()||!frame.value("editable").toBool()||busy())return false;
    request["notebook_page"]=frame.value("notebook_page");
    const auto result=object(canvas_pdf_frame_update(id.toULongLong(),payload(request).constData()));
    if(!result.value("ok").toBool())return fail(result.value("error").toString(tr("Could not update the PDF frame.")));
    if(result.value("changed").toBool())changed();
    return true;
}

bool MediaFrameRuntime::runPdfJob(const QVariantMap &frame,std::function<QVariantMap(QByteArray)> work,
                           std::function<void(const QVariantMap &)> notify,bool requirePage) {
    if(frame.isEmpty()||m_pdfPending>=PdfQueueLimit)return false;
    auto bytes=pdfResource(frame);
    if(bytes.isEmpty())return false;
    ++m_pdfPending;
    m_pdfWorkers.setMaxThreadCount(2);
    QPointer<MediaFrameRuntime> self(this);
    const auto context=pdfContextKey();
    m_pdfWorkers.start([self,context,frame,bytes=std::move(bytes),work=std::move(work),notify=std::move(notify),requirePage]() mutable{
        const auto result=work(std::move(bytes));
        if(!self)return;
        QMetaObject::invokeMethod(self,[self,context,frame,result,notify=std::move(notify),requirePage]{
            if(!self)return;
            --self->m_pdfPending;
            if(self->pdfContextKey()!=context)return;
            const auto current=self->pdfFrame(frame.value("id").toString());
            if(current.isEmpty()||current.value("source")!=frame.value("source")||
               (requirePage&&current.value("page")!=frame.value("page")))return;
            notify(result);
        },Qt::QueuedConnection);
    });
    return true;
}

void MediaFrameRuntime::requestPdfPage(const QString &id) {
    const auto row=pdfFrame(id);
    if(row.isEmpty())return;
    const int page=row.value("page").toInt();
    const auto key=pdfContextKey()+'/'+row.value("source").toString()+'/'+QString::number(page);
    if(const auto *cached=m_pdfImageCache.object(key)){
        const auto result=*cached;
        QTimer::singleShot(0,this,[this,id,page,key,result]{
            const auto current=pdfFrame(id);
            if(!current.isEmpty()&&(pdfContextKey()+'/'+current.value("source").toString()+'/'+current.value("page").toString())==key)
                emit pdfPageReady(id,page,result);
        });
        return;
    }
    if(!runPdfJob(row,[page](const QByteArray &bytes){return canvas_pdf_runtime::render(bytes,page);},
       [this,key,id,page](const QVariantMap &result){
           if(result.value("ok").toBool())m_pdfImageCache.insert(key,new QVariantMap(result),
               std::max(1,int(result.value("image").toString().size()*2/1024)));
           emit pdfPageReady(id,page,result);
       },true))
        QTimer::singleShot(0,this,[this,id,page]{emit pdfPageReady(id,page,pdfError(tr("PDF is busy or unavailable.")));});
}

QString MediaFrameRuntime::searchPdfFrame(const QString &id,const QString &query) {
    const auto frame=pdfFrame(id);
    if(frame.isEmpty()||query.trimmed().isEmpty()||query.size()>256)return {};
    const auto range=frame.value("range").toList();
    const int first=range.isEmpty()?0:range.at(0).toInt();
    const int last=range.isEmpty()?frame.value("page_count").toInt()-1:range.at(1).toInt();
    const auto request=QUuid::createUuid().toString(QUuid::WithoutBraces);
    if(!runPdfJob(frame,[first,last,query](const QByteArray &bytes){return canvas_pdf_runtime::search(bytes,first,last,query);},
       [this,id,query,request](const auto &result){emit pdfSearchReady(id,query,request,result);},false))
        QTimer::singleShot(0,this,[this,id,query,request]{emit pdfSearchReady(id,query,request,pdfError(tr("PDF is busy or unavailable.")));});
    return request;
}

QString MediaFrameRuntime::selectPdfFrame(const QString &id,QPointF from,QPointF to) {
    const auto frame=pdfFrame(id);
    if(frame.isEmpty())return {};
    const int page=frame.value("page").toInt();
    const auto request=QUuid::createUuid().toString(QUuid::WithoutBraces);
    if(!runPdfJob(frame,[page,from,to](const QByteArray &bytes){return canvas_pdf_runtime::select(bytes,page,from,to);},
       [this,id,page,request](const auto &result){emit pdfSelectionReady(id,page,request,result);},true))
        QTimer::singleShot(0,this,[this,id,page,request]{emit pdfSelectionReady(id,page,request,pdfError(tr("PDF is busy or unavailable.")));});
    return request;
}

void MediaFrameRuntime::copyPdfText(const QString &text) {
    if(!text.isEmpty()&&text.size()<=65536)QGuiApplication::clipboard()->setText(text);
}

bool MediaFrameRuntime::savePdfDestination(const QString &id) {
    const auto frame=pdfFrame(id);
    if(frame.isEmpty()||busy())return false;
    const int page=frame.value("page").toInt();
    const QVariantMap target{{"page_id",frame.value("notebook_page")},{"placement",id},
        {"asset",frame.value("source")},{"pdf_page",page}};
    if(!canvas_add_saved_destination(tr("PDF page %1").arg(page+1).toUtf8().constData(),
                                     "canvas.pdf",1,payload(target).constData()))
        return fail(tr("Could not save this PDF page."));
    if(m_surface)m_surface->extensionDestinationsChanged();
    return true;
}


bool MediaFrameRuntime::resolveDestination(const QVariantMap &target,const QRectF &area){
    const auto placement=target.value("placement").toString();
    const auto frame=pdfFrame(placement);
    if(frame.isEmpty()||frame.value("source")!=target.value("asset"))
        return fail(tr("The saved PDF placement is unavailable."));
    const auto page=target.value("pdf_page");
    if(frame.value("page")!=page&&!updatePdfFrame(placement,{{"page",page}}))
        return fail(tr("This PDF page is outside the frame’s available range."));
    const auto rect=frame.value("rect").toList();
    if(rect.size()==4&&area.isValid()){
        const auto transform=canvas_detail::decodeTransform(QJsonArray::fromVariantList(frame.value("transform").toList()));
        const auto bounds=transform.mapRect(QRectF(rect[0].toDouble(),rect[1].toDouble(),rect[2].toDouble(),rect[3].toDouble()));
        const auto zoom=std::clamp(std::min(area.width()/bounds.width(),area.height()/bounds.height())*.86,.01,100.);
        const QPointF offset=area.center()-bounds.center()*zoom;
        if(!canvas_view(json(QJsonObject{{"offset",QJsonObject{{"x",offset.x()},{"y",offset.y()}}},{"scale",zoom}}).constData()))
            return fail(tr("Could not fit the PDF frame on screen."));
        if(m_surface)m_surface->extensionViewChanged();
    }
    return true;
}

void MediaFrameRuntime::setSurface(QQuickItem *item) {
    auto *canvas=qobject_cast<CanvasItem*>(item);
    if(m_surface==canvas)return;
    if(m_surface)disconnect(m_surface,nullptr,this,nullptr);
    m_surface=canvas;
    if(canvas)connect(canvas,&CanvasItem::notebookChanged,this,&MediaFrameRuntime::resourcesChanged);
    if(canvas)connect(canvas,&CanvasItem::extensionSceneChanged,this,[this]{
        refreshPdfFrames();
        refreshMultimediaFrames();
    });
    refreshPdfFrames();
    refreshMultimediaFrames();
    emit surfaceChanged();
}
