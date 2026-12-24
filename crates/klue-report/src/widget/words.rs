//! What a widget's choices are called, and how to put one on a phone, for the wizards in the
//! app and in the Telegram bot.

use klue_core::{
    store::Lang,
    widget::{By, Colours, Show, Size, Style},
};

use crate::words::pick;

pub fn show(s: Show, lang: Lang) -> &'static str {
    match s {
        Show::Quota => pick(lang, "Remaining quota", "المتبقي من الباقة"),
        Show::Usage => pick(lang, "Usage", "الاستهلاك"),
    }
}

pub fn by(b: By, lang: Lang) -> &'static str {
    match b {
        By::Today => pick(lang, "Today", "اليوم"),
        By::Week => pick(lang, "7 days", "7 أيام"),
        By::Cycle => pick(lang, "This cycle", "هذه الدورة"),
        By::Cycles => pick(lang, "Past cycles", "الدورات"),
        By::Months => pick(lang, "Months", "الشهور"),
    }
}

pub fn style(s: Style, lang: Lang) -> &'static str {
    match s {
        Style::Tank => pick(lang, "Tank", "الخزان"),
        Style::Poster => pick(lang, "Poster", "الملصق"),
    }
}

pub fn colours(c: Colours, lang: Lang) -> &'static str {
    match c {
        Colours::Light => pick(lang, "Light", "فاتح"),
        Colours::Dark => pick(lang, "Dark", "داكن"),
        Colours::Carrier => pick(lang, "Carrier", "ألوان الشركة"),
        Colours::CarrierDark => pick(lang, "Carrier, dark", "الشركة، داكن"),
    }
}

pub fn size(s: Size, lang: Lang) -> &'static str {
    match s {
        Size::Small => pick(lang, "Small", "صغير"),
        Size::Medium => pick(lang, "Medium", "متوسط"),
        Size::Large => pick(lang, "Large", "كبير"),
        Size::Circle => pick(lang, "Lock Screen, round", "شاشة القفل، دائري"),
        Size::Rectangle => pick(lang, "Lock Screen, wide", "شاشة القفل، عريض"),
        Size::W2x2 => "2 × 2",
        Size::W4x1 => "4 × 1",
        Size::W4x2 => "4 × 2",
        Size::W4x3 => "4 × 3",
    }
}

/// "Usage, 7 days".
pub fn about(s: Show, b: By, lang: Lang) -> String {
    match s {
        Show::Quota => show(s, lang).to_string(),
        Show::Usage => format!("{}{}{}", show(s, lang), pick(lang, ", ", "، "), by(b, lang)),
    }
}

/// When a phone last fetched it: "Fetched 5 min ago".
pub fn fetched_ago(ago: &str, lang: Lang) -> String {
    if lang == Lang::Ar { format!("جُلب منذ {ago}") } else { format!("Fetched {ago} ago") }
}

/// Where the phone gets the script or the link from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    /// The app on a computer: they're copied or saved there.
    Computer,
    /// The message from the bot these steps are in, read on the phone itself.
    Chat,
}

