//! What the person decides, in Persian: who writes the records and how
//! often, limits, a model on this computer, permissions, erasing, and what
//! waits (writing, slider, model_ops, permissions, erase, waiting).

pub const TABLE: &[(&str, &str)] = &[
    ("[ WRITING ]", "[ نوشتن ]"),
    (
        "What is recorded, how often, and what agents are given",
        "چه چیزی و هر چند وقت ثبت می‌شود و به عامل‌ها چه داده می‌شود",
    ),
    ("default", "پیش‌فرض"),
    ("Who writes the records", "چه کسی رکوردها را می‌نویسد"),
    (
        "Holds from the next turn. Records already written stay",
        "از نوبت بعدی اعمال می‌شود. رکوردهای نوشته‌شده می‌مانند",
    ),
    ("A model", "یک مدل"),
    (
        "Turns each piece of work into decisions, lessons, fixes and a summary.",
        "هر بخش از کار را به تصمیم‌ها، درس‌ها، اصلاح‌ها و یک خلاصه تبدیل می‌کند.",
    ),
    (
        "Costs calls to the models on Models and cost.",
        "هزینهٔ آن فراخوانی مدل‌های بخش «مدل‌ها و هزینه» است.",
    ),
    ("Conversations, with search words", "گفتگوها، همراه با واژه‌های جستجو"),
    (
        "Keeps what was asked and answered, failed commands and changed files. A model only adds search words.",
        "پرسش‌ها و پاسخ‌ها، فرمان‌های ناموفق و پرونده‌های تغییرکرده را نگه می‌دارد. مدل فقط واژه‌های جستجو می‌افزاید.",
    ),
    ("Costs one short call for each exchange.", "برای هر رفت‌وبرگشت یک فراخوانی کوتاه هزینه دارد."),
    ("Conversations, and the agent's own notes", "گفتگوها و یادداشت‌های خود عامل"),
    (
        "Keeps the same, calls no model. The working agent writes down what matters itself. An experiment.",
        "همان‌ها را نگه می‌دارد و مدلی را فرا نمی‌خواند. عاملِ در حال کار، خودش موارد مهم را می‌نویسد. یک آزمایش است.",
    ),
    (
        "Costs a little of the agent's own work. At most twelve notes per session, with Claude Code only. Start a new session for it to take effect.",
        "اندکی از کار خود عامل را می‌گیرد. حداکثر دوازده یادداشت در هر نشست و فقط با Claude Code. برای اعمال شدن، نشست تازه‌ای آغاز کنید.",
    ),
    ("Conversations only", "فقط گفتگوها"),
    (
        "Keeps what was asked and answered, failed commands and changed files. Calls no model.",
        "پرسش‌ها و پاسخ‌ها، فرمان‌های ناموفق و پرونده‌های تغییرکرده را نگه می‌دارد. مدلی را فرا نمی‌خواند.",
    ),
    ("Costs nothing.", "هزینه‌ای ندارد."),
    (
        "Not kept: decisions, lessons and rules are not drawn from your work by themselves. What is recorded this way is not gone through again if you switch back.",
        "نگه داشته نمی‌شود: تصمیم‌ها، درس‌ها و قاعده‌ها خودبه‌خود از کار شما استخراج نمی‌شوند. اگر برگردید، آنچه این‌گونه ثبت شده دوباره بررسی نمی‌شود.",
    ),
    ("How often records are written", "رکوردها هر چند وقت نوشته می‌شوند"),
    (
        "Rarer rounds read more turns at once. Records appear later. The end of a session and a compacted conversation do not wait.",
        "هرچه کمتر باشد، هر بار نوبت‌های بیشتری خوانده می‌شود و رکوردها دیرتر پدیدار می‌شوند. پایان نشست و فشرده شدن گفتگو منتظر نمی‌مانند.",
    ),
    ("Off: after every turn", "خاموش: پس از هر نوبت"),
    ("Every minute|Every {n} minutes", "هر {n} دقیقه"),
    ("Every hour|Every {n} hours", "هر {n} ساعت"),
    ("minutes", "دقیقه"),
    ("characters", "نویسه"),
    ("calls", "فراخوانی"),
    ("Size of the memory block", "اندازهٔ بلوک حافظه"),
    (
        "What an agent is given when a session starts. A larger block has room for more of your rules (up to 4,000 characters); every new session pays for it in tokens.",
        "آنچه هنگام آغاز نشست به عامل داده می‌شود. بلوک بزرگ‌تر جای بیشتری برای قاعده‌های شما دارد (تا ۴۰۰۰ نویسه) و هر نشست تازه هزینهٔ آن را با توکن می‌پردازد.",
    ),
    ("{n} characters, about {tokens} tokens", "{n} نویسه، حدود {tokens} توکن"),
    ("Commands of helper agents that worked", "فرمان‌های موفق عامل‌های کمکی"),
    (
        "Failed commands, prompts, reports and changed files are always kept. Claude Code only",
        "فرمان‌های ناموفق، درخواست‌ها، گزارش‌ها و پرونده‌های تغییرکرده همیشه نگه داشته می‌شوند. فقط Claude Code",
    ),
    ("Full", "کامل"),
    ("The command and what it printed.", "فرمان و خروجی آن."),
    ("Short", "کوتاه"),
    (
        "One line with the command. What it printed is not kept.",
        "یک خط با فرمان. خروجی آن نگه داشته نمی‌شود.",
    ),
    ("Off", "خاموش"),
    ("On", "روشن"),
    ("Nothing of it is kept.", "چیزی از آن نگه داشته نمی‌شود."),
    ("Memory on moving into a project", "حافظه هنگام رفتن به پروژهٔ دیگر"),
    ("Claude Code only", "فقط Claude Code"),
    (
        "An agent has the memory of the project its session began in.",
        "عامل حافظهٔ پروژه‌ای را دارد که نشستش در آن آغاز شده است.",
    ),
    (
        "When a session moves into another project, the agent is given that project's memory once, up to 1,600 characters. Each time costs tokens.",
        "وقتی نشست به پروژهٔ دیگری می‌رود، حافظهٔ آن پروژه یک بار به عامل داده می‌شود، تا ۱۶۰۰ نویسه. هر بار توکن مصرف می‌شود.",
    ),
    ("Not saved. A number from {min} to {max}", "ذخیره نشد. عددی از {min} تا {max}"),
    ("Ollama on this computer", "Ollama روی این رایانه"),
    (
        "Nothing leaves this machine. Models that Ollama runs in its cloud are not accepted.",
        "چیزی از این دستگاه بیرون نمی‌رود. مدل‌هایی که Ollama در ابر خود اجرا می‌کند پذیرفته نمی‌شوند.",
    ),
    (
        "Ollama does not answer on this computer (127.0.0.1:11434). Start it, or type a model's name.",
        "Ollama روی این رایانه پاسخ نمی‌دهد (127.0.0.1:11434). آن را اجرا کنید یا نام مدلی را بنویسید.",
    ),
    (
        "Ollama has no model on this computer yet. Get one with: ollama pull <model>",
        "Ollama هنوز مدلی روی این رایانه ندارد. برای گرفتن: ollama pull <model>",
    ),
    (
        "Longest time for one request, in seconds (up to 600)",
        "بیشترین زمان یک درخواست، به ثانیه (تا ۶۰۰)",
    ),
    (
        "What does not finish in time is tried again, then in smaller parts, and set aside after the third time in a row.",
        "آنچه به‌موقع تمام نشود دوباره، سپس در بخش‌های کوچک‌تر امتحان می‌شود و پس از سومین بارِ پیاپی کنار گذاشته می‌شود.",
    ),
    (
        "Full records from local models were found less exact than those of larger ones.",
        "رکوردهای کامل مدل‌های محلی کم‌دقت‌تر از مدل‌های بزرگ‌تر بوده‌اند.",
    ),
    (
        "On this computer a local model is better used for search words only.",
        "روی این رایانه بهتر است مدل محلی فقط برای واژه‌های جستجو به کار رود.",
    ),
    ("Settings, Who writes the records →", "تنظیمات، چه کسی رکوردها را می‌نویسد ←"),
    (
        "Not used now: this space records without a model.",
        "اکنون به کار نمی‌روند: این فضا بدون مدل ثبت می‌کند.",
    ),
    ("None used", "بدون استفاده"),
    ("This space records without a model", "این فضا بدون مدل ثبت می‌کند"),
    ("Most calls an hour", "بیشترین فراخوانی در ساعت"),
    ("Most calls in 24 hours", "بیشترین فراخوانی در ۲۴ ساعت"),
    (
        "Empty for no limit. What is over it waits and is worked off later.",
        "خالی یعنی بدون سقف. آنچه از آن بگذرد منتظر می‌ماند و بعداً انجام می‌شود.",
    ),
    ("No limit", "بدون سقف"),
    ("{n} call an hour|{n} calls an hour", "{n} فراخوانی در ساعت"),
    ("{n} call in 24 hours|{n} calls in 24 hours", "{n} فراخوانی در ۲۴ ساعت"),
    ("Limit saved", "سقف ذخیره شد"),
    (
        "Not saved. A limit is a number, or empty for no limit",
        "ذخیره نشد. سقف یک عدد است، یا خالی برای بدون سقف",
    ),
    (
        "Not saved. The longest time is 1 to 600 seconds, or empty for 180",
        "ذخیره نشد. بیشترین زمان ۱ تا ۶۰۰ ثانیه است، یا خالی برای ۱۸۰",
    ),
    ("Resting until {time}", "تا {time} در استراحت"),
    ("24 hours", "۲۴ ساعت"),
    ("Waiting", "در انتظار"),
    ("[ WAITING ]", "[ در انتظار ]"),
    (
        "{n} captured event waits for the limit of your models. It goes on at {time}, while an agent is open.|{n} captured events wait for the limit of your models. It goes on at {time}, while an agent is open.",
        "{n} رویداد ثبت‌شده منتظر سقف مدل‌های شماست. اگر عاملی باز باشد، در {time} ادامه می‌یابد.",
    ),
    (
        "{n} captured event waits for the next round at {time}.|{n} captured events wait for the next round at {time}.",
        "{n} رویداد ثبت‌شده منتظر دور بعدی در {time} است.",
    ),
    ("The oldest waits since {time}.", "قدیمی‌ترین از {time} منتظر است."),
    (
        "What was asked and answered is recorded already.",
        "پرسش‌ها و پاسخ‌ها همین حالا ثبت شده‌اند.",
    ),
    (
        "{n} imported record is not in this space's language and waits for a translation. Search does not find it yet.|{n} imported records are not in this space's language and wait for a translation. Search does not find them yet.",
        "{n} رکورد واردشده به زبان این فضا نیست و منتظر ترجمه است. جستجو هنوز آن را نمی‌یابد.",
    ),
    (
        "Ask your agent to translate the waiting imported records. It uses this command:",
        "از عامل خود بخواهید رکوردهای واردشدهٔ منتظر را ترجمه کند. از این فرمان استفاده می‌کند:",
    ),
    ("Update", "به‌روزرسانی"),
    ("Permissions", "مجوزها"),
    (
        "Something you said reads like a lasting permission. It counts only if you say yes.",
        "چیزی که گفته‌اید شبیه مجوزی دائمی است. فقط اگر بله بگویید به حساب می‌آید.",
    ),
    (
        "Not in force. Should every agent be allowed this, in every project, from now on?",
        "در حال اجرا نیست. آیا از این پس به همهٔ عامل‌ها در همهٔ پروژه‌ها این اجازه داده شود؟",
    ),
    (
        "In force. It was recorded without asking you. Keep it?",
        "در حال اجراست. بدون پرسیدن از شما ثبت شده است. نگه داشته شود؟",
    ),
    ("You said no. It will not be suggested again.", "نه گفتید. دوباره پیشنهاد نمی‌شود."),
    ("Yes, always", "بله، همیشه"),
    ("Keep", "نگه دار"),
    ("Take out", "بردار"),
    ("Allow after all", "با این حال اجازه بده"),
    ("A yes replaces: {titles}", "بله جایگزین این می‌شود: {titles}"),
    ("Open the session", "باز کردن نشست"),
    ("Refused ({n})", "ردشده ({n})"),
    (
        "{n} saved suggestion cannot be read (folder state/permissions).|{n} saved suggestions cannot be read (folder state/permissions).",
        "{n} پیشنهاد ذخیره‌شده خوانده نمی‌شود (پوشهٔ state/permissions).",
    ),
    ("Erase for good…", "پاک کردن برای همیشه…"),
    ("Erase for good", "پاک کردن برای همیشه"),
    ("Erase this record for good", "پاک کردن این رکورد برای همیشه"),
    (
        "Delete takes the record out of every answer and can be undone; its text stays in the history. Erase removes the text itself.",
        "«حذف» رکورد را از همهٔ پاسخ‌ها برمی‌دارد و برگشت‌پذیر است؛ متنش در تاریخچه می‌ماند. «پاک کردن» خود متن را از میان می‌برد.",
    ),
    (
        "Erased here, in the shared store and on your other machines after their next sync:",
        "اینجا، در انبار مشترک و پس از همگام‌سازی بعدی در دستگاه‌های دیگرتان پاک می‌شود:",
    ),
    ("{n} stored event|{n} stored events", "{n} رویداد ذخیره‌شده"),
    ("{n} version|{n} versions", "{n} نسخه"),
    ("Other files:", "پرونده‌های دیگر:"),
    ("These hold the same text and stay:", "این‌ها همان متن را دارند و می‌مانند:"),
    (
        "Of the same session. They may say the same in other words, and stay:",
        "از همان نشست. شاید همان را با واژه‌های دیگر بگویند و می‌مانند:",
    ),
    (
        "A word or phrase that must go wherever it is, such as a leaked password (optional)",
        "واژه یا عبارتی که هر جا هست باید برود، مانند گذرواژهٔ لورفته (اختیاری)",
    ),
    ("Look again", "دوباره ببین"),
    ("Working…", "در حال انجام…"),
    (
        "This cannot be undone. Type the record's title to erase it:",
        "این کار برگشت‌پذیر نیست. برای پاک کردن، عنوان رکورد را بنویسید:",
    ),
    ("Erased:", "پاک شد:"),
    (
        "Out of reach: Time Machine and other backups, old versions a disk or a store's provider keeps, the agents' own transcripts, what was already sent to a model, files you made yourself, and a machine that does not sync again. A password that was in it has to be changed all the same.",
        "دور از دسترس: Time Machine و پشتیبان‌های دیگر، نسخه‌های قدیمی که دیسک یا ارائه‌دهندهٔ انبار نگه می‌دارد، رونوشت‌های خود عامل‌ها، آنچه پیش‌تر به مدل فرستاده شده، پرونده‌هایی که خودتان ساخته‌اید و دستگاهی که دیگر همگام نمی‌شود. گذرواژه‌ای که در آن بوده در هر حال باید عوض شود.",
    ),
    ("Noted by the agent while it worked", "عامل هنگام کار یادداشت کرده است"),
    ("agent's note", "یادداشت عامل"),
    ("Outdated", "قدیمی"),
    (
        "Needs an update: {outdated}. Run: {repair}",
        "به‌روزرسانی لازم است: {outdated}. اجرا کنید: {repair}",
    ),
    ("Needs an update: {outdated}.", "به‌روزرسانی لازم است: {outdated}."),
    (
        "Then press Update for Claude Code above: its instructions change.",
        "سپس در بالا برای Claude Code «به‌روزرسانی» را بزنید: دستورهایش عوض می‌شود.",
    ),
    (
        "Not in force. Should this stand as a record of {project}, where every agent reads it?",
        "برقرار نیست. آیا به‌عنوان رکورد {project} بماند که هر عاملی آن را می‌خواند؟",
    ),
    ("from an import", "از درون‌برد"),
    ("noted by the agent while it worked", "عامل هنگام کار یادداشت کرده است"),
    ("from your export, written by hand", "از برون‌برد شما، دست‌نویس"),
    ("Recording without a model", "ثبت بدون مدل"),
    ("[ RECORDS IN 24 H ]", "[ رکوردهای ۲۴ ساعت ]"),
    (
        "model calls: {calls}, tokens in: {input}, out: {output}",
        "فراخوانی مدل: {calls}، توکن ورودی: {input}، خروجی: {output}",
    ),
    (
        "{n} old session waits behind live work.|{n} old sessions wait behind live work.",
        "{n} نشست قدیمی پشت کار جاری منتظر است.",
    ),
    ("To stop:", "برای توقف:"),
    (
        "Old transcripts of these sessions will not be imported again.",
        "رونوشت‌های قدیمی این نشست‌ها دیگر درون‌برد نمی‌شوند.",
    ),
];
