# WGSS 插件资源 · 包格式 2

包格式、模拟 API、Wasm ABI、存档格式和插件自身版本分别管理。当前 API 和 ABI 均为 1。旧格式 1 仍接受原有的清单和 Wasm 两个文件。格式 2 在同一个 ZIP32 中声明资源，宿主按路径从包内读取，不解压到插件指定的目录。

## 插件分类

在 manifest.json 顶层填写一个 `tag` 字符串，例如 `"tag": "经济"`。格式 1 和 2 均支持，纯数据包、混合包和代码包使用同一字段。标签长度为 1 到 16 个 Unicode 字符，允许字母、数字、汉字、下划线和短横线，至少含一个字母或数字。空串、空格、数组及 null 均会被拒绝。兼容旧包时，缺失字段按「其他」处理。

推荐沿用现有标签。客户端会把下表的英文名（忽略大小写）合并到同名中文组。其余合法标签按原文建组。

| 标签 | 英文名 |
| --- | --- |
| 模式、剧本、世界、地图 | mode、scenario、world、map |
| 历法、人口、经济、军事、外交 | calendar、population、economy、military、diplomacy |
| AI、界面、其他 | ai、ui、other |

宿主通过 `list_modules.available[].tag` 返回分类。标签不授予权限，不绑定服务，也不决定界面类型、更新顺序或依赖关系。修改标签会改变清单摘要，已发布的包必须升级版本。旧客户端会拒绝未知清单字段，请先更新客户端。无需修改旧存档的包。

## 打包

以仓库根目录为工作目录。[地球清单](../official%20plugins/atlas/earth.json) 是纯数据样例，[人口清单](../official%20plugins/atlas/population.json) 是带私有参数的代码样例。以下命令将纯数据包输出到当前目录。

```sh
python3 sdk/pack.py "official plugins/atlas/earth.json" - earth.wgss-plugin
cargo run --locked --bin wgss-plugin -- check earth.wgss-plugin
```

- 清单设置 `package_format` 为 2。代码包设置 `entry` 为 `plugin.wasm`，打包时把第二个参数换成 Wasm 文件。可以省略资源。
- 纯数据包设置 `entry` 为 null，至少提供一个资源，配置为 `{}`。可声明精确依赖，不参与更新、消息、服务、能力、面板和资源读取，不实例化 Wasm。
- 资源相对于源清单所在目录。清单片段如下。打包器读取声明的文件，计算每个文件的 SHA-256 并写入包内清单。未声明的文件不打包。

```json
{
  "resources": {
    "data/year.json": {"access": "simulation"},
    "assets/example.layer.json": {"access": "display"}
  }
}
```

## 资源访问

| access | 内容 | 读者 |
| --- | --- | --- |
| display | 任意字节，格式由展示组件校验 | 当前会话的宿主展示接口 |
| simulation | 受限 JSON，数值只允许整数 | 声明读取的本包或精确依赖方 |
| private | 同上 | 声明读取的本包代码 |

例如历法在初始化和查询时读取年份。跨包依赖必须同时出现在版本选择和 requires 中。宿主创建或恢复会话时解析资源，按操作向 Wasm 请求附加只读输入，例中读取 `request.resources.year`。修改输入副本不会改动资源。

```json
{
  "requires": [{"id":"official.scenario.1913","version":"3.1.0"}],
  "reads": {
    "year": {"package":"official.scenario.1913","path":"data/year.json","on":["init","query"]}
  }
}
```

每个别名可指定 1 到 7 个不重复的操作，支持 init、on_step、on_event、command、query、validate_state、validate_event 和已声明的具名查询，例如 `query:neighbors`。通用 query 和具名查询合并注入。没有匹配资源时不增加请求字段。

前端通过 list_modules 的 display 列表发现资源。调用 `read_display_resource` 传入 package 和 path，返回 Base64。仅能读取当前版本已启用的 display 文件。独立的[界面包](../official%20plugins/classic/README.md)通过 read_ui_layout 读取固定路径的公开布局，无需加入模拟。地图可导入以 .layer.json 结尾的地区着色文件。其他展示格式需要对应的宿主组件。private 限制运行时访问，分发给玩家的 ZIP 不提供保密性。

## 边界与存档

- ZIP 最大 2,200,000 字节，清单最大 32 KiB，Wasm 最大 2 MiB。最多 64 个资源，每包资源解压后合计最多 8 MiB，安装目录资源合计最多 64 MiB。
- 路径最长 192 字节，根目录为 data、assets 或 locales。各段使用 ASCII 字母、数字、下划线、短横和点，不能以点开头。拒绝重复、越界、未声明或缺失的文件。校验 ZIP 结构、长度、CRC 和资源摘要。
- 每包最多声明 64 个读取别名。资源按绑定操作重复计入 512 KiB 预算。每次操作注入的资源对象编码后最多 128 KiB，完整请求仍受 1536 KiB 限制。大地图几何走展示接口。
- 存档保存内容身份及可变状态。数据包状态为 null。清单摘要覆盖资源声明和文件摘要，同一 ID 和版本换内容会冲突。恢复需保留原包。摘要校验不能认证作者身份。
