# Reimei's window frame: the title bar, its three buttons, the rounded corners
# and the shadow of every window. build.sh compiles it inside the image build,
# against the KWin that the image carries.
cmake_minimum_required(VERSION 3.22)
project(reimei-window-frame LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_VISIBILITY_PRESET hidden)
set(CMAKE_AUTOMOC ON)
set(PLUGIN_DIR "${CMAKE_INSTALL_PREFIX}/lib64/qt6/plugins/org.kde.kdecoration3" CACHE PATH "Where KWin looks for window frames")

find_package(Qt6 REQUIRED COMPONENTS Core Gui)
find_package(KF6CoreAddons REQUIRED)
find_package(KDecoration3 REQUIRED)

add_library(org.reimei.frame MODULE frame.cpp)
set_target_properties(org.reimei.frame PROPERTIES PREFIX "")
target_compile_options(org.reimei.frame PRIVATE -Wall -Wextra)
target_link_libraries(org.reimei.frame PRIVATE Qt6::Core Qt6::Gui KF6::CoreAddons KDecoration3::KDecoration)
install(TARGETS org.reimei.frame DESTINATION "${PLUGIN_DIR}")
