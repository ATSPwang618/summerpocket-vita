#include "data_paths.h"
#pragma once
#include "cache_hud_settings.hpp"
namespace direct {
inline constexpr const char* performanceHudPath=DIRECT_CONFIG_ROOT "/performance-hud.txt";
inline bool performanceHudEnabled=false,performanceHudReadable=true;
inline void load_performance_hud(){performanceHudReadable=load_cache_hud(performanceHudPath,performanceHudEnabled);}
inline bool toggle_performance_hud(){
    if(!save_cache_hud(performanceHudPath,!performanceHudEnabled))return false;
    performanceHudEnabled=!performanceHudEnabled;performanceHudReadable=true;return true;
}
}
