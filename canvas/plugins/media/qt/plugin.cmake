find_package(Qt6 6.8 QUIET COMPONENTS Multimedia)
if(NOT ANDROID)
    find_package(Qt6 6.8 REQUIRED COMPONENTS Pdf)
    find_package(Qt6 6.8 QUIET COMPONENTS WebEngineQuick)
endif()
phenix_canvas_plugin(
    SLOTS frames=MediaFramePresenter.qml
    QML MediaFramePresenter.qml MultimediaFrameView.qml PdfFrameView.qml PdfImportPanel.qml ResourceLibrary.qml ResourceSourcePicker.qml
    SOURCES media_frame_runtime.h canvas_resources.cpp canvas_live_views.cpp canvas_multimedia.cpp canvas_web_media.cpp canvas_youtube.cpp
        canvas_youtube_preview.cpp youtube_android.cpp pdf_frame_runtime.cpp pdf_import.cpp
    ANDROID android)
if(NOT ANDROID)
    phenix_canvas_plugin(LIBRARIES Qt6::Pdf)
endif()
if(TARGET Qt6::Multimedia)
    phenix_canvas_plugin(
        QML MultimediaFramePlayer.qml
        SOURCES software_video_item.h
        LIBRARIES Qt6::Multimedia
        DEFINITIONS CANVAS_VIDEO_POSTER)
endif()
if(TARGET Qt6::WebEngineQuick AND NOT ANDROID)
    phenix_canvas_plugin(
        QML YouTubeDesktopPlayer.qml
        SOURCES media_desktop_init.cpp
        LIBRARIES Qt6::WebEngineQuick
        DEFINITIONS CANVAS_DESKTOP_YOUTUBE
        STARTUP phenixMediaConfigureDesktopGraphics)
endif()
