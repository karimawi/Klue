//! What the Settings sections for Klue Server say, in English and Arabic.

use chrono::{DateTime, Utc};
use klue_core::store::Lang;

pub struct Words {
    pub general: &'static str,
    pub alerts: &'static str,
    pub data: &'static str,
    pub server: &'static str,
    pub telegram: &'static str,
    pub email: &'static str,
    pub webhooks: &'static str,
    pub reports: &'static str,
    pub on_server: &'static str,

    // Title bar
    pub refresh_here: &'static str,
    pub connect_server: &'static str,
    pub refresh_here_tip: &'static str,

    // Not connected
    pub intro_title: &'static str,
    pub intro: &'static str,
    pub step_run: &'static str,
    pub step_key: &'static str,
    pub step_connect: &'static str,
    pub address: &'static str,
    pub address_placeholder: &'static str,
    pub key: &'static str,
    pub key_placeholder: &'static str,
    pub check: &'static str,
    pub checking: &'static str,
    pub copy: &'static str,
    pub copied: &'static str,
    pub bad_address: &'static str,
    pub bad_key: &'static str,
    pub unreachable: &'static str,
    pub wrong_server: &'static str,
    pub wrong_key: &'static str,

    // Confirming
    pub name: &'static str,
    pub name_hint: &'static str,
    pub whats_copied: &'static str,
    pub nothing_deleted: &'static str,
    pub keep_passwords: &'static str,
    pub keep_passwords_hint: &'static str,
    pub keep_off_note: &'static str,
    pub connect: &'static str,
    pub connecting: &'static str,
    pub back: &'static str,

    // Connected
    pub online: &'static str,
    pub offline: &'static str,
    pub reaching: &'static str,
    pub health: &'static str,
    pub all_working: &'static str,
    pub uptime: &'static str,
    pub recharge_amounts: &'static str,
    pub without_vat: &'static str,
    pub with_vat: &'static str,
    pub vat_hint: &'static str,
    pub related_bundles: &'static str,
    pub together: &'static str,
    pub apart: &'static str,
    pub related_hint: &'static str,
    pub cpu: &'static str,
    pub memory: &'static str,
    pub measuring: &'static str,
    pub last_refresh: &'static str,
    pub never: &'static str,
    pub devices: &'static str,
    pub storage: &'static str,
    pub storage_lines: &'static str,
    pub storage_settings: &'static str,
    pub storage_leftovers: &'static str,
    pub storage_free: &'static str,
    pub storage_note: &'static str,
    pub clean_up: &'static str,
    pub cleaning: &'static str,
    pub nothing_to_clean: &'static str,
    pub docker_log_note: &'static str,
    pub docker_log_how: &'static str,
    pub this_computer: &'static str,
    pub try_again: &'static str,
    pub offline_help: &'static str,
    pub logs_help: &'static str,
    pub key_again: &'static str,
    pub key_again_hint: &'static str,
    pub use_key: &'static str,
    pub proxy: &'static str,
    pub proxy_hint: &'static str,
    pub proxy_on: &'static str,
    pub proxy_url: &'static str,
    pub proxy_url_placeholder: &'static str,
    pub username: &'static str,
    pub password: &'static str,
    pub optional: &'static str,
    pub saved_on_server: &'static str,
    pub remove: &'static str,
    pub use_for: &'static str,
    pub all_carriers: &'static str,
    pub test: &'static str,
    pub testing: &'static str,
    pub switch_back: &'static str,
    pub switch_back_hint: &'static str,
    pub bring_here: &'static str,
    pub bring_here_hint: &'static str,
    pub restore_hint: &'static str,
    pub erase: &'static str,
    pub switch_confirm: &'static str,
    pub switch_open: &'static str,
    pub switching: &'static str,
    pub needs_server: &'static str,
    pub unsaved: &'static str,
    pub discard: &'static str,
    pub saving: &'static str,
    pub saved: &'static str,
    pub loading: &'static str,
    pub load_failed: &'static str,

    // Alerts
    pub where_alerts_go: &'static str,
    pub where_alerts_hint: &'static str,
    pub low_quota: &'static str,
    pub renewals: &'static str,
    pub daily_report: &'static str,
    pub desktop_always: &'static str,

    // Telegram
    pub telegram_intro: &'static str,
    pub botfather: &'static str,
    pub token: &'static str,
    pub your_bot: &'static str,
    pub token_placeholder: &'static str,
    pub link_chat: &'static str,
    pub link_hint: &'static str,
    pub open: &'static str,
    pub chats: &'static str,
    pub no_chats: &'static str,
    pub send_test: &'static str,
    pub sent: &'static str,
    pub save_token_first: &'static str,

    // Email
    pub email_intro: &'static str,
    pub send_email: &'static str,
    pub port: &'static str,
    pub security: &'static str,
    pub no_security: &'static str,
    pub from: &'static str,
    pub to_hint: &'static str,
    pub destinations: &'static str,
    pub destination_name: &'static str,
    pub add_destination: &'static str,
    pub no_destinations: &'static str,
    pub change: &'static str,
    pub done_picking: &'static str,
    pub reports_own_lines: &'static str,
    pub mail_server: &'static str,
    pub options: &'static str,

    // Webhooks
    pub webhooks_intro: &'static str,
    pub no_webhooks: &'static str,
    pub add_webhook: &'static str,
    pub webhook_name: &'static str,
    pub kind: &'static str,
    pub webhook_url: &'static str,
    pub signing: &'static str,
    pub signing_hint: &'static str,
    pub any_url: &'static str,
    pub add: &'static str,
    pub delete: &'static str,

    // Reports
    pub reports_intro: &'static str,
    pub all_lines: &'static str,
    pub period: &'static str,
    pub this_cycle: &'static str,
    pub week: &'static str,
    pub month: &'static str,
    pub daily_time: &'static str,
    pub server_language: &'static str,
    pub server_language_hint: &'static str,
    pub save_report: &'static str,
    pub making_report: &'static str,
    pub check_every_server: &'static str,

    // Sub keys
    pub sub_keys: &'static str,
    pub sub_keys_intro: &'static str,
    pub new_sub_key: &'static str,
    pub sub_key_for: &'static str,
    pub sub_key_for_placeholder: &'static str,
    pub sub_key_lines: &'static str,
    pub may_refresh: &'static str,
    pub may_refresh_hint: &'static str,
    pub make_key: &'static str,
    pub no_sub_keys: &'static str,
    pub copy_key: &'static str,
    pub edit: &'static str,
    pub revoke: &'static str,
    pub revoke_text: &'static str,
    pub revoking: &'static str,
    pub can_refresh: &'static str,
    pub cant_refresh: &'static str,
    pub not_used_yet: &'static str,
    pub key_made: &'static str,
    pub sub_keys_update: &'static str,
    pub sub_keys_loading: &'static str,
    pub pick_a_line: &'static str,
    pub not_allowed: &'static str,
    pub disconnect: &'static str,
    pub disconnect_hint: &'static str,
    pub disconnecting: &'static str,
    pub sub_away: &'static str,
    pub sub_wrong_key: &'static str,
    pub sub_key_placeholder: &'static str,
    pub given_key: &'static str,
    pub this_key: &'static str,
    pub key_refused: &'static str,
    pub no_internet: &'static str,
    pub offline_here: &'static str,
    pub offline_here_help: &'static str,
    pub server_no_internet: &'static str,
    pub no_lines_shown: &'static str,
    pub no_lines_shown_hint: &'static str,
}

