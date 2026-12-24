cmake_minimum_required(VERSION 3.21)
project(PhenixSecretPrompt LANGUAGES CXX)

find_package(Qt6 REQUIRED COMPONENTS Core DBus Gui Quick)
qt_standard_project_setup(REQUIRES 6.8)

qt_add_executable(phenix-secret-prompt main.cpp)
qt_add_qml_module(phenix-secret-prompt
    URI Phenix.SecretPrompt
    VERSION 1.0
    SOURCES prompter.hpp prompter.cpp
    QML_FILES Main.qml PromptWindow.qml
)
target_compile_options(phenix-secret-prompt PRIVATE -Wall -Wextra)
target_link_libraries(phenix-secret-prompt PRIVATE Qt6::DBus Qt6::Gui Qt6::Quick)

install(TARGETS phenix-secret-prompt RUNTIME DESTINATION libexec)
