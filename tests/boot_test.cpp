#include <cstdio>
#include <string>
#if __has_include("summer_pockets_boot.hpp")
#include "summer_pockets_boot.hpp"
#include "font_settings.hpp"

static void check(bool result, const char* name) {
    if (!result) { std::fprintf(stderr, "FAIL: %s\n", name); std::exit(1); }
}
int main() {
    const std::string ini = "[WINDOWS]\nWIDTH=1920\nHEIGHT=1080\nBOOT=wrong.iet\n"
        "[VITA]\nWIDTH=960\nHEIGHT=544\nBOOT=system/first.iet\n";
    check(direct::summer_pockets_boot_error(ini, true, true).empty(), "native Vita boot does not require confirmation");
    check(!direct::summer_pockets_boot_error("[WINDOWS]\nBOOT=wrong.iet\n", true, true).empty(), "never fall back to Windows");
    check(!direct::summer_pockets_boot_error(ini, false, true).empty(), "missing boot script is an error");
    check(!direct::summer_pockets_boot_error(ini, true, false).empty(), "missing native Vita table is an error");
    check(!direct::summer_pockets_boot_error("[VITA]\nWIDTH=1920\nHEIGHT=1080\nBOOT=system/first.iet\n", true, true).empty(), "wrong stage does not silently resize the game");
    check(!direct::summer_pockets_boot_error("[VITA]\nWIDTH=960\nHEIGHT=544\nBOOT=wrong.iet\n", true, true).empty(), "wrong game entry does not run");
    const auto entry = direct::summer_pockets_entry();
    check(entry.id == "summerpocketsRB", "dedicated game identity");
    check(entry.path == "ux0:data/summerpocketsRB/game", "single game directory without a library hierarchy");
    check(entry.ready() && !entry.bundled, "external game is ready and caches remain writable");
    check(std::string(DIRECT_CONFIG_ROOT) == "ux0:data/summerpocketsRB/config", "isolated settings root");
    check(std::string(DIRECT_CACHE_ROOT) == "ux0:data/summerpocketsRB/cache", "isolated cache root");
    check(std::string(DIRECT_LOG_ROOT) == "ux0:data/summerpocketsRB/logs", "isolated logs root");
    check(direct::font_settings_path(DIRECT_CONFIG_ROOT "/profile", entry.id) == "ux0:data/summerpocketsRB/config/profile/game.font", "readable single-game profile");
    std::puts("PASS: 13 dedicated boot and layout contract checks");
}
#else
int main() { std::fputs("FAIL: dedicated Summer Pockets boot is not implemented\n", stderr); return 1; }
#endif
