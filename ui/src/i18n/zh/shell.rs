//! Simplified Chinese. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    // app.rs: the frame
    (
        "A secret was removed here before anything was stored",
        "此处的敏感信息在存储前已被移除",
    ),
    ("secret removed: ", "已移除敏感信息："),
    (
        "The window closes itself after 30 minutes without use. Capture and search keep working without it. Start it again with ",
        "窗口闲置 30 分钟后会自动关闭。没有它，捕获和搜索照常工作。重新启动请运行：",
    ),
    ("Memory", "记忆"),
    ("About you", "关于你"),
    ("Connections", "连接"),
    ("Machines", "设备"),
    ("Storage & sync", "存储与同步"),
    ("Models & cost", "模型与费用"),
    ("Sharing", "共享"),
    ("This space", "此空间"),
    ("Privacy", "隐私"),
    ("Settings", "设置"),
    ("Connecting", "连接中"),
    ("Not connected", "未连接"),
    (
        "{n} problem|{n} problems",
        "{n} 个问题",
    ),
    ("Capturing, not compressing", "正在捕获，未在压缩"),
    ("Nothing captured yet", "尚未捕获任何内容"),
    ("Memory is being written", "正在写入记忆"),
    ("Search memory", "搜索记忆"),
    ("Sections", "栏目"),
    // fmt.rs: times, dates, names
    ("just now", "刚刚"),
    ("{n} min ago", "{n} 分钟前"),
    ("{n} h ago", "{n} 小时前"),
    ("yesterday", "昨天"),
    (
        "{n} day ago|{n} days ago",
        "{n} 天前",
    ),
    (
        "{n} week ago|{n} weeks ago",
        "{n} 周前",
    ),
    ("Jan", "1月"),
    ("Feb", "2月"),
    ("Mar", "3月"),
    ("Apr", "4月"),
    ("May", "5月"),
    ("Jun", "6月"),
    ("Jul", "7月"),
    ("Aug", "8月"),
    ("Sep", "9月"),
    ("Oct", "10月"),
    ("Nov", "11月"),
    ("Dec", "12月"),
    ("under a minute", "不到 1 分钟"),
    ("{n} min", "{n} 分钟"),
    ("{h} h {m} min", "{h} 小时 {m} 分钟"),
    ("no project", "无项目"),
    ("about you", "关于你"),
    ("this machine", "本设备"),
    ("machine {id}", "设备 {id}"),
    ("rule", "规则"),
    ("fact about you", "关于你的事实"),
    ("decision", "决策"),
    ("architecture", "架构"),
    ("bugfix", "缺陷修复"),
    ("feature", "功能"),
    ("refactor", "重构"),
    ("config", "配置"),
    ("pattern", "模式"),
    ("discovery", "发现"),
    ("learning", "经验"),
    ("Session of {when}", "{when} 的会话"),
    ("live", "进行中"),
    ("waiting", "等待中"),
    ("set aside", "已搁置"),
    ("done", "已完成"),
    // overview.rs
    (
        "Install the hooks into an agent",
        "在智能体中安装钩子",
    ),
    (
        "Claude Code or Codex. This is what captures a session",
        "支持 Claude Code 或 Codex。会话正是靠钩子捕获的",
    ),
    ("Not available yet", "暂不可用"),
    ("Install hooks", "安装钩子"),
    ("Choose a model", "选择模型"),
    (
        "It turns captured sessions into records. You can do this later, capture works without it",
        "它会把捕获的会话整理成记录。可以稍后再做，没有它捕获也能正常工作",
    ),
    ("Connect a store", "连接存储"),
    (
        "Only needed for a second machine. Local only is a complete setup",
        "只有使用第二台设备时才需要。仅限本地同样是完整的配置",
    ),
    ("Needs attention", "需要处理"),
    ("[ NEEDS ATTENTION ]", "[ 需要处理 ]"),
    ("Retry", "重试"),
    ("Rebuild index", "重建索引"),
    ("[ CAPTURE ]", "[ 捕获 ]"),
    ("Nothing waiting", "没有待处理的内容"),
    (
        "{n} event waiting|{n} events waiting",
        "{n} 个事件待处理",
    ),
    ("oldest {when}", "最早的：{when}"),
    (
        "{n} session set aside|{n} sessions set aside",
        "{n} 个会话已搁置",
    ),
    ("[ MODELS ]", "[ 模型 ]"),
    ("None connected", "未连接任何模型"),
    (
        "Sessions are captured but not turned into records",
        "会话已被捕获，但尚未整理成记录",
    ),
    (" · tried again at {time}", " · 将于 {time} 重试"),
    ("[ LAST 24 HOURS ]", "[ 最近 24 小时 ]"),
    (
        "{n} record|{n} records",
        "{n} 条记录",
    ),
    (
        "from {calls} calls, {input} tokens in, {output} out",
        "来自 {calls} 次调用，输入 {input} token，输出 {output} token",
    ),
    (
        "{n} failed round|{n} failed rounds",
        "{n} 轮失败",
    ),
    (
        "second opinion: {judged} judged, {doubted} doubted",
        "复核：已评判 {judged} 条，存疑 {doubted} 条",
    ),
    ("[ SYNC ]", "[ 同步 ]"),
    ("Local only", "仅限本地"),
    (
        "No store connected, which is a complete setup",
        "未连接存储，这同样是完整的配置",
    ),
    ("A shared folder", "共享文件夹"),
    (
        "Not paired yet. Run quipu pair show, or quipu pair join",
        "尚未配对。请运行 quipu pair show 或 quipu pair join",
    ),
    (
        "Paired. Nothing taken from another machine yet",
        "已配对。尚未从其他设备获取任何内容",
    ),
    (
        "Paired with {n} other machine|Paired with {n} other machines",
        "已与另外 {n} 台设备配对",
    ),
    ("Last synced {when}", "最近同步：{when}"),
    ("Not synced yet", "尚未同步"),
    ("[ RECENT SESSIONS ]", "[ 最近的会话 ]"),
    ("All sessions →", "所有会话 →"),
    ("No sessions yet", "暂无会话"),
    // map.rs
    (
        "Each record will show here as a dot once the first session is captured",
        "第一个会话被捕获后，每条记录都会在这里显示为一个圆点",
    ),
    ("Reading", "读取中"),
    (" · out of date", " · 已过时"),
    (
        " · {week} this week · last written {when}",
        " · 本周 {week} 条 · 最近写入：{when}",
    ),
    (" in every project", "，涵盖所有项目"),
    ("As of {date}", "截至 {date}"),
    (
        "{n} record was written since then|{n} records were written since then",
        "此后新写入了 {n} 条记录",
    ),
    ("nothing waiting", "没有待处理的内容"),
    (
        "Capturing, not compressing · {waiting}",
        "正在捕获，未在压缩 · {waiting}",
    ),
    (
        "Nothing written in the last day",
        "最近一天没有写入任何内容",
    ),
    (
        "{n} written in the last day",
        "最近一天写入了 {n} 条",
    ),
    (
        "the {n} oldest record has no room here|the {n} oldest records have no room here",
        "最早的 {n} 条记录在这里放不下",
    ),
    ("records so far", "条记录"),
    (
        "records in {n} project|records in {n} projects",
        "条记录，分布在 {n} 个项目中",
    ),
    ("Open records →", "查看记录 →"),
    ("Rescan", "重新扫描"),
    ("Memory map", "记忆地图"),
    (
        "Every record drawn as a dot, grouped by project",
        "每条记录显示为一个圆点，按项目分组",
    ),
    ("Color the dots by", "圆点颜色按"),
    ("Project", "项目"),
    ("Kind", "类型"),
    ("Machine", "设备"),
    ("Rewind", "回溯"),
    (
        "Show memory as it was up to 30 days ago",
        "查看最多 30 天前的记忆",
    ),
    ("Today", "今天"),
    (
        "{n} out-of-date record is hidden from this view. Nothing was deleted|{n} out-of-date records are hidden from this view. Nothing was deleted",
        "此视图隐藏了 {n} 条已过时的记录，没有删除任何内容",
    ),
    (
        "{n} record is out of date. It shows as a hollow dot and is kept for history|{n} records are out of date. They show as hollow dots and are kept for history",
        "{n} 条记录已过时。它们显示为空心圆点，并作为历史保留",
    ),
    ("Show them", "显示"),
    ("Hide from view", "隐藏"),
    // privacy.rs
    (
        "Secrets are removed before anything touches the disk",
        "敏感信息在写入磁盘之前就已移除",
    ),
    (
        "[ TRY IT. RUNS ON THIS MACHINE ]",
        "[ 试一试，在本设备上运行 ]",
    ),
    ("Paste any text", "粘贴任意文本"),
    ("What would be stored", "实际会存储的内容"),
    (
        "Nothing here looks like a secret. ",
        "这里没有看起来像敏感信息的内容。",
    ),
    (
        "{n} secret would be removed. |{n} secrets would be removed. ",
        "将移除 {n} 处敏感信息。",
    ),
    (
        "This is the same scanner that reads every captured event",
        "这与读取每个已捕获事件的是同一个扫描器",
    ),
    (
        "[ REPOSITORIES THIS SPACE REFUSES ]",
        "[ 此空间拒绝的仓库 ]",
    ),
    (
        "None. This space records every repository",
        "无。此空间会记录所有仓库",
    ),
    ("Test a repository address", "测试仓库地址"),
    ("Not a repository address", "不是仓库地址"),
    (
        "{key} is refused, it matches {pattern}. Nothing from it is captured",
        "{key} 被拒绝，它匹配 {pattern}。不会捕获其中任何内容",
    ),
    (
        "{key} is allowed in this space",
        "{key} 在此空间中允许捕获",
    ),
    (
        "Raw events are kept for {n} day on this machine and are never synced|Raw events are kept for {n} days on this machine and are never synced",
        "原始事件在本设备上保留 {n} 天，且不会同步",
    ),
    (
        "Records and summaries stay. Session timelines for the last {n} day are lost|Records and summaries stay. Session timelines for the last {n} days are lost",
        "记录和摘要会保留，但最近 {n} 天的会话时间线将丢失",
    ),
    ("Delete all raw events", "删除所有原始事件"),
    // sharing.rs
    (
        "Sharing is off for this space. Nothing from a work space is ever shared",
        "此空间已关闭共享。工作空间中的任何内容都不会被共享",
    ),
    (
        "Sharing uses the connected store. Each friend gets a token of their own",
        "共享使用已连接的存储。每位朋友都有各自的令牌",
    ),
    (
        "Both need a store every member can reach. This space is local only",
        "两者都需要所有成员都能访问的存储。此空间仅限本地",
    ),
    (
        "Your memory stays yours. A share is a separate box with its own key that you and the people you invite both put chosen projects into",
        "你的记忆始终属于你。共享是一个独立的空间，有自己的密钥，你和受邀的人都可以把选定的项目放进去",
    ),
    (
        "A share shows the other person records and session summaries, so they see what you worked on and when. What they already received cannot be taken back. Your rules, prompts and raw events are never shared",
        "共享会向对方展示记录和会话摘要，让对方看到你做了什么、什么时候做的。对方已收到的内容无法收回。你的规则、提示词和原始事件永远不会被共享",
    ),
    ("not built yet", "尚未实现"),
    ("Share a project", "共享项目"),
    ("Join a share", "加入共享"),
    ("No model can answer", "没有能回答的模型"),
    // The memory map: groups, archive, pins and order
    (
        "{n} more project|{n} more projects",
        "另外 {n} 个项目",
    ),
    (
        "Archive, {n}",
        "归档，{n}",
    ),
    (
        "One dot is one record",
        "一个点代表一条记录",
    ),
    (
        "One dot is {n} records",
        "一个点代表 {n} 条记录",
    ),
    (
        "Colour goes to the largest projects. Pin one to keep its colour",
        "颜色给最大的项目。固定一个项目以保留它的颜色",
    ),
    (
        "Colour goes to the most recently written projects. Pin one to keep its colour",
        "颜色给最近写入的项目。固定一个项目以保留它的颜色",
    ),
    (
        "{n} pinned, then the largest projects",
        "已固定 {n} 个，其余按大小",
    ),
    (
        "{n} pinned, then the most recently written projects",
        "已固定 {n} 个，其余按最近写入",
    ),
    (
        "Order by",
        "排序",
    ),
    (
        "Order projects by",
        "项目排序",
    ),
    (
        "Size",
        "大小",
    ),
    (
        "Last record",
        "最后一条记录",
    ),
    (
        "Unpin {name}",
        "取消固定 {name}",
    ),
    (
        "Pin {name}",
        "固定 {name}",
    ),
    (
        "Written to in the last 30 days",
        "最近 30 天有写入",
    ),
    (
        "Archive",
        "归档",
    ),
    (
        "{n} project with nothing new for over 30 days|{n} projects with nothing new for over 30 days",
        "{n} 个项目超过 30 天没有新内容",
    ),
    (
        "Find a project",
        "查找项目",
    ),
    (
        "Pinning one brings it back into colour",
        "固定后会重新有颜色",
    ),
    (
        "Pin one to give it a colour on the map",
        "固定一个项目，让它在地图上有颜色",
    ),
    (
        "No project matches",
        "没有匹配的项目",
    ),
    (
        "Pin {name} to give it a colour",
        "固定 {name} 以给它颜色",
    ),
    (
        "Open {name}",
        "打开 {name}",
    ),
    ("[ CLOSED SESSIONS ]", "[ 已关闭的会话 ]"),
    ("A closed session gets nothing from this memory and is not recorded. A new session does", "已关闭的会话无法读取此记忆，也不会被记录。新会话可以"),
    ("None. Every session has the memory", "没有。所有会话都可以使用记忆"),
    ("Touched what this space refuses", "触及了此空间拒绝的内容"),
    ("Closed by an older version, which did not keep the reason", "由旧版本关闭，旧版本没有保存原因"),
    ("A call is still being checked. It opens by itself if the call is clean", "有一次调用仍在检查中。如果没有问题，会话会自动打开"),
    ("A call could not be checked", "有一次调用无法检查"),
    ("Open session", "打开会话"),
    ("Open this session? It will read the memory again, and what it does from now on is recorded", "要打开此会话吗？它将重新读取记忆，之后的操作会被记录"),
    ("Opened. What it did while closed is not taken in", "已打开。关闭期间的操作不会被记录"),
    ("Older, not shown: {n}", "更早的，未显示：{n}"),
];