pub static EN: Words = Words {
    general: "General",
    alerts: "Alerts",
    data: "Data",
    server: "Server",
    telegram: "Telegram",
    email: "Email",
    webhooks: "Webhooks",
    reports: "Reports",
    on_server: "On Klue Server",

    refresh_here: "Refresh here",
    connect_server: "Connect to Klue Server",
    refresh_here_tip: "Signs in to the carriers from this computer until the server is back",

    intro_title: "Klue on your own server",
    intro: "Klue Server runs on your VPS, in Docker. It checks your lines around the clock, sends alerts and reports through Telegram, email and webhooks, and keeps every computer you use Klue on in step.",
    step_run: "On the server, run:",
    step_key: "It shows its key in the log. To see it again:",
    step_connect: "Then give Klue the server's address and the key.",
    address: "Server address",
    address_placeholder: "203.0.113.7 or klue.example.com",
    key: "Key",
    key_placeholder: "Paste the key from the log",
    check: "Check",
    checking: "Checking…",
    copy: "Copy",
    copied: "Copied",
    bad_address: "Enter the server's address, like 203.0.113.7 or klue.example.com.",
    bad_key: "That isn't a Klue Server key. Copy the whole line under \"Key\" in the log.",
    unreachable: "Nothing answered at this address. Check that the container is running and that port 8443 is open in the server's firewall.",
    wrong_server: "Something answered at this address, but it isn't the server this key belongs to.",
    wrong_key: "The server didn't take this key. Copy it again from docker logs klue-server.",

    name: "Name",
    name_hint: "Shown in the title bar and at the bottom of messages",
    whats_copied: "What goes to the server",
    nothing_deleted: "Nothing is deleted from this computer. Its data is set aside as it is, so you can switch back to it exactly.",
    keep_passwords: "Keep passwords on this computer",
    keep_passwords_hint: "So it can still refresh by itself while the server can't be reached.",
    keep_off_note: "Off, the passwords are removed from this computer; the server keeps them.",
    connect: "Connect",
    connecting: "Copying to the server…",
    back: "Back",

    online: "Online",
    offline: "Can't be reached",
    reaching: "Connecting…",
    health: "Health",
    all_working: "Everything's working",
    uptime: "Up for",
    recharge_amounts: "Recharge amounts",
    without_vat: "Without taxes",
    with_vat: "With taxes",
    vat_hint: "Carriers price their packages without taxes and take those from each recharge: 30% of it on mobile lines, and 14% VAT on top of the price for home internet and landlines. With taxes shows what you'll actually pay.",
    related_bundles: "Related bundles",
    together: "Together",
    apart: "Each on its own",
    related_hint: "Together shows add-ons, rollovers and gifts in the bundle they add to, in a brighter shade on its bar, and alerts on what they add up to. Bundles for social apps stay on their own.",
    cpu: "CPU",
    memory: "Memory",
    measuring: "Measuring…",
    last_refresh: "Last refresh",
    never: "Not yet",
    devices: "Devices",
    storage: "Storage",
    storage_lines: "Lines and history",
    storage_settings: "Settings and devices",
    storage_leftovers: "Left behind",
    storage_free: "Free on the disk",
    storage_note: "Pictures and reports are made when they're asked for and never kept. History thins out as it ages and goes after 62 days, devices not seen for 90 days are forgotten, and anything left behind is cleaned up every day.",
    clean_up: "Clean up now",
    cleaning: "Cleaning up…",
    nothing_to_clean: "Nothing to clean up",
    docker_log_note: "Docker keeps what the server prints as well. Started with the command from Klue 0.7 or later, that's capped at 30 MB.",
    docker_log_how: "Cap it on a server started before",
    this_computer: "This computer",
    try_again: "Try again",
    offline_help: "If the container stopped, start it again on the server:",
    logs_help: "Its log shows what went wrong:",
    key_again: "Enter the key again",
    key_again_hint: "The server didn't take the saved key. If you made a new one with klue-server new-key, paste it here.",
    use_key: "Use this key",
    proxy: "Proxy for carrier requests",
    proxy_hint: "If a carrier starts refusing requests from abroad, the server can go through a proxy in Egypt. Only carrier requests use it; Telegram, email and webhooks don't.",
    proxy_on: "Send carrier requests through a proxy",
    proxy_url: "Proxy",
    proxy_url_placeholder: "socks5://203.0.113.9:1080 or http://…",
    username: "Username",
    password: "Password",
    optional: "Optional",
    saved_on_server: "Saved on the server",
    remove: "Remove",
    use_for: "Use it for",
    all_carriers: "All carriers",
    test: "Test",
    testing: "Testing…",
    switch_back: "Switch back to this computer",
    switch_back_hint: "This computer refreshes on its own again. You can connect again at any time.",
    bring_here: "Bring everything here",
    bring_here_hint: "The server's lines, passwords, history, Home tabs and settings, as they are now. Lines added from other computers come too.",
    restore_hint: "What changed on the server since is left out.",
    erase: "Also erase everything on the server",
    switch_confirm: "Switch back",
    switch_open: "Switch back…",
    switching: "Switching back…",
    needs_server: "This needs the server. Go back to how this computer was works without it.",
    unsaved: "Changes for the server",
    discard: "Discard",
    saving: "Saving…",
    saved: "Saved",
    loading: "Loading the server's settings…",
    load_failed: "Couldn't load the server's settings.",

    where_alerts_go: "Where alerts go",
    where_alerts_hint: "The server decides when an alert is due and sends it once to each place, whatever the number of computers.",
    low_quota: "Low quota",
    renewals: "Renewals",
    daily_report: "Daily report",
    desktop_always: "Every computer with Klue open shows alerts as notifications.",

    telegram_intro: "A bot of your own sends alerts and the daily report, and answers with your lines, their graphs and the PDF report whenever you ask.",
    botfather: "Make a bot with @BotFather in Telegram (send it /newbot), then paste the token it gives you.",
    token: "Bot token",
    your_bot: "Your bot",
    token_placeholder: "123456789:AA…",
    link_chat: "Link a chat",
    link_hint: "Open this link where you use Telegram and press Start. Only linked chats get answers. It works for 10 minutes.",
    open: "Open",
    chats: "Linked chats",
    no_chats: "No chat is linked yet.",
    send_test: "Send a test",
    sent: "Sent",
    save_token_first: "Save the bot's token first.",

    email_intro: "Email is for alerts and the daily report, with a table of every line and the PDF report attached.",
    send_email: "Send email",
    port: "Port",
    security: "Security",
    no_security: "None",
    from: "From",
    to_hint: "Separate addresses with commas",
    destinations: "Who gets what",
    destination_name: "Name, like Family",
    add_destination: "Add a destination",
    no_destinations: "No destination yet: add one for each person or group that should get mail.",
    change: "Change",
    done_picking: "Done",
    reports_own_lines: "Each Telegram chat, email destination and webhook gets reports and alerts for its own lines only. Pick them on its page.",
    mail_server: "Mail server",
    options: "Options",

    webhooks_intro: "Post alerts and the daily report to Discord, Slack, Google Chat, Microsoft Teams, ntfy or any URL.",
    no_webhooks: "No webhook yet.",
    add_webhook: "Add a webhook",
    webhook_name: "Name",
    kind: "Kind",
    webhook_url: "Webhook URL",
    signing: "Signing secret",
    signing_hint: "Signs each request with HMAC-SHA256 in X-Klue-Signature.",
    any_url: "Any URL",
    add: "Add",
    delete: "Delete",

    reports_intro: "The PDF report starts with every included line on one page, then gives each line a page of its own: bundles, balance, renewal and its usage graphs.",
    all_lines: "All lines, and new ones as they're added",
    period: "Period",
    this_cycle: "This billing cycle",
    week: "7 days",
    month: "30 days",
    daily_time: "Daily report at",
    server_language: "Language",
    server_language_hint: "Of messages and reports",
    save_report: "Save a report",
    making_report: "Making the report…",
    check_every_server: "Klue Server checks your lines on this schedule, for every computer.",

    sub_keys: "Sub keys",
    sub_keys_intro: "Share some of your lines without sharing them all. A sub key shows its lines on another computer, and nothing else: it can't change them, add lines, or see the server's settings and other lines, and it refreshes only if you let it.",
    new_sub_key: "New sub key",
    sub_key_for: "Who it's for",
    sub_key_for_placeholder: "Mom's laptop",
    sub_key_lines: "Lines it shows",
    may_refresh: "Can refresh its lines",
    may_refresh_hint: "Its computers can ask the server to check these lines now. Without it, they see them as the server checks them.",
    make_key: "Make the key",
    no_sub_keys: "No sub keys yet.",
    copy_key: "Copy key",
    edit: "Edit",
    revoke: "Revoke",
    revoke_text: "Revoke this key? Its computers stop seeing these lines at once.",
    revoking: "Revoking…",
    can_refresh: "Can refresh",
    cant_refresh: "Can't refresh",
    not_used_yet: "Not used yet",
    key_made: "Copy the key and paste it into Klue on their computer: Settings → Server.",
    sub_keys_update: "Sub keys need Klue Server 0.8 or later. To update it, run this on the server:",
    sub_keys_loading: "Loading the keys…",
    pick_a_line: "Pick at least one line.",
    not_allowed: "This key only shows some lines: it can't do that.",
    disconnect: "Disconnect",
    disconnect_hint: "This computer stops showing these lines, and its own come back as they were.",
    disconnecting: "Disconnecting…",
    sub_away: "Klue Server can't be reached right now. Klue shows what it last sent; if it stays away, ask whoever runs the server.",
    sub_wrong_key: "The server didn't take this key: it may have been revoked or changed. Ask for a new one and enter it here.",
    sub_key_placeholder: "Paste the new key",
    given_key: "Were you given a key? Paste it under Key: the address comes with it.",
    this_key: "This key",
    key_refused: "Key refused",
    no_internet: "No internet",
    offline_here: "This computer isn't connected to the internet.",
    offline_here_help: "The server isn't to blame: Klue connects again by itself once the internet is back.",
    server_no_internet: "Klue Server isn't connected to the internet: its refreshes wait until it's back",
    no_lines_shown: "This key shows no lines yet",
    no_lines_shown_hint: "Ask whoever made it to pick its lines.",
};

