#pragma once
#include "data_paths.h"

#include <cstdint>
#include <optional>
#include <string>
#include <vector>

namespace art3m1s {

inline constexpr const char* kDataRoot = DIRECT_DATA_ROOT;
#ifdef DIRECT_SUMMER_POCKETS
inline constexpr const char* kGamesRoot = DIRECT_DATA_ROOT "/game";
#else
inline constexpr const char* kGamesRoot = DIRECT_DATA_ROOT "/games";
#endif

struct GameEntry {
    std::string id;
    std::string title;
    std::string path;
    std::string matching_exe;
    std::vector<std::string> exe_candidates;
    bool has_system_ini = false;
    bool has_pfs = false;
    bool bundled = false;

    bool ready() const { return has_system_ini || has_pfs; }
};

std::vector<GameEntry> scan_games();
std::optional<uint64_t> game_folder_stamp();
bool valid_game_id(const char* value);
std::string game_path(const std::string& id,bool bundled);
std::string load_last_game();
bool save_last_game(const std::string& id);

} // namespace art3m1s
