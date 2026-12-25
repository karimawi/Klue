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
        // What the app calls its settings, as it does in every language.
        const CERTIFICATES: &str = "Accept untrusted SSL certificates";
        let cells = self::size(size, lang);
        step("Install Better URL Image Widget from Google Play. It's free.".into(), "ثبّت Better URL Image Widget من Google Play. هو مجاني.".into());
        match from {
            From::Computer => step(
                "Get the link to your phone: scan its QR code, or send the link to yourself. Copy it there.".into(),
                "انقل الرابط إلى هاتفك: امسح رمز QR الخاص به، أو أرسل الرابط إلى نفسك. ثم انسخه هناك.".into(),
            ),
            From::Chat => step("Copy the link with the button below.".into(), "انسخ الرابط بالزر بالأسفل.".into()),
        }
        step(
            "Touch and hold the Home Screen, open Widgets, and add Better URL Image Widget. It opens its settings.".into(),
            "اضغط مطولًا على الشاشة الرئيسية، وافتح الويدجت (الأدوات)، وأضف Better URL Image Widget. ستفتح إعداداته.".into(),
        );
        if own_certificate {
            step(
                format!("Tap \"URL\" and paste the link. Below it, turn on \"{CERTIFICATES}\": your server makes its own."),
                format!("اضغط \"URL\" والصق الرابط. وتحته فعّل \"{CERTIFICATES}\": خادمك يصنع شهادته بنفسه."),
            );
        } else {
            step("Tap \"URL\" and paste the link.".into(), "اضغط \"URL\" والصق الرابط.".into());
        }
        step(
            "Under \"Scaling\", pick one that fits the whole picture: \"Fill and Center\" cuts its edges off. \"Update Schedule\" is how often it asks for a new one.".into(),
            "من \"Scaling\" اختر ما يعرض الصورة كاملة (Fit): الخيار \"Fill and Center\" يقص أطرافها. و\"Update Schedule\" هو كل كم من الوقت يطلب صورة جديدة.".into(),
        );
        if local {
            step(
                "If Android asks to let the app find devices on your local network, allow it.".into(),
                "إن طلب أندرويد السماح للتطبيق بالوصول إلى الأجهزة على الشبكة المحلية، فاسمح له.".into(),
            );
        }
        step(
            format!("Back on the Home Screen, touch and hold the widget and stretch it to {cells}. It starts smaller."),
            format!("على الشاشة الرئيسية اضغط مطولًا على الويدجت ومدّه إلى {cells}، فهو يبدأ أصغر."),
        );
        step(
            "If its corners show, add the widget again with &corner=0 at the end of the link.".into(),
            "إن ظهرت أركانه، فأضف الويدجت من جديد وفي آخر الرابط \u{200E}&corner=0\u{200E}.".into(),
        );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_steps_name_the_apps_own_settings() {
        for lang in [Lang::En, Lang::Ar] {
            for from in [From::Computer, From::Chat] {
                let steps = |local, own| phone_steps(Size::W4x2, "", local, own, from, lang);
                let own = steps(false, true).join("\n");
                for says in ["Better URL Image Widget", "\"URL\"", "\"Accept untrusted SSL certificates\"", "\"Scaling\"", "\"Update Schedule\"", "4 × 2", "&corner=0"] {
                    assert!(own.contains(says), "{says}\n{own}");
                }
                // With a domain the phone checks the certificate as usual.
                assert!(!steps(false, false).join("\n").contains("untrusted"));
                assert_eq!(steps(true, true).len(), steps(false, true).len() + 1);
            }
        }
    }
}
