//! Made-up lines like the ones the widgets were designed with. Set `KLUE_REPORT_OUT` to a
//! folder to have the pictures written there and look at them.

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, Local, TimeZone, Timelike, Utc};
use klue_core::{
    Bundle, BundleKind, BundleState, Carrier, Fee, FetchError, Landline, LandlineState, LineType, Unit,
    history::History,
    stats::{Day, Ledger, local_date},
    store::{BundleAlert, Clock, Lang, ThresholdMode},
    widget::{By, Colours, Show, Size, Style, Widget},
};

use super::*;

/// Saturday 21 November 2026, twenty past six in the evening.
fn now() -> DateTime<Utc> {
    Local.with_ymd_and_hms(2026, 11, 21, 18, 20, 0).unwrap().with_timezone(&Utc)
}

fn look(lang: Lang) -> Look {
    Look { lang, clock: Clock::H12, now: now(), server: None, vat_included: false }
}

struct Made {
    carrier: Carrier,
    name: (&'static str, &'static str),
    unit: Unit,
    /// English and Arabic name, left, total.
    parts: &'static [(&'static str, &'static str, f64, f64)],
    others: &'static [(&'static str, &'static str, f64, f64, Unit)],
    started: i64,
    renews: i64,
    balance: f64,
    price: f64,
    /// Each cycle before this one: what it used of what.
    cycles: [(f64, f64); 5],
}

fn bundle(key: String, kind: BundleKind, (name, name_ar): (&str, &str), left: f64, total: f64, unit: Unit) -> Bundle {
    Bundle {
        key,
        kind,
        name: name.into(),
        name_ar: Some(name_ar.into()),
        unit,
        total,
        remaining: left,
        starts_at: None,
        expires_at: None,
        state: BundleState::Active,
        settle_by: None,
        parts: Vec::new(),
    }
}

impl Made {
    fn line(&self, lang: Lang) -> Account {
        let now = now();
        let mut a = Account::new(self.carrier, LineType::Mobile, "01000000000".into());
        a.nickname = Some(if lang == Lang::Ar { self.name.1 } else { self.name.0 }.into());
        let start = now - Duration::days(self.started) - Duration::hours(10);
        let kind = |i| if i == 0 { if self.unit == Unit::Flex { BundleKind::Flex } else { BundleKind::Data } } else { BundleKind::Addon };
        let mut bundles: Vec<Bundle> = self.parts.iter().enumerate().map(|(i, p)| bundle(format!("p{i}"), kind(i), (p.0, p.1), p.2, p.3, self.unit)).collect();
        bundles.extend(self.others.iter().enumerate().map(|(i, o)| bundle(format!("o{i}"), if o.4 == Unit::Minutes { BundleKind::Minutes } else { BundleKind::Data }, (o.0, o.1), o.2, o.3, o.4)));
        a.usage = Some(klue_core::Usage {
            owner_name: None,
            package_name: None,
            package_name_ar: None,
            balance_egp: Some(self.balance),
            owed_egp: None,
            renewal_egp: Some(self.price),
            renewal_taxed_egp: None,
            fees: Vec::new(),
            landline: None,
            bundles,
            subscribed_at: Some(start),
            renews_at: Some(now + Duration::days(self.renews) + Duration::hours(6)),
            fetched_at: now - Duration::minutes(20),
            info: Default::default(),
            payments: None,
            consumption: None,
        });
        // Six cycles of days, each day busier in the evening.
        let mut ledger = Ledger::default();
        let used: f64 = self.parts.iter().map(|p| p.3 - p.2).sum();
        let total: f64 = self.parts.iter().map(|p| p.3).sum();
        let mut seed = self.started as u64 * 7919 + 13;
        let mut wobble = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            0.55 + (seed >> 33) as f64 / (1u64 << 31) as f64 * 0.9
        };
        let hours = [0.5, 0.3, 0.15, 0.1, 0.08, 0.1, 0.25, 0.5, 0.7, 0.8, 0.9, 1.0, 1.1, 1.3, 1.5, 1.2, 1.1, 1.4, 1.8, 2.2, 2.5, 2.4, 1.8, 1.0];
        let cycles = self.cycles.iter().copied().chain([(used, total)]).enumerate();
        for (i, (spent, size)) in cycles {
            let from = start - Duration::days(30 * (5 - i as i64));
            let to = if i == 5 { now } else { from + Duration::days(30) };
            ledger.renewals.push((from.timestamp(), size));
            let mut weights: BTreeMap<_, [f64; 24]> = BTreeMap::new();
            let mut at = from;
            let mut day = wobble();
            while at < to {
                let local = at.with_timezone(&Local);
                if local.hour() == 0 {
                    day = wobble() * wobble();
                }
                weights.entry(local.date_naive()).or_insert([0.0; 24])[local.hour() as usize] += hours[local.hour() as usize] * day * wobble();
                at += Duration::hours(1);
            }
            let all: f64 = weights.values().flatten().sum();
            for (date, hours) in weights {
                let entry = ledger.days.entry(date).or_default();
                for (h, w) in hours.iter().enumerate() {
                    let v = w * spent / all;
                    entry.used += v;
                    if let Some(kept) = &mut entry.hours {
                        kept[h] += v;
                    }
                }
            }
        }
        a.stats.bundles.insert("p0".into(), ledger);
        a.history = History::default();
        a
    }
}

