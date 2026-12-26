<h1 align="center">
  <img src="assets/logo.svg" alt="Quipu 标志" width="64" valign="middle"> Quipu
</h1>

<p align="center">
  <img alt="macOS 和 Windows" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows-d97706?style=flat-square&labelColor=1c1917">
  <img alt="使用 Rust 1.100 编写" src="https://img.shields.io/badge/Rust-1.100-d97706?style=flat-square&logo=rust&logoColor=white&labelColor=1c1917">
  <img alt="许可证：MIT 或 Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-d97706?style=flat-square&labelColor=1c1917">
  <a href="DEPENDENCIES.md"><img alt="记忆核心零依赖" src="https://img.shields.io/badge/dependencies-0-d97706?style=flat-square&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/actions/workflows/ci.yml"><img alt="CI 状态" src="https://img.shields.io/github/actions/workflow/status/limeflash/quipu/ci.yml?style=flat-square&label=CI&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases/latest"><img alt="最新版本" src="https://img.shields.io/github/v/release/limeflash/quipu?style=flat-square&label=release&color=d97706&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases"><img alt="所有版本的下载量" src="https://img.shields.io/github/downloads/limeflash/quipu/total?style=flat-square&color=d97706&labelColor=1c1917"></a>
</p>

<p align="center">
  <sub><a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · 简体中文 · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.fa.md">فارسی</a></sub>
</p>

<h2 align="center">会自己写的编程智能体记忆。</h2>

<p align="center">
  Quipu 会记录 Claude Code、Codex、OpenCode 和 Mistral Vibe 做过的事，把它们整理成少量可搜索的记录，并在下一次会话中交还给智能体，无论你在哪台设备上。它是一个只依赖 Rust 标准库的单一二进制文件：没有 crate，没有服务器，没有守护进程。敏感信息在写入磁盘之前就会被移除，工作和个人内容也绝不会混在一起。
</p>

<h3 align="center"><a href="https://github.com/limeflash/quipu/releases"><ins>下载 Quipu</ins></a> &nbsp;·&nbsp; <a href="#install"><ins>安装</ins></a> &nbsp;·&nbsp; <a href="#features"><ins>功能导览 →</ins></a></h3>

<p align="center">
  <picture>
    <img src="docs/screenshots/overview.webp" width="960" alt="Quipu 本地网页界面的“概览”页：两项等待回答的权限、按项目划分的记录点阵图，以及本周智能体使用记忆的频率">
  </picture>
</p>

<p align="center"><sub>本页所有图片都取自一个演示空间（<a href="scripts/readme-shots.py">scripts/readme-shots.py</a>）。</sub></p>

> *quipu*（奇普）是印加人用打结的绳索做成的记录：不靠文字保存的记忆。

<a id="features"></a>

## 功能

<table>
<tr>
<td width="50%" valign="middle">

### 自己写，不用你操心

智能体的钩子会把每条提示词、每次工具调用和每一轮的结束都交给 Quipu。后台的 drain 任务再把它们交给你选定的模型，由模型写出少量记录：决策、缺陷原因、配置、摘要。没有人需要记得去保存。

