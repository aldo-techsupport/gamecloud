cmake_minimum_required(VERSION 3.16)
project(GamingEnjoy VERSION 1.0.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# Windows-only
if(NOT WIN32)
    message(FATAL_ERROR "Gaming Enjoy is Windows-only")
endif()

# Common sources
set(COMMON_SOURCES
    core/common/network.cpp
)
set(COMMON_HEADERS
    core/common/protocol.h
    core/common/network.h
)

# Host sources
set(HOST_SOURCES
    core/host/main.cpp
    core/host/capture.cpp
    core/host/input_handler.cpp
)
set(HOST_HEADERS
    core/host/capture.h
    core/host/input_handler.h
)

# Client sources
set(CLIENT_SOURCES
    core/client/main.cpp
    core/client/viewer.cpp
    core/client/input_capture.cpp
)
set(CLIENT_HEADERS
    core/client/viewer.h
    core/client/input_capture.h
)

# Host executable
add_executable(GamingEnjoy-Host ${HOST_SOURCES} ${COMMON_SOURCES} ${COMMON_HEADERS} ${HOST_HEADERS})
target_include_directories(GamingEnjoy-Host PRIVATE ${CMAKE_SOURCE_DIR}/core)
target_link_libraries(GamingEnjoy-Host PRIVATE
    d3d11 dxgi dxguid
    ws2_32
    xinput
    gdi32 user32
)
target_compile_definitions(GamingEnjoy-Host PRIVATE
    WIN32_LEAN_AND_MEAN
    NOMINMAX
    _CRT_SECURE_NO_WARNINGS
)

# Client executable
add_executable(GamingEnjoy-Client ${CLIENT_SOURCES} ${COMMON_SOURCES} ${COMMON_HEADERS} ${CLIENT_HEADERS})
target_include_directories(GamingEnjoy-Client PRIVATE ${CMAKE_SOURCE_DIR}/core)
target_link_libraries(GamingEnjoy-Client PRIVATE
    ws2_32
    xinput
    gdi32 user32
)
target_compile_definitions(GamingEnjoy-Client PRIVATE
    WIN32_LEAN_AND_MEAN
    NOMINMAX
    _CRT_SECURE_NO_WARNINGS
)

# Output directory
set_target_properties(GamingEnjoy-Host GamingEnjoy-Client PROPERTIES
    RUNTIME_OUTPUT_DIRECTORY "${CMAKE_SOURCE_DIR}/bin"
    RUNTIME_OUTPUT_DIRECTORY_DEBUG "${CMAKE_SOURCE_DIR}/bin"
    RUNTIME_OUTPUT_DIRECTORY_RELEASE "${CMAKE_SOURCE_DIR}/bin"
)

message(STATUS "")
message(STATUS "  ╔═══════════════════════════════════════╗")
message(STATUS "  ║       Gaming Enjoy Build System        ║")
message(STATUS "  ╚═══════════════════════════════════════╝")
message(STATUS "")
message(STATUS "  Output: ${CMAKE_SOURCE_DIR}/bin/")
message(STATUS "  - GamingEnjoy-Host.exe")
message(STATUS "  - GamingEnjoy-Client.exe")
message(STATUS "")
