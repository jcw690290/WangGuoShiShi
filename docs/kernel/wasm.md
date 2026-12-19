# Wasm 内核改进 · v0.2-draft.1 实施记录

[包格式 2](../plugin-resources.md) 已扩展资源校验、绑定和展示读取。以下格式 1 的约束继续用于旧包。

基于 PR #115 的 c9182db1dadcdcca0a686761e0d679a333a0acb8。[设计草案](wasm-draft.md)保留原始时点的状态说明。[作者指南](../../sdk/README.md)给出实际命令、样例协议与验证方法。当前为试验版，尚未冻结兼容性或发布客户端。

## 实现边界

- kernel-api 的 Manifest 持有 String 和 Vec。Rust 源码构造方式有变更，逻辑 API 仍为 1。kernel::validate_profile 只用元数据核对依赖、订阅、更新顺序。kernel 的直接依赖仍只有 kernel-api 和 serde_json。
- crates/wasm 中的 Catalog 将安装包按 ID 与精确版本索引。命令行和自动化测试目录保留 fixture.counter 和 fixture.observer，正常客户端只注册插件包。安装先校验 ZIP、清单、Core 格式、能力和函数签名，再同目录临时写入、同步并禁止覆盖地提交。相同原始内容允许重新压缩。安装和列举不会实例化插件。目录不提供卸载或热替换接口。
- 格式 1 实现为严格 ZIP32 子集，只收两个连续根文件，允许存储或 Deflate。必须有本地长度和 CRC，拒绝数据描述符、压缩包尾注、加密和非普通文件，不将条目名当文件路径。建议使用 pack.py。
- Tauri 的 install_plugin 接收二进制 ZIP。create_session 接收 versions、config 和 updateOrder。前两者均按相同 ID 集合索引，版本字符串精确匹配，顺序仅含 updates 为真的模块。选择与活动版本分开显示。应用数据目录下的 plugins 保存包，session.json 保存快照。缺包、摘要、策略、消息或状态校验失败不会替换当前会话。
- 适配器用 wasmparser 0.228.0 的 WASM1 与 wasmi 2.0.6 的受限配置验证。显式选用 portable-dispatch，避免依赖编译器尾调用优化。调试构建中最初未启用该选项时，探针触发了原生栈溢出；修正后实际运行 Rust 和 C 两种实现。每个回调新建 Store，零捕获宿主函数借用本次 Context。内核持有随机流，拒绝时复原。宿主端无裸指针传递。
- Runtime 是可调用的会话边界，私有 Session 不可跳过操作预算。init、写回调、状态与事件校验都经过相同计费路径。每步单独计费。状态通过 validate_state 后才发布事件、记录 notes 和替换状态。内核仍对已发布事件执行 validate_event。Fault 终止后续模拟操作，不承诺跨模块回滚。
- 恢复先以保存版本解析目录，核对 API、状态版本、原始清单和代码 SHA-256、适配器版本、profile 和策略，之后才创建候选实例。init 后用经过校验的显式状态、流与队列替换临时结果。不保存 VM 堆或全局变量。

## 策略和限制

draft2 适用于格式 1 和 2 的新局。ABI 与包格式不变，执行策略参与存档身份校验。旧 Wasm 档请保留原宿主与原插件恢复，不能直接改写策略 ID。资源绑定和注入仍分别限 512 KiB 与 128 KiB。状态按紧凑 JSON 字节计，仍受节点数、字符串、线性内存及执行预算限制。旧插件自带的缓冲区不会自动扩大。

策略 ID 为 wasmi-2.0.6-core32-draft2。数值以 [policy.rs](../../crates/wasm/src/policy.rs) 为准。每包最多 2,200,000 字节，清单 32 KiB，代码 2 MiB，安装 64 包，单会话最多 64 个模块。单内存最多 128 页，调用深度 128。单回调 5000 万 fuel，单操作 3 亿 fuel 且最多 256 次回调。每个回调最多 64 次随机调用、64 个事件、16 条 notes。线协议 1536 KiB，显式状态 1 MiB，配置与单条载荷各 32 KiB，另外受内核 Profile 约束，验证页的单条载荷为 4096 字节。

这些是试验上限。编译、ZIP、宿主 JSON、文件 I/O、原生模块和整个进程的耗时或内存不由 fuel 保证。列表会读取并校验已安装包的清单和摘要，未做大目录性能优化。当前只有微型世界生产模块提供显式的旧档转换示例。没有签名验证、分发、自动更新、通用旧档迁移或跨平台确定性承诺。

## 本地实测 · 2026-12-13

| 项目 | 结果 |
| --- | --- |
| 根工作区 | cargo test --workspace --locked 通过 16 项，含 8 项新增 Wasm 测试。严格 Clippy 通过 |
| 两种语言 | 同一宿主、同一 ID 和输入，在隔离目录均通过 sdk/verify.py。以业务结果和后续随机样本对比，工件摘要不同 |
| Linux x86-64 | Debian 13、WebKitGTK 2.52.6、Tauri 2.13.0、Xvfb 与 D-Bus。宿主构建后生成并通过真实 IPC 导入两组包。保存、关闭、读取、推进、查询均成功。自动化传入文件字节，未手测系统文件选择器 |
| Windows x86-64 GNU | cargo build --locked --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu 交叉构建成功。未验证设备安装、执行或恢复 |
| Android | npx tauri android init --ci 报 Android SDK not found，缺 SDK、NDK 和设备，未验证 |
| 原有浏览器游戏 | npm test 117/117 和 npm run build 通过，仍有大块体积提示。未迁移原玩法，未手测浏览器流程 |

压力样本来自 Linux 调试构建。固定校验回复的测试模块连续 20 次导入和导出 120,025 字节状态，一次耗时约 146 ms。实际计数器连续 32 次命令加单步处理 33 个事件，一次测得 Rust 约 1.32 秒、C 约 0.97 秒，包含 Rust 观察者。这些数据用于复核限额路径，未控制并行负载，不能用来排名或承诺产品性能。可用 cargo test -p wgss-wasm state_and_result_limits -- --nocapture 和作者指南中的 demo 复测。

原生 IPC 复测先依次执行 npm ci、npm run lab:build、cargo build --locked --manifest-path src-tauri/Cargo.toml 和 sh sdk/build.sh，再在 Linux 桌面运行下列命令。每次使用独立应用目录，避免同版本不同工件冲突。

```sh
for guest in rust c; do
  XDG_DATA_HOME="$(mktemp -d)" WGSS_SMOKE=1 \
    WGSS_SMOKE_PACKAGES="$PWD/sdk/dist/counter-$guest.wgss-plugin:$PWD/sdk/dist/observer.wgss-plugin" \
    src-tauri/target/debug/wgss-host
done
```

两次均应输出 IPC smoke true，wasm 对象含字符串序号 1、步骤 1 和整数值 7。CI 已加入对应流程，本次未触发远端工作流。

宿主检查点格式、旧档范围与显式升级见[恢复契约](recovery.md)。
