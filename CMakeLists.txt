cmake_minimum_required(VERSION 3.16)
if(NOT DEFINED CMAKE_TOOLCHAIN_FILE)
  set(CMAKE_TOOLCHAIN_FILE "$ENV{VITASDK}/share/vita.toolchain.cmake" CACHE PATH "Vita toolchain")
endif()
project(summerpocket_vita VERSION 0.10 LANGUAGES C CXX)
include("$ENV{VITASDK}/share/vita.cmake" REQUIRED)
set(CMAKE_CXX_STANDARD 17)
if(NOT CMAKE_BUILD_TYPE)
  set(CMAKE_BUILD_TYPE Release CACHE STRING "Build type" FORCE)
endif()
set(SPRB_DEPS "${CMAKE_SOURCE_DIR}/.work/deps" CACHE PATH "Local built dependencies")
set(SPRB_CORE_LIBRARY "${SPRB_DEPS}/core/libart3m1s_core.a" CACHE FILEPATH "Vita Rust core archive")
if(NOT EXISTS "${SPRB_CORE_LIBRARY}")
  message(FATAL_ERROR "Build dependencies first: bash tools/build-deps.sh")
endif()
set(VITA_SOURCE "${CMAKE_SOURCE_DIR}/engine/vita/src")
set(PLATFORM_SOURCE "${CMAKE_SOURCE_DIR}/engine/platform")
set(VENDOR "${CMAKE_SOURCE_DIR}/engine/vendor")
set(RECOVERY "${VENDOR}/emote-recovery")
set(SPRB_HOST_SOURCES main.cpp gpu.cpp bridge.cpp recovered_emote_bridge.cpp menu.cpp
  cpu_cache_menu.cpp cache_compression_study.cpp game_library.cpp media_gxm.cpp script_dialog.cpp
  math_compat.c update_check.cpp update_http.cpp emote_recovery_facade.cpp recovered_gpu_capture_only.cpp)
list(TRANSFORM SPRB_HOST_SOURCES PREPEND "${VITA_SOURCE}/")
set(SPRB_PLATFORM_SOURCES files.c audio.c audio_vorbis.c media_io.c video.c video_direct.c cpu_affinity.c)
list(TRANSFORM SPRB_PLATFORM_SOURCES PREPEND "${PLATFORM_SOURCE}/")
add_executable(summerpocket_vita ${SPRB_HOST_SOURCES} ${SPRB_PLATFORM_SOURCES} "${VENDOR}/cJSON/cJSON.c")
foreach(unit model_view scene_runtime timeline model_controls render_packet)
  target_sources(summerpocket_vita PRIVATE "${RECOVERY}/native/${unit}.c")
  set_source_files_properties("${RECOVERY}/native/${unit}.c" PROPERTIES COMPILE_DEFINITIONS EM_LOG_DISABLED=1
    COMPILE_OPTIONS "-O2;-mthumb;-mfpu=neon;-mfloat-abi=hard;-ffp-contract=off")
endforeach()
foreach(unit psb curve mesh mesh_child motion_events motion_clock parameter controls physics_schedule physics_lookup wind material material_colors)
  target_sources(summerpocket_vita PRIVATE "${RECOVERY}/recovered/${unit}.c")
  set_source_files_properties("${RECOVERY}/recovered/${unit}.c" PROPERTIES COMPILE_DEFINITIONS EM_LOG_DISABLED=1
    COMPILE_OPTIONS "-O2;-mthumb;-mfpu=neon;-mfloat-abi=hard;-ffp-contract=off")
endforeach()
set_source_files_properties("${RECOVERY}/native/model_view.c" PROPERTIES COMPILE_OPTIONS "-O3;-mthumb;-mfpu=neon;-mfloat-abi=hard;-ffp-contract=off")
target_include_directories(summerpocket_vita PRIVATE "${VITA_SOURCE}" "${PLATFORM_SOURCE}"
  "${RECOVERY}/native" "${RECOVERY}/recovered" "${VENDOR}/tremor" "${VENDOR}/cJSON" "${VENDOR}/stb"
  "${SPRB_DEPS}/media-sdk/include" "${SPRB_DEPS}/tremor" "${SPRB_DEPS}/update-network/install/include")
target_compile_definitions(summerpocket_vita PRIVATE
  DIRECT_SUMMER_POCKETS=1 DIRECT_APP_VERSION="0.10" ART3M1S_HOST_GXM=1 ART3M1S_EXPERIMENTAL_VITA_HW=1 ART3M1S_HOST_CPU3=1
  DIRECT_RECOVERED_PACKET=1 DIRECT_BUILTIN_EFFECTS=1 DIRECT_RESOURCE_LEDGER=1 DIRECT_HEAP_DIAGNOSTICS=1
  DIRECT_SEMANTIC_CONTROLS=1 DIRECT_TEXT_EPOCH_CANDIDATE=1 DIRECT_MESSAGE_INPUT_CANDIDATE=1
  DIRECT_FULL_COVER_CANDIDATE=1 DIRECT_VISIBLE_CLIP_CANDIDATE=1 DIRECT_REUSE_HISTORY_CANDIDATE=1
  DIRECT_DRAWLIST_REUSE_CANDIDATE=1 DIRECT_DEFERRED_FINISH_CANDIDATE=1 DIRECT_DEFERRED_FINISH_PROBE=1
  DIRECT_KEYLESS_CANDIDATE=1 DIRECT_TEXT_COMMAND_CANDIDATE=1 DIRECT_TEXT_LAYOUT_CANDIDATE=1)
