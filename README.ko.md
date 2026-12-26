<h1 align="center">
  <img src="assets/logo.svg" alt="Quipu 로고" width="64" valign="middle"> Quipu
</h1>

<p align="center">
  <img alt="macOS 및 Windows" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows-d97706?style=flat-square&labelColor=1c1917">
  <img alt="Rust 1.100으로 작성" src="https://img.shields.io/badge/Rust-1.100-d97706?style=flat-square&logo=rust&logoColor=white&labelColor=1c1917">
  <img alt="라이선스: MIT 또는 Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-d97706?style=flat-square&labelColor=1c1917">
  <a href="DEPENDENCIES.md"><img alt="메모리 코어에는 의존성이 없습니다" src="https://img.shields.io/badge/dependencies-0-d97706?style=flat-square&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/actions/workflows/ci.yml"><img alt="CI 상태" src="https://img.shields.io/github/actions/workflow/status/limeflash/quipu/ci.yml?style=flat-square&label=CI&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases/latest"><img alt="최신 릴리스" src="https://img.shields.io/github/v/release/limeflash/quipu?style=flat-square&label=release&color=d97706&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases"><img alt="전체 릴리스 다운로드 수" src="https://img.shields.io/github/downloads/limeflash/quipu/total?style=flat-square&color=d97706&labelColor=1c1917"></a>
</p>

<p align="center">
  <sub><a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh.md">简体中文</a> · <a href="README.ja.md">日本語</a> · 한국어 · <a href="README.es.md">Español</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.fa.md">فارسی</a></sub>
</p>

<h2 align="center">스스로 기록하는 코딩 에이전트용 메모리.</h2>

<p align="center">
  Quipu는 Claude Code, Codex, OpenCode, Mistral Vibe가 하는 일을 기록해 검색 가능한 소수의 기록으로 정리하고, 다음 세션에서 어느 기기에서든 다시 건네줍니다. 표준 라이브러리만 쓰는 Rust 바이너리 하나로 동작하며, 크레이트도 서버도 데몬도 없습니다. 비밀 정보는 디스크에 닿기 전에 제거되고, 업무와 개인 영역은 섞이지 않습니다.
</p>

<h3 align="center"><a href="https://github.com/limeflash/quipu/releases"><ins>Quipu 다운로드</ins></a> &nbsp;·&nbsp; <a href="#설치"><ins>설치</ins></a> &nbsp;·&nbsp; <a href="#기능"><ins>둘러보기 →</ins></a></h3>

<p align="center">
  <picture>
    <img src="docs/screenshots/overview.webp" width="960" alt="Quipu 로컬 웹 인터페이스의 개요 페이지: 답을 기다리는 권한 두 건, 프로젝트별 기록의 점 지도, 이번 주에 에이전트가 메모리를 사용한 빈도">
  </picture>
</p>

<p align="center"><sub>이 페이지의 모든 이미지는 데모 공간(<a href="scripts/readme-shots.py">scripts/readme-shots.py</a>)에서 만들었습니다.</sub></p>

> *키푸*(quipu)는 매듭 지은 끈으로 남기는 잉카의 기록입니다. 글자 없이 간직하는 기억이죠.

## 기능

<table>
<tr>
<td width="50%" valign="middle">

### 스스로 기록합니다

에이전트의 훅이 모든 프롬프트, 도구 호출, 턴 종료를 Quipu로 넘깁니다. 백그라운드 드레인이 이를 원하는 모델에 전달하면, 모델이 결정, 버그 원인, 설정, 요약 같은 기록을 몇 개 작성합니다. 저장하는 것을 따로 기억할 필요가 없습니다.

