<h1 align="center">
  <img src="assets/logo.svg" alt="Логотип Quipu" width="64" valign="middle"> Quipu
</h1>

<p align="center">
  <img alt="macOS и Windows" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows-d97706?style=flat-square&labelColor=1c1917">
  <img alt="Написано на Rust 1.100" src="https://img.shields.io/badge/Rust-1.100-d97706?style=flat-square&logo=rust&logoColor=white&labelColor=1c1917">
  <img alt="Лицензия MIT или Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-d97706?style=flat-square&labelColor=1c1917">
  <a href="DEPENDENCIES.md"><img alt="У ядра памяти нет зависимостей" src="https://img.shields.io/badge/dependencies-0-d97706?style=flat-square&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/actions/workflows/ci.yml"><img alt="Состояние CI" src="https://img.shields.io/github/actions/workflow/status/limeflash/quipu/ci.yml?style=flat-square&label=CI&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases/latest"><img alt="Последний релиз" src="https://img.shields.io/github/v/release/limeflash/quipu?style=flat-square&label=release&color=d97706&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases"><img alt="Скачивания всех релизов" src="https://img.shields.io/github/downloads/limeflash/quipu/total?style=flat-square&color=d97706&labelColor=1c1917"></a>
</p>

<p align="center">
  <sub><a href="README.md">English</a> · Русский · <a href="README.zh.md">简体中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.fa.md">فارسی</a></sub>
</p>

<h2 align="center">Память для кодинг-агентов, которая пишет себя сама.</h2>

<p align="center">
  Quipu записывает, что делают Claude Code, Codex, OpenCode и Mistral Vibe, превращает это в несколько записей с поиском и возвращает их в следующей сессии, на любой вашей машине. Один бинарник на Rust, только стандартная библиотека: ни одного крейта, ни сервера, ни демона. Секреты вырезаются до записи на диск, а рабочее никогда не смешивается с личным.
</p>

<h3 align="center"><a href="https://github.com/limeflash/quipu/releases"><ins>Скачать Quipu</ins></a> &nbsp;·&nbsp; <a href="#установка"><ins>Установка</ins></a> &nbsp;·&nbsp; <a href="#возможности"><ins>Обзор →</ins></a></h3>

<p align="center">
  <picture>
    <img src="docs/screenshots/overview.webp" width="960" alt="Страница «Обзор» локального веб-интерфейса Quipu: записи по проектам в виде карты точек, модели, синхронизация и последние сессии">
  </picture>
</p>

<p align="center"><sub>Все картинки на этой странице сняты с демо-пространства (<a href="scripts/readme-shots.py">scripts/readme-shots.py</a>).</sub></p>

> *Кипу* (quipu) — узелковое письмо инков: память, которую хранят без письменности.

## Возможности

<table>
<tr>
<td width="50%" valign="middle">

### Пишет себя сама

Хуки агента передают Quipu каждый запрос, вызов инструмента и конец хода. Фоновый разбор отдаёт их модели, которую выбираете вы, и она пишет несколько записей: решения, причины багов, настройки, итоги. Помнить о сохранении не нужно.

