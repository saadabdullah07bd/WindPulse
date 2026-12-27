cmake_minimum_required(VERSION 3.20)
project(WindPulseVirtualCam LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded")

add_library(windpulse_vcam SHARED
    src/dllmain.cpp
    src/MediaSourceActivate.cpp
    src/MediaSource.cpp
    src/MediaStream.cpp
    src/SharedFrameSource.cpp
    src/vcam.def
)

target_include_directories(windpulse_vcam PRIVATE
    ${CMAKE_CURRENT_SOURCE_DIR}/src
    ${CMAKE_CURRENT_SOURCE_DIR}/shared
)

target_compile_definitions(windpulse_vcam PRIVATE
    UNICODE
    _UNICODE
    WIN32_LEAN_AND_MEAN
    NOMINMAX
    _WIN32_WINNT=0x0A00
    NTDDI_VERSION=0x0A00000B
)

target_link_libraries(windpulse_vcam PRIVATE
    mfplat
    mfuuid
    mf
    mfsensorgroup
    shlwapi
    ole32
    oleaut32
    advapi32
    user32
)

set_target_properties(windpulse_vcam PROPERTIES
    PREFIX ""
    OUTPUT_NAME "windpulse_vcam"
)

add_library(windpulse_vcam_ds SHARED
    src/DirectShowSource.cpp
    src/SharedFrameSource.cpp
    src/ds_vcam.def
)

target_include_directories(windpulse_vcam_ds PRIVATE
    ${CMAKE_CURRENT_SOURCE_DIR}/src
    ${CMAKE_CURRENT_SOURCE_DIR}/shared
)

target_compile_definitions(windpulse_vcam_ds PRIVATE
    UNICODE
    _UNICODE
    WIN32_LEAN_AND_MEAN
    NOMINMAX
    _WIN32_WINNT=0x0A00
)

target_link_libraries(windpulse_vcam_ds PRIVATE
    strmiids
    winmm
    shlwapi
    ole32
    oleaut32
    advapi32
    user32
)

set_target_properties(windpulse_vcam_ds PROPERTIES
    PREFIX ""
    OUTPUT_NAME "windpulse_vcam_ds"
)

add_executable(windpulse_vcam_ds_test
    test/ds_vcam_test.cpp
)

target_include_directories(windpulse_vcam_ds_test PRIVATE
    ${CMAKE_CURRENT_SOURCE_DIR}/src
    ${CMAKE_CURRENT_SOURCE_DIR}/shared
)

target_compile_definitions(windpulse_vcam_ds_test PRIVATE
    UNICODE
    _UNICODE
    WIN32_LEAN_AND_MEAN
    NOMINMAX
    _WIN32_WINNT=0x0A00
)

target_link_libraries(windpulse_vcam_ds_test PRIVATE
    strmiids
    ole32
)

add_executable(windpulse_vcam_test
    test/vcam_prototype.cpp
    src/MediaSourceActivate.cpp
    src/MediaSource.cpp
    src/MediaStream.cpp
    src/SharedFrameSource.cpp
)

target_include_directories(windpulse_vcam_test PRIVATE
    ${CMAKE_CURRENT_SOURCE_DIR}/src
    ${CMAKE_CURRENT_SOURCE_DIR}/shared
)

target_compile_definitions(windpulse_vcam_test PRIVATE
    UNICODE
    _UNICODE
    WIN32_LEAN_AND_MEAN
    NOMINMAX
    _WIN32_WINNT=0x0A00
    NTDDI_VERSION=0x0A00000B
)

target_link_libraries(windpulse_vcam_test PRIVATE
    mfplat
    mfuuid
    mf
    mfreadwrite
    mfsensorgroup
    shlwapi
    ole32
    oleaut32
    advapi32
    user32
)