const HOME: Made = Made {
    carrier: Carrier::We,
    name: ("Home internet", "نت البيت"),
    unit: Unit::Gb,
    parts: &[("Super 140", "سوبر 140", 62.4, 140.0), ("Extra 25 GB", "25 جيجا إضافية", 18.5, 25.0), ("Gift 10 GB", "هدية 10 جيجا", 7.3, 10.0)],
    others: &[],
    started: 16,
    renews: 14,
    balance: 214.35,
    price: 360.0,
    cycles: [(151.0, 165.0), (168.0, 175.0), (140.0, 150.0), (163.0, 165.0), (159.0, 175.0)],
};
const MOM: Made = Made {
    carrier: Carrier::Vodafone,
    name: ("Mom", "ماما"),
    unit: Unit::Flex,
    parts: &[("Flex 70", "فليكس 70", 1200.0, 2000.0), ("Gift 300", "هدية 300", 180.0, 300.0), ("Rollover", "مرحّل", 90.0, 150.0)],
    others: &[("Mobile data", "نت الموبايل", 6.8, 12.0, Unit::Gb)],
    started: 20,
    renews: 10,
    balance: 42.5,
    price: 70.0,
    cycles: [(1620.0, 2000.0), (1890.0, 2300.0), (1540.0, 2000.0), (2010.0, 2300.0), (1760.0, 2150.0)],
};
const SHOP: Made = Made {
    carrier: Carrier::Orange,
    name: ("Shop Wi-Fi", "نت المحل"),
    unit: Unit::Gb,
    parts: &[("DSL 100 GB", "DSL 100 جيجا", 4.8, 100.0), ("Extra 10 GB", "10 جيجا إضافية", 3.4, 10.0)],
    others: &[],
    started: 21,
    renews: 9,
    balance: 40.0,
    price: 275.0,
    cycles: [(98.0, 100.0), (110.0, 110.0), (100.0, 100.0), (96.0, 100.0), (109.0, 110.0)],
};
const DAD: Made = Made {
    carrier: Carrier::Etisalat,
    name: ("Dad", "بابا"),
    unit: Unit::Gb,
    parts: &[("Mobile 20 GB", "موبايل 20 جيجا", 15.1, 20.0), ("Gift 2 GB", "هدية 2 جيجا", 1.9, 2.0)],
    others: &[("Minutes", "دقائق", 410.0, 600.0, Unit::Minutes)],
    started: 8,
    renews: 22,
    balance: 156.2,
    price: 140.0,
    cycles: [(17.2, 20.0), (19.1, 22.0), (15.8, 20.0), (18.4, 20.0), (16.6, 22.0)],
};
/// Seven parts.
const GIFTS: Made = Made {
    parts: &[
        ("Flex 70", "فليكس 70", 1200.0, 2000.0),
        ("Gift 300", "هدية 300", 180.0, 300.0),
        ("Rollover", "مرحّل", 90.0, 150.0),
        ("Eid gift 200", "هدية العيد", 140.0, 200.0),
        ("Weekend 100", "نهاية الأسبوع", 60.0, 100.0),
        ("App gift 50", "هدية التطبيق", 35.0, 50.0),
        ("Welcome 50", "هدية ترحيب", 20.0, 50.0),
    ],
    others: &[],
    ..MOM
};

