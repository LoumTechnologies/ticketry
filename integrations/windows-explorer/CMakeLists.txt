cmake_minimum_required(VERSION 3.20)

project(ticketry-property-handler LANGUAGES CXX)

if(NOT WIN32)
    message(STATUS "Ticketry Windows Explorer property handler can only be built on Windows (MSVC).")
    return()
endif()

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

add_library(TicketryPropertyHandler SHARED
    src/ClassFactory.cpp
    src/CliHelpers.cpp
    src/Dll.cpp
    src/PropertyHandler.cpp
)

target_include_directories(TicketryPropertyHandler
    PRIVATE
        ${CMAKE_CURRENT_SOURCE_DIR}/include
)

target_compile_definitions(TicketryPropertyHandler
    PRIVATE
        UNICODE
        _UNICODE
        WIN32_LEAN_AND_MEAN
        NOMINMAX
)

target_link_libraries(TicketryPropertyHandler
    PRIVATE
        propsys
        ole32
        oleaut32
        shlwapi
        shell32
)

set_target_properties(TicketryPropertyHandler PROPERTIES
    OUTPUT_NAME "TicketryPropertyHandler"
    RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin"
    LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin"
)

if(MSVC)
    target_sources(TicketryPropertyHandler PRIVATE ticketry_property_handler.def)
endif()