pub static AR: Words = Words {
    general: "عام",
    alerts: "التنبيهات",
    data: "البيانات",
    server: "الخادم",
    telegram: "تيليجرام",
    email: "البريد",
    webhooks: "Webhooks",
    reports: "التقارير",
    on_server: "على Klue Server",

    refresh_here: "حدّث من هنا",
    connect_server: "اتصل بـ Klue Server",
    refresh_here_tip: "يسجّل الدخول لدى الشركات من هذا الجهاز حتى يعود الخادم",

    intro_title: "Klue على خادمك الخاص",
    intro: "يعمل Klue Server على خادمك الافتراضي داخل Docker. يتابع خطوطك طوال اليوم، ويرسل التنبيهات والتقارير عبر تيليجرام والبريد والـ Webhooks، ويُبقي كل أجهزتك التي تستخدم Klue على نفس البيانات.",
    step_run: "على الخادم، شغّل:",
    step_key: "يظهر مفتاحه في السجل. لتراه مرة أخرى:",
    step_connect: "ثم أعطِ Klue عنوان الخادم والمفتاح.",
    address: "عنوان الخادم",
    address_placeholder: "203.0.113.7 أو klue.example.com",
    key: "المفتاح",
    key_placeholder: "الصق المفتاح من السجل",
    check: "تحقّق",
    checking: "جارٍ التحقق…",
    copy: "نسخ",
    copied: "تم النسخ",
    bad_address: "اكتب عنوان الخادم، مثل 203.0.113.7 أو klue.example.com.",
    bad_key: "هذا ليس مفتاح Klue Server. انسخ السطر كاملًا تحت \"Key\" في السجل.",
    unreachable: "لم يرد أحد على هذا العنوان. تأكد أن الحاوية تعمل وأن المنفذ 8443 مفتوح في جدار حماية الخادم.",
    wrong_server: "ردّ شيء على هذا العنوان، لكنه ليس الخادم الذي يخصه هذا المفتاح.",
    wrong_key: "لم يقبل الخادم هذا المفتاح. انسخه مرة أخرى من docker logs klue-server.",

    name: "الاسم",
    name_hint: "يظهر في شريط العنوان وأسفل الرسائل",
    whats_copied: "ما يُنقل إلى الخادم",
    nothing_deleted: "لا يُحذف شيء من هذا الجهاز. تُحفظ بياناته جانبًا كما هي، لتعود إليها كما كانت تمامًا.",
    keep_passwords: "احتفظ بكلمات المرور على هذا الجهاز",
    keep_passwords_hint: "ليتمكن من التحديث بنفسه عندما يتعذر الوصول إلى الخادم.",
    keep_off_note: "عند الإيقاف تُحذف كلمات المرور من هذا الجهاز، ويحتفظ بها الخادم.",
    connect: "اتصل",
    connecting: "جارٍ النقل إلى الخادم…",
    back: "رجوع",

    online: "متصل",
    offline: "يتعذر الوصول إليه",
    reaching: "جارٍ الاتصال…",
    health: "الحالة",
    all_working: "كل شيء يعمل",
    uptime: "يعمل منذ",
    recharge_amounts: "مبالغ الشحن",
    without_vat: "بدون الضرائب",
    with_vat: "شاملة الضرائب",
    vat_hint: "تسعّر الشركات باقاتها بدون الضرائب وتخصمها من كل شحنة: 30% من الشحنة على خطوط المحمول، و14% ضريبة قيمة مضافة فوق السعر للإنترنت المنزلي والخط الأرضي. اختر شاملة الضرائب لترى ما ستدفعه فعلاً.",
    related_bundles: "الباقات المرتبطة",
    together: "معًا",
    apart: "كلٌّ على حدة",
    related_hint: "معًا تعرض الإضافات والرصيد المرحّل والهدايا ضمن الباقة التي تُضاف إليها، بلون أفتح على شريطها، وتنبّهك على مجموعها. باقات التطبيقات الاجتماعية تبقى منفصلة.",
    cpu: "المعالج",
    memory: "الذاكرة",
    measuring: "جارٍ القياس…",
    last_refresh: "آخر تحديث",
    never: "ليس بعد",
    devices: "الأجهزة",
    storage: "التخزين",
    storage_lines: "الخطوط وسجلها",
    storage_settings: "الإعدادات والأجهزة",
    storage_leftovers: "ملفات متبقية",
    storage_free: "المساحة المتاحة على القرص",
    storage_note: "الصور والتقارير تُصنع عند طلبها ولا تُحفظ أبداً. يُختصر السجل كلما قدم ويُحذف بعد 62 يوماً، وتُنسى الأجهزة التي لم تظهر منذ 90 يوماً، وتُنظَّف الملفات المتبقية كل يوم.",
    clean_up: "تنظيف الآن",
    cleaning: "جارٍ التنظيف…",
    nothing_to_clean: "لا يوجد ما يُنظَّف",
    docker_log_note: "يحتفظ Docker أيضاً بما يطبعه الخادم. إذا شُغّل بالأمر الموجود في Klue 0.7 أو أحدث فلن يتجاوز 30 ميجابايت.",
    docker_log_how: "تحديد حجمه على خادم شُغّل قبل ذلك",
    this_computer: "هذا الجهاز",
    try_again: "حاول مرة أخرى",
    offline_help: "إن توقفت الحاوية، شغّلها مرة أخرى على الخادم:",
    logs_help: "يوضح سجلها ما حدث:",
    key_again: "أدخل المفتاح مرة أخرى",
    key_again_hint: "لم يقبل الخادم المفتاح المحفوظ. إن أنشأت مفتاحًا جديدًا بـ klue-server new-key فالصقه هنا.",
    use_key: "استخدم هذا المفتاح",
    proxy: "بروكسي لطلبات الشركات",
    proxy_hint: "إن بدأت إحدى الشركات ترفض الطلبات القادمة من الخارج، يمكن للخادم المرور عبر بروكسي في مصر. تمر به طلبات الشركات فقط، لا تيليجرام ولا البريد ولا الـ Webhooks.",
    proxy_on: "مرّر طلبات الشركات عبر بروكسي",
    proxy_url: "البروكسي",
    proxy_url_placeholder: "socks5://203.0.113.9:1080 أو http://…",
    username: "اسم المستخدم",
    password: "كلمة المرور",
    optional: "اختياري",
    saved_on_server: "محفوظ على الخادم",
    remove: "إزالة",
    use_for: "استخدمه مع",
    all_carriers: "كل الشركات",
    test: "اختبار",
    testing: "جارٍ الاختبار…",
    switch_back: "عُد إلى هذا الجهاز",
    switch_back_hint: "يعود هذا الجهاز للتحديث بنفسه. يمكنك الاتصال مرة أخرى في أي وقت.",
    bring_here: "انقل كل شيء إلى هنا",
    bring_here_hint: "خطوط الخادم وكلمات مرورها وسجلها وتبويبات الرئيسية والإعدادات كما هي الآن، ومعها الخطوط المضافة من أجهزة أخرى.",
    restore_hint: "ما تغيّر على الخادم بعدها لا يُنقل.",
    erase: "امسح أيضًا كل شيء من الخادم",
    switch_confirm: "عُد",
    switch_open: "عُد…",
    switching: "جارٍ العودة…",
    needs_server: "يحتاج هذا إلى الخادم. أما العودة إلى ما كان عليه هذا الجهاز فتعمل بدونه.",
    unsaved: "تغييرات للخادم",
    discard: "تجاهل",
    saving: "جارٍ الحفظ…",
    saved: "تم الحفظ",
    loading: "جارٍ تحميل إعدادات الخادم…",
    load_failed: "تعذر تحميل إعدادات الخادم.",

    where_alerts_go: "أين تذهب التنبيهات",
    where_alerts_hint: "يقرر الخادم موعد كل تنبيه ويرسله مرة واحدة إلى كل وجهة، مهما كان عدد الأجهزة.",
    low_quota: "انخفاض الرصيد",
    renewals: "التجديد",
    daily_report: "التقرير اليومي",
    desktop_always: "كل جهاز يفتح Klue يعرض التنبيهات كإشعارات.",

    telegram_intro: "بوت خاص بك يرسل التنبيهات والتقرير اليومي، ويرد عليك بخطوطك ورسومها البيانية وتقرير PDF متى طلبت.",
    botfather: "أنشئ بوتًا مع @BotFather في تيليجرام (أرسل له ‎/newbot)، ثم الصق الرمز الذي يعطيك إياه.",
    token: "رمز البوت",
    your_bot: "البوت الخاص بك",
    token_placeholder: "123456789:AA…",
    link_chat: "اربط محادثة",
    link_hint: "افتح هذا الرابط حيث تستخدم تيليجرام واضغط Start. لا يرد البوت إلا على المحادثات المرتبطة. يعمل الرابط لمدة 10 دقائق.",
    open: "افتح",
    chats: "المحادثات المرتبطة",
    no_chats: "لا توجد محادثة مرتبطة بعد.",
    send_test: "أرسل تجربة",
    sent: "تم الإرسال",
    save_token_first: "احفظ رمز البوت أولًا.",

    email_intro: "البريد للتنبيهات والتقرير اليومي، مع جدول بكل الخطوط وتقرير PDF مرفق.",
    send_email: "أرسل بريدًا",
    port: "المنفذ",
    security: "الأمان",
    no_security: "بدون",
    from: "من",
    to_hint: "افصل بين العناوين بفواصل",
    destinations: "من يصله ماذا",
    destination_name: "الاسم، مثل العائلة",
    add_destination: "أضف وجهة",
    no_destinations: "لا توجد وجهة بعد: أضف واحدة لكل شخص أو مجموعة يجب أن يصلها البريد.",
    change: "تغيير",
    done_picking: "تم",
    reports_own_lines: "كل محادثة تيليجرام ووجهة بريد و Webhook تصلها التقارير والتنبيهات لخطوطها فقط. اخترها من صفحتها.",
    mail_server: "خادم البريد",
    options: "الخيارات",

    webhooks_intro: "انشر التنبيهات والتقرير اليومي على Discord أو Slack أو Google Chat أو Microsoft Teams أو ntfy أو أي رابط.",
    no_webhooks: "لا يوجد Webhook بعد.",
    add_webhook: "أضف Webhook",
    webhook_name: "الاسم",
    kind: "النوع",
    webhook_url: "رابط الـ Webhook",
    signing: "سر التوقيع",
    signing_hint: "يوقّع كل طلب بـ HMAC-SHA256 في X-Klue-Signature.",
    any_url: "أي رابط",
    add: "أضف",
    delete: "حذف",

    reports_intro: "يبدأ تقرير PDF بكل الخطوط المختارة في صفحة واحدة، ثم يخصص لكل خط صفحة: الباقات والرصيد والتجديد ورسوم الاستهلاك.",
    all_lines: "كل الخطوط، والجديدة عند إضافتها",
    period: "الفترة",
    this_cycle: "دورة الفوترة الحالية",
    week: "7 أيام",
    month: "30 يومًا",
    daily_time: "التقرير اليومي في",
    server_language: "اللغة",
    server_language_hint: "للرسائل والتقارير",
    save_report: "احفظ تقريرًا",
    making_report: "جارٍ إعداد التقرير…",
    check_every_server: "يتابع Klue Server خطوطك بهذا الجدول، لكل الأجهزة.",

    sub_keys: "المفاتيح الفرعية",
    sub_keys_intro: "شارك بعض خطوطك دون أن تشاركها كلها. يعرض المفتاح الفرعي خطوطه على جهاز آخر ولا شيء غيرها: لا يمكنه تغييرها أو إضافة خطوط أو رؤية إعدادات الخادم وخطوطه الأخرى، ولا يحدّثها إلا إذا سمحت له.",
    new_sub_key: "مفتاح فرعي جديد",
    sub_key_for: "لمن هذا المفتاح",
    sub_key_for_placeholder: "مثل: جهاز أمي",
    sub_key_lines: "الخطوط التي يعرضها",
    may_refresh: "يمكنه تحديث خطوطه",
    may_refresh_hint: "تطلب أجهزته من الخادم فحص هذه الخطوط الآن. وبدون ذلك تراها كما يفحصها الخادم في مواعيده.",
    make_key: "أنشئ المفتاح",
    no_sub_keys: "لا توجد مفاتيح فرعية بعد.",
    copy_key: "انسخ المفتاح",
    edit: "تعديل",
    revoke: "إلغاء",
    revoke_text: "إلغاء هذا المفتاح؟ تتوقف أجهزته عن رؤية هذه الخطوط فورًا.",
    revoking: "جارٍ الإلغاء…",
    can_refresh: "يمكنه التحديث",
    cant_refresh: "لا يمكنه التحديث",
    not_used_yet: "لم يُستخدم بعد",
    key_made: "انسخ المفتاح والصقه في Klue على جهازه: الإعدادات ← الخادم.",
    sub_keys_update: "تحتاج المفاتيح الفرعية إلى Klue Server 0.8 أو أحدث. لتحديثه، شغّل هذا على الخادم:",
    sub_keys_loading: "جارٍ تحميل المفاتيح…",
    pick_a_line: "اختر خطًا واحدًا على الأقل.",
    not_allowed: "هذا المفتاح يعرض بعض الخطوط فقط، ولا يمكنه فعل ذلك.",
    disconnect: "افصل",
    disconnect_hint: "يتوقف هذا الجهاز عن عرض هذه الخطوط، وتعود خطوطه كما كانت.",
    disconnecting: "جارٍ الفصل…",
    sub_away: "يتعذر الوصول إلى Klue Server الآن. يعرض Klue آخر ما وصله منه؛ وإن طال الأمر فاسأل من يدير الخادم.",
    sub_wrong_key: "لم يقبل الخادم هذا المفتاح: ربما أُلغي أو تغيّر. اطلب مفتاحًا جديدًا وأدخله هنا.",
    sub_key_placeholder: "الصق المفتاح الجديد",
    given_key: "هل أعطاك أحدهم مفتاحًا؟ الصقه في خانة المفتاح، وسيأتي العنوان معه.",
    this_key: "هذا المفتاح",
    key_refused: "رُفض المفتاح",
    no_internet: "لا يوجد إنترنت",
    offline_here: "هذا الجهاز غير متصل بالإنترنت.",
    offline_here_help: "العيب ليس في الخادم: سيتصل Klue من جديد تلقائيًا عند عودة الإنترنت.",
    server_no_internet: "Klue Server غير متصل بالإنترنت: تنتظر تحديثاته حتى يعود",
    no_lines_shown: "لا يعرض هذا المفتاح أي خط بعد",
    no_lines_shown_hint: "اطلب ممن أنشأه أن يختار خطوطه.",
};