/// The widget's SVG, also written to `KLUE_REPORT_OUT` as `name`.png.
fn draw(name: &str, widget: &Widget, lines: &[&Account]) -> String {
    let svg = svg(widget, lines, &look(widget.lang), if widget.size.is_lock_screen() { 0.0 } else { CORNER }).expect("a line to draw");
    if let Ok(dir) = std::env::var("KLUE_REPORT_OUT") {
        std::fs::write(format!("{dir}/{name}.png"), crate::png(&svg, 2.0).expect("a picture")).unwrap();
    }
    svg
}

fn every(lang: Lang) -> Vec<Widget> {
    let mut out = Vec::new();
    for style in Style::ALL {
        for size in Size::ALL {
            let widget = Widget { style: *style, size: *size, lang, ..Default::default() };
            out.push(widget.clone());
            out.extend(By::ALL.iter().map(|by| Widget { show: Show::Usage, by: *by, ..widget.clone() }));
        }
    }
    out
}

fn called(w: &Widget) -> String {
    w.options().iter().map(|(_, v)| *v).collect::<Vec<_>>().join("-")
}

#[test]
fn every_size_view_and_language_draws() {
    let looks = Colours::ALL;
    for lang in [Lang::En, Lang::Ar] {
        let lines: Vec<Account> = [HOME, MOM, SHOP, DAD].iter().map(|m| m.line(lang)).collect();
        for (i, mut widget) in every(lang).into_iter().enumerate() {
            // Each look and each carrier comes up with each size.
            widget.look = looks[i % looks.len()];
            let svg = draw(&called(&widget), &widget, &[&lines[(i / looks.len() + i) % lines.len()]]);
            assert!(!svg.contains("NaN") && !svg.contains("inf"), "{}", called(&widget));
        }
    }
}

#[test]
fn four_looks_on_four_carriers() {
    let lines: Vec<Account> = [HOME, MOM, SHOP, DAD].iter().map(|m| m.line(Lang::En)).collect();
    for (i, line) in lines.iter().enumerate() {
        for style in Style::ALL {
            for look in Colours::ALL {
                for show in Show::ALL {
                    let widget = Widget { show: *show, by: By::Today, style: *style, look: *look, size: Size::Small, ..Default::default() };
                    let svg = draw(&format!("looks-{}-{i}", called(&widget)), &widget, &[line]);
                    assert!(svg.contains(&line.display_name()));
                }
            }
        }
    }
}

#[test]
fn quota_counts_add_ons_and_gifts_and_shows_the_money() {
    let line = HOME.line(Lang::En);
    let svg = draw("home-large", &Widget { size: Size::Large, ..Default::default() }, &[&line]);
    // 62.4 + 18.5 + 7.3 of 140 + 25 + 10.
    for says in [">88.2<", ">GB left of 175<", ">Super 140<", ">Extra 25 GB<", ">Gift 10 GB<", ">of 25<", ">214.35 EGP<", ">Recharge + taxes<", ">145.65 EGP<", ">14 days<"] {
        assert!(svg.contains(says), "{says}");
    }
    let with_taxes = super::svg(&Widget { size: Size::Large, ..Default::default() }, &[&line], &Look { vat_included: true, ..look(Lang::En) }, 0.0).unwrap();
    assert!(with_taxes.contains(">Recharge<") && !with_taxes.contains(">145.65 EGP<"));
}

#[test]
fn a_large_widget_lists_the_other_payments() {
    for lang in [Lang::En, Lang::Ar] {
        let mut line = HOME.line(lang);
        line.usage.as_mut().unwrap().fees = vec![Fee { name: "PREMIUM Router".into(), name_ar: Some("راوتر PREMIUM".into()), egp: 10.0, due_at: None }];
        for style in Style::ALL {
            for size in [Size::Large, Size::W4x3] {
                let svg = draw(&format!("fees-{}-{size:?}-{}", style.id(), if lang == Lang::Ar { "ar" } else { "en" }), &Widget { style: *style, size, lang, ..Default::default() }, &[&line]);
                if lang == Lang::En {
                    assert!(svg.contains(">145.65 + 10.00 EGP<") && svg.contains(">PREMIUM Router<") && svg.contains(">10.00 EGP<"), "{} {size:?}", style.id());
                }
            }
        }
    }
}

