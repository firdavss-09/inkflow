# This file controls Flutter-level build steps. It should not be edited.
cmake_minimum_required(VERSION 3.10)

set(EPHEMERAL_DIR "${CMAKE_CURRENT_SOURCE_DIR}/ephemeral")

# Configuration provided via flutter tool.
include(${EPHEMERAL_DIR}/generated_config.cmake)

# TODO: Move the rest of this into files in ephemeral. See
# https://github.com/flutter/flutter/issues/57146.

# Serves the same purpose as the `flutter` target in the Windows and macOS
# builds, but for Linux.
add_custom_target(flutter_assemble
  DEPENDS
    ${FLUTTER_LIBRARY}
    ${CMAKE_CURRENT_SOURCE_DIR}/generated_plugins.cmake
)

# Set the paths to the Flutter engine and the generated plugin registrant.
set(FLUTTER_LIBRARY "${EPHEMERAL_DIR}/libflutter_engine.so" CACHE FILEPATH "Path to the Flutter engine library")

# A wrapper around the `flutter` target that is used to build the Flutter
# library and the generated plugin registrant.
add_library(flutter INTERFACE)
target_link_libraries(flutter INTERFACE "${FLUTTER_LIBRARY}")
target_include_directories(flutter INTERFACE "${EPHEMERAL_DIR}")
target_compile_definitions(flutter INTERFACE FLUTTER_ENGINE_NO_PROTOBUF)
