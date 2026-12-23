cmake_minimum_required(VERSION 3.21)
project(PhenixCanvas LANGUAGES C CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
# Qt's official 16 KiB-capable Android kits start at 6.10.
set(canvas_qt_minimum 6.8)
if(ANDROID)
    set(canvas_qt_minimum 6.10)
endif()
find_package(Qt6 ${canvas_qt_minimum} REQUIRED COMPONENTS Quick QuickControls2 Svg ShaderTools Network)
# Qt 6.10 separates private imported targets into their own packages.
# Qt 6.8 exposes GuiPrivate alongside Gui. Both require the same QRhi API.
if(NOT TARGET Qt6::GuiPrivate)
    find_package(Qt6 REQUIRED COMPONENTS GuiPrivate)
endif()
qt_standard_project_setup(REQUIRES 6.8)
# One canonical QML source for the Shell and Canvas. Nix supplies the
# revision-pinned directory; ordinary CMake builds can fetch the same revision.
set(PHENIX_UI_QML_DIR "$ENV{PHENIX_UI_QML_DIR}" CACHE PATH "Pinned Phenix.Ui module source")
if(NOT PHENIX_UI_QML_DIR)
    include(FetchContent)
    FetchContent_Declare(phenix_ui_source
        GIT_REPOSITORY https://github.com/matthis-k/phenix-qt-lib.git
        GIT_TAG 30d80e637fa3a2861224b81edfca045e7ce3be25
        GIT_SHALLOW FALSE
        SOURCE_SUBDIR Phenix/Ui
    )
    FetchContent_GetProperties(phenix_ui_source)
    if(NOT phenix_ui_source_POPULATED)
        FetchContent_Populate(phenix_ui_source)
    endif()
    set(PHENIX_UI_QML_DIR "${phenix_ui_source_SOURCE_DIR}/Phenix/Ui")
endif()
add_subdirectory("${PHENIX_UI_QML_DIR}" "${CMAKE_CURRENT_BINARY_DIR}/Phenix/Ui")
find_program(CARGO cargo REQUIRED)
get_filename_component(REPO "${CMAKE_CURRENT_SOURCE_DIR}/../.." ABSOLUTE)
include("${REPO}/plugins/frame-ui/qt/frames.cmake")
include("${REPO}/plugins/media/qt/media-presenters.cmake")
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
qt_add_executable(phenix-canvas main.cpp notebook_lifecycle.cpp canvas_input_events.cpp canvas_build_revision.cpp canvas_diagnostic.cpp canvas_notebook_io.cpp canvas_page_renderer.cpp canvas_scene_sync.cpp canvas_saved_views.cpp "${REPO}/plugins/layers/qt/viewport_renderer.cpp" ${PHENIX_MEDIA_SOURCES} system_appearance.cpp system_appearance.h canvas_item.h preview_image.h page_swipe.h construction_icon_provider.h textured_mesh_item.h)
# Keep the action glyphs at the same relative import path in source fixtures
# and in the flat presenter QML resource layout.
qt_add_resources(phenix-canvas "canvas_frame_action_glyphs"
    PREFIX "/qt/qml" BASE "${REPO}/plugins"
    FILES "${REPO}/plugins/frame-ui/qt/VectorAction.qml"
          "${REPO}/plugins/frame-ui/qt/FrameGlyphs.js")

if(ANDROID)
    set(_verification_default OFF)
else()
    set(_verification_default ON)
endif()
option(CANVAS_BUILD_VERIFICATION "Include developer/CI verification commands" ${_verification_default})
if(CANVAS_BUILD_VERIFICATION)
    target_sources(phenix-canvas PRIVATE qt_verification_runner.cpp canvas_verification.cpp canvas_control.cpp)
    target_compile_definitions(phenix-canvas PRIVATE CANVAS_BUILD_VERIFICATION)
endif()
# Flat contact attributes need modern GLSL, and the Qt Quick renderer
# expects a batchable vertex shader variant even for custom materials.
qt_add_shaders(phenix-canvas "canvas_contact_shaders" BATCHABLE
    GLSL "300 es,330,440" PREFIX "/canvas"
    FILES shaders/contact.vert shaders/contact.frag)
add_dependencies(phenix-canvas canvas_rust)
target_include_directories(phenix-canvas PRIVATE "${REPO}/crates/canvas-app/include" "${CMAKE_CURRENT_SOURCE_DIR}" "${PHENIX_MEDIA_QT_DIR}" "${REPO}/plugins/diagram/qt" "${REPO}/plugins/frame-ui/qt" "${REPO}/plugins/wireframe/qt")
phenix_configure_media_qt(phenix-canvas)
target_link_libraries(phenix-canvas PRIVATE canvas_app Qt6::Quick Qt6::QuickControls2 Qt6::Svg Qt6::Network phenix_uiplugin)
foreach(_startup IN LISTS PHENIX_QT_STARTUP_HOOKS)
    string(APPEND PHENIX_QT_STARTUP_DECLARATIONS "void ${_startup}();\n")
    string(APPEND PHENIX_QT_STARTUP_CALLS "    ${_startup}();\n")
endforeach()
configure_file(frontend_startup.h.in frontend_startup.h @ONLY)
target_include_directories(phenix-canvas PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
# Native accumulation is part of the renderer, not a build option.
target_link_libraries(phenix-canvas PRIVATE Qt6::GuiPrivate)
set(CANVAS_BUILD_REVISION "" CACHE STRING "Source revision for build identification")
if(NOT CANVAS_BUILD_REVISION)
    # A source archive may be extracted inside an unrelated checkout.
    # Do not stamp its build with that enclosing repository's revision.
    execute_process(COMMAND git rev-parse --show-toplevel WORKING_DIRECTORY "${REPO}"
        OUTPUT_VARIABLE _git_root OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
    if(_git_root)
        file(REAL_PATH "${_git_root}" _git_root)
        file(REAL_PATH "${REPO}" _canvas_root)
        if(_git_root STREQUAL _canvas_root)
            execute_process(COMMAND git rev-parse --short=12 HEAD WORKING_DIRECTORY "${REPO}"
                OUTPUT_VARIABLE CANVAS_BUILD_REVISION OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
        endif()
    endif()
endif()
if(NOT CANVAS_BUILD_REVISION)
    set(CANVAS_BUILD_REVISION "local")
endif()
string(SUBSTRING "${CANVAS_BUILD_REVISION}" 0 12 CANVAS_BUILD_SHORT)
set_property(SOURCE canvas_build_revision.cpp PROPERTY COMPILE_DEFINITIONS CANVAS_BUILD_REVISION="${CANVAS_BUILD_SHORT}")
if(ANDROID)
    set(CANVAS_ANDROID_VERSION_CODE 1 CACHE STRING "Monotonic Android build number")
    option(CANVAS_ANDROID_ISOLATED_REVIEW "Build a side-by-side Android tablet review app" OFF)
    set(canvas_android_package "dev.phenix.canvas")
    include(android_overlay.cmake)
    set(canvas_android_source "${CMAKE_CURRENT_BINARY_DIR}/android-plugin-source")
    phenix_stage_android_overlay("${CMAKE_CURRENT_SOURCE_DIR}/android" "${canvas_android_source}")
    foreach(_overlay IN LISTS PHENIX_ANDROID_PLUGIN_OVERLAYS)
        phenix_stage_android_overlay("${_overlay}" "${canvas_android_source}")
    endforeach()
    # Qt ships an already stripped, 16 KiB-aligned libavformat. A second
    # llvm-strip pass in AGP can move its final PT_LOAD off a page boundary.
    find_file(canvas_qt_gradle_template build.gradle
        PATHS "${Qt6_DIR}/../../../src/android/templates"
        NO_DEFAULT_PATH REQUIRED)
    configure_file("${canvas_qt_gradle_template}" "${canvas_android_source}/build.gradle" COPYONLY)
    file(APPEND "${canvas_android_source}/build.gradle"
        "\nandroid.packaging.jniLibs.keepDebugSymbols.add('**/libavformat.so')\n")
    if(CANVAS_ANDROID_ISOLATED_REVIEW)
        # A review signed by a different key must not require uninstalling
        # the user's installed preview. Leave the JNI class names unchanged.
        set(CANVAS_ANDROID_REVIEW_PACKAGE "dev.phenix.canvas.tabletreview" CACHE STRING "Private review app ID")
        set(CANVAS_ANDROID_REVIEW_LABEL "Phenix Canvas Review" CACHE STRING "Private review app label")
        set(canvas_android_package "${CANVAS_ANDROID_REVIEW_PACKAGE}")
        set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
            "${CMAKE_CURRENT_SOURCE_DIR}/android/AndroidManifest.xml")
        file(READ "${CMAKE_CURRENT_SOURCE_DIR}/android/AndroidManifest.xml" review_manifest)
        string(REPLACE "package=\"dev.phenix.canvas\"" "package=\"${canvas_android_package}\"" review_manifest "${review_manifest}")
        string(REPLACE "-- %%INSERT_APP_NAME%% --" "${CANVAS_ANDROID_REVIEW_LABEL}" review_manifest "${review_manifest}")
        file(CONFIGURE OUTPUT "${canvas_android_source}/AndroidManifest.xml" CONTENT "${review_manifest}" @ONLY)
    endif()
    option(CANVAS_ANDROID_COMPACT_APK "Compress native libraries for smaller APK downloads" ON)
    if(CANVAS_ANDROID_COMPACT_APK)
        # AGP legacy packaging deflates native libraries and extracts them on install.
        file(APPEND "${canvas_android_source}/build.gradle"
            "\nandroid.packaging.jniLibs.useLegacyPackaging = true\n")
    endif()
    target_link_libraries(phenix-canvas PRIVATE log android dl m atomic unwind)
    set_target_properties(phenix-canvas PROPERTIES
        QT_ANDROID_PACKAGE_SOURCE_DIR "${canvas_android_source}"
        QT_ANDROID_PACKAGE_NAME "${canvas_android_package}"
        QT_ANDROID_MIN_SDK_VERSION ${CANVAS_ANDROID_MIN_SDK}
        QT_ANDROID_TARGET_SDK_VERSION 35
        QT_ANDROID_VERSION_NAME "0.1.0-${CANVAS_BUILD_SHORT}"
        QT_ANDROID_VERSION_CODE "${CANVAS_ANDROID_VERSION_CODE}"
    )
    if(DEFINED CANVAS_ANDROID_COMPILE_SDK)
        set_property(TARGET phenix-canvas PROPERTY
            QT_ANDROID_COMPILE_SDK_VERSION "${CANVAS_ANDROID_COMPILE_SDK}")
    endif()
    target_link_options(phenix-canvas PRIVATE "-Wl,-z,max-page-size=16384")
elseif(CMAKE_SYSTEM_NAME STREQUAL "Linux")
    find_package(Qt6 REQUIRED COMPONENTS DBus)
    target_compile_definitions(phenix-canvas PRIVATE CANVAS_XDG_APPEARANCE)
    target_link_libraries(phenix-canvas PRIVATE Qt6::DBus dl pthread m rt util)
elseif(UNIX AND NOT APPLE)
    target_link_libraries(phenix-canvas PRIVATE dl pthread m rt util)
elseif(APPLE)
    target_link_libraries(phenix-canvas PRIVATE "-framework Security" "-framework CoreFoundation" "-framework SystemConfiguration")
elseif(WIN32)
    target_link_libraries(phenix-canvas PRIVATE ws2_32 userenv bcrypt ntdll advapi32)
endif()
# Static frontend bundle registration; the contributors use the existing profile.
set(PHENIX_FEATURE_PRESENTER_QML
    "${REPO}/plugins/diagram/qt/DiagramPastePresenter.qml"
    "${REPO}/plugins/diagram/qt/MermaidFrameView.qml"
    "${REPO}/plugins/text/qt/TextPastePresenter.qml"
    "${REPO}/plugins/wireframe/qt/WireframePastePresenter.qml"
    "${REPO}/plugins/layers/qt/CanvasFramePresenter.qml"
    "${REPO}/plugins/layers/qt/ViewportFrameView.qml")
foreach(_paste IN LISTS PHENIX_FEATURE_PRESENTER_QML)
    get_filename_component(_name "${_paste}" NAME)
    set_source_files_properties("${_paste}" PROPERTIES QT_RESOURCE_ALIAS "${_name}")
endforeach()
qt_add_qml_module(phenix-canvas
    URI Phenix.Canvas
    VERSION 1.0
    SOURCES ${PHENIX_MEDIA_QML_SOURCES}
        "${REPO}/plugins/wireframe/qt/wireframe_clipboard.h"
        "${REPO}/plugins/frame-ui/qt/clipboard_snapshot.h"
        "${REPO}/plugins/diagram/qt/mermaid_clipboard.h"
    QML_FILES Main.qml SectionCard.qml NotebookCloseGuard.qml NotebookExplorer.qml ${PHENIX_FEATURE_PRESENTER_QML} ${PHENIX_FRAME_UI_QML} ${PHENIX_MEDIA_QML} CanvasInlineText.qml CanvasSettingField.qml SettingsSpacing.js ToolLabels.js RadialColorPicker.qml RadialChoiceWedge.qml RadialGeometry.js ThemePalette.js ThemePaletteEditor.qml SidebarLayout.js
        WheelPresenter.qml ToolPopupPresenterHost.qml CanvasToolIcon.qml CanvasChoiceIcon.qml CanvasStrokePreview.qml
        SidebarNavigation.qml CanvasSidebarGrip.qml SidebarPresenter.qml SidebarPresenterHost.qml CanvasRailButton.qml CanvasDrawingTips.qml CanvasSemanticTrack.qml
        CanvasPenScroll.qml CanvasScrollView.qml CanvasListView.qml CanvasFlickable.qml CanvasStylusSlider.qml GuideAngleDial.qml
    RESOURCES presenters.json examples/ToolPopup.qml examples/Sidebar.qml
    RESOURCE_PREFIX /qt/qml
)
qt_add_resources(phenix-canvas "canvas_text_fonts"
    PREFIX "/canvas/fonts"
    BASE "${REPO}/plugins/text/fonts"
    FILES "${REPO}/plugins/text/fonts/FuzzyBubbles-Regular.ttf")
install(TARGETS phenix-canvas RUNTIME DESTINATION bin BUNDLE DESTINATION . LIBRARY DESTINATION lib)
qt_add_resources(phenix-canvas third_party_notices
    PREFIX "/licenses"
    BASE "${REPO}"
    FILES "${REPO}/THIRD_PARTY_NOTICES.md" "${REPO}/plugins/text/fonts/PhenixHanFallback-OFL.txt"
          "${REPO}/plugins/text/fonts/FuzzyBubbles-OFL.txt" "${REPO}/plugins/text/fonts/DejaVuSans-LICENSE.txt")
if(NOT ANDROID)
    qt_add_resources(phenix-canvas "canvas_app_icon" PREFIX "/canvas/brand"
        BASE "${CMAKE_CURRENT_SOURCE_DIR}/branding" FILES branding/phenix-canvas.png)
endif()
if(WIN32)
    enable_language(RC)
    target_sources(phenix-canvas PRIVATE branding/phenix-canvas.rc)
    set_property(SOURCE branding/phenix-canvas.rc PROPERTY OBJECT_DEPENDS
        "${CMAKE_CURRENT_SOURCE_DIR}/branding/phenix-canvas.ico")
    target_include_directories(phenix-canvas PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/branding")
endif()
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
    include(GNUInstallDirs)
    install(FILES branding/dev.phenix.Canvas.desktop DESTINATION "${CMAKE_INSTALL_DATADIR}/applications")
    install(FILES branding/phenix-canvas.png DESTINATION "${CMAKE_INSTALL_DATADIR}/icons/hicolor/512x512/apps")
endif()
if(NOT ANDROID AND CANVAS_BUILD_VERIFICATION)
    enable_testing()
    add_executable(canvas-pdf-frame-runtime-test "${PHENIX_MEDIA_QT_DIR}/pdf_frame_runtime_test.cpp" "${PHENIX_MEDIA_QT_DIR}/pdf_frame_runtime.cpp")
    target_link_libraries(canvas-pdf-frame-runtime-test PRIVATE Qt6::Core Qt6::Gui Qt6::Pdf)
    add_test(NAME canvas-qt-pdf-frame-runtime COMMAND canvas-pdf-frame-runtime-test)
    set_tests_properties(canvas-qt-pdf-frame-runtime PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    add_executable(canvas-gesture-session-test gesture_session_test.cpp)
    target_include_directories(canvas-gesture-session-test PRIVATE "${REPO}/crates/canvas-app/include")
    target_link_libraries(canvas-gesture-session-test PRIVATE Qt6::Core)
    add_test(NAME canvas-gesture-session COMMAND canvas-gesture-session-test)
    add_executable(canvas-notebook-provider-test notebook_provider_test.cpp)
    target_link_libraries(canvas-notebook-provider-test PRIVATE Qt6::Core)
    add_test(NAME canvas-notebook-provider COMMAND canvas-notebook-provider-test)
    install(TARGETS canvas-notebook-provider-test RUNTIME DESTINATION libexec/phenix-canvas-tests)
    add_executable(canvas-path-paint-test path_paint_test.cpp)
    target_link_libraries(canvas-path-paint-test PRIVATE Qt6::Gui)
    add_test(NAME canvas-path-paint COMMAND canvas-path-paint-test)
    find_program(CANVAS_QMLTESTRUNNER NAMES qmltestrunner qmltestrunner6 HINTS "${Qt6_DIR}/../../../bin")
    if(CANVAS_QMLTESTRUNNER)
        add_test(NAME canvas-qt-radial-color-cancel COMMAND "${CANVAS_QMLTESTRUNNER}" -input "${CMAKE_CURRENT_SOURCE_DIR}/tests/tst_radial_color_cancel.qml")
        add_test(NAME canvas-qt-radial-separators COMMAND "${CANVAS_QMLTESTRUNNER}" -input "${CMAKE_CURRENT_SOURCE_DIR}/tests/tst_radial_separators.qml")
        add_test(NAME canvas-qt-semantic-track COMMAND "${CANVAS_QMLTESTRUNNER}" -input "${CMAKE_CURRENT_SOURCE_DIR}/tests/tst_semantic_track.qml")
        add_test(NAME canvas-qt-setting-field COMMAND "${CANVAS_QMLTESTRUNNER}" -input "${CMAKE_CURRENT_SOURCE_DIR}/tests/tst_setting_field.qml")
        add_test(NAME canvas-qt-notebook-explorer COMMAND "${CANVAS_QMLTESTRUNNER}" -input "${CMAKE_CURRENT_SOURCE_DIR}/tests/tst_notebook_explorer.qml")
        add_test(NAME canvas-qt-tool-labels COMMAND "${CANVAS_QMLTESTRUNNER}" -input "${CMAKE_CURRENT_SOURCE_DIR}/tests/tst_tool_labels.qml")
        add_test(NAME canvas-qt-sidebar-grip COMMAND "${CANVAS_QMLTESTRUNNER}" -input "${CMAKE_CURRENT_SOURCE_DIR}/tests/tst_sidebar_grip.qml")
        add_test(NAME canvas-qt-multimedia-frame COMMAND "${CANVAS_QMLTESTRUNNER}" -input "${CMAKE_CURRENT_SOURCE_DIR}/tests/tst_multimedia_frame.qml")
        add_test(NAME canvas-qt-pdf-frame-ui COMMAND "${CANVAS_QMLTESTRUNNER}" -input "${CMAKE_CURRENT_SOURCE_DIR}/tests/tst_pdf_frame.qml")
        add_test(NAME canvas-qt-youtube-frame COMMAND "${CANVAS_QMLTESTRUNNER}" -input "${CMAKE_CURRENT_SOURCE_DIR}/tests/tst_youtube_frame.qml")
        add_test(NAME canvas-qt-frame-placement COMMAND "${CANVAS_QMLTESTRUNNER}" -input "${REPO}/plugins/frame-ui/qt/tests")
        add_test(NAME canvas-qt-mermaid-draft COMMAND "${CANVAS_QMLTESTRUNNER}" -input "${REPO}/plugins/diagram/qt/tests")
        set_tests_properties(canvas-qt-notebook-explorer canvas-qt-radial-color-cancel canvas-qt-sidebar-grip canvas-qt-mermaid-draft canvas-qt-radial-separators canvas-qt-semantic-track canvas-qt-setting-field canvas-qt-tool-labels canvas-qt-multimedia-frame canvas-qt-pdf-frame-ui canvas-qt-youtube-frame canvas-qt-frame-placement PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")
    endif()
    # The installed-app gate reads this same manifest. Separate unit/QML
    # runners above do not have an equivalent command on the installed app.
    set(_checks "${CMAKE_CURRENT_SOURCE_DIR}/executable-checks.tsv")
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${_checks}")
    file(STRINGS "${_checks}" _check_rows REGEX "^canvas-")
    foreach(_row IN LISTS _check_rows)
        string(REPLACE "|" ";" _fields "${_row}")
        list(GET _fields 0 _name)
        list(GET _fields 1 _override)
        list(GET _fields 2 _arguments)
        set(_artifacts "${CMAKE_CURRENT_BINARY_DIR}/check-results/${_name}")
        if(_name STREQUAL "canvas-input-diagnostic-native")
            set(_artifacts "${CMAKE_CURRENT_BINARY_DIR}/check-results/canvas-input-diagnostic")
        endif()
        separate_arguments(_arguments UNIX_COMMAND "${_arguments}")
        string(REPLACE "@ARTIFACTS@" "${_artifacts}" _arguments "${_arguments}")
        set(_env "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")
        if(NOT _override STREQUAL "-")
            list(APPEND _env "${_override}")
        endif()
        add_test(NAME "${_name}" COMMAND "${CMAKE_COMMAND}"
            "-DAPP=$<TARGET_FILE:phenix-canvas>"
            "-DSTATE_DIR=${CMAKE_CURRENT_BINARY_DIR}/check-state/${_name}"
            "-DARTIFACT_DIR=${_artifacts}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/run-executable-check.cmake" -- ${_arguments})
        set_tests_properties("${_name}" PROPERTIES ENVIRONMENT "${_env}" RUN_SERIAL TRUE TIMEOUT 240)
    endforeach()
    set_tests_properties(canvas-input-diagnostic PROPERTIES FIXTURES_SETUP native-diagnostic-capture)
    set_tests_properties(canvas-input-diagnostic-native PROPERTIES FIXTURES_REQUIRED native-diagnostic-capture)
endif()