#[test]
fn smaller_sizes_add_up_the_gifts_that_dont_fit() {
    let line = GIFTS.line(Lang::En);
    for style in Style::ALL {
        let large = draw(&format!("gifts-large-{}", style.id()), &Widget { style: *style, size: Size::Large, ..Default::default() }, &[&line]);
        assert!(large.contains(">Welcome 50<") && !large.contains(" more<"));
        let medium = draw(&format!("gifts-medium-{}", style.id()), &Widget { style: *style, ..Default::default() }, &[&line]);
        assert!(medium.contains(">4 more<") && medium.contains(">255<") && !medium.contains(">Welcome 50<"));
    }
}

#[test]
fn whats_wrong_is_said() {
    let small = |name: &str, line: &Account| {
        let each: Vec<String> = Style::ALL.iter().map(|s| draw(&format!("wrong-{name}-{}", s.id()), &Widget { style: *s, size: Size::Small, ..Default::default() }, &[line])).collect();
        let medium = Style::ALL.iter().map(|s| draw(&format!("wrong-{name}-medium-{}", s.id()), &Widget { style: *s, ..Default::default() }, &[line]));
        each.into_iter().chain(medium).collect::<Vec<_>>()
    };
    let mut owes = MOM.line(Lang::En);
    owes.usage.as_mut().unwrap().owed_egp = Some(79.8);
    assert!(small("owes", &owes)[0].contains(">Owed 70.00 EGP<"));

    let mut old = DAD.line(Lang::En);
    old.last_error = Some(FetchError::Network("timed out".into()));
    old.usage.as_mut().unwrap().fetched_at = now() - Duration::hours(3);
    let drawn = small("old", &old);
    assert!(drawn[2].contains(">3 hours old<") && drawn[3].contains(">3 hours old<"));

    let mut ended = HOME.line(Lang::En);
    ended.usage.as_mut().unwrap().renews_at = Some(now() - Duration::days(3));
    ended.last_error = Some(FetchError::Unexpected("WE returned no quota for this line".into()));
    if ended.last_error.as_ref().unwrap().no_quota().is_some() {
        for svg in small("ended", &ended) {
            assert!(svg.contains(">Ended 18 Nov<") && svg.contains(">0<") && !svg.contains("88.2"));
        }
    }

    let shop = SHOP.line(Lang::En);
    let drawn = small("low", &shop);
    assert!(drawn[2].contains(">Runs out 23 Nov<") && drawn[3].contains(">Runs out 23 Nov<"));

    let mut postpaid = DAD.line(Lang::En);
    postpaid.usage.as_mut().unwrap().balance_egp = None;
    assert!(small("no-balance", &postpaid)[0].contains(">Renews 14 Dec<"));

    // Its landline ended: the quota's there and the internet isn't.
    let mut stopped = HOME.line(Lang::En);
    stopped.usage.as_mut().unwrap().landline = Some(Landline { state: LandlineState::Ended, package: None, package_ar: None, renews_at: None, recharge: None });
    for style in Style::ALL {
        for size in Size::ALL {
            let svg = draw(&format!("wrong-landline-{}-{size:?}", style.id()), &Widget { style: *style, size: *size, ..Default::default() }, &[&stopped]);
            assert!(*size == Size::Circle || svg.contains(">Renew WE Ardy<"), "{} {size:?}", style.id());
        }
        // Among several lines, on its own band or cell.
        let others = [MOM.line(Lang::En), DAD.line(Lang::En), SHOP.line(Lang::En)];
        for count in 1..=3 {
            let lines: Vec<&Account> = std::iter::once(&stopped).chain(&others[..count]).collect();
            let svg = draw(&format!("wrong-landline-{}-of{}", style.id(), count + 1), &Widget { style: *style, size: Size::Large, lines: vec![String::new(); count + 1], ..Default::default() }, &lines);
            assert!(svg.contains(">Renew WE Ardy<"), "{} of {}", style.id(), count + 1);
        }
    }

    let mut new = HOME.line(Lang::En);
    new.usage = None;
    assert!(small("new", &new)[0].contains("Not refreshed"));
}

