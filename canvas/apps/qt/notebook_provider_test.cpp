#include "notebook_provider.h"
#include <QBuffer>
#include <QFile>
#include <QTemporaryDir>
#include <memory>

int main(){
    QTemporaryDir directory;
    const auto name=directory.filePath("provider.canvas");
    QByteArray data(160000,'a');
    QBuffer source(&data);source.open(QIODevice::ReadOnly);
    bool corrupt=false,refuseRead=false;
    int writes=0,opens=0;
    auto open=[&](QIODevice::OpenMode mode){
        ++opens;
        if(mode.testFlag(QIODevice::WriteOnly))++writes;
        if(corrupt&&opens==3){QFile damaged(name);damaged.open(QIODevice::WriteOnly);damaged.write("bad");}
        auto f=std::make_unique<QFile>(name);
        if((refuseRead&&mode==QIODevice::ReadOnly)||!f->open(mode))f.reset();
        return f;
    };
    auto reset=[&]{opens=writes=0;source.seek(0);QFile f(name);return f.open(QIODevice::WriteOnly|QIODevice::Truncate);};
    std::atomic_bool stop{false};
    if(!reset()||!canvas_notebook::publishNew(source,open,stop)||writes!=1)return 1;
    writes=0;source.seek(0);
    if(canvas_notebook::publishNew(source,open,stop)||writes!=0)return 2;
    QFile copy(name);if(!copy.open(QIODevice::ReadOnly)||copy.readAll()!=data)return 3;copy.close();
    corrupt=true;
    if(!reset()||canvas_notebook::publishNew(source,open,stop))return 4;
    corrupt=false;refuseRead=true;
    if(!reset()||canvas_notebook::publishNew(source,open,stop)||writes)return 5;
    return 0;
}
