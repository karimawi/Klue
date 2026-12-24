//! The widget wizard in a chat: one message with a picture of the widget, redrawn with every
//! choice, and buttons under it for the steps the app's wizard has. At the end the phone gets
//! its script (or, on Android, the picture's link) right where it's needed.
//!
//! A chat makes widgets of the lines it sees and no others, and a widget it made goes on
//! showing only what the chat still sees (see `within_chat` in the API).

use std::{collections::HashMap, sync::Arc, time::Duration};

use klue_core::{
    store::{Account, Lang},
    widget::{By, Colours, Show, Size, Style, Widget},
};
use klue_engine::{
    remote::{Lines, MadeIn, SubKey, SubKeyRequest, WIDGET_PATH},
    script::{self, Script},
};
use klue_report::{
    widget::words::{self as choices, From},
    words::{self, pick},
};
use serde_json::{Value, json};
use wreq::{
    StatusCode,
    multipart::{Form, Part},
    tls::TlsInfo,
};

use super::{Api, chats, footer, html, lines_of, not_shared, truncate, visible};
use crate::{channels::text, state::State};

const IPHONE_APP: &str = "https://apps.apple.com/app/scriptable/id1405459188";
const ANDROID_APP: &str = "https://play.google.com/store/apps/details?id=com.yktp.betterurlimagewidget";

/// A widget being put together in a chat.
#[derive(Debug, Clone)]
pub(super) struct Draft {
    widget: Widget,
    step: Step,
    /// The wizard's message.
    message: i64,
    /// The server's address for the phone, as [`script::address`] writes it.
    address: Option<String>,
    /// The message that asked for the address, which a reply answers.
    asked: Option<i64>,
    /// The address is being tried: buttons do nothing meanwhile.
    busy: bool,
}

/// Widgets being put together, by chat.
pub(super) type Drafts = HashMap<i64, Draft>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Shows,
    Look,
    Reach,
}

/// The address to offer: the one this chat's last widget was made with, the server's own
/// setting, or how the app on a computer gets here.
fn likely_address(state: &State, chat: i64) -> Option<String> {
    let last = made_here(state, chat).into_iter().max_by_key(|k| k.created_at).and_then(|k| k.chat).map(|c| c.address).filter(|a| !a.is_empty());
    let set = || std::env::var("KLUE_ADDRESS").ok().and_then(|a| script::address(&a));
    // An app on the server itself is no guide for a phone.
    let here = |a: &String| matches!(script::host(a), "localhost" | "127.0.0.1" | "::1" | "[::1]");
    let seen = || state.reached_at.read().ok().and_then(|a| a.clone()).filter(|a| !here(a));
    last.or_else(set).or_else(seen)
}

fn names(widget: &Widget, lines: &[Account]) -> Vec<String> {
    widget.lines.iter().filter_map(|id| lines.iter().find(|a| a.id == *id)).map(|a| a.display_name()).collect()
}

/// The widgets made in this chat.
fn made_here(state: &State, chat: i64) -> Vec<SubKey> {
    state.keys.list().into_iter().filter(|k| k.widget.is_some() && k.chat.as_ref().is_some_and(|c| c.id == chat)).collect()
}

// ---------------------------------------------------------------------------------------
// Buttons and words

fn button(text: impl Into<String>, data: impl std::fmt::Display) -> Value {
    json!({ "text": text.into(), "callback_data": format!("w:{data}") })
}

/// A choice, ticked when it's the one.
fn choice(text: &str, on: bool, data: impl std::fmt::Display) -> Value {
    button(if on { format!("✅ {text}") } else { text.to_string() }, data)
}

fn back(lang: Lang, data: &str) -> Value {
    button(pick(lang, "⬅ Back", "➡ رجوع"), data)
}

