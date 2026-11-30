# Summer Pockets REFLECTION BLUE · Vita

夏日口袋 RB 的非官方 PS Vita 专用运行器。启动后直接进入游戏，不显示通用游戏列表、
首次语言选择或平台确认。保留简体中文剧情与日语语音。

应用 ID：`POCKE0001`；名称：`Summer Pockets REFLECTION BLUE`；版本：`0.10`。

## 项目结构

```text
summerpocket-vita/
├── engine/          专用宿主、平台层、Rust 核心与依赖源码
├── resources/       气泡和运行器必要资源
├── tools/           构建、数据整理与校验工具
├── tests/           启动和设置检查
├── docs/            构建、验证记录
├── licenses/        第三方许可证
├── release/         本地 VPK 和 eboot（不提交 Git）
├── dist/
│   └── summerpocketsRB/  本地专用游戏数据包（不提交 Git）
└── .work/           本地编译缓存（不提交 Git）
```

## 安装

1. 安装 `release/summerpocket-vita.vpk`。
2. 将自己准备的 `dist/summerpocketsRB/game/` 放入 `ux0:data/summerpocketsRB/game/`。
3. 点击游戏气泡，自动进入夏日口袋标题。VPK 不包含完整游戏剧情、图片和声音。

运行数据结构：

```text
ux0:data/summerpocketsRB/
  game/       system.ini、system、script、font、psvita
  savedata/   玩家存档
  config/     单游戏设置，profile/game.*
  cache/      着色器和纹理缓存
  logs/       host.log、host.previous.log
```

游戏入口必须包含原生 `[VITA]` 配置、`960×544`、`BOOT=system/first.iet` 和
`system/csv_vita.tbl`。此工程不把其他平台配置自动当作已兼容。
更新数据只替换 game 内容，不覆盖 savedata。

## 整理本地数据包

已有转换好的游戏数据时：

```sh
python3 tools/prepare-data.py --source /path/to/game
```

输出到 `dist/summerpocketsRB/`，不会收集存档、日志或旧缓存；已有输出时拒绝覆盖。
同一磁盘可加 `--mode hardlink` 节省空间。硬链接输出与源共享文件内容，作为只读分发目录使用；
需要编辑时选择默认的 copy 模式。将硬链接文件复制到 Vita 后就是正常文件。
Windows 上建议直接使用 Windows Python 整理 NTFS 数据，避免 WSL 跨文件系统开销。
中断的硬链接整理可以加 `--resume`，工具会逐一确认已有文件确实链接到相同输入，拒绝覆盖其他内容。

## 编译

准备 Linux/WSL、VitaSDK（本机验证 GCC 15.2.0）、CMake、Python 3、g++、make、
Rust `nightly-2026-08-28` 和 `rust-src`：

```sh
export VITASDK=/opt/vitasdk
rustup toolchain install nightly-2026-08-28 --component rust-src
bash tools/build-deps.sh
bash tools/build-vita.sh
```

依赖编译结果位于 `.work/deps/`，生成文件位于 `release/`。
已有完整依赖缓存时只需第二个构建命令。不会查找旧工程目录或要求复制其 Git 历史。
Windows 可在 WSL 中运行上述命令。

运行器保留 320 MiB heap、ATTRIBUTE2=12 和 UNSAFE SELF 配置。
Vita3K 启动验证与 PSV 真机兼容性分别记录；目前不宣称真机已通过。
用户气泡原样保留，其透明图标和 290×164 启动图尚未进行真机验证。

源码、依赖版本与许可证见 [UPSTREAM.md](UPSTREAM.md)。
项目仅分发专用运行器及工具，游戏数据由用户自行提供。
