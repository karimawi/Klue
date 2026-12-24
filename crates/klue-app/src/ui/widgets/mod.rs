//! The widget wizard: what a phone's widget shows, how it looks, where the phone reaches
//! Klue Server, then the script to paste on the phone. The preview beside the choices is
//! drawn here, from the same code the server draws widgets with, so it follows every change
//! at once and needs no server.

pub mod words;

use chrono::{DateTime, Utc};
use iced::{
    Alignment, Background, Color, Degrees, Length, Task,
    font::Weight,
    gradient,
    widget::{Space, button, column, container, image, row, scrollable, stack},
};
use klue_client::Answers;
use klue_core::{
    store::{Account, AppData, Lang},
    widget::{By, Colours, MOST_LINES, Show, Size, Style, Widget},
};
use klue_engine::{
    remote::{DRAWS_WIDGETS, Lines, SubKey, SubKeyRequest, at_least},
    script::{self, Script},
};
use klue_report::{Look, widget as drawing};

use super::{
    Ctx, El, gap, hline,
    modals::{self, Modal, label},
    settings::{self, OK, Section, command_box},
    tile, vline,
    window::field,
};
use crate::{
    app::{App, Message, ModalKind},
    assets::{self, Icon},
    i18n,
    server::{self, Error},
    shared::Snapshot,
    theme,
};

pub use words::words;

const ADDRESS: &str = "widget-address";
const BODY: &str = "widget-options";
/// Twice the size shown, sharp on most screens.
const SCALE: f32 = 2.0;
/// The side of a style's or a look's own small picture.
const THUMB: f32 = 100.0;
/// The preview's side of the dialog: a medium widget, with room around it.
const PREVIEW: f32 = 378.0;
/// Pictures kept, so going back to a choice shows it at once.
const KEPT: usize = 80;
const GUIDE: &str = "https://github.com/karimawi/klue/blob/main/docs/widgets.md";
const SERVER_GUIDE: &str = "https://github.com/karimawi/klue/blob/main/docs/server.md";
const IPHONE_APP: &str = "https://apps.apple.com/app/scriptable/id1405459188";
const ANDROID_APP: &str = "https://uuoxz.github.io/Scriptable/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    Shows,
    Look,
    Reach,
    Phone,
}

const STEPS: [Step; 4] = [Step::Shows, Step::Look, Step::Reach, Step::Phone];

pub struct Wizard {
    step: Step,
    widget: Widget,
    address: String,
    phase: Phase,
    /// The widget's key on the server, once there is one.
    made: Option<SubKey>,
    fetched: Fetched,
    script: Option<Made>,
    pictures: Vec<Picture>,
    /// Goes up when the lines change, so the pictures are drawn again.
    data: u64,
    /// The last preview shown, kept up until the next one is drawn.
    last: Option<Widget>,
    copied: Option<&'static str>,
    saved: Option<Result<String, String>>,
}

#[derive(Debug, Clone, PartialEq)]
enum Phase {
    Ready,
    Working,
    Failed(Problem),
}

/// Whether the phone has fetched the widget since the script was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fetched {
    /// Not since this fetch, if there was one: a widget made before may be on a phone already.
    NotSince(Option<DateTime<Utc>>),
    /// Not known yet when it was last.
    Unknown,
    Yes,
}

/// The finished script, and what it was made for.
struct Made {
    title: String,
    text: String,
    local: bool,
    /// The server answers with its own certificate there, not one that every phone trusts.
    own_certificate: bool,
}

struct Picture {
    widget: Widget,
    data: u64,
    /// Pixels to a point.
    scale: f32,
    handle: Option<image::Handle>,
}

/// Why there's no script yet.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    NotAnAddress,
    /// The address didn't answer as it should.
    Address(Error),
    /// The server didn't make the key.
    Key(Error),
}

#[derive(Debug, Clone)]
pub enum Msg {
    Phone(bool),
    Show(Show),
    By(By),
    Line(String),
    Size(Size),
    Style(Style),
    Colours(Colours),
    Lang(Lang),
    /// A picture drawn, for these choices, this state of the lines and this scale.
    Drawn(Box<Widget>, u64, f32, Option<(u32, u32, Pixels)>),
    Next,
    Back,
    Address(String),
    /// Make the script; `true` whether or not the address answers.
    Make(bool),
    Made(Result<(Box<SubKey>, bool, String), Problem>),
    Copy(&'static str),
    Save,
    Saved(Option<Result<String, String>>),
    /// Whether the phone has fetched the widget yet.
    Look,
    Looked(Result<Vec<SubKey>, Error>),
    /// Leaves for Settings → Server, keeping the choices.
    Connect,
}

/// A picture's bytes, which the debug log has no use for.
#[derive(Clone)]
pub struct Pixels(Vec<u8>);

impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} bytes", self.0.len())
    }
}

fn wrap(msg: Msg) -> Message {
    Message::Modal(modals::Msg::Widget(msg))
}

impl Wizard {
    /// For these lines, or as it was left when there are none.
    pub fn new(lines: Vec<String>, draft: Option<Widget>, snap: &Snapshot) -> Self {
        let mut widget = draft.unwrap_or_else(|| Widget { lang: snap.data.settings.lang, ..Widget::default() });
        if !lines.is_empty() {
            widget.lines = lines;
        }
        widget.lines.retain(|id| snap.data.account(id).is_some_and(|a| !a.archived));
        widget.lines.truncate(MOST_LINES);
        if widget.lines.is_empty() {
            widget.lines.extend(all_lines(&snap.data).first().map(|a| a.id.clone()));
        }
        settle(&mut widget);
        Self::at(Step::Shows, widget, None)
    }

