//! What the person decides, in Turkish: who writes the records and how
//! often, limits, a model on this computer, permissions, erasing, and what
//! waits (writing, slider, model_ops, permissions, erase, waiting).

pub const TABLE: &[(&str, &str)] = &[
    ("[ WRITING ]", "[ YAZIM ]"),
    (
        "What is recorded, how often, and what agents are given",
        "Neyin, ne sıklıkla kaydedildiği ve ajanlara ne verildiği",
    ),
    ("default", "varsayılan"),
    ("Who writes the records", "Kayıtları kim yazar"),
    (
        "Holds from the next turn. Records already written stay",
        "Sonraki turdan itibaren geçerlidir. Yazılmış kayıtlar kalır",
    ),
    ("A model", "Bir model"),
    (
        "Turns each piece of work into decisions, lessons, fixes and a summary.",
        "Her işi kararlara, derslere, düzeltmelere ve bir özete dönüştürür.",
    ),
    (
        "Costs calls to the models on Models and cost.",
        "Modeller ve maliyet bölümündeki modellere yapılan çağrılara mal olur.",
    ),
    ("Conversations, with search words", "Konuşmalar, arama sözcükleriyle"),
    (
        "Keeps what was asked and answered, failed commands and changed files. A model only adds search words.",
        "Sorulanı ve yanıtlananı, başarısız komutları ve değişen dosyaları saklar. Model yalnızca arama sözcükleri ekler.",
    ),
    (
        "Costs one short call for each exchange.",
        "Her karşılıklı konuşma için bir kısa çağrıya mal olur.",
    ),
    ("Conversations, and the agent's own notes", "Konuşmalar ve ajanın kendi notları"),
    (
        "Keeps the same, calls no model. The working agent writes down what matters itself. An experiment.",
        "Aynısını saklar, model çağırmaz. Önemli olanı çalışan ajan kendisi yazar. Bir deneydir.",
    ),
    (
        "Costs a little of the agent's own work. At most twelve notes per session, with Claude Code only. Start a new session for it to take effect.",
        "Ajanın kendi işinden biraz harcar. Oturum başına en fazla on iki not, yalnızca Claude Code ile. Geçerli olması için yeni bir oturum başlatın.",
    ),
    ("Conversations only", "Yalnızca konuşmalar"),
    (
        "Keeps what was asked and answered, failed commands and changed files. Calls no model.",
        "Sorulanı ve yanıtlananı, başarısız komutları ve değişen dosyaları saklar. Model çağırmaz.",
    ),
    ("Costs nothing.", "Hiçbir maliyeti yoktur."),
    (
        "Not kept: decisions, lessons and rules are not drawn from your work by themselves. What is recorded this way is not gone through again if you switch back.",
        "Saklanmayan: kararlar, dersler ve kurallar işinizden kendiliğinden çıkarılmaz. Geri dönerseniz bu şekilde kaydedilenler yeniden işlenmez.",
    ),
    ("How often records are written", "Kayıtlar ne sıklıkla yazılır"),
    (
        "Rarer rounds read more turns at once. Records appear later. The end of a session and a compacted conversation do not wait.",
        "Seyrek olduğunda bir seferde daha çok tur okunur, kayıtlar daha geç görünür. Oturum sonu ve sıkıştırılan konuşma beklemez.",
    ),
    ("Off: after every turn", "Kapalı: her turdan sonra"),
    ("Every minute|Every {n} minutes", "Her {n} dakikada bir"),
    ("Every hour|Every {n} hours", "Her {n} saatte bir"),
    ("minutes", "dakika"),
    ("characters", "karakter"),
    ("calls", "çağrı"),
    ("Size of the memory block", "Bellek bloğunun boyutu"),
    (
        "What an agent is given when a session starts. A larger block has room for more of your rules (up to 4,000 characters); every new session pays for it in tokens.",
        "Oturum başlarken ajana verilen içerik. Büyük blokta daha çok kuralınıza yer vardır (en fazla 4.000 karakter); her yeni oturum bunu token olarak öder.",
    ),
    ("{n} characters, about {tokens} tokens", "{n} karakter, yaklaşık {tokens} token"),
    ("Commands of helper agents that worked", "Yardımcı ajanların başarılı komutları"),
    (
        "Failed commands, prompts, reports and changed files are always kept. Claude Code only",
        "Başarısız komutlar, istemler, raporlar ve değişen dosyalar her zaman saklanır. Yalnızca Claude Code",
    ),
    ("Full", "Tam"),
    ("The command and what it printed.", "Komut ve çıktısı."),
    ("Short", "Kısa"),
    (
        "One line with the command. What it printed is not kept.",
        "Komutun tek satırı. Çıktısı saklanmaz.",
    ),
    ("Off", "Kapalı"),
    ("On", "Açık"),
    ("Nothing of it is kept.", "Hiçbir şey saklanmaz."),
    ("Memory on moving into a project", "Başka projeye geçince bellek"),
    ("Claude Code only", "Yalnızca Claude Code"),
    (
        "An agent has the memory of the project its session began in.",
        "Ajan, oturumunun başladığı projenin belleğine sahiptir.",
    ),
    (
        "When a session moves into another project, the agent is given that project's memory once, up to 1,600 characters. Each time costs tokens.",
        "Oturum başka projeye geçtiğinde ajana o projenin belleği bir kez verilir, en fazla 1.600 karakter. Her seferi token harcar.",
    ),
    (
        "Not saved. A number from {min} to {max}",
        "Kaydedilmedi. {min} ile {max} arasında bir sayı girin",
    ),
    ("Ollama on this computer", "Bu bilgisayardaki Ollama"),
    (
        "Nothing leaves this machine. Models that Ollama runs in its cloud are not accepted.",
        "Bu makineden hiçbir şey çıkmaz. Ollama'nın bulutunda çalışan modeller kabul edilmez.",
    ),
    (
        "Ollama does not answer on this computer (127.0.0.1:11434). Start it, or type a model's name.",
        "Bu bilgisayarda Ollama yanıt vermiyor (127.0.0.1:11434). Başlatın veya bir model adı yazın.",
    ),
    (
        "Ollama has no model on this computer yet. Get one with: ollama pull <model>",
        "Ollama'nın bu bilgisayarda henüz modeli yok. Almak için: ollama pull <model>",
    ),
    (
        "Longest time for one request, in seconds (up to 600)",
        "Bir isteğin en uzun süresi, saniye (en fazla 600)",
    ),
    (
        "What does not finish in time is tried again, then in smaller parts, and set aside after the third time in a row.",
        "Zamanında bitmeyen yeniden, sonra daha küçük parçalarla denenir; art arda üçüncü seferden sonra kenara ayrılır.",
    ),
    (
        "Full records from local models were found less exact than those of larger ones.",
        "Yerel modellerin tam kayıtları, büyük modellerinkinden daha az kesin bulundu.",
    ),
    (
        "On this computer a local model is better used for search words only.",
        "Bu bilgisayarda yerel modeli yalnızca arama sözcükleri için kullanmak daha iyidir.",
    ),
    ("Settings, Who writes the records →", "Ayarlar, Kayıtları kim yazar →"),
    (
        "Not used now: this space records without a model.",
        "Şu anda kullanılmıyor: bu alan model olmadan kayıt yapıyor.",
    ),
    ("None used", "Kullanılmıyor"),
    ("This space records without a model", "Bu alan model olmadan kayıt yapıyor"),
    ("Most calls an hour", "Saatte en çok çağrı"),
    ("Most calls in 24 hours", "24 saatte en çok çağrı"),
    (
        "Empty for no limit. What is over it waits and is worked off later.",
        "Boşsa sınır yoktur. Aşan kısım bekler ve sonra işlenir.",
    ),
    ("No limit", "Sınır yok"),
    ("{n} call an hour|{n} calls an hour", "Saatte {n} çağrı"),
    ("{n} call in 24 hours|{n} calls in 24 hours", "24 saatte {n} çağrı"),
    ("Limit saved", "Sınır kaydedildi"),
    (
        "Not saved. A limit is a number, or empty for no limit",
        "Kaydedilmedi. Sınır bir sayıdır; boşsa sınır yoktur",
    ),
    (
        "Not saved. The longest time is 1 to 600 seconds, or empty for 180",
        "Kaydedilmedi. En uzun süre 1 ile 600 saniye arasıdır; boşsa 180",
    ),
    ("Resting until {time}", "{time} saatine kadar dinleniyor"),
    ("24 hours", "24 saat"),
    ("Waiting", "Bekleyenler"),
    ("[ WAITING ]", "[ BEKLEYENLER ]"),
    (
        "{n} captured event waits for the limit of your models. It goes on at {time}, while an agent is open.|{n} captured events wait for the limit of your models. It goes on at {time}, while an agent is open.",
        "{n} yakalanan olay modellerinizin sınırını bekliyor. Bir ajan açıksa {time} saatinde sürer.",
    ),
    (
        "{n} captured event waits for the next round at {time}.|{n} captured events wait for the next round at {time}.",
        "{n} yakalanan olay {time} saatindeki sonraki turu bekliyor.",
    ),
    ("The oldest waits since {time}.", "En eskisi {time} saatinden beri bekliyor."),
    ("What was asked and answered is recorded already.", "Sorulan ve yanıtlanan zaten kaydedildi."),
    (
        "{n} imported record is not in this space's language and waits for a translation. Search does not find it yet.|{n} imported records are not in this space's language and wait for a translation. Search does not find them yet.",
        "{n} içe aktarılan kayıt bu alanın dilinde değil ve çeviri bekliyor. Arama henüz bulmuyor.",
    ),
    (
        "Ask your agent to translate the waiting imported records. It uses this command:",
        "Ajanınızdan bekleyen içe aktarılmış kayıtları çevirmesini isteyin. Şu komutu kullanır:",
    ),
    ("Update", "Güncelle"),
    ("Permissions", "İzinler"),
    (
        "Something you said reads like a lasting permission. It counts only if you say yes.",
        "Söylediğiniz bir şey kalıcı izin gibi görünüyor. Yalnızca evet derseniz geçerli olur.",
    ),
    (
        "Not in force. Should every agent be allowed this, in every project, from now on?",
        "Yürürlükte değil. Bundan sonra her ajana, her projede buna izin verilsin mi?",
    ),
    (
        "In force. It was recorded without asking you. Keep it?",
        "Yürürlükte. Size sorulmadan kaydedildi. Kalsın mı?",
    ),
    ("You said no. It will not be suggested again.", "Hayır dediniz. Yeniden önerilmeyecek."),
    ("Yes, always", "Evet, her zaman"),
    ("Keep", "Kalsın"),
    ("Take out", "Kaldır"),
    ("Allow after all", "Yine de izin ver"),
    ("A yes replaces: {titles}", "Evet derseniz şunun yerine geçer: {titles}"),
    ("Open the session", "Oturumu aç"),
    ("Refused ({n})", "Reddedilenler ({n})"),
    (
        "{n} saved suggestion cannot be read (folder state/permissions).|{n} saved suggestions cannot be read (folder state/permissions).",
        "{n} kayıtlı öneri okunamıyor (state/permissions klasörü).",
    ),
    ("Erase for good…", "Kalıcı olarak sil…"),
    ("Erase for good", "Kalıcı olarak sil"),
    ("Erase this record for good", "Bu kaydı kalıcı olarak sil"),
    (
        "Delete takes the record out of every answer and can be undone; its text stays in the history. Erase removes the text itself.",
        "Sil, kaydı bütün yanıtlardan çıkarır ve geri alınabilir; metni geçmişte kalır. Kalıcı silme metnin kendisini kaldırır.",
    ),
    (
        "Erased here, in the shared store and on your other machines after their next sync:",
        "Burada, ortak depoda ve sonraki eşitlemeden sonra diğer makinelerinizde silinecek:",
    ),
    ("{n} stored event|{n} stored events", "{n} saklanan olay"),
    ("{n} version|{n} versions", "{n} sürüm"),
    ("Other files:", "Diğer dosyalar:"),
    ("These hold the same text and stay:", "Bunlar aynı metni içerir ve kalır:"),
    (
        "Of the same session. They may say the same in other words, and stay:",
        "Aynı oturumdan. Aynı şeyi başka sözlerle söyleyebilirler ve kalırlar:",
    ),
    (
        "A word or phrase that must go wherever it is, such as a leaked password (optional)",
        "Nerede olursa olsun gitmesi gereken sözcük veya ifade, örneğin sızmış bir parola (isteğe bağlı)",
    ),
    ("Look again", "Yeniden bak"),
    ("Working…", "Çalışıyor…"),
    (
        "This cannot be undone. Type the record's title to erase it:",
        "Bu geri alınamaz. Silmek için kaydın başlığını yazın:",
    ),
    ("Erased:", "Silindi:"),
    (
        "Out of reach: Time Machine and other backups, old versions a disk or a store's provider keeps, the agents' own transcripts, what was already sent to a model, files you made yourself, and a machine that does not sync again. A password that was in it has to be changed all the same.",
        "Erişilemeyenler: Time Machine ve diğer yedekler, diskin veya depo sağlayıcısının tuttuğu eski sürümler, ajanların kendi dökümleri, modele zaten gönderilenler, kendi oluşturduğunuz dosyalar ve bir daha eşitlenmeyen makine. İçinde geçen parola yine de değiştirilmelidir.",
    ),
    ("Noted by the agent while it worked", "Ajan çalışırken not aldı"),
    ("agent's note", "ajan notu"),
    ("Outdated", "Eski"),
    (
        "Needs an update: {outdated}. Run: {repair}",
        "Güncelleme gerekli: {outdated}. Çalıştırın: {repair}",
    ),
    ("Needs an update: {outdated}.", "Güncelleme gerekli: {outdated}."),
    (
        "Then press Update for Claude Code above: its instructions change.",
        "Ardından yukarıda Claude Code için Güncelle'ye basın: yönergeleri değişir.",
    ),
    (
        "Not in force. Should this stand as a record of {project}, where every agent reads it?",
        "Yürürlükte değil. Her ajanın okuduğu {project} kaydı olarak kalsın mı?",
    ),
    ("from an import", "içe aktarmadan"),
    ("noted by the agent while it worked", "ajan çalışırken not aldı"),
    ("from your export, written by hand", "dışa aktarımınızdan, elle yazılmış"),
    ("Recording without a model", "Modelsiz kaydediliyor"),
    ("[ RECORDS IN 24 H ]", "[ 24 SAATTEKİ KAYITLAR ]"),
    (
        "model calls: {calls}, tokens in: {input}, out: {output}",
        "model çağrısı: {calls}, giren token: {input}, çıkan: {output}",
    ),
    (
        "{n} old session waits behind live work.|{n} old sessions wait behind live work.",
        "{n} eski oturum, süren işin arkasında bekliyor.",
    ),
    ("To stop:", "Durdurmak için:"),
    (
        "Old transcripts of these sessions will not be imported again.",
        "Bu oturumların eski dökümleri bir daha içe aktarılmaz.",
    ),
];
