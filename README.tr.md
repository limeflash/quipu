<h1 align="center">
  <img src="assets/logo.svg" alt="Quipu logosu" width="64" valign="middle"> Quipu
</h1>

<p align="center">
  <img alt="macOS ve Windows" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows-d97706?style=flat-square&labelColor=1c1917">
  <img alt="Rust 1.100 ile yazıldı" src="https://img.shields.io/badge/Rust-1.100-d97706?style=flat-square&logo=rust&logoColor=white&labelColor=1c1917">
  <img alt="Lisans: MIT veya Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-d97706?style=flat-square&labelColor=1c1917">
  <a href="DEPENDENCIES.md"><img alt="Bellek çekirdeğinin sıfır bağımlılığı var" src="https://img.shields.io/badge/dependencies-0-d97706?style=flat-square&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/actions/workflows/ci.yml"><img alt="CI durumu" src="https://img.shields.io/github/actions/workflow/status/limeflash/quipu/ci.yml?style=flat-square&label=CI&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases/latest"><img alt="Son sürüm" src="https://img.shields.io/github/v/release/limeflash/quipu?style=flat-square&label=release&color=d97706&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases"><img alt="Tüm sürümlerin indirme sayısı" src="https://img.shields.io/github/downloads/limeflash/quipu/total?style=flat-square&color=d97706&labelColor=1c1917"></a>
</p>

<p align="center">
  <sub><a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh.md">简体中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · Türkçe · <a href="README.fa.md">فارسی</a></sub>
</p>

<h2 align="center">Kendi kendine yazılan, kodlama ajanları için bir bellek.</h2>

<p align="center">
  Quipu, Claude Code, Codex, OpenCode ve Mistral Vibe'ın yaptıklarını kaydeder, bunları aranabilir birkaç kayda dönüştürür ve bir sonraki oturumda, makinelerinizin herhangi birinde size geri verir. Yalnızca standart kütüphaneyle yazılmış tek bir Rust ikilisi: crate yok, sunucu yok, arka plan servisi yok. Gizli bilgiler diske ulaşmadan silinir ve iş, kişisel olanla asla karışmaz.
</p>

<h3 align="center"><a href="https://github.com/limeflash/quipu/releases"><ins>Quipu'yu indir</ins></a> &nbsp;·&nbsp; <a href="#install"><ins>Kurulum</ins></a> &nbsp;·&nbsp; <a href="#features"><ins>Turu başlat →</ins></a></h3>

<p align="center">
  <picture>
    <img src="docs/screenshots/overview.webp" width="960" alt="Quipu'nun yerel web arayüzünün Genel bakış sayfası: yanıt bekleyen iki izin, projelere göre kayıtların nokta haritası ve ajanların bu hafta belleği ne sıklıkla kullandığı">
  </picture>
</p>

<p align="center"><sub>Bu sayfadaki her görsel bir demo alanından (<a href="scripts/readme-shots.py">scripts/readme-shots.py</a>) çizilmiştir.</sub></p>

> *Quipu*, İnkaların düğümlü iplerle tuttuğu kayıttır: yazıya dökülmeden saklanan bellek.

<a id="features"></a>

## Özellikler

<table>
<tr>
<td width="50%" valign="middle">

### Kendi kendine yazılır

Ajanın kancaları her istemi, her araç çağrısını ve her turun sonunu Quipu'ya iletir. Arka planda çalışan bir boşaltıcı bunları seçtiğiniz bir modele verir; model de birkaç kayıt yazar: kararlar, hata nedenleri, yapılandırmalar, özetler. Kimsenin kaydetmeyi hatırlaması gerekmez.