fn keyboard(draft: &Draft, lines: &[Account], look: &klue_report::Look) -> Value {
    let lang = look.lang;
    let w = &draft.widget;
    let next = button(pick(lang, "Next ➡", "التالي ⬅"), "next");
    let mut rows: Vec<Vec<Value>> = Vec::new();
    match draft.step {
        Step::Shows => {
            let android = w.size.is_android();
            rows.push(vec![choice(pick(lang, "iPhone", "آيفون"), !android, "phone:iphone"), choice(pick(lang, "Android", "أندرويد"), android, "phone:android")]);
            rows.push(Show::ALL.iter().map(|s| choice(choices::show(*s, lang), w.show == *s, format!("show:{}", s.id()))).collect());
            if w.show == Show::Usage {
                let by: Vec<Value> = By::ALL.iter().map(|b| choice(choices::by(*b, lang), w.by == *b, format!("by:{}", b.id()))).collect();
                rows.extend(by.chunks(3).map(<[Value]>::to_vec));
            }
            for line in lines {
                let place = w.lines.iter().position(|id| *id == line.id);
                // Several are numbered, in the order the widget has them.
                let mark = match place {
                    Some(i) if w.lines.len() > 1 => format!("{} ", ["①", "②", "③", "④", "⑤", "⑥"][i.min(5)]),
                    Some(_) => "✅ ".into(),
                    None => String::new(),
                };
                let left = text::facts(line, look).main.map(|m| format!(" · {}", m.left)).unwrap_or_default();
                rows.push(vec![button(format!("{mark}{}{left}", line.display_name()), format!("line:{}", line.id))]);
            }
            rows.push(vec![button(pick(lang, "✖ Cancel", "✖ إلغاء"), "cancel"), next]);
        }
        Step::Look => {
            rows.push(Style::ALL.iter().map(|s| choice(choices::style(*s, lang), w.style == *s, format!("style:{}", s.id()))).collect());
            let looks: Vec<Value> = Colours::ALL.iter().map(|c| choice(choices::colours(*c, lang), w.look == *c, format!("look:{}", c.id()))).collect();
            rows.extend(looks.chunks(2).map(<[Value]>::to_vec));
            let sizes: &[Size] = if w.size.is_android() { &Size::ANDROID } else { &Size::IPHONE };
            let size = |s: &Size| choice(choices::size(*s, lang), w.size == *s, format!("size:{}", s.id()));
            let (home, lock): (Vec<&Size>, Vec<&Size>) = sizes.iter().filter(|s| !w.several() || s.takes_several()).partition(|s| !s.is_lock_screen());
            rows.push(home.into_iter().map(size).collect());
            rows.push(lock.into_iter().map(size).collect());
            rows.push([(Lang::En, "en", "English"), (Lang::Ar, "ar", "العربية")].into_iter().map(|(l, id, name)| choice(name, w.lang == l, format!("lang:{id}"))).collect());
            rows.push(vec![back(lang, "back"), next]);
        }
        Step::Reach => {
            if draft.address.is_some() {
                rows.push(vec![button(pick(lang, "✅ Make the widget", "✅ أنشئ الويدجت"), "make")]);
            }
            rows.push(vec![back(lang, "back"), button(pick(lang, "✏️ Another address", "✏️ عنوان آخر"), "address")]);
        }
    }
    rows.retain(|r| !r.is_empty());
    json!({ "inline_keyboard": rows })
}

fn caption(draft: &Draft, lang: Lang) -> String {
    let w = &draft.widget;
    match draft.step {
        Step::Shows => {
            let mut s = pick(
                lang,
                "🧩 <b>What should the widget show?</b> · 1/3\nThe picture is your own lines, as they are now.",
                "🧩 <b>ماذا يعرض الويدجت؟</b> · 1/3\nالصورة لخطوطك كما هي الآن.",
            )
            .to_string();
            if w.show == Show::Quota {
                s.push_str(pick(lang, "\n\nPick up to 6 lines. More than one needs a large widget.", "\n\nاختر حتى 6 خطوط. أكثر من خط يحتاج إلى ويدجت كبير."));
            }
            s
        }
        Step::Look => {
            let hint = if w.several() {
                pick(lang, "Several lines need the large size.", "عرض أكثر من خط يحتاج إلى الحجم الكبير.")
            } else if w.size.is_lock_screen() {
                pick(
                    lang,
                    "The iPhone colors Lock Screen widgets itself. The colors here are for the Home Screen, where the same script works too.",
                    "يلوّن الآيفون ويدجت شاشة القفل بنفسه. الألوان هنا للشاشة الرئيسية، حيث يعمل السكربت نفسه أيضًا.",
                )
            } else if w.size.is_android() {
                pick(lang, "Sizes are in Home Screen cells, across and down.", "الحجم بخانات الشاشة الرئيسية، عرضًا ثم طولًا.")
            } else {
                pick(lang, "The size is for the picture here. On the iPhone, the widget takes whichever size you add.", "الحجم للصورة هنا. على الآيفون يأخذ الويدجت الحجم الذي تضيفه.")
            };
            format!("🧩 <b>{}</b> · 2/3\n{hint}", pick(lang, "How should it look?", "كيف يبدو؟"))
        }
        Step::Reach => {
            let mut s = format!("🧩 <b>{}</b> · 3/3\n", pick(lang, "How does the phone reach Klue Server?", "كيف يصل الهاتف إلى Klue Server؟"));
            match &draft.address {
                Some(address) => {
                    s.push_str(&format!("{}\n<code>{}</code>", pick(lang, "It will fetch the widget from:", "سيجلب الويدجت من:"), html(shown(address))));
                    if script::is_local(address) {
                        s.push_str(pick(
                            lang,
                            "\n\n⚠️ This address works on the server's own network only. Away from it the phone keeps the last picture for a few hours.",
                            "\n\n⚠️ يعمل هذا العنوان على شبكة الخادم فقط. خارجها يعرض الهاتف آخر صورة لبضع ساعات.",
                        ));
                    }
                }
                None => s.push_str(pick(lang, "Reply to the message below with the server's address.", "رد على الرسالة بالأسفل بعنوان الخادم.")),
            }
            s
        }
    }
}