[소스 →](src/drain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/records.webp" width="100%" alt="기록 페이지: 기록 목록. 각 기록에 결정, 버그, 설정 같은 유형과 제목, 프로젝트가 표시됩니다"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 작업을 방해하지 않는 수집

훅은 비밀 정보를 제거하고, 로컬 스풀에 파일 하나를 쓴 뒤 몇 밀리초 만에 종료합니다. 네트워크는 건드리지 않으므로 느린 모델이나 끊긴 연결이 에이전트를 붙잡지 않습니다.

[소스 →](src/hook.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/sessions.webp" width="100%" alt="세션 페이지: 요일과 시간별 주간 히트맵, 그 아래 세션 목록"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 찾은 방법을 알려 주는 검색

새 세션은 짧은 메모리 블록과 함께 시작되고, 이후 에이전트는 MCP 도구로 검색합니다. 검색은 단계(정확한 ID, 모든 단어, 일부 단어, 트라이그램)를 차례로 내려가며, 모든 결과에 그것을 찾은 단계를 표시합니다.

[소스 →](src/search.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/search.webp" width="100%" alt="검색 결과: 각 결과에 기록 미리보기와 어떻게 찾았는지를 알려 주는 라벨이 표시됩니다"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 모든 기기에서 같은 메모리

기록은 봉인된 팩으로 S3 호환 버킷이나 공유 폴더를 통해 오갑니다. 운영체제 자체의 암호화로 종단 간 암호화되므로 저장소에는 암호문만 남습니다. 두 번째 기기는 페어링 문자열 하나로 합류합니다.

[소스 →](src/sync.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/machines.webp" width="100%" alt="기기 페이지: 한 공간의 기기 두 대. 하나는 macOS, 하나는 Windows로 표시됩니다"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 에이전트마다 클릭 한 번

`quipu ui`는 메모리를 읽고 관리하는 로컬 페이지를 엽니다. 설정에서 Claude Code, Codex, OpenCode, Mistral Vibe, Google Antigravity 중 원하는 에이전트의 설치를 누르면 훅, MCP 서버, 에이전트 지침의 문단 하나가 추가되며, 기존 내용은 백업됩니다.

[소스 →](src/agents.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/settings.webp" width="100%" alt="설정의 에이전트 섹션: Claude Code, Codex, OpenCode, Mistral Vibe, Antigravity 다섯 줄과 각각의 설치 버튼"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 누가 쓸지는 직접 정합니다

기본은 모델이 씁니다. 결정, 교훈, 수정 사항, 요약을 남깁니다. 대화만 남기고 모델을 전혀 호출하지 않을 수도 있습니다. 각 선택지는 같은 작업에서 무엇이 남는지와 비용이 얼마인지 보여 줍니다.

[소스 →](src/writer.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/writing.webp" width="100%" alt="설정의 기록 작성 섹션: 모델, 대화와 검색어, 대화와 에이전트가 직접 쓴 메모, 대화만의 타일 네 개와 무엇이 남는지 보여 주는 예시"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 권한은 당신의 승낙을 기다립니다

한 번 말한 “그냥 main에 푸시해”는 영원한 규칙이 아닙니다. 계속 유효한 허락처럼 들리는 말은 따로 보관되어 어떤 에이전트도 볼 수 없고, 당신이 허용해야 비로소 효력이 생깁니다.

[소스 →](src/permission.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/permissions.webp" width="100%" alt="권한 카드: 아직 효력이 없는 권한 두 건. 각각 사용자가 한 말, 적용될 범위, 허용 안 함과 허용 버튼이 있습니다"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 한도가 있는 모델 체인

모델은 하나가 응답할 때까지 위에서부터 차례로 시도합니다. 모델마다 시간당, 하루당 호출 한도를 둘 수 있고, 페이지에서 얼마나 썼는지 확인할 수 있습니다.

[소스 →](src/chain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/models.webp" width="100%" alt="모델 및 비용 페이지: 주 모델과 호출 한도가 있는 예비 모델, 그리고 일별 호출 수"></picture>
</td>
</tr>
</table>

그 밖에도:

- **덮어쓰지 않고 이력을 남깁니다.** 기록은 버전으로 관리됩니다. `quipu history`는 모든 버전을 보여 주고, `quipu restore`는 이전 버전을 되살리며, `quipu forget`은 모든 기기의 모든 답변에서 기록을 제거하되 본문은 이력에 남깁니다. `quipu erase`는 본문 자체를 영구히 지웁니다.
- **업무와 개인을 구조적으로 분리합니다.** *공간*(space)은 자기만의 디렉터리, 키, 저장소, 모델 체인을 가집니다. 프로세스는 공간을 정확히 하나만 열고, 모든 명령은 기본값 없이 `--space`를 받습니다. 거부 목록(`deny_remotes`, `deny_paths`)은 있어서는 안 되는 저장소의 이벤트를 디스크에 쓰기 전에 버립니다.
- **닫힌 세션.** 거부된 폴더나 저장소를 언급한 세션은 닫힙니다. 이후 무엇을 하든 메모리에서 아무것도 받지 못하고 기록되지도 않습니다. `quipu status`는 닫힌 세션을 시각, 규칙과 함께 보여 줍니다. 제때 검사하지 못한 호출이 있으면 별도 프로세스가 검사를 마칠 때까지만 세션이 닫히며, 보통 몇 초입니다. 새 세션은 바로 메모리를 씁니다. 닫힌 세션을 열려면 세션 주인이 보안 페이지에서 *세션 열기*를 누르거나 터미널에서 `quipu reopen --space <name> <session>`을 실행합니다. 컴퓨터 앞에 없을 때는 휴대전화로 할 수 있습니다. 같은 페이지에서 본인의 Telegram 봇을 연결하면, 세션이 닫힐 때 메시지를 보내고 당신이 지시하면 세션을 엽니다. 경로, 프로젝트, 작업 내용은 Telegram으로 전송되지 않습니다.
- **메모리 코어에 크레이트가 없습니다.** 저장소, 인덱스, 전문 검색, JSON, MCP 서버, 페이지를 제공하는 HTTP 서버까지 모두 `std`만으로 직접 작성했습니다. HTTPS는 시스템 `curl`을 거칩니다.
- **암호화를 직접 구현하지 않았습니다.** 암호화는 운영체제가 맡습니다. macOS는 CommonCrypto를, Windows는 BCrypt(CNG)를 `extern`으로 호출합니다. 키는 스페이스 폴더에 있는 비공개 파일 `sync.key`입니다. 백업은 `~/.quipu` 폴더를 복사한 것이며, 키도 함께 들어 있습니다.
- **macOS와 Windows를 모두 1급으로 지원합니다.** 둘 중 하나에서만 통과하는 테스트는 버그입니다.

"크레이트 없음"의 유일한 예외는 페이지 자체입니다. `ui/`는 별도 패키지(Leptos, WebAssembly로 컴파일)이며, 메모리 바이너리는 이를 링크하지도 의존하지도 않습니다. [DEPENDENCIES.md](DEPENDENCIES.md)를 참고하세요.

## 직접 만드는 앱을 위한 메모리

Quipu는 코딩 에이전트용입니다. 앱이나 사이트 안의 어시스턴트를 위한 별도 모듈도 있습니다: **[quipu-embed](https://github.com/limeflash/quipu-embed)**. WebAssembly 파일 하나와 얇은 JavaScript 래퍼로 이루어져 있고 의존성이 없습니다. 사람이 어시스턴트에게 말한 것을 개별 메모로 기억하며, 그 사람은 메모를 보고, 고치고, 되돌릴 수 있습니다. 메모는 당신의 데이터베이스에 저장되고, 모델은 당신의 키로 호출됩니다. 초기 버전이라 1.0까지는 API가 바뀝니다.

## 수치

모든 품질 주장은 내장 하네스(`quipu eval`)가 낸 수치입니다. 아래 수치는 **작성자 본인의 실제 세션에서 측정했으며, 평가 세트는 비공개입니다**. 기준선은 Quipu가 대체한 메모리, 즉 [engram](https://github.com/Gentleman-Programming/engram)의 포크입니다.

| | Quipu | 기준선 |
|---|---|---|
| 훅 지연 시간, p50 / p95, Windows (Edit, 4 KB) | 8.4 / 9.4 ms | 41 / 46 ms |
| 훅 지연 시간, macOS, 모든 이벤트 유형 | p50 2.5–3.9 ms, p95 5 ms 미만 | 측정 안 함 |
| 검색 p95, 기록 20,000 / 100,000개, Windows | 0.77 / 2.49 ms | 측정 안 함 |
| 비밀 정보 제거: 심어 둔 비밀 28개 × 진입점 4곳 | 디스크에 닿은 것 0개, 31건 중 오탐 0건 | 측정 안 함 |
| 회상: 정답 / 부분 정답 / 오답 / 못 찾음 | 240건 중 146 / 34 / 29 / 31 | 48건 중 21 / 20 / 0 / 7 |
| 기록 60개 감사: 유용 / 노이즈 / 중복 | 46 / 14 / 0 | 45 / 11 / 4 |
| 모델 호출과 입력 토큰 | 호출 156회(턴당 1.32회), 118턴에 토큰 1.07 M | 호출 112회, 하루 토큰 0.72 M |
| 키워드 검색: 상위 5개 결과 안에 답이 있음 | 92 % | 측정 안 함 |

정직하게 읽어 주세요.

- **회상, 감사, 비용은 같은 조건의 비교가 아닙니다.** 기준선 수치는 다른 코퍼스와 프로토콜에서 나온 것이므로 대략적인 양상을 보여 줄 뿐 우열을 뜻하지 않습니다. Quipu 쪽 행은 세션 여섯 개에 대한 단일 실행이며, 저렴한 모델이 작성하고 더 강력한 모델이 채점했습니다. Quipu는 기준선보다 오답이 더 많았고, 대부분은 오래된 사실입니다.
- **훅 지연 시간**은 Windows에서 실시간 백신을 켠 상태로 측정했습니다. 기준선의 수치는 나란히 비교한 것이 아니라 이전에 측정한 값입니다.
- **토큰 절감, 첫 수치.** 에이전트가 메모리만으로 질문 27개에 답했을 때 프로젝트 파일만 쓴 같은 에이전트의 절반 정도 토큰을 썼고(평균 3,515 대 7,181), 정답 수는 적어도 비슷했습니다(13 대 11). 저렴한 에이전트 모델 하나, 프로젝트 두 개로 한 번 실행한 결과일 뿐 결론이 아닙니다.

프로토콜, 모든 실험군, 유의 사항은 [docs/DESIGN.md §12](docs/DESIGN.md#12-eval-harness)에 있습니다. 공개 벤치마크에서의 직접 비교는 계획만 있고 아직 실행하지 않았습니다. [docs/benchmarks.md](docs/benchmarks.md)를 참고하세요.

## 설치

**macOS**

```sh
curl -fsSL https://raw.githubusercontent.com/limeflash/quipu/main/install.sh | sh
```

**Windows** (PowerShell)

```powershell
irm https://raw.githubusercontent.com/limeflash/quipu/main/install.ps1 | iex
```

스크립트는 최신 [릴리스](https://github.com/limeflash/quipu/releases)를 내려받아 설치하기 전에 `SHA256SUMS.txt`와 대조하고, `quipu`와 그 페이지를 `~/.local/bin`(`%USERPROFILE%\.local\bin`)에 두고 `personal` 공간을 만듭니다.

**에이전트에게 맡겨도 됩니다.** Claude Code, Codex, OpenCode, Vibe에게 이렇게 말하세요.

> Install Quipu by following https://github.com/limeflash/quipu/blob/main/docs/install-for-agents.md

프로그램을 설치하고, 지정한 에이전트를 연결하며, 모델 키는 페이지에서 직접 입력하도록 남겨 둡니다.

### 다운로드는 안전한가요?

- 모든 릴리스는 태그가 붙은 커밋에서 [GitHub Actions](.github/workflows/release.yml)가 공개적으로 빌드하며, 그 외에는 아무것도 업로드되지 않습니다.
- `SHA256SUMS.txt`에 모든 파일의 체크섬이 있고, 설치 스크립트는 일치하지 않는 다운로드를 거부합니다.
- 각 파일에는 서명된 빌드 증명이 있습니다. `gh attestation verify quipu-windows-x64.zip --repo limeflash/quipu`로 이 저장소의 워크플로에서 나온 파일임을 확인할 수 있습니다.
- 모든 파일은 배포될 때 VirusTotal로 검사되며, 보고서 링크는 릴리스 노트에 있습니다.
- 바이너리는 아직 유료 인증서로 코드 서명하지 않아서, 처음 실행할 때 Windows SmartScreen이 경고할 수 있습니다.

<details>
<summary><b>소스에서 빌드</b></summary>

Rust 1.100이 필요하고, 웹 페이지에는 `trunk`와 `wasm32-unknown-unknown` 타깃이 필요합니다.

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

복사하기 전에 먼저 삭제하세요. 서명된 바이너리를 그 자리에서 덮어쓰면 아무 알림 없이 종료됩니다.

**Windows** (PowerShell)

```powershell
cargo build --release
cd ui; trunk build --release; cd ..
New-Item -ItemType Directory -Force "$env:USERPROFILE\.local\bin" | Out-Null
Copy-Item target\release\quipu.exe "$env:USERPROFILE\.local\bin\"
Copy-Item -Recurse -Force ui\dist "$env:USERPROFILE\.local\bin\ui"
```

`~/.local/bin`(`%USERPROFILE%\.local\bin`)을 `PATH`에 추가하세요. 페이지 파일은 바이너리 옆의 `ui/`에 있습니다.

</details>

**설정**

```sh
quipu ui --space personal
```

브라우저에서 페이지가 열립니다. 설정에서 사용하는 에이전트마다 **설치**를 누르고, 모델과 그 키도 여기서 설정하세요. 터미널에서는 `quipu install <agent> --space personal`로 같은 작업을 할 수 있고(`claude-code`, `codex`, `opencode`, `vibe`, `antigravity`), `quipu agents --space personal`은 연결된 항목을 보여 줍니다.

| 에이전트 | 설치로 연결되는 것 |
|---|---|
| Claude Code | 훅, MCP 서버, `CLAUDE.md`의 문단 하나 |
| Codex | 훅, MCP 서버, `AGENTS.md`의 문단 하나 |
| OpenCode | 플러그인, MCP 서버, `AGENTS.md`의 문단 하나 |
| Mistral Vibe | 훅, MCP 서버, `AGENTS.md`의 문단 하나 |
| Google Antigravity | 훅, MCP 서버, `GEMINI.md`의 문단 하나. 에이전트의 답변은 수집하지 않습니다([무엇이, 왜](docs/antigravity.md)) |

에이전트 설정을 직접 편집하고 싶다면 `quipu setup --space personal`이 같은 설정을 출력만 하고 아무것도 바꾸지 않습니다. 두 번째 기기를 추가하려면 첫 번째 기기에서 `quipu pair show`를, 두 번째 기기에서 `quipu pair join`을 실행하세요.

## 명령어

모든 명령은 `--space <name>`을 받습니다. 인수 없이 `quipu`를 실행하면 전체 사용법이 출력됩니다.

| 명령 | 하는 일 |
|---|---|
| `init` | 공간 만들기 |
| `ui [--port N] [--no-open]` | 브라우저에서 메모리 열기, 로컬 전용 |
| `install <agent>` · `uninstall <agent>` · `agents` | 에이전트 연결(`claude-code`, `codex`, `opencode`, `vibe`, `antigravity`), 연결 해제, 연결된 목록 보기 |
| `setup` | 에이전트를 연결하는 설정 출력, 아무것도 바꾸지 않음 |
| `status` · `probe` | 대기 중인 항목과 작성된 항목, 모든 모델 백엔드에 핑 |
| `search [--project K] [--strict] [--limit N] [--json] <query>` | 기록 검색, 각 결과를 어떻게 찾았는지 표시 |
| `get <id>` · `history <id>` | 기록 하나를 전체 보기, 그 기록의 모든 버전 |
| `restore <id> [--version N]` · `forget <id>` | 이전 버전을 현재 버전으로 되돌리기, 모든 답변에서 기록 제거 |
| `permissions [<id>]` | 당신의 승낙을 기다리는 것 보기. id를 주면 허용할지 터미널에서 묻기 |
| `erase <id> [--keep ID,ID]` | 기록의 본문 영구 삭제: 모든 버전과, 그 내용이 담긴 대화, 요약, 저장된 이벤트를 이 기기, 공유 저장소, 다른 기기에서 지움. 먼저 전부 보여 주고 터미널에서 확인을 받음. 백업과 에이전트 자체의 대화 기록에는 닿지 않음 |
| `add --kind … --title … --what …` | 기록 하나를 직접 작성(다른 기록과 같이 비밀 정보 제거) |
| `move --project <host/owner/repo> <session>…` | 프로젝트가 없는 세션의 기록을 한 프로젝트에 정리 |
| `sync` · `store check` | 팩 게시와 가져오기, 저장소 테스트 |
| `pair show` · `pair join` · `rotate --yes` | 다른 기기를 공간에 합류시키기, 새 키 발급 |
| `reindex` | 로그에서 검색 인덱스 다시 만들기 |
| `import engram <export.json>` | engram 메모리를 자체 내보내기 파일에서 가져오기 |
| `import recallium [--map FILE] [--dry-run]` | 이 기기에서 실행 중인 Recallium의 메모리 넘겨받기([에이전트용 안내](docs/MOVE-FROM-RECALLIUM.md)) |
| `import translate --next <n>` · `--apply <file>` · `--keep <id>…` | 공간의 언어가 아닌 기록은 번역을 기다림: 한 묶음 꺼내기, 번역한 것 돌려넣기, 일부를 그대로 들이기 |
| `export --out <file>` · `import quipu <file> [--own]` | 현재 기록을 한 줄에 하나씩 일반 텍스트 파일로 내보내고 다시 가져오기. `--own`은 손으로 쓴 것을 당신의 것으로 유지 |
| `hook <agent>` · `context` · `mcp` · `remind` | 에이전트가 호출하는 것: 수집, 세션 시작 블록, MCP 서버(stdio), 선택적 프롬프트 힌트 |
| `drain [--dry-run]` | 스풀된 이벤트를 기록으로 바꾸기(보통은 저절로 시작됨) |
| `eval …` | 측정 하네스: 지연 시간, 비밀 정보 제거, 품질, 회상, 비용 |
| `version` | 버전 출력 |

## 동작 방식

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

1. **수집.** `quipu hook`은 훅 페이로드 하나를 읽고, 비밀 정보를 제거하고, 스풀에 파일 하나를 쓴 뒤 종료합니다.
2. **작성.** 턴이 끝나면 분리된 드레인이 스풀된 이벤트를 공간의 모델 체인에 보내며, 한 백엔드가 실패하면 다음 백엔드로 넘어갑니다. 모델이 쓴 내용은 검증과 두 번째 비밀 정보 제거를 거쳐 로그에 추가되고, 이미 있는 기록은 중복을 만드는 대신 새 버전을 받습니다.
3. **회상.** `quipu context`는 세션 시작 시 `<quipu-memory>` 블록을 출력합니다. `quipu mcp`는 읽기 도구 `mem_search`, `mem_get`, `mem_timeline`, `mem_projects`, `mem_status`를 제공합니다. `writer = agent`인 공간에서는 에이전트가 메모를 남기는 `mem_note`도 제공합니다. 기록은 구분선으로 감싸고 라벨을 붙인 데이터로, 해당 기록이 속한 프로젝트 안에서만 돌아옵니다.
4. **동기화.** 저장소와 키가 있는 공간은 드레인 뒤에 게시하고, 세션 시작 시와 에이전트가 열려 있는 동안 5분마다 다른 기기의 팩을 가져옵니다.

## 설계

- [docs/DESIGN.md](docs/DESIGN.md): 설계, 각 결정의 출처와 기각한 대안, 평가 하네스와 모든 측정
- [docs/PLAN.md](docs/PLAN.md): 조사 계획과 기준선
- [docs/benchmarks.md](docs/benchmarks.md): 공개 벤치마크 직접 비교 계획
- [docs/UI.md](docs/UI.md): 웹 페이지
- [DEPENDENCIES.md](DEPENDENCIES.md): 크레이트를 쓰지 않는 이유와 예외
- [ROADMAP.md](ROADMAP.md): 끝낸 일과 다음 일

## 크레딧

아래 프로젝트에서 코드를 복사한 것은 없습니다. 아이디어만 가져왔으며, 각 노트에 무엇을 가져오고 무엇을 남겼는지와 그 이유를 적어 두었습니다.

- [engram](https://github.com/Gentleman-Programming/engram): 단일 바이너리, MCP 읽기 도구, 주제별 업서트, 계층형 검색 ([docs/engram.md](docs/engram.md))
- [Honcho](https://github.com/plastic-labs/honcho): 사용자에 대한 기록, 백그라운드 통합, 평가 프로토콜 ([docs/honcho.md](docs/honcho.md))
- [gbrain](https://github.com/garrytan/gbrain): 외부 텍스트로 만든 기록의 신뢰 수준 ([docs/gbrain.md](docs/gbrain.md))
- [mem0](https://github.com/mem0ai/mem0): 삭제 대신 추가 전용 이력 ([docs/mem0.md](docs/mem0.md))

## 기여

[CONTRIBUTING.md](CONTRIBUTING.md)를 참고하세요. 요약하면 `std`만 사용하고 메모리 자체에는 크레이트를 쓰지 않으며, 암호화는 직접 구현하지 않고, 테스트는 macOS와 Windows 모두에서 통과해야 하며, 품질에 관한 주장에는 그 근거가 되는 수치가 따라야 합니다.

## 라이선스

Apache License 2.0([LICENSE-APACHE](LICENSE-APACHE)) 또는 MIT([LICENSE-MIT](LICENSE-MIT)) 중 원하는 쪽으로 사용할 수 있습니다.