pub fn words(lang: Lang) -> &'static Words {
    match lang {
        Lang::En => &EN,
        Lang::Ar => &AR,
    }
}

fn ar(lang: Lang) -> bool {
    lang == Lang::Ar
}

/// The title bar's tooltip while connected.
pub fn cloud_tip(name: &str, lang: Lang) -> String {
    if ar(lang) {
        format!("أعددت Klue Server على {name}. كل التحديثات تتم هناك، ولا يصل إلى هذا الجهاز إلا البيانات النهائية.")
    } else {
        format!("You set up Klue Server on {name}. All refreshes happen over there, and only the final data is pulled to this device.")
    }
}

/// The title bar's tooltip while connected with a sub key.
pub fn cloud_tip_sub(name: &str, lang: Lang) -> String {
    if ar(lang) {
        format!("متصل بـ Klue Server على {name} بمفتاح فرعي: ترى الخطوط التي يشاركها معك، كما يفحصها.")
    } else {
        format!("Connected to Klue Server on {name} with a sub key: you see the lines it shares with you, as it checks them.")
    }
}

/// What a computer with a sub key can do, in Settings → Server.
pub fn limited(key: &str, lines: usize, refresh: bool, lang: Lang) -> String {
    let what = match (ar(lang), lines) {
        (true, 0) => "لا يعرض أي خط من خطوط الخادم بعد".to_string(),
        (true, 1) => "يعرض خطًا واحدًا من خطوط الخادم".to_string(),
        (true, n) => format!("يعرض {n} من خطوط الخادم"),
        (false, 0) => "it shows none of the server's lines yet".to_string(),
        (false, 1) => "it shows one of the server's lines".to_string(),
        (false, n) => format!("it shows {n} of the server's lines"),
    };
    match (ar(lang), refresh) {
        (true, true) => format!("يستخدم هذا الجهاز المفتاح الفرعي «{key}»: {what}، ولا يمكنه تغييرها أو رؤية إعدادات الخادم. ويمكنه تحديثها متى شئت."),
        (true, false) => format!("يستخدم هذا الجهاز المفتاح الفرعي «{key}»: {what}، ولا يمكنه تغييرها أو رؤية إعدادات الخادم. وتتحدث كما يفحصها الخادم في مواعيده."),
        (false, true) => format!("This computer uses the sub key “{key}”: {what}, and can't change them or see the server's settings. It can refresh them whenever you like."),
        (false, false) => format!("This computer uses the sub key “{key}”: {what}, and can't change them or see the server's settings. They refresh as the server checks them."),
    }
}

