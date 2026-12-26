//! Japanese. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    // Models: the note above the chain
    (
        "No model can be reached. {n} captured events are waiting, and nothing is lost",
        "どのモデルにも接続できません。取り込み済みのイベント {n} 件が待機中で、失われたものはありません",
    ),
    (
        "There is no backup. If this model stops answering, sessions wait until it is back",
        "予備のモデルがありません。このモデルが応答しなくなると、復旧するまでセッションは待機します",
    ),
    // Models: a row
    ("off", "オフ"),
    ("main", "メイン"),
    ("backup {n}", "予備 {n}"),
    ("Writing the records now", "記録を書き込み中"),
    ("Ready", "準備完了"),
    (
        "Not answering, next try {time}",
        "応答なし。次の試行：{time}",
    ),
    ("Not answering", "応答なし"),
    (
        "Switched off, next try {time}",
        "オフ。次の試行：{time}",
    ),
    ("Switched off", "オフ"),
    ("Use {model}", "{model} を使う"),
    (
        "{used} of {limit} calls this hour",
        "今の1時間で {used} / {limit} 回呼び出し",
    ),
    (
        "{n} call this hour, no limit|{n} calls this hour, no limit",
        "今の1時間で {n} 回呼び出し（上限なし）",
    ),
    ("Trying…", "テスト中…"),
    (
        "Has options set by hand, kept as they are",
        "手動で設定したオプションがあるため、そのままにしています",
    ),
    ("Make main", "メインにする"),
    ("Probe", "テスト"),
    ("Move up", "上へ"),
    ("Move down", "下へ"),
    ("Remove", "削除"),
    // Models: the screen
    ("Models and cost", "モデルとコスト"),
    ("Probing", "テスト中"),
    ("Probe all", "すべてテスト"),
    ("No model yet", "モデルはまだありません"),
    (
        "Sessions are captured but not turned into records. Add the first model below",
        "セッションは取り込まれていますが、記録にはまとめられていません。下で最初のモデルを追加してください",
    ),
    ("if it does not answer", "応答がない場合"),
    ("second opinion", "セカンドオピニオン"),
    ("[ SECOND OPINION ]", "[ セカンドオピニオン ]"),
    ("This hour", "この1時間"),
    ("of {limit}", "/ {limit}"),
    (
        "Not part of the chain. It reads each record after it is written",
        "チェーンには含まれません。各記録が書かれた後に読み直します",
    ),
    ("No second opinion", "セカンドオピニオンなし"),
    (
        "Every record is kept as the chain wrote it. A second model can doubt the weak ones and keep them out of session start",
        "記録はすべて、チェーンが書いたままで保存されます。2つ目のモデルが弱い記録を疑わしいと判断すると、セッション開始時の内容から外せます",
    ),
    ("Add one", "追加"),
    ("Change", "変更"),
    ("Ready · {service}", "準備完了 · {service}"),
    (
        "Switched off by hand. Records are kept without a second look",
        "手動でオフにしています。記録は再確認なしでそのまま保存されます",
    ),
    ("Doubted, 24 h", "要確認、24時間"),
    ("{doubted} of {judged}", "{doubted} / {judged}"),
    (
        "Nothing judged while off",
        "オフの間は何も判定しません",
    ),
    (
        "{judged} judged, {doubted} doubted in the last 24 hours",
        "直近24時間：{judged} 件を判定、うち {doubted} 件が要確認",
    ),
    ("[ CALLS PER DAY, 30 DAYS ]", "[ 1日あたりの呼び出し回数、30日間 ]"),
    ("backups", "予備"),
    ("one square is {n} calls", "1マスが {n} 回の呼び出し"),
    ("today", "今日"),
    ("Provider", "プロバイダー"),
    ("Calls", "呼び出し"),
    ("Tokens in", "入力トークン"),
    ("From cache", "キャッシュから"),
    ("Tokens out", "出力トークン"),
    ("Share", "割合"),
    ("not reported", "データなし"),
    // Model operations and the add form
    (
        "Answered in {ms} ms ({input} tokens in, {output} out)",
        "{ms} ms で応答しました（入力 {input} トークン、出力 {output} トークン）",
    ),
    ("did not answer", "応答なし"),
    ("Switched on", "オンにしました"),
    (
        "Switched off. It stays off until you switch it on",
        "オフにしました。オンに戻すまでオフのままです",
    ),
    (
        "Order changed. {model} is the main model now",
        "順序を変更しました。{model} がメインのモデルになりました",
    ),
    ("Order changed", "順序を変更しました"),
    ("Removed", "削除しました"),
    (
        "Added at the end of the chain. Try it with Probe",
        "チェーンの末尾に追加しました。「テスト」で試してみてください",
    ),
    ("Type a model name first", "先にモデル名を入力してください"),
    (
        "Not added. A model name is letters, digits and . _ - : /",
        "追加できませんでした。モデル名に使えるのは英数字と . _ - : / です",
    ),
    (
        "Not added. Effort is one short word, like think or high",
        "追加できませんでした。推論強度は think や high のような短い1語です",
    ),
    (
        "Not added. Calls per hour is a number, or empty for no limit",
        "追加できませんでした。1時間あたりの呼び出し回数は数値で入力してください（空欄なら上限なし）",
    ),
    (
        "Not added. This model is already in the chain",
        "追加できませんでした。このモデルはすでにチェーンにあります",
    ),
    ("Writing", "書き込み"),
    (
        "The first model you add becomes the main one",
        "最初に追加したモデルがメインになります",
    ),
    (
        "A new model goes to the end of the chain",
        "新しいモデルはチェーンの末尾に入ります",
    ),
    ("Kind", "種類"),
    ("Model", "モデル"),
    ("Effort", "推論強度"),
    ("Calls per hour", "1時間あたりの呼び出し回数"),
    ("no limit", "上限なし"),
    ("Add a model", "モデルを追加"),
    // Changing a model where it stands
    ("Change the model", "モデルを変更"),
    ("Its options were set by hand in the config file. Change it there", "オプションは設定ファイルで手動設定されています。そちらで変更してください"),
    ("Save", "保存"),
    ("Not saved. A model name is letters, digits and . _ - : /", "保存されませんでした。モデル名は英字、数字、. _ - : / です"),
    ("Not saved. Effort is one short word, like think or high", "保存されませんでした。強度は think や high のような短い1語です"),
    ("Not saved. Calls per hour is a number, or empty for no limit", "保存されませんでした。1時間あたりの呼び出し回数は数値、制限なしなら空欄です"),
    ("Not saved. This model is already in the chain", "保存されませんでした。このモデルはすでにチェーンにあります"),
    // Keys
    (
        "Saved. A hook started by an agent can use it",
        "保存しました。エージェントが起動したフックから使えます",
    ),
    (
        "Only in the environment of this page\u{2019}s program. A hook started by an agent does not see that: save it here too",
        "このページのプログラムの環境にのみあります。エージェントが起動したフックからは見えないため、ここにも保存してください",
    ),
    (
        "Missing. Events wait in the queue and no records are written from them",
        "キーがありません。イベントはキューで待機し、記録は作られません",
    ),
    (
        "Paste a new key to replace it",
        "新しいキーを貼り付けると置き換えられます",
    ),
    ("Paste the key", "キーを貼り付け"),
    ("{label} key", "{label} のキー"),
    (
        "The provider took it ({ms} ms). Saved",
        "プロバイダーが受け付けました（{ms} ms）。保存しました",
    ),
    ("the provider did not take it", "プロバイダーに受け付けられませんでした"),
    ("Not saved. {why}", "保存できませんでした。{why}"),
    ("Hide", "隠す"),
    ("Show", "表示"),
    ("Trying it\u{2026}", "テスト中\u{2026}"),
    ("Save and test", "保存してテスト"),
    ("[ KEYS ]", "[ キー ]"),
    (
        "The models above need these to answer",
        "上のモデルが応答するにはこれらが必要です",
    ),
    (
        "A key is tried with one real request first and kept only if the provider takes it. It is stored in a file only you can read and is never shown again",
        "キーは最初に実際のリクエストで試され、プロバイダーが受け付けた場合にだけ保存されます。あなただけが読めるファイルに保管され、二度と表示されません",
    ),
    // Machines
    ("Only this one so far", "今のところこのマシンだけ"),
    (
        "Two have written into this space",
        "2台のマシンがこのスペースに書き込んでいます",
    ),
    ("Three are paired", "3台がペアリング済み"),
    ("{n} are paired", "{n} 台がペアリング済み"),
    (
        "A second machine continues the sessions started here. It is added with one string, shown once",
        "2台目のマシンで、ここで始めたセッションを続けられます。1回だけ表示される文字列ひとつで追加できます",
    ),
    (
        "Removing a machine makes a new key for the space. Every other machine has to be paired again, and what the removed machine already holds cannot be taken back",
        "マシンを削除すると、スペースの新しいキーが作られます。他のすべてのマシンをペアリングし直す必要があり、削除したマシンがすでに持っている内容は取り戻せません",
    ),
    ("No other machine yet", "他のマシンはまだありません"),
    (
        "Add one to pick up on it what a session did here",
        "マシンを追加すると、ここでのセッションの続きをそのマシンで再開できます",
    ),
    (
        "The store is connected, so pairing takes one string",
        "ストレージが接続されているため、ペアリングは文字列ひとつで済みます",
    ),
    (
        "It needs a connected store first",
        "先にストレージを接続する必要があります",
    ),
    ("Add a machine", "マシンを追加"),
    ("Machines", "マシン"),
    ("Close", "閉じる"),
    (
        "This string is the key to the whole space. Anyone who has it can read this memory. Move it through your password manager, not a chat",
        "この文字列はスペース全体のキーです。持っている人は誰でもこのメモリを読めます。チャットではなく、パスワードマネージャー経由で渡してください",
    ),
    ("Reveal", "表示"),
    ("Reveal the string first", "先に文字列を表示してください"),
    ("Copied", "コピーしました"),
    ("Copy", "コピー"),
    ("Hidden again in {n} s", "{n} 秒後に再び隠れます"),
    (
        "Hidden. It is shown for {n} seconds at a time",
        "非表示です。一度に {n} 秒間だけ表示されます",
    ),
    ("[ ON THE NEW MACHINE ]", "[ 新しいマシンで ]"),
    ("Run", "実行："),
    (
        ", paste the string, and wait for the first sync",
        "。文字列を貼り付けて、最初の同期を待ちます",
    ),
    (
        "Pairing needs a connected store. This space has none yet, so there is no string to show",
        "ペアリングには接続済みのストレージが必要です。このスペースにはまだないため、表示できる文字列がありません",
    ),
    ("This machine", "このマシン"),
    ("Machine {id}", "マシン {id}"),
    (
        "{n} record written here|{n} records written here",
        "ここで書かれた記録：{n} 件",
    ),
    ("Nothing written there yet", "向こうではまだ何も書かれていません"),
    (
        "{n} record written there|{n} records written there",
        "向こうで書かれた記録：{n} 件",
    ),
    ("Last record written {time}", "最後の記録の書き込み：{time}"),
    (
        "{n} pack received from it|{n} packs received from it",
        "受信したパック：{n} 個",
    ),
    ("Rename", "名前を変更"),
    (
        "Every machine reports its own resources. They arrive with sync",
        "各マシンが自分のリソースを報告します。報告は同期とともに届きます",
    ),
    ("not built yet", "未実装"),
    (
        "Never synced, no store is connected",
        "未同期です（ストレージが接続されていません）",
    ),
    ("Synced {when}", "同期：{when}"),
    ("Not synced yet", "まだ同期されていません"),
    ("under 0.1 MB", "0.1 MB 未満"),
    (
        "Up for {n} day. It should close after 30 minutes unused|Up for {n} days. It should close after 30 minutes unused",
        "{n} 日間稼働中。30分使われなければ自動的に終了するはずです",
    ),
    (
        "Up for {n} hour. It should close after 30 minutes unused|Up for {n} hours. It should close after 30 minutes unused",
        "{n} 時間稼働中。30分使われなければ自動的に終了するはずです",
    ),
    (
        "Up for {n} minute. It should close after 30 minutes unused|Up for {n} minutes. It should close after 30 minutes unused",
        "{n} 分間稼働中。30分使われなければ自動的に終了するはずです",
    ),
    (
        "Closes itself after 30 minutes unused",
        "30分使われないと自動的に終了します",
    ),
    ("No agent session is open", "開いているエージェントのセッションはありません"),
    ("about {n} MB", "約 {n} MB"),
    ("under 1 MB", "1 MB 未満"),
    ("{a} to {b} MB", "{a}〜{b} MB"),
    ("{n} open, {size} each", "{n} 件オープン、各 {size}"),
    (
        "Not running. A few seconds at a time",
        "停止中です。動くのは一度に数秒だけです",
    ),
    ("Compressing a session right now", "セッションを圧縮中です"),
    ("This page", "このページ"),
    ("Agent sessions", "エージェントのセッション"),
    ("Background work", "バックグラウンド処理"),
    ("Search index", "検索インデックス"),
    ("Log of records", "記録のログ"),
    ("State", "状態"),
    ("Queue of events", "イベントのキュー"),
    (
        "{in} tokens in, {out} out",
        "入力 {in} トークン、出力 {out} トークン",
    ),
    ("Memory now", "現在のメモリ"),
    ("On disk", "ディスク使用量"),
    (
        "The program itself is {size}",
        "プログラム本体は {size} です",
    ),
    ("Records today", "今日の記録"),
    ("Model calls", "モデルの呼び出し"),
    ("Models and cost →", "モデルとコスト →"),
    (
        "The search index is far larger than the log it covers. Rebuilding it brings it back to about one and a half times the log",
        "検索インデックスが、対象のログよりかなり大きくなっています。再構築すると、ログの約1.5倍に戻ります",
    ),
    ("Rebuilding…", "再構築中…"),
    ("Rebuild the index", "インデックスを再構築"),
    (
        "Capture runs as a hook for about 10 ms per event, so it never shows in memory",
        "取り込みはフックとして動き、1イベントあたり約10 msなので、メモリ上には現れません",
    ),
    // Models: a model that is not signed in or whose key was refused
    (
        "Sign-in needed",
        "サインインが必要",
    ),
    (
        "Key rejected",
        "キーが拒否されました",
    ),
    (
        "The Claude Code token Quipu uses was refused, so this model won’t answer. Make a new one in a terminal and paste it below",
        "Quipuが使うClaude Codeのトークンが拒否されたため、このモデルは応答しません。ターミナルで新しいトークンを作り、下に貼り付けてください",
    ),
    (
        "{agent} on this computer isn’t signed in, so this model won’t answer. Sign in from a terminal, then press Probe",
        "このコンピューターの{agent}はサインインしていないため、このモデルは応答しません。ターミナルからサインインし、「テスト」を押してください",
    ),
    (
        "{provider} rejected the key. Paste a new one and the model is checked again",
        "{provider}がキーを拒否しました。新しいキーを貼り付けると、モデルをもう一度確認します",
    ),
    (
        "seen {time}",
        "{time}に確認",
    ),
    (
        "Replace key",
        "キーを置き換える",
    ),
    (
        "Opens the key field below. The old key is never shown",
        "下のキー欄を開きます。古いキーは表示されません",
    ),
    (
        "Until then, records are kept without a second look",
        "それまで、記録はセカンドオピニオンなしで保存されます",
    ),
    (
        "Refused, seen {time}. Models that use it don’t answer until you paste a new one",
        "拒否されました（{time}に確認）。使っているモデルは、新しいものを貼り付けるまで応答しません",
    ),
    (
        "Rejected by {provider}, seen {time}. Models that use it don’t answer until you paste a new one",
        "{provider}に拒否されました（{time}に確認）。使っているモデルは、新しいキーを貼り付けるまで応答しません",
    ),
    (
        "Paste the new key",
        "新しいキーを貼り付け",
    ),
    (
        "the main model",
        "メインモデル",
    ),
    (
        "Its Claude Code token was refused, so {which} won’t answer",
        "Claude Codeのトークンが拒否されたため、{which}は応答しません",
    ),
    (
        "{agent} on this computer isn’t signed in, so {which} won’t answer",
        "このコンピューターの{agent}はサインインしていないため、{which}は応答しません",
    ),
    (
        "{provider} rejected the key, so {which} won’t answer",
        "{provider}がキーを拒否したため、{which}は応答しません",
    ),
    // Models: a spent limit and a failed call
    (
        "Weekly limit used up",
        "週間上限に到達",
    ),
    (
        "Monthly limit used up",
        "月間上限に到達",
    ),
    (
        "Daily limit used up",
        "1日の上限に到達",
    ),
    (
        "5-hour limit used up",
        "5時間の上限に到達",
    ),
    (
        "Usage limit used up",
        "利用上限に到達",
    ),
    (
        "Error {code}",
        "エラー {code}",
    ),
    (
        "Checked, still over the limit",
        "確認済み、まだ上限に達しています",
    ),
    (
        "Resets in",
        "リセットまで",
    ),
    (
        "{d} d {h} h",
        "{d} 日 {h} 時間",
    ),
    (
        "{provider} takes requests again on {when}. Until then Quipu skips this model and goes to the next one",
        "{provider}は{when}にリクエストの受付を再開します。それまでQuipuはこのモデルを飛ばして次へ進みます",
    ),
    (
        "{provider} takes requests again on {when}. Until then Quipu skips this model",
        "{provider}は{when}にリクエストの受付を再開します。それまでQuipuはこのモデルを飛ばします",
    ),
    (
        "To use it sooner, let {provider} charge your balance, then press Probe",
        "すぐに使うには、{provider}に残高からの支払いを許可してから「テスト」を押してください",
    ),
    (
        "{provider} did not say when its limit resets. Quipu tries this model again at {time}",
        "{provider}は上限がリセットされる時刻を示していません。Quipuは{time}にこのモデルを再試行します",
    ),
    (
        "{provider} answered with an error. Quipu tries this model again at {time}",
        "{provider}がエラーを返しました。Quipuは{time}にこのモデルを再試行します",
    ),
    (
        "No answer from {provider}. Quipu tries this model again at {time}",
        "{provider}から応答がありません。Quipuは{time}にこのモデルを再試行します",
    ),
    (
        "The check failed. This is what came back",
        "確認に失敗しました。返ってきた内容は次のとおりです",
    ),
    (
        "Turn on Use balance",
        "Use balance を有効にする",
    ),
    (
        "Show the provider’s answer",
        "プロバイダーの応答を表示",
    ),
    (
        "Hide the provider’s answer",
        "プロバイダーの応答を隠す",
    ),
];
