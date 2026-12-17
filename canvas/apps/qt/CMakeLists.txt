cmake_minimum_required(VERSION 3.21)
project(PhenixCanvas LANGUAGES C CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
find_package(Qt6 6.8 REQUIRED COMPONENTS Quick QuickControls2 Svg ShaderTools)
# Qt 6.10 separates private imported targets into their own packages.
# Qt 6.8 exposes GuiPrivate alongside Gui. Both require the same QRhi API.
if(NOT TARGET Qt6::GuiPrivate)
    find_package(Qt6 REQUIRED COMPONENTS GuiPrivate)
endif()
if(NOT ANDROID)
    find_package(Qt6 6.8 REQUIRED COMPONENTS Pdf)
endif()
qt_standard_project_setup(REQUIRES 6.8)
# One canonical QML source for the Shell and Canvas. Nix supplies the
# revision-pinned directory; ordinary CMake builds can fetch the same revision.
set(PHENIX_UI_QML_DIR "$ENV{PHENIX_UI_QML_DIR}" CACHE PATH "Pinned Phenix.Ui module source")
if(NOT PHENIX_UI_QML_DIR)
    include(FetchContent)
    FetchContent_Declare(phenix_ui_source
        GIT_REPOSITORY https://github.com/matthis-k/phenix-de.git
        GIT_TAG d3a6df1361a604204e32ea4182744b062be87bd9
        GIT_SHALLOW FALSE
        SOURCE_SUBDIR configs/phenix-shell/style/Phenix/Ui
    )
    FetchContent_GetProperties(phenix_ui_source)
    if(NOT phenix_ui_source_POPULATED)
        FetchContent_Populate(phenix_ui_source)
    endif()
    set(PHENIX_UI_QML_DIR "${phenix_ui_source_SOURCE_DIR}/configs/phenix-shell/style/Phenix/Ui")
endif()
add_subdirectory("${PHENIX_UI_QML_DIR}" "${CMAKE_CURRENT_BINARY_DIR}/Phenix/Ui")
find_program(CARGO cargo REQUIRED)
get_filename_component(REPO "${CMAKE_CURRENT_SOURCE_DIR}/../.." ABSOLUTE)
set(RUST_TARGET_DIR "${CMAKE_CURRENT_BINARY_DIR}/cargo-target")
set(RUST_ENV "CARGO_TARGET_DIR=${RUST_TARGET_DIR}")
set(RUST_ARGS)
set(RUST_OUTPUT "${RUST_TARGET_DIR}/release")
if(ANDROID)
    if(ANDROID_ABI STREQUAL "arm64-v8a")
        set(RUST_TRIPLE aarch64-linux-android)
    elseif(ANDROID_ABI STREQUAL "x86_64")
        set(RUST_TRIPLE x86_64-linux-android)
    else()
        message(FATAL_ERROR "Unsupported Android ABI: ${ANDROID_ABI}")
    endif()
    string(TOUPPER "${RUST_TRIPLE}" RUST_UPPER)
    string(REPLACE "-" "_" RUST_UPPER "${RUST_UPPER}")
    string(REPLACE "-" "_" RUST_LOWER "${RUST_TRIPLE}")
    get_filename_component(NDK_BIN "${CMAKE_C_COMPILER}" DIRECTORY)
    # Qt's Android toolchain can report CMAKE_SYSTEM_VERSION=1, not the
    # actual Android API. Use the shared app minimum explicitly.
    set(CANVAS_ANDROID_MIN_SDK 26 CACHE STRING "Minimum Android API")
    set(NDK_CLANG "${NDK_BIN}/${RUST_TRIPLE}${CANVAS_ANDROID_MIN_SDK}-clang")
    if(NOT EXISTS "${NDK_CLANG}")
        message(FATAL_ERROR "NDK compiler not found: ${NDK_CLANG}")
    endif()
    list(APPEND RUST_ENV "CARGO_TARGET_${RUST_UPPER}_LINKER=${NDK_CLANG}"
        "CC_${RUST_LOWER}=${NDK_CLANG}" "AR_${RUST_LOWER}=${NDK_BIN}/llvm-ar")
    list(APPEND RUST_ARGS --target "${RUST_TRIPLE}")
    set(RUST_OUTPUT "${RUST_TARGET_DIR}/${RUST_TRIPLE}/release")
endif()
set(RUST_ARCHIVE "${RUST_OUTPUT}/${CMAKE_STATIC_LIBRARY_PREFIX}canvas_app${CMAKE_STATIC_LIBRARY_SUFFIX}")
add_custom_target(canvas_rust
    COMMAND "${CMAKE_COMMAND}" -E env ${RUST_ENV} "${CARGO}" build --release --locked -p canvas-app ${RUST_ARGS}
    WORKING_DIRECTORY "${REPO}"
    BYPRODUCTS "${RUST_ARCHIVE}"
    VERBATIM)
add_library(canvas_app STATIC IMPORTED GLOBAL)
set_target_properties(canvas_app PROPERTIES IMPORTED_LOCATION "${RUST_ARCHIVE}")
add_dependencies(canvas_app canvas_rust)
qt_add_executable(phenix-canvas main.cpp canvas_item.h construction_icon_provider.h textured_mesh_item.h)
# Flat contact attributes need modern GLSL, and the Qt Quick renderer
# expects a batchable vertex shader variant even for custom materials.
qt_add_shaders(phenix-canvas "canvas_contact_shaders" BATCHABLE
    GLSL "300 es,330,440" PREFIX "/canvas"
    FILES shaders/contact.vert shaders/contact.frag)
add_dependencies(phenix-canvas canvas_rust)
target_include_directories(phenix-canvas PRIVATE "${REPO}/crates/canvas-app/include")
target_link_libraries(phenix-canvas PRIVATE canvas_app Qt6::Quick Qt6::QuickControls2 Qt6::Svg phenix_uiplugin)
# Native accumulation is part of the renderer, not a build option.
target_link_libraries(phenix-canvas PRIVATE Qt6::GuiPrivate)
set(CANVAS_BUILD_REVISION "" CACHE STRING "Source revision for build identification")
if(NOT CANVAS_BUILD_REVISION)
    execute_process(COMMAND git rev-parse --short=12 HEAD WORKING_DIRECTORY "${REPO}" OUTPUT_VARIABLE CANVAS_BUILD_REVISION OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
endif()
if(NOT CANVAS_BUILD_REVISION)
    set(CANVAS_BUILD_REVISION "local")
endif()
string(SUBSTRING "${CANVAS_BUILD_REVISION}" 0 12 CANVAS_BUILD_SHORT)
target_compile_definitions(phenix-canvas PRIVATE CANVAS_BUILD_REVISION="${CANVAS_BUILD_SHORT}")
if(NOT ANDROID)
    target_link_libraries(phenix-canvas PRIVATE Qt6::Pdf)
endif()
if(ANDROID)
    set(CANVAS_ANDROID_VERSION_CODE 1 CACHE STRING "Monotonic Android build number")
    target_link_libraries(phenix-canvas PRIVATE log android dl m atomic unwind)
    set_target_properties(phenix-canvas PROPERTIES
        QT_ANDROID_PACKAGE_SOURCE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/android"
        QT_ANDROID_PACKAGE_NAME "dev.phenix.canvas.qtpreview"
        QT_ANDROID_MIN_SDK_VERSION ${CANVAS_ANDROID_MIN_SDK}
        QT_ANDROID_TARGET_SDK_VERSION 35
        QT_ANDROID_VERSION_NAME "0.1.0-${CANVAS_BUILD_SHORT}"
        QT_ANDROID_VERSION_CODE "${CANVAS_ANDROID_VERSION_CODE}"
    )
    target_link_options(phenix-canvas PRIVATE "-Wl,-z,max-page-size=16384")
elseif(UNIX AND NOT APPLE)
    target_link_libraries(phenix-canvas PRIVATE dl pthread m rt util)
elseif(APPLE)
    target_link_libraries(phenix-canvas PRIVATE "-framework Security" "-framework CoreFoundation" "-framework SystemConfiguration")
elseif(WIN32)
    target_link_libraries(phenix-canvas PRIVATE ws2_32 userenv bcrypt ntdll advapi32)
endif()
qt_add_qml_module(phenix-canvas
    URI Phenix.Canvas
    VERSION 1.0
    QML_FILES Main.qml
    RESOURCE_PREFIX /qt/qml
)
install(TARGETS phenix-canvas RUNTIME DESTINATION bin BUNDLE DESTINATION . LIBRARY DESTINATION lib)
if(NOT ANDROID)
    enable_testing()
    add_test(NAME canvas-qt-smoke COMMAND phenix-canvas --smoke-test)
    set_tests_properties(canvas-qt-smoke PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")
    add_test(NAME canvas-qt-shell COMMAND phenix-canvas --shell-test)
    set_tests_properties(canvas-qt-shell PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")
    foreach(kind mouse keyboard pen touch trackpad mixed media parity)
        add_test(NAME canvas-input-${kind} COMMAND phenix-canvas --input-scenario ${kind})
        set_tests_properties(canvas-input-${kind} PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")
    endforeach()
endif()