/// An address as people write it: without `https://` when it has a port.
fn shown(address: &str) -> &str {
    address.strip_prefix("https://").filter(|rest| rest.contains(':')).unwrap_or(address)
}

/// "Remaining quota · Medium · Tank · Carrier".
fn facts(w: &Widget, lang: Lang) -> String {
    let mut all = vec![choices::about(w.show, w.by, lang), choices::size(w.size, lang).to_string(), choices::style(w.style, lang).to_string()];
    if !w.size.is_lock_screen() {
        all.push(choices::colours(w.look, lang).to_string());
    }
    all.join(" · ")
}

// ---------------------------------------------------------------------------------------
// The wizard

/// `/widget`: the widgets made here, or straight to the wizard without any.
pub(super) async fn open(state: &Arc<State>, api: &Api, chat: i64) -> Result<(), String> {
    if made_here(state, chat).is_empty() { start(state, api, chat, None).await } else { list(state, api, chat, None).await }
}

/// The wizard from its first step, for this line or the first one the chat sees.
pub(super) async fn start(state: &Arc<State>, api: &Api, chat: i64, line: Option<&str>) -> Result<(), String> {
    let look = crate::channels::look(state, None);
    let lines = visible(state, chat);
    let Some(first) = line.and_then(|id| lines.iter().find(|a| a.id == id)).or_else(|| lines.first()) else {
        return match line {
            Some(_) => not_shared(api, chat, look.lang).await,
            None => {
                let none = pick(look.lang, "No line is shared with this chat yet, so there's nothing to put in a widget.", "لا يوجد خط متاح لهذه المحادثة بعد، فلا يوجد ما يعرضه الويدجت.");
                api.call("sendMessage", json!({ "chat_id": chat, "text": none })).await.map(|_| ())
            }
        };
    };
    let widget = Widget { lines: vec![first.id.clone()], lang: look.lang, ..Widget::default() };
    show(state, api, chat, Draft { widget, step: Step::Shows, message: 0, address: likely_address(state, chat), asked: None, busy: false }).await
}

/// Sends the wizard's message for this draft, in place of the one before.
async fn show(state: &Arc<State>, api: &Api, chat: i64, mut draft: Draft) -> Result<(), String> {
    let look = crate::channels::look(state, None);
    let lines = visible(state, chat);
    let png = preview(&draft.widget, &lines, &look).await?;
    let form = Form::new()
        .text("chat_id", chat.to_string())
        .text("caption", caption(&draft, look.lang))
        .text("parse_mode", "HTML")
        .text("reply_markup", keyboard(&draft, &lines, &look).to_string())
        .part("photo", Part::bytes(png).file_name("widget.png").mime_str("image/png").map_err(|e| e.to_string())?);
    let sent = api.upload("sendPhoto", form).await?;
    draft.message = sent["message_id"].as_i64().unwrap_or(0);
    let old = state.telegram.drafts.lock().ok().and_then(|mut d| d.insert(chat, draft));
    if let Some(old) = old {
        let _ = api.call("deleteMessage", json!({ "chat_id": chat, "message_id": old.message })).await;
    }
    Ok(())
}

async fn preview(widget: &Widget, lines: &[Account], look: &klue_report::Look) -> Result<Vec<u8>, String> {
    let shown: Vec<Account> = widget.lines.iter().filter_map(|id| lines.iter().find(|a| a.id == *id)).cloned().collect();
    let (widget, look) = (widget.clone(), look.clone());
    tokio::task::spawn_blocking(move || klue_report::widget::preview(&widget, &shown.iter().collect::<Vec<_>>(), &look, 2.0)).await.ok().flatten().ok_or_else(|| "couldn't draw the widget".to_string())
}

/// Brings the wizard's message up to date: its picture too, if that changed.
async fn redraw(state: &Arc<State>, api: &Api, chat: i64, draft: &Draft, picture: bool) -> Result<(), String> {
    let look = crate::channels::look(state, None);
    let lines = visible(state, chat);
    let (says, keys) = (caption(draft, look.lang), keyboard(draft, &lines, &look));
    if picture {
        let png = preview(&draft.widget, &lines, &look).await?;
        let media = json!({ "type": "photo", "media": "attach://widget", "caption": says, "parse_mode": "HTML" });
        let form = Form::new()
            .text("chat_id", chat.to_string())
            .text("message_id", draft.message.to_string())
            .text("media", media.to_string())
            .text("reply_markup", keys.to_string())
            .part("widget", Part::bytes(png).file_name("widget.png").mime_str("image/png").map_err(|e| e.to_string())?);
        return unchanged_is_fine(api.upload("editMessageMedia", form).await);
    }
    say(api, chat, draft.message, says, keys).await
}

