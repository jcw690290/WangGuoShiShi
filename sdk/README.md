# Wasm 插件快速入门 · 0.2 试验版

新插件请在清单顶层填写单个分类标签，例如 `"tag": "军事"`。参见[标签规范与兼容规则](../docs/plugin-resources.md#插件分类)。

新插件可使用[包格式 2 和资源接口](../docs/plugin-resources.md)，支持纯数据、代码和带资源的代码包。

[独立教育插件与面板开发](education/README.md)

[阶段 2 微型世界示例](../docs/kernel/settlement.md)演示排队订单、库存争用和逐步回放。

[只想安装和使用插件？请看玩家指南](../docs/plugins.md)

已有新版验证客户端的玩家直接导入打好的包。只有制作包时才需要安装对应编译器。浏览器单机游戏已迁至 [Legacy](https://github.com/jcw690290/WangGuoShiShi-Legacy)。请仅使用可信来源的试验包，内容摘要不验证发布者身份。

## 设计第一个插件

先用[玩法插件设计指南](../docs/plugin-design.md)确定谁写状态、谁订阅事件，再从下方计数器或[教育模板](education/README.md)开始。固定定义与频繁写回的数据分开存放。服务负责绑定提供者，事件在下一逻辑步投递，查询只读。

每个模块的显式状态最多 1 MiB。单次回调最多 5,000 万 fuel，一个逻辑步内所有更新、事件处理和隐式校验共享 3 亿 fuel 和 256 次回调。先测单个包，再测一整组同时更新和长期存档增长。见[执行策略](../docs/kernel/wasm.md)和[分区对照测试](../docs/kernel/scale.md)。

升级包时保留旧版本和摘要。状态结构变化要明确 schema 与转换路径，参照[旧档副本迁移](../docs/kernel/recovery.md)。

## 在原生验证页运行

[Windows 桌面启动与 Android 调试](../docs/launch.md) · [玩家安装说明](../docs/plugins.md)

1. 启动客户端，通过「设置」打开 Kernel Lab。开发者可在仓库根目录运行 `npm ci` 和 `npm run lab`，先安装 Tauri 2 系统依赖。
2. 在“导入本地插件包”依次选择 **counter-rust.wgss-plugin 或 counter-c.wgss-plugin 之一** 和 observer-standalone.wgss-plugin。计数器两个实现故意使用相同 ID 与版本，不可在同一安装目录互相覆盖。
3. 只勾选 example.counter 和 example.observer 1.1.0。保留空配置，点击“新建会话”。旧 observer.wgss-plugin 依赖测试专用的 fixture.counter，仅用于回归测试。
4. 输入 `{"module_id":"example.counter","name":"add","schema":1,"payload":{"amount":7}}` 后点击“发送命令”。返回值中的 sample 是 64 位十进制字符串。此时点击“保存”“关闭”“读取”。把消息改为下方查询，点击“发送查询”，结果应为 null。推进一步再查询，应收到 seq 和 step 均为字符串 1、value 为 7 的记录。

```json
{"module_id":"example.observer","name":"summary","schema":1,"payload":{}}
```

## 构建与一致性测试

下列命令在源码仓库根目录执行。Linux 实测工具为 rustc/cargo 1.93.1、Clang 和 wasm-ld 19.1.7、Python 3。将 clang-19 和 wasm-ld-19 放入 PATH。已安装 Wasm 目标后可仅运行 `sh sdk/build-rust.sh` 构建 Rust 工件。根工作区的普通测试不要求这些 guest 工具。

```sh
cargo build --locked --bin wgss-plugin
rustup target add wasm32v1-none
sh sdk/build.sh
python3 sdk/verify.py target/debug/wgss-plugin
```

宿主只构建一次。生成包在 sdk/dist 下。verify.py 在独立临时目录分别运行两种语言工件，按 vectors.json 比对结果，并检查冲突、旧版本选择、错误包及恢复行为。也可以单独执行以下命令。

```sh
LAB=$(mktemp -d)
target/debug/wgss-plugin check sdk/dist/counter-rust.wgss-plugin
target/debug/wgss-plugin install "$LAB" sdk/dist/counter-rust.wgss-plugin
target/debug/wgss-plugin install "$LAB" sdk/dist/observer.wgss-plugin
target/debug/wgss-plugin list "$LAB"
target/debug/wgss-plugin demo "$LAB"
```

demo 只用于提供的对照样例，使用固定种子 42。要运行自定义 ID，请从原生页选择具体版本并使用消息输入框。CLI 安装目录与原生页面的应用目录分开。

## 制作自己的包

复制 counter-rust 或 counter-c 及 counter.json，修改 ID、版本、消息和状态声明。Rust 模板通过 wgss_guest::plugin! 导出入口，使用 applied、read、reject、fault 和 random。C 模板包含 c/wgss.h，通过 WGSS_PLUGIN 封装四个导出，使用 FIELD、unsigned_field、PUT 和 number 读取字段、写入固定 JSON 和整数。C 头文件针对宿主已经检查的紧凑 JSON 与 ASCII 键，未封装任意业务字符串转义。Rust 的分配器与 C 的输入输出缓冲仅在单次调用中有效。

参考 build.sh 的编译参数，使用以下方式将清单与产物打包，再执行 check。格式 1 的 pack.py 只打包原始字节，不替代校验。相同版本的清单或代码只要任一字节改变，就需要更换版本。

```sh
python3 sdk/pack.py my-manifest.json my-code.wasm my.wgss-plugin
target/debug/wgss-plugin check my.wgss-plugin
```

## 样例业务接口

- example.counter 的 add 命令接收 `{"amount":7}`。只接受正 u32 且累计值不溢出。先抽一个随机数，再检查参数，专门测试拒绝后随机流恢复。成功发布 changed，载荷与 value 查询及持久状态相同，均为 `{"value":7}` 结构。查询参数为 `{}`。
- example.observer 的 summary 查询返回最后一次 changed 的值、序号和处理步骤。未收到时为 null。命令、查询、事件和状态 schema 均为 1。字段约束见 messages.schema.json，各定义用 $defs 名称引用，十进制字符串还要检查 u64 上界。
- 样例只展示计数与事件。旧游戏未向外部插件开放玩法、地图、存档或 UI 权限。

## 服务绑定与库存实验

在插件包清单中增加可选的 `services` 对象。提供者见 [Rust 库存 A](stock-a.json) 和 [C 库存 B](stock-b.json)，二者复用计数器逻辑，将累计值解释为入库量。[消费插件](consumer.json) 只声明服务接口。它根据最近一次库存通知计算一笔 5 件订单可满足的数量，尚不跨模块扣减库存。

```json
{
  "services": {
    "requires": {"inventory": 1},
    "optional": {"stats": 1},
    "conflicts": ["example.incompatible"],
    "subscribes": [{"service":"inventory","name":"changed","schema":1}]
  }
}
```

- 服务名沿用模块 ID 语法。提供者声明 `"services":{"provides":{"inventory":1}}`。版本是精确正整数，独立于包版本和消息 schema。顶层 requires 和 subscribes 仍按具体模块解析。
- 每个服务在一个会话中只有一个选定提供者。启用多个候选时，在验证页「服务提供者」填写 `{"inventory":"stock.b"}`，或在 Profile.providers 指定。候选仍可执行自己的逻辑，服务订阅只接收选定来源的事件。事件保留真实来源，下一步投递。
- 必需服务缺失、版本不匹配、循环依赖、冲突模块同时启用或选择不明确会阻止新建会话。可选服务缺失或版本不符时跳过相关订阅，在会话详情的 unavailable 中列明。conflicts 是模块 ID 列表。服务声明本身不开放同步调用或共享状态。
- 含非空服务声明的会话使用格式 2 快照，记录绑定、初始化顺序及缺失的可选服务。恢复时重新核对绑定、精确包版本、Wasm 摘要、策略和更新顺序。无服务声明的组合仍使用格式 1。切换实现需新建会话。

按前述步骤构建宿主和 SDK 后运行。先只启用 A，再同时启用 A、B 并选择 B，结果应分别为 3 和 5。两者都走保存、恢复、推进一步的路径。

```sh
LAB=$(mktemp -d)
HOST=target/debug/wgss-plugin
for package in stock-a stock-b consumer; do
  "$HOST" install "$LAB" "sdk/dist/$package.wgss-plugin"
done
"$HOST" inventory "$LAB" auto stock.a
"$HOST" inventory "$LAB" stock.b stock.a stock.b
```

在 Kernel Lab 中导入三个包，勾选它们，选择 stock.b 后新建会话。发送命令 `{"module_id":"stock.b","name":"add","schema":1,"payload":{"amount":8}}`，保存、关闭、读取。查询 `{"module_id":"stock.consumer","name":"available","schema":1,"payload":{}}`，应先返回 null，推进一步后返回 5。清空选择为 `{}` 并尝试新建，应报告多候选且保留当前会话。
