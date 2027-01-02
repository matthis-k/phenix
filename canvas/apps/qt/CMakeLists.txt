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
# Qt would point each plugin's folder back at the application's components, so
# that the plugin's own components no longer find each other.
qt_policy(SET QTP0004 OLD)
# One canonical QML source for the shell and the canvas. Nix builds this folder
# alone and supplies the module's path; other builds use the one beside it.
set(PHENIX_UI_QML_DIR "$ENV{PHENIX_UI_QML_DIR}" CACHE PATH "Phenix.Ui module source")
if(NOT PHENIX_UI_QML_DIR)
    set(PHENIX_UI_QML_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../../qt/Phenix/Ui")
endif()
add_subdirectory("${PHENIX_UI_QML_DIR}" "${CMAKE_CURRENT_BINARY_DIR}/Phenix/Ui")
add_subdirectory("${PHENIX_UI_QML_DIR}/../Style" "${CMAKE_CURRENT_BINARY_DIR}/Phenix/Style")
if(ANDROID)
    set(_verification_default OFF)
else()
    set(_verification_default ON)
endif()
option(CANVAS_BUILD_VERIFICATION "Include developer/CI verification commands" ${_verification_default})
find_program(CARGO cargo REQUIRED)
get_filename_component(REPO "${CMAKE_CURRENT_SOURCE_DIR}/../.." ABSOLUTE)
include(plugins.cmake)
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
# Verification builds link the same application plus its replays and fixtures.
set(RUST_PACKAGE canvas-app)
if(CANVAS_BUILD_VERIFICATION)
    set(RUST_PACKAGE canvas-verification)
endif()
string(REPLACE "-" "_" RUST_LIBRARY "${RUST_PACKAGE}")
set(RUST_ARCHIVE "${RUST_OUTPUT}/${CMAKE_STATIC_LIBRARY_PREFIX}${RUST_LIBRARY}${CMAKE_STATIC_LIBRARY_SUFFIX}")
add_custom_target(canvas_rust
    COMMAND "${CMAKE_COMMAND}" -E env ${RUST_ENV} "${CARGO}" build --release --locked -p ${RUST_PACKAGE} ${RUST_ARGS}
    WORKING_DIRECTORY "${REPO}"
    BYPRODUCTS "${RUST_ARCHIVE}"
    VERBATIM)
add_library(canvas_app STATIC IMPORTED GLOBAL)
set_target_properties(canvas_app PROPERTIES IMPORTED_LOCATION "${RUST_ARCHIVE}")
add_dependencies(canvas_app canvas_rust)
qt_add_executable(phenix-canvas main.cpp notebook_lifecycle.cpp canvas_input_events.cpp canvas_build_revision.cpp canvas_diagnostic.cpp canvas_notebook_io.cpp canvas_page_renderer.cpp canvas_scene_sync.cpp canvas_saved_views.cpp canvas_page_views.cpp system_appearance.cpp system_appearance.h canvas_item.h preview_image.h page_swipe.h construction_icon_provider.h textured_mesh_item.h)
if(CANVAS_BUILD_VERIFICATION)
    target_sources(phenix-canvas PRIVATE qt_verification_runner.cpp canvas_verification.cpp)
    target_compile_definitions(phenix-canvas PRIVATE CANVAS_BUILD_VERIFICATION)
    target_include_directories(phenix-canvas PRIVATE "${REPO}/crates/canvas-verification/include")
endif()
# Flat contact attributes need modern GLSL, and the Qt Quick renderer
# expects a batchable vertex shader variant even for custom materials.
qt_add_shaders(phenix-canvas "canvas_contact_shaders" BATCHABLE
    GLSL "300 es,330,440" PREFIX "/canvas"
    FILES shaders/contact.vert shaders/contact.frag)
add_dependencies(phenix-canvas canvas_rust)
target_include_directories(phenix-canvas PRIVATE "${REPO}/crates/canvas-app/include" "${CMAKE_CURRENT_SOURCE_DIR}" ${CANVAS_PLUGIN_INCLUDES})
target_compile_definitions(phenix-canvas PRIVATE ${CANVAS_PLUGIN_DEFINITIONS})
target_link_libraries(phenix-canvas PRIVATE canvas_app Qt6::Quick Qt6::QuickControls2 Qt6::Svg Qt6::Network phenix_uiplugin phenix_styleplugin ${CANVAS_PLUGIN_LIBRARIES})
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
        file(REAL_PATH "${_git_root}/canvas" _git_root)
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
    foreach(_overlay IN LISTS CANVAS_PLUGIN_ANDROID)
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
qt_add_qml_module(phenix-canvas
    URI Phenix.Canvas
    VERSION 1.0
    SOURCES clipboard_snapshot.h ${CANVAS_PLUGIN_SOURCES}
    QML_FILES Main.qml SectionCard.qml NotebookCloseGuard.qml NotebookExplorer.qml ${CANVAS_PLUGIN_QML} FramePresenterHost.qml FramePlacementLayer.qml FramesIndex.qml VectorAction.qml FrameGlyphs.js CanvasInlineText.qml CanvasSettingField.qml SettingsSpacing.js ToolLabels.js ThemePalette.js ThemePaletteEditor.qml SidebarLayout.js
        ToolPopupPresenterHost.qml CanvasToolIcon.qml CanvasChoiceIcon.qml CanvasStrokePreview.qml
        NotebookQuickStrip.qml NotebookPageMenu.qml AddPageButton.qml PageShape.qml PaperPatternSample.qml PageSettingSlider.qml PagePatternModel.qml PagePatternSettings.qml
        SidebarNavigation.qml SidebarPresenterHost.qml ViewportGuide.qml CanvasRailButton.qml CanvasDrawingTips.qml CanvasSemanticTrack.qml
        CanvasPenScroll.qml CanvasScrollView.qml CanvasListView.qml CanvasFlickable.qml CanvasStylusSlider.qml GuideAngleDial.qml
    RESOURCES examples/ToolPopup.qml examples/Sidebar.qml ${CANVAS_PLUGIN_RESOURCES}
    RESOURCE_PREFIX /qt/qml
)
install(TARGETS phenix-canvas RUNTIME DESTINATION bin BUNDLE DESTINATION . LIBRARY DESTINATION lib)
qt_add_resources(phenix-canvas third_party_notices
    PREFIX "/licenses"
    BASE "${REPO}"
    FILES "${REPO}/THIRD_PARTY_NOTICES.md" ${CANVAS_PLUGIN_LICENSES})
qt_add_resources(phenix-canvas "canvas_slots" PREFIX "/canvas"
    BASE "${CMAKE_CURRENT_BINARY_DIR}" FILES "${CMAKE_CURRENT_BINARY_DIR}/slots.json")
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
    # `import Phenix.Canvas` in a source file under test finds the kernel's QML here.
    set(_qml_folders "${CMAKE_CURRENT_SOURCE_DIR}/tests")
    foreach(_plugin IN LISTS CANVAS_PLUGIN_IDS)
        file(GLOB _qml_tests CONFIGURE_DEPENDS "${REPO}/plugins/${_plugin}/qt/tests/tst_*.qml")
        if(_qml_tests)
            list(APPEND _qml_folders "${REPO}/plugins/${_plugin}/qt/tests")
        endif()
        include("${REPO}/plugins/${_plugin}/qt/tests/tests.cmake" OPTIONAL)
    endforeach()
    if(CANVAS_QMLTESTRUNNER)
        foreach(_folder IN LISTS _qml_folders)
            file(RELATIVE_PATH _name "${REPO}" "${_folder}")
            string(REPLACE "/" "-" _name "${_name}")
            add_test(NAME "canvas-qml-${_name}" COMMAND "${CANVAS_QMLTESTRUNNER}"
                -import "${CMAKE_CURRENT_SOURCE_DIR}/tests/imports" -input "${_folder}")
            set_tests_properties("canvas-qml-${_name}" PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")
        endforeach()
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
