<h1 align="center">
  <img src="assets/logo.svg" alt="Quipu のロゴ" width="64" valign="middle"> Quipu
</h1>

<p align="center">
  <img alt="macOS と Windows" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows-d97706?style=flat-square&labelColor=1c1917">
  <img alt="Rust 1.100 で記述" src="https://img.shields.io/badge/Rust-1.100-d97706?style=flat-square&logo=rust&logoColor=white&labelColor=1c1917">
  <img alt="ライセンス：MIT または Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-d97706?style=flat-square&labelColor=1c1917">
  <a href="DEPENDENCIES.md"><img alt="メモリのコアは依存ゼロ" src="https://img.shields.io/badge/dependencies-0-d97706?style=flat-square&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/actions/workflows/ci.yml"><img alt="CI の状態" src="https://img.shields.io/github/actions/workflow/status/limeflash/quipu/ci.yml?style=flat-square&label=CI&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases/latest"><img alt="最新リリース" src="https://img.shields.io/github/v/release/limeflash/quipu?style=flat-square&label=release&color=d97706&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases"><img alt="全リリースのダウンロード数" src="https://img.shields.io/github/downloads/limeflash/quipu/total?style=flat-square&color=d97706&labelColor=1c1917"></a>
</p>

<p align="center">
  <sub><a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh.md">简体中文</a> · 日本語 · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.fa.md">فارسی</a></sub>
</p>

<h2 align="center">自分で書き込まれる、コーディングエージェントのためのメモリ。</h2>

<p align="center">
  Quipu は Claude Code、Codex、OpenCode、Mistral Vibe の作業を記録し、検索できる少数の記録にまとめて、次のセッションで、どのマシンからでも返してくれます。標準ライブラリだけで書かれた Rust の単一バイナリで、クレートも、サーバーも、デーモンもありません。機密情報はディスクに届く前に取り除かれ、仕事と個人のデータが混ざることもありません。
</p>

<h3 align="center"><a href="https://github.com/limeflash/quipu/releases"><ins>Quipu をダウンロード</ins></a> &nbsp;·&nbsp; <a href="#install"><ins>インストール</ins></a> &nbsp;·&nbsp; <a href="#features"><ins>機能を見る →</ins></a></h3>

<p align="center">
  <picture>
    <img src="docs/screenshots/overview.webp" width="960" alt="Quipu のローカル Web 画面の「概要」ページ：回答を待つ2件の許可、プロジェクトごとの記録のドットマップ、今週エージェントがメモリを使った頻度">
  </picture>
</p>

<p align="center"><sub>このページの画像はすべてデモ用スペース（<a href="scripts/readme-shots.py">scripts/readme-shots.py</a>）から作ったものです。</sub></p>

> *quipu*（キープ）は、インカの人々が結び目のある縄で残した記録のことです。文字を使わずに保たれる記憶です。

<a id="features"></a>

## 機能

<table>
<tr>
<td width="50%" valign="middle">

### 自分で書き込まれる

エージェントのフックが、すべてのプロンプト、ツール呼び出し、ターンの終わりを Quipu に渡します。バックグラウンドの drain がそれをあなたが選んだモデルに渡し、モデルが少数の記録を書きます。決定事項、バグの原因、設定、要約などです。保存を忘れないようにする必要はありません。

