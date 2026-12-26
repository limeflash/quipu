//! Simplified Chinese. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    // Models: the note above the chain
    (
        "No model can be reached. {n} captured events are waiting, and nothing is lost",
        "所有模型都无法连通。有 {n} 个已捕获的事件在等待处理，没有任何丢失",
    ),
    (
        "There is no backup. If this model stops answering, sessions wait until it is back",
        "没有备用模型。如果该模型不再响应，会话将等待它恢复",
    ),
    // Models: a row
    ("off", "关"),
    ("main", "主用"),
    ("backup {n}", "备用 {n}"),
    ("Writing the records now", "正在写入记录"),
    ("Ready", "就绪"),
    (
        "Not answering, next try {time}",
        "未响应，下次尝试：{time}",
    ),
    ("Not answering", "未响应"),
    (
        "Switched off, next try {time}",
        "已关闭，下次尝试：{time}",
    ),
    ("Switched off", "已关闭"),
    ("Use {model}", "使用 {model}"),
    (
        "{used} of {limit} calls this hour",
        "本小时已调用 {used} / {limit} 次",
    ),
    (
        "{n} call this hour, no limit|{n} calls this hour, no limit",
        "本小时已调用 {n} 次，无上限",
    ),
    ("Trying…", "测试中…"),
    (
        "Has options set by hand, kept as they are",
        "含手动设置的选项，保持原样",
    ),
    ("Make main", "设为主用"),
    ("Probe", "测试"),
    ("Move up", "上移"),
    ("Move down", "下移"),
    ("Remove", "移除"),
    // Models: the screen
    ("Models and cost", "模型与费用"),
    ("Probing", "测试中"),
    ("Probe all", "全部测试"),
    ("No model yet", "暂无模型"),
    (
        "Sessions are captured but not turned into records. Add the first model below",
        "会话已被捕获，但尚未整理成记录。请在下方添加第一个模型",
    ),
    ("if it does not answer", "若无响应"),
    ("second opinion", "复核"),
    ("[ SECOND OPINION ]", "[ 复核 ]"),
    ("This hour", "本小时"),
    ("of {limit}", "/ {limit}"),
    (
        "Not part of the chain. It reads each record after it is written",
        "不在模型链中。它会在每条记录写好后再读一遍",
    ),
    ("No second opinion", "未启用复核"),
    (
        "Every record is kept as the chain wrote it. A second model can doubt the weak ones and keep them out of session start",
        "每条记录都保持模型链写入时的样子。第二个模型可以对质量较弱的记录提出质疑，使其不进入会话开头",
    ),
    ("Add one", "添加"),
    ("Change", "更改"),
    ("Ready · {service}", "就绪 · {service}"),
    (
        "Switched off by hand. Records are kept without a second look",
        "已手动关闭。记录将不经复核直接保留",
    ),
    ("Doubted, 24 h", "存疑，24 小时"),
    ("{doubted} of {judged}", "{doubted} / {judged}"),
    (
        "Nothing judged while off",
        "关闭期间不做任何评判",
    ),
    (
        "{judged} judged, {doubted} doubted in the last 24 hours",
        "最近 24 小时：已评判 {judged} 条，存疑 {doubted} 条",
    ),
    ("[ CALLS PER DAY, 30 DAYS ]", "[ 每日调用次数，30 天 ]"),
    ("backups", "备用"),
    ("one square is {n} calls", "每个方块代表 {n} 次调用"),
    ("today", "今天"),
    ("Provider", "服务商"),
    ("Calls", "调用次数"),
    ("Tokens in", "输入 token"),
    ("From cache", "来自缓存"),
    ("Tokens out", "输出 token"),
    ("Share", "占比"),
    ("not reported", "无数据"),
    // Model operations and the add form
    (
        "Answered in {ms} ms ({input} tokens in, {output} out)",
        "{ms} 毫秒内响应（输入 {input} token，输出 {output} token）",
    ),
    ("did not answer", "未响应"),
    ("Switched on", "已开启"),
    (
        "Switched off. It stays off until you switch it on",
        "已关闭，在你重新开启之前会一直保持关闭",
    ),
    (
        "Order changed. {model} is the main model now",
        "顺序已更改。现在 {model} 是主用模型",
    ),
    ("Order changed", "顺序已更改"),
    ("Removed", "已移除"),
    (
        "Added at the end of the chain. Try it with Probe",
        "已添加到模型链末尾。可以点击“测试”试一下",
    ),
    ("Type a model name first", "请先输入模型名称"),
    (
        "Not added. A model name is letters, digits and . _ - : /",
        "未添加。模型名称只能包含字母、数字和 . _ - : /",
    ),
    (
        "Not added. Effort is one short word, like think or high",
        "未添加。推理强度是一个简短的词，例如 think 或 high",
    ),
    (
        "Not added. Calls per hour is a number, or empty for no limit",
        "未添加。每小时调用次数应为数字，留空表示不限",
    ),
    (
        "Not added. This model is already in the chain",
        "未添加。该模型已在模型链中",
    ),
    ("Writing", "写入"),
    (
        "The first model you add becomes the main one",
        "添加的第一个模型会成为主用模型",
    ),
    (
        "A new model goes to the end of the chain",
        "新模型会排在模型链末尾",
    ),
    ("Kind", "类型"),
    ("Model", "模型"),
    ("Effort", "推理强度"),
    ("Calls per hour", "每小时调用次数"),
    ("no limit", "不限"),
    ("Add a model", "添加模型"),
    // Changing a model where it stands
    ("Change the model", "更改模型"),
    ("Its options were set by hand in the config file. Change it there", "它的选项是在配置文件中手动设置的，请在那里修改"),
    ("Save", "保存"),
    ("Not saved. A model name is letters, digits and . _ - : /", "未保存。模型名称由字母、数字和 . _ - : / 组成"),
    ("Not saved. Effort is one short word, like think or high", "未保存。强度是一个简短的词，例如 think 或 high"),
    ("Not saved. Calls per hour is a number, or empty for no limit", "未保存。每小时调用次数是一个数字，留空表示不限"),
    ("Not saved. This model is already in the chain", "未保存。该模型已在链中"),
    // Keys
    (
        "Saved. A hook started by an agent can use it",
        "已保存。智能体启动的钩子可以使用它",
    ),
    (
        "Only in the environment of this page\u{2019}s program. A hook started by an agent does not see that: save it here too",
        "仅存在于本页面所属程序的环境中。智能体启动的钩子看不到它：请也在这里保存",
    ),
    (
        "Missing. Events wait in the queue and no records are written from them",
        "缺少密钥。事件会在队列中等待，不会据此生成记录",
    ),
    (
        "Paste a new key to replace it",
        "粘贴新密钥即可替换",
    ),
    ("Paste the key", "粘贴密钥"),
    ("{label} key", "{label} 密钥"),
    (
        "The provider took it ({ms} ms). Saved",
        "服务商已接受（{ms} 毫秒）。已保存",
    ),
    ("the provider did not take it", "服务商未接受该密钥"),
    ("Not saved. {why}", "未保存。{why}"),
    ("Hide", "隐藏"),
    ("Show", "显示"),
    ("Trying it\u{2026}", "测试中\u{2026}"),
    ("Save and test", "保存并测试"),
    ("[ KEYS ]", "[ 密钥 ]"),
    (
        "The models above need these to answer",
        "上面的模型需要这些密钥才能响应",
    ),
    (
        "A key is tried with one real request first and kept only if the provider takes it. It is stored in a file only you can read and is never shown again",
        "密钥会先用一次真实请求测试，只有服务商接受后才会保存。它存放在只有你能读取的文件中，之后不会再显示",
    ),
    // Machines
    ("Only this one so far", "目前只有这台"),
    (
        "Two have written into this space",
        "已有两台设备向此空间写入",
    ),
    ("Three are paired", "已配对三台"),
    ("{n} are paired", "已配对 {n} 台"),
    (
        "A second machine continues the sessions started here. It is added with one string, shown once",
        "第二台设备可以接着这里开始的会话继续工作。只需一串字符串即可添加，且只显示一次",
    ),
    (
        "Removing a machine makes a new key for the space. Every other machine has to be paired again, and what the removed machine already holds cannot be taken back",
        "移除设备会为此空间生成新密钥。其他所有设备都需要重新配对，而被移除的设备已经持有的内容无法收回",
    ),
    ("No other machine yet", "暂无其他设备"),
    (
        "Add one to pick up on it what a session did here",
        "添加一台设备，即可在它上面接续这里会话所做的工作",
    ),
    (
        "The store is connected, so pairing takes one string",
        "存储已连接，所以配对只需一串字符串",
    ),
    (
        "It needs a connected store first",
        "需要先连接存储",
    ),
    ("Add a machine", "添加设备"),
    ("Machines", "设备"),
    ("Close", "关闭"),
    (
        "This string is the key to the whole space. Anyone who has it can read this memory. Move it through your password manager, not a chat",
        "这串字符串是整个空间的密钥，任何拿到它的人都能读取这份记忆。请通过密码管理器传递，不要通过聊天工具",
    ),
    ("Reveal", "显示"),
    ("Reveal the string first", "请先显示字符串"),
    ("Copied", "已复制"),
    ("Copy", "复制"),
    ("Hidden again in {n} s", "{n} 秒后再次隐藏"),
    (
        "Hidden. It is shown for {n} seconds at a time",
        "已隐藏。每次只显示 {n} 秒",
    ),
    ("[ ON THE NEW MACHINE ]", "[ 在新设备上 ]"),
    ("Run", "运行"),
    (
        ", paste the string, and wait for the first sync",
        "，粘贴该字符串，然后等待首次同步",
    ),
    (
        "Pairing needs a connected store. This space has none yet, so there is no string to show",
        "配对需要已连接的存储。此空间还没有存储，因此没有可显示的字符串",
    ),
    ("This machine", "本设备"),
    ("Machine {id}", "设备 {id}"),
    (
        "{n} record written here|{n} records written here",
        "在这里写入了 {n} 条记录",
    ),
    ("Nothing written there yet", "那边还没有写入任何内容"),
    (
        "{n} record written there|{n} records written there",
        "在那边写入了 {n} 条记录",
    ),
    ("Last record written {time}", "最近一条记录写入于 {time}"),
    (
        "{n} pack received from it|{n} packs received from it",
        "已从它收到 {n} 个数据包",
    ),
    ("Rename", "重命名"),
    (
        "Every machine reports its own resources. They arrive with sync",
        "每台设备会报告自己的资源占用，数据随同步送达",
    ),
    ("not built yet", "尚未实现"),
    (
        "Never synced, no store is connected",
        "从未同步，尚未连接存储",
    ),
    ("Synced {when}", "同步于 {when}"),
    ("Not synced yet", "尚未同步"),
    ("under 0.1 MB", "不到 0.1 MB"),
    (
        "Up for {n} day. It should close after 30 minutes unused|Up for {n} days. It should close after 30 minutes unused",
        "已运行 {n} 天。闲置 30 分钟后应自动关闭",
    ),
    (
        "Up for {n} hour. It should close after 30 minutes unused|Up for {n} hours. It should close after 30 minutes unused",
        "已运行 {n} 小时。闲置 30 分钟后应自动关闭",
    ),
    (
        "Up for {n} minute. It should close after 30 minutes unused|Up for {n} minutes. It should close after 30 minutes unused",
        "已运行 {n} 分钟。闲置 30 分钟后应自动关闭",
    ),
    (
        "Closes itself after 30 minutes unused",
        "闲置 30 分钟后自动关闭",
    ),
    ("No agent session is open", "没有打开的智能体会话"),
    ("about {n} MB", "约 {n} MB"),
    ("under 1 MB", "不到 1 MB"),
    ("{a} to {b} MB", "{a} 至 {b} MB"),
    ("{n} open, {size} each", "已打开 {n} 个，每个 {size}"),
    (
        "Not running. A few seconds at a time",
        "未运行，每次只运行几秒钟",
    ),
    ("Compressing a session right now", "正在压缩一个会话"),
    ("This page", "本页面"),
    ("Agent sessions", "智能体会话"),
    ("Background work", "后台任务"),
    ("Search index", "搜索索引"),
    ("Log of records", "记录日志"),
    ("State", "状态"),
    ("Queue of events", "事件队列"),
    (
        "{in} tokens in, {out} out",
        "输入 {in} token，输出 {out} token",
    ),
    ("Memory now", "当前内存"),
    ("On disk", "磁盘占用"),
    (
        "The program itself is {size}",
        "程序本身占 {size}",
    ),
    ("Records today", "今日记录"),
    ("Model calls", "模型调用"),
    ("Models and cost →", "模型与费用 →"),
    (
        "The search index is far larger than the log it covers. Rebuilding it brings it back to about one and a half times the log",
        "搜索索引比它所覆盖的日志大得多。重建后会恢复到日志大小的约 1.5 倍",
    ),
    ("Rebuilding…", "重建中…"),
    ("Rebuild the index", "重建索引"),
    (
        "Capture runs as a hook for about 10 ms per event, so it never shows in memory",
        "捕获以钩子的形式运行，每个事件约 10 毫秒，因此不会占用可见的内存",
    ),
    // Models: a model that is not signed in or whose key was refused
    (
        "Sign-in needed",
        "需要登录",
    ),
    (
        "Key rejected",
        "密钥被拒",
    ),
    (
        "The Claude Code token Quipu uses was refused, so this model won’t answer. Make a new one in a terminal and paste it below",
        "Quipu 使用的 Claude Code 令牌被拒绝，此模型不会回答。请在终端中生成新令牌并粘贴到下方",
    ),
    (
        "{agent} on this computer isn’t signed in, so this model won’t answer. Sign in from a terminal, then press Probe",
        "这台电脑上的 {agent} 未登录，此模型不会回答。请在终端中登录，然后点“测试”",
    ),
    (
        "{provider} rejected the key. Paste a new one and the model is checked again",
        "{provider} 拒绝了密钥。粘贴新密钥后会重新检查模型",
    ),
    (
        "seen {time}",
        "发现于 {time}",
    ),
    (
        "Replace key",
        "替换密钥",
    ),
    (
        "Opens the key field below. The old key is never shown",
        "打开下方的密钥输入框。旧密钥不会显示",
    ),
    (
        "Until then, records are kept without a second look",
        "在此之前，记录不经第二意见直接保存",
    ),
    (
        "Refused, seen {time}. Models that use it don’t answer until you paste a new one",
        "已被拒绝，发现于 {time}。使用它的模型在你粘贴新的之前不会回答",
    ),
    (
        "Rejected by {provider}, seen {time}. Models that use it don’t answer until you paste a new one",
        "被 {provider} 拒绝，发现于 {time}。使用它的模型在你粘贴新密钥之前不会回答",
    ),
    (
        "Paste the new key",
        "粘贴新密钥",
    ),
    (
        "the main model",
        "主模型",
    ),
    (
        "Its Claude Code token was refused, so {which} won’t answer",
        "其 Claude Code 令牌被拒绝，{which} 不会回答",
    ),
    (
        "{agent} on this computer isn’t signed in, so {which} won’t answer",
        "这台电脑上的 {agent} 未登录，{which} 不会回答",
    ),
    (
        "{provider} rejected the key, so {which} won’t answer",
        "{provider} 拒绝了密钥，{which} 不会回答",
    ),
    // Models: a spent limit and a failed call
    (
        "Weekly limit used up",
        "每周额度已用完",
    ),
    (
        "Monthly limit used up",
        "每月额度已用完",
    ),
    (
        "Daily limit used up",
        "每日额度已用完",
    ),
    (
        "5-hour limit used up",
        "5 小时额度已用完",
    ),
    (
        "Usage limit used up",
        "使用额度已用完",
    ),
    (
        "Error {code}",
        "错误 {code}",
    ),
    (
        "Checked, still over the limit",
        "已检查，额度仍未恢复",
    ),
    (
        "Resets in",
        "距离重置",
    ),
    (
        "{d} d {h} h",
        "{d} 天 {h} 小时",
    ),
    (
        "{provider} takes requests again on {when}. Until then Quipu skips this model and goes to the next one",
        "{provider} 将于 {when} 恢复接受请求。在此之前，Quipu 会跳过此模型，改用下一个",
    ),
    (
        "{provider} takes requests again on {when}. Until then Quipu skips this model",
        "{provider} 将于 {when} 恢复接受请求。在此之前，Quipu 会跳过此模型",
    ),
    (
        "To use it sooner, let {provider} charge your balance, then press Probe",
        "如需提前使用，请允许 {provider} 从余额扣费，然后点击“测试”",
    ),
    (
        "{provider} did not say when its limit resets. Quipu tries this model again at {time}",
        "{provider} 未说明额度何时重置。Quipu 将于 {time} 再次尝试此模型",
    ),
    (
        "{provider} answered with an error. Quipu tries this model again at {time}",
        "{provider} 返回了错误。Quipu 将于 {time} 再次尝试此模型",
    ),
    (
        "No answer from {provider}. Quipu tries this model again at {time}",
        "{provider} 没有响应。Quipu 将于 {time} 再次尝试此模型",
    ),
    (
        "The check failed. This is what came back",
        "检查失败，返回内容如下",
    ),
    (
        "Turn on Use balance",
        "开启 Use balance",
    ),
    (
        "Show the provider’s answer",
        "显示提供方的回复",
    ),
    (
        "Hide the provider’s answer",
        "隐藏提供方的回复",
    ),
];