    /// A widget made before, for its script again.
    pub fn again(key: SubKey) -> Self {
        let widget = key.widget.clone().unwrap_or_default();
        Self::at(Step::Reach, widget, Some(key))
    }

    fn at(step: Step, widget: Widget, made: Option<SubKey>) -> Self {
        let address = server::current().map(|s| s.link().address).unwrap_or_default();
        Self { step, widget, address, phase: Phase::Ready, made, fetched: Fetched::Unknown, script: None, pictures: Vec::new(), data: 0, last: None, copied: None, saved: None }
    }

    fn busy(&self) -> bool {
        self.phase == Phase::Working
    }

    fn picture(&self, widget: &Widget, scale: f32) -> Option<&Picture> {
        // The newest is last: a line's change has it drawn again.
        self.pictures.iter().rev().find(|p| &p.widget == widget && p.scale == scale)
    }

    /// The preview to show: this one, or the last one while it's drawn.
    fn preview(&self) -> Option<(&Widget, &image::Handle)> {
        let of = |w: &Widget| self.picture(w, SCALE).and_then(|p| Some((&p.widget, p.handle.as_ref()?)));
        of(&self.widget).or_else(|| of(self.last.as_ref()?))
    }

    /// Everything on screen, each with its scale: the preview, and on the look step each
    /// style and look.
    fn wanted(&self) -> Vec<(Widget, f32)> {
        let mut all = vec![(self.widget.clone(), SCALE)];
        if self.step == Step::Look {
            let thumbs = Style::ALL.iter().map(|s| style_thumb(&self.widget, *s)).chain(Colours::ALL.iter().map(|c| colours_thumb(&self.widget, *c)));
            all.extend(thumbs.map(|w| {
                let scale = thumb_scale(w.size);
                (w, scale)
            }));
        }
        all
    }
}

/// A widget to pick a style or colors by: small, or the Lock Screen's own for its styles.
fn thumb(widget: &Widget, style: Style, look: Colours, size: Size) -> Widget {
    Widget { lines: widget.lines.iter().take(1).cloned().collect(), style, look, size, ..widget.clone() }
}

/// What styles are picked by. The Lock Screen's widgets look nothing like the others, so
/// they're shown as they are.
fn style_thumb(widget: &Widget, style: Style) -> Widget {
    thumb(widget, style, widget.look, if widget.size.is_lock_screen() { widget.size } else { Size::Small })
}

/// What colors are picked by. The Lock Screen has its own, so these are always the Home
/// Screen's.
fn colours_thumb(widget: &Widget, look: Colours) -> Widget {
    thumb(widget, widget.style, look, Size::Small)
}

/// How wide a thumbnail is shown.
fn thumb_width(size: Size) -> f32 {
    match size {
        Size::Circle => 66.0,
        Size::Rectangle => 86.0,
        _ => THUMB,
    }
}

/// Drawn at the size it's shown: scaled down from a larger picture, it would come out rough.
fn thumb_scale(size: Size) -> f32 {
    SCALE * thumb_width(size) / size.points().0
}

/// Keeps the choices possible: several lines are for what's left, on a large widget.
fn settle(w: &mut Widget) {
    if w.show == Show::Usage {
        w.lines.truncate(1);
    }
    if w.lines.len() > 1 && !w.size.takes_several() {
        w.size = if w.size.is_android() { Size::W4x3 } else { Size::Large };
    }
}

/// The nearest size on the other kind of phone.
fn on_phone(size: Size, android: bool) -> Size {
    match (size, android) {
        (Size::Small, true) => Size::W2x2,
        (Size::Medium, true) => Size::W4x2,
        (Size::Large, true) => Size::W4x3,
        (Size::Circle | Size::Rectangle, true) => Size::W4x1,
        (Size::W2x2, false) => Size::Small,
        (Size::W4x1 | Size::W4x2, false) => Size::Medium,
        (Size::W4x3, false) => Size::Large,
        (size, _) => size,
    }
}

/// Every line shown, in the order the user put them.
fn all_lines(data: &AppData) -> Vec<&Account> {
    data.carriers().into_iter().flat_map(|c| data.accounts_for(c)).collect()
}

fn names(widget: &Widget, data: &AppData) -> Vec<String> {
    widget.lines.iter().filter_map(|id| data.account(id)).map(|a| a.display_name()).collect()
}

/// While the script is out and the phone hasn't fetched the widget, the server is asked now
/// and then.
pub fn waiting_for_phone(app: &App) -> bool {
    matches!(&app.modal, Modal::Widget(w) if w.step == Step::Phone && w.fetched != Fetched::Yes)
}

pub fn look_again() -> Message {
    wrap(Msg::Look)
}

/// The lines changed: the pictures are drawn again.
pub fn redraw(app: &mut App) -> Task<Message> {
    if let Modal::Widget(w) = &mut app.modal {
        w.data += 1;
    }
    draw(app)
}