/// The warning colours are for the alert limits, as in the app: running out before the renewal
/// is only said.
#[test]
fn only_an_alert_limit_changes_the_colours() {
    // Half gone in four days.
    let fast = Made { started: 4, renews: 26, ..HOME }.line(Lang::En);
    let mut limited = fast.clone();
    let main = limited.main_bundle().unwrap().key.clone();
    limited.alerts.bundles.insert(main, BundleAlert { enabled: true, value: 60.0, mode: ThresholdMode::Percent, more: Vec::new() });
    let mut stopped = HOME.line(Lang::En);
    stopped.usage.as_mut().unwrap().landline = Some(Landline { state: LandlineState::Ended, package: None, package_ar: None, renews_at: None, recharge: None });
    for look in Colours::ALL {
        let p = palette::tank(Carrier::We, *look);
        for (name, line, says, low) in [("fast", &fast, ">Runs out ", false), ("limited", &limited, ">Runs out ", true), ("stopped", &stopped, ">Renew WE Ardy<", false)] {
            let svg = draw(&format!("colours-{name}-{}", look.id()), &Widget { look: *look, ..Default::default() }, &[line]);
            assert!(svg.contains(says), "{name}");
            assert_eq!(svg.contains(p.low[0]), low, "{name} {}", look.id());
            assert!(low || svg.contains(p.layers[0]), "{name} {}", look.id());
        }
    }
}

#[test]
fn several_lines_share_a_large_widget() {
    let lines: Vec<Account> = [HOME, MOM, DAD, SHOP, GIFTS, HOME, MOM].iter().map(|m| m.line(Lang::En)).collect();
    let refs: Vec<&Account> = lines.iter().collect();
    for style in Style::ALL {
        for (look, size) in [(Colours::Carrier, Size::Large), (Colours::Dark, Size::W4x3), (Colours::Light, Size::Large), (Colours::CarrierDark, Size::W4x3)] {
            for count in 2..=6 {
                let widget = Widget { style: *style, look, size, lines: vec![String::new(); count], ..Default::default() };
                let svg = draw(&format!("several-{count}-{}", called(&widget)), &widget, &refs[..count]);
                assert_eq!(svg.matches(">88.2<").count() / if *style == Style::Tank { 2 } else { 1 }, if *style == Style::Tank { if count == 6 { 2 } else { 1 } } else { 0 });
            }
        }
        // No more than fit.
        let widget = Widget { style: *style, size: Size::Large, ..Default::default() };
        assert_eq!(super::svg(&widget, &refs, &look(Lang::En), 0.0).unwrap().matches("Mom").count(), super::svg(&widget, &refs[..6], &look(Lang::En), 0.0).unwrap().matches("Mom").count());
        let small = draw(&format!("several-small-{}", style.id()), &Widget { style: *style, size: Size::Small, ..Default::default() }, &refs[..2]);
        assert!(small.contains("Several lines need"));
    }
    let arabic: Vec<Account> = [HOME, MOM, DAD, SHOP].iter().map(|m| m.line(Lang::Ar)).collect();
    for style in Style::ALL {
        draw(&format!("several-ar-{}", style.id()), &Widget { style: *style, size: Size::Large, lang: Lang::Ar, ..Default::default() }, &arabic.iter().collect::<Vec<_>>());
    }
}

#[test]
fn a_line_just_added_has_a_usage_widget_too() {
    let mut line = HOME.line(Lang::En);
    line.stats = Default::default();
    for by in By::ALL {
        for style in Style::ALL {
            for size in [Size::Small, Size::Large] {
                let widget = Widget { show: Show::Usage, by: *by, style: *style, size, ..Default::default() };
                let svg = draw(&format!("fresh-{}", called(&widget)), &widget, &[&line]);
                assert!(!svg.contains("NaN"), "{}", called(&widget));
            }
        }
    }
    // One day in: a day's figure is that day's.
    let mut ledger = Ledger::default();
    ledger.days.insert(local_date(now()), Day { used: 3.0, hours: None });
    line.stats.bundles.insert("p0".into(), ledger);
    let svg = draw("fresh-week", &Widget { show: Show::Usage, by: By::Week, ..Default::default() }, &[&line]);
    assert!(svg.contains(">3.0<") && svg.contains(">3.0 GB a day<"));
}

