//! Simplified Chinese. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    // The title and the three boxes
    ("Storage and sync", "存储与同步"),
    (
        "The store of a work space must be a work store. This page cannot check that, so check it yourself",
        "工作空间的存储必须是工作用的存储。本页面无法验证这一点，请自行确认",
    ),
    ("This machine", "本设备"),
    (
        "{n} record|{n} records",
        "{n} 条记录",
    ),
    (
        "sealed here before leaving",
        "离开前在本机加密封存",
    ),
    ("Store", "存储"),
    (
        "nothing leaves this machine",
        "没有任何内容会离开本设备",
    ),
    ("Other machines", "其他设备"),
    ("Not reachable", "无法连接"),
    ("{n} paired", "已配对 {n} 台"),
    ("Ready to pair", "可以配对"),
    ("needs a store first", "需要先连接存储"),
    ("none paired yet", "尚无已配对设备"),
    (
        "The store only ever holds sealed packs it cannot read",
        "存储里只有它无法读取的加密数据包",
    ),
    (
        "Your other machines read and write the same memory through a store. Everything is sealed on this machine before it leaves",
        "你的其他设备通过存储读写同一份记忆。所有内容在离开本设备之前都会先加密封存",
    ),
    // State of the store
    (
        "The keys are no longer accepted",
        "密钥已不再被接受",
    ),
    ("The folder is gone", "文件夹已不存在"),
    ("The bucket is gone", "存储桶已不存在"),
    (
        "No network. Local work continues",
        "无网络。本地工作不受影响",
    ),
    ("The last cycle failed", "上一轮同步失败"),
    ("No store", "未连接存储"),
    (
        "Connected, first upload running",
        "已连接，正在进行首次上传",
    ),
    ("Connected and in sync", "已连接，已同步"),
    ("None yet", "暂无"),
    ("Folder", "文件夹"),
    // Choosing a store
    ("Kind of store", "存储类型"),
    ("Bucket", "存储桶"),
    ("recommended", "推荐"),
    (
        "An S3-compatible bucket at any provider. Nothing to keep running",
        "任意服务商提供的兼容 S3 的存储桶。无需自己维护任何程序",
    ),
    (
        "A path both machines already see, such as a synced drive",
        "两台设备都能访问的路径，例如同步盘",
    ),
    ("Quipu server", "Quipu 服务器"),
    ("later", "稍后"),
    (
        "A small program on a host of yours. Not available yet",
        "运行在你自己主机上的小程序。暂不可用",
    ),
    // The bucket card
    ("Where is the bucket?", "存储桶在哪里？"),
    ("Provider", "服务商"),
    ("Other S3-compatible", "其他兼容 S3 的服务"),
    ("Other", "其他"),
    ("What it costs", "费用"),
    (
        "Nothing, most likely. This space is {size}, and a year of use stays inside the free allowance",
        "很可能不花钱。此空间只有 {size}，使用一年也在免费额度之内",
    ),
    ("What the provider sees", "服务商能看到什么"),
    ("File names like ", "类似这样的文件名："),
    (
        ", sizes and times. Never a word of text",
        "，以及大小和时间，绝不会看到任何文本内容",
    ),
    ("One piece of advice", "一条建议"),
    (
        "Make a key for this bucket only, not one for the whole account",
        "请只为这个存储桶创建密钥，不要使用整个账号的密钥",
    ),
    ("Do this at {provider}", "在 {provider} 上这样做"),
    ("Open R2", "打开 R2"),
    ("API tokens", "API 令牌"),
    ("Open buckets", "打开存储桶"),
    ("Application keys", "应用密钥"),
    ("Open S3", "打开 S3"),
    ("Open IAM", "打开 IAM"),
    ("Then paste here", "然后粘贴到这里"),
    (
        "Button names are to be checked against the provider's pages and dated here before release",
        "按钮名称需在发布前对照服务商页面核实，并在此标注核实日期",
    ),
    (
        "checked once more, then connected",
        "会再检查一次，然后连接",
    ),
    // Instructions: Cloudflare R2
    (
        "In the Cloudflare dashboard open **R2 Object Storage** and press **Create bucket**. Any name works.",
        "在 Cloudflare 控制台中打开 **R2 Object Storage**，点击 **Create bucket**。名称随意。",
    ),
    (
        "On the same page copy the **Account ID**.",
        "在同一页面复制 **Account ID**。",
    ),
    (
        "Open **Manage API tokens**, press **Create API token**, choose **Object Read & Write** and limit it to this one bucket.",
        "打开 **Manage API tokens**，点击 **Create API token**，选择 **Object Read & Write**，并将权限限定在这一个存储桶上。",
    ),
    (
        "Cloudflare shows an **Access Key ID** and a **Secret Access Key** once. Paste both before closing that page.",
        "Cloudflare 只会显示一次 **Access Key ID** 和 **Secret Access Key**。请在关闭该页面之前把两者都粘贴过来。",
    ),
    ("Token created", "令牌已创建"),
    // Instructions: Backblaze B2
    (
        "In Backblaze open **Buckets** and press **Create a Bucket**. Set the files to **Private**.",
        "在 Backblaze 中打开 **Buckets**，点击 **Create a Bucket**。将文件设为 **Private**。",
    ),
    (
        "The bucket card shows its **Endpoint**. Copy it. The region is the part after s3.",
        "存储桶卡片上会显示它的 **Endpoint**，请复制。区域是 s3. 之后的那一段。",
    ),
    ("Bucket card", "存储桶卡片"),
    (
        "Open **Application Keys** and press **Add a New Application Key**. Allow this bucket only, with **Read and Write**.",
        "打开 **Application Keys**，点击 **Add a New Application Key**。只允许此存储桶，权限选 **Read and Write**。",
    ),
    (
        "**keyID** is the access key ID. **applicationKey** is the secret, shown once.",
        "**keyID** 就是访问密钥 ID。**applicationKey** 是密钥，只显示一次。",
    ),
    ("Key created", "密钥已创建"),
    // Instructions: Amazon S3
    (
        "In the S3 console press **Create bucket**. Leave **Block all public access** on, and note the region.",
        "在 S3 控制台点击 **Create bucket**。保持 **Block all public access** 开启，并记下区域。",
    ),
    (
        "In IAM create a user and attach this policy. It allows this one bucket and nothing else.",
        "在 IAM 中创建一个用户并附加这个策略。它只允许访问这一个存储桶，不涉及其他任何资源。",
    ),
    (
        "For that user press **Create access key**. Copy the **Access key** and the **Secret access key**.",
        "为该用户点击 **Create access key**，复制 **Access key** 和 **Secret access key**。",
    ),
    // Instructions: another provider
    (
        "Make a private bucket and note the address the service gives for S3 access.",
        "创建一个私有存储桶，并记下服务商提供的 S3 访问地址。",
    ),
    (
        "Make a key that can list the bucket and read, write and delete its objects. In S3 terms that is this policy.",
        "创建一个能列出存储桶、并能读取、写入和删除其中对象的密钥。按 S3 的说法，就是下面这个策略。",
    ),
    (
        "Paste the ID of the key and its secret.",
        "粘贴密钥的 ID 及其Secret。",
    ),
    ("Copied", "已复制"),
    ("Copy the policy", "复制策略"),
    ("Hide the prefix", "隐藏前缀"),
    (
        "Sharing the bucket with other things? Add a prefix",
        "存储桶还要存放其他内容？请添加前缀",
    ),
    (
        "Nothing to paste for this step",
        "这一步无需粘贴任何内容",
    ),
    // The fields
    ("Account ID", "账号 ID"),
    ("32 letters and digits", "32 位字母和数字"),
    ("The endpoint is built from it", "端点地址由它生成"),
    ("Endpoint", "端点"),
    (
        "The address of the service, starting with https://",
        "服务的地址，以 https:// 开头",
    ),
    ("Region", "区域"),
    ("As the provider writes it", "按服务商的写法填写"),
    ("Bucket name", "存储桶名称"),
    (
        "Exactly as the provider shows it",
        "与服务商显示的完全一致",
    ),
    ("Prefix", "前缀"),
    ("optional", "可选"),
    (
        "Only for a bucket shared with other things",
        "仅用于还存放其他内容的存储桶",
    ),
    ("Access key ID", "访问密钥 ID"),
    (
        "Backblaze calls it keyID",
        "在 Backblaze 中叫 keyID",
    ),
    (
        "Not secret. Shown later with all but four characters hidden",
        "不是机密。之后只显示其中四个字符，其余隐藏",
    ),
    ("Secret access key", "秘密访问密钥"),
    (
        "Backblaze calls it applicationKey",
        "在 Backblaze 中叫 applicationKey",
    ),
    (
        "Kept in a file only you can read. Never shown again, never filled back in",
        "保存在只有你能读取的文件中，之后不会再显示，也不会再自动填回",
    ),
    ("No spaces", "不能有空格"),
    (
        "An endpoint starts with https://",
        "端点以 https:// 开头",
    ),
    (
        "A bucket name has no slash or space",
        "存储桶名称不能包含斜杠或空格",
    ),
    (
        "An account ID is letters and digits only",
        "账号 ID 只能由字母和数字组成",
    ),
    ("Hide", "隐藏"),
    ("Show", "显示"),
    // The check
    ("Folder is there", "文件夹存在"),
    ("Address answers", "地址有响应"),
    ("May be used", "可以使用"),
    ("Keys accepted", "密钥已被接受"),
    (
        "Write, read, list, delete",
        "写入、读取、列出、删除",
    ),
    ("Holds this space", "已有此空间"),
    ("Holds other files", "含有其他文件"),
    ("Empty", "为空"),
    ("What it holds", "里面有什么"),
    ("The folder is there", "文件夹存在"),
    ("The address answers", "地址有响应"),
    (
        "This machine may use it",
        "本设备可以使用它",
    ),
    ("The keys are accepted", "密钥已被接受"),
    (
        "Can write a file, read it back, list and delete it",
        "可以写入文件，再读回、列出并删除",
    ),
    (
        "Can write an object, read it back, list and delete it",
        "可以写入对象，再读回、列出并删除",
    ),
    ("What the folder holds", "文件夹里有什么"),
    ("What the bucket holds", "存储桶里有什么"),
    (
        "Holds this space already: found {machines} {machine_word}, {packs} {pack_word}",
        "里面已有此空间：找到 {machines} {machine_word}、{packs} {pack_word}",
    ),
    ("machine|machines", "台设备"),
    ("pack|packs", "个数据包"),
    (
        "Holds files that are not Quipu’s",
        "里面有不属于 Quipu 的文件",
    ),
    ("The folder is empty", "文件夹为空"),
    ("The bucket is empty", "存储桶为空"),
    (
        "Quipu writes only under its own prefix and never touches the rest",
        "Quipu 只会写入自己的前缀之下，绝不会动其余内容",
    ),
    (
        "Tick the box below to connect anyway",
        "如仍要连接，请勾选下方的复选框",
    ),
    (
        "The store holds another space",
        "此存储里存放的是另一个空间",
    ),
    (
        "The check stopped before it finished",
        "检查在完成前中断了",
    ),
    (
        "Usual cause: a typo in the address, or this machine is offline",
        "常见原因：地址拼写有误，或本设备离线",
    ),
    (
        "Usual cause: the ID and the secret come from two different keys, the secret was cut when pasted, or the key was deleted at the provider",
        "常见原因：ID 和Secret来自两个不同的密钥，粘贴时Secret被截断，或密钥已在服务商处被删除",
    ),
    (
        "It was deleted or renamed at the provider. Nothing is lost here: connect a new bucket and everything is uploaded again",
        "它已在服务商处被删除或改名。这边没有任何损失：连接一个新的存储桶，所有内容会重新上传",
    ),
    ("Check again", "重新检查"),
    ("Check the bucket", "检查存储桶"),
    ("Connecting", "连接中"),
    ("Connect", "连接"),
    (
        "Connect anyway. Quipu keeps to its own prefix",
        "仍然连接。Quipu 只使用自己的前缀",
    ),
    (
        "Ready. About {size} will be uploaded. You can close the page meanwhile",
        "已就绪。将上传约 {size}。上传期间可以关闭本页面",
    ),
    (
        "Connecting. The bucket is checked once more, then the upload starts and carries on with this page closed",
        "正在连接。会再检查一次存储桶，然后开始上传，关闭本页面后上传仍会继续",
    ),
    (
        "Fill in the fields above. The check then reads and writes one small test object",
        "请填写上方的各项。随后检查会写入并读取一个很小的测试对象",
    ),
    (
        "The check reads and writes one small test object, then deletes it",
        "检查会写入并读取一个很小的测试对象，然后将其删除",
    ),
    (
        "Fix it above, then check again",
        "请先在上方修正，然后重新检查",
    ),
    ("Checking", "检查中"),
    (
        "Tick the box to go on",
        "勾选复选框后才能继续",
    ),
    (
        "This bucket already holds this space. Only what it lacks is uploaded",
        "此存储桶里已有此空间，只会上传缺少的部分",
    ),
    // The folder card
    ("A path both machines see", "两台设备都能访问的路径"),
    (
        "Quipu writes sealed packs into this folder. Whatever syncs the folder never sees readable text",
        "Quipu 会把加密数据包写入这个文件夹。无论用什么来同步该文件夹，都看不到可读的文本",
    ),
    // A connected store
    ("Last cycle", "上一轮同步"),
    ("Running now", "正在进行"),
    ("Failed", "失败"),
    ("no good one yet", "尚无成功的"),
    ("last good one {when}", "上次成功：{when}"),
    ("Not yet", "尚未进行"),
    ("Used", "已用"),
    (
        "{n} log file of this machine sent|{n} log files of this machine sent",
        "本设备已发送 {n} 个日志文件",
    ),
    ("no prefix", "无前缀"),
    ("prefix {prefix}", "前缀 {prefix}"),
    (
        "the secret is never shown",
        "Secret不会显示",
    ),
    (
        "{n} object|{n} objects",
        "{n} 个对象",
    ),
    ("not counted for a bucket", "存储桶不统计此项"),
    ("Last error", "最近的错误"),
    ("Keys refused", "密钥被拒绝"),
    ("Bucket not found", "找不到存储桶"),
    ("No network", "无网络"),
    ("None", "无"),
    (
        "The bucket stopped accepting these keys. They were probably deleted or replaced at the provider. Nothing has been exchanged since",
        "存储桶不再接受这些密钥，很可能是在服务商处被删除或替换了。此后没有任何数据交换",
    ),
    (
        "There is no folder at {address} any more. Everything is still on this machine and can be uploaded to a new one",
        "{address} 处已没有这个文件夹。所有内容仍在本设备上，可以上传到新的文件夹",
    ),
    (
        "There is no bucket named {address} any more. Everything is still on this machine and can be uploaded to a new one",
        "已不存在名为 {address} 的存储桶。所有内容仍在本设备上，可以上传到新的存储桶",
    ),
    (
        "This machine is offline. Nothing is lost. The next cycle runs when the network is back",
        "本设备已离线，没有任何损失。网络恢复后会进行下一轮同步",
    ),
    ("Replace keys", "更换密钥"),
    ("Try again", "重试"),
    ("First upload", "首次上传"),
    (
        "{sent} of {own} log files",
        "{sent} / {own} 个日志文件",
    ),
    (
        "Nothing is deleted, in the folder or here. Machines stop exchanging. Pairing strings already given out stop working for new machines",
        "文件夹和本机上的内容都不会被删除。各设备将停止交换数据。已发出的配对字符串将无法再用于新设备",
    ),
    (
        "Nothing is deleted, in the bucket or here. Machines stop exchanging. Pairing strings already given out stop working for new machines",
        "存储桶和本机上的内容都不会被删除。各设备将停止交换数据。已发出的配对字符串将无法再用于新设备",
    ),
    ("Disconnect", "断开连接"),
    ("Cancel", "取消"),
    ("Add your other machine", "添加另一台设备"),
    ("Rotate the key", "轮换密钥"),
    // Replacing the keys
    ("Check and replace", "检查并更换"),
    (
        ". The old keys stay in use",
        "。旧密钥继续使用",
    ),
    (
        "The new keys are checked first. The old ones stay in use until the check passes. The secret is never shown again",
        "新密钥会先经过检查，检查通过之前继续使用旧密钥。Secret之后不会再显示",
    ),
    (
        "The check of the new keys did not pass",
        "新密钥未通过检查",
    ),
    // Rotating the key of the space
    ("The key was not rotated", "密钥未轮换"),
    (
        "A sync is running. Try again in a moment",
        "同步正在进行，请稍后再试",
    ),
    (
        "That is not the name of this space",
        "这不是此空间的名称",
    ),
    (
        "Done. {written} packs written under the new key, {deleted} of the old key deleted. The other machines are cut off until they take this string",
        "完成。已用新密钥写入 {written} 个数据包，并删除了旧密钥的 {deleted} 个。其他设备在使用这串字符串之前将无法同步",
    ),
    (
        "Rotate the key of this space",
        "轮换此空间的密钥",
    ),
    (
        "For a leaked pairing string or a lost machine. A new key is made and everything is written again under it. The packs of the old key are deleted from the store. Every other machine stops syncing until it takes the new pairing string. What was already copied cannot be taken back",
        "适用于配对字符串泄露或设备丢失的情况。会生成新密钥，并用它重新写入全部内容；旧密钥的数据包会从存储中删除。其他所有设备在使用新的配对字符串之前都会停止同步。已经被复制走的内容无法收回",
    ),
    (
        "Type {space} to confirm",
        "输入 {space} 以确认",
    ),
    (
        "Type the space name to confirm",
        "输入空间名称以确认",
    ),
    ("Rotate", "轮换"),
    (
        "Writing everything again under the new key…",
        "正在用新密钥重新写入全部内容…",
    ),
    ("Reveal", "显示"),
    ("Reveal the string first", "请先显示字符串"),
    ("Copy", "复制"),
    ("Hidden again in {n} s", "{n} 秒后再次隐藏"),
    (
        "Hidden. It is shown for {n} seconds at a time",
        "已隐藏。每次只显示 {n} 秒",
    ),
    (
        ". This string is the key to the whole space: move it through your password manager, not a chat",
        "。这串字符串是整个空间的密钥：请通过密码管理器传递，不要通过聊天工具",
    ),
    ("Close", "关闭"),
];