/// On the way to connecting with a sub key.
pub fn sub_key_found(key: &str, lines: usize, lang: Lang) -> String {
    match (ar(lang), lines) {
        (true, 0) => format!("هذا مفتاح فرعي، «{key}»، ولا يعرض أي خط بعد."),
        (true, 1) => format!("هذا مفتاح فرعي، «{key}». يعرض خطًا واحدًا من خطوط الخادم، ولا شيء غيره."),
        (true, n) => format!("هذا مفتاح فرعي، «{key}». يعرض {n} من خطوط الخادم، ولا شيء غيرها."),
        (false, 0) => format!("This is a sub key, “{key}”, and it shows no lines yet."),
        (false, 1) => format!("This is a sub key, “{key}”. It shows one of the server's lines, and nothing else."),
        (false, n) => format!("This is a sub key, “{key}”. It shows {n} of the server's lines, and nothing else."),
    }
}

/// What happens to this computer's own lines when it connects with a sub key.
pub fn sets_aside(lines: usize, lang: Lang) -> String {
    match (ar(lang), lines) {
        (true, 0) => "لا يُرسل شيء من هذا الجهاز إلى الخادم.".into(),
        (true, 1) => "لا يُرسل خط هذا الجهاز إلى الخادم: يُحفظ جانبًا كما هو، ويعود عند الفصل.".into(),
        (true, n) => format!("لا تُرسل خطوط هذا الجهاز ({n}) إلى الخادم: تُحفظ جانبًا كما هي، وتعود عند الفصل."),
        (false, 0) => "Nothing on this computer is sent to the server.".into(),
        (false, 1) => "This computer's line isn't sent to the server: it's set aside as it is, and comes back when you disconnect.".into(),
        (false, n) => format!("This computer's {n} lines aren't sent to the server: they're set aside as they are, and come back when you disconnect."),
    }
}

