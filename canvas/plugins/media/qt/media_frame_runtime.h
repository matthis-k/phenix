#pragma once
#include "canvas_item.h"
#include <QtQml/qqmlregistration.h>

// The plugin owns every reader/player capability and its runtime state.
// CanvasItem exposes only generic document/view/invalidation services.
class MediaFrameRuntime : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QQuickItem* surface READ surface WRITE setSurface NOTIFY surfaceChanged)
    Q_PROPERTY(QVariantList multimediaFrames READ multimediaFrames NOTIFY multimediaFramesChanged)
    Q_PROPERTY(bool youTubeInlineSupported READ youTubeInlineSupported CONSTANT)
    Q_PROPERTY(bool youTubeDesktopSupported READ youTubeDesktopSupported CONSTANT)
    Q_PROPERTY(QVariantList pdfFrames READ pdfFrames NOTIFY pdfFramesChanged)
    Q_PROPERTY(bool pdfTextSupported READ pdfTextSupported CONSTANT)
    Q_PROPERTY(bool resourceBusy READ resourceBusy NOTIFY resourceBusyChanged)

public:
    explicit MediaFrameRuntime(QObject *parent=nullptr):QObject(parent){}
    ~MediaFrameRuntime() override {
        if(!m_youTubeInlineFrame.isEmpty())stopYouTubeInline(m_youTubeInlineFrame);
        m_pdfWorkers.waitForDone();
    }
    QQuickItem *surface()const{return m_surface.data();}
    void setSurface(QQuickItem *item);
    Q_INVOKABLE bool resolveDestination(const QVariantMap &target,const QRectF &area);
    QVariantList pdfFrames()const{return m_pdfFrames;}
    QVariantList multimediaFrames()const{return m_multimediaFrames;}
    Q_INVOKABLE bool addMultimediaFile(const QUrl &url,const QString &kind,const QRectF &area,const QVariant &position={});
    Q_INVOKABLE bool addYouTubeFrame(const QString &url,const QRectF &area,const QVariant &position={});
    Q_INVOKABLE bool addWebImageFrame(const QString &url,const QRectF &area,const QVariant &position={});
    Q_INVOKABLE void requestVideoPoster(const QString &id);
    Q_INVOKABLE void requestMultimediaPlayback(const QString &id);
    Q_INVOKABLE void releaseMultimediaPlayback(const QString &id);
    Q_INVOKABLE bool openMultimediaExternal(const QString &id);
    Q_INVOKABLE bool requestWebMediaFrame(const QString &id, bool allowNetwork);
    bool youTubeInlineSupported()const;
    bool youTubeDesktopSupported()const;
    Q_INVOKABLE QString youTubeInlineVideoId(const QString &id)const;
    Q_INVOKABLE bool startYouTubeInline(const QString &id,const QRectF &rect);
    Q_INVOKABLE bool updateYouTubeInlineGeometry(const QString &id,const QRectF &rect);
    Q_INVOKABLE void stopYouTubeInline(const QString &id);
    Q_INVOKABLE bool requestYouTubePreview(const QString &id,bool allowNetwork=false);
    Q_INVOKABLE bool pasteMediaLinkAt(const QPointF &scenePosition, const QString &link);
    Q_INVOKABLE bool pasteClipboardImageAt(const QPointF &scenePosition,const QString &imageKey,const QUrl &uri);
    Q_INVOKABLE bool placeImageFile(const QUrl &url,const QVariant &position={});
    Q_INVOKABLE QString clipboardFileKind(const QString &mime)const;
    Q_INVOKABLE QString clipboardLinkKind(const QString &link) const;
    bool pdfTextSupported()const;
    Q_INVOKABLE bool insertPdfFrame(const QUrl &url,const QRectF &area,const QVariant &position={});
    Q_INVOKABLE bool importPdf(const QUrl &url,bool grid,const QString &pages,int columns,bool intoCurrent);
    Q_INVOKABLE void requestPdfPage(const QString &id);
    Q_INVOKABLE bool updatePdfFrame(const QString &id,QVariantMap request);
    Q_INVOKABLE QString searchPdfFrame(const QString &id,const QString &query);
    Q_INVOKABLE QString selectPdfFrame(const QString &id,QPointF from,QPointF to);
    Q_INVOKABLE void copyPdfText(const QString &text);
    Q_INVOKABLE QVariantList resources() const;
    Q_INVOKABLE bool addResourceFile(const QUrl &url);
    Q_INVOKABLE bool addResourceSource(const QVariantMap &source);
    Q_INVOKABLE bool resourceLinkSupported(const QString &url)const;

    Q_INVOKABLE bool addResourceLink(const QString &url);
    Q_INVOKABLE bool removeResource(const QString &id);
    Q_INVOKABLE bool openResourceLink(const QString &url);
    Q_INVOKABLE QVariantMap captureResourcePlacement(const QPointF &at) const;
    Q_INVOKABLE QVariant resourcePlacementPoint(const QVariantMap &target);
    Q_INVOKABLE bool placeResource(const QVariantMap &entry,const QRectF &area,const QVariantMap &target);
    bool resourceBusy() const{return m_resourceBusy;}
    Q_INVOKABLE bool savePdfDestination(const QString &id);
