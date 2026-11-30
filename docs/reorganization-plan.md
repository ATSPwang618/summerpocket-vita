# 独立夏日口袋项目整理计划

目标：按用户指定的 tsik-vita 结构整理独立源码、VPK 和本地数据，并上传已有目标仓库。
用户已批准本次整理及推送；保留现有 main 初始提交，不覆盖历史、不推送其他分支。

## 目录与约束

- engine/vita：专用宿主及构建入口，固定 POCKE0001 / 00.10。
- engine/platform、engine/core、engine/vendor：平台层、Rust 核心和所需依赖源码。
- resources/sce_sys：用户气泡图片；必要字体及许可证单独保存。
- tools：构建、数据准备及验证；不依赖旧工作目录的绝对路径。
- release：VPK、eboot；dist/summerpocketsRB/game：本地可复制数据；两者均不提交。
- .work：编译缓存及验证证据，不提交。大型数据可用 NTFS 硬链接整理，避免再复制一份。
- 保留第三方许可证及 UPSTREAM.md 来源，不改动核心 ABI，不上传商业剧情和音画资源。

## 实施及验证

1. 导入已验证的专用宿主和依赖源码，替换项目名与旧构建脚本。
2. 用 tools/build-vita.sh 从新项目目录重新生成 release/summerpocket-vita.vpk。
3. 用 tools/prepare-data.py --source <现有游戏目录> --mode hardlink 整理本地数据。
4. 验证包身份、气泡字节、必需数据文件及源码边界；运行启动路径测试。
5. 只用用户指定的现有 Vita3K 和正式数据目录进行启动检查，不创建新的模拟器位置。
6. 检查 git 暂存文件和大文件；提交到 main；推送前后 git ls-remote 对照。
7. 确认新项目无旧目录依赖后，断开旧目录的外部链接并删除旧工程与临时产物。

完成依据：新目录可独立构建宿主、数据与 VPK 分类清楚、源码提交无 dist/release/缓存/玩家存档，
目标远端 main 与本地提交一致。真机兼容性不在本次验证范围。