/// After connecting with a sub key.
pub fn connected_sub(lang: Lang) -> &'static str {
    if ar(lang) { "يعرض هذا الجهاز خطوط المفتاح الآن، كما يفحصها الخادم." } else { "This computer shows the key's lines now, as the server checks them." }
}

/// A sub key's lines: "Every line", "3 lines".
pub fn key_lines(all: bool, n: usize, lang: Lang) -> String {
    match (ar(lang), all, n) {
        (true, true, _) => "كل الخطوط، والجديدة أيضًا".into(),
        (false, true, _) => "Every line, new ones too".into(),
        (true, false, 0) => "لا خطوط".into(),
        (false, false, 0) => "No lines".into(),
        (true, false, 1) => "خط واحد".into(),
        (false, false, 1) => "1 line".into(),
        (true, false, n) => format!("{n} خطوط"),
        (false, false, n) => format!("{n} lines"),
    }
}

/// Which computers use a sub key.
pub fn used_on(names: &str, lang: Lang) -> String {
    if ar(lang) { format!("على: {names}") } else { format!("On {names}") }
}

/// A device that uses a sub key, in the list of devices.
pub fn with_sub_key(name: &str, lang: Lang) -> String {
    if ar(lang) { format!("مفتاح فرعي: {name}") } else { format!("Sub key: {name}") }
}

/// The title bar while the server can't be reached: "Offline · showing 10:42".
/// The title bar while the server doesn't answer, and why, with when what's shown is from.
pub fn away_showing(problem: Option<&crate::server::Error>, time: Option<&str>, lang: Lang) -> String {
    use crate::server::Error;
    let why = match (ar(lang), problem) {
        (true, Some(Error::Offline)) => "لا يوجد إنترنت",
        (false, Some(Error::Offline)) => "No internet",
        (true, Some(Error::WrongKey)) => "رُفض المفتاح",
        (false, Some(Error::WrongKey)) => "Key refused",
        (true, _) => "الخادم غير متاح",
        (false, _) => "Server offline",
    };
    showing(why, time, lang)
}

/// The title bar without a server, while this computer has no internet.
pub fn no_internet_showing(time: Option<&str>, lang: Lang) -> String {
    showing(if ar(lang) { "لا يوجد إنترنت" } else { "No internet" }, time, lang)
}

/// "No internet · showing 19:23", or only the first part when nothing was read yet.
fn showing(why: &str, time: Option<&str>, lang: Lang) -> String {
    match (ar(lang), time) {
        (true, Some(time)) => format!("{why} · بيانات {time}"),
        (false, Some(time)) => format!("{why} · showing {time}"),
        (_, None) => why.to_string(),
    }
}

/// Its tooltip: `server` names the server it follows, if any.
pub fn no_internet_tip(server: Option<&str>, pending: usize, lang: Lang) -> String {
    let waiting = waiting(pending, lang);
    match (ar(lang), server) {
        (true, Some(name)) => format!("هذا الجهاز غير متصل بالإنترنت، لذا لا يصل إلى Klue Server على {name}. يعرض Klue آخر ما وصله، ويلحق بما فاته عند عودة الإنترنت.{waiting}"),
        (false, Some(name)) => format!("This computer isn't connected to the internet, so it can't reach Klue Server on {name}. Klue shows what it last sent, and catches up once the internet is back.{waiting}"),
        (true, None) => "هذا الجهاز غير متصل بالإنترنت. يعرض Klue آخر ما قرأه، ويحدّث الخطوط عند عودة الإنترنت.".into(),
        (false, None) => "This computer isn't connected to the internet. Klue shows what it last read, and refreshes once the internet is back.".into(),
    }
}