signals:
    void resourcesChanged();
    void resourceTextImported(const QString &name,const QString &text);
    void storedResourceTextReady(const QString &mime,const QString &text,const QPointF &at);

    void resourceBusyChanged();
    void surfaceChanged();
    void multimediaFramesChanged();
    void youTubePreviewReady(const QString &id,const QString &title,const QUrl &preview,const QString &error);
    void youTubeInlineStatus(const QString &id,const QString &state,const QString &error);
    void videoPosterReady(const QString &id, const QUrl &poster);
    void multimediaPlaybackReady(const QString &id,const QUrl &url,const QString &error);
    void webMediaFrameReady(const QString &id,const QUrl &local,const QString &mime,const QString &error);
    void pdfFramesChanged();
    void pdfPageReady(const QString &id,int page,const QVariantMap &result);
    void pdfSearchReady(const QString &id,const QString &query,const QString &request,const QVariantMap &result);
    void pdfSelectionReady(const QString &id,int page,const QString &request,const QVariantMap &result);

private:
    bool m_resourceBusy=false;
    bool addBufferedResource(const QString &name,const QString &mime,const QByteArray &text,const QImage &image);

    void setResourceBusy(bool value){m_resourceBusy=value;emit resourceBusyChanged();}
    bool placeMultimediaSource(const QUrl &,const QString &,const QRectF &,const QVariant &,
                               std::shared_ptr<QTemporaryDir>);
    bool placePdfSource(const QUrl &,const QRectF &,const QVariant &,std::shared_ptr<QTemporaryDir>);
    QPointer<CanvasItem> m_surface;
    bool busy()const{return !m_surface||m_surface->extensionEditingBusy();}
    void changed(){if(m_surface)m_surface->extensionDocumentChanged();}
    bool fail(const QString &message){return m_surface&&m_surface->extensionError(message);}
    QString pdfContextKey()const;
    QVariantMap pdfFrame(const QString &id)const;
    QByteArray pdfResource(const QVariantMap &frame)const;
    void refreshMultimediaFrames();
    QString m_youTubeInlineFrame,m_youTubeInlineContext;
    QRectF m_youTubeInlineRect;
    QTimer m_youTubeInlinePoll;
    QElapsedTimer m_youTubeInlineAge;
    int m_youTubeInlineStatus=0;
    QVariantMap multimediaFrame(const QString &id)const;
    void pumpVideoPosters();
    void completeVideoPoster(const QString &context,const QString &source,const QImage &image);
    QList<QPair<QString,QString>> m_videoPosterQueue;
    QCache<QString,QTemporaryDir> m_videoPosterCache{12};
    QString m_videoPosterActive;
    QVariantList m_multimediaFrames;
    QString m_multimediaContext;
    QHash<QString,std::shared_ptr<QTemporaryDir>> m_multimediaPlayback;
    QSet<QString> m_multimediaPendingPlayback;
    QSet<QString> m_multimediaCanceledPlayback;
    bool m_multimediaImportPending=false;
    void refreshPdfFrames();
    bool runPdfJob(const QVariantMap &frame,std::function<QVariantMap(QByteArray)> work,
                   std::function<void(const QVariantMap &)> notify,bool requirePage);
    QVariantList m_pdfFrames;
    QString m_pdfFrameContext;
    QCache<QString,QVariantMap> m_pdfImageCache{24*1024};
    QThreadPool m_pdfWorkers;
    int m_pdfPending=0;
    bool m_pdfImportPending=false;
};
