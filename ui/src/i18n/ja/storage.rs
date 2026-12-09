//! Japanese. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    // The title and the three boxes
    ("Storage and sync", "ストレージと同期"),
    (
        "The store of a work space must be a work store. This page cannot check that, so check it yourself",
        "仕事用スペースのストレージは、仕事用のものでなければなりません。このページでは確認できないため、ご自身で確認してください",
    ),
    ("This machine", "このマシン"),
    (
        "{n} record|{n} records",
        "{n} 件の記録",
    ),
    (
        "sealed here before leaving",
        "送信前にここで暗号化して封をします",
    ),
    ("Store", "ストレージ"),
    (
        "nothing leaves this machine",
        "このマシンの外には何も出ません",
    ),
    ("Other machines", "他のマシン"),
    ("Not reachable", "接続できません"),
    ("{n} paired", "{n} 台がペアリング済み"),
    ("Ready to pair", "ペアリング可能"),
    ("needs a store first", "先にストレージが必要です"),
    ("none paired yet", "ペアリング済みのマシンはありません"),
    (
        "The store only ever holds sealed packs it cannot read",
        "ストレージに置かれるのは、中身を読めない封印済みのパックだけです",
    ),
    (
        "Your other machines read and write the same memory through a store. Everything is sealed on this machine before it leaves",
        "他のマシンは、ストレージを介して同じメモリを読み書きします。すべての内容は、このマシンを出る前に封印されます",
    ),
    // State of the store
    (
        "The keys are no longer accepted",
        "キーが受け付けられなくなりました",
    ),
    ("The folder is gone", "フォルダーがなくなりました"),
    ("The bucket is gone", "バケットがなくなりました"),
    (
        "No network. Local work continues",
        "ネットワークに接続できません。ローカルでの作業は続けられます",
    ),
    ("The last cycle failed", "直前のサイクルが失敗しました"),
    ("No store", "ストレージなし"),
    (
        "Connected, first upload running",
        "接続済み、最初のアップロード中",
    ),
    ("Connected and in sync", "接続済み、同期済み"),
    ("None yet", "まだありません"),
    ("Folder", "フォルダー"),
    // Choosing a store
    ("Kind of store", "ストレージの種類"),
    ("Bucket", "バケット"),
    ("recommended", "おすすめ"),
    (
        "An S3-compatible bucket at any provider. Nothing to keep running",
        "任意のプロバイダーの S3 互換バケットです。常時稼働させるものはありません",
    ),
    (
        "A path both machines already see, such as a synced drive",
        "同期ドライブなど、両方のマシンからすでに見えるパスです",
    ),
    ("Quipu server", "Quipu サーバー"),
    ("later", "近日対応"),
    (
        "A small program on a host of yours. Not available yet",
        "お持ちのホストで動かす小さなプログラムです。まだ利用できません",
    ),
    // The bucket card
    ("Where is the bucket?", "バケットはどこにありますか？"),
    ("Provider", "プロバイダー"),
    ("Other S3-compatible", "その他の S3 互換"),
    ("Other", "その他"),
    ("What it costs", "料金"),
    (
        "Nothing, most likely. This space is {size}, and a year of use stays inside the free allowance",
        "おそらく無料です。このスペースは {size} で、1年使っても無料枠に収まります",
    ),
    ("What the provider sees", "プロバイダーから見えるもの"),
    ("File names like ", "次のようなファイル名："),
    (
        ", sizes and times. Never a word of text",
        "、サイズ、時刻。テキストの中身は一切見えません",
    ),
    ("One piece of advice", "ひとつアドバイス"),
    (
        "Make a key for this bucket only, not one for the whole account",
        "アカウント全体ではなく、このバケット専用のキーを作成してください",
    ),
    ("Do this at {provider}", "{provider} での手順"),
    ("Open R2", "R2 を開く"),
    ("API tokens", "API トークン"),
    ("Open buckets", "バケットを開く"),
    ("Application keys", "アプリケーションキー"),
    ("Open S3", "S3 を開く"),
    ("Open IAM", "IAM を開く"),
    ("Then paste here", "そのあと、ここに貼り付けます"),
    (
        "Button names are to be checked against the provider's pages and dated here before release",
        "ボタン名はリリース前にプロバイダーのページと照合し、確認日をここに記載します",
    ),
    (
        "checked once more, then connected",
        "もう一度確認してから接続します",
    ),
    // Instructions: Cloudflare R2
    (
        "In the Cloudflare dashboard open **R2 Object Storage** and press **Create bucket**. Any name works.",
        "Cloudflare のダッシュボードで **R2 Object Storage** を開き、**Create bucket** を押します。名前は何でも構いません。",
    ),
    (
        "On the same page copy the **Account ID**.",
        "同じページで **Account ID** をコピーします。",
    ),
    (
        "Open **Manage API tokens**, press **Create API token**, choose **Object Read & Write** and limit it to this one bucket.",
        "**Manage API tokens** を開き、**Create API token** を押して **Object Read & Write** を選び、このバケットだけに限定します。",
    ),
    (
        "Cloudflare shows an **Access Key ID** and a **Secret Access Key** once. Paste both before closing that page.",
        "Cloudflare は **Access Key ID** と **Secret Access Key** を一度だけ表示します。ページを閉じる前に両方を貼り付けてください。",
    ),
    ("Token created", "トークンを作成しました"),
    // Instructions: Backblaze B2
    (
        "In Backblaze open **Buckets** and press **Create a Bucket**. Set the files to **Private**.",
        "Backblaze で **Buckets** を開き、**Create a Bucket** を押します。ファイルは **Private** に設定します。",
    ),
    (
        "The bucket card shows its **Endpoint**. Copy it. The region is the part after s3.",
        "バケットのカードに **Endpoint** が表示されます。コピーしてください。リージョンは s3. の後ろの部分です。",
    ),
    ("Bucket card", "バケットのカード"),
    (
        "Open **Application Keys** and press **Add a New Application Key**. Allow this bucket only, with **Read and Write**.",
        "**Application Keys** を開き、**Add a New Application Key** を押します。このバケットだけを対象に、**Read and Write** を許可します。",
    ),
    (
        "**keyID** is the access key ID. **applicationKey** is the secret, shown once.",
        "**keyID** がアクセスキー ID です。**applicationKey** がシークレットで、一度だけ表示されます。",
    ),
    ("Key created", "キーを作成しました"),
    // Instructions: Amazon S3
    (
        "In the S3 console press **Create bucket**. Leave **Block all public access** on, and note the region.",
        "S3 コンソールで **Create bucket** を押します。**Block all public access** はオンのままにして、リージョンを控えておきます。",
    ),
    (
        "In IAM create a user and attach this policy. It allows this one bucket and nothing else.",
        "IAM でユーザーを作成し、このポリシーをアタッチします。このバケットだけを許可し、他には何も許可しません。",
    ),
    (
        "For that user press **Create access key**. Copy the **Access key** and the **Secret access key**.",
        "そのユーザーで **Create access key** を押し、**Access key** と **Secret access key** をコピーします。",
    ),
    // Instructions: another provider
    (
        "Make a private bucket and note the address the service gives for S3 access.",
        "非公開のバケットを作成し、サービスが S3 アクセス用に示すアドレスを控えておきます。",
    ),
    (
        "Make a key that can list the bucket and read, write and delete its objects. In S3 terms that is this policy.",
        "バケットの一覧表示と、オブジェクトの読み取り・書き込み・削除ができるキーを作成します。S3 の用語では、次のポリシーに当たります。",
    ),
    (
        "Paste the ID of the key and its secret.",
        "キーの ID とシークレットを貼り付けます。",
    ),
    ("Copied", "コピーしました"),
    ("Copy the policy", "ポリシーをコピー"),
    ("Hide the prefix", "プレフィックスを隠す"),
    (
        "Sharing the bucket with other things? Add a prefix",
        "バケットを他の用途と共用していますか？ プレフィックスを追加してください",
    ),
    (
        "Nothing to paste for this step",
        "この手順で貼り付けるものはありません",
    ),
    // The fields
    ("Account ID", "アカウント ID"),
    ("32 letters and digits", "英数字32文字"),
    ("The endpoint is built from it", "エンドポイントはこれから作られます"),
    ("Endpoint", "エンドポイント"),
    (
        "The address of the service, starting with https://",
        "サービスのアドレス。https:// で始まります",
    ),
    ("Region", "リージョン"),
    ("As the provider writes it", "プロバイダーの表記どおりに入力"),
    ("Bucket name", "バケット名"),
    (
        "Exactly as the provider shows it",
        "プロバイダーの表示どおりに入力",
    ),
    ("Prefix", "プレフィックス"),
    ("optional", "任意"),
    (
        "Only for a bucket shared with other things",
        "他の用途と共用しているバケットの場合のみ",
    ),
    ("Access key ID", "アクセスキー ID"),
    (
        "Backblaze calls it keyID",
        "Backblaze では keyID と呼ばれます",
    ),
    (
        "Not secret. Shown later with all but four characters hidden",
        "機密ではありません。以降は4文字だけを表示し、残りは隠します",
    ),
    ("Secret access key", "シークレットアクセスキー"),
    (
        "Backblaze calls it applicationKey",
        "Backblaze では applicationKey と呼ばれます",
    ),
    (
        "Kept in a file only you can read. Never shown again, never filled back in",
        "あなただけが読めるファイルに保管されます。再表示や自動入力はされません",
    ),
    ("No spaces", "スペースは使えません"),
    (
        "An endpoint starts with https://",
        "エンドポイントは https:// で始まります",
    ),
    (
        "A bucket name has no slash or space",
        "バケット名にスラッシュやスペースは使えません",
    ),
    (
        "An account ID is letters and digits only",
        "アカウント ID は英数字のみです",
    ),
    ("Hide", "隠す"),
    ("Show", "表示"),
    // The check
    ("Folder is there", "フォルダーあり"),
    ("Address answers", "アドレスが応答"),
    ("May be used", "使用可能"),
    ("Keys accepted", "キーが受理された"),
    (
        "Write, read, list, delete",
        "書き込み、読み取り、一覧、削除",
    ),
    ("Holds this space", "このスペースあり"),
    ("Holds other files", "他のファイルあり"),
    ("Empty", "空"),
    ("What it holds", "中身"),
    ("The folder is there", "フォルダーがあります"),
    ("The address answers", "アドレスが応答しています"),
    (
        "This machine may use it",
        "このマシンから使用できます",
    ),
    ("The keys are accepted", "キーが受け付けられました"),
    (
        "Can write a file, read it back, list and delete it",
        "ファイルを書き込み、読み戻し、一覧表示し、削除できます",
    ),
    (
        "Can write an object, read it back, list and delete it",
        "オブジェクトを書き込み、読み戻し、一覧表示し、削除できます",
    ),
    ("What the folder holds", "フォルダーの中身"),
    ("What the bucket holds", "バケットの中身"),
    (
        "Holds this space already: found {machines} {machine_word}, {packs} {pack_word}",
        "すでにこのスペースがあります：{machines} {machine_word}、{packs} {pack_word}を確認",
    ),
    ("machine|machines", "台のマシン"),
    ("pack|packs", "個のパック"),
    (
        "Holds files that are not Quipu’s",
        "Quipu のものではないファイルがあります",
    ),
    ("The folder is empty", "フォルダーは空です"),
    ("The bucket is empty", "バケットは空です"),
    (
        "Quipu writes only under its own prefix and never touches the rest",
        "Quipu は自分のプレフィックスの下にだけ書き込み、それ以外には触れません",
    ),
    (
        "Tick the box below to connect anyway",
        "それでも接続する場合は、下のチェックボックスをオンにしてください",
    ),
    (
        "The store holds another space",
        "このストレージには別のスペースがあります",
    ),
    (
        "The check stopped before it finished",
        "確認が完了する前に中断しました",
    ),
    (
        "Usual cause: a typo in the address, or this machine is offline",
        "よくある原因：アドレスの打ち間違い、またはこのマシンがオフライン",
    ),
    (
        "Usual cause: the ID and the secret come from two different keys, the secret was cut when pasted, or the key was deleted at the provider",
        "よくある原因：ID とシークレットが別々のキーのものである、貼り付け時にシークレットが途切れた、またはプロバイダー側でキーが削除された",
    ),
    (
        "It was deleted or renamed at the provider. Nothing is lost here: connect a new bucket and everything is uploaded again",
        "プロバイダー側で削除または名前変更されました。こちらでは何も失われていません。新しいバケットを接続すれば、すべて再アップロードされます",
    ),
    ("Check again", "再確認"),
    ("Check the bucket", "バケットを確認"),
    ("Connecting", "接続中"),
    ("Connect", "接続"),
    (
        "Connect anyway. Quipu keeps to its own prefix",
        "それでも接続する。Quipu は自分のプレフィックスだけを使います",
    ),
    (
        "Ready. About {size} will be uploaded. You can close the page meanwhile",
        "準備完了。約 {size} をアップロードします。その間、このページは閉じて構いません",
    ),
    (
        "Connecting. The bucket is checked once more, then the upload starts and carries on with this page closed",
        "接続中です。バケットをもう一度確認してからアップロードを始めます。ページを閉じても続行されます",
    ),
    (
        "Fill in the fields above. The check then reads and writes one small test object",
        "上の項目を入力してください。そのあと、小さなテスト用オブジェクトを1つ書き込んで読み取り、確認します",
    ),
    (
        "The check reads and writes one small test object, then deletes it",
        "確認では、小さなテスト用オブジェクトを1つ書き込んで読み取り、そのあと削除します",
    ),
    (
        "Fix it above, then check again",
        "上で修正してから、もう一度確認してください",
    ),
    ("Checking", "確認中"),
    (
        "Tick the box to go on",
        "続けるにはチェックボックスをオンにしてください",
    ),
    (
        "This bucket already holds this space. Only what it lacks is uploaded",
        "このバケットにはすでにこのスペースがあります。足りない分だけをアップロードします",
    ),
    // The folder card
    ("A path both machines see", "両方のマシンから見えるパス"),
    (
        "Quipu writes sealed packs into this folder. Whatever syncs the folder never sees readable text",
        "Quipu は封印済みのパックをこのフォルダーに書き込みます。フォルダーを同期するものには、読めるテキストは一切見えません",
    ),
    // A connected store
    ("Last cycle", "直前のサイクル"),
    ("Running now", "実行中"),
    ("Failed", "失敗"),
    ("no good one yet", "成功したものはまだありません"),
    ("last good one {when}", "最後の成功：{when}"),
    ("Not yet", "まだ実行されていません"),
    ("Used", "使用量"),
    (
        "{n} log file of this machine sent|{n} log files of this machine sent",
        "このマシンのログファイルを {n} 件送信済み",
    ),
    ("no prefix", "プレフィックスなし"),
    ("prefix {prefix}", "プレフィックス {prefix}"),
    (
        "the secret is never shown",
        "シークレットは表示されません",
    ),
    (
        "{n} object|{n} objects",
        "{n} 個のオブジェクト",
    ),
    ("not counted for a bucket", "バケットでは集計しません"),
    ("Last error", "最後のエラー"),
    ("Keys refused", "キーが拒否されました"),
    ("Bucket not found", "バケットが見つかりません"),
    ("No network", "ネットワークなし"),
    ("None", "なし"),
    (
        "The bucket stopped accepting these keys. They were probably deleted or replaced at the provider. Nothing has been exchanged since",
        "バケットがこれらのキーを受け付けなくなりました。プロバイダー側で削除または差し替えられた可能性があります。それ以降、やり取りは行われていません",
    ),
    (
        "There is no folder at {address} any more. Everything is still on this machine and can be uploaded to a new one",
        "{address} にフォルダーはもうありません。内容はすべてこのマシンに残っており、新しいフォルダーにアップロードできます",
    ),
    (
        "There is no bucket named {address} any more. Everything is still on this machine and can be uploaded to a new one",
        "{address} という名前のバケットはもうありません。内容はすべてこのマシンに残っており、新しいバケットにアップロードできます",
    ),
    (
        "This machine is offline. Nothing is lost. The next cycle runs when the network is back",
        "このマシンはオフラインです。何も失われていません。ネットワークが戻ると次のサイクルが実行されます",
    ),
    ("Replace keys", "キーを交換"),
    ("Try again", "再試行"),
    ("First upload", "最初のアップロード"),
    (
        "{sent} of {own} log files",
        "ログファイル {sent} / {own} 件",
    ),
    (
        "Nothing is deleted, in the folder or here. Machines stop exchanging. Pairing strings already given out stop working for new machines",
        "フォルダー側にもこちら側にも、削除されるものはありません。マシン間のやり取りは止まります。すでに発行したペアリング文字列は、新しいマシンでは使えなくなります",
    ),
    (
        "Nothing is deleted, in the bucket or here. Machines stop exchanging. Pairing strings already given out stop working for new machines",
        "バケット側にもこちら側にも、削除されるものはありません。マシン間のやり取りは止まります。すでに発行したペアリング文字列は、新しいマシンでは使えなくなります",
    ),
    ("Disconnect", "切断"),
    ("Cancel", "キャンセル"),
    ("Add your other machine", "もう1台のマシンを追加"),
    ("Rotate the key", "キーをローテーション"),
    // Replacing the keys
    ("Check and replace", "確認して交換"),
    (
        ". The old keys stay in use",
        "。古いキーは引き続き使われます",
    ),
    (
        "The new keys are checked first. The old ones stay in use until the check passes. The secret is never shown again",
        "新しいキーはまず確認されます。確認に通るまでは古いキーが使われ続けます。シークレットが再び表示されることはありません",
    ),
    (
        "The check of the new keys did not pass",
        "新しいキーの確認に通りませんでした",
    ),
    // Rotating the key of the space
    ("The key was not rotated", "キーはローテーションされませんでした"),
    (
        "A sync is running. Try again in a moment",
        "同期の実行中です。しばらくしてからもう一度お試しください",
    ),
    (
        "That is not the name of this space",
        "このスペースの名前ではありません",
    ),
    (
        "Done. {written} packs written under the new key, {deleted} of the old key deleted. The other machines are cut off until they take this string",
        "完了しました。新しいキーで {written} 個のパックを書き込み、古いキーのパック {deleted} 個を削除しました。他のマシンは、この文字列を取り込むまで同期できません",
    ),
    (
        "Rotate the key of this space",
        "このスペースのキーをローテーション",
    ),
    (
        "For a leaked pairing string or a lost machine. A new key is made and everything is written again under it. The packs of the old key are deleted from the store. Every other machine stops syncing until it takes the new pairing string. What was already copied cannot be taken back",
        "ペアリング文字列が漏えいした場合や、マシンを紛失した場合に使います。新しいキーを作り、すべてをそのキーで書き直します。古いキーのパックはストレージから削除されます。他のすべてのマシンは、新しいペアリング文字列を取り込むまで同期を停止します。すでにコピーされた内容は取り戻せません",
    ),
    (
        "Type {space} to confirm",
        "確認のため {space} と入力してください",
    ),
    (
        "Type the space name to confirm",
        "確認のため、スペース名を入力してください",
    ),
    ("Rotate", "ローテーション"),
    (
        "Writing everything again under the new key…",
        "新しいキーですべてを書き直しています…",
    ),
    ("Reveal", "表示"),
    ("Reveal the string first", "先に文字列を表示してください"),
    ("Copy", "コピー"),
    ("Hidden again in {n} s", "{n} 秒後に再び隠れます"),
    (
        "Hidden. It is shown for {n} seconds at a time",
        "非表示です。一度に {n} 秒間だけ表示されます",
    ),
    (
        ". This string is the key to the whole space: move it through your password manager, not a chat",
        "。この文字列はスペース全体のキーです。チャットではなく、パスワードマネージャー経由で渡してください",
    ),
    ("Close", "閉じる"),
];