/// Draws what's on screen and hasn't been drawn yet, off the window's thread.
pub fn draw(app: &mut App) -> Task<Message> {
    let settings = &app.snap.data.settings;
    let look = Look { lang: settings.lang, clock: settings.clock, now: app.now, server: None, vat_included: settings.vat_included };
    let Modal::Widget(w) = &mut app.modal else { return Task::none() };
    let mut tasks = Vec::new();
    for (widget, scale) in w.wanted() {
        if w.picture(&widget, scale).is_some_and(|p| p.data == w.data) {
            continue;
        }
        let lines: Vec<Account> = widget.lines.iter().filter_map(|id| app.snap.data.account(id)).cloned().collect();
        if lines.is_empty() {
            continue;
        }
        // The last one of the same choices stays up meanwhile.
        let old = w.picture(&widget, scale).and_then(|p| p.handle.clone());
        w.pictures.retain(|p| p.widget != widget || p.scale != scale);
        w.pictures.push(Picture { widget: widget.clone(), data: w.data, scale, handle: old });
        let (data, look) = (w.data, look.clone());
        tasks.push(Task::perform(
            async move {
                let drawn = widget.clone();
                let picture = tokio::task::spawn_blocking(move || {
                    let refs: Vec<&Account> = lines.iter().collect();
                    let corner = if drawn.size.is_lock_screen() { 0.0 } else if drawn.size.is_android() { drawing::corner(drawn.size) } else { drawing::CORNER };
                    drawing::pixels(&drawn, &refs, &look, corner, scale).map(|(w, h, pixels)| (w, h, Pixels(pixels)))
                });
                (widget, picture.await.ok().flatten())
            },
            move |(widget, picture)| wrap(Msg::Drawn(Box::new(widget), data, scale, picture)),
        ));
    }
    if w.pictures.len() > KEPT {
        let more = w.pictures.len() - KEPT;
        w.pictures.drain(..more);
    }
    Task::batch(tasks)
}

pub fn update(app: &mut App, msg: Msg) -> Task<Message> {
    let Modal::Widget(w) = &mut app.modal else { return Task::none() };
    let step = w.step;
    match msg {
        Msg::Phone(android) => w.widget.size = on_phone(w.widget.size, android),
        Msg::Show(show) => w.widget.show = show,
        Msg::By(by) => w.widget.by = by,
        Msg::Line(id) => {
            let lines = &mut w.widget.lines;
            if w.widget.show == Show::Usage {
                *lines = vec![id];
            } else if let Some(i) = lines.iter().position(|l| *l == id) {
                // One stays picked.
                if lines.len() > 1 {
                    lines.remove(i);
                }
            } else if lines.len() < MOST_LINES {
                lines.push(id);
            }
        }
        Msg::Size(size) if !w.widget.several() || size.takes_several() => w.widget.size = size,
        Msg::Style(style) => w.widget.style = style,
        Msg::Colours(look) => w.widget.look = look,
        Msg::Lang(lang) => w.widget.lang = lang,
        Msg::Drawn(widget, data, scale, picture) => {
            if let Some(p) = w.pictures.iter_mut().find(|p| p.widget == *widget && p.data == data && p.scale == scale) {
                p.handle = picture.map(|(width, height, pixels)| image::Handle::from_rgba(width, height, pixels.0));
                if *widget == w.widget && scale == SCALE {
                    w.last = Some(*widget);
                }
            }
            return Task::none();
        }
        Msg::Next if step < Step::Reach => w.step = STEPS[step as usize + 1],
        Msg::Back if !w.busy() && step > Step::Shows => {
            w.step = STEPS[step as usize - 1];
            w.phase = Phase::Ready;
        }
        Msg::Address(text) if !w.busy() => {
            w.address = text;
            w.phase = Phase::Ready;
        }
        Msg::Make(anyway) if step == Step::Reach && !w.busy() => return make(w, &app.snap.data, anyway),
        Msg::Made(result) if w.busy() => match result {
            Ok((key, own_certificate, base)) => {
                crate::console::hide(&key.secret);
                let names = names(&w.widget, &app.snap.data);
                let script = Script { widget: &w.widget, names: &names, address: &base, key: &key.secret, own_certificate };
                w.script = Some(Made { title: script.title(), text: script.text(), local: script::is_local(&base), own_certificate });
                w.fetched = if w.made.is_some() { Fetched::Unknown } else { Fetched::NotSince(None) };
                w.made = Some(*key);
                w.phase = Phase::Ready;
                w.copied = None;
                w.saved = None;
                w.step = Step::Phone;
            }
            Err(problem) => w.phase = Phase::Failed(problem),
        },
        Msg::Copy(what) => {
            w.copied = Some(what);
            let text = if what == settings::UPDATE { what.to_string() } else { w.script.as_ref().map(|s| s.text.clone()).unwrap_or_default() };
            return iced::clipboard::write(text);
        }
        Msg::Save => {
            let Some(script) = &w.script else { return Task::none() };
            let text = script.text.clone();
            let name = format!("{}.js", file_name(&script.title));
            return Task::perform(
                async move {
                    let handle = rfd::AsyncFileDialog::new().set_file_name(&name).add_filter("JavaScript", &["js"]).save_file().await?;
                    let path = handle.path().display().to_string();
                    Some(std::fs::write(handle.path(), text).map(|_| path).map_err(|e| e.to_string()))
                },
                |r| wrap(Msg::Saved(r)),
            );
        }
        Msg::Saved(result) => w.saved = result,
        Msg::Look => {
            let Some(current) = server::current() else { return Task::none() };
            let client = current.client.clone();
            return Task::perform(async move { server::RUNTIME.spawn(async move { client.keys().await }).await.unwrap_or_else(|e| Err(Error::Unreachable(e.to_string()))) }, |r| wrap(Msg::Looked(r)));
        }
        Msg::Looked(result) => {
            if let (Ok(keys), Some(made)) = (result, &w.made)
                && let Some(now) = keys.into_iter().find(|k| k.id == made.id)
            {
                w.fetched = match w.fetched {
                    Fetched::Unknown => Fetched::NotSince(now.fetched_at),
                    Fetched::NotSince(last) if last != now.fetched_at => Fetched::Yes,
                    as_it_was => as_it_was,
                };
            }
            return Task::none();
        }
        Msg::Connect => {
            app.widget_draft = Some(w.widget.clone());
            return Task::done(Message::OpenModal(ModalKind::SettingsAt(Section::Server)));
        }
        _ => return Task::none(),
    }
    settle(&mut w.widget);
    let moved = w.step != step;
    let focus = if moved && w.step == Step::Reach && blocked().is_none() { iced::widget::operation::focus(ADDRESS) } else { Task::none() };
    // A new step starts at its top.
    let top = if moved { iced::widget::operation::snap_to(BODY, iced::widget::operation::RelativeOffset::START) } else { Task::none() };
    Task::batch([draw(app), top, focus])
}

