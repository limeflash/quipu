<h1 align="center">
  <img src="assets/logo.svg" alt="لوگوی Quipu" width="64" valign="middle"> Quipu
</h1>

<p align="center">
  <img alt="macOS و Windows" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows-d97706?style=flat-square&labelColor=1c1917">
  <img alt="نوشته‌شده با Rust 1.100" src="https://img.shields.io/badge/Rust-1.100-d97706?style=flat-square&logo=rust&logoColor=white&labelColor=1c1917">
  <img alt="مجوز: MIT یا Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-d97706?style=flat-square&labelColor=1c1917">
  <a href="DEPENDENCIES.md"><img alt="هسته حافظه هیچ وابستگی‌ای ندارد" src="https://img.shields.io/badge/dependencies-0-d97706?style=flat-square&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/actions/workflows/ci.yml"><img alt="وضعیت CI" src="https://img.shields.io/github/actions/workflow/status/limeflash/quipu/ci.yml?style=flat-square&label=CI&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases/latest"><img alt="آخرین انتشار" src="https://img.shields.io/github/v/release/limeflash/quipu?style=flat-square&label=release&color=d97706&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases"><img alt="دانلود همه انتشارها" src="https://img.shields.io/github/downloads/limeflash/quipu/total?style=flat-square&color=d97706&labelColor=1c1917"></a>
</p>

<p align="center">
  <sub><a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh.md">简体中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.tr.md">Türkçe</a> · فارسی</sub>
</p>

<div dir="rtl">

<h2 align="center">حافظه‌ای برای عامل‌های کدنویسی که خودش خودش را می‌نویسد.</h2>

<p align="center">
  Quipu کارهای Claude Code، Codex، OpenCode و Mistral Vibe را ضبط می‌کند، آن‌ها را به چند رکورد قابل جست‌وجو تبدیل می‌کند و در نشست بعدی، روی هر یک از ماشین‌هایتان، پس می‌دهد. یک فایل اجرایی Rust که فقط با کتابخانه استاندارد ساخته شده: بدون crate، بدون سرور، بدون دیمون. رازها پیش از رسیدن به دیسک حذف می‌شوند و کار هرگز با امور شخصی قاطی نمی‌شود.
</p>

<h3 align="center"><a href="https://github.com/limeflash/quipu/releases"><ins>دانلود Quipu</ins></a> &nbsp;·&nbsp; <a href="#install"><ins>نصب</ins></a> &nbsp;·&nbsp; <a href="#features"><ins>شروع تور ←</ins></a></h3>

<p align="center">
  <picture>
    <img src="docs/screenshots/overview.webp" width="960" alt="صفحه نمای کلی رابط وب محلی Quipu: دو مجوزی که منتظر پاسخ‌اند، رکوردها بر اساس پروژه به‌صورت نقشه‌ای از نقطه‌ها، و اینکه عامل‌ها این هفته چند بار از حافظه استفاده کرده‌اند">
  </picture>
</p>

<p align="center"><sub>همه تصویرهای این صفحه از یک فضای نمایشی (<a href="scripts/readme-shots.py">scripts/readme-shots.py</a>) ساخته شده‌اند.</sub></p>

> *Quipu* ثبت‌ گره‌دار اینکاهاست: حافظه‌ای که بدون نوشتن نگه داشته می‌شود.

<a id="features"></a>

## ویژگی‌ها

<table>
<tr>
<td width="50%" valign="middle">

### خودش را می‌نویسد

هوک‌های عامل هر پرامپت، هر فراخوانی ابزار و پایان هر نوبت را به Quipu می‌دهند. یک تخلیه‌کننده پس‌زمینه آن‌ها را به مدلی که شما انتخاب کرده‌اید می‌سپارد و مدل چند رکورد می‌نویسد: تصمیم‌ها، علت باگ‌ها، پیکربندی‌ها، خلاصه‌ها. هیچ‌کس لازم نیست یادش باشد که ذخیره کند.

