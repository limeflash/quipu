//! Simplified Chinese. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    // The title and the block heads
    ("Settings", "设置"),
    (
        "For the {space} space. Every change is written at once",
        "适用于 {space} 空间。所有改动都会立即保存",
    ),
    ("[ AGENTS ]", "[ 智能体 ]"),
    (
        "Codex asks to approve the new hooks the first time you open it. Until you approve them nothing is captured from Codex.",
        "你第一次打开 Codex 时，它会请你批准新的钩子。在批准之前，不会从 Codex 捕获任何内容。",
    ),
    (
        "Approved already? Nothing to do.",
        "已经批准过了？那就无需操作。",
    ),
    ("One more step, in Codex", "还需在 Codex 中完成一步"),
    ("Open Codex as you usually do", "像平时一样打开 Codex"),
    (
        "It lists the Quipu hooks and asks whether to trust them. Approve them",
        "它会列出 Quipu 的钩子，并询问是否信任。请批准",
    ),
    (
        "This page cannot see whether you approved them: Codex keeps that to itself. So no tick will ever appear here",
        "本页面无法得知你是否已批准：这一信息只保存在 Codex 内部。因此这里不会出现“已完成”的勾选标记",
    ),
    ("I approved them", "我已批准"),
    ("Remind me later", "稍后提醒我"),
    (
        "Where capture is installed. Uninstall removes only what Quipu added",
        "显示捕获的安装位置。卸载只会移除 Quipu 添加的内容",
    ),
    ("[ MEMORY ]", "[ 记忆 ]"),
    (
        "How records are written in this space",
        "此空间中记录的写法",
    ),
    ("[ THIS PAGE ]", "[ 本页面 ]"),
    (
        "Only how this window looks. Nothing about memory changes",
        "只影响此窗口的外观，不会改变记忆",
    ),
    ("[ QUALITY ]", "[ 质量 ]"),
    (
        "The latest measurements on real sessions. Read only",
        "在真实会话上的最新测量结果。只读",
    ),
    // Agents
    (
        "Hooks, the MCP server and a block in {file}",
        "钩子、MCP 服务器，以及 {file} 中的一个区块",
    ),
    (
        "Found {found} of {expected} hooks, {mcp}, {block}",
        "找到 {found} / {expected} 个钩子，{mcp}，{block}",
    ),
    ("the MCP server entry", "有 MCP 服务器条目"),
    ("no MCP server entry", "没有 MCP 服务器条目"),
    ("the block in {file}", "有 {file} 中的区块"),
    ("no block in {file}", "没有 {file} 中的区块"),
    (
        "Install adds hooks, the MCP server and a block in {file}",
        "安装会添加钩子、MCP 服务器，以及 {file} 中的一个区块",
    ),
    ("Removing…", "正在卸载…"),
    ("Installing…", "正在安装…"),
    (
        "Installed for this space",
        "已为此空间安装",
    ),
    ("Partly installed", "部分已安装"),
    (
        "Installed for space {space}",
        "已为 {space} 空间安装",
    ),
    (
        "Monocode keeps a Claude config for each signed-in account. Each is installed on its own",
        "Monocode 为每个已登录的账号各保存一份 Claude 配置，需要分别安装",
    ),
    ("{here} of {total} accounts here", "{total} 个账号中有 {here} 个在此安装"),
    ("Default account", "默认账号"),
    ("Same as Claude Code above", "与上方的 Claude Code 相同"),
    ("Last used {when}", "最近使用：{when}"),
    (
        "Monocode picks the hooks up on the next turn of a session. Accounts nobody is signed in to are not listed",
        "Monocode 会在会话的下一轮开始时加载钩子。没有人登录的账号不会列出",
    ),
    ("Not installed", "未安装"),
    ("Install", "安装"),
    ("Cancel", "取消"),
    ("Uninstall", "卸载"),
    ("the hooks", "钩子"),
    ("{n} hook|{n} hooks", "{n} 个钩子"),
    (
        "the quipu entry in the list of MCP servers",
        "MCP 服务器列表中的 quipu 条目",
    ),
    ("the marked block in {file}", "{file} 中带标记的区块"),
    ("Uninstall from {agent}", "从 {agent} 卸载"),
    (
        "This removes exactly three things, and nothing else",
        "只会移除这三项，不会动其他任何内容",
    ),
    (
        "Records, the queue and the settings stay on disk. Installing again brings capture back",
        "记录、队列和设置仍保留在磁盘上。重新安装即可恢复捕获",
    ),
    // Memory
    ("Language of the records", "记录语言"),
    (
        "One language per space. Records already written stay as they are",
        "每个空间使用一种语言。已写入的记录保持不变",
    ),
    ("Second opinion", "复核"),
    (
        "Another model reads each new record and doubts the weak ones. A doubted record is kept, ranked lower, and left out of session start",
        "由另一个模型阅读每条新记录，并对质量较弱的记录提出质疑。存疑的记录会被保留，但排名靠后，也不会进入会话开头",
    ),
    (
        "A work space never sends a record's text to a service: no second opinion here",
        "工作空间不会把记录文本发送给任何服务，因此这里没有复核",
    ),
    ("Kind", "类型"),
    ("Model", "模型"),
    ("Threshold", "阈值"),
    (
        "From 0 to 1. A record whose score is under it is doubted",
        "范围 0 到 1。评分低于该值的记录会被视为存疑",
    ),
    (
        "Read {judged} records in the last day and doubted {doubted}",
        "最近一天阅读了 {judged} 条记录，其中 {doubted} 条存疑",
    ),
    (
        "No record read in the last day",
        "最近一天没有读取任何记录",
    ),
    ("not built yet", "尚未实现"),
    ("Probe", "测试"),
    (
        "Type a model, then switch it on",
        "先输入模型，再开启",
    ),
    (
        "The key for {service} is missing. Add it on Models and cost",
        "缺少 {service} 的密钥。请在“模型与费用”中添加",
    ),
    ("Models and cost →", "模型与费用 →"),
    // Kept out
    ("Type a pattern first", "请先输入匹配规则"),
    (
        "Not added. A pattern is a host and a path, like github.com/acme/*. No https://, no user name, no spaces",
        "未添加。匹配规则由主机和路径组成，例如 github.com/acme/*。不要带 https://、用户名或空格",
    ),
    (
        "Not added. After the host comes a path, like github.com/acme/* for everything of one owner",
        "未添加。主机之后需要有路径，例如 github.com/acme/* 表示同一所有者的全部仓库",
    ),
    (
        "Not added. This pattern is already in the list",
        "未添加。该匹配规则已在列表中",
    ),
    (
        "Added. Sessions in {pattern} are no longer captured",
        "已添加。{pattern} 中的会话将不再被捕获",
    ),
    ("Type an address", "请输入地址"),
    ("Not a repository address", "不是仓库地址"),
    (
        "{key} is refused, it matches {pattern}. Nothing from it is captured",
        "{key} 被排除，它匹配 {pattern}。不会捕获其中任何内容",
    ),
    (
        "{key} is allowed in this space",
        "{key} 在此空间中允许捕获",
    ),
    ("Press Enter to add", "按 Enter 添加"),
    (
        "{n} pattern. Press Enter to add|{n} patterns. Press Enter to add",
        "{n} 条匹配规则。按 Enter 添加",
    ),
    (
        "[ KEPT OUT OF THIS MEMORY ]",
        "[ 已排除在此记忆之外 ]",
    ),
    (
        "A session in one of these repositories is not captured at all. A star stands for anything",
        "这些仓库中的会话完全不会被捕获。星号代表任意内容",
    ),
    ("Test an address →", "测试地址 →"),
    ("Nothing is kept out", "没有排除任何内容"),
    (
        "Every repository you open with an agent is remembered here. Add the ones that belong to another space, such as your employer’s",
        "你用智能体打开过的每个仓库都会记在这里。请把属于其他空间的仓库（例如公司的）添加进来",
    ),
    ("Remove {pattern}", "移除 {pattern}"),
    (
        "Removed. Sessions in {pattern} are captured again from now on",
        "已移除。从现在起，{pattern} 中的会话会重新被捕获",
    ),
    ("Remove", "移除"),
    (
        "Add a pattern, like github.com/acme/*",
        "添加匹配规则，例如 github.com/acme/*",
    ),
    (
        "A repository pattern to keep out",
        "要排除的仓库匹配规则",
    ),
    ("Keep out", "排除"),
    (
        "An address to test, like github.com/acme/api",
        "要测试的地址，例如 github.com/acme/api",
    ),
    (
        "A repository address to test",
        "要测试的仓库地址",
    ),
    // This page
    ("Interface language", "界面语言"),
    (
        "Records keep the language they were written in",
        "记录保持其写入时的语言",
    ),
    ("Theme", "主题"),
    (
        "System follows your computer",
        "“跟随系统”会与你的电脑保持一致",
    ),
    ("System", "跟随系统"),
    ("Dark", "深色"),
    ("Light", "浅色"),
    // Quality
    ("Hook, ms", "钩子，毫秒"),
    (
        "Recall, {n} question|Recall, {n} questions",
        "检索，{n} 个问题",
    ),
    ("Correct", "正确"),
    ("Partial", "部分正确"),
    ("Wrong", "错误"),
    ("Not found", "未找到"),
    (
        "Record audit, {n} record|Record audit, {n} records",
        "记录审查，{n} 条记录",
    ),
    ("Useful", "有用"),
    ("Noise", "噪声"),
    ("Duplicate", "重复"),
    ("Taken {taken}. {source}", "测量于 {taken}。{source}"),
    // About
    ("[ ABOUT ]", "[ 关于 ]"),
    ("Version ", "版本 "),
    ("Data ", "数据 "),
    ("This machine ", "本设备 "),
    (
        "This window closes itself after {n} minute unused|This window closes itself after {n} minutes unused",
        "此窗口闲置 {n} 分钟后会自动关闭",
    ),
    // The failure sentences (api.rs)
    ("Quipu is not answering", "Quipu 没有响应"),
    (
        "This window has no key. Open the address that quipu ui printed",
        "此窗口没有密钥。请打开 quipu ui 打印出的地址",
    ),
];