/// The title bar's tooltip when the server turned the key down.
pub fn key_refused_tip(name: &str, lang: Lang) -> String {
    if ar(lang) {
        format!("رفض Klue Server على {name} مفتاح هذا الجهاز. أدخل مفتاحًا جديدًا من الإعدادات ← الخادم.")
    } else {
        format!("Klue Server on {name} turned this computer's key down. Enter a new one in Settings → Server.")
    }
}

/// Changes made here that wait for the server, as a sentence to add on.
fn waiting(pending: usize, lang: Lang) -> String {
    match (ar(lang), pending) {
        (_, 0) => String::new(),
        (true, 1) => " تغيير واحد أجريته هنا ينتظر عودته.".into(),
        (true, n) => format!(" {n} تغييرات أجريتها هنا تنتظر عودته."),
        (false, 1) => " One change made here is waiting for it.".into(),
        (false, n) => format!(" {n} changes made here are waiting for it."),
    }
}

pub fn offline_tip(name: &str, pending: usize, lang: Lang) -> String {
    let waiting = waiting(pending, lang);
    if ar(lang) {
        format!("يتعذر الوصول إلى Klue Server على {name} الآن. يعرض Klue آخر ما وصله منه.{waiting}")
    } else {
        format!("Klue Server on {name} can't be reached right now. Klue shows what it last sent.{waiting}")
    }
}

pub fn connecting_to(name: &str, lang: Lang) -> String {
    if ar(lang) { format!("جارٍ الاتصال بـ {name}…") } else { format!("Connecting to {name}…") }
}

/// What connecting copies, with this computer's numbers.
pub fn copies(lines: usize, lang: Lang) -> String {
    match (ar(lang), lines) {
        (true, 0) => "لا توجد خطوط على هذا الجهاز. تنتقل تبويبات الرئيسية وإعدادات التنبيهات وترتيب الشركات.".into(),
        (true, 1) => "خطك الوحيد بكلمة مروره وسجله وتنبيهاته واسمه، وتبويبات الرئيسية، وترتيب الشركات، وإعدادات التنبيهات لكل الأرقام.".into(),
        (true, n) => format!("خطوطك ({n}) بكلمات مرورها وسجلها وتنبيهاتها وأسمائها، وتبويبات الرئيسية، وترتيب الشركات، وإعدادات التنبيهات لكل الأرقام."),
        (false, 0) => "There are no lines on this computer. The Home tabs, the carrier order and the alert settings go.".into(),
        (false, 1) => "Your line with its password, history, alerts and nickname, the Home tabs, the carrier order and the alert settings for all numbers.".into(),
        (false, n) => format!("Your {n} lines with their passwords, history, alerts and nicknames, the Home tabs, the carrier order and the alert settings for all numbers."),
    }
}

/// When the server has lines already.
pub fn merges(lines: usize, lang: Lang) -> String {
    match (ar(lang), lines) {
        (true, 1) => "على الخادم خط واحد بالفعل. الخط الموجود في الجهتين يحتفظ بأحدث قراءة ويجمع السجلين.".into(),
        (true, n) => format!("على الخادم {n} خطوط بالفعل. الخط الموجود في الجهتين يحتفظ بأحدث قراءة ويجمع السجلين."),
        (false, 1) => "The server has a line already. A line on both keeps the newest reading and both histories.".into(),
        (false, n) => format!("The server has {n} lines already. A line on both keeps the newest reading and both histories."),
    }
}

pub fn answered(version: &str, lang: Lang) -> String {
    if ar(lang) { format!("ردّ Klue Server {version}.") } else { format!("Klue Server {version} answered.") }
}

pub fn connected_to(name: &str, lang: Lang) -> String {
    if ar(lang) { format!("تم الاتصال بـ {name}") } else { format!("Connected to {name}") }
}

pub fn version(v: &str, lang: Lang) -> String {
    if ar(lang) { format!("الإصدار {v}") } else { format!("Version {v}") }
}

pub fn older_server(v: &str, lang: Lang) -> String {
    if ar(lang) {
        format!("يعمل الخادم بالإصدار {v}، وهو أقدم من هذا التطبيق. لتحديثه مع الاحتفاظ ببياناته وطريقة تشغيله، شغّل هذا على الخادم:")
    } else {
        format!("The server runs {v}, older than this app. To update it, keeping its data and the way it was started, run this on the server:")
    }
}

pub fn lines_failing(n: usize, lang: Lang) -> String {
    match (ar(lang), n) {
        (true, 1) => "خط واحد يتعذر تحديثه".into(),
        (true, n) => format!("{n} خطوط يتعذر تحديثها"),
        (false, 1) => "A line is failing to refresh".into(),
        (false, n) => format!("{n} lines are failing to refresh"),
    }
}

/// 0 B, 840 KB, 3.2 MB, 18 GB.
pub fn size(bytes: u64, lang: Lang) -> String {
    let units: [(&str, &str); 5] = [("B", "بايت"), ("KB", "كيلوبايت"), ("MB", "ميجابايت"), ("GB", "جيجابايت"), ("TB", "تيرابايت")];
    let mut n = bytes as f64;
    let mut i = 0;
    while n >= 1024.0 && i < units.len() - 1 {
        n /= 1024.0;
        i += 1;
    }
    let number = if i == 0 || n >= 10.0 { format!("{n:.0}") } else { format!("{n:.1}") };
    let unit = if ar(lang) { units[i].1 } else { units[i].0 };
    format!("{number} {unit}")
}

pub fn free_of(free: u64, total: Option<u64>, lang: Lang) -> String {
    match total {
        Some(t) => part_of(free, t, lang),
        None => size(free, lang),
    }
}

/// "1.1 GB of 3.8 GB".
pub fn part_of(part: u64, total: u64, lang: Lang) -> String {
    if ar(lang) { format!("{} من {}", size(part, lang), size(total, lang)) } else { format!("{} of {}", size(part, lang), size(total, lang)) }
}

/// "2 cores", "نواتان".
pub fn cores(n: u32, lang: Lang) -> String {
    match (ar(lang), n) {
        (false, 1) => "1 core".into(),
        (false, n) => format!("{n} cores"),
        (true, 1) => "نواة واحدة".into(),
        (true, 2) => "نواتان".into(),
        (true, 3..=10) => format!("{n} أنوية"),
        (true, n) => format!("{n} نواة"),
    }
}

pub fn cleaned(freed: u64, lang: Lang) -> String {
    if ar(lang) { format!("تم تحرير {}", size(freed, lang)) } else { format!("Freed {}", size(freed, lang)) }
}

pub fn disk_low(free: u64, lang: Lang) -> String {
    let mb = free / (1024 * 1024);
    if ar(lang) { format!("القرص يكاد يمتلئ: متبقٍ {mb} ميجابايت") } else { format!("The disk is nearly full: {mb} MB left") }
}