/// Changes what the wizard's message says, and its buttons.
async fn say(api: &Api, chat: i64, message: i64, says: String, buttons: Value) -> Result<(), String> {
    unchanged_is_fine(api.call("editMessageCaption", json!({ "chat_id": chat, "message_id": message, "caption": says, "parse_mode": "HTML", "reply_markup": buttons })).await)
}

/// Two quick presses can ask for what's there already, which Telegram calls a mistake.
fn unchanged_is_fine(result: Result<Value, String>) -> Result<(), String> {
    match result {
        Err(e) if !e.contains("is not modified") => Err(e),
        _ => Ok(()),
    }
}

/// A small notice over the chat, in answer to a button.
async fn notice(api: &Api, query: &Value, says: &str) {
    let _ = api.call("answerCallbackQuery", json!({ "callback_query_id": query["id"], "text": says })).await;
}

/// A press of one of the buttons above: `action` is its data after `w:`.
pub(super) async fn pressed(state: &Arc<State>, api: &Api, chat: i64, query: &Value, action: &str) -> Result<(), String> {
    let lang = crate::channels::look(state, None).lang;
    let message = query["message"]["message_id"].as_i64().unwrap_or(0);
    let (what, value) = action.split_once(':').unwrap_or((action, ""));
    // What isn't about a widget being put together.
    match what {
        "new" | "for" => {
            notice(api, query, "").await;
            return start(state, api, chat, Some(value).filter(|v| !v.is_empty())).await;
        }
        "list" | "one" | "script" | "revoke" | "gone" => {
            notice(api, query, "").await;
            return kept(state, api, chat, message, what, value).await;
        }
        _ => {}
    }
    let Some(mut draft) = state.telegram.drafts.lock().ok().and_then(|d| d.get(&chat).filter(|d| d.message == message).cloned()) else {
        notice(api, query, pick(lang, "These buttons are from an earlier widget. Send /widget to start again.", "هذه الأزرار من ويدجت سابق. أرسل /widget لتبدأ من جديد.")).await;
        let _ = api.call("editMessageReplyMarkup", json!({ "chat_id": chat, "message_id": message })).await;
        return Ok(());
    };
    if draft.busy {
        notice(api, query, pick(lang, "Still checking the address…", "ما زال فحص العنوان جاريًا…")).await;
        return Ok(());
    }
    let before = draft.widget.clone();
    let w = &mut draft.widget;
    let mut says = "";
    match what {
        "phone" => w.size = w.size.on_android(value == "android"),
        "show" => w.show = Show::parse(value).unwrap_or_default(),
        "by" => w.by = By::parse(value).unwrap_or_default(),
        "line" => {
            if !lines_of(state, chat).is_some_and(|l| l.covers(value)) {
                notice(api, query, "").await;
                return not_shared(api, chat, lang).await;
            }
            if !w.pick(value) {
                says = pick(lang, "A widget shows 6 lines at most.", "يعرض الويدجت 6 خطوط على الأكثر.");
            }
        }
        "style" => w.style = Style::parse(value).unwrap_or_default(),
        "look" => w.look = Colours::parse(value).unwrap_or_default(),
        "size" => w.size = Size::parse(value).unwrap_or_default(),
        "lang" => w.lang = if value == "ar" { Lang::Ar } else { Lang::En },
        "next" => draft.step = if draft.step == Step::Shows { Step::Look } else { Step::Reach },
        "back" => draft.step = if draft.step == Step::Reach { Step::Look } else { Step::Shows },
        "address" => {
            notice(api, query, "").await;
            return ask_address(state, api, chat, lang, None).await;
        }
        "make" | "anyway" => {
            notice(api, query, "").await;
            return make(state, api, chat, draft, what == "anyway").await;
        }
        "cancel" => {
            notice(api, query, "").await;
            if let Ok(mut drafts) = state.telegram.drafts.lock() {
                drafts.remove(&chat);
            }
            return api.call("deleteMessage", json!({ "chat_id": chat, "message_id": message })).await.map(|_| ());
        }
        _ => {}
    }
    draft.widget.settle();
    notice(api, query, says).await;
    if let Ok(mut drafts) = state.telegram.drafts.lock() {
        drafts.insert(chat, draft.clone());
    }
    redraw(state, api, chat, &draft, draft.widget != before).await?;
    if draft.step == Step::Reach && draft.address.is_none() {
        ask_address(state, api, chat, lang, None).await?;
    }
    Ok(())
}

