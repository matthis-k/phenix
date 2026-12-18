#pragma once
#include <QString>
#include <QtQml/qqmlregistration.h>
#include <QObject>
#include <cstddef>
#include <cstdint>

extern "C" std::uint8_t phenix_wireframe_clipboard_format(const char *, std::size_t);

class WireframeClipboard final : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
public:
    using QObject::QObject;

    Q_INVOKABLE int format(const QString &source) const {
        constexpr qsizetype limit = 256 * 1024;
        if (source.isEmpty() || source.size() > limit) return 0;
        qsizetype i = 0;
        if (source.at(i) == QChar(0xFEFF)) ++i;
        while (i < source.size() && source.at(i).isSpace()) ++i;
        if (i == source.size() || source.at(i) != QLatin1Char('{')) return 0;
        const auto bytes = source.toUtf8();
        return phenix_wireframe_clipboard_format(bytes.constData(), bytes.size());
    }
};
