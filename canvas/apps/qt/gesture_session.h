#pragma once

#include "canvas_app.h"
#include <QJsonObject>
#include <QString>
#include <cstddef>
#include <utility>
#include <vector>

// The gesture keeps its resolved tool and full input until commit. Preview
// consumers see only the unaccepted suffix, or the full stream after a reset.
class CanvasGestureSession {
public:
    struct PreviewTail {
        const CanvasPointerSample *samples;
        std::size_t count;
        qint64 epoch;
        std::size_t offset;
    };

    void begin(QString tool, QJsonObject invocation) {
        m_tool = std::move(tool);
        m_invocation = std::move(invocation);
        clearSamples();
        nextEpoch();
    }

    void append(const CanvasPointerSample &sample) { m_samples.push_back(sample); }

    void clear() {
        m_invocation = {};
        clearSamples();
    }

    const QString &tool() const { return m_tool; }
    const QJsonObject &invocation() const { return m_invocation; }
    const std::vector<CanvasPointerSample> &samples() const { return m_samples; }

    qint64 epoch() const { return m_epoch; }
    qint64 nextEpoch() { return ++m_epoch; }

    PreviewTail previewTail() const {
        const auto count = m_samples.size() - m_sent;
        return {count ? m_samples.data() + m_sent : nullptr, count, m_epoch, m_sent};
    }

    void acceptPreview() { m_sent = m_samples.size(); }
    void restartPreview() { m_sent = 0; }

private:
    void clearSamples() {
        m_samples.clear();
        restartPreview();
    }

    QString m_tool;
    QJsonObject m_invocation;
    std::vector<CanvasPointerSample> m_samples;
    qint64 m_epoch = 0;
    std::size_t m_sent = 0;
};
