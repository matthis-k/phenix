#pragma once
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QFileInfo>
#include <QStringConverter>
#include <QUrl>
#include <QtQml/qqmlregistration.h>

extern "C" bool phenix_diagram_accepts_mermaid(const char *, size_t);

extern "C" size_t phenix_diagram_targets(const char *, size_t, char *, size_t);

class MermaidClipboard final : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
public:
    using QObject::QObject;
    Q_INVOKABLE QVariantList targets(const QVariantMap &payload) const {
        const auto input=QJsonDocument::fromVariant(payload).toJson(QJsonDocument::Compact);
        QByteArray output(512 * 1024, Qt::Uninitialized);
        const auto n=phenix_diagram_targets(input.constData(),input.size(),output.data(),output.size());
        return n ? QJsonDocument::fromJson(QByteArray::fromRawData(output.constData(),n)).array().toVariantList() : QVariantList{};
    }
    Q_INVOKABLE QString source(const QString &text, const QUrl &url) const {
        constexpr qint64 limit = 256 * 1024;
        if (!url.isEmpty()) {
            if (!url.isLocalFile() || !url.host().isEmpty()) return {};
            const QFileInfo info(url.toLocalFile());
            const auto ext = info.suffix().toLower();
            if ((ext != QStringLiteral("mmd") && ext != QStringLiteral("mermaid")) ||
                !info.isFile() || info.isSymLink() || info.size() > limit) return {};
            QFile file(info.filePath());
            if (!file.open(QIODevice::ReadOnly)) return {};
            const auto bytes = file.read(limit + 1);
            if (bytes.size() > limit || file.error() != QFileDevice::NoError) return {};
            QStringDecoder decode(QStringDecoder::Utf8, QStringConverter::Flag::Stateless);
            const auto decoded = QString(decode(bytes));
            return !decode.hasError() && phenix_diagram_accepts_mermaid(bytes.constData(), bytes.size())
                ? decoded : QString{};
        }
        if (text.isEmpty() || text.size() > limit) return {};
        const auto bytes = text.toUtf8();
        return phenix_diagram_accepts_mermaid(bytes.constData(), bytes.size()) ? text : QString{};
    }
};
