# The same pure-QML library is loaded by the shell and linked into Canvas,
# including Android. CMake generates the qmldir for the static module.
file(GLOB style_components CONFIGURE_DEPENDS RELATIVE "${CMAKE_CURRENT_SOURCE_DIR}" "*.qml" "*.js")
set_source_files_properties(Metrics.qml PhenixConfig.qml PROPERTIES QT_QML_SINGLETON_TYPE TRUE)
qt_add_qml_module(phenix_style STATIC
    URI Phenix.Style
    VERSION 1.0
    RESOURCE_PREFIX /qt/qml
    QML_FILES ${style_components}
)
target_link_libraries(phenix_style PRIVATE Qt6::Quick Qt6::QuickControls2)