/// Tries the address as a phone would, then has the server make the widget's key, or change
/// the one it made for this widget before.
fn make(w: &mut Wizard, data: &AppData, anyway: bool) -> Task<Message> {
    let Some(current) = server::current() else { return Task::none() };
    let Some(base) = script::address(&w.address) else {
        w.phase = Phase::Failed(Problem::NotAnAddress);
        return Task::none();
    };
    w.phase = Phase::Working;
    let request = SubKeyRequest { name: names(&w.widget, data).join(", "), lines: Lines(Some(w.widget.lines.clone())), refresh: false, widget: Some(w.widget.clone()) };
    let made = w.made.clone();
    let (client, fingerprint) = (current.client.clone(), current.link().fingerprint);
    let work = async move {
        let own_certificate = if anyway { true } else { server::client::widget_answers(&base, &fingerprint).await.map_err(Problem::Address)? == Answers::ItsOwn };
        let key = match made {
            Some(key) if key.widget == request.widget => key,
            Some(key) => client.change_key(&key.id, &request).await.map_err(Problem::Key)?,
            None => client.add_key(&request).await.map_err(Problem::Key)?,
        };
        Ok((Box::new(key), own_certificate, base))
    };
    Task::perform(async move { server::RUNTIME.spawn(work).await.unwrap_or_else(|e| Err(Problem::Address(Error::Unreachable(e.to_string())))) }, |r| wrap(Msg::Made(r)))
}

/// A line's name as a file can have it.
fn file_name(title: &str) -> String {
    title.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What stands between this computer and a script, whatever the address.
enum Blocked {
    NoServer,
    OldServer,
}

fn blocked() -> Option<Blocked> {
    match server::current() {
        None => Some(Blocked::NoServer),
        Some(s) => s.status().health.is_some_and(|h| !at_least(&h.version, DRAWS_WIDGETS)).then_some(Blocked::OldServer),
    }
}

// ---------------------------------------------------------------------------------------
// Frame

pub fn view<'a>(ctx: &Ctx<'a>, w: &'a Wizard) -> El<'a> {
    let p = ctx.p;
    let s = words(ctx.lang);
    let (title, body) = match w.step {
        Step::Shows => (s.show_title, shows(ctx, w)),
        Step::Look => (s.look_title, look(ctx, w)),
        Step::Reach => (s.reach_title, reach(ctx, w)),
        Step::Phone => (s.phone_title, phone(ctx, w)),
    };
    let close = button(container(ctx.icon(Icon::Close, 16.0, p.tx)).center(Length::Fill)).width(32).height(32).padding(0).style(theme::ghost(p.tx, p.sf, 9.0)).on_press(Message::CloseModal);
    let head = ctx
        .row(vec![container(column![ctx.kicker(s.kicker), ctx.bold(title, 21.0)].spacing(2).align_x(ctx.start())).width(Length::Fill).align_x(ctx.start()).into(), close.into()])
        .align_y(Alignment::Start)
        .spacing(16);

    let width = (ctx.app.main_size.width - 80.0).clamp(860.0, 960.0);
    let height = (ctx.app.main_size.height - 48.0 - 40.0 - 40.0).clamp(500.0, 680.0);
    let body = container(body).padding([18, 22]).width(Length::Fill);
    let body = super::smooth::smooth(scrollable(body).id(BODY).style(theme::scroller(p)).width(Length::Fill).height(Length::Fill));
    // The header, the steps and the footer, over and under it.
    let preview = preview(ctx, w, height - 196.0);
    let sides = if ctx.rtl() { row![preview, vline(p.dv, 2.0), body] } else { row![body, vline(p.dv, 2.0), preview] };
    container(column![
        container(head).padding(super::pad4(18.0, 22.0, 14.0, 22.0)),
        container(super::add::stepper(ctx, s.steps, w.step as usize)).padding(super::pad4(0.0, 22.0, 16.0, 22.0)),
        hline(p.dv, 2.0),
        container(sides).height(Length::Fill),
        hline(p.dv, 2.0),
        container(foot(ctx, w)).padding([12, 22])
    ])
    .width(width)
    .height(height)
    .style(move |_| theme::panel(p, 16.0))
    .clip(true)
    .into()
}

/// The widget as the phone will show it, on something like a Home Screen.
fn preview<'a>(ctx: &Ctx<'a>, w: &'a Wizard, room: f32) -> El<'a> {
    let p = ctx.p;
    let s = words(ctx.lang);
    let inner: El<'a> = match w.preview() {
        Some((widget, handle)) => {
            let (width, height) = widget.size.points();
            // A large one is shown smaller in a short window.
            let k = ((room - 76.0) / height).min(1.0);
            image(handle.clone()).width(width * k).height(height * k).into()
        }
        None => ctx.text(if w.widget.lines.is_empty() { s.pick_a_line } else { s.drawing }, 13.0, Weight::Semibold, Color::from_rgba8(255, 255, 255, 0.9)).into(),
    };
    let wall = container(inner).center(Length::Fill).style(|_| wallpaper(0.0));
    let caption = ctx
        .row(vec![
            container(ctx.semi(s.preview, 12.5)).width(Length::Fill).align_x(ctx.start()).into(),
            ctx.muted(format!("{} · {}", words::size(w.widget.size, ctx.lang), s.preview_hint), 12.0).into(),
        ])
        .align_y(Alignment::Center);
    container(column![wall, container(caption).padding([10, 16]).width(Length::Fill)]).width(PREVIEW).height(Length::Fill).style(move |_| theme::fill(p.sf, 0.0)).into()
}

