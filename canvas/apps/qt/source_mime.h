#pragma once

// A file picker and a clipboard URL report where bytes came from, not
// what they contain. Use the same bounded content probe for either source.
#include <QMimeDatabase>
#include <QStringConverter>

namespace canvas_source {
inline constexpr qsizetype maxTextBytes=256*1024;

inline QString inferMime(const QByteArray &prefix) {
    auto mime=QMimeDatabase().mimeTypeForData(prefix).name();
    if(mime=="application/ogg"){
        if(prefix.contains("OpusHead"))return QStringLiteral("audio/opus");
        if(prefix.contains("vorbis"))return QStringLiteral("audio/ogg");
        if(prefix.contains("theora"))return QStringLiteral("video/ogg");
    }
    return mime;
}

inline bool mayBeText(const QString &mime) {
    return mime.startsWith("text/")||mime=="application/json"||mime=="application/octet-stream";
}

inline QString decodeText(const QByteArray &bytes) {
    if(bytes.size()>maxTextBytes||bytes.contains('\0'))return {};
    QStringDecoder decoder(QStringDecoder::Utf8,QStringConverter::Flag::Stateless);
    const QString text=decoder(bytes);
    if(decoder.hasError())return {};
    for(const auto ch:text)
        if(ch.category()==QChar::Other_Control&&ch!=u'\n'&&ch!=u'\r'&&ch!=u'\t')return {};
    return text.trimmed().isEmpty()?QString{}:text;
}
}