pub fn channel_failing(channel: &str, error: &str, lang: Lang) -> String {
    if ar(lang) { format!("يتعذر الإرسال عبر {channel}: {error}") } else { format!("{channel} can't send: {error}") }
}

pub fn connected_now(n: usize, lang: Lang) -> String {
    match (ar(lang), n) {
        (true, 0) => "لا يوجد جهاز متصل الآن".into(),
        (true, 1) => "جهاز واحد متصل الآن".into(),
        (true, 2) => "جهازان متصلان الآن".into(),
        (true, n) => format!("{n} أجهزة متصلة الآن"),
        (false, 1) => "1 connected now".into(),
        (false, n) => format!("{n} connected now"),
    }
}

/// "3 days, 4 hours".
pub fn duration(d: chrono::Duration, lang: Lang) -> String {
    use crate::i18n::{Span, count};
    let mins = d.num_minutes().max(0);
    let (days, hours, minutes) = (mins / (24 * 60), (mins / 60) % 24, mins % 60);
    let and = if ar(lang) { " و" } else { ", " };
    match (days, hours) {
        (0, 0) => count(minutes.max(1), Span::Minute, lang),
        (0, h) => count(h, Span::Hour, lang),
        (d, 0) => count(d, Span::Day, lang),
        (d, h) => format!("{}{and}{}", count(d, Span::Day, lang), count(h, Span::Hour, lang)),
    }
}

pub fn restore_to(at: DateTime<Utc>, lang: Lang) -> String {
    let date = crate::i18n::date_long(at, lang);
    if ar(lang) { format!("عُد إلى ما كان عليه هذا الجهاز يوم {date}") } else { format!("Go back to how this computer was on {date}") }
}

pub fn erase_hint(others: usize, lang: Lang) -> String {
    let base = if ar(lang) {
        "خطوطه وكلمات المرور وإعدادات تيليجرام والبريد والـ Webhooks."
    } else {
        "Its lines, passwords, and the Telegram, email and webhook settings."
    };
    let more = match (ar(lang), others) {
        (true, 0) => " لا يستخدمه جهاز آخر.".to_string(),
        (true, 1) => " يستخدمه جهاز آخر وسيفقدها أيضًا.".to_string(),
        (true, n) => format!(" تستخدمه {n} أجهزة أخرى وستفقدها أيضًا."),
        (false, 0) => " No other device uses it.".to_string(),
        (false, 1) => " Another device uses it and loses them too.".to_string(),
        (false, n) => format!(" {n} other devices use it and lose them too."),
    };
    format!("{base}{more}")
}

pub fn bot(name: &str, lang: Lang) -> String {
    if ar(lang) { format!("بوتك: ‎@{name}") } else { format!("Your bot: @{name}") }
}

pub fn link_works_until(at: &str, lang: Lang) -> String {
    if ar(lang) { format!("يعمل حتى {at}") } else { format!("Works until {at}") }
}

pub fn not_sent(error: &str, lang: Lang) -> String {
    if ar(lang) { format!("لم يُرسل: {error}") } else { format!("Didn't send: {error}") }
}

pub fn millis(ms: u64, lang: Lang) -> String {
    if ar(lang) { format!("{ms} مللي ثانية") } else { format!("{ms} ms") }
}

pub fn server_said(detail: &str, lang: Lang) -> String {
    if ar(lang) { format!("قال الخادم: {detail}") } else { format!("The server said: {detail}") }
}

pub fn time_zone(tz: &str, lang: Lang) -> String {
    if ar(lang) { format!("بتوقيت الخادم ({tz})") } else { format!("In the server's time zone ({tz})") }
}

/// "All lines", "2 of 5 lines".
pub fn lines_summary(all: bool, picked: usize, total: usize, lang: Lang) -> String {
    match (ar(lang), all) {
        (true, true) => "كل الخطوط".into(),
        (false, true) => "All lines".into(),
        (true, false) if picked == 0 => "لا خطوط".into(),
        (false, false) if picked == 0 => "No lines".into(),
        (true, false) => format!("{picked} من {total} خطوط"),
        (false, false) => format!("{picked} of {total} lines"),
    }
}

pub fn email_daily(at: &str, lang: Lang) -> String {
    if ar(lang) { format!("كل وجهة تصلها التنبيهات والتقرير اليومي (الساعة {at}) لخطوطها فقط.") } else { format!("Each destination gets alerts and the daily report ({at}) for its own lines only.") }
}

pub fn seen(ago: &str, lang: Lang) -> String {
    if ar(lang) { format!("آخر ظهور منذ {ago}") } else { format!("Seen {ago} ago") }
}

pub fn connected_text(added: usize, merged: usize, lang: Lang) -> String {
    match (ar(lang), merged) {
        (true, 0) if added == 0 => "لم تكن على هذا الجهاز خطوط، وصار يعرض خطوط الخادم. من الآن تتم التحديثات هناك.".to_string(),
        (false, 0) if added == 0 => "This computer had no lines; it shows the server's now. From now on, refreshes happen there.".to_string(),
        (true, 0) => format!("وصلت خطوط هذا الجهاز إلى الخادم ({added}). من الآن تتم التحديثات هناك."),
        (true, _) => format!("وصلت خطوط هذا الجهاز إلى الخادم: {added} جديدة و{merged} دُمجت مع خطوط كانت عليه. من الآن تتم التحديثات هناك."),
        (false, 0) => format!("This computer's lines are on the server ({added}). From now on, refreshes happen there."),
        (false, _) => format!("This computer's lines are on the server: {added} new, and {merged} merged with lines it had. From now on, refreshes happen there."),
    }
}

/// "5 min", "3 hours", "2 days": how long ago, roughly.
pub fn ago(d: chrono::Duration, lang: Lang) -> String {
    use crate::i18n::{Span, count};
    let mins = d.num_minutes().max(1);
    if mins < 60 {
        count(mins, Span::Minute, lang)
    } else if mins < 48 * 60 {
        count(mins / 60, Span::Hour, lang)
    } else {
        count(mins / (24 * 60), Span::Day, lang)
    }
}

/// What went wrong talking to the server, for people.
pub fn error(e: &crate::server::Error, lang: Lang) -> String {
    use crate::server::Error;
    let w = words(lang);
    match e {
        Error::Unreachable(_) => w.unreachable.to_string(),
        Error::Offline => w.offline_here.to_string(),
        Error::WrongServer => w.wrong_server.to_string(),
        Error::WrongKey => w.wrong_key.to_string(),
        Error::NotAllowed => w.not_allowed.to_string(),
        Error::Fetch(e) => crate::i18n::error_title(e, lang).to_string(),
        Error::Server(detail) => server_said(detail, lang),
    }
}