/// What to do on the phone, in order. `name` is the script's; `local` says the address works
/// on the server's own network, and `own_certificate` that no phone knows its certificate.
pub fn phone_steps(size: Size, name: &str, local: bool, own_certificate: bool, from: From, lang: Lang) -> Vec<String> {
    let ar = lang == Lang::Ar;
    let mut steps: Vec<String> = Vec::new();
    let mut step = |en: String, arabic: String| steps.push(if ar { arabic } else { en });
    if size.is_android() {
        let cells = self::size(size, lang);
        step(
            "Install an app that shows a picture from a link on the Home Screen, such as Better URL Image Widget. It's free on Google Play.".into(),
            "ثبّت تطبيقًا يعرض صورة من رابط على الشاشة الرئيسية، مثل Better URL Image Widget. هو مجاني على Google Play.".into(),
        );
        match from {
            From::Computer => step("Send the link to your phone, in a message to yourself for example, and copy it there.".into(), "أرسل الرابط إلى هاتفك، في رسالة إلى نفسك مثلًا، وانسخه هناك.".into()),
            From::Chat => step("Copy the link with the button below.".into(), "انسخ الرابط بالزر بالأسفل.".into()),
        }
        step(
            format!("Add the app's widget to the Home Screen at {cells}, paste the link into it, and set it to show the whole picture without stretching it, and to refresh every 15 minutes or so."),
            format!("أضف ويدجت التطبيق إلى الشاشة الرئيسية بمساحة {cells}، والصق الرابط فيه، واضبطه ليعرض الصورة كاملة دون تمديد، ويتحدث كل 15 دقيقة تقريبًا."),
        );
        if own_certificate {
            step("Turn on its option to accept untrusted certificates: your server makes its own.".into(), "فعّل فيه خيار قبول الشهادات غير الموثوقة: خادمك يصنع شهادته بنفسه.".into());
        }
        step("If the widget's corners show, add &corner=0 to the end of the link.".into(), "إن ظهرت أركان الويدجت، فأضف \u{200E}&corner=0\u{200E} إلى آخر الرابط.".into());
        return steps;
    }
    step("Get Scriptable from the App Store on your iPhone. It's free.".into(), "نزّل Scriptable على الآيفون من App Store. هو مجاني.".into());
    match from {
        From::Computer => {
            step("Send the script to your phone, in a message to yourself for example, and copy it there.".into(), "أرسل السكربت إلى هاتفك، في رسالة إلى نفسك مثلًا، وانسخه هناك.".into());
            step(
                format!("In Scriptable, tap +, paste, and name it \"{name}\". Run it once to see the widget."),
                format!("في Scriptable اضغط +، والصقه، وسمّه \"{name}\". ثم شغّله مرة لتتأكد من ظهور الويدجت."),
            );
        }
        From::Chat => {
            step(
                "Open the file above, tap Share, then Save to Files, and pick the Scriptable folder in iCloud Drive. Without that folder, copy the file's text, tap + in Scriptable and paste it.".into(),
                "افتح الملف بالأعلى، واضغط مشاركة ثم \"حفظ في الملفات\"، واختر مجلد Scriptable في iCloud Drive. إن لم تجد المجلد، فانسخ نص الملف، ثم اضغط + في Scriptable والصقه.".into(),
            );
            step("Run it once in Scriptable to see the widget.".into(), "شغّله مرة في Scriptable لتتأكد من ظهور الويدجت.".into());
        }
    }
    if local {
        step(
            "When the iPhone asks to let Scriptable find devices on your local network, allow it.".into(),
            "عندما يطلب الآيفون السماح لـ Scriptable بالوصول إلى الشبكة المحلية، اضغط \"سماح\".".into(),
        );
    }
    if size.is_lock_screen() {
        step(
            "Touch and hold the Lock Screen, tap Customize, then Lock Screen, and add Scriptable's widget in the space below the clock.".into(),
            "اضغط مطولًا على شاشة القفل، ثم \"تخصيص\"، ثم شاشة القفل، وأضف ويدجت Scriptable في المكان أسفل الساعة.".into(),
        );
    } else {
        step(
            format!("Touch and hold the Home Screen, tap Edit, then Add Widget, and pick Scriptable in {}.", self::size(size, lang)),
            format!("اضغط مطولًا على الشاشة الرئيسية، ثم \"تعديل\"، ثم أضف ويدجت، واختر Scriptable بالحجم {}.", self::size(size, lang)),
        );
    }
    match from {
        From::Computer => step(
            format!("Tap the widget while you're still editing, and choose \"{name}\" as its Script."),
            format!("اضغط على الويدجت وأنت في وضع التعديل، وفي خانة Script اختر \"{name}\"."),
        ),
        From::Chat => step("Tap the widget while you're still editing, and choose this script for it.".into(), "اضغط على الويدجت وأنت في وضع التعديل، وفي خانة Script اختر هذا السكربت.".into()),
    }
    steps
}
