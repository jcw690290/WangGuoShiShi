# 王国史诗 · Rust 内核 v0.1

实现依据为《WangGuoShiShi_Rust_Kernel_Spec_v0.1.1(1).md》第 5–11、13 节。默认游戏仍使用根目录的 index.html、原 TypeScript 引擎和 IndexedDB。这里的两个 fixture 只验证协议。现有游戏规则和存档尚未迁移。新增 Rust 代码模块需要重新构建客户端，尚不支持玩家独立安装新代码插件。

## 在仓库根目录验证

安装 rustup 后按 rust-toolchain.toml 使用 Rust 1.93.1。根工作区排除 src-tauri，核心测试无需 WebView、npm 或系统图形库。

```sh
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo tree --locked -p wgss-kernel
cargo run --locked -p wgss-kernel-lab
```

Node 22.18+，前端依赖见 package-lock.json。旧游戏仍可用 npm run dev 启动。

```sh
npm ci
npm test
npm run build
npm run lab:build
```

最后一条将独立页面写入 dist-lab。原生宿主另有 src-tauri/Cargo.lock，使用 Tauri 2.13.0。先装目标系统的 Tauri 2 前置工具，Linux 需要 GTK 3 和 WebKitGTK 4.1 开发库，Windows 建议使用 MSVC 构建工具和 WebView2。以下命令依次测试宿主、启动交互页面。只运行网页无法验证 IPC。

```sh
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run lab
```

1. 勾选观察者，新建会话。第 0 步计数为 0，观察记录为空。
2. 增加 7，查询。计数变为 7，观察记录仍为空。保存，关闭，读取。
3. 推进一步。第一条 changes 的 seq 和 step 均为字符串 1，value 为 7。再次推进，confirmations 出现字符串 2。
4. 增加 2147483647 应拒绝溢出，计数保持为 7。取消勾选再新建，仅启用计数器。读取会重新装配保存时的模块组合。

调试构建支持自动实测。在已构建页面的前提下，POSIX 终端运行下列命令。Windows PowerShell 可先设置 `$env:WGSS_SMOKE="1"`，再运行同一 cargo 命令，结束后移除该环境变量。页面自动调用真实命令，校验两种装配、重复保存、关闭重读、计数、事件步骤与序号，输出 IPC smoke true 并退出。若页面加载失败或没有收到结果，不能算通过。调试测试文件使用 smoke.json，交互使用 session.json。

```sh
WGSS_SMOKE=1 cargo run --locked --manifest-path src-tauri/Cargo.toml
```

Android 需要 JDK、Android SDK、NDK 和对应 Rust 目标。配置 JAVA_HOME、ANDROID_HOME 和 NDK_HOME 后，在本地执行 `npm run tauri -- android init` 生成平台工程，再执行 `npm run tauri -- android build --debug`，连接设备后执行 `npm run tauri -- android dev` 并按上述步骤手测。生成的工程不纳入本次补丁。

## 源码契约

- crates/kernel-api 定义 Module、Manifest、Context、Message、Profile、Snapshot 和 Diagnostic。Manifest 中依赖为 ID 和精确实现版本，消息为名称和结构版本，订阅额外指定源 ID。API、状态版本和消息版本从 1 开始。实例的私有数据由模块负责解析。新增模块在独立 crate 实现 Module，在 tools/kernel-lab 的 available 中加入构造函数，并由宿主选择配置。宿主共享这份装配表。
- Session::create 在初始化前校验清单、依赖图、订阅和更新名单。已启动实例依赖优先，销毁逆序 stop。新会话通过 Profile 固定配置。单个可变借用串行执行，Tauri 命令在异步运行时通过同一个 FIFO 互斥锁进入，保存与候选替换也持锁。前端等待结果，超时后不要自动重发。
- create_session 接收 observer 布尔值，list_modules 返回可用清单与当前会话。dispatch、query 接收 message 参数。示例为 `{"module_id":"fixture.counter","name":"add","schema":1,"payload":{"amount":7}}`。amount 使用 i32，value 和 summary 查询使用空对象。结果为 Applied、Rejected 或 Fault 单键对象。错误包含 code、module_id、operation、completed_step、attempted_step、reason。IPC 步数和事件序号均用十进制字符串。step 接收 1 到 1024 的 count，每步独立提交。save_session、load_session、close_session 无参数。
- 发布只写入下一批。每步先按序号取出完整旧队列，订阅者按 ID 升序执行，然后按 update_order 更新。回调看到正在执行的步号。默认队列上限 256，单条输入或事件 payload 的紧凑 JSON 不超过 4096 字节，每步最多 1024 个工作单位，每条事件、每次订阅回调和每次更新各算一个。回调中超限或执行失败进入 Faulted。故障保留诊断，阻止继续操作和有效保存。可关闭重建或读取已有有效文件。
- 模块须先校验再修改。Rejected 丢弃本次命令新增的事件和诊断备注，并恢复下一事件序号及模块的随机流；已有待投递事件不变。模块私有状态和外部操作不回滚。发布错误或事件校验失败仍是 Fault。不能抢占卡死的模块，也不保证从进程终止、内存耗尽或 abort 恢复。测试配置仅在 lab 中主动开启 test_fault。观察记录随测试增长，适合短会话。
- 随机协议 fnv1a64-splitmix64 v1 使用 64 位 FNV 偏移量异或 seed，按 ID 的 UTF-8 字节执行 FNV-1a，得到各模块独立 SplitMix64 状态。算法直接实现，固定向量见 context.rs。查询与诊断均无随机入口。尚未证明跨架构一致性。
- 格式 1 的 JSON 快照记录 Profile、版本、已完成步、模块状态、随机状态、待投递事件和下一序号。恢复要求模块版本与状态版本严格匹配。候选会话用保存的流和队列整体替换初始化结果，失败时保留当前会话。校验覆盖结构与协议引用，不提供防篡改认证。宿主在应用数据目录 org.wgss.kernellab 下同目录临时写入、同步并替换；文件操作失败单独返回。无自动检查点。