[ソース →](src/drain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/records.webp" width="100%" alt="「記録」ページ：記録の一覧。それぞれに、決定・バグ・設定などの種類、タイトル、プロジェクトが表示されている"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 作業の邪魔をしない取り込み

フックは機密情報を取り除き、ローカルのスプールにファイルを1つ書いて、数ミリ秒で終了します。ネットワークには一切触れないので、モデルが遅くても回線が切れていても、エージェントが待たされることはありません。

[ソース →](src/hook.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/sessions.webp" width="100%" alt="「セッション」ページ：1週間を日と時間で表したヒートマップと、その下のセッション一覧"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### どうやって見つけたかを教えてくれる検索

新しいセッションは短いメモリブロックから始まり、その後はエージェントが MCP ツールで検索します。検索は段階を順に下りていき（完全一致の ID、すべての語、いずれかの語、トライグラム）、各ヒットに、それを見つけた段階のラベルを付けます。

[ソース →](src/search.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/search.webp" width="100%" alt="検索結果：各結果に、記録のプレビューと、どのように見つかったかを示すラベルが表示されている"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### どのマシンでも同じメモリ

記録は、封印されたパックとして、S3 互換のバケットや共有フォルダーを通じて運ばれます。OS 自身の暗号機能でエンドツーエンドに暗号化されるため、ストレージには暗号文しか置かれません。2台目のマシンは、ペアリング文字列ひとつで参加できます。

[ソース →](src/sync.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/machines.webp" width="100%" alt="「マシン」ページ：同じスペースの2台のマシン。1台は macOS、もう1台は Windows と表示されている"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### エージェントごとにワンクリック

`quipu ui` を実行すると、メモリを閲覧・管理するローカルページが開きます。設定で、Claude Code、Codex、OpenCode、Mistral Vibe、Google Antigravity のそれぞれについて「インストール」を押すだけです。フック、MCP サーバー、エージェントの指示ファイルへの一段落が追加され、元の内容はバックアップされます。

[ソース →](src/agents.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/settings.webp" width="100%" alt="設定の「エージェント」セクション：Claude Code、Codex、OpenCode、Mistral Vibe、Antigravity の5行があり、それぞれに「インストール」ボタンがある"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 誰が書くかは、あなたが決める

標準ではモデルが書きます。決定事項、教訓、修正、要約です。会話だけを残して、モデルを一切呼ばないこともできます。どの選択肢にも、同じ作業から何が残るのか、費用がいくらかかるのかが表示されます。

[ソース →](src/writer.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/writing.webp" width="100%" alt="設定の「書き込み」セクション：「モデル」「会話と検索語」「会話とエージェント自身のメモ」「会話のみ」の4つのタイルと、残される内容の例"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 許可は、あなたの「はい」を待つ

一度言っただけの「そのまま main にプッシュして」は、ずっと有効なルールではありません。継続的な許可のように聞こえるものは別に保管され、どのエージェントにも見えず、あなたが許可して初めて効力を持ちます。

[ソース →](src/permission.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/permissions.webp" width="100%" alt="「許可」カード：まだ有効でない許可が2件。それぞれに本人の言葉、有効になる範囲、「許可しない」と「許可」のボタンがある"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 上限つきのモデルチェーン

モデルは、どれかが応答するまで上から順に試されます。モデルごとに1時間と1日あたりの呼び出し上限を設定でき、どれだけ使ったかがページに表示されます。

[ソース →](src/chain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/models.webp" width="100%" alt="「モデルとコスト」ページ：メインのモデルと、呼び出し上限つきの予備モデル、日ごとの呼び出し回数"></picture>
</td>
</tr>
</table>

そのほか：

- **上書きではなく履歴。** 記録にはバージョンがあります。`quipu history` で全バージョンを一覧し、`quipu restore` で1つを戻し、`quipu forget` で記録をすべてのマシンのあらゆる回答から外します（本文は履歴に残ります）。`quipu erase` は本文そのものを完全に削除します。
- **仕事と個人は、構造として分離。** *スペース*は、それぞれ独自のディレクトリ、キー、ストレージ、モデルチェーンを持ちます。1つのプロセスが開くのはちょうど1つのスペースで、どのコマンドも `--space` が必須です（デフォルトはありません）。拒否リスト（`deny_remotes`、`deny_paths`）は、そこにあってはならないリポジトリのイベントを、ディスクに書く前に捨てます。
- **閉じられるセッション。** 拒否されたフォルダーやリポジトリの名前を挙げたセッションは閉じられます。その後何をしても、メモリからは何も渡されず、記録もされません。`quipu status` は閉じたセッションを、時刻とルールとともに一覧します。時間内に確認できなかった呼び出しがあると、専用のプロセスが確認を終えるまでの間だけ（ふつうは数秒）セッションが閉じられます。新しいセッションはすぐにメモリを使えます。閉じたセッションを開くには、持ち主が「セキュリティ」ページで*セッションを開く*を押すか、ターミナルで `quipu reopen --space <name> <session>` を実行します。パソコンから離れているときは、スマートフォンからもできます。同じページで自分の Telegram ボットを接続すると、セッションが閉じられたときに知らせが届き、あなたが指示すれば開きます。パス、プロジェクト、作業の本文が Telegram に送られることはありません。
- **メモリはクレートゼロ。** ストレージ、インデックス、全文検索、JSON、MCP サーバー、ページの裏側の HTTP サーバーは、すべて `std` の上で自前で書かれています。HTTPS はシステムの `curl` を経由します。
- **暗号は自前で書かない。** 暗号化は OS が担います。macOS では CommonCrypto、Windows では BCrypt (CNG) を、`extern` 経由で呼び出します。鍵はスペースのフォルダーにある本人専用のファイル `sync.key` です。バックアップは `~/.quipu` フォルダーのコピーで、鍵も含まれます。
- **macOS と Windows は同格。** 片方でしか通らないテストはバグです。

「クレートゼロ」の唯一の例外はページ自体です。`ui/` は別パッケージ（Leptos、WebAssembly にコンパイル）で、メモリ本体のバイナリはこれをリンクもせず、依存もしません。[DEPENDENCIES.md](DEPENDENCIES.md) を参照してください。

## 自分のアプリ向けのメモリ

Quipu はコーディングエージェント向けです。アプリやサイトに組み込むアシスタントには、別のモジュール **[quipu-embed](https://github.com/limeflash/quipu-embed)** があります。WebAssembly ファイル1つと薄い JavaScript ラッパーで、依存はありません。ユーザーがアシスタントに伝えたことを個別のメモとして覚え、ユーザーはそのメモを見て、変更し、取り消せます。メモはあなたのデータベースに置かれ、モデルはあなたのキーで呼び出されます。まだ初期版で、1.0 までは API が変わります。

## 数値

品質に関する主張はすべて、組み込みのハーネス（`quipu eval`）で得た数値です。これらは**作者自身の実際のセッションで計測したもので、評価セットは非公開**です。ベースラインは、Quipu が置き換えたメモリ、つまり [engram](https://github.com/Gentleman-Programming/engram) のフォークです。

| | Quipu | ベースライン |
|---|---|---|
| フックのレイテンシ、p50 / p95、Windows（Edit、4 KB） | 8.4 / 9.4 ms | 41 / 46 ms |
| フックのレイテンシ、macOS、全イベント種別 | p50 は 2.5〜3.9 ms、p95 は 5 ms 未満 | 未計測 |
| 検索 p95、2万 / 10万件の記録、Windows | 0.77 / 2.49 ms | 未計測 |
| マスキング：仕込んだ機密 28 件 × 入口 4 か所 | ディスクに届いたもの 0 件、31 件中の誤検出 0 件 | 未計測 |
| 想起：正解 / 部分的 / 不正解 / 見つからず | 240 問中 146 / 34 / 29 / 31 | 48 問中 21 / 20 / 0 / 7 |
| 60 件の記録の監査：有用 / ノイズ / 重複 | 46 / 14 / 0 | 45 / 11 / 4 |
| モデル呼び出しと入力トークン | 156 回（1ターンあたり 1.32 回）、118 ターンで 1.07 M トークン | 112 回、1日 0.72 M トークン |
| キーワード検索：上位5件に答えが含まれる割合 | 92% | 未計測 |

数値は正直に読んでください。

- **想起、監査、コストは、同じ条件での比較ではありません。** ベースラインの数値は別のコーパスと手順によるものなので、大まかな傾向を示すだけで、優劣を示すものではありません。Quipu の行は6セッションでの単発の実行で、安価なモデルが書き、より強いモデルが採点しました。Quipu の誤答はベースラインより多く、その大半は古くなった事実です。
- Windows での**フックのレイテンシ**は、リアルタイムのウイルス対策をオンにして計測しました。ベースラインの値はそれより前に取ったもので、並べて測ったものではありません。
- **トークン節約、最初の数値。** エージェントがメモリだけで27問に答えたときの使用トークンは、プロジェクトのファイルだけを使った同じエージェントの約半分でした（平均 3,515 対 7,181）。正解数も少なくとも同等でした（13 対 11）。1回の実行、安価なエージェントモデル1つ、プロジェクト2つなので、結論ではありません。

手順、各比較の条件、注意点は [docs/DESIGN.md §12](docs/DESIGN.md#12-eval-harness) にあります。公開ベンチマークでの直接比較は計画中で、まだ実行していません：[docs/benchmarks.md](docs/benchmarks.md)。

<a id="install"></a>

## インストール

**macOS**

```sh
curl -fsSL https://raw.githubusercontent.com/limeflash/quipu/main/install.sh | sh
```

**Windows**（PowerShell）

```powershell
irm https://raw.githubusercontent.com/limeflash/quipu/main/install.ps1 | iex
```

スクリプトは最新の[リリース](https://github.com/limeflash/quipu/releases)をダウンロードし、何かをインストールする前に `SHA256SUMS.txt` と照合したうえで、`quipu` とそのページを `~/.local/bin`（`%USERPROFILE%\.local\bin`）に置き、`personal` というスペースを作成します。

**エージェントに任せることもできます。** Claude Code、Codex、OpenCode、Vibe にこう伝えてください。

> Install Quipu by following https://github.com/limeflash/quipu/blob/main/docs/install-for-agents.md

プログラムをインストールし、指定したエージェントを接続します。モデルのキーは、ページ上であなた自身が入力するように残されます。

### ダウンロードは安全？

- すべてのリリースは、タグ付きコミットから [GitHub Actions](.github/workflows/release.yml) が公開の場でビルドしたもので、他のものはアップロードされません。
- `SHA256SUMS.txt` に全ファイルのチェックサムが載っており、インストールスクリプトは一致しないダウンロードを拒否します。
- 各ファイルには署名付きのビルド証明が付いています。`gh attestation verify quipu-windows-x64.zip --repo limeflash/quipu` で、このリポジトリのワークフローから作られたことを確認できます。
- すべてのファイルは公開時に VirusTotal でスキャンされ、レポートへのリンクはリリースノートにあります。
- バイナリには、まだ有料の証明書によるコード署名がないため、Windows の SmartScreen が初回起動時に警告を出すことがあります。

<details>
<summary><b>ソースからビルド</b></summary>

Rust 1.100 が必要です。Web ページもビルドする場合は、`trunk` と `wasm32-unknown-unknown` ターゲットも必要です。

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk
```

**macOS**

```sh
cargo build --release
(cd ui && trunk build --release)
mkdir -p ~/.local/bin
rm -f ~/.local/bin/quipu && cp target/release/quipu ~/.local/bin/ && codesign -s - -f ~/.local/bin/quipu
rm -rf ~/.local/bin/ui && cp -R ui/dist ~/.local/bin/ui
```

コピーの前に削除してください。署名済みのバイナリをその場で上書きすると、黙って強制終了されます。

**Windows**（PowerShell）

```powershell
cargo build --release
cd ui; trunk build --release; cd ..
New-Item -ItemType Directory -Force "$env:USERPROFILE\.local\bin" | Out-Null
Copy-Item target\release\quipu.exe "$env:USERPROFILE\.local\bin\"
Copy-Item -Recurse -Force ui\dist "$env:USERPROFILE\.local\bin\ui"
```

`~/.local/bin`（`%USERPROFILE%\.local\bin`）を `PATH` に追加してください。ページのファイルは、バイナリの隣の `ui/` に置かれます。

</details>

**セットアップ**

```sh
quipu ui --space personal
```

ブラウザでページが開きます。設定で、使うエージェントごとに **インストール** を押し、同じ場所でモデルとそのキーも設定します。ターミナルからは `quipu install <agent> --space personal` で同じことができます（`claude-code`、`codex`、`opencode`、`vibe`、`antigravity`）。`quipu agents --space personal` で、何が接続されているかを確認できます。

| エージェント | インストールで接続されるもの |
|---|---|
| Claude Code | フック、MCP サーバー、`CLAUDE.md` への一段落 |
| Codex | フック、MCP サーバー、`AGENTS.md` への一段落 |
| OpenCode | プラグイン、MCP サーバー、`AGENTS.md` への一段落 |
| Mistral Vibe | フック、MCP サーバー、`AGENTS.md` への一段落 |
| Google Antigravity | フック、MCP サーバー、`GEMINI.md` への一段落。エージェントの回答は取り込まれません（[何が、なぜ](docs/antigravity.md)） |

エージェントの設定を自分で編集したい場合は、`quipu setup --space personal` が同じ設定を表示します。何も変更はしません。2台目のマシンを追加するには、1台目で `quipu pair show`、2台目で `quipu pair join` を実行します。

## コマンド

すべてのコマンドは `--space <name>` を受け付けます。引数なしで `quipu` を実行すると、使い方の全文が表示されます。

| コマンド | 内容 |
|---|---|
| `init` | スペースを作成する |
| `ui [--port N] [--no-open]` | メモリをブラウザで開く。ローカル専用 |
| `install <agent>` · `uninstall <agent>` · `agents` | エージェントを接続する（`claude-code`、`codex`、`opencode`、`vibe`、`antigravity`）、接続を外す、接続済みの一覧を表示する |
| `setup` | エージェントを接続するための設定を表示する。何も変更しない |
| `status` · `probe` | 待機中のものと書き込み済みのものを表示、全モデルのバックエンドに疎通確認 |
| `search [--project K] [--strict] [--limit N] [--json] <query>` | 記録を検索する。各ヒットの見つかり方も表示 |
| `get <id>` · `history <id>` | 記録1件の全文、その全バージョン |
| `restore <id> [--version N]` · `forget <id>` | 以前のバージョンを現在のものにする、記録をすべての回答から外す |
| `permissions [<id>]` | あなたの「はい」を待っているものを表示する。id を付けると、許可するかをターミナルで尋ねる |
| `erase <id> [--keep ID,ID]` | 記録の本文を完全に削除する。全バージョンと、本文を含むやり取り、要約、保存済みイベントを、このマシン、共有ストレージ、他のマシンから消す。先にすべてを表示し、ターミナルで確認する。バックアップやエージェント自身の会話ログには手が届かない |
| `add --kind … --title … --what …` | 記録を手動で1件書く（ほかと同様にマスキングされる） |
| `move --project <host/owner/repo> <session>…` | セッションのうちプロジェクトのない記録を、あるプロジェクトに振り分ける |
| `sync` · `store check` | パックを公開・取得する、ストレージをテストする |
| `pair show` · `pair join` · `rotate --yes` | 別のマシンをスペースに参加させる、新しいキーを発行する |
| `reindex` | ログから検索インデックスを再構築する |
| `import engram <export.json>` | engram 自身のエクスポートから、そのメモリを取り込む |
| `import recallium [--map FILE] [--dry-run]` | このマシンで動いている Recallium のメモリを引き継ぐ（[エージェント向けガイド](docs/MOVE-FROM-RECALLIUM.md)） |
| `import translate --next <n>` · `--apply <file>` · `--keep <id>…` | スペースの言語でない記録は翻訳待ちになる。まとめて取り出す、訳を戻す、一部をそのまま取り込む |
| `export --out <file>` · `import quipu <file> [--own]` | 現在の記録を1行1件のプレーンテキストファイルに書き出し、また読み込む。`--own` は手で書いたものをあなたのものとして保つ |
| `hook <agent>` · `context` · `mcp` · `remind` | エージェントが呼び出すもの：取り込み、セッション開始時のブロック、MCP サーバー（stdio）、任意のプロンプトヒント |
| `drain [--dry-run]` | スプールされたイベントを記録にまとめる（通常は自動で起動） |
| `eval …` | 計測ハーネス：レイテンシ、マスキング、品質、想起、コスト |
| `version` | バージョンを表示する |

## 仕組み

```mermaid
flowchart LR
    A[Coding agent] -- hooks --> H["quipu hook<br/>redact, no network"]
    H --> S[(spool)]
    S --> D["drain<br/>model chain"]
    D --> L[("log<br/>append-only")]
    L --> I[(index)]
    I --> M["MCP tools<br/>mem_search, mem_get, …"]
    I --> C["session start<br/>&lt;quipu-memory&gt; block"]
    I --> U["quipu ui<br/>local web page"]
    M --> A
    C --> A
    L <-- "sealed packs" --> B[("S3 bucket or folder<br/>ciphertext only")]
    B <--> O[other machine]
```

1. **取り込み。** `quipu hook` はフックのペイロードを1つ読み、機密情報を取り除き、スペースのスプールにファイルを1つ書いて終了します。
2. **書き込み。** ターンの終わりに、切り離された drain がスプールのイベントをスペースのモデルチェーンに送ります。あるバックエンドが失敗すると、次のバックエンドに切り替わります。モデルが書いた内容は検証され、再度マスキングされてからログに追記されます。既存の記録は、重複を作らずに新しいバージョンになります。
3. **想起。** セッション開始時に `quipu context` が `<quipu-memory>` ブロックを出力します。`quipu mcp` は読み取りツールを提供します：`mem_search`、`mem_get`、`mem_timeline`、`mem_projects`、`mem_status`。`writer = agent` のスペースではさらに `mem_note` があり、エージェントはこれでメモを残します。記録は、区切りとラベルの付いたデータとして、所属するプロジェクトの中だけで返されます。
4. **同期。** ストレージとキーを持つスペースは、drain のあとに公開し、セッション開始時と、エージェントが開いている間は5分ごとに、他のマシンのパックを取得します。

## 設計

- [docs/DESIGN.md](docs/DESIGN.md)：設計。各決定の出典と却下した案、評価ハーネス、すべての計測
- [docs/PLAN.md](docs/PLAN.md)：調査計画とベースライン
- [docs/benchmarks.md](docs/benchmarks.md)：公開ベンチマークでの直接比較の計画
- [docs/UI.md](docs/UI.md)：Web ページ
- [DEPENDENCIES.md](DEPENDENCIES.md)：クレートを使わない理由と、例外
- [ROADMAP.md](ROADMAP.md)：完了したことと、次の予定

## クレジット

以下のいずれからも、コードはコピーしていません。借りたのはアイデアで、各ノートに、何を取り入れ、何を見送り、それはなぜかを書いています。

- [engram](https://github.com/Gentleman-Programming/engram)：単一バイナリ、MCP の読み取りツール、トピックごとの upsert、階層化された検索（[docs/engram.md](docs/engram.md)）
- [Honcho](https://github.com/plastic-labs/honcho)：ユーザーに関する記録、バックグラウンドでの統合、評価手順（[docs/honcho.md](docs/honcho.md)）
- [gbrain](https://github.com/garrytan/gbrain)：外部のテキストから作られた記録への信頼レベル（[docs/gbrain.md](docs/gbrain.md)）
- [mem0](https://github.com/mem0ai/mem0)：削除ではなく追記のみの履歴（[docs/mem0.md](docs/mem0.md)）

## コントリビュート

[CONTRIBUTING.md](CONTRIBUTING.md) を参照してください。要点は次のとおりです。`std` のみを使い、メモリ本体にはクレートを入れない。暗号は自前で書かない。テストは macOS と Windows の両方で通す。品質に関する主張には、それを裏付ける数値を添える。

## ライセンス

Apache License 2.0（[LICENSE-APACHE](LICENSE-APACHE)）または MIT（[LICENSE-MIT](LICENSE-MIT)）のいずれかを、選択して利用できます。
