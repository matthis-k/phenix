# Collects what the plugins in plugins/list.json bring to the application.
#
# A plugin with Qt files has `plugins/<id>/qt/plugin.cmake`, which calls
#
#   phenix_canvas_plugin(
#       SLOTS frames=MyFrames.qml      # what fills which slot of the shell
#       QML MyFrames.qml MyView.qml    # paths are relative to the qt folder
#       SOURCES my_runtime.h my_runtime.cpp
#       LIBRARIES Qt6::Multimedia
#       DEFINITIONS MY_FEATURE
#       RESOURCES ../fonts/My.ttf      # served beside the QML files
#       LICENSES ../fonts/My-OFL.txt
#       STARTUP myStartup              # void myStartup(), before the application exists
#       RUN runMyMode                  # std::optional<int> runMyMode(const QStringList &, SystemAppearance &)
#       ANDROID android)               # an overlay for the Android package
#
# QML files are served from one folder per plugin and find each other there. They use the kernel's
# components, and the C++ types of SOURCES, through `import Phenix.Canvas`.
set(CANVAS_PLUGIN_IDS)
foreach(_kind QML SOURCES LIBRARIES DEFINITIONS STARTUP RUN ANDROID LICENSES INCLUDES SLOTS RESOURCES)
    set(CANVAS_PLUGIN_${_kind})
endforeach()
# One plugin fills each of these. Any number may fill the others.
set(_canvas_single_slots popup sidebar)
set(_canvas_slots ${_canvas_single_slots} frames)

macro(phenix_canvas_plugin)
    cmake_parse_arguments(_p "" "" "SLOTS;QML;SOURCES;LIBRARIES;DEFINITIONS;RESOURCES;LICENSES;STARTUP;RUN;ANDROID" ${ARGN})
    if(_p_UNPARSED_ARGUMENTS)
        message(FATAL_ERROR "The Canvas plugin ${_canvas_plugin} passes unknown arguments: ${_p_UNPARSED_ARGUMENTS}")
    endif()
    foreach(_kind SOURCES LICENSES ANDROID)
        foreach(_file IN LISTS _p_${_kind})
            list(APPEND CANVAS_PLUGIN_${_kind} "${CMAKE_CURRENT_LIST_DIR}/${_file}")
        endforeach()
    endforeach()
    foreach(_kind QML RESOURCES)
        foreach(_file IN LISTS _p_${_kind})
            get_filename_component(_name "${_file}" NAME)
            get_filename_component(_path "${CMAKE_CURRENT_LIST_DIR}/${_file}" ABSOLUTE)
            set_source_files_properties("${_path}" PROPERTIES
                QT_RESOURCE_ALIAS "plugins/${_canvas_plugin}/${_name}" QT_QML_SKIP_QMLDIR_ENTRY TRUE)
            list(APPEND CANVAS_PLUGIN_${_kind} "${_path}")
        endforeach()
    endforeach()
    list(APPEND CANVAS_PLUGIN_LIBRARIES ${_p_LIBRARIES})
    list(APPEND CANVAS_PLUGIN_DEFINITIONS ${_p_DEFINITIONS})
    list(APPEND CANVAS_PLUGIN_STARTUP ${_p_STARTUP})
    list(APPEND CANVAS_PLUGIN_RUN ${_p_RUN})
    list(APPEND CANVAS_PLUGIN_INCLUDES "${CMAKE_CURRENT_LIST_DIR}")
    foreach(_entry IN LISTS _p_SLOTS)
        if(NOT _entry MATCHES "^([a-z]+)=(.+\\.qml)$")
            message(FATAL_ERROR "The Canvas plugin ${_canvas_plugin} needs SLOTS as slot=File.qml, not ${_entry}")
        endif()
        set(_slot "${CMAKE_MATCH_1}")
        set(_file "${CMAKE_MATCH_2}")
        if(NOT _slot IN_LIST _canvas_slots)
            message(FATAL_ERROR "The Canvas plugin ${_canvas_plugin} fills ${_slot}, but the slots are ${_canvas_slots}")
        endif()
        if(_slot IN_LIST _canvas_single_slots AND DEFINED _canvas_slot_${_slot})
            message(FATAL_ERROR "The Canvas plugins ${_canvas_slot_${_slot}} and ${_canvas_plugin} both fill the ${_slot} slot")
        endif()
        set(_canvas_slot_${_slot} "${_canvas_plugin}")
        list(APPEND _canvas_entries_${_slot}
            "{\"plugin\":\"${_canvas_plugin}\",\"component\":\"qrc:/qt/qml/Phenix/Canvas/plugins/${_canvas_plugin}/${_file}\"}")
    endforeach()
endmacro()

set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${REPO}/plugins/list.json")
# Built in addition, from a checkout. Nix writes the whole list instead.
set(CANVAS_EXTRA_PLUGINS "" CACHE STRING "More plugin IDs, such as control")
file(READ "${REPO}/plugins/list.json" _list)
string(JSON _count LENGTH "${_list}")
if(_count GREATER 0)
    math(EXPR _last "${_count} - 1")
    foreach(_i RANGE ${_last})
        string(JSON _canvas_plugin GET "${_list}" ${_i})
        list(APPEND CANVAS_PLUGIN_IDS "${_canvas_plugin}")
    endforeach()
endif()
list(APPEND CANVAS_PLUGIN_IDS ${CANVAS_EXTRA_PLUGINS})
foreach(_canvas_plugin IN LISTS CANVAS_PLUGIN_IDS)
    include("${REPO}/plugins/${_canvas_plugin}/qt/plugin.cmake" OPTIONAL)
endforeach()

# The shell reads which component fills which slot from this file.
set(_slots)
foreach(_slot IN LISTS _canvas_slots)
    list(JOIN _canvas_entries_${_slot} "," _entries)
    list(APPEND _slots "\"${_slot}\":[${_entries}]")
endforeach()
list(JOIN _slots "," _slots)
file(CONFIGURE OUTPUT "${CMAKE_CURRENT_BINARY_DIR}/slots.json" CONTENT "{${_slots}}\n" @ONLY)

set(CANVAS_HOOK_DECLARATIONS)
set(CANVAS_STARTUP_CALLS)
set(CANVAS_RUN_CALLS)
foreach(_hook IN LISTS CANVAS_PLUGIN_STARTUP)
    string(APPEND CANVAS_HOOK_DECLARATIONS "void ${_hook}();\n")
    string(APPEND CANVAS_STARTUP_CALLS "    ${_hook}();\n")
endforeach()
foreach(_hook IN LISTS CANVAS_PLUGIN_RUN)
    string(APPEND CANVAS_HOOK_DECLARATIONS "std::optional<int> ${_hook}(const QStringList &, SystemAppearance &);\n")
    string(APPEND CANVAS_RUN_CALLS "    if (const auto status = ${_hook}(args, appearance)) return status;\n")
endforeach()
configure_file("${CMAKE_CURRENT_LIST_DIR}/plugin_hooks.h.in" "${CMAKE_CURRENT_BINARY_DIR}/plugin_hooks.h" @ONLY)