/// What's behind a widget on the phone.
fn wallpaper(radius: f32) -> container::Style {
    let sky = gradient::Linear::new(Degrees(155.0)).add_stop(0.0, Color::from_rgb8(0x6E, 0x7D, 0x9C)).add_stop(1.0, Color::from_rgb8(0x36, 0x3F, 0x5A));
    container::Style { background: Some(Background::Gradient(sky.into())), border: theme::border(Color::TRANSPARENT, 0.0, radius), ..Default::default() }
}

fn foot<'a>(ctx: &Ctx<'a>, w: &'a Wizard) -> El<'a> {
    let s = words(ctx.lang);
    let back = (w.step > Step::Shows).then(|| ctx.outline(ctx.s.back, (!w.busy()).then(|| wrap(Msg::Back))).into());
    let mut items: Vec<El<'a>> = back.into_iter().collect();
    items.push(super::fill_x());
    match w.step {
        Step::Shows | Step::Look => {
            items.push(ctx.outline(ctx.s.cancel, Some(Message::CloseModal)).into());
            items.push(ctx.primary(s.next, (!w.widget.lines.is_empty()).then(|| wrap(Msg::Next))).into());
        }
        Step::Reach => match blocked() {
            Some(Blocked::NoServer) => items.push(ctx.primary(s.set_up_server, Some(wrap(Msg::Connect))).into()),
            Some(Blocked::OldServer) => items.push(ctx.outline(ctx.s.cancel, Some(Message::CloseModal)).into()),
            None => {
                // It may well be reachable from the phone alone.
                if matches!(&w.phase, Phase::Failed(Problem::Address(Error::Unreachable(_) | Error::Offline))) {
                    items.push(ctx.outline(s.anyway, Some(wrap(Msg::Make(true)))).into());
                }
                let ready = !w.busy() && !w.address.trim().is_empty();
                items.push(ctx.primary(if w.busy() { s.checking } else { s.make_script }, ready.then(|| wrap(Msg::Make(false)))).into());
            }
        },
        Step::Phone => items.push(ctx.primary(ctx.s.done, Some(Message::CloseModal)).into()),
    }
    ctx.row(items).spacing(8).into()
}

// ---------------------------------------------------------------------------------------
// Pieces

/// A label over its choices.
fn part<'a>(ctx: &Ctx<'a>, name: &str, choices: El<'a>, hint: Option<&str>) -> El<'a> {
    let mut col = column![label(ctx, name), gap(8.0), choices].align_x(ctx.start()).width(Length::Fill);
    if let Some(hint) = hint {
        col = col.push(gap(8.0)).push(ctx.muted(hint.to_string(), 12.0).line_height(1.45));
    }
    col.into()
}

/// A choice in a box of its own, outlined when it's the one.
fn choice<'a>(ctx: &Ctx<'a>, content: El<'a>, on: bool, padding: [u16; 2], press: Option<Message>) -> El<'a> {
    let p = ctx.p;
    let enabled = press.is_some();
    button(content)
        .width(Length::FillPortion(1))
        .padding(padding)
        .style(move |_, status| {
            let hovered = enabled && matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: (on || hovered).then_some(Background::Color(if on { theme::fade(p.ac, 0.12) } else { p.sf })),
                border: theme::border(if on { p.ac } else { p.dv }, 2.0, 12.0),
                text_color: p.tx,
                ..Default::default()
            }
        })
        .on_press_maybe(press)
        .into()
}

fn note<'a>(ctx: &Ctx<'a>, icon: Icon, text: &str) -> El<'a> {
    let p = ctx.p;
    ctx.row(vec![ctx.icon(icon, 15.0, p.mu), ctx.muted(text.to_string(), 12.5).line_height(1.5).width(Length::Fill).into()]).spacing(9).align_y(Alignment::Start).into()
}

fn problem<'a>(ctx: &Ctx<'a>, text: String) -> El<'a> {
    let p = ctx.p;
    container(ctx.row(vec![ctx.icon(Icon::Warning, 16.0, p.danger), ctx.body(text, 13.0).line_height(1.45).width(Length::Fill).into()]).spacing(10).align_y(Alignment::Start))
        .padding([11, 13])
        .style(move |_| theme::fill(theme::fade(p.danger, 0.12), 10.0))
        .into()
}

