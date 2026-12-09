//! Russian for the Storage and sync screen. `(English text, Russian text)`;
//! the English is exactly what `screens/storage.rs` gives to `tr`, `tf` or
//! `tn`. The bold parts of the instructions are marked `**` in both; the
//! names of the provider's own buttons stay as the provider writes them.

pub const TABLE: &[(&str, &str)] = &[
    // The title and the three boxes
    ("Storage and sync", "Хранилище и синхронизация"),
    (
        "The store of a work space must be a work store. This page cannot check that, so check it yourself",
        "Хранилище рабочего пространства должно быть рабочим. Эта страница не может это проверить, так что проверьте сами",
    ),
    ("This machine", "Эта машина"),
    (
        "{n} record|{n} records",
        "{n} запись|{n} записи|{n} записей",
    ),
    (
        "sealed here before leaving",
        "запечатывается здесь перед отправкой",
    ),
    ("Store", "Хранилище"),
    (
        "nothing leaves this machine",
        "ничего не покидает эту машину",
    ),
    ("Other machines", "Другие машины"),
    ("Not reachable", "Недоступно"),
    ("{n} paired", "Сопряжено: {n}"),
    ("Ready to pair", "Готово к сопряжению"),
    ("needs a store first", "сначала нужно хранилище"),
    ("none paired yet", "пока никого нет"),
    (
        "The store only ever holds sealed packs it cannot read",
        "В хранилище лежат только запечатанные пакеты, которые оно не может прочитать",
    ),
    (
        "Your other machines read and write the same memory through a store. Everything is sealed on this machine before it leaves",
        "Ваши другие машины читают и пишут ту же память через хранилище. Всё запечатывается на этой машине до отправки",
    ),
    // State of the store
    (
        "The keys are no longer accepted",
        "Ключи больше не принимаются",
    ),
    ("The folder is gone", "Папки больше нет"),
    ("The bucket is gone", "Бакета больше нет"),
    (
        "No network. Local work continues",
        "Нет сети. Локальная работа продолжается",
    ),
    ("The last cycle failed", "Последний цикл не удался"),
    ("No store", "Нет хранилища"),
    (
        "Connected, first upload running",
        "Подключено, идёт первая выгрузка",
    ),
    ("Connected and in sync", "Подключено, всё синхронизировано"),
    ("None yet", "Пока нет"),
    ("Folder", "Папка"),
    // Choosing a store
    ("Kind of store", "Вид хранилища"),
    ("Bucket", "Бакет"),
    ("recommended", "рекомендуем"),
    (
        "An S3-compatible bucket at any provider. Nothing to keep running",
        "Бакет, совместимый с S3, у любого провайдера. Ничего не нужно держать запущенным",
    ),
    (
        "A path both machines already see, such as a synced drive",
        "Путь, который уже видят обе машины, например синхронизируемый диск",
    ),
    ("Quipu server", "Сервер Quipu"),
    ("later", "позже"),
    (
        "A small program on a host of yours. Not available yet",
        "Небольшая программа на вашем хосте. Пока недоступно",
    ),
    // The bucket card
    ("Where is the bucket?", "Где бакет?"),
    ("Provider", "Провайдер"),
    ("Other S3-compatible", "Другой, совместимый с S3"),
    ("Other", "Другой"),
    ("What it costs", "Сколько стоит"),
    (
        "Nothing, most likely. This space is {size}, and a year of use stays inside the free allowance",
        "Скорее всего, ничего. Это пространство занимает {size}, и год использования укладывается в бесплатный лимит",
    ),
    ("What the provider sees", "Что видит провайдер"),
    ("File names like ", "Имена файлов вроде "),
    (
        ", sizes and times. Never a word of text",
        ", размеры и время. Ни слова текста",
    ),
    ("One piece of advice", "Один совет"),
    (
        "Make a key for this bucket only, not one for the whole account",
        "Сделайте ключ только для этого бакета, а не для всего аккаунта",
    ),
    ("Do this at {provider}", "Что сделать в {provider}"),
    ("Open R2", "Открыть R2"),
    ("API tokens", "API-токены"),
    ("Open buckets", "Открыть бакеты"),
    ("Application keys", "Ключи приложений"),
    ("Open S3", "Открыть S3"),
    ("Open IAM", "Открыть IAM"),
    ("Then paste here", "Затем вставьте сюда"),
    (
        "Button names are to be checked against the provider's pages and dated here before release",
        "Названия кнопок нужно сверить со страницами провайдера и датировать здесь до релиза",
    ),
    (
        "checked once more, then connected",
        "проверяется ещё раз, затем подключается",
    ),
    // Instructions: Cloudflare R2
    (
        "In the Cloudflare dashboard open **R2 Object Storage** and press **Create bucket**. Any name works.",
        "В панели Cloudflare откройте **R2 Object Storage** и нажмите **Create bucket**. Подойдёт любое имя.",
    ),
    (
        "On the same page copy the **Account ID**.",
        "Там же скопируйте **Account ID**.",
    ),
    (
        "Open **Manage API tokens**, press **Create API token**, choose **Object Read & Write** and limit it to this one bucket.",
        "Откройте **Manage API tokens**, нажмите **Create API token**, выберите **Object Read & Write** и ограничьте токен этим одним бакетом.",
    ),
    (
        "Cloudflare shows an **Access Key ID** and a **Secret Access Key** once. Paste both before closing that page.",
        "Cloudflare один раз показывает **Access Key ID** и **Secret Access Key**. Вставьте оба, пока страница не закрыта.",
    ),
    ("Token created", "Токен создан"),
    // Instructions: Backblaze B2
    (
        "In Backblaze open **Buckets** and press **Create a Bucket**. Set the files to **Private**.",
        "В Backblaze откройте **Buckets** и нажмите **Create a Bucket**. Файлы сделайте **Private**.",
    ),
    (
        "The bucket card shows its **Endpoint**. Copy it. The region is the part after s3.",
        "На карточке бакета указан его **Endpoint**. Скопируйте его. Регион — часть после s3.",
    ),
    ("Bucket card", "Карточка бакета"),
    (
        "Open **Application Keys** and press **Add a New Application Key**. Allow this bucket only, with **Read and Write**.",
        "Откройте **Application Keys** и нажмите **Add a New Application Key**. Разрешите только этот бакет, с доступом **Read and Write**.",
    ),
    (
        "**keyID** is the access key ID. **applicationKey** is the secret, shown once.",
        "**keyID** — это ID ключа доступа. **applicationKey** — секрет, он показывается один раз.",
    ),
    ("Key created", "Ключ создан"),
    // Instructions: Amazon S3
    (
        "In the S3 console press **Create bucket**. Leave **Block all public access** on, and note the region.",
        "В консоли S3 нажмите **Create bucket**. Оставьте включённым **Block all public access** и запомните регион.",
    ),
    (
        "In IAM create a user and attach this policy. It allows this one bucket and nothing else.",
        "В IAM создайте пользователя и привяжите к нему эту политику. Она разрешает только этот бакет и ничего больше.",
    ),
    (
        "For that user press **Create access key**. Copy the **Access key** and the **Secret access key**.",
        "Для этого пользователя нажмите **Create access key**. Скопируйте **Access key** и **Secret access key**.",
    ),
    // Instructions: another provider
    (
        "Make a private bucket and note the address the service gives for S3 access.",
        "Создайте приватный бакет и запишите адрес, который сервис выдаёт для доступа по S3.",
    ),
    (
        "Make a key that can list the bucket and read, write and delete its objects. In S3 terms that is this policy.",
        "Сделайте ключ, который может перечислять бакет, читать, записывать и удалять его объекты. На языке S3 это такая политика.",
    ),
    (
        "Paste the ID of the key and its secret.",
        "Вставьте ID ключа и его секрет.",
    ),
    ("Copied", "Скопировано"),
    ("Copy the policy", "Скопировать политику"),
    ("Hide the prefix", "Скрыть префикс"),
    (
        "Sharing the bucket with other things? Add a prefix",
        "Бакет общий с другими данными? Добавьте префикс",
    ),
    (
        "Nothing to paste for this step",
        "На этом шаге вставлять нечего",
    ),
    // The fields
    ("Account ID", "ID аккаунта"),
    ("32 letters and digits", "32 буквы и цифры"),
    ("The endpoint is built from it", "Эндпоинт строится из него"),
    ("Endpoint", "Эндпоинт"),
    (
        "The address of the service, starting with https://",
        "Адрес сервиса, начинается с https://",
    ),
    ("Region", "Регион"),
    ("As the provider writes it", "Так, как пишет провайдер"),
    ("Bucket name", "Имя бакета"),
    (
        "Exactly as the provider shows it",
        "Точно так, как показывает провайдер",
    ),
    ("Prefix", "Префикс"),
    ("optional", "необязательно"),
    (
        "Only for a bucket shared with other things",
        "Только для бакета, в котором лежит что-то ещё",
    ),
    ("Access key ID", "ID ключа доступа"),
    (
        "Backblaze calls it keyID",
        "В Backblaze он называется keyID",
    ),
    (
        "Not secret. Shown later with all but four characters hidden",
        "Не секрет. Дальше показывается, но видны только четыре последних символа",
    ),
    ("Secret access key", "Секретный ключ доступа"),
    (
        "Backblaze calls it applicationKey",
        "В Backblaze он называется applicationKey",
    ),
    (
        "Kept in a file only you can read. Never shown again, never filled back in",
        "Хранится в файле, который может читать только владелец. Больше не показывается и не подставляется обратно",
    ),
    ("No spaces", "Без пробелов"),
    (
        "An endpoint starts with https://",
        "Эндпоинт начинается с https://",
    ),
    (
        "A bucket name has no slash or space",
        "В имени бакета нет косой черты и пробела",
    ),
    (
        "An account ID is letters and digits only",
        "ID аккаунта состоит только из букв и цифр",
    ),
    ("Hide", "Скрыть"),
    ("Show", "Показать"),
    // The check
    ("Folder is there", "Папка на месте"),
    ("Address answers", "Адрес отвечает"),
    ("May be used", "Можно использовать"),
    ("Keys accepted", "Ключи приняты"),
    (
        "Write, read, list, delete",
        "Запись, чтение, список, удаление",
    ),
    ("Holds this space", "Есть это пространство"),
    ("Holds other files", "Есть чужие файлы"),
    ("Empty", "Пусто"),
    ("What it holds", "Что внутри"),
    ("The folder is there", "Папка на месте"),
    ("The address answers", "Адрес отвечает"),
    (
        "This machine may use it",
        "Эта машина может её использовать",
    ),
    ("The keys are accepted", "Ключи приняты"),
    (
        "Can write a file, read it back, list and delete it",
        "Можно записать файл, прочитать его, перечислить и удалить",
    ),
    (
        "Can write an object, read it back, list and delete it",
        "Можно записать объект, прочитать его, перечислить и удалить",
    ),
    ("What the folder holds", "Что в папке"),
    ("What the bucket holds", "Что в бакете"),
    (
        "Holds this space already: found {machines} {machine_word}, {packs} {pack_word}",
        "Здесь уже лежит это пространство: найдено {machines} {machine_word}, {packs} {pack_word}",
    ),
    ("machine|machines", "машина|машины|машин"),
    ("pack|packs", "пакет|пакета|пакетов"),
    (
        "Holds files that are not Quipu’s",
        "Здесь лежат файлы не от Quipu",
    ),
    ("The folder is empty", "Папка пуста"),
    ("The bucket is empty", "Бакет пуст"),
    (
        "Quipu writes only under its own prefix and never touches the rest",
        "Quipu пишет только под своим префиксом и не трогает остальное",
    ),
    (
        "Tick the box below to connect anyway",
        "Чтобы всё равно подключить, отметьте галочку ниже",
    ),
    (
        "The store holds another space",
        "В хранилище лежит другое пространство",
    ),
    (
        "The check stopped before it finished",
        "Проверка оборвалась, не закончившись",
    ),
    (
        "Usual cause: a typo in the address, or this machine is offline",
        "Обычная причина: опечатка в адресе или эта машина не в сети",
    ),
    (
        "Usual cause: the ID and the secret come from two different keys, the secret was cut when pasted, or the key was deleted at the provider",
        "Обычная причина: ID и секрет от разных ключей, секрет обрезался при вставке или ключ удалён у провайдера",
    ),
    (
        "It was deleted or renamed at the provider. Nothing is lost here: connect a new bucket and everything is uploaded again",
        "Его удалили или переименовали у провайдера. Здесь ничего не потеряно: подключите новый бакет, и всё выгрузится заново",
    ),
    ("Check again", "Проверить снова"),
    ("Check the bucket", "Проверить бакет"),
    ("Connecting", "Подключение"),
    ("Connect", "Подключить"),
    (
        "Connect anyway. Quipu keeps to its own prefix",
        "Всё равно подключить. Quipu держится своего префикса",
    ),
    (
        "Ready. About {size} will be uploaded. You can close the page meanwhile",
        "Готово. Будет выгружено около {size}. Страницу можно закрыть",
    ),
    (
        "Connecting. The bucket is checked once more, then the upload starts and carries on with this page closed",
        "Подключение. Бакет проверяется ещё раз, затем начинается выгрузка, и она идёт и при закрытой странице",
    ),
    (
        "Fill in the fields above. The check then reads and writes one small test object",
        "Заполните поля выше. Проверка запишет и прочитает один небольшой тестовый объект",
    ),
    (
        "The check reads and writes one small test object, then deletes it",
        "Проверка запишет и прочитает один небольшой тестовый объект, затем удалит его",
    ),
    (
        "Fix it above, then check again",
        "Исправьте выше и проверьте снова",
    ),
    ("Checking", "Проверка"),
    (
        "Tick the box to go on",
        "Отметьте галочку, чтобы продолжить",
    ),
    (
        "This bucket already holds this space. Only what it lacks is uploaded",
        "В этом бакете уже есть это пространство. Выгружается только недостающее",
    ),
    // The folder card
    ("A path both machines see", "Путь, который видят обе машины"),
    (
        "Quipu writes sealed packs into this folder. Whatever syncs the folder never sees readable text",
        "Quipu пишет запечатанные пакеты в эту папку. То, что синхронизирует папку, никогда не видит читаемого текста",
    ),
    // A connected store
    ("Last cycle", "Последний цикл"),
    ("Running now", "Идёт сейчас"),
    ("Failed", "Не удался"),
    ("no good one yet", "удачных пока нет"),
    ("last good one {when}", "последний удачный: {when}"),
    ("Not yet", "Ещё не было"),
    ("Used", "Занято"),
    (
        "{n} log file of this machine sent|{n} log files of this machine sent",
        "{n} файл журнала этой машины отправлен|{n} файла журнала этой машины отправлено|{n} файлов журнала этой машины отправлено",
    ),
    ("no prefix", "без префикса"),
    ("prefix {prefix}", "префикс {prefix}"),
    (
        "the secret is never shown",
        "секрет никогда не показывается",
    ),
    (
        "{n} object|{n} objects",
        "{n} объект|{n} объекта|{n} объектов",
    ),
    ("not counted for a bucket", "для бакета не считается"),
    ("Last error", "Последняя ошибка"),
    ("Keys refused", "Ключи отклонены"),
    ("Bucket not found", "Бакет не найден"),
    ("No network", "Нет сети"),
    ("None", "Нет"),
    (
        "The bucket stopped accepting these keys. They were probably deleted or replaced at the provider. Nothing has been exchanged since",
        "Бакет перестал принимать эти ключи. Вероятно, их удалили или заменили у провайдера. С тех пор обмена не было",
    ),
    (
        "There is no folder at {address} any more. Everything is still on this machine and can be uploaded to a new one",
        "Папки по пути {address} больше нет. Всё осталось на этой машине и может быть выгружено в новую",
    ),
    (
        "There is no bucket named {address} any more. Everything is still on this machine and can be uploaded to a new one",
        "Бакета с именем {address} больше нет. Всё осталось на этой машине и может быть выгружено в новый",
    ),
    (
        "This machine is offline. Nothing is lost. The next cycle runs when the network is back",
        "Эта машина не в сети. Ничего не потеряно. Следующий цикл пройдёт, когда сеть вернётся",
    ),
    ("Replace keys", "Заменить ключи"),
    ("Try again", "Повторить"),
    ("First upload", "Первая выгрузка"),
    (
        "{sent} of {own} log files",
        "{sent} из {own} файлов журнала",
    ),
    (
        "Nothing is deleted, in the folder or here. Machines stop exchanging. Pairing strings already given out stop working for new machines",
        "Ничего не удаляется ни в папке, ни здесь. Машины перестают обмениваться. Выданные строки сопряжения перестают работать для новых машин",
    ),
    (
        "Nothing is deleted, in the bucket or here. Machines stop exchanging. Pairing strings already given out stop working for new machines",
        "Ничего не удаляется ни в бакете, ни здесь. Машины перестают обмениваться. Выданные строки сопряжения перестают работать для новых машин",
    ),
    ("Disconnect", "Отключить"),
    ("Cancel", "Отмена"),
    ("Add your other machine", "Добавить другую машину"),
    ("Rotate the key", "Сменить ключ"),
    // Replacing the keys
    ("Check and replace", "Проверить и заменить"),
    (
        ". The old keys stay in use",
        ". Старые ключи остаются в работе",
    ),
    (
        "The new keys are checked first. The old ones stay in use until the check passes. The secret is never shown again",
        "Новые ключи сначала проверяются. Старые остаются в работе, пока проверка не пройдёт. Секрет больше не показывается",
    ),
    (
        "The check of the new keys did not pass",
        "Проверка новых ключей не прошла",
    ),
    // Rotating the key of the space
    ("The key was not rotated", "Ключ не сменён"),
    (
        "A sync is running. Try again in a moment",
        "Идёт синхронизация. Повторите чуть позже",
    ),
    (
        "That is not the name of this space",
        "Это не имя этого пространства",
    ),
    (
        "Done. {written} packs written under the new key, {deleted} of the old key deleted. The other machines are cut off until they take this string",
        "Готово. Под новым ключом записано пакетов: {written}, удалено старых: {deleted}. Другие машины отрезаны, пока не примут эту строку",
    ),
    (
        "Rotate the key of this space",
        "Смена ключа этого пространства",
    ),
    (
        "For a leaked pairing string or a lost machine. A new key is made and everything is written again under it. The packs of the old key are deleted from the store. Every other machine stops syncing until it takes the new pairing string. What was already copied cannot be taken back",
        "На случай утечки строки сопряжения или потери машины. Создаётся новый ключ, и всё записывается заново под ним. Пакеты старого ключа удаляются из хранилища. Все остальные машины перестают синхронизироваться, пока не примут новую строку сопряжения. То, что уже скопировали, вернуть нельзя",
    ),
    (
        "Type {space} to confirm",
        "Для подтверждения введите {space}",
    ),
    (
        "Type the space name to confirm",
        "Введите имя пространства для подтверждения",
    ),
    ("Rotate", "Сменить"),
    (
        "Writing everything again under the new key…",
        "Всё записывается заново под новым ключом…",
    ),
    ("Reveal", "Показать"),
    ("Reveal the string first", "Сначала покажите строку"),
    ("Copy", "Копировать"),
    ("Hidden again in {n} s", "Скроется снова через {n} с"),
    (
        "Hidden. It is shown for {n} seconds at a time",
        "Скрыто. Показывается на {n} секунд за раз",
    ),
    (
        ". This string is the key to the whole space: move it through your password manager, not a chat",
        ". Эта строка — ключ ко всему пространству: передавайте её через менеджер паролей, а не через чат",
    ),
    ("Close", "Закрыть"),
];