[Kaynak →](src/drain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/records.webp" width="100%" alt="Kayıtlar sayfası: her biri türüyle (karar, hata veya yapılandırma gibi), başlığıyla ve projesiyle bir kayıt listesi"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Asla yolunuza çıkmayan yakalama

Kanca gizli bilgileri siler, yerel bir kuyruğa tek bir dosya yazar ve birkaç milisaniyede çıkar. Ağa hiç dokunmaz; bu yüzden yavaş bir model ya da kopuk bir bağlantı ajanı bekletemez.

[Kaynak →](src/hook.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/sessions.webp" width="100%" alt="Oturumlar sayfası: haftanın gün ve saate göre ısı haritası, altında oturum listesi"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Nasıl bulduğunu söyleyen arama

Yeni bir oturum kısa bir bellek bloğuyla başlar; ardından ajan MCP araçlarıyla arar. Arama bir merdiveni iner (tam kimlik, tüm kelimeler, herhangi bir kelime, trigramlar) ve her sonucu onu bulan basamakla etiketler.

[Kaynak →](src/search.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/search.webp" width="100%" alt="Arama sonuçları: her biri kaydın bir önizlemesini ve nasıl bulunduğunu söyleyen bir etiketi gösterir"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Her makinede aynı bellek

Kayıtlar, S3 uyumlu herhangi bir bucket veya paylaşılan bir klasör üzerinden mühürlü paketler hâlinde taşınır. İşletim sisteminin kendi kriptografisiyle uçtan uca şifrelenirler; depo yalnızca şifreli metni tutar. İkinci bir makine tek bir eşleştirme dizesiyle katılır.

[Kaynak →](src/sync.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/machines.webp" width="100%" alt="Makineler sayfası: tek bir alanın iki makinesi, biri macOS, biri Windows olarak işaretli"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Ajan başına tek tıklama

`quipu ui`, belleği okumak ve yönetmek için yerel bir sayfa açar. Ayarlar'da Claude Code, Codex, OpenCode, Mistral Vibe veya Google Antigravity için Kur'a basın: kancalar, MCP sunucusu ve ajanın talimatlarına bir paragraf eklenir; önceki içeriğin yedeği alınır.

[Kaynak →](src/agents.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/settings.webp" width="100%" alt="Ayarlar'ın Ajanlar bölümü: Claude Code, Codex, OpenCode, Mistral Vibe ve Antigravity için beş satır, her birinde bir Kur düğmesi"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Kimin yazacağını siz seçersiniz

Varsayılan olarak bir model yazar: kararlar, dersler, düzeltmeler ve bir özet. Ya da yalnızca konuşmaları saklayın ve hiç model çağırmayın. Her seçenek, aynı işten neyi sakladığını ve kaça mal olduğunu gösterir.

[Kaynak →](src/writer.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/writing.webp" width="100%" alt="Ayarlar'ın Yazma bölümü: dört kutu (bir model; konuşmalar, arama sözcükleriyle; konuşmalar ve ajanın kendi notları; yalnızca konuşmalar) ve saklanan içeriğin bir örneği"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### İzin, sizin “evet”inizi bekler

Bir kez söylenen “doğrudan main'e gönder” sonsuza dek geçerli bir kural değildir. Kalıcı izne benzeyen her şey ayrı tutulur, hiçbir ajan onu görmez ve ancak siz izin verdiğinizde işlemeye başlar.

[Kaynak →](src/permission.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/permissions.webp" width="100%" alt="İzinler kartı: yürürlükte olmayan iki izin; her birinde kişinin sözleri, nerede geçerli olacağı ve İzin verme ile İzin ver düğmeleri"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Sınırlı bir model zinciri

Modeller, biri yanıt verene kadar yukarıdan aşağıya denenir. Her birinin kendi saatlik ve günlük çağrı sınırı olabilir; sayfa bunun ne kadarının kullanıldığını gösterir.

[Kaynak →](src/chain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/models.webp" width="100%" alt="Modeller ve maliyet sayfası: bir ana model, çağrı sınırları olan bir yedek model ve günlük çağrılar"></picture>
</td>
</tr>
</table>

Ayrıca:

- **Üzerine yazma değil, geçmiş.** Kayıtların sürümleri tutulur: `quipu history` her sürümü listeler, `quipu restore` birini geri getirir, `quipu forget` bir kaydı her makinedeki her yanıttan çıkarır ve metnini geçmişte tutar; `quipu erase` metnin kendisini kalıcı olarak siler.
- **İş ve kişisel, yapısı gereği ayrı.** Bir *alan* (space) kendi dizinine, anahtarına, deposuna ve model zincirine sahiptir. Bir süreç tam olarak bir tanesini açar ve her komut varsayılansız `--space` ister. Yasak listeleri (`deny_remotes`, `deny_paths`), orada bulunmaması gereken depolardan gelen olayları diske yazılmadan önce eler.
- **Kapatılan oturumlar.** Yasaklı bir klasörün ya da deponun adını anan oturum kapatılır: sonrasında ne yaparsa yapsın bellekten hiçbir şey alamaz ve kaydedilmez. `quipu status`, kapatılan oturumları zamanı ve kuralıyla listeler. Zamanında denetlenemeyen bir çağrı, oturumu yalnızca ayrı bir süreç onu denetleyene kadar kapatır; bu genellikle saniyeler sürer. Yeni bir oturum belleği hemen kullanır; kapalı bir oturumu açmak için sahibi Güvenlik sayfasında *Oturumu aç*'a basar ya da terminalde `quipu reopen --space <name> <session>` komutunu çalıştırır. Bilgisayar başında değilken bu telefondan da yapılabilir: aynı sayfada kendi Telegram botunuzu bağlayın; bir oturum kapandığında size yazar, siz söylediğinizde de açar. İşle ilgili hiçbir yol, proje veya metin Telegram'a gitmez.
- **Bellekte sıfır crate.** Depolama, dizin, tam metin arama, JSON, MCP sunucusu ve sayfanın arkasındaki HTTP sunucusu burada `std` ile yazıldı. HTTPS sistemin `curl`'ü üzerinden gider.
- **Burada yazılmış kriptografi yok.** Şifreleme işletim sistemine aittir: macOS'ta CommonCrypto, Windows'ta BCrypt (CNG); `extern` ile çağrılır. Anahtar, alanın klasöründeki özel bir dosyadır: `sync.key`. Yedek, `~/.quipu` klasörünün anahtarlar dahil bir kopyasıdır.
- **macOS ve Windows birinci sınıf.** Yalnızca birinde geçen bir test bir hatadır.

"Sıfır crate" kuralının tek istisnası sayfanın kendisidir: `ui/`, bellek ikilisinin ne bağlandığı ne de bağımlı olduğu ayrı bir pakettir (Leptos, WebAssembly'ye derlenir). Bkz. [DEPENDENCIES.md](DEPENDENCIES.md).

## Kendi uygulamanız için bellek

Quipu kodlama ajanları içindir. Uygulamanızın ya da sitenizin içindeki asistan için ayrı bir modül var: **[quipu-embed](https://github.com/limeflash/quipu-embed)**. Tek bir WebAssembly dosyası ve ince bir JavaScript sarmalayıcıdan oluşur, bağımlılığı yoktur. Bir kişinin asistana söylediklerini, o kişinin görebildiği, değiştirebildiği ve geri alabildiği ayrı notlar olarak hatırlar. Notlar sizin veritabanınızda durur ve model sizin anahtarınızla çağrılır. Henüz erken bir sürüm: API'si 1.0'a kadar değişecek.

## Rakamlar

Her kalite iddiası, yerleşik ölçüm düzeneğinden (`quipu eval`) çıkan bir rakamdır. Bunlar **yazarın kendi gerçek oturumlarında ölçüldü; değerlendirme kümesi özeldir**. Karşılaştırma tabanı, Quipu'nun yerini aldığı bellektir: [engram](https://github.com/Gentleman-Programming/engram)'ın bir çatalı.

| | Quipu | Taban |
|---|---|---|
| Kanca gecikmesi, p50 / p95, Windows (Edit, 4 KB) | 8,4 / 9,4 ms | 41 / 46 ms |
| Kanca gecikmesi, macOS, her olay sınıfı | 2,5–3,9 ms p50, p95 5 ms'nin altında | ölçülmedi |
| Arama p95, 20.000 / 100.000 kayıt, Windows | 0,77 / 2,49 ms | ölçülmedi |
| Gizli bilgi silme: 4 giriş noktası × 28 yerleştirilmiş gizli bilgi | 0'ı diske ulaştı; 31'de 0 yanlış pozitif | ölçülmedi |
| Hatırlama: doğru / kısmen / yanlış / bulunamadı | 240'ta 146 / 34 / 29 / 31 | 48'de 21 / 20 / 0 / 7 |
| 60 kaydın denetimi: yararlı / gürültü / yinelenen | 46 / 14 / 0 | 45 / 11 / 4 |
| Model çağrıları ve girdi token'ları | 156 çağrı (tur başına 1,32), 118 tur için 1,07 M token | 112 çağrı, günde 0,72 M token |
| Anahtar sözcükle arama: yanıt ilk 5 sonuçta | %92 | ölçülmedi |

Bunları dürüstçe okuyun:

- **Hatırlama, denetim ve maliyet aynı koşullarda karşılaştırılmış değildir.** Tabanın rakamları başka bir külliyattan ve başka bir protokolden gelir; bu yüzden bir zaferi değil, genel şekli gösterirler. Quipu'nun satırları altı oturumda tek seferlik koşulardır: ucuz bir model yazar, daha güçlü bir model değerlendirir. Quipu tabandan daha fazla yanlış yanıt verdi; çoğu eskimiş bilgidir.
- **Windows'ta kanca gecikmesi**, gerçek zamanlı antivirüs açıkken ölçüldü. Tabanın rakamı daha önce alındı, yan yana değil.
- **Token tasarrufu, ilk rakam.** 27 soruyu yalnızca bellekle yanıtlayan bir ajan, yalnızca projenin dosyalarına sahip aynı ajana göre yaklaşık yarı kadar token kullandı (ortalama 3.515'e karşı 7.181) ve en az onun kadar sık doğru yanıt verdi (13'e karşı 11 doğru). Tek koşu, tek ucuz ajan modeli, iki proje: bir hüküm değil.

Protokoller, her kol ve çekinceler [docs/DESIGN.md §12](docs/DESIGN.md#12-eval-harness) içinde. Herkese açık bir ölçütte baştan sona karşılaştırma planlandı, koşulmadı: [docs/benchmarks.md](docs/benchmarks.md).

<a id="install"></a>

## Kurulum

**macOS**

```sh
curl -fsSL https://raw.githubusercontent.com/limeflash/quipu/main/install.sh | sh
```

**Windows** (PowerShell)

```powershell
irm https://raw.githubusercontent.com/limeflash/quipu/main/install.ps1 | iex
```

Betik en son [sürümü](https://github.com/limeflash/quipu/releases) indirir, hiçbir şey kurulmadan önce `SHA256SUMS.txt` ile karşılaştırır, `quipu`'yu ve sayfasını `~/.local/bin` (`%USERPROFILE%\.local\bin`) içine koyar ve `personal` alanını oluşturur.

**Ya da ajanınız yapsın.** Claude Code, Codex, OpenCode veya Vibe'a şunu söyleyin:

> Install Quipu by following https://github.com/limeflash/quipu/blob/main/docs/install-for-agents.md

Programı kurar, adını verdiğiniz ajanları bağlar ve model anahtarını sayfada sizin yazmanız için bırakır.

### İndirme güvenli mi?

- Her sürüm, etiketlenmiş commit'ten [GitHub Actions](.github/workflows/release.yml) ile herkesin görebileceği şekilde derlenir ve başka hiçbir şey yüklenmez.
- `SHA256SUMS.txt` her dosyanın özetini listeler; kurulum betikleri eşleşmeyen bir indirmeyi reddeder.
- Her dosya imzalı bir derleme kanıtı taşır: `gh attestation verify quipu-windows-x64.zip --repo limeflash/quipu`, dosyanın bu deponun iş akışından geldiğini kanıtlar.
- Her dosya yayımlandığında VirusTotal ile taranır; raporların bağlantıları sürüm notlarındadır.
- İkililer henüz ücretli bir sertifikayla kod imzalı değildir; bu yüzden Windows SmartScreen ilk çalıştırmada uyarı verebilir.

<details>
<summary><b>Kaynaktan derleme</b></summary>

Rust 1.100'e ve web sayfası için `wasm32-unknown-unknown` hedefiyle birlikte `trunk`'a ihtiyacınız var.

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

Kopyalamadan önce silin: imzalı bir ikilinin üzerine yazmak, onun sessizce öldürülmesine yol açar.

**Windows** (PowerShell)

```powershell
cargo build --release
cd ui; trunk build --release; cd ..
New-Item -ItemType Directory -Force "$env:USERPROFILE\.local\bin" | Out-Null
Copy-Item target\release\quipu.exe "$env:USERPROFILE\.local\bin\"
Copy-Item -Recurse -Force ui\dist "$env:USERPROFILE\.local\bin\ui"
```

`~/.local/bin` (`%USERPROFILE%\.local\bin`) dizinini `PATH`'e ekleyin. Sayfanın dosyaları, ikilinin yanındaki `ui/` içinde durur.

</details>

**Yapılandırma**

```sh
quipu ui --space personal
```

Sayfa tarayıcıda açılır. Ayarlar'da kullandığınız her ajan için **Kur**'a basın; modeli ve anahtarını da orada ayarlayın. Terminalden `quipu install <agent> --space personal` aynı işi yapar (`claude-code`, `codex`, `opencode`, `vibe`, `antigravity`), `quipu agents --space personal` ise nelerin bağlı olduğunu gösterir.

| Ajan | Kur'un bağladıkları |
|---|---|
| Claude Code | kancalar, MCP sunucusu, `CLAUDE.md` içinde bir paragraf |
| Codex | kancalar, MCP sunucusu, `AGENTS.md` içinde bir paragraf |
| OpenCode | bir eklenti, MCP sunucusu, `AGENTS.md` içinde bir paragraf |
| Mistral Vibe | kancalar, MCP sunucusu, `AGENTS.md` içinde bir paragraf |
| Google Antigravity | kancalar, MCP sunucusu, `GEMINI.md` içinde bir paragraf; ajanın yanıtları yakalanmaz ([ne ve neden](docs/antigravity.md)) |

Ajanın yapılandırmasını kendiniz düzenlemeyi tercih ederseniz, `quipu setup --space personal` aynı ayarları yazdırır ve hiçbir şeyi değiştirmez. İkinci bir makine eklemek için ilkinde `quipu pair show`, ikincisinde `quipu pair join` çalıştırın.

## Komutlar

Her komut `--space <name>` alır. Argümansız `quipu`, tam kullanımı yazdırır.

| Komut | Ne yapar |
|---|---|
| `init` | bir alan oluşturur |
| `ui [--port N] [--no-open]` | belleği tarayıcıda açar; yalnızca yerel |
| `install <agent>` · `uninstall <agent>` · `agents` | bir ajanı bağlar (`claude-code`, `codex`, `opencode`, `vibe`, `antigravity`), yeniden çıkarır, bağlı olanları listeler |
| `setup` | bir ajanı bağlayan ayarları yazdırır; hiçbir şeyi değiştirmez |
| `status` · `probe` | nelerin beklediğini ve yazıldığını gösterir; her model arka ucunu yoklar |
| `search [--project K] [--strict] [--limit N] [--json] <query>` | kayıtlarda arar; her sonucun nasıl bulunduğunu söyler |
| `get <id>` · `history <id>` | bir kaydın tamamı; tüm sürümleri |
| `restore <id> [--version N]` · `forget <id>` | önceki bir sürümü güncel yapar; bir kaydı her yanıttan çıkarır |
| `permissions [<id>]` | onayınızı bekleyenleri gösterir; bir id verilirse, izin verilip verilmeyeceğini terminalde sorar |
| `erase <id> [--keep ID,ID]` | bir kaydın metnini kalıcı olarak siler: sürümlerini ve onu içeren yazışmaları, özetleri, saklanan olayları; burada, paylaşılan depoda ve diğer makinelerde. Önce her şeyi gösterir ve terminalde sorar. Yedeklere ve ajanların kendi dökümlerine ulaşamaz |
| `add --kind … --title … --what …` | elle bir kayıt yazar (diğerleri gibi gizli bilgiler silinir) |
| `move --project <host/owner/repo> <session>…` | bir oturumun projesiz kayıtlarını bir projeye bağlar |
| `sync` · `store check` | paketleri yayımlar ve alır; depoyu sınar |
| `pair show` · `pair join` · `rotate --yes` | başka bir makinenin alana katılmasına izin verir; yeni anahtar üretir |
| `reindex` | arama dizinini günlükten yeniden oluşturur |
| `import engram <export.json>` | bir engram belleğini kendi dışa aktarımından alır |
| `import recallium [--map FILE] [--dry-run]` | bu makinede çalışan bir Recallium'un anılarını devralır ([ajan için kılavuz](docs/MOVE-FROM-RECALLIUM.md)) |
| `import translate --next <n>` · `--apply <file>` · `--keep <id>…` | alanın dilinde olmayan kayıtlar çeviri bekler: bir grubunu alır, çevrilmişini geri verir, bazılarını olduğu gibi içeri alır |
| `export --out <file>` · `import quipu <file> [--own]` | güncel kayıtları her satırda bir tane olacak şekilde düz metin dosyasına yazar ve geri alır; `--own`, elle yazdıklarınızı sizin olarak tutar |
| `hook <agent>` · `context` · `mcp` · `remind` | ajanların çağırdıkları: yakalama, oturum başı bloğu, MCP sunucusu (stdio), isteğe bağlı bir istem ipucu |
| `drain [--dry-run]` | kuyruktaki olayları kayıtlara dönüştürür (normalde kendiliğinden başlar) |
| `eval …` | ölçüm düzeneği: gecikme, gizli bilgi silme, kalite, hatırlama, maliyet |
| `version` | sürümü yazdırır |

## Nasıl çalışır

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

1. **Yakalama.** `quipu hook` bir kanca verisini okur, gizli bilgileri siler, kuyruğa tek bir dosya yazar ve çıkar.
2. **Yazma.** Bir turun sonunda ayrık bir boşaltıcı, kuyruktaki olayları alanın model zincirinden geçirir; bir arka uç yanıt vermezse sıradakine düşer. Modelin yazdığı doğrulanır, yeniden gizli bilgilerden arındırılır ve günlüğe eklenir; var olan bir kayıt, kopya yerine yeni bir sürüm alır.
3. **Hatırlama.** `quipu context`, oturum başında `<quipu-memory>` bloğunu yazdırır. `quipu mcp` okuma araçlarını sunar: `mem_search`, `mem_get`, `mem_timeline`, `mem_projects`, `mem_status`; `writer = agent` olan bir alanda ayrıca ajanın not tuttuğu `mem_note`. Kayıtlar, çitle çevrilmiş ve etiketlenmiş veri olarak ve yalnızca ait oldukları projenin içinde döner.
4. **Eşitleme.** Deposu ve anahtarı olan bir alan, bir boşaltmadan sonra yayımlar; oturum başında ve bir ajan açıkken her beş dakikada diğer makinelerin paketlerini alır.

## Tasarım

- [docs/DESIGN.md](docs/DESIGN.md): tasarım; her karar kaynağıyla ve reddedilenlerle birlikte; ölçüm düzeneği ve her ölçüm
- [docs/PLAN.md](docs/PLAN.md): araştırma planı ve karşılaştırma tabanları
- [docs/benchmarks.md](docs/benchmarks.md): herkese açık ölçütlerde baştan sona karşılaştırma planı
- [docs/UI.md](docs/UI.md): web sayfası
- [DEPENDENCIES.md](DEPENDENCIES.md): neden crate yok ve istisnalar
- [ROADMAP.md](ROADMAP.md): neler yapıldı, sırada ne var

## Kaynaklar

Bunların hiçbirinden kod kopyalanmadı. Fikirler alındı; her not neyin alındığını, neyin bırakıldığını ve nedenini söyler:

- [engram](https://github.com/Gentleman-Programming/engram): tek ikili, MCP okuma araçları, konu bazlı upsert, katmanlı arama ([docs/engram.md](docs/engram.md))
- [Honcho](https://github.com/plastic-labs/honcho): kullanıcı hakkında kayıtlar, arka planda birleştirme, değerlendirme protokolleri ([docs/honcho.md](docs/honcho.md))
- [gbrain](https://github.com/garrytan/gbrain): dışarıdan gelen metinden yapılan kayıtlar için güven düzeyleri ([docs/gbrain.md](docs/gbrain.md))
- [mem0](https://github.com/mem0ai/mem0): silme yerine yalnızca ekleyen geçmiş ([docs/mem0.md](docs/mem0.md))

## Katkıda bulunma

Bkz. [CONTRIBUTING.md](CONTRIBUTING.md). Kısa hâli: yalnızca `std`, belleğin kendisinde crate yok; burada yazılmış kriptografi yok; testler hem macOS'ta hem Windows'ta geçer; kaliteyle ilgili bir iddia, onu destekleyen rakamla birlikte gelir.

## Lisans

Apache License 2.0 ([LICENSE-APACHE](LICENSE-APACHE)) veya MIT ([LICENSE-MIT](LICENSE-MIT)) lisanslarından birini seçerek kullanabilirsiniz.