/// Asks for the server's address in a message to reply to, saying first what was wrong with
/// the last answer.
async fn ask_address(state: &Arc<State>, api: &Api, chat: i64, lang: Lang, wrong: Option<&str>) -> Result<(), String> {
    let ask = pick(
        lang,
        "Send the server's address as the phone reaches it: an IP or a domain, such as 203.0.113.7:8443. With a reverse proxy in front, send the whole link, such as https://klue.example.com",
        "أرسل عنوان الخادم كما يصل إليه الهاتف: عنوان IP أو نطاق، مثل \u{200E}203.0.113.7:8443\u{200E}. إن كان أمامه reverse proxy فأرسل الرابط كاملًا، مثل \u{200E}https://klue.example.com",
    );
    let ask = wrong.map_or(ask.to_string(), |w| format!("{w}\n\n{ask}"));
    let markup = json!({ "force_reply": true, "input_field_placeholder": "203.0.113.7:8443" });
    let sent = api.call("sendMessage", json!({ "chat_id": chat, "text": ask, "reply_markup": markup, "disable_web_page_preview": true })).await?;
    if let Ok(mut drafts) = state.telegram.drafts.lock()
        && let Some(draft) = drafts.get_mut(&chat)
    {
        draft.asked = sent["message_id"].as_i64();
    }
    Ok(())
}

/// Whether a message is the address the wizard asked for: a reply to the question, or in a
/// private chat anything that's nothing else.
pub(super) fn waits_for_address(state: &State, chat: i64, replied: Option<i64>) -> bool {
    let asked = state.telegram.drafts.lock().ok().and_then(|d| d.get(&chat).filter(|d| !d.busy && d.step == Step::Reach).and_then(|d| d.asked));
    asked.is_some_and(|asked| replied.map_or(chat > 0, |r| r == asked))
}

pub(super) async fn address(state: &Arc<State>, api: &Api, chat: i64, says: &str) -> Result<(), String> {
    let lang = crate::channels::look(state, None).lang;
    let Some(address) = script::address(says) else {
        return ask_address(state, api, chat, lang, Some(pick(lang, "That isn't an address.", "هذا ليس عنوانًا."))).await;
    };
    let Some(mut draft) = state.telegram.drafts.lock().ok().and_then(|d| d.get(&chat).cloned()) else { return Ok(()) };
    draft.address = Some(address);
    draft.asked = None;
    // Below the answer, where it's seen.
    show(state, api, chat, draft).await
}

/// Tries the address, then makes the widget's key and sends its script. In the background:
/// the bot answers others meanwhile.
async fn make(state: &Arc<State>, api: &Api, chat: i64, mut draft: Draft, anyway: bool) -> Result<(), String> {
    let lang = crate::channels::look(state, None).lang;
    let Some(address) = draft.address.clone() else { return ask_address(state, api, chat, lang, None).await };
    draft.busy = true;
    if let Ok(mut drafts) = state.telegram.drafts.lock() {
        drafts.insert(chat, draft.clone());
    }
    say(api, chat, draft.message, format!("⏳ {}", pick(lang, "Checking the address…", "جارٍ فحص العنوان…")), json!({ "inline_keyboard": [] })).await?;
    let (state, api) = (state.clone(), api.clone());
    tokio::spawn(async move {
        if let Err(e) = finish(&state, &api, chat, draft, address, anyway).await {
            tracing::warn!("Telegram: {e}");
        }
    });
    Ok(())
}

