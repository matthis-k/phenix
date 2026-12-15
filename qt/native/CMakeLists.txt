cmake_minimum_required(VERSION 3.21)
project(PhenixHints VERSION 0.1.0 LANGUAGES CXX)

find_package(Qt6 6.8 REQUIRED COMPONENTS Core Qml)
qt_standard_project_setup(REQUIRES 6.8)
set(QML_INSTALL_DIR "lib/qt-6/qml" CACHE STRING "QML import path inside the install prefix")

qt_add_qml_module(phenix_hints
    URI Phenix.Hints
    VERSION 1.0
    OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/qml/Phenix/Hints"
    SOURCES phenixhints.h
)
target_link_libraries(phenix_hints PRIVATE Qt6::Core Qt6::Qml)
install(TARGETS phenix_hints phenix_hintsplugin
    LIBRARY DESTINATION "${QML_INSTALL_DIR}/Phenix/Hints")
set_target_properties(phenix_hintsplugin PROPERTIES INSTALL_RPATH "$ORIGIN")
install(DIRECTORY "${CMAKE_BINARY_DIR}/qml/Phenix/Hints/"
    DESTINATION "${QML_INSTALL_DIR}/Phenix/Hints"
    FILES_MATCHING PATTERN "qmldir" PATTERN "*.qmltypes")