#[test]
fn usage_compares_with_what_came_before() {
    let line = HOME.line(Lang::En);
    let large = |by| draw(&format!("home-large-{}", By::id(by)), &Widget { show: Show::Usage, by, size: Size::Large, ..Default::default() }, &[&line]);
    assert!(large(By::Today).contains(" vs yesterday<") && large(By::Today).contains(">Busiest hour<"));
    // 175 in all less the 88.2 left.
    let cycle = large(By::Cycle);
    assert!(cycle.contains(">86.8<") && cycle.contains(">GB used this cycle<") && cycle.contains(">Last cycle by now<"));
    let cycles = large(By::Cycles);
    assert!(cycles.contains(">86.8<") && cycles.contains(">Quota now<") && cycles.contains(">175 GB<"));
    // (151 + 168 + 140 + 163 + 159) / 5.
    assert!(cycles.contains(">Usually 156<"), "{cycles}");
    assert!(large(By::Months).contains(">GB in November<"));
    assert!(large(By::Week).contains(">GB in 7 days<"));
}

#[test]
#[ignore = "prints how long drawing takes"]
fn timing() {
    let line = HOME.line(Lang::En);
    for widget in every(Lang::En).into_iter().filter(|w| matches!(w.size, Size::Medium | Size::Large)) {
        let at = std::time::Instant::now();
        let s = super::svg(&widget, &[&line], &look(Lang::En), 0.0).unwrap();
        let svg = at.elapsed();
        crate::draw(&s, 2.0).unwrap();
        println!("{} {:?} {:?}", called(&widget), svg, at.elapsed() - svg);
    }
}

/// Each text in a picture as it's drawn: its words, its box (left, top, right, bottom), and
/// the left and right edges of the cell it's in.
fn texts(svg: &str) -> Vec<(String, [f32; 4], [f32; 2])> {
    let attribute = |tag: &str, name: &str| tag.split_once(&format!(" {name}=\"")).and_then(|(_, rest)| rest.split_once('"')).map(|(value, _)| value.to_string());
    let number = |tag: &str, name: &str| attribute(tag, name).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let (defs, drawn) = svg.split_once("</defs><g clip-path=\"url(#edge)\">").unwrap();
    // Where each group moves to, and the edges it's cut at.
    let mut groups = vec![((0.0, 0.0), [0.0, number(svg, "width")])];
    let mut out: Vec<(String, [f32; 4], [f32; 2])> = Vec::new();
    for (tag, rest) in drawn.split('<').skip(1).filter_map(|t| t.split_once('>')) {
        let ((dx, dy), edges) = groups.last().copied().unwrap_or_default();
        if tag == "/g" {
            groups.pop();
        } else if tag.starts_with("g ") {
            let to = attribute(tag, "transform").and_then(|t| t.strip_prefix("translate(")?.strip_suffix(')')?.split_once(' ').map(|(x, y)| (x.parse::<f32>().unwrap(), y.parse::<f32>().unwrap())));
            let cell = attribute(tag, "clip-path").and_then(|c| {
                let id = c.trim_start_matches("url(#").trim_end_matches(')').to_string();
                let clip = defs.split_once(&format!("<clipPath id=\"{id}\"><rect width="))?.1.split_once("/>")?.0;
                clip.trim_start_matches('"').split_once('"')?.0.parse::<f32>().ok()
            });
            let at = to.map_or((dx, dy), |(x, y)| (dx + x, dy + y));
            groups.push((at, cell.map_or(edges, |wide| [at.0, at.0 + wide])));
        } else if tag.starts_with("text ") {
            let says: String = rest.replace("&amp;", "&").chars().filter(|c| !matches!(c, '\u{202B}' | '\u{202C}')).collect();
            let size = number(tag, "font-size");
            let wide = width(&says, size, number(tag, "font-weight") as u16) + number(tag, "letter-spacing") * says.chars().count() as f32;
            let x = dx + number(tag, "x") - match attribute(tag, "text-anchor").as_deref() { Some("end") => wide, Some("middle") => wide / 2.0, _ => 0.0 };
            let y = dy + number(tag, "y");
            // The tank writes everything twice, once for each ink.
            let text = (says, [x, y - size * 0.7, x + wide, y + 1.0], edges);
            if !out.contains(&text) {
                out.push(text);
            }
        }
    }
    out
}

