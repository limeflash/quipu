//! Japanese. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    // app.rs: the frame
    (
        "A secret was removed here before anything was stored",
        "ここにあった機密情報は、保存される前に削除されました",
    ),
    ("secret removed: ", "機密情報を削除："),
    (
        "The window closes itself after 30 minutes without use. Capture and search keep working without it. Start it again with ",
        "ウィンドウは30分使われないと自動的に閉じます。閉じても取り込みと検索は動き続けます。再び開くには次を実行：",
    ),
    ("Memory", "メモリ"),
    ("About you", "あなたについて"),
    ("Connections", "接続"),
    ("Machines", "マシン"),
    ("Storage & sync", "ストレージと同期"),
    ("Models & cost", "モデルとコスト"),
    ("Sharing", "共有"),
    ("This space", "このスペース"),
    ("Privacy", "プライバシー"),
    ("Settings", "設定"),
    ("Connecting", "接続中"),
    ("Not connected", "未接続"),
    (
        "{n} problem|{n} problems",
        "問題 {n} 件",
    ),
    ("Capturing, not compressing", "取り込み中、圧縮はされていません"),
    ("Nothing captured yet", "まだ何も取り込まれていません"),
    ("Memory is being written", "メモリを書き込み中"),
    ("Search memory", "メモリを検索"),
    ("Sections", "セクション"),
    // fmt.rs: times, dates, names
    ("just now", "たった今"),
    ("{n} min ago", "{n} 分前"),
    ("{n} h ago", "{n} 時間前"),
    ("yesterday", "昨日"),
    (
        "{n} day ago|{n} days ago",
        "{n} 日前",
    ),
    (
        "{n} week ago|{n} weeks ago",
        "{n} 週間前",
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
    ("under a minute", "1分未満"),
    ("{n} min", "{n} 分"),
    ("{h} h {m} min", "{h} 時間 {m} 分"),
    ("no project", "プロジェクトなし"),
    ("about you", "あなたについて"),
    ("this machine", "このマシン"),
    ("machine {id}", "マシン {id}"),
    ("rule", "ルール"),
    ("fact about you", "あなたに関する事実"),
    ("decision", "意思決定"),
    ("architecture", "アーキテクチャ"),
    ("bugfix", "バグ修正"),
    ("feature", "機能"),
    ("refactor", "リファクタリング"),
    ("config", "設定"),
    ("pattern", "パターン"),
    ("discovery", "発見"),
    ("learning", "学び"),
    ("Session of {when}", "{when} のセッション"),
    ("live", "実行中"),
    ("waiting", "待機中"),
    ("set aside", "保留"),
    ("done", "完了"),
    // overview.rs
    (
        "Install the hooks into an agent",
        "エージェントにフックをインストール",
    ),
    (
        "Claude Code or Codex. This is what captures a session",
        "Claude Code または Codex に入れます。セッションを取り込むのはこのフックです",
    ),
    ("Not available yet", "まだ利用できません"),
    ("Install hooks", "フックをインストール"),
    ("Choose a model", "モデルを選択"),
    (
        "It turns captured sessions into records. You can do this later, capture works without it",
        "取り込んだセッションを記録にまとめます。あとで設定しても構いません。モデルがなくても取り込みは動きます",
    ),
    ("Connect a store", "ストレージを接続"),
    (
        "Only needed for a second machine. Local only is a complete setup",
        "2台目のマシンを使うときだけ必要です。ローカルのみでも完全な構成です",
    ),
    ("Needs attention", "要対応"),
    ("[ NEEDS ATTENTION ]", "[ 要対応 ]"),
    ("Retry", "再試行"),
    ("Rebuild index", "インデックスを再構築"),
    ("[ CAPTURE ]", "[ 取り込み ]"),
    ("Nothing waiting", "待機中のものはありません"),
    (
        "{n} event waiting|{n} events waiting",
        "イベント {n} 件が待機中",
    ),
    ("oldest {when}", "最古：{when}"),
    (
        "{n} session set aside|{n} sessions set aside",
        "セッション {n} 件を保留中",
    ),
    ("[ MODELS ]", "[ モデル ]"),
    ("None connected", "接続されているモデルはありません"),
    (
        "Sessions are captured but not turned into records",
        "セッションは取り込まれていますが、記録にはまとめられていません",
    ),
    (" · tried again at {time}", " · {time} に再試行"),
    ("[ LAST 24 HOURS ]", "[ 直近24時間 ]"),
    (
        "{n} record|{n} records",
        "{n} 件の記録",
    ),
    (
        "from {calls} calls, {input} tokens in, {output} out",
        "呼び出し {calls} 回（入力 {input} トークン、出力 {output} トークン）",
    ),
    (
        "{n} failed round|{n} failed rounds",
        "失敗 {n} 回",
    ),
    (
        "second opinion: {judged} judged, {doubted} doubted",
        "セカンドオピニオン：{judged} 件を判定、{doubted} 件が要確認",
    ),
    ("[ SYNC ]", "[ 同期 ]"),
    ("Local only", "ローカルのみ"),
    (
        "No store connected, which is a complete setup",
        "ストレージは未接続です。これも完全な構成です",
    ),
    ("A shared folder", "共有フォルダー"),
    (
        "Not paired yet. Run quipu pair show, or quipu pair join",
        "まだペアリングされていません。quipu pair show または quipu pair join を実行してください",
    ),
    (
        "Paired. Nothing taken from another machine yet",
        "ペアリング済みです。他のマシンからはまだ何も取得していません",
    ),
    (
        "Paired with {n} other machine|Paired with {n} other machines",
        "他の {n} 台のマシンとペアリング済み",
    ),
    ("Last synced {when}", "最終同期：{when}"),
    ("Not synced yet", "まだ同期されていません"),
    ("[ RECENT SESSIONS ]", "[ 最近のセッション ]"),
    ("All sessions →", "すべてのセッション →"),
    ("No sessions yet", "セッションはまだありません"),
    // map.rs
    (
        "Each record will show here as a dot once the first session is captured",
        "最初のセッションが取り込まれると、各記録がここに点として表示されます",
    ),
    ("Reading", "読み込み中"),
    (" · out of date", " · 古い記録"),
    (
        " · {week} this week · last written {when}",
        " · 今週 {week} 件 · 最終書き込み：{when}",
    ),
    (" in every project", "（全プロジェクト）"),
    ("As of {date}", "{date} 時点"),
    (
        "{n} record was written since then|{n} records were written since then",
        "それ以降に書かれた記録：{n} 件",
    ),
    ("nothing waiting", "待機中のものはありません"),
    (
        "Capturing, not compressing · {waiting}",
        "取り込み中、圧縮はされていません · {waiting}",
    ),
    (
        "Nothing written in the last day",
        "直近1日に書かれたものはありません",
    ),
    (
        "{n} written in the last day",
        "直近1日に {n} 件書き込み",
    ),
    (
        "the {n} oldest record has no room here|the {n} oldest records have no room here",
        "最も古い {n} 件の記録は、ここに収まりません",
    ),
    ("records so far", "件の記録"),
    (
        "records in {n} project|records in {n} projects",
        "件の記録（{n} プロジェクト）",
    ),
    ("Open records →", "記録を開く →"),
    ("Rescan", "再スキャン"),
    ("Memory map", "メモリマップ"),
    (
        "Every record drawn as a dot, grouped by project",
        "すべての記録を点で表示し、プロジェクトごとにまとめています",
    ),
    ("Color the dots by", "点の色分け"),
    ("Project", "プロジェクト"),
    ("Kind", "種類"),
    ("Machine", "マシン"),
    ("Rewind", "巻き戻し"),
    (
        "Show memory as it was up to 30 days ago",
        "最大30日前の時点のメモリを表示します",
    ),
    ("Today", "今日"),
    (
        "{n} out-of-date record is hidden from this view. Nothing was deleted|{n} out-of-date records are hidden from this view. Nothing was deleted",
        "古くなった記録 {n} 件をこの表示では隠しています。削除はされていません",
    ),
    (
        "{n} record is out of date. It shows as a hollow dot and is kept for history|{n} records are out of date. They show as hollow dots and are kept for history",
        "{n} 件の記録が古くなっています。白抜きの点で表示され、履歴として保持されます",
    ),
    ("Show them", "表示する"),
    ("Hide from view", "非表示にする"),
    // privacy.rs
    (
        "Secrets are removed before anything touches the disk",
        "機密情報は、ディスクに書き込まれる前に削除されます",
    ),
    (
        "[ TRY IT. RUNS ON THIS MACHINE ]",
        "[ 試してみる（このマシン上で実行） ]",
    ),
    ("Paste any text", "テキストを貼り付け"),
    ("What would be stored", "保存される内容"),
    (
        "Nothing here looks like a secret. ",
        "機密情報に見えるものはありません。",
    ),
    (
        "{n} secret would be removed. |{n} secrets would be removed. ",
        "機密情報 {n} 件が削除されます。",
    ),
    (
        "This is the same scanner that reads every captured event",
        "取り込まれるすべてのイベントを読むのと同じスキャナーです",
    ),
    (
        "[ REPOSITORIES THIS SPACE REFUSES ]",
        "[ このスペースが拒否するリポジトリ ]",
    ),
    (
        "None. This space records every repository",
        "なし。このスペースはすべてのリポジトリを記録します",
    ),
    ("Test a repository address", "リポジトリのアドレスをテスト"),
    ("Not a repository address", "リポジトリのアドレスではありません"),
    (
        "{key} is refused, it matches {pattern}. Nothing from it is captured",
        "{key} は拒否されます（{pattern} に一致）。ここからは何も取り込まれません",
    ),
    (
        "{key} is allowed in this space",
        "{key} はこのスペースで許可されています",
    ),
    (
        "Raw events are kept for {n} day on this machine and are never synced|Raw events are kept for {n} days on this machine and are never synced",
        "生のイベントはこのマシンに {n} 日間保存され、同期されることはありません",
    ),
    (
        "Records and summaries stay. Session timelines for the last {n} day are lost|Records and summaries stay. Session timelines for the last {n} days are lost",
        "記録と要約は残ります。直近 {n} 日間のセッションのタイムラインは失われます",
    ),
    ("Delete all raw events", "生のイベントをすべて削除"),
    // sharing.rs
    (
        "Sharing is off for this space. Nothing from a work space is ever shared",
        "このスペースでは共有がオフです。仕事用スペースの内容が共有されることはありません",
    ),
    (
        "Sharing uses the connected store. Each friend gets a token of their own",
        "共有には接続済みのストレージを使います。友だちごとに専用のトークンが発行されます",
    ),
    (
        "Both need a store every member can reach. This space is local only",
        "どちらも、全メンバーがアクセスできるストレージが必要です。このスペースはローカルのみです",
    ),
    (
        "Your memory stays yours. A share is a separate box with its own key that you and the people you invite both put chosen projects into",
        "あなたのメモリはあなたのものです。共有は専用のキーを持つ別の入れ物で、あなたと招待した相手がそれぞれ選んだプロジェクトを入れます",
    ),
    (
        "A share shows the other person records and session summaries, so they see what you worked on and when. What they already received cannot be taken back. Your rules, prompts and raw events are never shared",
        "共有すると、相手には記録とセッションの要約が見えるため、あなたがいつ何に取り組んだかが伝わります。一度受け取られた内容は取り戻せません。あなたのルール、プロンプト、生のイベントが共有されることはありません",
    ),
    ("not built yet", "未実装"),
    ("Share a project", "プロジェクトを共有"),
    ("Join a share", "共有に参加"),
    ("No model can answer", "応答できるモデルがありません"),
    // The memory map: groups, archive, pins and order
    (
        "{n} more project|{n} more projects",
        "ほか {n} プロジェクト",
    ),
    (
        "Archive, {n}",
        "アーカイブ、{n}",
    ),
    (
        "One dot is one record",
        "1 点 = 1 件の記録",
    ),
    (
        "One dot is {n} records",
        "1 点 = {n} 件の記録",
    ),
    (
        "Colour goes to the largest projects. Pin one to keep its colour",
        "色は最も大きいプロジェクトに付きます。色を保つにはピン留めしてください",
    ),
    (
        "Colour goes to the most recently written projects. Pin one to keep its colour",
        "色は最近書かれたプロジェクトに付きます。色を保つにはピン留めしてください",
    ),
    (
        "{n} pinned, then the largest projects",
        "{n} 件をピン留め、残りは大きい順",
    ),
    (
        "{n} pinned, then the most recently written projects",
        "{n} 件をピン留め、残りは最近書かれた順",
    ),
    (
        "Order by",
        "並び順",
    ),
    (
        "Order projects by",
        "プロジェクトの並び順",
    ),
    (
        "Size",
        "サイズ",
    ),
    (
        "Last record",
        "最後の記録",
    ),
    (
        "Unpin {name}",
        "{name} のピン留めを外す",
    ),
    (
        "Pin {name}",
        "{name} をピン留め",
    ),
    (
        "Written to in the last 30 days",
        "過去 30 日に書き込みあり",
    ),
    (
        "Archive",
        "アーカイブ",
    ),
    (
        "{n} project with nothing new for over 30 days|{n} projects with nothing new for over 30 days",
        "30 日以上更新のない {n} プロジェクト",
    ),
    (
        "Find a project",
        "プロジェクトを探す",
    ),
    (
        "Pinning one brings it back into colour",
        "ピン留めすると再び色が付きます",
    ),
    (
        "Pin one to give it a colour on the map",
        "ピン留めするとマップで色が付きます",
    ),
    (
        "No project matches",
        "一致するプロジェクトがありません",
    ),
    (
        "Pin {name} to give it a colour",
        "{name} をピン留めして色を付ける",
    ),
    (
        "Open {name}",
        "{name} を開く",
    ),
    // Security
    ("Security", "セキュリティ"),
    (
        "A closed session does not read the memory and is not recorded. A new session works as usual",
        "閉じられたセッションはメモリを読まず、記録もされません。新しいセッションは通常どおり動きます",
    ),
    ("Loading", "読み込み中"),
    ("The page did not load", "ページを読み込めませんでした"),
    (
        "Quipu did not answer. Closed sessions stay closed",
        "Quipu が応答しませんでした。閉じられたセッションは閉じたままです",
    ),
    ("No closed sessions", "閉じられたセッションはありません"),
    (
        "Nothing is closed off from the memory, so there is nothing to touch by accident",
        "メモリに対して閉じているものがないため、誤って触れることはありません",
    ),
    (
        "If a session touches something closed, it appears here with the reason",
        "セッションが閉じられたものに触れると、理由とともにここに表示されます",
    ),
    ("Closed sessions", "閉じられたセッション"),
    (
        "{n} session closed by an older version|{n} sessions closed by an older version",
        "古いバージョンが閉じたセッション {n} 件",
    ),
    ("Reason unknown", "理由は不明"),
    (
        "The {shown} newest are shown. {n} more is older|The {shown} newest are shown. {n} more are older",
        "新しい {shown} 件を表示しています。さらに古いものが {n} 件あります",
    ),
    ("older, not shown|older, not shown", "より古く、未表示"),
    ("closed session|closed sessions", "件の閉じられたセッション"),
    ("being checked|being checked", "確認中"),
    (
        "touched something closed|touched something closed",
        "閉じられたものに触れた",
    ),
    ("not checked|not checked", "未確認"),
    ("reason unknown|reason unknown", "理由は不明"),
    ("Shorten", "短くする"),
    ("Show all", "すべて表示"),
    ("closed today at {time}", "今日 {time} に閉じられました"),
    ("closed yesterday at {time}", "昨日 {time} に閉じられました"),
    ("closed on {date}", "{date} に閉じられました"),
    ("Session {id}", "セッション {id}"),
    (
        "Could not open it. Quipu did not answer, and the session is still closed",
        "開けませんでした。Quipu が応答せず、セッションは閉じたままです",
    ),
    ("Could not open it: {why}", "開けませんでした: {why}"),
    (
        "Touched a closed folder",
        "閉じられたフォルダーに触れました",
    ),
    (
        "Touched a closed repository",
        "閉じられたリポジトリに触れました",
    ),
    ("Touched something closed", "閉じられたものに触れました"),
    ("Still being checked", "まだ確認中です"),
    ("Could not be checked", "確認できませんでした"),
    (
        "It opens by itself if it touched nothing closed",
        "閉じられたものに触れていなければ、自動で開きます",
    ),
    (
        "The check of one of its commands did not finish, so it stays closed until you open it",
        "コマンドの 1 つの確認が終わらなかったため、あなたが開くまで閉じたままです",
    ),
    ("Closed by an older version", "古いバージョンが閉じました"),
    (
        "The session will read the memory again, and its further work will be recorded, including what it remembers from the closed folder",
        "セッションは再びメモリを読み、今後の作業が記録されます。閉じられたフォルダーについて覚えていることも含まれます",
    ),
    (
        "The session will read the memory again, and its further work will be recorded, including what it remembers from the closed repository",
        "セッションは再びメモリを読み、今後の作業が記録されます。閉じられたリポジトリについて覚えていることも含まれます",
    ),
    (
        "The session will read the memory again, and its further work will be recorded, including anything it remembers from a closed place",
        "セッションは再びメモリを読み、今後の作業が記録されます。閉じられた場所について覚えているかもしれないことも含まれます",
    ),
    (
        "What was done while it was closed will not reach the memory",
        "閉じている間の作業はメモリに入りません",
    ),
    (
        "The check is done",
        "確認が終わりました",
    ),
    (
        "It reads the memory again, and its work is recorded",
        "再びメモリを読み、作業が記録されます",
    ),
    ("Open again", "開きました"),
    ("Open session", "セッションを開く"),
    ("Open it?", "開きますか？"),
    ("Open", "開く"),
    ("Opening…", "開いています…"),
    ("Closed off from the memory", "メモリに対して閉じているもの"),
    ("Folders", "フォルダー"),
    ("Edited in the settings file", "設定ファイルで編集します"),
    ("No folder is closed", "閉じられたフォルダーはありません"),
    ("Repositories", "リポジトリ"),
    ("Change in Settings →", "設定で変更 →"),
    (
        "No repository is closed",
        "閉じられたリポジトリはありません",
    ),
    ("{n} of those shown", "表示中のうち {n} 件"),
    ("{n} session|{n} sessions", "{n} セッション"),
    ("Open Security →", "「セキュリティ」を開く →"),
];