async fn finish(state: &Arc<State>, api: &Api, chat: i64, mut draft: Draft, address: String, anyway: bool) -> Result<(), String> {
    let lang = crate::channels::look(state, None).lang;
    // Made anyway, it was tried a moment ago.
    let found = if anyway { None } else { answers(state, &address).await };
    let own_certificate = match (found, anyway) {
        (Some(own), _) => own,
        // What no one can check from here is most likely the server itself.
        (None, true) => true,
        (None, false) => {
            draft.busy = false;
            let message = draft.message;
            if !keep(state, chat, draft) {
                return Ok(());
            }
            let says = format!(
                "⚠️ <b>{}</b>\n<code>{}</code>\n\n{}",
                pick(lang, "Klue Server didn't find itself at this address", "لم يجد Klue Server نفسه في هذا العنوان"),
                html(shown(&address)),
                pick(
                    lang,
                    "Check it, port included. Some home routers don't let the server see its own public address: if the phone opens the address with /v1/ping after it and shows \"ok\", make the widget anyway.",
                    "راجعه مع المنفذ. بعض أجهزة الراوتر المنزلية لا تسمح للخادم برؤية عنوانه العام: إن فتح الهاتف العنوان وبعده \u{200E}/v1/ping\u{200E} وظهرت \"ok\"، فأنشئ الويدجت على أي حال.",
                )
            );
            let buttons = json!({ "inline_keyboard": [[button(pick(lang, "Make it anyway", "أنشئه على أي حال"), "anyway")], [back(lang, "back"), button(pick(lang, "✏️ Another address", "✏️ عنوان آخر"), "address")]] });
            return say(api, chat, message, says, buttons).await;
        }
    };
    // Another wizard was started meanwhile, or the chat was unlinked.
    if !state.telegram.drafts.lock().is_ok_and(|mut d| d.get(&chat).is_some_and(|d| d.message == draft.message) && d.remove(&chat).is_some()) {
        return Ok(());
    }
    // The chat may have lost a line while this one was open.
    let lines = visible(state, chat);
    draft.widget.lines.retain(|id| lines.iter().any(|a| a.id == *id));
    if draft.widget.lines.is_empty() {
        return not_shared(api, chat, lang).await;
    }
    let name = names(&draft.widget, &lines).join(", ");
    let made_in = MadeIn { id: chat, name: chats(state).into_iter().find(|c| c.id == chat).map(|c| c.name).unwrap_or_default(), address, own_certificate };
    let request = SubKeyRequest { name, lines: Lines(Some(draft.widget.lines.clone())), refresh: false, widget: Some(draft.widget.clone()) };
    let key = state.keys.add_from(request, Some(made_in)).map_err(|e| format!("couldn't save the widget's key: {e}"))?;
    tracing::info!("Telegram: chat {chat} made the widget {}", key.name);
    say(api, chat, draft.message, format!("🧩 <b>{}</b>\n{}", html(&key.name), facts(&draft.widget, lang)), json!({ "inline_keyboard": [] })).await?;
    if let Ok(mut waiting) = state.telegram.waiting.lock() {
        waiting.insert(key.id.clone());
    }
    send(state, api, chat, &key).await
}

/// Puts a draft back as the chat's, unless another was started meanwhile.
fn keep(state: &State, chat: i64, draft: Draft) -> bool {
    let Ok(mut drafts) = state.telegram.drafts.lock() else { return false };
    let same = drafts.get(&chat).is_some_and(|d| d.message == draft.message);
    if same {
        drafts.insert(chat, draft);
    }
    same
}

/// Whether this server answers at an address, as a phone would find it: with its own
/// certificate (`true`), or one that phones trust. `None` when it doesn't.
async fn answers(state: &State, address: &str) -> Option<bool> {
    let url = format!("{address}{WIDGET_PATH}");
    let trusted = klue_core::web_client(Duration::from_secs(10)).ok()?;
    match trusted.get(&url).send().await {
        Ok(answer) => return (answer.status() == StatusCode::UNAUTHORIZED).then_some(false),
        // Asking again would only take as long.
        Err(e) if e.is_timeout() => return None,
        Err(_) => {}
    }
    let any = wreq::Client::builder().tls_cert_verification(false).tls_info(true).timeout(Duration::from_secs(10)).build().ok()?;
    let answer = any.get(&url).send().await.ok()?;
    let ours = answer.extensions().get::<TlsInfo>().and_then(|t| t.peer_certificate()).is_some_and(|der| state.certificates.get().is_some_and(|c| c.ours(der)));
    (ours && answer.status() == StatusCode::UNAUTHORIZED).then_some(true)
}

// ---------------------------------------------------------------------------------------
// On the phone

