//! Simplified Chinese. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    // Shared by several of these screens.
    ("All", "全部"),
    ("Close", "关闭"),
    ("Project", "项目"),
    ("Show more", "显示更多"),
    ("Not available yet", "暂不可用"),
    (
        "A second opinion doubted this is worth keeping. It is still found, but ranked lower",
        "复核认为这条记录未必值得保留。它仍可被搜到，但排名靠后",
    ),
    ("About you", "关于你"),
    // Records
    ("{shown} shown of {total}", "显示 {shown} / {total}"),
    ("{n} found", "找到 {n} 条"),
    ("Filter by kind", "按类型筛选"),
    ("Every project", "所有项目"),
    ("Show out of date", "显示已过时的"),
    (
        "0 match every word. {n} match only some and rank lower",
        "没有记录包含全部关键词。{n} 条只匹配部分关键词，排名靠后",
    ),
    ("doubted", "存疑"),
    ("by hand", "手动"),
    (
        "Nothing matches. Try fewer words",
        "没有匹配项。试试减少关键词",
    ),
    (
        "No records yet. They appear after the first session is captured and compressed",
        "暂无记录。第一个会话被捕获并压缩后就会出现",
    ),
    (
        "No records match these filters",
        "没有符合这些筛选条件的记录",
    ),
    ("Search every project", "搜索所有项目"),
    ("Clear the search", "清除搜索"),
    // Record
    ("Goal", "目标"),
    ("Discoveries", "发现"),
    ("Accomplished", "已完成"),
    ("Next steps", "后续步骤"),
    ("Files", "文件"),
    ("Why", "原因"),
    ("Where", "位置"),
    ("Learned", "结论"),
    ("Replaced by #{id}", "已被 #{id} 取代"),
    (
        "Same fact recorded again, {n} time|Same fact recorded again, {n} times",
        "同一事实再次被记录，共 {n} 次",
    ),
    (
        "Written by hand with quipu add",
        "通过 quipu add 手动写入",
    ),
    ("Captured from session {id}", "捕获自会话 {id}"),
    ("Replaced #{id}", "取代了 #{id}"),
    ("[ HISTORY ]", "[ 历史 ]"),
    ("[ IN MEMORY ]", "[ 记忆中 ]"),
    ("One of {n} in {project}", "{project} 中 {n} 条之一"),
    ("See on the map →", "在地图上查看 →"),
    (
        "Left out of the session-start block because it was replaced",
        "未列入会话启动块：已被取代",
    ),
    (
        "Left out of the session-start block because it is doubted",
        "未列入会话启动块：存疑",
    ),
    (
        "Listed first in the session-start block of every project, as a title",
        "以标题形式排在每个项目会话启动块的最前面",
    ),
    (
        "No session-start block lists it: it belongs to no repository",
        "没有任何会话启动块会列出它：它不属于任何仓库",
    ),
    (
        "Can be listed in the session-start block of {project}, as a title, while it is among the newest",
        "只要仍属于最新的几条，就可能以标题形式列入 {project} 的会话启动块",
    ),
    ("Record", "记录"),
    ("Previous record", "上一条记录"),
    ("Next record", "下一条记录"),
    ("{at} of {of}", "{at} / {of}"),
    ("Out of date. Replaced by", "已过时。取代它的是"),
    (
        "[ MEMORY TEXT, SHOWN AS WRITTEN ]",
        "[ 记忆原文 ]",
    ),
    ("words", "词数"),
    ("seen ×{n}", "出现 ×{n}"),
    (
        "rests on {n} event|rests on {n} events",
        "基于 {n} 个事件",
    ),
    ("replaces #{id}", "取代 #{id}"),
    ("Edit", "编辑"),
    ("Mark replaced", "标记为已取代"),
    ("Copy id", "复制 ID"),
    ("Delete", "删除"),
    ("Deleted: gone from search and, after the next sync, from your other machines", "已删除：已从搜索中移除，下次同步后也会从你的其他设备上移除"),
    ("Undo", "撤销"),
    // Sessions
    ("Today", "今天"),
    ("Sun", "周日"),
    ("Mon", "周一"),
    ("Tue", "周二"),
    ("Wed", "周三"),
    ("Thu", "周四"),
    ("Fri", "周五"),
    ("Sat", "周六"),
    ("running", "进行中"),
    ("waiting", "等待中"),
    ("turn not ended", "回合未结束"),
    (
        "The last turn has not ended. What still waits is recorded as it is, a day after its last event.",
        "最后一个回合尚未结束。仍在等待的内容会在最后一个事件一天后按原样记录。",
    ),
    ("done", "已完成"),
    ("parked", "已搁置"),
    (
        "Last 7 days. One square is one hour",
        "最近 7 天，每个方块代表 1 小时",
    ),
    ("this machine", "本设备"),
    ("another machine", "其他设备"),
    ("{n} h", "{n} 小时"),
    (
        "{name}, {count} hours of sessions",
        "{name}，有会话的小时数：{count}",
    ),
    ("night", "夜间"),
    ("morning", "上午"),
    ("day", "下午"),
    ("evening", "晚上"),
    ("[ NEWEST FIRST ]", "[ 最新在前 ]"),
    ("Machine", "设备"),
    ("State", "状态"),
    (
        "No sessions yet. Install the hooks into an agent and start one",
        "暂无会话。请先在智能体中安装钩子，再开始一个会话",
    ),
    (
        "No sessions match these filters",
        "没有符合这些筛选条件的会话",
    ),
    ("Show all days", "显示所有日期"),
    ("{n} rec", "{n} 条"),
    // Session
    ("Session", "会话"),
    (
        "Still running. It is summarised after the turn ends and the batch is compressed.",
        "仍在进行中。本轮结束、这批内容被压缩后才会生成摘要。",
    ),
    (
        "Captured. It is waiting for a model to turn it into records.",
        "已捕获，等待模型将其整理成记录。",
    ),
    (
        "Failed three times and was set aside.",
        "连续失败三次，已搁置。",
    ),
    (
        "The event timeline stays on this machine for 14 days. Viewing it is not built yet.",
        "事件时间线在本设备上保留 14 天。查看功能尚未实现。",
    ),
    ("[ RECORDS FROM THIS SESSION ]", "[ 本会话的记录 ]"),
    // About you
    (
        "Agents get these in every project. Rules come first",
        "智能体在每个项目中都会收到这些内容，规则排在最前",
    ),
    (
        "Nothing yet. Rules and facts about you are collected from what you tell agents",
        "暂无内容。关于你的规则和事实，会从你对智能体说的话中收集",
    ),
    ("[ RULES ]", "[ 规则 ]"),
    ("[ FACTS ]", "[ 事实 ]"),
    // Projects
    (
        "{n} with records. They sync to this space's other machines",
        "{n} 个项目有记录，它们会同步到此空间的其他设备",
    ),
    (
        "{n} with records. None leave this machine, because no store is connected",
        "{n} 个项目有记录，但都不会离开本设备，因为尚未连接存储",
    ),
    ("Last written", "最近写入"),
    ("Machines", "设备"),
    ("Sharing", "共享"),
    ("No projects yet", "暂无项目"),
    // Project card
    ("sessions outside any repository", "不属于任何仓库的会话"),
    ("[ CARD ]", "[ 卡片 ]"),
    (
        "The card is built from the events of the last 14 days. It is not built yet",
        "卡片由最近 14 天的事件生成，目前尚未生成",
    ),
    ("{n} of {max} characters", "{n} / {max} 个字符"),
    (
        "Nothing: this project has no records and nothing is known about you yet",
        "无：此项目没有记录，也还不了解你的任何信息",
    ),
    (
        "[ WHAT AN AGENT GETS AT SESSION START ]",
        "[ 智能体在会话开始时收到的内容 ]",
    ),
    ("Open records", "查看记录"),
    ("Keep on this machine only", "仅保存在本设备"),
    ("Merge with another key", "与另一个密钥合并"),
    // Projects: search, order, pins and the archive
    (
        "{n} with records · {active} active, {archived} in the archive. They sync to this space's other machines",
        "有记录的 {n} 个 · 活跃 {active} 个，归档 {archived} 个。它们会同步到此空间的其他机器",
    ),
    (
        "{n} with records · {active} active, {archived} in the archive. None leave this machine, because no store is connected",
        "有记录的 {n} 个 · 活跃 {active} 个，归档 {archived} 个。没有连接存储，所以都不会离开这台机器",
    ),
    (
        "Clear",
        "清除",
    ),
    (
        "Name",
        "名称",
    ),
    (
        "pinned",
        "已固定",
    ),
    (
        "Unpin",
        "取消固定",
    ),
    (
        "Pin to the map",
        "固定到地图",
    ),
    (
        "Archive · {n} · nothing new for over 30 days",
        "归档 · {n} · 超过 30 天没有新内容",
    ),
    (
        "Archive · {n} found · nothing new for over 30 days",
        "归档 · 找到 {n} 个 · 超过 30 天没有新内容",
    ),
    (
        "No project has that in its name",
        "没有名称包含它的项目",
    ),
    (
        "Nothing new since {date}. On the map it sits in the archive block",
        "自 {date} 起没有新内容。在地图上位于归档区",
    ),
    (
        ", but it is pinned, so it keeps its colour",
        "，但它已固定，所以保留颜色",
    ),
    (
        "Pinned. It keeps its colour on the map whatever the order",
        "已固定。无论顺序如何，它在地图上都保留颜色",
    ),
    // A record: temporary
    ("Temporary, until: {event}", "临时，直到：{event}"),
    ("temporary", "临时"),
    (
        "A temporary stand-in. Agents are given it with a note to check first whether this has happened. Last confirmed {day}",
        "临时替代。提供给智能体时会附上说明，请其先核实此事是否已发生。最近确认于 {day}",
    ),
    (
        "It was a temporary stand-in. Kept for history. Last confirmed {day}",
        "曾是临时替代。保留作为历史。最近确认于 {day}",
    ),
    ("Left out of the session-start block because it was deleted", "未列入会话启动块：已被删除"),
    (
        "Can be listed in the session-start block of {project}, as a title with its event, while it is among the newest. If long unconfirmed, it goes after the others",
        "只要仍属于最新的几条，就可能以标题加事件的形式列入 {project} 的会话启动块。长时间未确认时，会排在其他记录之后",
    ),
    // Overview: agents using the memory, a column of bricks for each day
    (
        "Agents used the memory",
        "智能体使用了记忆",
    ),
    (
        "[ USED BY AGENTS · LAST 7 DAYS ]",
        "[ 智能体使用情况 · 最近 7 天 ]",
    ),
    (
        "search that found something led to the agent opening a record|searches that found something led to the agent opening a record",
        "次有结果的搜索后，智能体打开了记录",
    ),
    (
        "search today led to the agent opening a record|searches today led to the agent opening a record",
        "次今天的搜索后，智能体打开了记录",
    ),
    (
        "search on {day} led to the agent opening a record|searches on {day} led to the agent opening a record",
        "次{day}的搜索后，智能体打开了记录",
    ),
    (
        "{day} · {found} found, {opened} opened",
        "{day} · 找到 {found}，打开 {opened}",
    ),
    (
        "opened by the agent",
        "智能体已打开",
    ),
    (
        "found, not opened",
        "找到但未打开",
    ),
    (
        "One brick is {n} searches",
        "一块代表 {n} 次搜索",
    ),
    (
        "Agents were reminded to search {n} time|Agents were reminded to search {n} times",
        "已提醒智能体搜索 {n} 次",
    ),
    (
        "No agent has searched the memory this week",
        "本周没有智能体搜索过记忆",
    ),
    (
        "Agents were reminded {n} time. A search shows here once it finds something|Agents were reminded {n} times. A search shows here once it finds something",
        "已提醒智能体 {n} 次。搜索找到内容后会显示在这里",
    ),
    (
        "Searches are counted once agents start asking the memory",
        "智能体开始查询记忆后，才会统计搜索次数",
    ),
];
