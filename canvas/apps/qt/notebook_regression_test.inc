    if (qEnvironmentVariableIsSet("CANVAS_TEST_FAILED_CLOSE")) {
        if (!canvas->save()) return 8;
        const auto saveCopy = [&](const QUrl &copy, bool recovery) {
            bool done = false, saved = false;
            const auto connection = QObject::connect(canvas, &CanvasItem::notebookCopyFinished, canvas,
                [&](bool ok, const QUrl &url) { if (url == copy) { done = true; saved = ok; } });
            const bool started = canvas->saveNotebookCopy(copy, recovery);
            for (int i = 0; started && !done && i < 1000; ++i) {
                QCoreApplication::processEvents(); QThread::msleep(5);
            }
            QObject::disconnect(connection);
            return saved;
        };
        const QString moved = dir.filePath("moved.canvas");
        if (!QFile::rename(fixture.toLocalFile(), moved)) return 8;
        const auto cleanCopy = QUrl::fromLocalFile(dir.filePath("clean-copy.canvas"));
        if (!QFile::copy(dir.filePath("blank.canvas"), fixture.toLocalFile()) ||
            !check(!canvas->save(), "Save reports a replaced file even before the next edit") ||
            !saveCopy(cleanCopy, false) || !QFile::remove(fixture.toLocalFile())) return 8;
        canvas->setTool(pen);
        drag({670,245}, {670,295});
        if (!check(canvas->frameRows("phenix.ink.stroke").size() == 7, "unsaved seventh stroke exists")) return 8;
        if (!check(!window->close() && window->isVisible(), "native close is vetoed after a failed save")) return 8;
        settle();
        auto *guard = window->findChild<QObject*>("notebookCloseGuard");
        if (!check(guard && guard->property("visible").toBool(), "the recovery choices are visible")) return 8;
        if (!click("keepEditingAfterSaveFailure") || guard->property("visible").toBool()) return 8;
        const auto copy = QUrl::fromLocalFile(dir.filePath("saved-copy.canvas"));
        if (!check(saveCopy(copy, true) && !QFileInfo::exists(fixture.toLocalFile()), "save a separate copy after losing the original path")) return 8;
        if (!QFile::rename(moved, fixture.toLocalFile()) || !canvas->open(cleanCopy) ||
            !check(canvas->frameRows("phenix.ink.stroke").size() == 6, "ordinary editable copy uses the open notebook after replacement")) return 8;
        if (!canvas->open(copy)) return 8;
        return check(canvas->frameRows("phenix.ink.stroke").size() == 7, "the reopened copy contains all seven strokes") ? 0 : 8;
    }
    if (qEnvironmentVariableIsSet("CANVAS_TEST_SIBLING_EXPORT")) {
        if (!canvas->save() || !canvas->addNotebookPage({{"size", "infinite"}})) return 8;
        if (!canvas_view(R"({"scale":1,"offset":{"x":0,"y":0}})")) return 8;
        canvas->extensionViewChanged();
        const auto hasInk = [](const QImage &frame, QRect region) {
            region = region.intersected(frame.rect());
            int count = 0;
            for (int y = region.top(); y <= region.bottom(); ++y) {
                for (int x = region.left(); x <= region.right(); ++x) {
                    const auto c = frame.pixelColor(x, y);
                    if (c.alpha() > 150 && c.red() > 140 && c.red() - c.green() > 60 && c.red() - c.blue() > 60 && ++count > 10) return true;
                }
            }
            return false;
        };
        QVector<QRectF> boxes;
        QRectF extent;
        for (int count = 1; count <= 24; ++count) {
            const int i = count - 1;
            if (!position("Roof", {100.+220.*(i%4), 80.+190.*(i/4)}, subject, 125)) return 8;
            const auto row = last();
            const auto t = row.value("transform").toList();
            const auto params = row.value("payload").toMap();
            if (t.size() != 6) return 8;
            const QRectF box(t[4].toDouble(), t[5].toDouble(), params.value("width").toDouble(), params.value("height").toDouble());
            boxes.append(box); extent = extent.united(box);
            if (count != 12 && count != 13 && count != 24) continue;
            const QRectF crop = extent.adjusted(-6,-6,6,6);
            const auto live = image(await(row));
            if (!check(hasInk(live, live.rect()), "live camera contains source ink")) return 8;
            for (const QString &format : {QStringLiteral("png"), QStringLiteral("pdf")}) {
                const auto url = QUrl::fromLocalFile(dir.filePath(QString("siblings-%1.%2").arg(count).arg(format)));
                bool complete = false, ok = false;
                const auto connection = QObject::connect(canvas, &CanvasItem::pageExportFinished, canvas,
                    [&](bool success, const QUrl &out) { if (out == url) { complete = true; ok = success; } });
                const bool started = canvas->exportPages(url, format, {}, crop, false);
                for (int n=0; started && !complete && n<3000; ++n) {
                    QCoreApplication::processEvents(); QThread::msleep(5);
                }
                QObject::disconnect(connection);
                if (!check(ok, "page export finished")) return 8;
                QImage rendered;
                QRectF target;
                if (format == "png") {
                    rendered = QImage(url.toLocalFile()); target = rendered.rect();
                } else {
#ifndef Q_OS_ANDROID
                    QPdfDocument pdf(nullptr);
                    if (pdf.load(url.toLocalFile()) != QPdfDocument::Error::None || pdf.pageCount() != 1) return 8;
                    const auto points = pdf.pagePointSize(0);
                    rendered = pdf.render(0, points.scaled(QSizeF(1800,1800), Qt::KeepAspectRatio).toSize());
                    target = rendered.rect();
                    const double inset = 8. * 72. / 25.4 * rendered.width() / points.width();
                    target.adjust(inset, inset, -inset, -inset);
                    const auto fitted = crop.size().scaled(target.size(), Qt::KeepAspectRatio);
                    target = QRectF(target.center()-QPointF(fitted.width()/2., fitted.height()/2.), fitted);
#else
                    continue;
#endif
                }
                if (rendered.isNull()) return 8;
                int withInk = 0;
                for (const auto &cameraBox : boxes) {
                    const auto interior = cameraBox.adjusted(3,3,-3,-3);
                    const auto x = target.width()/crop.width(), y = target.height()/crop.height();
                    const QRectF pixels(target.x()+(interior.x()-crop.x())*x, target.y()+(interior.y()-crop.y())*y,
                                        interior.width()*x, interior.height()*y);
                    withInk += hasInk(rendered, pixels.toAlignedRect());
                }
                std::fprintf(stderr, "%s export: %d / %d camera interiors contain source ink\n", qPrintable(format), withInk, count);
                if (withInk != count) return 8;
            }
        }
        return 0;
    }