/// A link that opens in the browser.
fn link<'a>(ctx: &Ctx<'a>, text: &'a str, url: &'static str) -> El<'a> {
    let p = ctx.p;
    button(ctx.row(vec![ctx.text(text, 13.0, Weight::Semibold, p.ac_tx).into(), ctx.icon(Icon::Link, 13.0, p.ac_tx)]).spacing(6).align_y(Alignment::Center))
        .padding([6, 10])
        .style(theme::ghost(p.ac_tx, p.sf, 8.0))
        .on_press(Message::OpenUrl(url))
        .into()
}

// ---------------------------------------------------------------------------------------
// Steps

fn shows<'a>(ctx: &Ctx<'a>, w: &'a Wizard) -> El<'a> {
    let p = ctx.p;
    let s = words(ctx.lang);
    let lang = ctx.lang;
    let android = w.widget.size.is_android();
    let phones = [(false, s.iphone), (true, s.android)]
        .into_iter()
        .map(|(is, name)| {
            let on = android == is;
            let content = ctx.row(vec![ctx.icon(Icon::Mobile, 16.0, if on { p.ac_tx } else { p.mu }), ctx.semi(name, 13.5).into()]).spacing(9).align_y(Alignment::Center);
            choice(ctx, container(content).width(Length::Fill).align_x(ctx.start()).into(), on, [11, 14], Some(wrap(Msg::Phone(is))))
        })
        .collect();
    let about = [(Show::Quota, Icon::Activity, s.quota_hint), (Show::Usage, Icon::Chart, s.usage_hint)]
        .into_iter()
        .map(|(show, icon, hint)| {
            let on = w.widget.show == show;
            let text = column![ctx.bold(words::show(show, lang), 14.0), ctx.muted(hint, 12.0).line_height(1.4)].spacing(3).align_x(ctx.start()).width(Length::Fill);
            let content = ctx.row(vec![ctx.icon(icon, 18.0, if on { p.ac_tx } else { p.mu }), text.into()]).spacing(11).align_y(Alignment::Start);
            choice(ctx, container(content).height(62).into(), on, [12, 14], Some(wrap(Msg::Show(show))))
        })
        .collect();
    let mut page = column![part(ctx, s.phone, ctx.row(phones).spacing(10).into(), None), part(ctx, s.shows, ctx.row(about).spacing(10).into(), None)].spacing(20);
    let usage = w.widget.show == Show::Usage;
    if usage {
        let over = ctx.segmented(By::ALL.iter().map(|b| (words::by(*b, lang).to_string(), w.widget.by == *b, Some(wrap(Msg::By(*b))))).collect(), 36.0, 13.0);
        page = page.push(part(ctx, s.over, over, None));
    }
    let full = !usage && w.widget.lines.len() >= MOST_LINES;
    let rows: Vec<El<'a>> = all_lines(&ctx.app.snap.data).into_iter().map(|a| line(ctx, w, a, full)).collect();
    let several = rows.len() > 1 && !usage;
    let list = container(column(rows).spacing(2)).padding(8).width(Length::Fill).style(move |_| theme::outlined(Color::TRANSPARENT, p.dv, 12.0));
    let hint = if full { Some(s.most_lines) } else { several.then_some(s.lines_hint) };
    page.push(part(ctx, if usage { s.line } else { s.lines }, list.into(), hint)).into()
}

/// A line to pick. When several are, each shows its place in the widget.
fn line<'a>(ctx: &Ctx<'a>, w: &'a Wizard, account: &'a Account, full: bool) -> El<'a> {
    let p = ctx.p;
    let place = w.widget.lines.iter().position(|id| *id == account.id);
    let on = place.is_some();
    let mark: El<'a> = match place {
        Some(i) if w.widget.lines.len() > 1 => ctx.num((i + 1).to_string(), 11.5, Weight::ExtraBold, p.on).into(),
        Some(_) => ctx.icon(Icon::Check, 13.0, p.on),
        None => gap(0.0),
    };
    let round = if w.widget.show == Show::Usage { 10.0 } else { 6.0 };
    let mark = container(mark).center(20).style(move |_| theme::outlined(if on { p.ac } else { Color::TRANSPARENT }, if on { p.ac } else { p.dv }, round));
    let t = assets::tile(account.carrier);
    // The number on its own: in Arabic text its groups would come out in reverse.
    let what = ctx.row(vec![ctx.muted(format!("{} ·", i18n::carrier_name(account.carrier, ctx.lang)), 12.0).into(), ctx.muted(account.pretty_number(), 12.0).into()]).spacing(4);
    let text = column![ctx.semi(account.display_name(), 13.5), what].spacing(1).width(Length::Fill).align_x(ctx.start());
    button(ctx.row(vec![mark.into(), tile(account.carrier, 30.0, t.small * 1.15, 8.0, false), text.into()]).spacing(12).align_y(Alignment::Center))
        .width(Length::Fill)
        .padding([7, 8])
        .style(theme::ghost(p.tx, p.sf, 8.0))
        .on_press_maybe((on || !full).then(|| wrap(Msg::Line(account.id.clone()))))
        .into()
}

