//! Japanese. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    // The title and the block heads
    ("Settings", "設定"),
    (
        "For the {space} space. Every change is written at once",
        "{space} スペースの設定です。変更はすぐに保存されます",
    ),
    ("[ AGENTS ]", "[ エージェント ]"),
    (
        "Codex asks to approve the new hooks the first time you open it. Until you approve them nothing is captured from Codex.",
        "Codex を初めて開くと、新しいフックの承認を求められます。承認するまで、Codex からは何も取り込まれません。",
    ),
    (
        "Approved already? Nothing to do.",
        "すでに承認済みなら、何もする必要はありません。",
    ),
    ("One more step, in Codex", "Codex でもう一手順"),
    ("Open Codex as you usually do", "いつも通り Codex を開きます"),
    (
        "It lists the Quipu hooks and asks whether to trust them. Approve them",
        "Quipu のフックが一覧表示され、信頼するか尋ねられます。承認してください",
    ),
    (
        "This page cannot see whether you approved them: Codex keeps that to itself. So no tick will ever appear here",
        "承認したかどうかはこのページからは分かりません。Codex が内部でのみ管理しているためです。そのため、ここにチェックマークが付くことはありません",
    ),
    ("I approved them", "承認しました"),
    ("Remind me later", "あとで通知"),
    (
        "Where capture is installed. Uninstall removes only what Quipu added",
        "取り込みのインストール先です。アンインストールでは Quipu が追加したものだけが削除されます",
    ),
    ("[ MEMORY ]", "[ メモリ ]"),
    (
        "How records are written in this space",
        "このスペースでの記録の書き方",
    ),
    ("[ THIS PAGE ]", "[ このページ ]"),
    (
        "Only how this window looks. Nothing about memory changes",
        "このウィンドウの見た目だけが変わります。メモリには影響しません",
    ),
    ("[ QUALITY ]", "[ 品質 ]"),
    (
        "The latest measurements on real sessions. Read only",
        "実際のセッションでの最新の計測結果です。読み取り専用",
    ),
    // Agents
    (
        "Hooks, the MCP server and a block in {file}",
        "フック、MCP サーバー、{file} 内のブロック",
    ),
    (
        "Found {found} of {expected} hooks, {mcp}, {block}",
        "フック {found} / {expected} 件を検出、{mcp}、{block}",
    ),
    ("the MCP server entry", "MCP サーバーのエントリあり"),
    ("no MCP server entry", "MCP サーバーのエントリなし"),
    ("the block in {file}", "{file} 内のブロックあり"),
    ("no block in {file}", "{file} 内のブロックなし"),
    (
        "Install adds hooks, the MCP server and a block in {file}",
        "インストールすると、フック、MCP サーバー、{file} 内のブロックが追加されます",
    ),
    ("Removing…", "削除中…"),
    ("Installing…", "インストール中…"),
    (
        "Installed for this space",
        "このスペース用にインストール済み",
    ),
    ("Partly installed", "一部のみインストール済み"),
    (
        "Installed for space {space}",
        "{space} スペース用にインストール済み",
    ),
    (
        "Monocode keeps a Claude config for each signed-in account. Each is installed on its own",
        "Monocode はサインイン中のアカウントごとに Claude の設定を持っています。アカウントごとに個別にインストールします",
    ),
    ("{here} of {total} accounts here", "{total} アカウント中 {here} 件がここにインストール済み"),
    ("Default account", "デフォルトのアカウント"),
    ("Same as Claude Code above", "上の Claude Code と同じ"),
    ("Last used {when}", "最終使用：{when}"),
    (
        "Monocode picks the hooks up on the next turn of a session. Accounts nobody is signed in to are not listed",
        "Monocode はセッションの次のターンでフックを読み込みます。誰もサインインしていないアカウントは表示されません",
    ),
    ("Not installed", "未インストール"),
    ("Install", "インストール"),
    ("Cancel", "キャンセル"),
    ("Uninstall", "アンインストール"),
    ("the hooks", "フック"),
    ("{n} hook|{n} hooks", "フック {n} 件"),
    (
        "the quipu entry in the list of MCP servers",
        "MCP サーバー一覧の quipu エントリ",
    ),
    ("the marked block in {file}", "{file} 内の目印付きブロック"),
    ("Uninstall from {agent}", "{agent} からアンインストール"),
    (
        "This removes exactly three things, and nothing else",
        "削除されるのは次の3つだけで、他には何も触れません",
    ),
    (
        "Records, the queue and the settings stay on disk. Installing again brings capture back",
        "記録、キュー、設定はディスクに残ります。もう一度インストールすれば取り込みが復活します",
    ),
    // Memory
    ("Language of the records", "記録の言語"),
    (
        "One language per space. Records already written stay as they are",
        "言語はスペースごとに1つです。すでに書かれた記録はそのままです",
    ),
    ("Second opinion", "セカンドオピニオン"),
    (
        "Another model reads each new record and doubts the weak ones. A doubted record is kept, ranked lower, and left out of session start",
        "別のモデルが新しい記録を読み、弱いものを疑わしいと判断します。要確認の記録は保存されますが、順位が下がり、セッション開始時の内容からも外れます",
    ),
    (
        "A work space never sends a record's text to a service: no second opinion here",
        "仕事用スペースは記録の本文をサービスに送らないため、ここではセカンドオピニオンは使えません",
    ),
    ("Kind", "種類"),
    ("Model", "モデル"),
    ("Threshold", "しきい値"),
    (
        "From 0 to 1. A record whose score is under it is doubted",
        "0〜1 の値です。スコアがこれを下回る記録は要確認になります",
    ),
    (
        "Read {judged} records in the last day and doubted {doubted}",
        "直近1日で {judged} 件の記録を読み、{doubted} 件を要確認と判断しました",
    ),
    (
        "No record read in the last day",
        "直近1日に読んだ記録はありません",
    ),
    ("not built yet", "未実装"),
    ("Probe", "テスト"),
    (
        "Type a model, then switch it on",
        "モデルを入力してからオンにしてください",
    ),
    (
        "The key for {service} is missing. Add it on Models and cost",
        "{service} のキーがありません。「モデルとコスト」で追加してください",
    ),
    ("Models and cost →", "モデルとコスト →"),
    // Kept out
    ("Type a pattern first", "先にパターンを入力してください"),
    (
        "Not added. A pattern is a host and a path, like github.com/acme/*. No https://, no user name, no spaces",
        "追加できませんでした。パターンはホストとパスの組み合わせです（例：github.com/acme/*）。https://、ユーザー名、スペースは含めないでください",
    ),
    (
        "Not added. After the host comes a path, like github.com/acme/* for everything of one owner",
        "追加できませんでした。ホストの後にパスが必要です。同じオーナーのすべてを指すなら github.com/acme/* のようにします",
    ),
    (
        "Not added. This pattern is already in the list",
        "追加できませんでした。このパターンはすでにリストにあります",
    ),
    (
        "Added. Sessions in {pattern} are no longer captured",
        "追加しました。{pattern} のセッションは今後取り込まれません",
    ),
    ("Type an address", "アドレスを入力してください"),
    ("Not a repository address", "リポジトリのアドレスではありません"),
    (
        "{key} is refused, it matches {pattern}. Nothing from it is captured",
        "{key} は除外されます（{pattern} に一致）。ここからは何も取り込まれません",
    ),
    (
        "{key} is allowed in this space",
        "{key} はこのスペースで許可されています",
    ),
    ("Press Enter to add", "Enter キーで追加"),
    (
        "{n} pattern. Press Enter to add|{n} patterns. Press Enter to add",
        "{n} 件のパターン。Enter キーで追加",
    ),
    (
        "[ KEPT OUT OF THIS MEMORY ]",
        "[ このメモリから除外 ]",
    ),
    (
        "A session in one of these repositories is not captured at all. A star stands for anything",
        "これらのリポジトリのセッションは一切取り込まれません。* は任意の文字列を表します",
    ),
    ("Test an address →", "アドレスをテスト →"),
    ("Nothing is kept out", "除外しているものはありません"),
    (
        "Every repository you open with an agent is remembered here. Add the ones that belong to another space, such as your employer’s",
        "エージェントで開いたリポジトリはすべてここに記憶されます。勤務先のものなど、別のスペースに属するリポジトリを追加してください",
    ),
    ("Remove {pattern}", "{pattern} を削除"),
    (
        "Removed. Sessions in {pattern} are captured again from now on",
        "削除しました。{pattern} のセッションは今後再び取り込まれます",
    ),
    ("Remove", "削除"),
    (
        "Add a pattern, like github.com/acme/*",
        "パターンを追加（例：github.com/acme/*）",
    ),
    (
        "A repository pattern to keep out",
        "除外するリポジトリのパターン",
    ),
    ("Keep out", "除外する"),
    (
        "An address to test, like github.com/acme/api",
        "テストするアドレス（例：github.com/acme/api）",
    ),
    (
        "A repository address to test",
        "テストするリポジトリのアドレス",
    ),
    // This page
    ("Interface language", "表示言語"),
    (
        "Records keep the language they were written in",
        "記録は書かれたときの言語のままです",
    ),
    ("Theme", "テーマ"),
    (
        "System follows your computer",
        "「システム」はお使いのコンピューターの設定に従います",
    ),
    ("System", "システム"),
    ("Dark", "ダーク"),
    ("Light", "ライト"),
    // Quality
    ("Hook, ms", "フック（ms）"),
    (
        "Recall, {n} question|Recall, {n} questions",
        "検索、{n} 問",
    ),
    ("Correct", "正解"),
    ("Partial", "部分的に正解"),
    ("Wrong", "不正解"),
    ("Not found", "見つからず"),
    (
        "Record audit, {n} record|Record audit, {n} records",
        "記録の監査、{n} 件",
    ),
    ("Useful", "有用"),
    ("Noise", "ノイズ"),
    ("Duplicate", "重複"),
    ("Taken {taken}. {source}", "計測日時：{taken}。{source}"),
    // About
    ("[ ABOUT ]", "[ 情報 ]"),
    ("Version ", "バージョン "),
    ("Data ", "データ "),
    ("This machine ", "このマシン "),
    (
        "This window closes itself after {n} minute unused|This window closes itself after {n} minutes unused",
        "このウィンドウは {n} 分間使われないと自動的に閉じます",
    ),
    // The failure sentences (api.rs)
    ("Quipu is not answering", "Quipu が応答しません"),
    (
        "This window has no key. Open the address that quipu ui printed",
        "このウィンドウにはキーがありません。quipu ui が表示したアドレスを開いてください",
    ),
];
