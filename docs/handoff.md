# 开发交接

这是一份当前交接，不是发布日志。保留接手下一轮需要的信息；已过时的内容替换掉，详细历史见 Git 和 PR。

## 当前交接 · 2026-12-19

- **Wasm 策略**：分支 `codex/wasm-policy-v3` 基于 #125（`9e774d8`）。draft2 将显式状态、单回调、单操作和模块上限改为 1 MiB、5,000 万 fuel、3 亿 fuel、64；同步扩容线协议与 C 示例，保留资源限制。旧 Wasm 档用原宿主恢复。
- **验证**：本地 Windows 缺少 Cargo，Rust、SDK、1913 回归与 Tauri IPC 以本 PR 的 Kernel CI 为准。Windows / Android 真机和真实经济负载未验证。下一步核对密集分区峰值和目标设备耗时。

- **基线**：`main` 的 [`28b7ab3`](https://github.com/jcw690290/WanGuoShiShi/commit/28b7ab3ad3dd9ed7961247b106d6a78e66b65bdc)，[#124](https://github.com/jcw690290/WanGuoShiShi/pull/124) 已合并。
- **已完成**：加入独立的 [Classic 界面包](../official%20plugins/classic/README.md)，插件列表按标签分组；官方 1913 组合升级至 3.1.0，历法改为一天四个 tick。
- **接续时保留的决定**：Classic 布局是纯数据，界面选择不进入模拟存档；`official.ui` 仍负责地图动态通知。旧档按原插件版本恢复，不要用新的模拟包覆盖旧版本。
- **验证**：#124 的 [Kernel CI](https://github.com/jcw690290/WanGuoShiShi/actions/runs/50482531562) 和 [Windows / Android 测试打包](https://github.com/jcw690290/WanGuoShiShi/actions/runs/50482531561) 已通过。未验证：Windows 和 Android 真机启动及存读档。
- **下一步（候选，未实施）**：Better Map 先确认河流、地形的数据来源与许可，选一小块区域验证图层。若将来要影响经济或军事，先定义独立的地形数据接口；不要让模拟规则依赖渲染颜色。
- **本地未推送工作**：本次只核对了远端，未检查其他开发者的本地工作区。

## 更新时保留这几项

- 改了什么；改动在哪个分支、提交或 PR。
- 哪些决定会影响后续工作，为什么这样做。
- 实际跑过哪些检查、结果如何；哪些没跑，哪些仍被卡住。
- 接手后最先做什么。未完成、未推送和未验证分别标明，不当成已交付。