fn look<'a>(ctx: &Ctx<'a>, w: &'a Wizard) -> El<'a> {
    let s = words(ctx.lang);
    let lang = ctx.lang;
    let now = &w.widget;
    let android = now.size.is_android();
    let several = now.several();
    let size = |size: Size| -> El<'a> {
        let on = now.size == size;
        let open = !several || size.takes_several();
        let name = ctx.text(words::size(size, lang), 13.0, if on { Weight::Semibold } else { Weight::Normal }, if open { ctx.p.tx } else { theme::fade(ctx.p.tx, 0.45) });
        choice(ctx, container(name).center_x(Length::Fill).into(), on, [9, 6], open.then(|| wrap(Msg::Size(size))))
    };
    let sizes: El<'a> = if android {
        ctx.row(Size::ANDROID.into_iter().map(size).collect()).spacing(8).into()
    } else {
        column![
            ctx.row(Size::IPHONE.into_iter().filter(|s| !s.is_lock_screen()).map(size).collect()).spacing(8),
            ctx.row(Size::IPHONE.into_iter().filter(|s| s.is_lock_screen()).map(size).collect()).spacing(8)
        ]
        .spacing(8)
        .into()
    };
    let size_hint = if several {
        s.several_hint
    } else if android {
        s.android_size_hint
    } else {
        s.iphone_size_hint
    };
    let picture = |widget: Widget, name: &'static str, on: bool, msg: Msg| -> El<'a> {
        let radius = drawing::CORNER * THUMB / Size::Small.points().0;
        let (width, height) = widget.size.points();
        let shown = thumb_width(widget.size);
        let drawn: El<'a> = match w.picture(&widget, thumb_scale(widget.size)).and_then(|p| p.handle.clone()) {
            Some(handle) => image(handle).width(shown).height(height * shown / width).into(),
            None => gap(0.0),
        };
        // The Lock Screen's are white on nothing, for the wallpaper to show through.
        let on_wall = widget.size.is_lock_screen();
        let drawn = container(drawn).center(THUMB).style(move |_| if on_wall { wallpaper(radius) } else { container::Style::default() });
        // A light one still has an edge on a light page.
        let line = theme::border(ctx.p.dvs, 1.0, radius);
        let edge = container(Space::new()).width(THUMB).height(THUMB).style(move |_| container::Style { border: line, ..Default::default() });
        let drawn = stack([drawn.into(), edge.into()]);
        let name = ctx.text(name, 12.5, if on { Weight::Semibold } else { Weight::Normal }, ctx.p.tx);
        choice(ctx, container(column![drawn, name].spacing(8).align_x(Alignment::Center)).center_x(Length::Fill).into(), on, [10, 0], Some(wrap(msg)))
    };
    let styles = Style::ALL.iter().map(|&style| picture(style_thumb(now, style), words::style(style, lang), now.style == style, Msg::Style(style))).collect();
    let looks = Colours::ALL.iter().map(|&c| picture(colours_thumb(now, c), words::colours(c, lang), now.look == c, Msg::Colours(c))).collect();
    let langs = ctx.segmented([(Lang::En, "English"), (Lang::Ar, "العربية")].into_iter().map(|(l, name)| (name.to_string(), now.lang == l, Some(wrap(Msg::Lang(l))))).collect(), 36.0, 13.5);
    column![
        part(ctx, s.style, ctx.row(styles).spacing(8).into(), None),
        part(ctx, s.colours, ctx.row(looks).spacing(8).into(), now.size.is_lock_screen().then_some(s.lock_hint)),
        part(ctx, s.size, sizes, Some(size_hint)),
        part(ctx, s.language, langs, None)
    ]
    .spacing(20)
    .into()
}

fn reach<'a>(ctx: &Ctx<'a>, w: &'a Wizard) -> El<'a> {
    let p = ctx.p;
    let s = words(ctx.lang);
    match blocked() {
        Some(Blocked::NoServer) => {
            let icon = container(ctx.icon(Icon::Server, 20.0, p.ac_tx)).center(42).style(move |_| theme::fill(theme::fade(p.ac, 0.14), 11.0));
            return column![icon, gap(14.0), ctx.bold(s.needs_server, 17.0), gap(6.0), ctx.muted(s.needs_server_text, 13.5).line_height(1.55), gap(14.0), link(ctx, s.how_to, SERVER_GUIDE)].align_x(ctx.start()).width(Length::Fill).into();
        }
        Some(Blocked::OldServer) => {
            let copied = w.copied == Some(settings::UPDATE);
            return column![problem(ctx, s.old_server.into()), command_box(ctx, settings::UPDATE, copied, wrap(Msg::Copy(settings::UPDATE)))].spacing(12).width(Length::Fill).into();
        }
        None => {}
    }
    let wrong = matches!(&w.phase, Phase::Failed(Problem::NotAnAddress | Problem::Address(_)));
    // Addresses read left to right in both languages.
    let address = field(ctx, "203.0.113.7:8443", &w.address, |t| wrap(Msg::Address(t)), wrong).font(assets::numbers(Weight::Normal)).on_submit(wrap(Msg::Make(false))).id(ADDRESS);
    let mut page = column![part(ctx, s.address, address.into(), Some(s.address_hint))].spacing(16).width(Length::Fill);
    match &w.phase {
        Phase::Failed(why) => {
            let text = match why {
                Problem::NotAnAddress => s.wrong_address.to_string(),
                Problem::Address(Error::Unreachable(_)) => s.no_answer.to_string(),
                Problem::Address(Error::WrongServer) => s.other_certificate.to_string(),
                Problem::Address(Error::Server(_)) => s.not_klue.to_string(),
                Problem::Address(e) => server::describe(e, ctx.lang),
                Problem::Key(e) => words::key_failed(&server::describe(e, ctx.lang), ctx.lang),
            };
            page = page.push(problem(ctx, text));
        }
        Phase::Working => page = page.push(ctx.meter(0.35, 3.0, p.ac)),
        Phase::Ready => {}
    }
    if script::address(&w.address).is_some_and(|a| script::is_local(&a)) {
        page = page.push(note(ctx, Icon::Wifi, s.local_address));
    }
    page.into()
}

