                    // Exercise the common placement lifecycle with several real
                    // providers mounted on one page. No network media requests.
                    if(!check(invoke("framesIndexPanel","close")&&
                       canvas_view(R"({"scale":1,"offset":{"x":0,"y":0}})"),"return from the index to the canvas"))return 8;
                    canvas->extensionViewChanged();
                    constexpr auto pdfType="phenix.media.pdf-frame";
                    constexpr auto mediaType="phenix.media.playback-frame";
                    constexpr auto wireType="phenix.wireframe.screen";
                    constexpr auto previewType="phenix.layers.viewport-frame";
                    const auto page=canvas->notebookPages().value("active").toString();
                    auto all=[&]{return canvas->indexPlacements({board,diagram,pdfType,mediaType,wireType,previewType});};
                    const auto pdfPath=dir.filePath("Two pages.pdf");
                    {
                        QPdfWriter pdf(pdfPath);
                        pdf.setResolution(72);
                        QPainter paint(&pdf);
                        if(!paint.isActive())return 8;
                        paint.drawText(QPoint(90,120),"First page");
                        if(!pdf.newPage())return 8;
                        paint.drawText(QPoint(90,120),"Second page");
                    }
                    if(!canvas->action(layers,QVariantMap{{"op","page"}}))return 8;
                    // Seed real persisted resources without opening native
                    // file dialogs; the interactive viewers below are genuine.
                    const auto pdf=canvas_detail::pluginRequest("media.pdf.create",
                        {{"source",pdfPath},{"rect",QVariantList{155,485,210,231}},{"page_count",2},{"page",0}});
                    if(!check(pdf.value("ok").toBool(),"seed a two-page PDF frame")){qWarning()<<pdf;return 8;}
                    const auto web=canvas_detail::pluginRequest("media.playback.create",
                        {{"kind","web_image"},{"url","https://example.invalid/review.gif"},{"rect",QVariantList{625,485,235,185}}});
                    if(!check(web.value("ok").toBool(),"seed an unloaded web-image frame")){qWarning()<<web;return 8;}
                    const auto youtube=canvas_detail::pluginRequest("media.playback.create",
                        {{"kind","youtube"},{"video_id","dQw4w9WgXcQ"},{"rect",QVariantList{895,465,300,230}}});
                    if(!check(youtube.value("ok").toBool(),"add an unloaded YouTube frame")){qWarning()<<youtube;return 8;}
                    canvas->extensionDocumentChanged();
                    if(!check(canvas->action("phenix.wireframe.edit",QVariantMap{{"action","demo"},{"at",QVariantList{95.,115.}}}),
                              "add a wireframe to the same notebook")){qWarning()<<canvas->error();return 8;}
                    if(!check(canvas->action(layers,QVariantMap{{"op","add_viewport"},{"name","Board view"},
                        {"screen",QVariantMap{{"x",690.},{"y",718.}}},{"width",220},
                        {"target",QVariantMap{{"page_id",page},{"center",QVariantList{560.,240.}},
                            {"size",QVariantList{245.,180.}},{"rotation",0.}}}}),
                        "add a live viewport to the mixed page")){qWarning()<<canvas->error();return 8;}
                    settle();
                    if(!check(all().size()==8&&visible("mermaidFrameDiagramTab")&&visible("pdf-frame-next"),
                        "eight mixed placements coexist with active native PDF and Mermaid controls"))return 8;
                    if(!click("pdf-frame-next"))return 8;
                    const auto currentPdf=[&]{return canvas->frameRows(pdfType).first().toMap().value("payload").toMap().value("page").toInt();};
                    if(!check(currentPdf()==1,"PDF page turn changes only its own placement"))return 8;
                    const auto pdfRow=canvas->frameRows(pdfType).first().toMap();
                    auto renamed=canvas->managePlacement(pdfRow.value("context").toString(),
                        pdfRow.value("id").toString(),"rename","Mixed PDF");
                    if(!check(renamed.value("ok").toBool()&&all().size()==8&&currentPdf()==1,
                        "shared management preserves the PDF page and neighbouring placements"))return 8;
                    canvas->undo();settle();
                    if(!check(all().size()==8&&currentPdf()==1&&shot("qt-mixed-frames"),
                        "undo of rename leaves neighbouring providers intact"))return 8;
                    if(!canvas->save()||!canvas->open(fixture))return 8;
                    settle();
                    if(!check(all().size()==8&&currentPdf()==1,
                        "all eight mixed placements and the PDF page survive notebook reopen"))return 8;
