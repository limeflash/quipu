//! Japanese. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    // Shared by several of these screens.
    ("All", "すべて"),
    ("Close", "閉じる"),
    ("Project", "プロジェクト"),
    ("Show more", "さらに表示"),
    ("Not available yet", "まだ利用できません"),
    (
        "A second opinion doubted this is worth keeping. It is still found, but ranked lower",
        "セカンドオピニオンでは、保存する価値があるか疑わしいとされました。検索には出ますが、順位は下がります",
    ),
    ("About you", "あなたについて"),
    // Records
    ("{shown} shown of {total}", "{total} 件中 {shown} 件を表示"),
    ("{n} found", "{n} 件見つかりました"),
    ("Filter by kind", "種類で絞り込み"),
    ("Every project", "すべてのプロジェクト"),
    ("Show out of date", "古い記録も表示"),
    (
        "0 match every word. {n} match only some and rank lower",
        "すべての語を含む記録はありません。一部の語だけ一致する {n} 件は下位に表示します",
    ),
    ("doubted", "要確認"),
    ("by hand", "手動"),
    (
        "Nothing matches. Try fewer words",
        "一致するものがありません。語を減らしてみてください",
    ),
    (
        "No records yet. They appear after the first session is captured and compressed",
        "記録はまだありません。最初のセッションが取り込まれ、圧縮されると表示されます",
    ),
    (
        "No records match these filters",
        "この条件に一致する記録はありません",
    ),
    ("Search every project", "すべてのプロジェクトを検索"),
    ("Clear the search", "検索をクリア"),
    // Record
    ("Goal", "目的"),
    ("Discoveries", "発見"),
    ("Accomplished", "完了したこと"),
    ("Next steps", "次のステップ"),
    ("Files", "ファイル"),
    ("Why", "理由"),
    ("Where", "場所"),
    ("Learned", "学び"),
    ("Replaced by #{id}", "#{id} に置き換えられました"),
    (
        "Same fact recorded again, {n} time|Same fact recorded again, {n} times",
        "同じ事実が再び記録されました（{n} 回）",
    ),
    (
        "Written by hand with quipu add",
        "quipu add で手動で書き込み",
    ),
    ("Captured from session {id}", "セッション {id} から取り込み"),
    ("Replaced #{id}", "#{id} を置き換えました"),
    ("[ HISTORY ]", "[ 履歴 ]"),
    ("[ IN MEMORY ]", "[ メモリ内 ]"),
    ("One of {n} in {project}", "{project} の {n} 件のうちの1件"),
    ("See on the map →", "マップで見る →"),
    (
        "Left out of the session-start block because it was replaced",
        "置き換えられたため、セッション開始ブロックには含まれません",
    ),
    (
        "Left out of the session-start block because it is doubted",
        "要確認のため、セッション開始ブロックには含まれません",
    ),
    (
        "Listed first in the session-start block of every project, as a title",
        "すべてのプロジェクトのセッション開始ブロックの先頭に、タイトルとして載ります",
    ),
    (
        "No session-start block lists it: it belongs to no repository",
        "どのリポジトリにも属さないため、どのセッション開始ブロックにも載りません",
    ),
    (
        "Can be listed in the session-start block of {project}, as a title, while it is among the newest",
        "最新の記録に含まれている間は、{project} のセッション開始ブロックにタイトルとして載ることがあります",
    ),
    ("Record", "記録"),
    ("Previous record", "前の記録"),
    ("Next record", "次の記録"),
    ("{at} of {of}", "{at} / {of}"),
    ("Out of date. Replaced by", "古くなりました。置き換え先："),
    (
        "[ MEMORY TEXT, SHOWN AS WRITTEN ]",
        "[ メモリの本文（そのまま表示） ]",
    ),
    ("words", "語数"),
    ("seen ×{n}", "出現 ×{n}"),
    (
        "rests on {n} event|rests on {n} events",
        "{n} 件のイベントに基づく",
    ),
    ("replaces #{id}", "#{id} を置き換え"),
    ("Edit", "編集"),
    ("Mark replaced", "置き換え済みにする"),
    ("Copy id", "IDをコピー"),
    ("Delete", "削除"),
    ("Deleted: gone from search and, after the next sync, from your other machines", "削除しました：検索から消え、次の同期後にはほかのマシンからも消えます"),
    ("Undo", "元に戻す"),
    // Sessions
    ("Today", "今日"),
    ("Sun", "日"),
    ("Mon", "月"),
    ("Tue", "火"),
    ("Wed", "水"),
    ("Thu", "木"),
    ("Fri", "金"),
    ("Sat", "土"),
    ("running", "実行中"),
    ("waiting", "待機中"),
    ("turn not ended", "ターン未完了"),
    (
        "The last turn has not ended. What still waits is recorded as it is, a day after its last event.",
        "最後のターンが終了していません。まだ待っている分は、最後のイベントから1日後にそのまま記録されます。",
    ),
    ("done", "完了"),
    ("parked", "保留"),
    (
        "Last 7 days. One square is one hour",
        "直近7日間。1マスが1時間です",
    ),
    ("this machine", "このマシン"),
    ("another machine", "別のマシン"),
    ("{n} h", "{n} 時間"),
    (
        "{name}, {count} hours of sessions",
        "{name}、セッションのあった時間：{count}",
    ),
    ("night", "夜"),
    ("morning", "朝"),
    ("day", "昼"),
    ("evening", "夕方"),
    ("[ NEWEST FIRST ]", "[ 新しい順 ]"),
    ("Machine", "マシン"),
    ("State", "状態"),
    (
        "No sessions yet. Install the hooks into an agent and start one",
        "セッションはまだありません。エージェントにフックをインストールして、セッションを始めてください",
    ),
    (
        "No sessions match these filters",
        "この条件に一致するセッションはありません",
    ),
    ("Show all days", "すべての日を表示"),
    ("{n} rec", "{n} 件"),
    // Session
    ("Session", "セッション"),
    (
        "Still running. It is summarised after the turn ends and the batch is compressed.",
        "実行中です。ターンが終わり、バッチが圧縮された後に要約されます。",
    ),
    (
        "Captured. It is waiting for a model to turn it into records.",
        "取り込み済みです。モデルが記録にまとめるのを待っています。",
    ),
    (
        "Failed three times and was set aside.",
        "3回連続で失敗したため、保留にしました。",
    ),
    (
        "The event timeline stays on this machine for 14 days. Viewing it is not built yet.",
        "イベントのタイムラインはこのマシンに14日間保存されます。表示機能はまだありません。",
    ),
    ("[ RECORDS FROM THIS SESSION ]", "[ このセッションの記録 ]"),
    // About you
    (
        "Agents get these in every project. Rules come first",
        "エージェントはどのプロジェクトでもこれを受け取ります。ルールが先に並びます",
    ),
    (
        "Nothing yet. Rules and facts about you are collected from what you tell agents",
        "まだ何もありません。あなたについてのルールや事実は、エージェントに伝えた内容から集められます",
    ),
    ("[ RULES ]", "[ ルール ]"),
    ("[ FACTS ]", "[ 事実 ]"),
    // Projects
    (
        "{n} with records. They sync to this space's other machines",
        "記録のあるプロジェクト：{n} 件。このスペースの他のマシンに同期されます",
    ),
    (
        "{n} with records. None leave this machine, because no store is connected",
        "記録のあるプロジェクト：{n} 件。ストレージが未接続のため、このマシンの外には出ません",
    ),
    ("Last written", "最終書き込み"),
    ("Machines", "マシン"),
    ("Sharing", "共有"),
    ("No projects yet", "プロジェクトはまだありません"),
    // Project card
    ("sessions outside any repository", "リポジトリ外のセッション"),
    ("[ CARD ]", "[ カード ]"),
    (
        "The card is built from the events of the last 14 days. It is not built yet",
        "カードは直近14日間のイベントから作られます。まだ作られていません",
    ),
    ("{n} of {max} characters", "{n} / {max} 文字"),
    (
        "Nothing: this project has no records and nothing is known about you yet",
        "なし：このプロジェクトには記録がなく、あなたについてもまだ何も分かっていません",
    ),
    (
        "[ WHAT AN AGENT GETS AT SESSION START ]",
        "[ セッション開始時にエージェントが受け取る内容 ]",
    ),
    ("Open records", "記録を開く"),
    ("Keep on this machine only", "このマシンだけに保存"),
    ("Merge with another key", "別のキーと統合"),
    // Projects: search, order, pins and the archive
    (
        "{n} with records · {active} active, {archived} in the archive. They sync to this space's other machines",
        "記録あり {n} · 活動中 {active}、アーカイブ {archived}。この空間のほかのマシンと同期されます",
    ),
    (
        "{n} with records · {active} active, {archived} in the archive. None leave this machine, because no store is connected",
        "記録あり {n} · 活動中 {active}、アーカイブ {archived}。ストアが接続されていないため、このマシンから出ません",
    ),
    (
        "Clear",
        "クリア",
    ),
    (
        "Name",
        "名前",
    ),
    (
        "pinned",
        "ピン留め",
    ),
    (
        "Unpin",
        "ピン留めを外す",
    ),
    (
        "Pin to the map",
        "マップにピン留め",
    ),
    (
        "Archive · {n} · nothing new for over 30 days",
        "アーカイブ · {n} · 30 日以上更新なし",
    ),
    (
        "Archive · {n} found · nothing new for over 30 days",
        "アーカイブ · {n} 件一致 · 30 日以上更新なし",
    ),
    (
        "No project has that in its name",
        "その名前のプロジェクトはありません",
    ),
    (
        "Nothing new since {date}. On the map it sits in the archive block",
        "{date} 以降更新なし。マップではアーカイブのブロックにあります",
    ),
    (
        ", but it is pinned, so it keeps its colour",
        "。ただしピン留めされているので色を保ちます",
    ),
    (
        "Pinned. It keeps its colour on the map whatever the order",
        "ピン留め済み。並び順に関係なくマップで色を保ちます",
    ),
    // A record: temporary
    ("Temporary, until: {event}", "一時的、終了の条件：{event}"),
    ("temporary", "一時的"),
    (
        "A temporary stand-in. Agents are given it with a note to check first whether this has happened. Last confirmed {day}",
        "一時的な代わりです。エージェントには、これがすでに起きたかを先に確認するよう注記を付けて渡されます。最終確認：{day}",
    ),
    (
        "It was a temporary stand-in. Kept for history. Last confirmed {day}",
        "一時的な代わりでした。履歴として残しています。最終確認：{day}",
    ),
    ("Left out of the session-start block because it was deleted", "削除されたため、セッション開始ブロックには含まれません"),
    (
        "Can be listed in the session-start block of {project}, as a title with its event, while it is among the newest. If long unconfirmed, it goes after the others",
        "最新の記録に含まれている間は、{project} のセッション開始ブロックにタイトルと終了の条件が載ることがあります。長く確認されていない場合は、ほかの記録の後になります",
    ),
    // Overview: agents using the memory, a column of bricks for each day
    (
        "Agents used the memory",
        "エージェントによるメモリの利用",
    ),
    (
        "[ USED BY AGENTS · LAST 7 DAYS ]",
        "[ エージェントの利用 · 過去 7 日間 ]",
    ),
    (
        "search that found something led to the agent opening a record|searches that found something led to the agent opening a record",
        "件の結果があった検索で、エージェントが記録を開きました",
    ),
    (
        "search today led to the agent opening a record|searches today led to the agent opening a record",
        "件の今日の検索で、エージェントが記録を開きました",
    ),
    (
        "search on {day} led to the agent opening a record|searches on {day} led to the agent opening a record",
        "件の{day}の検索で、エージェントが記録を開きました",
    ),
    (
        "{day} · {found} found, {opened} opened",
        "{day} · 見つかった検索 {found}、開いた検索 {opened}",
    ),
    (
        "opened by the agent",
        "エージェントが開いた",
    ),
    (
        "found, not opened",
        "見つかったが未開封",
    ),
    (
        "One brick is {n} searches",
        "1 ブロックは検索 {n} 件",
    ),
    (
        "Agents were reminded to search {n} time|Agents were reminded to search {n} times",
        "エージェントに検索を {n} 回促しました",
    ),
    (
        "No agent has searched the memory this week",
        "今週メモリを検索したエージェントはいません",
    ),
    (
        "Agents were reminded {n} time. A search shows here once it finds something|Agents were reminded {n} times. A search shows here once it finds something",
        "エージェントに {n} 回促しました。何かが見つかった検索がここに表示されます",
    ),
    (
        "Searches are counted once agents start asking the memory",
        "エージェントがメモリに問い合わせると、検索が数えられます",
    ),
];