[Исходник →](src/drain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/records.webp" width="100%" alt="Страница «Записи»: список записей, у каждой вид (решение, баг, настройка), заголовок и проект"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Захват, который не мешает

Хук вырезает секреты, кладёт один файл в локальную очередь и завершается за несколько миллисекунд. В сеть он не ходит, поэтому медленная модель или пропавший интернет агента не задержат.

[Исходник →](src/hook.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/sessions.webp" width="100%" alt="Страница «Сессии»: тепловая карта недели по дням и часам, под ней список сессий"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Поиск, который говорит, как нашёл

Новая сессия начинается с короткого блока памяти, дальше агент ищет через инструменты MCP. Поиск спускается по ступеням (точный id, все слова, любое слово, триграммы) и у каждой находки пишет, какая ступень её дала.

[Исходник →](src/search.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/search.webp" width="100%" alt="Результаты поиска: у каждого фрагмент записи и пометка, как он найден"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Одна память на всех машинах

Записи переезжают запечатанными пакетами через любое S3-совместимое хранилище или общую папку. Шифрование сквозное, средствами самой ОС, так что в хранилище лежит только шифротекст. Вторая машина подключается одной строкой сопряжения.

[Исходник →](src/sync.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/machines.webp" width="100%" alt="Страница «Машины»: две машины одного пространства, одна с пометкой macOS, другая — Windows"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Один клик на агента

`quipu ui` открывает локальную страницу, где память можно читать и вести. В настройках нажмите Install для Claude Code, Codex, OpenCode или Mistral Vibe: хуки, сервер MCP и абзац в инструкциях агента, с резервной копией того, что было.

[Исходник →](src/agents.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/settings.webp" width="100%" alt="Раздел «Агенты» в настройках: четыре строки — Claude Code, Codex, OpenCode и Mistral Vibe, у каждой кнопка Install"></picture>
</td>
</tr>
</table>

И ещё:

- **История вместо перезаписи.** У записей есть версии: `quipu history` показывает все, `quipu restore` возвращает прежнюю, `quipu forget` убирает запись из всех ответов на всех машинах.
- **Рабочее и личное разделены устройством, а не фильтром.** *Пространство* — это свой каталог, свой ключ, своё хранилище и своя цепочка моделей. Процесс открывает ровно одно, и каждая команда требует `--space`, значения по умолчанию нет. Списки запрета (`deny_remotes`, `deny_paths`) отбрасывают события из репозиториев, которым здесь не место, ещё до диска.
- **Ни одного крейта в самой памяти.** Хранение, индекс, полнотекстовый поиск, JSON, сервер MCP и HTTP-сервер страницы написаны здесь на `std`. HTTPS идёт через системный `curl`.
- **Никакой самописной криптографии.** Шифрование — у ОС: CommonCrypto на macOS, BCrypt (CNG) на Windows, через `extern`. Ключ — закрытый от других файл `sync.key` в папке пространства. Резервная копия — это копия папки `~/.quipu`, вместе с ключами.
- **macOS и Windows равноправны.** Тест, который проходит только на одной из них, — это баг.

Единственное исключение из правила «ноль крейтов» — сама страница: `ui/` это отдельный пакет (Leptos, собранный в WebAssembly), и бинарник памяти его не линкует и от него не зависит. Подробности в [DEPENDENCIES.md](DEPENDENCIES.md).

## Цифры

Каждое утверждение о качестве — число из встроенного стенда (`quipu eval`). Всё ниже **измерено на настоящих сессиях автора; набор для оценки закрыт**. База для сравнения — память, которую Quipu заменил, форк [engram](https://github.com/Gentleman-Programming/engram).

| | Quipu | База |
|---|---|---|
| Задержка хука, p50 / p95, Windows (Edit, 4 КБ) | 8,4 / 9,4 мс | 41 / 46 мс |
| Задержка хука, macOS, все виды событий | 2,5–3,9 мс p50, меньше 5 мс p95 | не измерялась |
| Поиск, p95, 20 000 / 100 000 записей, Windows | 0,77 / 2,49 мс | не измерялся |
| Вырезание секретов: 28 подложенных × 4 входа | до диска дошло 0; ложных срабатываний 0 из 31 | не измерялось |
| Ответы по памяти: верно / частично / неверно / не найдено | 146 / 34 / 29 / 31 из 240 | 21 / 20 / 0 / 7 из 48 |
| Проверка 60 записей: полезные / шум / дубли | 46 / 14 / 0 | 45 / 11 / 4 |
| Вызовы модели и входные токены | 156 вызовов (1,32 на ход), 1,07 млн токенов на 118 ходов | 112 вызовов, 0,72 млн токенов в день |
| Поиск по ключевым словам: ответ в первых пяти | 92 % | не измерялся |

Как это читать:

- **Ответы, проверка записей и стоимость сравниваются не один к одному.** Числа базы получены на другом наборе и по другому протоколу: видна форма, а не победа. Строки Quipu — по одному прогону на шести сессиях, пишет дешёвая модель, судит более сильная. Неверных ответов у Quipu больше, чем было у базы; в основном это устаревшие факты.
- **Задержка хука** на Windows измерена с включённым антивирусом. Число базы снято раньше, не в том же прогоне.
- **Экономия токенов, первое число.** Агент, отвечавший на 27 вопросов только по памяти, потратил примерно вдвое меньше токенов, чем тот же агент только по файлам проекта (в среднем 3 515 против 7 181), и ошибался не чаще (13 верных против 11). Один прогон, одна дешёвая модель, два проекта: это не приговор.

Протоколы, все варианты прогонов и оговорки — в [docs/DESIGN.md §12](docs/DESIGN.md#12-eval-harness). Сравнение с другими системами на открытом бенчмарке запланировано, но не проведено: [docs/benchmarks.md](docs/benchmarks.md).

## Установка

**macOS**

```sh
curl -fsSL https://raw.githubusercontent.com/limeflash/quipu/main/install.sh | sh
```

**Windows** (PowerShell)

```powershell
irm https://raw.githubusercontent.com/limeflash/quipu/main/install.ps1 | iex
```

Скрипт скачивает последний [релиз](https://github.com/limeflash/quipu/releases), перед установкой сверяет его с `SHA256SUMS.txt`, кладёт `quipu` и его страницу в `~/.local/bin` (`%USERPROFILE%\.local\bin`) и создаёт пространство `personal`.

**Или поручите установку своему агенту.** Скажите Claude Code, Codex, OpenCode или Vibe:

> Install Quipu by following https://github.com/limeflash/quipu/blob/main/docs/install-for-agents.md

Он установит программу, подключит названных вами агентов, а ключ модели оставит вам: вы введёте его на странице.

### Безопасно ли скачивание?

- Каждый релиз открыто собирает [GitHub Actions](.github/workflows/release.yml) из помеченного тегом коммита, и ничего другого не загружается.
- `SHA256SUMS.txt` перечисляет суммы всех файлов; скрипты установки отказываются принимать скачанное, если сумма не совпала.
- К каждому файлу приложена подписанная аттестация сборки: `gh attestation verify quipu-windows-x64.zip --repo limeflash/quipu` доказывает, что он собран рабочим процессом этого репозитория.
- Каждый файл при публикации проверяется в VirusTotal; ссылки на отчёты есть в описании релиза.
- Бинарники пока не подписаны платным сертификатом, поэтому при первом запуске Windows SmartScreen может выдать предупреждение.

<details>
<summary><b>Сборка из исходников</b></summary>

Нужен Rust 1.100, а для веб-страницы — `trunk` и цель `wasm32-unknown-unknown`.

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

Сначала удалить, потом копировать: подписанный бинарник, перезаписанный на месте, система молча убивает.

**Windows** (PowerShell)

```powershell
cargo build --release
cd ui; trunk build --release; cd ..
New-Item -ItemType Directory -Force "$env:USERPROFILE\.local\bin" | Out-Null
Copy-Item target\release\quipu.exe "$env:USERPROFILE\.local\bin\"
Copy-Item -Recurse -Force ui\dist "$env:USERPROFILE\.local\bin\ui"
```

Добавьте `~/.local/bin` (`%USERPROFILE%\.local\bin`) в `PATH`. Файлы страницы лежат в `ui/` рядом с бинарником.

</details>

**Настройка**

```sh
quipu ui --space personal
```

Страница откроется в браузере. В настройках нажмите **Install** у каждого агента, которым пользуетесь; там же задаются модель и её ключ. Из терминала то же делает `quipu install <агент> --space personal` (`claude-code`, `codex`, `opencode`, `vibe`), а `quipu agents --space personal` показывает, что подключено.

| Агент | Что подключает Install |
|---|---|
| Claude Code | хуки, сервер MCP, абзац в `CLAUDE.md` |
| Codex | хуки, сервер MCP, абзац в `AGENTS.md` |
| OpenCode | плагин, сервер MCP, абзац в `AGENTS.md` |
| Mistral Vibe | хуки, сервер MCP, абзац в `AGENTS.md` |

`quipu setup --space personal` печатает те же настройки и ничего не меняет — если удобнее править конфиг агента руками. Чтобы подключить вторую машину, выполните `quipu pair show` на первой и `quipu pair join` на второй.

## Команды

Каждая команда принимает `--space <имя>`. `quipu` без аргументов печатает полную справку.

| Команда | Что делает |
|---|---|
| `init` | создать пространство |
| `ui [--port N] [--no-open]` | открыть память в браузере; только локально |
| `install <агент>` · `uninstall <агент>` · `agents` | подключить агента (`claude-code`, `codex`, `opencode`, `vibe`), снова убрать его, показать, что подключено |
| `setup` | напечатать настройки для подключения агента; ничего не меняет |
| `status` · `probe` | что ждёт и что записано; проверить каждую модель |
| `search [--project K] [--strict] [--limit N] [--json] <запрос>` | поиск по записям; говорит, как найдена каждая |
| `get <id>` · `history <id>` | запись целиком; все её версии |
| `restore <id> [--version N]` · `forget <id>` | вернуть прежнюю версию; убрать запись из всех ответов |
| `add --kind … --title … --what …` | написать запись вручную (секреты вырезаются так же) |
| `move --project <host/owner/repo> <сессия>…` | отнести записи сессии без проекта к проекту |
| `sync` · `store check` | отправить и забрать пакеты; проверить хранилище |
| `pair show` · `pair join` · `rotate --yes` | подключить другую машину; выпустить новый ключ |
| `reindex` | пересобрать поисковый индекс из журнала |
| `import engram <export.json>` | перенести память engram из её собственного экспорта |
| `hook <агент>` · `context` · `mcp` · `remind` | то, что вызывают агенты: захват, блок в начале сессии, сервер MCP (stdio), необязательная подсказка к запросу |
| `drain [--dry-run]` | превратить события из очереди в записи (обычно запускается сам) |
| `eval …` | стенд измерений: задержка, секреты, качество, ответы, стоимость |
| `version` | напечатать версию |

## Как это устроено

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

1. **Захват.** `quipu hook` читает одно событие хука, вырезает секреты, кладёт один файл в очередь и завершается.
2. **Запись.** В конце хода отдельный процесс разбора прогоняет события через цепочку моделей пространства, переходя к следующей, если одна не ответила. Написанное моделью проверяется, ещё раз очищается от секретов и дописывается в журнал; у уже существующей записи появляется новая версия, а не дубль.
3. **Возврат.** `quipu context` печатает блок `<quipu-memory>` в начале сессии. `quipu mcp` отдаёт инструменты чтения: `mem_search`, `mem_get`, `mem_timeline`, `mem_projects`, `mem_status`. Записи возвращаются как огороженные и подписанные данные и только внутри своего проекта.
4. **Синхронизация.** Пространство, у которого есть хранилище и ключ, отправляет пакеты после разбора и забирает чужие в начале сессии и каждые пять минут, пока открыт агент.

## Документы

Документы написаны по-английски.

- [docs/DESIGN.md](docs/DESIGN.md): устройство, у каждого решения — источник и то, от чего отказались; стенд и все измерения
- [docs/PLAN.md](docs/PLAN.md): план исследования и базовые числа
- [docs/benchmarks.md](docs/benchmarks.md): план сравнения на открытых бенчмарках
- [docs/UI.md](docs/UI.md): веб-страница
- [DEPENDENCIES.md](DEPENDENCIES.md): почему без крейтов и какие есть исключения
- [ROADMAP.md](ROADMAP.md): что сделано и что дальше

## Благодарности

Код ни у кого не копировался. Идеи брались, и в каждой заметке сказано, что взято, что оставлено и почему:

- [engram](https://github.com/Gentleman-Programming/engram): один бинарник, инструменты чтения MCP, обновление записи по теме, поиск ступенями ([docs/engram.md](docs/engram.md))
- [Honcho](https://github.com/plastic-labs/honcho): записи о пользователе, фоновая консолидация, протоколы оценки ([docs/honcho.md](docs/honcho.md))
- [gbrain](https://github.com/garrytan/gbrain): уровни доверия для записей, сделанных из чужого текста ([docs/gbrain.md](docs/gbrain.md))
- [mem0](https://github.com/mem0ai/mem0): история с дозаписью вместо удаления ([docs/mem0.md](docs/mem0.md))

## Участие

См. [CONTRIBUTING.md](CONTRIBUTING.md). Коротко: только `std`, никаких крейтов в самой памяти; никакой самописной криптографии; тесты проходят и на macOS, и на Windows; к утверждению о качестве прилагается число.

## Лицензия

На выбор: Apache License 2.0 ([LICENSE-APACHE](LICENSE-APACHE)) или MIT ([LICENSE-MIT](LICENSE-MIT)).
