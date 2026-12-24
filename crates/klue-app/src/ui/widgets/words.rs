//! What the widget wizard and Settings → Widgets say, in English and Arabic.

use klue_core::store::Lang;
pub use klue_report::widget::words::{From, about, by, colours, fetched_ago, phone_steps, show, size, style};

pub struct Words {
    pub widgets: &'static str,
    pub make: &'static str,
    pub kicker: &'static str,
    pub steps: [&'static str; 4],

    // What it shows
    pub show_title: &'static str,
    pub phone: &'static str,
    pub iphone: &'static str,
    pub android: &'static str,
    pub shows: &'static str,
    pub quota_hint: &'static str,
    pub usage_hint: &'static str,
    pub over: &'static str,
    pub line: &'static str,
    pub lines: &'static str,
    pub lines_hint: &'static str,
    pub most_lines: &'static str,

    // How it looks
    pub look_title: &'static str,
    pub size: &'static str,
    pub iphone_size_hint: &'static str,
    pub android_size_hint: &'static str,
    pub several_hint: &'static str,
    pub style: &'static str,
    pub colours: &'static str,
    pub lock_hint: &'static str,
    pub language: &'static str,

    // The preview
    pub preview: &'static str,
    pub preview_hint: &'static str,
    pub pick_a_line: &'static str,
    pub drawing: &'static str,

    // Reaching the server
    pub reach_title: &'static str,
    pub needs_server: &'static str,
    pub needs_server_text: &'static str,
    pub set_up_server: &'static str,
    pub how_to: &'static str,
    pub old_server: &'static str,
    pub address: &'static str,
    pub address_hint: &'static str,
    pub local_address: &'static str,
    pub wrong_address: &'static str,
    pub not_klue: &'static str,
    pub other_certificate: &'static str,
    pub no_answer: &'static str,
    pub make_it: &'static str,
    pub checking: &'static str,
    pub anyway: &'static str,
    pub next: &'static str,

    // On the phone
    pub phone_title: &'static str,
    pub ready: &'static str,
    pub ready_link: &'static str,
    pub copy_script: &'static str,
    pub copy_link: &'static str,
    pub save_script: &'static str,
    pub android_script: &'static str,
    pub icloud_hint: &'static str,
    pub get_app: &'static str,
    pub waiting: &'static str,
    pub fetched: &'static str,
    pub key_note: &'static str,
    pub guide: &'static str,

    // Settings → Widgets
    pub intro: &'static str,
    pub made: &'static str,
    pub none: &'static str,
    pub loading: &'static str,
    pub script: &'static str,
    pub link: &'static str,
    pub not_fetched: &'static str,
    pub revoke_text: &'static str,
}

static EN: Words = Words {
    widgets: "Widgets",
    make: "Make a widget",
    kicker: "Phone widget",
    steps: ["What it shows", "Look", "Connection", "Your phone"],

    show_title: "What should it show?",
    phone: "Your phone",
    iphone: "iPhone",
    android: "Android",
    shows: "The widget is about",
    quota_hint: "What's left, add-ons and gifts, and your balance",
    usage_hint: "How much you've used, on a chart",
    over: "Usage of",
    line: "Line",
    lines: "Lines",
    lines_hint: "Pick up to 6. More than one needs a large widget.",
    most_lines: "A widget shows 6 lines at most.",

    look_title: "How should it look?",
    size: "Size",
    iphone_size_hint: "This is for the preview. On the iPhone, the widget takes whichever size you add to the Home Screen or the Lock Screen.",
    android_size_hint: "In Home Screen cells, across and down. Give the widget this much room on the phone.",
    several_hint: "Several lines need the large size. Pick one line for the others.",
    style: "Style",
    colours: "Colors",
    lock_hint: "The iPhone colors Lock Screen widgets itself. These are for the Home Screen, where the same script works too.",
    language: "Language",

    preview: "Preview",
    preview_hint: "Your own lines, as they are now",
    pick_a_line: "Pick a line to see it here",
    drawing: "Drawing…",

    reach_title: "How does your phone reach Klue Server?",
    needs_server: "Widgets need Klue Server",
    needs_server_text: "It draws the widget, so your phone gets it at any time, even while this computer is off. Set it up on a VPS or a computer that stays on, then come back here: Klue remembers what you picked.",
    set_up_server: "Connect to Klue Server",
    how_to: "How to set it up",
    old_server: "Widgets need Klue Server 0.9 or later. To update it, run this on the server:",
    address: "The server's address, as your phone sees it",
    address_hint: "An IP or a domain. If you put a reverse proxy in front, write the whole link, as in https://klue.example.com.",
    local_address: "This address works on the server's own network only. Away from home the phone keeps showing the last picture for a few hours, then says it can't reach the server. Use a public address or a VPN such as Tailscale to have it everywhere.",
    wrong_address: "This isn't an address. Write an IP or a domain, such as 203.0.113.7 or klue.example.com:8443.",
    not_klue: "Something answers at this address, but it isn't Klue Server 0.9 or later.",
    other_certificate: "Another server answers at this address: its certificate isn't your server's, and phones wouldn't trust it.",
    no_answer: "Nothing answered at this address from this computer. If your phone can reach it where this computer can't, make the widget anyway.",
    make_it: "Make the widget",
    checking: "Checking the address…",
    anyway: "Make it anyway",
    next: "Next",

    phone_title: "Put it on your phone",
    ready: "The script is ready, with everything you picked in it.",
    ready_link: "The link is ready. It's a picture, with everything you picked in it.",
    copy_script: "Copy the script",
    copy_link: "Copy the link",
    save_script: "Save as a file",
    android_script: "There's a script too, for Scriptable for Android: another developer's app, from its own website. Paste it into a new script there.",
    icloud_hint: "With iCloud Drive on this computer, save the file into its Scriptable folder and it shows up in the app by itself.",
    get_app: "Get the app",
    waiting: "Waiting for your phone to fetch the widget…",
    fetched: "Your phone fetched the widget. It's working.",
    key_note: "It has a key of its own, which gets this widget's picture and nothing else. Revoke it any time in Settings → Widgets.",
    guide: "More about widgets",

    intro: "Your lines on your phone's Home Screen or Lock Screen, drawn by Klue Server. Pick what it shows and how it looks, and get a script or a link for a free app on the phone.",
    made: "Your widgets",
    none: "No widgets yet.",
    loading: "Loading the widgets…",
    script: "Script",
    link: "Link",
    not_fetched: "Not fetched lately",
    revoke_text: "Revoke this widget? The phone stops getting its picture at once.",
};

static AR: Words = Words {
    widgets: "الويدجت",
    make: "أنشئ ويدجت",
    kicker: "ويدجت للهاتف",
    steps: ["المحتوى", "الشكل", "الاتصال", "هاتفك"],

    show_title: "ماذا يعرض؟",
    phone: "هاتفك",
    iphone: "آيفون",
    android: "أندرويد",
    shows: "موضوع الويدجت",
    quota_hint: "المتبقي مع الإضافات والهدايا، ورصيدك",
    usage_hint: "ما استهلكته، على رسم بياني",
    over: "استهلاك",
    line: "الخط",
    lines: "الخطوط",
    lines_hint: "اختر حتى 6 خطوط. أكثر من خط يحتاج إلى ويدجت كبير.",
    most_lines: "يعرض الويدجت 6 خطوط على الأكثر.",

    look_title: "كيف يبدو؟",
    size: "الحجم",
    iphone_size_hint: "هذا للمعاينة. على الآيفون يأخذ الويدجت الحجم الذي تضيفه على الشاشة الرئيسية أو شاشة القفل.",
    android_size_hint: "بخانات الشاشة الرئيسية، عرضًا ثم طولًا. أعطِ الويدجت هذه المساحة على الهاتف.",
    several_hint: "عرض أكثر من خط يحتاج إلى الحجم الكبير. اختر خطًا واحدًا لباقي الأحجام.",
    style: "التصميم",
    colours: "الألوان",
    lock_hint: "يلوّن الآيفون ويدجت شاشة القفل بنفسه. هذه الألوان للشاشة الرئيسية، حيث يعمل السكربت نفسه أيضًا.",
    language: "اللغة",

    preview: "معاينة",
    preview_hint: "خطوطك كما هي الآن",
    pick_a_line: "اختر خطًا لتراه هنا",
    drawing: "جارٍ الرسم…",

    reach_title: "كيف يصل هاتفك إلى Klue Server؟",
    needs_server: "يحتاج الويدجت إلى Klue Server",
    needs_server_text: "هو من يرسم الويدجت، فيصل إلى هاتفك في أي وقت حتى وهذا الجهاز مغلق. شغّله على VPS أو على جهاز يبقى يعمل، ثم عد إلى هنا: يتذكر Klue ما اخترته.",
    set_up_server: "اتصل بـ Klue Server",
    how_to: "طريقة تشغيله",
    old_server: "يحتاج الويدجت إلى Klue Server 0.9 أو أحدث. لتحديثه، شغّل هذا على الخادم:",
    address: "عنوان الخادم كما يراه هاتفك",
    address_hint: "عنوان IP أو نطاق. إن كان أمامه reverse proxy فاكتب الرابط كاملًا، مثل https://klue.example.com.",
    local_address: "يعمل هذا العنوان على شبكة الخادم فقط. خارج المنزل يعرض الهاتف آخر صورة لبضع ساعات، ثم يقول إنه لا يصل إلى الخادم. استخدم عنوانًا عامًا أو VPN مثل Tailscale ليعمل في كل مكان.",
    wrong_address: "هذا ليس عنوانًا. اكتب عنوان IP أو نطاقًا، مثل 203.0.113.7 أو klue.example.com:8443.",
    not_klue: "يوجد ما يرد على هذا العنوان، لكنه ليس Klue Server 0.9 أو أحدث.",
    other_certificate: "يرد خادم آخر على هذا العنوان: شهادته ليست شهادة خادمك، ولن تثق بها الهواتف.",
    no_answer: "لم يرد شيء على هذا العنوان من هذا الجهاز. إن كان هاتفك يصل إليه حيث لا يصل هذا الجهاز، فأنشئ الويدجت على أي حال.",
    make_it: "أنشئ الويدجت",
    checking: "جارٍ فحص العنوان…",
    anyway: "أنشئه على أي حال",
    next: "التالي",

    phone_title: "ضعه على هاتفك",
    ready: "السكربت جاهز، وفيه كل ما اخترته.",
    ready_link: "الرابط جاهز. هو صورة فيها كل ما اخترته.",
    copy_script: "انسخ السكربت",
    copy_link: "انسخ الرابط",
    save_script: "احفظه كملف",
    android_script: "يوجد سكربت أيضًا، لتطبيق Scriptable for Android: تطبيق لمطوّر آخر من موقعه. الصقه في سكربت جديد هناك.",
    icloud_hint: "إن كان iCloud Drive على هذا الجهاز، فاحفظ الملف في مجلد Scriptable داخله ليظهر في التطبيق وحده.",
    get_app: "نزّل التطبيق",
    waiting: "في انتظار أن يجلب هاتفك الويدجت…",
    fetched: "جلب هاتفك الويدجت. كل شيء يعمل.",
    key_note: "للويدجت مفتاح خاص به يجلب صورة هذا الويدجت ولا شيء غيرها. يمكنك إلغاؤه في أي وقت من الإعدادات ← الويدجت.",
    guide: "المزيد عن الويدجت",

    intro: "خطوطك على الشاشة الرئيسية لهاتفك أو على شاشة القفل، يرسمها Klue Server. اختر ما يعرضه وكيف يبدو، واحصل على سكربت أو رابط لتطبيق مجاني على الهاتف.",
    made: "ما أنشأته",
    none: "لا يوجد ويدجت بعد.",
    loading: "جارٍ التحميل…",
    script: "السكربت",
    link: "الرابط",
    not_fetched: "لم يُجلب مؤخرًا",
    revoke_text: "إلغاء هذا الويدجت؟ يتوقف وصول صورته إلى الهاتف فورًا.",
};

pub fn words(lang: Lang) -> &'static Words {
    match lang {
        Lang::En => &EN,
        Lang::Ar => &AR,
    }
}

pub fn key_failed(why: &str, lang: Lang) -> String {
    if lang == Lang::Ar { format!("لم يُنشئ الخادم المفتاح. {why}") } else { format!("The server didn't make the widget's key. {why}") }
}

pub fn script_saved(path: &str, lang: Lang) -> String {
    if lang == Lang::Ar { format!("حُفظ في {path}") } else { format!("Saved to {path}") }
}
