#pragma once
// C-compatible path prefixes shared by host, GPU and media code.
#ifdef DIRECT_SUMMER_POCKETS
#define DIRECT_DATA_ROOT "ux0:data/summerpocketsRB"
#define DIRECT_CONFIG_ROOT DIRECT_DATA_ROOT "/config"
#define DIRECT_CACHE_ROOT DIRECT_DATA_ROOT "/cache"
#define DIRECT_LOG_ROOT DIRECT_DATA_ROOT "/logs"
#else
#define DIRECT_DATA_ROOT "ux0:data/art3m1s-gxm"
#define DIRECT_CONFIG_ROOT DIRECT_DATA_ROOT
#define DIRECT_CACHE_ROOT DIRECT_DATA_ROOT
#define DIRECT_LOG_ROOT DIRECT_DATA_ROOT
#endif
