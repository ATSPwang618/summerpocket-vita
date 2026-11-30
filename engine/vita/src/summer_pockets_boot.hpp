#pragma once
#include "game_library.hpp"
#include "game_platform.hpp"

namespace direct {
#ifdef DIRECT_SUMMER_POCKETS
inline constexpr bool kSummerPocketsStandalone = true;
#else
inline constexpr bool kSummerPocketsStandalone = false;
#endif

inline art3m1s::GameEntry summer_pockets_entry() {
    art3m1s::GameEntry entry;
    entry.id = "summerpocketsRB";
    entry.title = "Summer Pockets REFLECTION BLUE";
    entry.path = "ux0:data/summerpocketsRB/game";
    entry.has_system_ini = true;
    return entry;
}

inline std::string summer_pockets_boot_error(std::string_view ini,
                                            bool bootExists, bool tableExists) {
    if (ini.empty()) return "缺少游戏数据：请检查 summerpocketsRB/game/system.ini";
    if (!has_vita_section(ini)) return "system.ini 缺少 VITA 启动配置";
    if (platform_boot(ini, "VITA") != "system/first.iet")
        return "VITA 启动入口必须为 system/first.iet";
    const auto size = platform_resolution(ini, "VITA");
    if (size.width != 960 || size.height != 544)
        return "夏日口袋专用版需要 960 x 544 的 VITA 配置";
    if (!bootExists) return "缺少启动脚本：system/first.iet";
    if (!tableExists) return "缺少平台表：system/csv_vita.tbl";
    return {};
}
} // namespace direct
