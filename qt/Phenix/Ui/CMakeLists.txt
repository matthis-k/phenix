# Also used by Canvas, including static Android builds.
qt_add_qml_module(phenix_ui STATIC
    URI Phenix.Ui
    VERSION 1.0
    RESOURCE_PREFIX /qt/qml
    QML_FILES EdgeDragHandle.qml EdgeDragHandler.qml
)
target_link_libraries(phenix_ui PRIVATE Qt6::Quick)