/// The script as a file, or the picture's link for an Android, with what to do with it.
async fn send(state: &Arc<State>, api: &Api, chat: i64, key: &SubKey) -> Result<(), String> {
    let reach = key.chat.clone().unwrap_or_default();
    let look = crate::channels::look(state, None);
    let lang = look.lang;
    let widget = key.widget.clone().unwrap_or_default();
    let names = names(&widget, &visible(state, chat));
    let script = Script { widget: &widget, names: &names, address: &reach.address, key: &key.secret, own_certificate: reach.own_certificate };
    let steps = choices::phone_steps(widget.size, &script.title(), script::is_local(&reach.address), reach.own_certificate, From::Chat, lang);
    let steps: String = steps.iter().enumerate().map(|(i, s)| format!("\n{}. {}", i + 1, html(s))).collect();
    let private = pick(lang, "Anyone with it can see these lines, so don't forward it.", "من يملكه يرى هذه الخطوط، فلا تُعد إرساله.");
    let get = pick(lang, "Get the app", "نزّل التطبيق");
    if widget.size.is_android() {
        let link = script.link();
        let says = format!("🔗 <b>{}</b>\n<code>{}</code>\n{steps}\n\n🔒 {private}\n\n{}", pick(lang, "The widget's link", "رابط الويدجت"), html(&link), footer(&look));
        let mut row = vec![json!({ "text": get, "url": ANDROID_APP })];
        // Telegram copies this much and no more.
        if link.len() <= 256 {
            row.insert(0, json!({ "text": pick(lang, "📋 Copy the link", "📋 انسخ الرابط"), "copy_text": { "text": link } }));
        }
        return api.call("sendMessage", json!({ "chat_id": chat, "text": says, "parse_mode": "HTML", "reply_markup": { "inline_keyboard": [row] }, "disable_web_page_preview": true })).await.map(|_| ());
    }
    let says = truncate(format!("📄 <b>{}</b>\n{steps}\n\n🔒 {private}\n{}", pick(lang, "The widget's script", "سكربت الويدجت"), footer(&look)));
    let form = Form::new()
        // Telegram takes a file's name as it is, whatever it's written in.
        .percent_encode_noop()
        .text("chat_id", chat.to_string())
        .text("caption", says)
        .text("parse_mode", "HTML")
        .text("reply_markup", json!({ "inline_keyboard": [[{ "text": get, "url": IPHONE_APP }]] }).to_string())
        .part("document", Part::bytes(script.text().into_bytes()).file_name(script.file_name()).mime_str("text/javascript").map_err(|e| e.to_string())?);
    api.upload("sendDocument", form).await.map(|_| ())
}

/// A phone fetched a widget: the chat that has been waiting for that hears of it, once.
pub fn fetched(state: &Arc<State>, key: &SubKey) {
    let Some(chat) = key.chat.as_ref().map(|c| c.id) else { return };
    if !state.telegram.waiting.lock().is_ok_and(|mut w| w.remove(&key.id)) {
        return;
    }
    let (state, name) = (state.clone(), key.name.clone());
    tokio::spawn(async move {
        let Some(api) = super::api(&state) else { return };
        let lang = crate::channels::look(&state, None).lang;
        let says = if lang == Lang::Ar { format!("✅ جلب الهاتف ويدجت <b>{}</b>. كل شيء يعمل.", html(&name)) } else { format!("✅ The phone fetched <b>{}</b>. The widget is working.", html(&name)) };
        if let Err(e) = api.call("sendMessage", json!({ "chat_id": chat, "text": says, "parse_mode": "HTML" })).await {
            tracing::warn!("Telegram: {e}");
        }
    });
}

// ---------------------------------------------------------------------------------------
// The widgets made here

/// The widgets made in this chat, each with a button. In place of `message`, if there's one.
async fn list(state: &Arc<State>, api: &Api, chat: i64, message: Option<i64>) -> Result<(), String> {
    let look = crate::channels::look(state, None);
    let lang = look.lang;
    let made = made_here(state, chat);
    let mut rows: Vec<Vec<Value>> = made.iter().map(|k| vec![button(format!("{} · {}", k.name, choices::size(k.widget.as_ref().map(|w| w.size).unwrap_or_default(), lang)), format!("one:{}", k.id))]).collect();
    rows.push(vec![button(pick(lang, "➕ New widget", "➕ ويدجت جديد"), "new")]);
    let mut says = format!("🧩 <b>{}</b>\n", pick(lang, "Widgets made here", "ما أُنشئ هنا"));
    if made.is_empty() {
        says.push_str(&format!("\n{}", pick(lang, "None yet.", "لا يوجد بعد.")));
    }
    for key in &made {
        says.push_str(&format!("\n• <b>{}</b>\n{}", html(&key.name), about(key, lang)));
    }
    put(api, chat, message, says, rows).await
}

/// "Remaining quota · Medium · Tank · Carrier · Fetched 5 min ago".
fn about(key: &SubKey, lang: Lang) -> String {
    let fetched = match key.fetched_at {
        Some(at) => choices::fetched_ago(&words::ago(chrono::Utc::now() - at, lang), lang),
        None => pick(lang, "Not fetched lately", "لم يُجلب مؤخرًا").to_string(),
    };
    format!("{} · {fetched}", facts(&key.widget.clone().unwrap_or_default(), lang))
}

async fn put(api: &Api, chat: i64, message: Option<i64>, says: String, rows: Vec<Vec<Value>>) -> Result<(), String> {
    let mut body = json!({ "chat_id": chat, "text": says, "parse_mode": "HTML", "reply_markup": { "inline_keyboard": rows } });
    match message {
        Some(id) => {
            body["message_id"] = id.into();
            unchanged_is_fine(api.call("editMessageText", body).await)
        }
        None => api.call("sendMessage", body).await.map(|_| ()),
    }
}

