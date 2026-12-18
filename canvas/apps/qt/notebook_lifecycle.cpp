#include "canvas_item.h"
#include <QUuid>

bool CanvasItem::openDefault(){
    const auto folder=QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
    if(!QDir().mkpath(folder))return fail(tr("Could not create notebook directory"));
    const auto recovery=QSettings().value("notebook/pendingRecovery").toString();
    if(!recovery.isEmpty()&&QFileInfo::exists(recovery)&&open(QUrl::fromLocalFile(recovery))){
        QSettings().remove("notebook/pendingRecovery");
        setNotebookStatus(tr("Recovered unsaved changes"));
        return true;
    }
    return open(QUrl::fromLocalFile(defaultNotebookPath()));
}

bool CanvasItem::flushForClose(){
    if(!m_open||m_nativeReplay)return true;
    if(m_pageExportBusy||m_fileImportBusy)return false;
    return saveWithInlineEdit();
}
void CanvasItem::finishClose(){
    m_save.stop(); drainAutosave(); m_closeHandled=true;
    if(!m_recoveryPath.isEmpty()&&QSettings().value("notebook/pendingRecovery").toString()==m_recoveryPath)
        QSettings().remove("notebook/pendingRecovery");
}
void CanvasItem::preserveOnShutdown(){
    if(m_closeHandled||!m_open||m_nativeReplay||saveWithInlineEdit())return;
    const auto folder=QFileInfo(defaultNotebookPath()).absolutePath()+"/notebooks";
    if(!QDir().mkpath(folder))return;
    // Publish a fully verified new file before replacing the recovery pointer.
    const auto next=folder+"/Recovered-"+QUuid::createUuid().toString(QUuid::WithoutBraces)+".canvas";
    if(!canvas_recover_notebook(next.toUtf8().constData()))return;
    const auto previous=m_recoveryPath;
    QSettings settings;settings.setValue("notebook/pendingRecovery",next);settings.sync();
    if(settings.status()!=QSettings::NoError){rememberNotebook(next);return;}
    m_recoveryPath=next;
    if(!previous.isEmpty())QFile::remove(previous);
    setNotebookStatus(tr("Recovery copy saved on this device"));
}

bool CanvasItem::save() {
    if(m_nativeReplay)return true;
    drainAutosave();
    if (!m_open || !canvas_save())return reportSaveFailure();
    savePageView();
    m_save.stop();
    reportSaveSuccess();
    return true;
}
QString CanvasItem::saveFailureMessage()const{return tr("Could not save this notebook. Retry saving or save a separate copy.");}
bool CanvasItem::reportSaveFailure(){
    setNotebookStatus(tr("Save failed"));
    return fail(saveFailureMessage());
}
void CanvasItem::reportSaveSuccess(){
    if(!m_recoveryPath.isEmpty()&&QSettings().value("notebook/pendingRecovery").toString()==m_recoveryPath){
        QSettings().remove("notebook/pendingRecovery");
        m_recoveryPath.clear();
    }
    if(m_error==saveFailureMessage()){m_error.clear();emit errorChanged();}
    setNotebookStatus(tr("Saved on this device"));
    emit notebookPageSaved(m_pages.value("active").toString());
}
// A worker captures the latest revision at execution, not when the
// timer is armed. Keep at most one save running and one timer pending.
void CanvasItem::autosave(){
    if(!m_open||m_nativeReplay)return;
    if(m_autosaveRunning){m_autosavePending=true;return;}
    savePageView();
    const auto token=++m_autosaveToken;
    const auto revision=m_saveRevision;
    m_autosaveRunning=true;
    m_saveWorker.start([this,token,revision]{
        const bool saved=canvas_save();
        QMetaObject::invokeMethod(this,[this,token,revision,saved]{
            if(token!=m_autosaveToken)return;
            m_autosaveRunning=false;
            const bool pending=std::exchange(m_autosavePending,false);
            if(revision==m_saveRevision){
                if(saved)reportSaveSuccess();
                else reportSaveFailure();
            }
            // A more recent edit has its own debounce timer. If that
            // already fired during this save, flush its latest revision.
            if(pending&&!m_save.isActive())autosave();
        },Qt::QueuedConnection);
    });
}
void CanvasItem::drainAutosave(){
    ++m_autosaveToken; // Ignore an already queued completion.
    m_saveWorker.waitForDone();
    m_autosaveRunning=m_autosavePending=false;
}
void CanvasItem::queueDocumentSave(){
    ++m_saveRevision;
    setNotebookStatus(tr("Saving…"));
    m_save.start();
}
