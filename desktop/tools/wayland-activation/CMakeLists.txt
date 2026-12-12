cmake_minimum_required(VERSION 3.21)
project(PhenixWaylandActivation LANGUAGES CXX)

find_package(Qt6 REQUIRED COMPONENTS Core Gui Qml)
find_package(KF6WindowSystem 6.19 REQUIRED)
qt_standard_project_setup(REQUIRES 6.8)

qt_add_qml_module(phenixwayland
    URI Phenix.Wayland
    VERSION 1.0
    OUTPUT_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/Phenix/Wayland"
    SOURCES activationbroker.hpp activationbroker.cpp
)
target_link_libraries(phenixwayland PRIVATE Qt6::Gui Qt6::Qml KF6::WindowSystem)
set_target_properties(phenixwaylandplugin PROPERTIES INSTALL_RPATH "$ORIGIN")

install(TARGETS phenixwayland phenixwaylandplugin LIBRARY DESTINATION share/phenix-qml/Phenix/Wayland)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/Phenix/Wayland/qmldir"
    DESTINATION share/phenix-qml/Phenix/Wayland)