## 验收记录

2026-12-12，基线 3efcc6942b302b1795513b34c4a7b5a9a910449b，Debian 13 x86_64，rustc 和 cargo 1.93.1，Node 24.22.3，npm 11.19.1。核心行为测试位于 tools/kernel-lab/tests/protocol.rs、tools/kernel-lab/src/lib.rs 和 crates/kernel/src/context.rs。

| 项 | 结果 | 复核依据 |
| --- | --- | --- |
| K01 | 通过 | 根目录 cargo test --workspace --locked，7 项通过 |
| K02 | 通过 | cargo tree 中 kernel 仅直接引用 kernel-api 与 serde_json，API 仅引用 serde 和 serde_json |
| K03 | 通过 | assembly_errors 覆盖重复、缺失、循环、版本、消息、订阅错误 |
| K04 | 通过 | lifecycle_and_stable_subscribers 核对部分初始化失败和完整停止的释放顺序 |
| K05 | 通过 | assembly_errors 校验缺失、重复和未知更新项，探针区分初始化与更新顺序，逆序注册结果一致 |
| K06 | 通过 | Session 独占可变访问，end_to_end 顺序交错命令、查询、快照和推进，宿主操作共享同一锁 |
| K07 | 通过 | end_to_end 与 envelope_and_limits 对比拒绝前后全快照，验证注入故障、队列与工作量超限及故障后禁用操作 |
| K08 | 通过 | 同一事件按 a、b 分发，计数变化第 1 步送达，确认第 2 步记录 |
| K09 | 通过 | vector 固定向量，repeat_reorder_and_isolate 对比 20 步以及移除观察者后的独立流 |
| K10 | 通过 | end_to_end 在 add 后序列化 701 字节再恢复，每步全快照与连续运行相同；探针还验证初始化事件不会重放 |
| K11 | 通过 | invalid_restore_preserves_live_session 测试缺失模块、损坏状态、序号、事件、版本和配置，失败后旧快照不变 |
| K12 | 通过 | observer 只依赖公开契约与序列化库，宿主选择单模块或双模块，核心无具体模块分支 |
| K13 | Linux 通过 | WebKitGTK 2.52.6、Xvfb 和 Tauri 真实 IPC。两种模块装配，add 7，保存、关闭、读取、推进、查询均成功。宿主 failed_write_keeps_previous_file 测试通过 |
| K14 Windows | GNU 交叉构建通过，设备运行未验证 | MinGW-w64 GCC 14.2，x86_64-pc-windows-gnu 调试构建。file 确认 wgss-host.exe 为 x86-64 PE32+，导入表包含 WebView2Loader.dll。没有 Windows 设备，未验证 MSVC、安装包或 Windows 文件替换 |
| K14 Android | 构建与设备运行未验证 | npx tauri android init --ci 报 Android SDK not found，缺 SDK、NDK、adb 和连接设备，未生成 APK |

Windows 复核需要 MinGW-w64 的 gcc 和 windres，先运行 npm run lab:build，再执行以下命令。GNU 目标的自动导出曾超过 PE 序号上限，build.rs 仅对该目标的 cdylib 禁用自动导出。运行 EXE 时保留同目录的 WebView2Loader.dll。

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --locked --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu
```

Linux 云机使用临时解包的 Debian WebKitGTK 和 GTK 开发库，将临时 WebKitGTK 副本的子进程目录改到解包位置。编译时设置 CARGO_PROFILE_DEV_DEBUG=0，原生测试在独立 Xvfb 与 D-Bus 会话运行。上述环境处理不在客户端内。实际调试输出节选如下，进程退出码为 0。

```text
IPC smoke true: {"before":{"sample":null,"value":7,"summary":{"changes":[],"confirmations":[]}},"first":{"sample":"2833100441486345330","value":7,"summary":{"changes":[{"seq":"1","step":"1","value":7}],"confirmations":[]}},"second":{"sample":"14801481241583791452","value":7,"summary":{"changes":[{"seq":"1","step":"1","value":7}],"confirmations":["2"]}}}
```

旧版 npm test 全部 117 项通过，含存档校验和连续推进。npm run build 通过，Vite 提示已有主包超过 500 kB。未单独手测浏览器选国和存档界面。独立 npm run lab:build 通过。根工作区严格 Clippy 与两套 Cargo 格式检查通过。