/// A button of the list, or of one widget in it.
async fn kept(state: &Arc<State>, api: &Api, chat: i64, message: i64, what: &str, id: &str) -> Result<(), String> {
    let lang = crate::channels::look(state, None).lang;
    // Another chat's widget isn't this one's to see or revoke.
    let Some(key) = made_here(state, chat).into_iter().find(|k| k.id == id) else { return list(state, api, chat, Some(message)).await };
    let says = format!("🧩 <b>{}</b>\n{}", html(&key.name), about(&key, lang));
    match what {
        "one" => {
            let rows = vec![
                vec![button(if key.widget.as_ref().is_some_and(|w| w.size.is_android()) { pick(lang, "🔗 Link", "🔗 الرابط") } else { pick(lang, "📄 Script", "📄 السكربت") }, format!("script:{id}")), button(pick(lang, "🗑 Revoke", "🗑 إلغاء"), format!("revoke:{id}"))],
                vec![back(lang, "list")],
            ];
            put(api, chat, Some(message), says, rows).await
        }
        "script" => send(state, api, chat, &key).await,
        "revoke" => {
            let sure = pick(lang, "Revoke this widget? The phone stops getting its picture at once.", "إلغاء هذا الويدجت؟ يتوقف وصول صورته إلى الهاتف فورًا.");
            let rows = vec![vec![button(pick(lang, "Keep it", "أبقه"), format!("one:{id}")), button(pick(lang, "🗑 Revoke", "🗑 إلغاء"), format!("gone:{id}"))]];
            put(api, chat, Some(message), format!("{says}\n\n{sure}"), rows).await
        }
        _ => {
            state.keys.remove(id).map_err(|e| format!("couldn't save the keys: {e}"))?;
            tracing::info!("Telegram: chat {chat} revoked the widget {}", key.name);
            state.keys_changed();
            list(state, api, chat, Some(message)).await
        }
    }
}

#[cfg(test)]
mod tests {
    use klue_core::store::Clock;

    use super::*;

    fn draft(step: Step, size: Size) -> Draft {
        Draft { widget: Widget { size, ..Widget::default() }, step, message: 1, address: Some("https://192.168.1.20:8443".into()), asked: None, busy: false }
    }

    #[test]
    fn every_step_fits_what_telegram_takes() {
        let lines = klue_engine::demo::data().accounts;
        for lang in [Lang::En, Lang::Ar] {
            let look = klue_report::Look { lang, clock: Clock::H24, now: chrono::Utc::now(), server: None, vat_included: false };
            for step in [Step::Shows, Step::Look, Step::Reach] {
                for size in Size::ALL {
                    let mut d = draft(step, *size);
                    d.widget.lines = lines.iter().take(1).map(|a| a.id.clone()).collect();
                    let says = caption(&d, lang);
                    assert!(says.chars().count() <= 1024, "{says}");
                    let keys = keyboard(&d, &lines, &look);
                    for row in keys["inline_keyboard"].as_array().unwrap() {
                        let row = row.as_array().unwrap();
                        assert!((1..=5).contains(&row.len()), "{row:?}");
                        assert!(row.iter().all(|b| b["callback_data"].as_str().is_some_and(|d| d.len() <= 64)), "{row:?}");
                    }
                    // The caption of a script's file, or the message with a link.
                    for local in [true, false] {
                        let steps = choices::phone_steps(*size, "Klue: a name", local, true, From::Chat, lang).join("\n1. ");
                        assert!(steps.chars().count() <= 860, "{} {steps}", steps.chars().count());
                    }
                }
            }
        }
    }

    #[test]
    fn several_lines_are_numbered_and_leave_only_the_sizes_that_fit() {
        let lines = klue_engine::demo::data().accounts;
        let look = klue_report::Look { lang: Lang::En, clock: Clock::H24, now: chrono::Utc::now(), server: None, vat_included: false };
        let mut d = draft(Step::Shows, Size::Large);
        d.widget.lines = vec![lines[1].id.clone(), lines[0].id.clone()];
        let says = keyboard(&d, &lines, &look).to_string();
        assert!(says.contains(&format!("① {}", lines[1].display_name())) && says.contains(&format!("② {}", lines[0].display_name())), "{says}");
        d.step = Step::Look;
        let says = keyboard(&d, &lines, &look).to_string();
        assert!(says.contains("w:size:large") && !says.contains("w:size:small") && !says.contains("w:size:circle"), "{says}");
    }

    #[test]
    fn an_address_is_shown_as_its_written() {
        assert_eq!(shown("https://203.0.113.7:8443"), "203.0.113.7:8443");
        assert_eq!(shown("https://klue.example.com"), "https://klue.example.com");
    }
}
