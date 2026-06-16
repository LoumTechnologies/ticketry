cmake_minimum_required(VERSION 3.16)

project(ticketry-kfilemetadata LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

find_package(ECM REQUIRED NO_MODULE)
list(APPEND CMAKE_MODULE_PATH ${ECM_MODULE_PATH})

include(KDEInstallDirs)
include(KDECMakeSettings)

find_package(Qt6 REQUIRED COMPONENTS Core)
find_package(KF6 REQUIRED COMPONENTS FileMetaData)

add_library(kfilemetadata_ticketryextractor MODULE
    ticketryextractor.cpp
)

target_link_libraries(kfilemetadata_ticketryextractor
    PRIVATE
        KF6::FileMetaData
        Qt6::Core
)

set_target_properties(kfilemetadata_ticketryextractor PROPERTIES
    LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/kf6/kfilemetadata"
)

install(
    TARGETS kfilemetadata_ticketryextractor
    DESTINATION ${KDE_INSTALL_PLUGINDIR}/kf6/kfilemetadata
)