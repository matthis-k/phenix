#pragma once
#include <QCryptographicHash>
#include <QIODevice>
#include <atomic>

namespace canvas_notebook {
// Opaque providers can truncate at open and may not support replacing atomically.
// Acknowledgement requires reading the final file back after the writer closes.
template<class Open>
bool publishNew(QIODevice &source, Open open, const std::atomic_bool &stopping) {
    {
        auto existing=open(QIODevice::ReadOnly);
        char byte;
        if(!existing || existing->read(&byte,1)!=0) return false;
    }
    auto output=open(QIODevice::WriteOnly | QIODevice::Truncate);
    if(!output) return false;
    QByteArray buffer(65536,Qt::Uninitialized);
    QCryptographicHash expected(QCryptographicHash::Sha256);
    qint64 size=0;
    while(!stopping.load()) {
        const auto count=source.read(buffer.data(),buffer.size());
        if(count<0) return false;
        if(count==0) break;
        if(output->write(buffer.constData(),count)!=count) return false;
        expected.addData(QByteArrayView(buffer.constData(),count));
        size+=count;
    }
    if(stopping.load() || !output->flush()) return false;
    output.reset();
    auto saved=open(QIODevice::ReadOnly);
    if(!saved) return false;
    QCryptographicHash actual(QCryptographicHash::Sha256);
    qint64 remaining=size;
    while(!stopping.load()) {
        const auto count=saved->read(buffer.data(),buffer.size());
        if(count<0 || count>remaining) return false;
        if(count==0) return remaining==0 && actual.result()==expected.result();
        actual.addData(QByteArrayView(buffer.constData(),count));
        remaining-=count;
    }
    return false;
}
}