[源码 →](src/drain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/records.webp" width="100%" alt="“记录”页：一个记录列表，每条都标明类型（如决策、缺陷或配置）、标题和所属项目"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 捕获从不碍事

钩子会先清除敏感信息，再向本地缓冲区写入一个文件，几毫秒内就退出。它从不接触网络，所以模型慢或网络断开，都不会拖住智能体。

[源码 →](src/hook.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/sessions.webp" width="100%" alt="“会话”页：按天和小时显示一周活动的热力图，下方是会话列表"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 搜索会告诉你它是怎么找到的

新会话开始时会带上一小段记忆；之后智能体通过 MCP 工具搜索。搜索会沿着一个阶梯逐级降级（精确 ID、全部词、任一词、三元组），并在每条结果上标明是哪一级找到的。

[源码 →](src/search.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/search.webp" width="100%" alt="搜索结果：每条结果都显示记录的预览，以及说明它是如何被找到的标签"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 每台设备上都是同一份记忆

记录以加密封存的数据包形式，通过任意兼容 S3 的存储桶或共享文件夹传递。它们由操作系统自带的密码学功能做端到端加密，所以存储里始终只有密文。第二台设备只需一串配对字符串就能加入。

[源码 →](src/sync.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/machines.webp" width="100%" alt="“设备”页：同一个空间里的两台设备，一台标为 macOS，一台标为 Windows"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 每个智能体只需点一下

`quipu ui` 会打开一个本地页面，用来查看和管理记忆。在“设置”里，为 Claude Code、Codex、OpenCode、Mistral Vibe 或 Google Antigravity 点击“安装”即可：钩子、MCP 服务器，以及智能体指令里的一段说明，原有内容会先备份。

[源码 →](src/agents.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/settings.webp" width="100%" alt="“设置”中的“智能体”部分：五行分别对应 Claude Code、Codex、OpenCode、Mistral Vibe 和 Antigravity，每行都有一个“安装”按钮"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 由谁来写，你说了算

默认由模型来写：决策、经验教训、修复和摘要。也可以只保留对话，完全不调用模型。每个选项都会展示：同样一段工作它能留下什么、要花多少钱。

[源码 →](src/writer.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/writing.webp" width="100%" alt="“设置”中的“写入”部分：四个选项卡片（模型；对话，附搜索词；对话，加上智能体自己的笔记；仅对话），以及一个所保留内容的示例"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 权限要等你点头

说过一次的“直接推到 main 上吧”，并不是永久有效的规则。听起来像长期授权的话会被单独存放，任何智能体都看不到，只有你允许之后它才开始生效。

[源码 →](src/permission.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/permissions.webp" width="100%" alt="“权限”卡片：两项未生效的权限，各自显示当事人的原话、适用范围，以及“不允许”和“允许”按钮"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 带上限的模型链

模型从上到下依次尝试，直到有一个给出回答。每个模型都可以设置自己的每小时和每天调用上限，页面会显示已经用了多少。

[源码 →](src/chain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/models.webp" width="100%" alt="“模型与费用”页：一个主模型、一个带调用上限的备用模型，以及每天的调用次数"></picture>
</td>
</tr>
</table>

此外：

- **保留历史，而不是覆盖。** 记录有版本：`quipu history` 列出所有版本，`quipu restore` 恢复某个版本，`quipu forget` 把一条记录从所有设备上的所有回答中移除，但其文本仍保留在历史里；`quipu erase` 则永久删除文本本身。
- **工作与个人从构造上就是分开的。** 一个*空间*拥有自己独立的目录、密钥、存储和模型链。一个进程只会打开一个空间，每条命令都必须带 `--space`，没有默认值。拒绝列表（`deny_remotes`、`deny_paths`）会在写盘之前丢弃那些不该出现在这里的仓库的事件。
- **关闭的会话。** 会话一旦提到被拒绝的文件夹或仓库，就会被关闭：无论之后做什么，它都从记忆里得不到任何内容，也不会被记录。`quipu status` 会列出已关闭的会话，附时间和触发的规则。如果某次调用没能及时检查完，会话只会关闭到一个独立进程把它检查完为止，通常只需几秒。新会话可以立即使用记忆；要打开已关闭的会话，由它的主人在“安全”页点击*打开会话*，或在终端运行 `quipu reopen --space <name> <session>`。不在电脑前时，可以用手机完成：在同一页面接入你自己的 Telegram 机器人，会话被关闭时它会发消息给你，你让它打开，它就打开。任何路径、项目或工作内容都不会发到 Telegram。
- **记忆核心零 crate。** 存储、索引、全文搜索、JSON、MCP 服务器，以及页面背后的 HTTP 服务器，全都基于 `std` 在本项目中实现。HTTPS 通过系统的 `curl` 完成。
- **不自己写密码学。** 加密交给操作系统：macOS 上是 CommonCrypto，Windows 上是 BCrypt (CNG)，通过 `extern` 调用。密钥是空间文件夹里的一个私有文件 `sync.key`。备份就是 `~/.quipu` 文件夹的一份副本，密钥也在其中。
- **macOS 和 Windows 同等重要。** 只在其中一个系统上通过的测试，就是缺陷。

“零 crate”唯一的例外是网页本身：`ui/` 是一个独立的包（Leptos，编译为 WebAssembly），记忆的二进制文件既不链接它，也不依赖它。详见 [DEPENDENCIES.md](DEPENDENCIES.md)。

## 给你自己应用的记忆

Quipu 是给编程智能体用的。如果是你的应用或网站里的助手，另有一个独立模块 **[quipu-embed](https://github.com/limeflash/quipu-embed)**：一个 WebAssembly 文件加一层很薄的 JavaScript 封装，没有依赖。它把用户告诉助手的内容记成一条条独立的笔记，用户可以查看、修改和撤销。笔记存在你的数据库里，模型用你的密钥调用。目前是早期版本：在 1.0 之前 API 还会变化。

## 数据

所有关于质量的说法，都是内置评测工具（`quipu eval`）给出的数字。这些数据**测自作者自己的真实会话，评测集不公开**。基线是 Quipu 所取代的那套记忆，一个 [engram](https://github.com/Gentleman-Programming/engram) 的分支。

| | Quipu | 基线 |
|---|---|---|
| 钩子延迟，p50 / p95，Windows（Edit，4 KB） | 8.4 / 9.4 ms | 41 / 46 ms |
| 钩子延迟，macOS，所有事件类型 | p50 为 2.5–3.9 ms，p95 低于 5 ms | 未测量 |
| 搜索 p95，20,000 / 100,000 条记录，Windows | 0.77 / 2.49 ms | 未测量 |
| 脱敏：28 个预置敏感信息 × 4 个入口 | 0 个写入磁盘；31 个样本中 0 个误报 | 未测量 |
| 召回：正确 / 部分正确 / 错误 / 未找到 | 240 个问题中 146 / 34 / 29 / 31 | 48 个问题中 21 / 20 / 0 / 7 |
| 60 条记录的审查：有用 / 噪声 / 重复 | 46 / 14 / 0 | 45 / 11 / 4 |
| 模型调用与输入 token | 156 次调用（每轮 1.32 次），118 轮共 1.07 M token | 112 次调用，每天 0.72 M token |
| 关键词搜索：前 5 条结果中出现答案 | 92% | 未测量 |

请如实地看待这些数字：

- **召回、审查和成本并不是同口径的对比。** 基线的数字来自另一个语料和另一套流程，所以它们只能说明大致形态，不能说明谁赢了。Quipu 的各行都是在六个会话上跑一次的结果，由便宜的模型写、较强的模型评。Quipu 给出的错误答案比基线更多，其中大多是过时的事实。
- Windows 上的**钩子延迟**是在开启实时杀毒软件的情况下测的。基线的数字是更早测的，并非并排对比。
- **节省 token，初步数字。** 智能体只靠记忆回答 27 个问题，用掉的 token 约为同一个智能体只看项目文件时的一半（平均 3,515 对 7,181），而且答对的次数至少一样多（13 对 11）。只跑了一次，用的是一个便宜的智能体模型，涉及两个项目：不能当作定论。

评测流程、每一组对照和各种限制条件，见 [docs/DESIGN.md §12](docs/DESIGN.md#12-eval-harness)。在公开基准上的正面对比已列入计划，但尚未运行：[docs/benchmarks.md](docs/benchmarks.md)。

<a id="install"></a>

## 安装

**macOS**

```sh
curl -fsSL https://raw.githubusercontent.com/limeflash/quipu/main/install.sh | sh
```

**Windows**（PowerShell）

```powershell
irm https://raw.githubusercontent.com/limeflash/quipu/main/install.ps1 | iex
```

脚本会下载最新的[发布版本](https://github.com/limeflash/quipu/releases)，在安装任何内容之前先用 `SHA256SUMS.txt` 校验，把 `quipu` 及其页面放进 `~/.local/bin`（`%USERPROFILE%\.local\bin`），并创建名为 `personal` 的空间。

**或者让你的智能体来装。** 对 Claude Code、Codex、OpenCode 或 Vibe 说：

> Install Quipu by following https://github.com/limeflash/quipu/blob/main/docs/install-for-agents.md

它会安装程序、连接你指定的智能体，并把模型密钥留给你在页面上自己输入。

### 下载安全吗？

- 每个发布版本都由 [GitHub Actions](.github/workflows/release.yml) 基于带标签的提交公开构建，不会上传任何其他内容。
- `SHA256SUMS.txt` 列出了每个文件的校验和；安装脚本会拒绝校验不匹配的下载。
- 每个文件都带有签名的构建证明：`gh attestation verify quipu-windows-x64.zip --repo limeflash/quipu` 可以证明它出自本仓库的工作流。
- 每个文件在发布时都会经过 VirusTotal 扫描，报告链接在发布说明中。
- 二进制文件目前还没有用付费证书做代码签名，所以 Windows SmartScreen 在首次运行时可能会发出警告。

<details>
<summary><b>从源码构建</b></summary>

你需要 Rust 1.100；如果要构建网页，还需要 `trunk` 和 `wasm32-unknown-unknown` 目标。

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk
```

**macOS**

```sh
cargo build --release
(cd ui && trunk build --release)
mkdir -p ~/.local/bin
rm -f ~/.local/bin/quipu && cp target/release/quipu ~/.local/bin/ && codesign -s - -f ~/.local/bin/quipu
rm -rf ~/.local/bin/ui && cp -R ui/dist ~/.local/bin/ui
```

复制前要先删除：直接覆盖已签名的二进制文件，会让它被系统悄悄杀掉。

**Windows**（PowerShell）

```powershell
cargo build --release
cd ui; trunk build --release; cd ..
New-Item -ItemType Directory -Force "$env:USERPROFILE\.local\bin" | Out-Null
Copy-Item target\release\quipu.exe "$env:USERPROFILE\.local\bin\"
Copy-Item -Recurse -Force ui\dist "$env:USERPROFILE\.local\bin\ui"
```

把 `~/.local/bin`（`%USERPROFILE%\.local\bin`）加入 `PATH`。页面的文件放在二进制文件旁边的 `ui/` 中。

</details>

**设置**

```sh
quipu ui --space personal
```

页面会在浏览器中打开。在“设置”里，为你用到的每个智能体点击 **安装**，并在同一处设置模型及其密钥。在终端里，`quipu install <agent> --space personal` 效果相同（`claude-code`、`codex`、`opencode`、`vibe`、`antigravity`），`quipu agents --space personal` 会显示当前已连接的内容。

| 智能体 | “安装”会连接什么 |
|---|---|
| Claude Code | 钩子、MCP 服务器、`CLAUDE.md` 中的一段说明 |
| Codex | 钩子、MCP 服务器、`AGENTS.md` 中的一段说明 |
| OpenCode | 一个插件、MCP 服务器、`AGENTS.md` 中的一段说明 |
| Mistral Vibe | 钩子、MCP 服务器、`AGENTS.md` 中的一段说明 |
| Google Antigravity | 钩子、MCP 服务器、`GEMINI.md` 中的一段说明；不会捕获智能体的回答（[缺什么、为什么](docs/antigravity.md)） |

如果你更想自己编辑智能体的配置，`quipu setup --space personal` 会打印出同样的设置，但不会改动任何内容。要添加第二台设备，请在第一台上运行 `quipu pair show`，在第二台上运行 `quipu pair join`。

## 命令

每条命令都接受 `--space <name>`。不带参数运行 `quipu` 会打印完整用法。

| 命令 | 作用 |
|---|---|
| `init` | 创建一个空间 |
| `ui [--port N] [--no-open]` | 在浏览器中打开记忆；仅限本地 |
| `install <agent>` · `uninstall <agent>` · `agents` | 连接一个智能体（`claude-code`、`codex`、`opencode`、`vibe`、`antigravity`）；再把它断开；列出已连接的内容 |
| `setup` | 打印连接智能体所需的设置；不做任何改动 |
| `status` · `probe` | 查看待处理和已写入的内容；测试每个模型后端是否可达 |
| `search [--project K] [--strict] [--limit N] [--json] <query>` | 搜索记录；会说明每条结果是怎么找到的 |
| `get <id>` · `history <id>` | 完整查看一条记录；查看它的所有版本 |
| `restore <id> [--version N]` · `forget <id>` | 把较早的版本设为当前版本；把一条记录从所有回答中移除 |
| `permissions [<id>]` | 查看在等你点头的内容；带上 id 时，会在终端里询问是否允许 |
| `erase <id> [--keep ID,ID]` | 永久删除一条记录的文本：它的各个版本，以及包含它的对话、摘要和已存事件，本机、共享存储和其他设备上的都删。会先全部列出，并在终端里询问。备份和智能体自己的会话记录是它够不到的 |
| `add --kind … --title … --what …` | 手动写入一条记录（和其他记录一样会做脱敏） |
| `move --project <host/owner/repo> <session>…` | 把某个会话中没有项目的记录归到一个项目下 |
| `sync` · `store check` | 发布并接收数据包；测试存储 |
| `pair show` · `pair join` · `rotate --yes` | 让另一台设备加入空间；签发新密钥 |
| `reindex` | 根据日志重建搜索索引 |
| `import engram <export.json>` | 从 engram 自己的导出文件导入其记忆 |
| `import recallium [--map FILE] [--dry-run]` | 接收本机上运行的 Recallium 里的记忆（[给智能体的指南](docs/MOVE-FROM-RECALLIUM.md)） |
| `import translate --next <n>` · `--apply <file>` · `--keep <id>…` | 不是空间所用语言的记录会等待翻译：取出一批、把译好的写回、让其中一些原样放行 |
| `export --out <file>` · `import quipu <file> [--own]` | 把当前记录导出为纯文本文件（每行一条），以及再导回；`--own` 让你手写的内容仍算作你的 |
| `hook <agent>` · `context` · `mcp` · `remind` | 智能体会调用的部分：捕获、会话开始时的记忆块、MCP 服务器（stdio）、可选的提示词提示 |
| `drain [--dry-run]` | 把缓冲区里的事件整理成记录（通常会自动启动） |
| `eval …` | 评测工具：延迟、脱敏、质量、召回、成本 |
| `version` | 打印版本号 |

## 工作原理

```mermaid
flowchart LR
    A[Coding agent] -- hooks --> H["quipu hook<br/>redact, no network"]
    H --> S[(spool)]
    S --> D["drain<br/>model chain"]
    D --> L[("log<br/>append-only")]
    L --> I[(index)]
    I --> M["MCP tools<br/>mem_search, mem_get, …"]
    I --> C["session start<br/>&lt;quipu-memory&gt; block"]
    I --> U["quipu ui<br/>local web page"]
    M --> A
    C --> A
    L <-- "sealed packs" --> B[("S3 bucket or folder<br/>ciphertext only")]
    B <--> O[other machine]
```

1. **捕获。** `quipu hook` 读取一份钩子数据，移除敏感信息，向缓冲区写入一个文件后退出。
2. **写入。** 每轮结束时，一个独立的 drain 进程会把缓冲区里的事件送入该空间的模型链，一个后端失败就换下一个。模型写出的内容会经过校验、再次脱敏，然后追加到日志中；已有的记录会得到一个新版本，而不是产生重复。
3. **召回。** 会话开始时，`quipu context` 会打印 `<quipu-memory>` 块。`quipu mcp` 提供只读工具：`mem_search`、`mem_get`、`mem_timeline`、`mem_projects`、`mem_status`；在设置了 `writer = agent` 的空间里还有 `mem_note`，智能体用它记下笔记。记录会作为带围栏、带标签的数据返回，并且只在它所属的项目内返回。
4. **同步。** 配有存储和密钥的空间会在每次 drain 之后发布，并在会话开始时以及智能体打开期间每五分钟接收其他设备的数据包。

## 设计

- [docs/DESIGN.md](docs/DESIGN.md)：设计文档，每个决策都附有来源和被否决的方案；评测工具和每一项测量
- [docs/PLAN.md](docs/PLAN.md)：调研计划和基线
- [docs/benchmarks.md](docs/benchmarks.md)：在公开基准上做正面对比的计划
- [docs/UI.md](docs/UI.md)：网页
- [DEPENDENCIES.md](DEPENDENCIES.md)：为什么不用 crate，以及例外情况
- [ROADMAP.md](ROADMAP.md)：已完成的和接下来要做的

## 致谢

没有从以下任何项目复制过代码。借鉴的是想法，每份笔记都写明了借鉴了什么、舍弃了什么以及原因：

- [engram](https://github.com/Gentleman-Programming/engram)：单一二进制文件、MCP 只读工具、按主题更新、分层搜索（[docs/engram.md](docs/engram.md)）
- [Honcho](https://github.com/plastic-labs/honcho)：关于用户的记录、后台整合、评测流程（[docs/honcho.md](docs/honcho.md)）
- [gbrain](https://github.com/garrytan/gbrain)：对由外部文本生成的记录设置信任等级（[docs/gbrain.md](docs/gbrain.md)）
- [mem0](https://github.com/mem0ai/mem0)：只增不删的历史，而不是删除（[docs/mem0.md](docs/mem0.md)）

## 参与贡献

请见 [CONTRIBUTING.md](CONTRIBUTING.md)。简而言之：只用 `std`，记忆核心本身不用任何 crate；不自己写密码学；测试要在 macOS 和 Windows 上都通过；关于质量的说法，必须附上支撑它的数字。

## 许可证

可任选 Apache License 2.0（[LICENSE-APACHE](LICENSE-APACHE)）或 MIT（[LICENSE-MIT](LICENSE-MIT)）之一授权使用。
