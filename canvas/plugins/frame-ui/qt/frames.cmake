# Shared frame presenter primitives, with no dependency on the Media plugin.
set(PHENIX_FRAME_UI_QML)
foreach(_frame_qml FramePlacementLayer.qml FramePresenterHost.qml FramesIndex.qml)
    set(_source "${CMAKE_CURRENT_LIST_DIR}/${_frame_qml}")
    set_source_files_properties("${_source}" PROPERTIES QT_RESOURCE_ALIAS "${_frame_qml}")
    list(APPEND PHENIX_FRAME_UI_QML "${_source}")
endforeach()