/// Texts that run into each other or out of their cell.
fn collisions(svg: &str) -> Vec<String> {
    let all = texts(svg);
    let mut out = Vec::new();
    for (i, (says, a, edges)) in all.iter().enumerate() {
        // A big number starts a little early, for its first digit to line up with what's under it.
        let early = (a[3] - a[1]) * 0.08;
        if a[0] < edges[0] - early.max(0.5) || a[2] > edges[1] + 0.5 {
            out.push(format!("\"{says}\" runs out of its cell"));
        }
        for (other, b, _) in &all[..i] {
            if a[0] < b[2] - 0.5 && b[0] < a[2] - 0.5 && a[1] < b[3] - 0.5 && b[1] < a[3] - 0.5 {
                out.push(format!("\"{says}\" is on \"{other}\""));
            }
        }
    }
    out
}

/// Amounts in the thousands, which take the most room.
const PHONE: Made = Made {
    name: ("My phone", "موبايلي"),
    unit: Unit::Mb,
    parts: &[("Plus 98", "بلس 98", 1310.0, 5000.0), ("Gift 1", "هدية 1", 820.0, 2500.0), ("Extra 5000", "إضافة 5000", 4750.0, 5000.0)],
    others: &[],
    renews: 16,
    balance: 1023.75,
    ..MOM
};

/// Lines with what takes the most room: long amounts, money owed, a sign before the days.
fn crowded(lang: Lang) -> Vec<Account> {
    let mut owes = MOM.line(lang);
    owes.usage.as_mut().unwrap().owed_egp = Some(79.8);
    let mut old = PHONE.line(lang);
    old.nickname = Some(if lang == Lang::Ar { "الأستاذ مصطفى حسن علي" } else { "Mostafa Hassan Ali" }.into());
    old.last_error = Some(FetchError::Network("timed out".into()));
    vec![HOME.line(lang), PHONE.line(lang), owes, old, GIFTS.line(lang), SHOP.line(lang), DAD.line(lang)]
}

/// Each line on its own, then among two to six, with nothing on top of anything else.
fn nothing_collides(style: Style, lang: Lang) {
    let lines = crowded(lang);
    for size in Size::ALL {
        for line in &lines {
            let widget = Widget { style, size: *size, lang, ..Default::default() };
            let found = collisions(&super::svg(&widget, &[line], &look(lang), 0.0).unwrap());
            assert!(found.is_empty(), "{} {size:?} {}: {found:?}", style.id(), line.display_name());
        }
    }
    // The ones that take the most room, in every place.
    let lines = &lines[1..5];
    for size in Size::ALL.iter().filter(|s| s.takes_several()) {
        for count in 2..=6 {
            for from in 0..lines.len() {
                let shown: Vec<&Account> = lines.iter().cycle().skip(from).take(count).collect();
                let widget = Widget { style, size: *size, lang, lines: vec![String::new(); count], ..Default::default() };
                let found = collisions(&draw(&format!("crowded-{}-{size:?}-{lang:?}-{count}-{from}", style.id()), &widget, &shown));
                assert!(found.is_empty(), "{} {size:?} {count} lines from {from}: {found:?}", style.id());
            }
        }
    }
}

#[test]
fn nothing_collides_in_a_tank() {
    nothing_collides(Style::Tank, Lang::En);
}

#[test]
fn nothing_collides_in_an_arabic_tank() {
    nothing_collides(Style::Tank, Lang::Ar);
}

#[test]
fn nothing_collides_on_a_poster() {
    nothing_collides(Style::Poster, Lang::En);
}

#[test]
fn nothing_collides_on_an_arabic_poster() {
    nothing_collides(Style::Poster, Lang::Ar);
}
