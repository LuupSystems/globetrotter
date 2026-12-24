cmake_minimum_required(VERSION 3.24)
project(example LANGUAGES CXX)

enable_testing()
include(FetchContent)

# inja brings the JSON library that it uses.
set(INJA_BUILD_TESTS OFF)
set(BUILD_BENCHMARK OFF)
FetchContent_Declare(
  inja
  URL https://github.com/pantor/inja/archive/refs/tags/v3.5.0.tar.gz
  URL_HASH SHA256=a5f0266673c59028eab6ceeddd8b862c70abfeb32fb7a5387c16bf46f3269ab2
)
FetchContent_MakeAvailable(inja)

add_library(texts texts.cpp)
target_compile_features(texts PUBLIC cxx_std_17)
target_include_directories(texts PUBLIC ${CMAKE_SOURCE_DIR})
target_link_libraries(texts PRIVATE pantor::inja)

add_executable(example main.cpp)
target_link_libraries(example PRIVATE texts)

add_executable(texts_test texts_test.cpp)
target_link_libraries(texts_test PRIVATE texts)
add_test(NAME texts COMMAND texts_test WORKING_DIRECTORY ${CMAKE_SOURCE_DIR})