fn phone<'a>(ctx: &Ctx<'a>, w: &'a Wizard) -> El<'a> {
    let p = ctx.p;
    let s = words(ctx.lang);
    let Some(script) = &w.script else { return Space::new().into() };
    let android = w.widget.size.is_android();
    let copied = w.copied == Some("");
    let copy = button(ctx.row(vec![ctx.icon(if copied { Icon::Check } else { Icon::Copy }, 15.0, p.on), ctx.text(if copied { settings::words(ctx.lang).copied } else { s.copy_script }, 14.0, Weight::ExtraBold, p.on).into()]).spacing(8).align_y(Alignment::Center))
        .padding([10, 16])
        .style(theme::primary(p))
        .on_press(wrap(Msg::Copy("")));
    let app = if android { ANDROID_APP } else { IPHONE_APP };
    let buttons = ctx.row(vec![copy.into(), ctx.outline(s.save_script, Some(wrap(Msg::Save))).into(), link(ctx, s.get_app, app)]).spacing(8).align_y(Alignment::Center);
    let mut top = column![ctx.semi(s.ready, 13.5), gap(12.0), buttons].align_x(ctx.start()).width(Length::Fill);
    match &w.saved {
        Some(Ok(path)) => top = top.push(gap(8.0)).push(ctx.text(words::script_saved(path, ctx.lang), 12.5, Weight::Semibold, OK)),
        Some(Err(e)) => top = top.push(gap(8.0)).push(ctx.text(e.clone(), 12.5, Weight::Semibold, p.danger)),
        None => {}
    }
    let steps = words::phone_steps(w.widget.size, &script.title, script.local, ctx.lang).into_iter().enumerate().map(|(i, text)| {
        let dot = container(ctx.num((i + 1).to_string(), 11.5, Weight::ExtraBold, p.ac_tx)).center(22).style(move |_| theme::fill(theme::fade(p.ac, 0.14), 11.0));
        ctx.row(vec![dot.into(), container(ctx.body(text, 13.0).line_height(1.5)).width(Length::Fill).padding([1, 0]).align_x(ctx.start()).into()]).spacing(11).align_y(Alignment::Start).into()
    });
    let steps = column(steps).spacing(11);
    let fetched = w.fetched == Fetched::Yes;
    let state: El<'a> = if fetched {
        ctx.row(vec![ctx.icon(Icon::Check, 15.0, OK), ctx.text(s.fetched, 13.0, Weight::Semibold, OK).into()]).spacing(9).align_y(Alignment::Center).into()
    } else {
        ctx.row(vec![ctx.icon(Icon::Clock, 15.0, p.mu), ctx.muted(s.waiting, 13.0).into()]).spacing(9).align_y(Alignment::Center).into()
    };
    let state = container(state).padding([11, 13]).width(Length::Fill).align_x(ctx.start()).style(move |_| theme::outlined(if fetched { theme::fade(OK, 0.1) } else { p.sf }, if fetched { theme::fade(OK, 0.5) } else { p.dvs }, 10.0));
    let mut page = column![top, hline(p.dvs, 1.0), steps, state].spacing(16).width(Length::Fill);
    if !android {
        page = page.push(note(ctx, Icon::Cloud, s.icloud_hint));
    } else if script.own_certificate {
        page = page.push(note(ctx, Icon::Info, s.android_certificate));
    }
    page.push(note(ctx, Icon::Key, s.key_note)).push(link(ctx, s.guide, GUIDE)).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_stay_possible() {
        let mut w = Widget { lines: vec!["a".into(), "b".into()], size: Size::Small, ..Widget::default() };
        settle(&mut w);
        assert_eq!(w.size, Size::Large);
        w.size = on_phone(w.size, true);
        assert_eq!(w.size, Size::W4x3);
        w.show = Show::Usage;
        settle(&mut w);
        assert_eq!((w.lines.as_slice(), w.size), (["a".to_string()].as_slice(), Size::W4x3));
        for size in Size::ALL {
            assert!(on_phone(*size, true).is_android() && !on_phone(*size, false).is_android(), "{size:?}");
        }
    }

    #[test]
    fn lock_screen_styles_are_picked_by_their_own_pictures() {
        let w = Widget { lines: vec!["a".into()], size: Size::Circle, ..Widget::default() };
        assert_eq!(style_thumb(&w, Style::Poster), Widget { style: Style::Poster, ..w.clone() });
        assert_eq!(colours_thumb(&w, Colours::Dark).size, Size::Small);
        let several = Widget { lines: vec!["a".into(), "b".into()], size: Size::Large, ..w };
        assert_eq!((style_thumb(&several, Style::Tank).size, style_thumb(&several, Style::Tank).lines.len()), (Size::Small, 1));
    }

    #[test]
    fn a_script_can_be_saved_under_its_title() {
        assert_eq!(file_name("Klue: Home / نت?, usage"), "Klue Home نت , usage");
    }
}