target_compile_options(summerpocket_vita PRIVATE -ffp-contract=off -ffunction-sections -fdata-sections)
target_link_options(summerpocket_vita PRIVATE -Wl,--gc-sections -Wl,--defsym=__sce_headroom=0x10000)
target_link_libraries(summerpocket_vita PRIVATE "${SPRB_CORE_LIBRARY}" "${SPRB_DEPS}/tremor/libvorbisidec.a"
  "${SPRB_DEPS}/media-sdk/lib/libavformat.a" "${SPRB_DEPS}/media-sdk/lib/libavcodec.a"
  "${SPRB_DEPS}/media-sdk/lib/libswresample.a" "${SPRB_DEPS}/media-sdk/lib/libswscale.a" "${SPRB_DEPS}/media-sdk/lib/libavutil.a"
  "${SPRB_DEPS}/update-network/install/lib/libcurl.a" "${SPRB_DEPS}/update-network/install/lib/libmbedtls.a"
  "${SPRB_DEPS}/update-network/install/lib/libmbedx509.a" "${SPRB_DEPS}/update-network/install/lib/libmbedcrypto.a"
  "${SPRB_DEPS}/vitaShaRK/libvitashark.a" SceShaccCg_stub SceKernelModulemgr_stub
  SceCommonDialog_stub SceIme_stub SceGxm_stub SceDisplay_stub SceCtrl_stub SceTouch_stub SceAppUtil_stub SceAppMgr_stub ScePower_stub SceShellSvc_stub
  SceAudio_stub SceAudiodec_stub SceVideodec_stub SceCodecEngine_stub SceNet_stub SceNetCtl_stub SceSysmodule_stub SceRtc_stub
  -Wl,--whole-archive pthread -Wl,--no-whole-archive m c)
vita_create_self(summerpocket_vita.self summerpocket_vita UNSAFE)
set(VITA_MKSFOEX_FLAGS "-d ATTRIBUTE2=12")
file(GLOB_RECURSE BUBBLE_FILES CONFIGURE_DEPENDS RELATIVE "${CMAKE_SOURCE_DIR}/resources/sce_sys" "${CMAKE_SOURCE_DIR}/resources/sce_sys/*")
set(PACKAGE_FILES)
foreach(asset IN LISTS BUBBLE_FILES)
  if(NOT asset STREQUAL "param.sfo")
    list(APPEND PACKAGE_FILES "${CMAKE_SOURCE_DIR}/resources/sce_sys/${asset}" "sce_sys/${asset}")
  endif()
endforeach()
file(SHA256 "${SPRB_CORE_LIBRARY}" CORE_SHA256)
file(WRITE "${CMAKE_BINARY_DIR}/build-info.json" "{\"project\":\"summerpocket-vita\",\"version\":\"0.10\",\"core_sha256\":\"${CORE_SHA256}\"}\n")
vita_create_vpk(summerpocket-vita.vpk POCKE0001 summerpocket_vita.self
  VERSION "00.10" NAME "Summer Pockets REFLECTION BLUE"
  FILE ${PACKAGE_FILES}
  "${CMAKE_BINARY_DIR}/build-info.json" build-info.json
  "${CMAKE_SOURCE_DIR}/resources/menu.ttf" assets/menu.ttf
  "${CMAKE_SOURCE_DIR}/resources/update-ca.pem" assets/update-ca.pem
  "${CMAKE_SOURCE_DIR}/licenses/MENU-FONT.txt" licenses/MENU-FONT.txt
  "${CMAKE_SOURCE_DIR}/licenses/VITASHARK.txt" licenses/VITASHARK.txt
  "${CMAKE_SOURCE_DIR}/engine/core/LICENSE" licenses/CORE-MPL-2.0.txt
  "${VENDOR}/stb/LICENSE" licenses/STB.txt
  "${VENDOR}/tremor/COPYING" licenses/TREMOR.txt
  "${VENDOR}/ffmpeg/COPYING.LGPLv2.1" licenses/FFMPEG-LGPLv2.1.txt
  "${SPRB_DEPS}/update-network/install/licenses/MBEDTLS.txt" licenses/MBEDTLS.txt
  "${SPRB_DEPS}/update-network/install/licenses/CURL.txt" licenses/CURL.txt)