[کد منبع ←](src/drain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/records.webp" width="100%" alt="صفحه رکوردها: فهرستی از رکوردها که هر کدام نوع خود (مثل تصمیم، باگ یا پیکربندی)، عنوان و پروژه‌اش را نشان می‌دهد"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### ضبطی که هرگز مزاحم نمی‌شود

هوک رازها را حذف می‌کند، یک فایل در صف محلی می‌نویسد و ظرف چند میلی‌ثانیه خارج می‌شود. هرگز به شبکه دست نمی‌زند، پس مدل کند یا اتصال قطع نمی‌تواند عامل را معطل کند.

[کد منبع ←](src/hook.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/sessions.webp" width="100%" alt="صفحه نشست‌ها: نقشه حرارتی هفته بر اساس روز و ساعت، و زیر آن فهرست نشست‌ها"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### جست‌وجویی که می‌گوید چطور پیدا کرده

نشست جدید با یک بلوک کوتاه حافظه شروع می‌شود؛ پس از آن عامل از طریق ابزارهای MCP جست‌وجو می‌کند. جست‌وجو از یک نردبان پایین می‌رود (شناسه دقیق، همه کلمه‌ها، هر کلمه، تری‌گرام‌ها) و هر نتیجه را با پله‌ای که آن را پیدا کرده برچسب می‌زند.

[کد منبع ←](src/search.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/search.webp" width="100%" alt="نتایج جست‌وجو: هر کدام پیش‌نمایشی از رکورد و برچسبی را نشان می‌دهد که می‌گوید چگونه پیدا شده است"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### همان حافظه روی هر ماشین

رکوردها به‌صورت بسته‌های رمزنگاری‌شده از طریق هر باکت سازگار با S3 یا یک پوشه مشترک جابه‌جا می‌شوند. با رمزنگاری خود سیستم‌عامل به‌صورت سرتاسری رمز می‌شوند، پس مخزن فقط متن رمزشده را نگه می‌دارد. ماشین دوم با یک رشته جفت‌سازی می‌پیوندد.

[کد منبع ←](src/sync.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/machines.webp" width="100%" alt="صفحه ماشین‌ها با دو ماشین از یک فضا، یکی با نشان macOS و دیگری با نشان Windows"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### یک کلیک برای هر عامل

`quipu ui` یک صفحه محلی برای خواندن و مدیریت حافظه باز می‌کند. در تنظیمات، برای Claude Code، Codex، OpenCode، Mistral Vibe یا Google Antigravity دکمه نصب را بزنید: هوک‌ها، سرور MCP و یک پاراگراف در دستورالعمل‌های عامل، با پشتیبان‌گیری از آنچه قبلاً بود.

[کد منبع ←](src/agents.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/settings.webp" width="100%" alt="بخش عامل‌ها در تنظیمات: پنج ردیف برای Claude Code، Codex، OpenCode، Mistral Vibe و Antigravity که هر کدام یک دکمه نصب دارد"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### اینکه چه کسی بنویسد با شماست

به‌طور پیش‌فرض یک مدل می‌نویسد: تصمیم‌ها، درس‌ها، اصلاح‌ها و یک خلاصه. یا فقط گفتگوها را نگه دارید و هیچ مدلی را فرا نخوانید. هر گزینه نشان می‌دهد از یک کار یکسان چه چیزی نگه می‌دارد و هزینه‌اش چقدر است.

[کد منبع ←](src/writer.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/writing.webp" width="100%" alt="بخش نوشتن در تنظیمات: چهار کاشی (یک مدل؛ گفتگوها، همراه با واژه‌های جستجو؛ گفتگوها و یادداشت‌های خود عامل؛ فقط گفتگوها) و نمونه‌ای از آنچه نگه داشته می‌شود"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### مجوز منتظر «بله»ی شماست

«مستقیم به main پوش کن» که یک بار گفته شده، قانونی برای همیشه نیست. هر چه شبیه مجوزی ماندگار باشد جدا نگه داشته می‌شود، هیچ عاملی آن را نمی‌بیند و فقط وقتی اجازه بدهید به کار می‌افتد.

[کد منبع ←](src/permission.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/permissions.webp" width="100%" alt="کارت مجوزها: دو مجوز که برقرار نیستند، هر کدام با گفتهٔ خود شخص، جایی که برقرار می‌شود و دکمه‌های اجازه نده و اجازه بده"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### زنجیره‌ای از مدل‌ها، با سقف

مدل‌ها از بالا به پایین امتحان می‌شوند تا یکی پاسخ دهد. هر مدل می‌تواند سقف فراخوانی خود را در ساعت و در روز داشته باشد و صفحه نشان می‌دهد چه اندازه از آن مصرف شده است.

[کد منبع ←](src/chain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/models.webp" width="100%" alt="صفحه مدل‌ها و هزینه: یک مدل اصلی و یک مدل پشتیبان با سقف فراخوانی‌هایش، و فراخوانی‌های هر روز"></picture>
</td>
</tr>
</table>

همچنین:

- **تاریخچه، نه بازنویسی.** رکوردها نسخه‌دار هستند: `quipu history` همه نسخه‌ها را فهرست می‌کند، `quipu restore` یکی را برمی‌گرداند و `quipu forget` یک رکورد را از هر پاسخ روی هر ماشین بیرون می‌کشد و متن آن را در تاریخچه نگه می‌دارد؛ `quipu erase` خود متن را برای همیشه پاک می‌کند.
- **کار و امور شخصی از بنیاد جدا.** یک *فضا* (space) پوشه، کلید، مخزن و زنجیره مدل مخصوص خود را دارد. هر پردازش دقیقاً یکی را باز می‌کند و هر فرمان `--space` را بدون مقدار پیش‌فرض می‌خواهد. فهرست‌های ممنوعه (`deny_remotes` و `deny_paths`) رویدادهای مخزن‌هایی را که نباید آنجا باشند پیش از رسیدن به دیسک دور می‌ریزند.
- **نشست‌های بسته‌شده.** نشستی که نام یک پوشه یا مخزن ممنوع را بیاورد بسته می‌شود: از آن پس هر کاری بکند، چیزی از حافظه نمی‌گیرد و ضبط هم نمی‌شود. `quipu status` نشست‌های بسته را همراه با زمان و قاعده فهرست می‌کند. فراخوانی‌ای که به‌موقع بررسی نشده باشد، نشست خود را فقط تا وقتی می‌بندد که پردازشی جداگانه آن را بررسی کند، معمولاً چند ثانیه. نشست تازه بی‌درنگ حافظه را دارد؛ برای باز کردن نشست بسته، صاحب آن در صفحه امنیت دکمه *باز کردن نشست* را می‌زند یا در ترمینال `quipu reopen --space <name> <session>` را اجرا می‌کند. دور از رایانه می‌توان این کار را با تلفن کرد: در همان صفحه بات Telegram خودتان را وصل کنید تا وقتی نشستی بسته می‌شود پیام بدهد و وقتی شما بگویید آن را باز کند. هیچ مسیر، پروژه یا متنی از کار به Telegram فرستاده نمی‌شود.
- **صفر crate در حافظه.** ذخیره‌سازی، فهرست، جست‌وجوی تمام‌متن، JSON، سرور MCP و سرور HTTP پشت صفحه همه اینجا با `std` نوشته شده‌اند. HTTPS از طریق `curl` سیستم انجام می‌شود.
- **هیچ رمزنگاری‌ای اینجا نوشته نشده.** رمزنگاری کار خود سیستم‌عامل است: CommonCrypto در macOS و BCrypt (CNG) در Windows، که با `extern` فراخوانی می‌شوند. کلید یک فایل خصوصی در پوشهٔ همان فضاست: `sync.key`. نسخهٔ پشتیبان یعنی یک کپی از پوشهٔ `~/.quipu`، همراه با کلیدها.
- **macOS و Windows هر دو درجه یک هستند.** آزمونی که فقط روی یکی از آن‌ها بگذرد، یک باگ است.

تنها استثنای «صفر crate»، خود صفحه است: `ui/` بسته‌ای جداست (Leptos که به WebAssembly کامپایل می‌شود) که فایل اجرایی حافظه نه به آن لینک می‌شود و نه به آن وابسته است. نگاه کنید به [DEPENDENCIES.md](DEPENDENCIES.md).

## حافظه برای برنامه خودتان

Quipu برای عامل‌های کدنویسی است. برای دستیاری که درون برنامه یا سایت شماست، ماژول جداگانه‌ای هست، **[quipu-embed](https://github.com/limeflash/quipu-embed)**: یک فایل WebAssembly و یک لایه نازک JavaScript، بدون هیچ وابستگی. آنچه شخص به دستیار می‌گوید را به‌صورت یادداشت‌های جدا به خاطر می‌سپارد که خود او می‌تواند آن‌ها را ببیند، تغییر دهد و برگرداند. یادداشت‌ها در پایگاه داده شما می‌مانند و مدل با کلید شما فراخوانی می‌شود. هنوز نسخه‌ای ابتدایی است: API آن تا 1.0 تغییر خواهد کرد.

## اعداد

هر ادعای کیفیت، عددی است از ابزار اندازه‌گیری داخلی (`quipu eval`). این اعداد **روی نشست‌های واقعی خود نویسنده اندازه‌گیری شده‌اند؛ مجموعه ارزیابی خصوصی است**. مبنای مقایسه، حافظه‌ای است که Quipu جای آن را گرفت، یک فورک از [engram](https://github.com/Gentleman-Programming/engram).

| | Quipu | مبنا |
|---|---|---|
| تأخیر هوک، p50 / p95، Windows (Edit، 4 KB) | 8.4 / 9.4 ms | 41 / 46 ms |
| تأخیر هوک، macOS، هر دسته رویداد | 2.5–3.9 ms در p50، زیر 5 ms در p95 | اندازه‌گیری نشده |
| جست‌وجو p95، 20,000 / 100,000 رکورد، Windows | 0.77 / 2.49 ms | اندازه‌گیری نشده |
| حذف راز: 28 راز کاشته‌شده × 4 نقطه ورود | 0 مورد به دیسک رسید؛ 0 مثبت کاذب از 31 | اندازه‌گیری نشده |
| بازیابی: درست / جزئی / نادرست / پیدا نشد | 146 / 34 / 29 / 31 از 240 | 21 / 20 / 0 / 7 از 48 |
| ممیزی 60 رکورد: مفید / نویز / تکراری | 46 / 14 / 0 | 45 / 11 / 4 |
| فراخوانی مدل و توکن ورودی | 156 فراخوانی (1.32 در هر نوبت)، 1.07 M توکن برای 118 نوبت | 112 فراخوانی، 0.72 M توکن در روز |
| جست‌وجوی کلیدواژه: پاسخ در 5 نتیجه اول | 92 % | اندازه‌گیری نشده |

آن‌ها را صادقانه بخوانید:

- **بازیابی، ممیزی و هزینه هم‌شرایط نیستند.** اعداد مبنا از مجموعه‌داده و پروتکلی دیگر آمده‌اند، پس شکل کلی را نشان می‌دهند، نه یک برد را. ردیف‌های Quipu اجراهای تکی روی شش نشست‌اند، با مدلی ارزان برای نوشتن و مدلی قوی‌تر برای داوری. Quipu پاسخ نادرست بیشتری از مبنا داد؛ بیشترشان واقعیت‌های کهنه‌شده‌اند.
- **تأخیر هوک** در Windows با آنتی‌ویروس بلادرنگ روشن اندازه‌گیری شد. عدد مبنا زودتر و نه کنار هم گرفته شد.
- **صرفه‌جویی توکن، نخستین عدد.** عاملی که 27 پرسش را فقط با حافظه پاسخ داد، حدود نصف توکن همان عامل فقط با فایل‌های پروژه مصرف کرد (به‌طور میانگین 3,515 در برابر 7,181) و دست‌کم به همان اندازه درست جواب داد (13 در برابر 11 پاسخ درست). یک اجرا، یک مدل عامل ارزان، دو پروژه: حکم نهایی نیست.

پروتکل‌ها، همه بازوها و تبصره‌ها در [docs/DESIGN.md §12](docs/DESIGN.md#12-eval-harness) آمده‌اند. مقایسه رودررو روی یک معیار عمومی برنامه‌ریزی شده، اما اجرا نشده است: [docs/benchmarks.md](docs/benchmarks.md).

<a id="install"></a>

## نصب

</div>

**macOS**

```sh
curl -fsSL https://raw.githubusercontent.com/limeflash/quipu/main/install.sh | sh
```

**Windows** (PowerShell)

```powershell
irm https://raw.githubusercontent.com/limeflash/quipu/main/install.ps1 | iex
```

<div dir="rtl">

اسکریپت آخرین [انتشار](https://github.com/limeflash/quipu/releases) را دانلود می‌کند، پیش از نصب هر چیز آن را با `SHA256SUMS.txt` می‌سنجد، `quipu` و صفحه‌اش را در `~/.local/bin` (`%USERPROFILE%\.local\bin`) می‌گذارد و فضای `personal` را می‌سازد.

**یا بگذارید عاملتان این کار را بکند.** به Claude Code، Codex، OpenCode یا Vibe بگویید:

</div>

> Install Quipu by following https://github.com/limeflash/quipu/blob/main/docs/install-for-agents.md

<div dir="rtl">

برنامه را نصب می‌کند، عامل‌هایی را که نام می‌برید وصل می‌کند و کلید مدل را برای تایپ کردن شما در صفحه می‌گذارد.

### آیا دانلود امن است؟

- هر انتشار از کامیت برچسب‌خورده، به‌صورت عمومی توسط [GitHub Actions](.github/workflows/release.yml) ساخته می‌شود و چیز دیگری بارگذاری نمی‌شود.
- `SHA256SUMS.txt` چکیده هر فایل را فهرست می‌کند؛ اسکریپت‌های نصب دانلودی را که نخواند رد می‌کنند.
- هر فایل گواهی ساخت امضاشده دارد: `gh attestation verify quipu-windows-x64.zip --repo limeflash/quipu` ثابت می‌کند که از گردش‌کار همین مخزن آمده است.
- هر فایل هنگام انتشار با VirusTotal اسکن می‌شود؛ پیوند گزارش‌ها در یادداشت‌های انتشار است.
- فایل‌های اجرایی هنوز با گواهی پولی امضای کد نشده‌اند، پس Windows SmartScreen ممکن است در نخستین اجرا هشدار بدهد.

</div>

<details>
<summary><b>ساخت از روی کد منبع</b></summary>

<div dir="rtl">

به Rust 1.100 و، برای صفحه وب، به `trunk` با هدف `wasm32-unknown-unknown` نیاز دارید.

</div>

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

<div dir="rtl">

پیش از کپی کردن حذف کنید: بازنویسی یک فایل اجرایی امضاشده در همان جا باعث می‌شود بی‌صدا کشته شود.

</div>

**Windows** (PowerShell)

```powershell
cargo build --release
cd ui; trunk build --release; cd ..
New-Item -ItemType Directory -Force "$env:USERPROFILE\.local\bin" | Out-Null
Copy-Item target\release\quipu.exe "$env:USERPROFILE\.local\bin\"
Copy-Item -Recurse -Force ui\dist "$env:USERPROFILE\.local\bin\ui"
```

<div dir="rtl">

`~/.local/bin` (`%USERPROFILE%\.local\bin`) را در `PATH` بگذارید. فایل‌های صفحه در `ui/` کنار فایل اجرایی قرار دارند.

</div>

</details>

<div dir="rtl">

**راه‌اندازی**

</div>

```sh
quipu ui --space personal
```

<div dir="rtl">

صفحه در مرورگر باز می‌شود. در تنظیمات، برای هر عاملی که استفاده می‌کنید **نصب** را بزنید و مدل و کلیدش را هم همان‌جا تنظیم کنید. از ترمینال، `quipu install <agent> --space personal` همین کار را می‌کند (`claude-code`، `codex`، `opencode`، `vibe`، `antigravity`) و `quipu agents --space personal` نشان می‌دهد چه چیزی وصل است.

| عامل | آنچه نصب وصل می‌کند |
|---|---|
| Claude Code | هوک‌ها، سرور MCP، یک پاراگراف در `CLAUDE.md` |
| Codex | هوک‌ها، سرور MCP، یک پاراگراف در `AGENTS.md` |
| OpenCode | یک افزونه، سرور MCP، یک پاراگراف در `AGENTS.md` |
| Mistral Vibe | هوک‌ها، سرور MCP، یک پاراگراف در `AGENTS.md` |
| Google Antigravity | هوک‌ها، سرور MCP، یک پاراگراف در `GEMINI.md`؛ پاسخ‌های عامل ضبط نمی‌شوند ([چه و چرا](docs/antigravity.md)) |

اگر ترجیح می‌دهید پیکربندی عامل را خودتان ویرایش کنید، `quipu setup --space personal` همان تنظیمات را چاپ می‌کند و چیزی را تغییر نمی‌دهد. برای افزودن ماشین دوم، روی اولی `quipu pair show` و روی دومی `quipu pair join` را اجرا کنید.

## فرمان‌ها

هر فرمان `--space <name>` می‌گیرد. `quipu` بدون آرگومان، راهنمای کامل را چاپ می‌کند.

| فرمان | کاری که می‌کند |
|---|---|
| `init` | یک فضا می‌سازد |
| `ui [--port N] [--no-open]` | حافظه را در مرورگر باز می‌کند؛ فقط محلی |
| `install <agent>` · `uninstall <agent>` · `agents` | یک عامل را وصل می‌کند (`claude-code`، `codex`، `opencode`، `vibe`، `antigravity`)، دوباره برمی‌دارد، آنچه وصل است را فهرست می‌کند |
| `setup` | تنظیماتی را که یک عامل را وصل می‌کنند چاپ می‌کند؛ چیزی را تغییر نمی‌دهد |
| `status` · `probe` | آنچه منتظر است و نوشته شده؛ هر پشتیبان مدل را آزمایش می‌کند |
| `search [--project K] [--strict] [--limit N] [--json] <query>` | در رکوردها جست‌وجو می‌کند؛ می‌گوید هر نتیجه چگونه پیدا شد |
| `get <id>` · `history <id>` | یک رکورد کامل؛ همه نسخه‌های آن |
| `restore <id> [--version N]` · `forget <id>` | نسخه‌ای قدیمی‌تر را جاری می‌کند؛ یک رکورد را از هر پاسخ بیرون می‌کشد |
| `permissions [<id>]` | آنچه منتظر «بله»ی شماست؛ با یک id، در ترمینال می‌پرسد که اجازه داده شود یا نه |
| `erase <id> [--keep ID,ID]` | متن یک رکورد را برای همیشه پاک می‌کند: نسخه‌هایش و گفت‌وشنودها، خلاصه‌ها و رویدادهای ذخیره‌شده‌ای که آن را دارند، اینجا، در مخزن مشترک و روی ماشین‌های دیگر. اول همه چیز را نشان می‌دهد و در ترمینال می‌پرسد. به نسخه‌های پشتیبان و رونوشت‌های خود عامل‌ها دسترسی ندارد |
| `add --kind … --title … --what …` | یک رکورد را دستی می‌نویسد (مثل بقیه، رازهایش حذف می‌شود) |
| `move --project <host/owner/repo> <session>…` | رکوردهای بدون پروژه یک نشست را زیر یک پروژه می‌گذارد |
| `sync` · `store check` | بسته‌ها را منتشر و دریافت می‌کند؛ مخزن را آزمایش می‌کند |
| `pair show` · `pair join` · `rotate --yes` | اجازه می‌دهد ماشینی دیگر به فضا بپیوندد؛ کلید تازه صادر می‌کند |
| `reindex` | فهرست جست‌وجو را از روی گزارش دوباره می‌سازد |
| `import engram <export.json>` | حافظه engram را از خروجی خودش وارد می‌کند |
| `import recallium [--map FILE] [--dry-run]` | خاطرات یک Recallium را که روی همین ماشین اجرا می‌شود تحویل می‌گیرد ([راهنما برای عامل](docs/MOVE-FROM-RECALLIUM.md)) |
| `import translate --next <n>` · `--apply <file>` · `--keep <id>…` | رکوردهایی که به زبان فضا نیستند منتظر ترجمه می‌مانند: گرفتن دسته‌ای از آن‌ها، برگرداندن ترجمه، و راه دادن برخی به همان شکلی که هستند |
| `export --out <file>` · `import quipu <file> [--own]` | رکوردهای جاری را در یک فایل متنی ساده، هر کدام در یک خط، بیرون می‌دهد و برمی‌گرداند؛ `--own` آنچه را دستی نوشته‌اید به نام خودتان نگه می‌دارد |
| `hook <agent>` · `context` · `mcp` · `remind` | آنچه عامل‌ها صدا می‌زنند: ضبط، بلوک شروع نشست، سرور MCP (stdio)، یک راهنمای اختیاری برای پرامپت |
| `drain [--dry-run]` | رویدادهای صف را به رکورد تبدیل می‌کند (معمولاً خودش شروع می‌شود) |
| `eval …` | ابزار اندازه‌گیری: تأخیر، حذف راز، کیفیت، بازیابی، هزینه |
| `version` | نسخه را چاپ می‌کند |

## چگونه کار می‌کند

</div>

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

<div dir="rtl">

1. **ضبط.** `quipu hook` یک بار داده هوک را می‌خواند، رازها را حذف می‌کند، یک فایل در صف می‌نویسد و خارج می‌شود.
2. **نوشتن.** در پایان یک نوبت، یک تخلیه‌کننده جداشده رویدادهای صف را از زنجیره مدل فضا عبور می‌دهد و اگر پشتیبانی پاسخ ندهد به بعدی می‌رود. آنچه مدل می‌نویسد اعتبارسنجی می‌شود، دوباره از راز پاک می‌شود و به گزارش افزوده می‌شود؛ رکورد موجود به‌جای نسخه تکراری، نسخه تازه می‌گیرد.
3. **بازیابی.** `quipu context` بلوک `<quipu-memory>` را در شروع نشست چاپ می‌کند. `quipu mcp` ابزارهای خواندن را ارائه می‌دهد: `mem_search`، `mem_get`، `mem_timeline`، `mem_projects`، `mem_status`؛ در فضایی با `writer = agent` همچنین `mem_note` که عامل با آن یادداشت نگه می‌دارد. رکوردها به‌صورت داده محصور و برچسب‌دار و فقط درون پروژه‌ای که به آن تعلق دارند برمی‌گردند.
4. **همگام‌سازی.** فضایی که مخزن و کلید دارد پس از یک تخلیه منتشر می‌کند و بسته‌های ماشین‌های دیگر را در شروع نشست و هر پنج دقیقه، تا وقتی عاملی باز است، می‌گیرد.

## طراحی

- [docs/DESIGN.md](docs/DESIGN.md): طراحی، هر تصمیم با منبع آن و آنچه رد شد؛ ابزار ارزیابی و هر اندازه‌گیری
- [docs/PLAN.md](docs/PLAN.md): برنامه پژوهش و مبناهای مقایسه
- [docs/benchmarks.md](docs/benchmarks.md): برنامه مقایسه رودررو روی معیارهای عمومی
- [docs/UI.md](docs/UI.md): صفحه وب
- [DEPENDENCIES.md](DEPENDENCIES.md): چرا crate نیست و استثناها
- [ROADMAP.md](ROADMAP.md): آنچه انجام شده و آنچه بعد می‌آید

## منابع الهام

هیچ کدی از این‌ها کپی نشده است. ایده‌ها گرفته شده‌اند و هر یادداشت می‌گوید چه چیزی گرفته شد، چه چیزی کنار گذاشته شد و چرا:

- [engram](https://github.com/Gentleman-Programming/engram): فایل اجرایی واحد، ابزارهای خواندن MCP، upsert بر اساس موضوع، جست‌وجوی لایه‌ای ([docs/engram.md](docs/engram.md))
- [Honcho](https://github.com/plastic-labs/honcho): رکوردهایی درباره کاربر، تلفیق در پس‌زمینه، پروتکل‌های ارزیابی ([docs/honcho.md](docs/honcho.md))
- [gbrain](https://github.com/garrytan/gbrain): سطوح اعتماد برای رکوردهایی که از متن بیرونی ساخته می‌شوند ([docs/gbrain.md](docs/gbrain.md))
- [mem0](https://github.com/mem0ai/mem0): تاریخچه فقط‌افزودنی به‌جای حذف ([docs/mem0.md](docs/mem0.md))

## مشارکت

نگاه کنید به [CONTRIBUTING.md](CONTRIBUTING.md). خلاصه‌اش: فقط `std`، بدون crate در خود حافظه؛ بدون رمزنگاری نوشته‌شده در اینجا؛ آزمون‌ها هم روی macOS و هم روی Windows می‌گذرند؛ ادعای کیفیت با عددی که پشتوانه آن است همراه می‌شود.

## مجوز

تحت یکی از دو مجوز Apache License 2.0 ([LICENSE-APACHE](LICENSE-APACHE)) یا MIT ([LICENSE-MIT](LICENSE-MIT)) و به انتخاب شما عرضه می‌شود.

</div>
