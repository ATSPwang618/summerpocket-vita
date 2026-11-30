# 来源与许可证

本仓库是 Summer Pockets REFLECTION BLUE 专用 Vita 运行器，应用 ID POCKE0001。
项目命名、构建和交付结构已独立；以下来源记录和第三方署名保留。

- 宿主基于 [DeQxJ00/Art3m1sPSV](https://github.com/DeQxJ00/Art3m1sPSV)，
  v1.5.5，提交 `a9ccf840b90c25fcb7ad2799c6a6a0f602efaeef`。
  本地专用修改包括固定游戏启动、去掉前端确认流程、数据目录隔离、气泡身份和构建重组。
  上游未在宿主根目录提供独立 LICENSE；此说明不替上游声明新的授权。
- Rust 核心源于 [DeQxJ00/art3m1s-core-psv](https://github.com/DeQxJ00/art3m1s-core-psv)，
  提交 `8f63b0201033a75f4f0bc60c92582cd3426d5f38`，见 [MPL 2.0](engine/core/LICENSE)。
  内部 crate 名、C ABI 和必要历史版权说明保持兼容，不作为应用品牌使用。
- E-mote 兼容层来源版本及文件哈希见 `engine/vendor/emote-recovery/source-manifest.json`。
- Tremor、FFmpeg、cJSON、stb、vitaShaRK 的许可证保留在各自源码目录。
- 字体许可证见 `licenses/MENU-FONT.txt`；vitaShaRK 许可证亦随 VPK 分发。
- 气泡素材由项目维护者提供。游戏名称、剧情、角色、音画素材归原权利人所有。

仅上传运行器源码、构建工具及气泡资源；正文脚本、游戏图片/声音、玩家存档、SDK、
专有系统模块、编译缓存和本地数据包不在源码仓库中。

本次本地宿主验证复用了已构建的核心库，其 SHA-256 为
`02619353c4f4e358c5d7081df1e9a7393c5176ea46db71c74ced9506321c609e`。
仓库包含核心源码及依赖构建脚本；不把复用库的宿主构建说成全依赖从零重建验证。
