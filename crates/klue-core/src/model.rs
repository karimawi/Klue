use chrono::{DateTime, Months, Utc};
use serde::{Deserialize, Serialize};

use crate::store::Lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Carrier {
    We,
    Vodafone,
    Orange,
    Etisalat,
}

impl Carrier {
    pub const ALL: [Carrier; 4] = [Carrier::We, Carrier::Vodafone, Carrier::Orange, Carrier::Etisalat];

    /// Short id, also used to pick the theme.
    pub fn id(self) -> &'static str {
        match self {
            Carrier::We => "we",
            Carrier::Vodafone => "vf",
            Carrier::Orange => "or",
            Carrier::Etisalat => "ea",
        }
    }

    /// Whether Klue can sign in to this carrier yet.
    pub fn is_supported(self) -> bool {
        matches!(self, Carrier::We | Carrier::Vodafone | Carrier::Orange)
    }

    /// Line types with a working client: WE home internet, landlines and mobile lines,
    /// Vodafone mobile, and Orange mobile and home internet.
    pub fn supports_line(self, line: LineType) -> bool {
        matches!(
            (self, line),
            (Carrier::We, _) | (Carrier::Vodafone, LineType::Mobile) | (Carrier::Orange, LineType::Mobile | LineType::Landline)
        )
    }

    /// The kind of number a line signs in with. Orange home internet signs in with the
    /// account's My Orange (mobile) number, and Orange then names the linked landline. WE's
    /// landlines and mobile lines are read through the My WE account of the home internet,
    /// which signs in with its landline number.
    pub fn sign_in_line(self, line: LineType) -> LineType {
        match self {
            Carrier::Orange => LineType::Mobile,
            Carrier::We => LineType::Landline,
            _ => line,
        }
    }

    pub fn default_line(self) -> LineType {
        match self {
            Carrier::We => LineType::Landline,
            _ => LineType::Mobile,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineType {
    Mobile,
    /// Home internet on a landline (DSL or fibre).
    Landline,
    /// A home phone line's calls (WE Ardy). Its number can be the same as the home internet's.
    Voice,
}

impl LineType {
    /// What a pound of balance costs to recharge, taxes included. Every carrier's the same:
    /// 100 EGP on a mobile line reaches the balance as 70, and on a landline, which pays only
    /// the 14% VAT, as 87.70 (Telecom Egypt's FAQ; Vodafone lists its 120 bundle at 171.43).
    pub fn paid_per_pound(self) -> f64 {
        match self {
            LineType::Mobile => 1.0 / 0.7,
            LineType::Landline | LineType::Voice => 1.0 + crate::format::VAT,
        }
    }
}

/// What a line needs recharging by for its package to renew, and its other payments with it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Recharge {
    /// What has to reach the balance, without taxes. 0 when there's enough.
    pub balance: f64,
    /// What to pay for that much to reach it, taxes included.
    pub pay: f64,
    /// The part of `balance` that's for other payments ([`Usage::fees`]).
    #[serde(default)]
    pub fees_balance: f64,
    /// The part of `pay` that's for them.
    #[serde(default)]
    pub fees_pay: f64,
}

impl Recharge {
    pub fn amount(&self, with_taxes: bool) -> f64 {
        if with_taxes { self.pay } else { self.balance }
    }

    /// The amount in two: for the package, and for the other payments when there are any. The
    /// balance goes to the package first, so when it covers the package all that's left is
    /// for the others, and it's one amount again.
    pub fn split(&self, with_taxes: bool) -> (f64, Option<f64>) {
        let (all, fees) = if with_taxes { (self.pay, self.fees_pay) } else { (self.balance, self.fees_balance) };
        let package = ((all - fees) * 100.0).round() / 100.0;
        if fees > 0.0 && package > 0.0 { (package, Some(fees)) } else { (all, None) }
    }

    /// The same amounts with the other payments no longer apart, for where there's no room.
    pub fn together(self) -> Recharge {
        Recharge { fees_balance: 0.0, fees_pay: 0.0, ..self }
    }
}

/// Something a line pays for besides its package, from the same balance: a router's rent or
/// installment, an extra service.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fee {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_ar: Option<String>,
    /// Each time, without taxes.
    pub egp: f64,
    /// When it's taken. In the past, it's still waiting for the balance to cover it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_at: Option<DateTime<Utc>>,
}

impl Fee {
    pub fn name_in(&self, lang: Lang) -> &str {
        self.name_ar.as_deref().filter(|_| lang == Lang::Ar).unwrap_or(&self.name)
    }

    /// What it takes on this `line`, the way [`Usage::recharge`] counts it.
    pub fn amount(&self, line: LineType, with_taxes: bool) -> f64 {
        piastres(if with_taxes { self.egp * line.paid_per_pound() } else { self.egp })
    }

    /// Its day passed without the balance covering it.
    pub fn is_late(&self, now: DateTime<Utc>) -> bool {
        self.due_at.is_some_and(|at| at < now)
    }
}

/// Whether the landline under a home internet line works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LandlineState {
    #[default]
    Active,
    /// Its package ended and wasn't renewed.
    Ended,
    /// Stopped for another reason, like an unpaid bill.
    Suspended,
}

/// The landline a home internet line runs on (WE Ardy), when the internet's account can see
/// it. The internet stops when the landline does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Landline {
    pub state: LandlineState,
    #[serde(default)]
    pub package: Option<String>,
    #[serde(default)]
    pub package_ar: Option<String>,
    /// When its package renews, or was to.
    #[serde(default)]
    pub renews_at: Option<DateTime<Utc>>,
    /// What renewing it takes, once it has ended.
    #[serde(default)]
    pub recharge: Option<Recharge>,
}

impl Landline {
    pub fn package_in(&self, lang: Lang) -> Option<&str> {
        self.package_ar.as_deref().filter(|_| lang == Lang::Ar).or(self.package.as_deref())
    }
}

/// Rounded to piastres, and never below nothing.
fn piastres(egp: f64) -> f64 {
    (egp.max(0.0) * 100.0).round() / 100.0
}

/// The unit the carrier uses for a bucket. Amounts stay in it, so "992 MB" doesn't turn
/// into "1.0 GB".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Gb,
    Mb,
    Minutes,
    Sms,
    Flex,
    Units,
    Egp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BundleKind {
    Data,
    Addon,
    Minutes,
    Social,
    Flex,
    Sms,
    Other,
}

/// Vodafone can renew a Flex bundle on credit ("borrowed"). It works until a settle-by
/// date, then it's frozen until paid. The next recharge pays it first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BundleState {
    #[default]
    Active,
    /// Renewed on credit, usable until [`Bundle::settle_by`].
    Borrowed,
    /// Not paid in time; unusable until it is.
    Frozen,
    /// Not running yet: an Orange recharge-and-renew bundle waits for the next recharge.
    Inactive,
}

/// One quota bucket: internet, an add-on, minutes, flexes...
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bundle {
    /// Stable id, so alert settings survive refreshes.
    pub key: String,
    pub kind: BundleKind,
    pub name: String,
    /// Arabic name, if the carrier has one.
    #[serde(default)]
    pub name_ar: Option<String>,
    pub unit: Unit,
    pub total: f64,
    pub remaining: f64,
    #[serde(default)]
    pub starts_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub state: BundleState,
    /// For a borrowed bundle: when it freezes unless paid.
    #[serde(default)]
    pub settle_by: Option<DateTime<Utc>>,
    /// With related bundles consolidated ([`Usage::consolidated`]), what this one is made of:
    /// itself first, then what adds to it. Empty otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
}

/// One of the bundles a consolidated one is made of, in its unit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub key: String,
    pub kind: BundleKind,
    pub name: String,
    #[serde(default)]
    pub name_ar: Option<String>,
    pub total: f64,
    pub remaining: f64,
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
}

impl Part {
    pub fn name_in(&self, lang: Lang) -> &str {
        self.name_ar.as_deref().filter(|_| lang == Lang::Ar).unwrap_or(&self.name)
    }
}

/// Bundles that can be counted together: data in GB or MB, Flexes, minutes, messages. Bundles
/// for social apps, other units, and bundles that aren't running yet stay on their own.
fn family(b: &Bundle) -> Option<u8> {
    if matches!(b.kind, BundleKind::Social | BundleKind::Other) || b.state == BundleState::Inactive {
        return None;
    }
    match b.unit {
        Unit::Gb | Unit::Mb => Some(0),
        Unit::Flex => Some(1),
        Unit::Minutes => Some(2),
        Unit::Sms => Some(3),
        Unit::Units | Unit::Egp => None,
    }
}

/// An amount in `from` as `to`, for data in GB or MB.
pub fn in_unit(x: f64, from: Unit, to: Unit) -> f64 {
    match (from, to) {
        (Unit::Gb, Unit::Mb) => x * 1024.0,
        (Unit::Mb, Unit::Gb) => x / 1024.0,
        _ => x,
    }
}

impl Bundle {
    /// The Arabic name in Arabic, when there is one.
    pub fn name_in(&self, lang: Lang) -> &str {
        self.name_ar.as_deref().filter(|_| lang == Lang::Ar).unwrap_or(&self.name)
    }

    pub fn used(&self) -> f64 {
        (self.total - self.remaining).max(0.0)
    }

    /// Remaining share, 0-100.
    pub fn remaining_pct(&self) -> f64 {
        if self.total <= 0.0 {
            return 0.0;
        }
        (self.remaining / self.total * 100.0).clamp(0.0, 100.0)
    }

    /// For ranking bundles: data in MB, everything else in its own unit.
    pub fn size(&self) -> f64 {
        match self.unit {
            Unit::Gb => self.total * 1024.0,
            _ => self.total,
        }
    }
}

/// The largest bundle with something left first, then the rest by size.
pub(crate) fn order_bundles(bundles: &mut [Bundle]) {
    bundles.sort_by(|a, b| b.size().total_cmp(&a.size()));
    if let Some(pos) = bundles.iter().position(|b| b.remaining > 0.0) {
        bundles[..=pos].rotate_right(1);
    }
}

/// [`order_bundles`] for bundles that come in groups, a bundle and what adds to it: groups by
/// their size together, the largest with something left first. Each keeps its own order.
pub(crate) fn order_groups(groups: &mut [Vec<Bundle>]) {
    let size = |g: &Vec<Bundle>| g.iter().map(Bundle::size).sum::<f64>();
    groups.sort_by(|a, b| size(b).total_cmp(&size(a)));
    if let Some(pos) = groups.iter().position(|g| g.iter().any(|b| b.remaining > 0.0)) {
        groups[..=pos].rotate_right(1);
    }
}

/// Prepaid (topped up) or postpaid (billed monthly).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaymentKind {
    Prepaid,
    Postpaid,
}

/// DSL speeds, in kbit/s.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speed {
    pub down_kbps: u32,
    #[serde(default)]
    pub up_kbps: Option<u32>,
    /// Download speed after the quota runs out.
    #[serde(default)]
    pub throttled_kbps: Option<u32>,
}

/// What the carrier says about the line itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LineInfo {
    /// Rate plan, e.g. "Worry Free 14 PT" or "WE IOE VDSL Primary Prepaid".
    #[serde(default)]
    pub plan: Option<String>,
    /// Arabic plan name, if any.
    #[serde(default)]
    pub plan_ar: Option<String>,
    /// Package speed (WE home internet).
    #[serde(default)]
    pub speed: Option<Speed>,
    #[serde(default)]
    pub payment: Option<PaymentKind>,
    /// Line status in the carrier's words, e.g. "Active".
    #[serde(default)]
    pub status: Option<String>,
    /// The number on file with the carrier.
    #[serde(default)]
    pub number: Option<String>,
    #[serde(default)]
    pub since: Option<DateTime<Utc>>,
    /// When a prepaid line expires unless it's recharged (Orange).
    #[serde(default)]
    pub valid_until: Option<DateTime<Utc>>,
}

impl LineInfo {
    pub fn plan_in(&self, lang: Lang) -> Option<&str> {
        self.plan_ar.as_deref().filter(|_| lang == Lang::Ar).or(self.plan.as_deref())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Payment {
    pub at: DateTime<Utc>,
    pub amount_egp: f64,
    /// e.g. "Card •••• 0485" or "Cash".
    #[serde(default)]
    pub method: Option<String>,
    /// `method` in Arabic, when the carrier names it in both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method_ar: Option<String>,
    /// Where it was paid, e.g. "My WE app" or "Point of sale" (WE).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_ar: Option<String>,
    #[serde(default)]
    pub reference: Option<String>,
    /// Balance after the payment, if the carrier says.
    #[serde(default)]
    pub balance_after: Option<f64>,
}

impl Payment {
    pub fn method_in(&self, lang: Lang) -> Option<&str> {
        self.method_ar.as_deref().filter(|_| lang == Lang::Ar).or(self.method.as_deref())
    }

    pub fn channel_in(&self, lang: Lang) -> Option<&str> {
        self.channel_ar.as_deref().filter(|_| lang == Lang::Ar).or(self.channel.as_deref())
    }
}

/// One line's account, as read from the carrier.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub owner_name: Option<String>,
    pub package_name: Option<String>,
    /// Arabic package name, if any.
    #[serde(default)]
    pub package_name_ar: Option<String>,
    #[serde(default)]
    pub balance_egp: Option<f64>,
    /// Money owed, e.g. for a borrowed bundle, with its VAT, as the carrier states it. The next
    /// recharge pays it first.
    #[serde(default)]
    pub owed_egp: Option<f64>,
    /// What the package costs each time it renews, without taxes, when the carrier says.
    #[serde(default)]
    pub renewal_egp: Option<f64>,
    /// The same with taxes, paid by a recharge from an empty balance, when the carrier says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub renewal_taxed_egp: Option<f64>,
    /// What else the line pays from its balance, besides the package.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fees: Vec<Fee>,
    /// The landline a home internet line runs on, when its account can see it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landline: Option<Landline>,
    /// In display order: the first is the main quota.
    pub bundles: Vec<Bundle>,
    pub subscribed_at: Option<DateTime<Utc>>,
    pub renews_at: Option<DateTime<Utc>>,
    pub fetched_at: DateTime<Utc>,
    #[serde(default)]
    pub info: LineInfo,
    /// Newest first. `None` if the history couldn't be read.
    #[serde(default)]
    pub payments: Option<Vec<Payment>>,
    /// What the line used on calls and messages, where the carrier counts it (Vodafone).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consumption: Option<Consumption>,
}

/// What a line used on calls and messages so far, as Vodafone's consumption page counts it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Consumption {
    /// Minutes on calls, to every network.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calls: Option<f64>,
    /// The minutes to the carrier's own numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calls_onnet: Option<f64>,
    /// What calls took from the balance, VAT included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calls_egp: Option<f64>,
    /// Messages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sms: Option<f64>,
}

impl Usage {
    pub fn package_in(&self, lang: Lang) -> Option<&str> {
        self.package_name_ar.as_deref().filter(|_| lang == Lang::Ar).or(self.package_name.as_deref())
    }

    /// Default main quota: the largest bundle with something left.
    pub fn main(&self) -> Option<&Bundle> {
        self.bundles.first()
    }

    pub fn extras(&self) -> &[Bundle] {
        self.bundles.get(1..).unwrap_or(&[])
    }

    /// The main quota, preferring the user's pick while it exists.
    pub fn main_for(&self, preferred: Option<&str>) -> Option<&Bundle> {
        preferred.and_then(|key| self.bundle(key)).or_else(|| self.main())
    }

    /// The bundle with this key, or the consolidated one it's part of.
    pub fn bundle(&self, key: &str) -> Option<&Bundle> {
        self.bundles.iter().find(|b| b.key == key).or_else(|| self.bundles.iter().find(|b| b.parts.iter().any(|p| p.key == key)))
    }

    /// Related bundles as one: an add-on, a rollover or a gift joins the bundle of the same
    /// kind of unit ([`family`]) and state that it adds to, which then counts them all in its
    /// unit and lists them in [`Bundle::parts`]. The first non-add-on of a kind leads; the
    /// bundles keep their order otherwise. `None` when nothing joins anything.
    pub fn consolidated(&self) -> Option<Usage> {
        let mut shown: Vec<Bundle> = Vec::new();
        let mut merged = false;
        // Where each kind's bundles go, by its first bundle's position.
        let mut groups: Vec<(Option<u8>, BundleState, Vec<&Bundle>)> = Vec::new();
        for b in &self.bundles {
            match family(b).and_then(|f| groups.iter_mut().find(|(g, state, _)| *g == Some(f) && *state == b.state)) {
                Some((_, _, members)) => {
                    members.push(b);
                    merged = true;
                }
                None => groups.push((family(b), b.state, vec![b])),
            }
        }
        if !merged {
            return None;
        }
        for (_, _, members) in groups {
            if members.len() == 1 {
                shown.push(members[0].clone());
                continue;
            }
            let lead = members.iter().position(|b| b.kind != BundleKind::Addon).unwrap_or(0);
            let mut ordered = members.clone();
            let lead = ordered.remove(lead);
            ordered.insert(0, lead);
            let mut one = lead.clone();
            one.total = 0.0;
            one.remaining = 0.0;
            one.parts = ordered
                .iter()
                .map(|b| Part {
                    key: b.key.clone(),
                    kind: b.kind,
                    name: b.name.clone(),
                    name_ar: b.name_ar.clone(),
                    total: in_unit(b.total, b.unit, lead.unit),
                    remaining: in_unit(b.remaining, b.unit, lead.unit),
                    expires_at: b.expires_at,
                })
                .collect();
            one.total = one.parts.iter().map(|p| p.total).sum();
            one.remaining = one.parts.iter().map(|p| p.remaining).sum();
            shown.push(one);
        }
        Some(Usage { bundles: shown, ..self.clone() })
    }

    /// All bundles, main quota first.
    pub fn ordered(&self, preferred: Option<&str>) -> Vec<&Bundle> {
        let main = self.main_for(preferred);
        main.into_iter()
            .chain(self.bundles.iter().filter(|b| main.is_none_or(|m| !std::ptr::eq(*b, m))))
            .collect()
    }

    /// What's owed, if anything: as the carrier states it, with its VAT, or without it, the
    /// way prices are.
    pub fn owed(&self, with_taxes: bool) -> Option<f64> {
        self.owed_egp.filter(|o| *o > 0.0).map(|o| if with_taxes { o } else { crate::format::without_vat(o) })
    }

    /// The landline under this home internet line, when it has stopped: the internet won't
    /// work until it's back.
    pub fn landline_stopped(&self) -> Option<&Landline> {
        self.landline.as_ref().filter(|l| l.state != LandlineState::Active)
    }

    /// What this `line` needs recharging by for the package to renew: anything owed, then the
    /// price and the line's other payments beyond the balance. The balance already had its
    /// taxes taken, so each pound in it saves [`LineType::paid_per_pound`] at the counter.
    /// `None` when the price isn't known, and for postpaid lines, which are billed instead.
    pub fn recharge(&self, line: LineType) -> Option<Recharge> {
        if self.info.payment == Some(PaymentKind::Postpaid) {
            return None;
        }
        let price = self.renewal_egp.filter(|p| *p > 0.0)?;
        let balance = self.balance_egp.unwrap_or(0.0);
        let rate = line.paid_per_pound();
        let taxed = self.renewal_taxed_egp.filter(|t| *t >= price).unwrap_or(price * rate);
        let fees: f64 = self.fees.iter().map(|f| f.egp).sum();
        let (needed, pay) = (piastres(price + fees + self.owed(false).unwrap_or(0.0) - balance), piastres(taxed + (fees + self.owed(true).unwrap_or(0.0) - balance) * rate));
        Some(Recharge { balance: needed, pay, fees_balance: piastres(fees).min(needed), fees_pay: piastres(fees * rate).min(pay) })
    }

    /// Start of the billing cycle, or a month before renewal if the carrier doesn't say.
    pub fn cycle_start(&self) -> Option<DateTime<Utc>> {
        self.subscribed_at
            .or_else(|| self.renews_at.and_then(|r| r.checked_sub_months(Months::new(1))))
    }
}

/// Lowercase ASCII alphanumerics, for keys.
pub(crate) fn slug(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// Gives each bundle a unique key from its name (or kind), so alerts survive the carrier
/// reordering bundles.
pub(crate) fn assign_keys(bundles: &mut [Bundle]) {
    let mut seen = std::collections::HashMap::<String, usize>::new();
    for b in bundles.iter_mut() {
        let name = slug(&b.name);
        let base = if name.is_empty() { format!("{:?}", b.kind).to_lowercase() } else { name };
        let n = seen.entry(base.clone()).or_insert(0);
        *n += 1;
        b.key = if *n == 1 { base } else { format!("{base}#{n}") };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_is_stable() {
        assert_eq!(slug("Super 140 GB!"), "super-140-gb");
        assert_eq!(slug("  إنترنت "), "");
    }

    fn bundle(name: &str, unit: Unit, total: f64, remaining: f64) -> Bundle {
        Bundle { key: slug(name), kind: BundleKind::Other, name: name.into(), name_ar: None, unit, total, remaining, starts_at: None, expires_at: None, state: BundleState::Active, settle_by: None, parts: Vec::new() }
    }

    fn usage_of(bundles: Vec<Bundle>) -> Usage {
        Usage {
            owner_name: None,
            package_name: None,
            package_name_ar: None,
            balance_egp: None,
            owed_egp: None,
            renewal_egp: None,
            renewal_taxed_egp: None,
            fees: Vec::new(),
            landline: None,
            bundles,
            subscribed_at: None,
            renews_at: None,
            fetched_at: Utc::now(),
            info: LineInfo::default(),
            payments: None,
            consumption: None,
        }
    }

    #[test]
    fn related_bundles_consolidate_under_the_bundle_they_add_to() {
        let of = |name, kind, unit, total, remaining| Bundle { kind, ..bundle(name, unit, total, remaining) };
        let usage = usage_of(vec![
            of("Giga Tank - 400 GB", BundleKind::Addon, Unit::Gb, 400.0, 350.0),
            of("Super 140", BundleKind::Data, Unit::Gb, 140.0, 20.0),
            of("Topup", BundleKind::Addon, Unit::Mb, 5120.0, 1024.0),
            of("Minutes", BundleKind::Minutes, Unit::Minutes, 500.0, 100.0),
            of("WhatsApp", BundleKind::Social, Unit::Gb, 5.0, 4.0),
        ]);
        let shown = usage.consolidated().unwrap();
        // The internet bundle leads its add-ons, even one listed first, and counts them in GB.
        let main = &shown.bundles[0];
        assert_eq!((main.key.as_str(), main.kind, main.total, main.remaining), ("super-140", BundleKind::Data, 545.0, 371.0));
        let parts: Vec<_> = main.parts.iter().map(|p| (p.key.as_str(), p.total, p.remaining)).collect();
        assert_eq!(parts, [("super-140", 140.0, 20.0), ("giga-tank-400-gb", 400.0, 350.0), ("topup", 5.0, 1.0)]);
        // Minutes are another kind, and bundles for social apps stay on their own.
        assert_eq!(shown.bundles.iter().map(|b| b.key.as_str()).collect::<Vec<_>>(), ["super-140", "minutes", "whatsapp"]);
        assert!(shown.bundles[1].parts.is_empty());
        // A part's key finds the bundle it joined, so cards and a picked main quota still work.
        assert_eq!(shown.bundle("topup").map(|b| b.key.as_str()), Some("super-140"));
        assert_eq!(shown.main_for(Some("giga-tank-400-gb")).map(|b| b.key.as_str()), Some("super-140"));

        // A frozen gift doesn't join a bundle in use, and nothing else joins: nothing to do.
        let frozen = usage_of(vec![
            of("Flex 100", BundleKind::Flex, Unit::Flex, 5000.0, 3000.0),
            Bundle { state: BundleState::Frozen, ..of("Gift Flexes", BundleKind::Addon, Unit::Flex, 500.0, 500.0) },
            of("Fakka 19 LE", BundleKind::Other, Unit::Units, 425.0, 120.0),
        ]);
        assert!(frozen.consolidated().is_none());
    }

    #[test]
    fn largest_bundle_with_something_left_comes_first() {
        let mut v = vec![
            bundle("minutes", Unit::Minutes, 500.0, 120.0),
            bundle("used up", Unit::Gb, 140.0, 0.0),
            bundle("data", Unit::Mb, 4748.0, 992.0),
            bundle("social", Unit::Gb, 1.0, 0.5),
        ];
        order_bundles(&mut v);
        // 140 GB is the largest but empty, so 4748 MB leads; the rest stay largest first.
        let names: Vec<_> = v.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["data", "used up", "social", "minutes"]);

        let mut all_empty = vec![bundle("a", Unit::Gb, 1.0, 0.0), bundle("b", Unit::Gb, 2.0, 0.0)];
        order_bundles(&mut all_empty);
        assert_eq!(all_empty[0].name, "b");
    }

    #[test]
    fn user_can_pick_the_main_bundle() {
        let usage = Usage {
            owner_name: None,
            package_name: None,
            package_name_ar: None,
            balance_egp: None,
            owed_egp: None,
            renewal_egp: None,
            renewal_taxed_egp: None,
            fees: Vec::new(),
            landline: None,
            bundles: vec![bundle("data", Unit::Mb, 4748.0, 992.0), bundle("minutes", Unit::Minutes, 500.0, 120.0)],
            subscribed_at: None,
            renews_at: None,
            fetched_at: Utc::now(),
            info: LineInfo::default(),
            payments: None,
            consumption: None,
        };
        assert_eq!(usage.main_for(None).unwrap().name, "data");
        assert_eq!(usage.main_for(Some("minutes")).unwrap().name, "minutes");
        assert_eq!(usage.main_for(Some("gone")).unwrap().name, "data");
        let order: Vec<_> = usage.ordered(Some("minutes")).iter().map(|b| b.name.as_str()).collect();
        assert_eq!(order, ["minutes", "data"]);
    }

    #[test]
    fn the_recharge_pays_what_is_owed_then_tops_up_to_the_price() {
        let usage = |price: Option<f64>, balance: Option<f64>, owed: Option<f64>, payment: Option<PaymentKind>| Usage {
            owner_name: None,
            package_name: None,
            package_name_ar: None,
            balance_egp: balance,
            owed_egp: owed,
            renewal_egp: price,
            renewal_taxed_egp: None,
            fees: Vec::new(),
            landline: None,
            bundles: Vec::new(),
            subscribed_at: None,
            renews_at: None,
            fetched_at: Utc::now(),
            info: LineInfo { payment, ..LineInfo::default() },
            payments: None,
            consumption: None,
        };
        let on = |u: Usage, line: LineType| u.recharge(line).map(|r| (r.balance, r.pay));
        // Home internet: 14% VAT on top.
        assert_eq!(on(usage(Some(395.0), Some(120.3), None, Some(PaymentKind::Prepaid)), LineType::Landline), Some((274.7, 313.16)));
        // Mobile: 70 of every 100 reach the balance, so a 120 bundle takes 171.43, and the
        // 12.07 already there saves 17.24 of it.
        assert_eq!(on(usage(Some(120.0), Some(0.0), None, None), LineType::Mobile), Some((120.0, 171.43)));
        assert_eq!(on(usage(Some(120.0), Some(12.07), None, None), LineType::Mobile), Some((107.93, 154.19)));
        // A borrowed bundle's debt goes first: without its VAT like the price, or what the
        // recharge really has to cover.
        let borrowed = usage(Some(70.0), Some(0.0), Some(79.8), None);
        assert_eq!((borrowed.owed(false), borrowed.owed(true)), (Some(70.0), Some(79.8)));
        assert_eq!(on(borrowed, LineType::Mobile), Some((140.0, 214.0)));
        assert_eq!(on(usage(Some(98.0), Some(120.0), None, None), LineType::Mobile), Some((0.0, 0.0)));
        // No balance to speak of: the whole price.
        assert_eq!(on(usage(Some(660.0), None, None, None), LineType::Landline), Some((660.0, 752.4)));
        assert_eq!(on(usage(None, Some(10.0), None, None), LineType::Mobile), None);
        assert_eq!(on(usage(Some(40.0), Some(0.0), None, Some(PaymentKind::Postpaid)), LineType::Voice), None, "billed, not recharged");
        // The carrier's own price with taxes, when it says.
        let mut ardy = usage(Some(80.0), Some(10.0), None, None);
        ardy.renewal_taxed_egp = Some(94.4);
        assert_eq!(on(ardy, LineType::Voice), Some((70.0, 83.0)));
    }

    #[test]
    fn other_payments_add_to_the_recharge_and_stay_apart_from_the_package() {
        let router = Fee { name: "PREMIUM Router".into(), name_ar: Some("راوتر PREMIUM".into()), egp: 10.0, due_at: None };
        let usage = |balance: f64| Usage { balance_egp: Some(balance), renewal_egp: Some(395.0), fees: vec![router.clone()], ..usage_of(Vec::new()) };
        let r = usage(0.0).recharge(LineType::Landline).unwrap();
        assert_eq!((r.balance, r.pay), (405.0, 461.7));
        assert_eq!((r.split(false), r.split(true)), ((395.0, Some(10.0)), (450.3, Some(11.4))));
        // The balance goes to the package first.
        let r = usage(8.77).recharge(LineType::Landline).unwrap();
        assert_eq!(r.split(false), (386.23, Some(10.0)));
        // What's left to pay is only the router's, or nothing.
        let r = usage(398.0).recharge(LineType::Landline).unwrap();
        assert_eq!((r.balance, r.split(false), r.split(true)), (7.0, (7.0, None), (7.98, None)));
        let r = usage(500.0).recharge(LineType::Landline).unwrap();
        assert_eq!((r.split(false), r.split(true)), ((0.0, None), (0.0, None)));
        assert_eq!((router.amount(LineType::Landline, false), router.amount(LineType::Landline, true)), (10.0, 11.4));
        assert_eq!((router.name_in(Lang::En), router.name_in(Lang::Ar)), ("PREMIUM Router", "راوتر PREMIUM"));
    }

    #[test]
    fn usage_without_the_newer_fields_still_reads() {
        // Kept by a Klue from before other payments and landlines were read.
        let mut v = serde_json::to_value(usage_of(Vec::new())).unwrap();
        assert!(v.get("fees").is_none() && v.get("landline").is_none(), "nothing extra is written without them");
        v.as_object_mut().unwrap().remove("renewal_egp");
        let old: Usage = serde_json::from_value(v).unwrap();
        assert_eq!((old.fees.len(), old.landline.is_none()), (0, true));
    }

    #[test]
    fn only_a_stopped_landline_stops_the_internet() {
        let with = |state| Usage { landline: Some(Landline { state, package: None, package_ar: None, renews_at: None, recharge: None }), ..usage_of(Vec::new()) };
        assert!(usage_of(Vec::new()).landline_stopped().is_none());
        assert!(with(LandlineState::Active).landline_stopped().is_none());
        assert!(with(LandlineState::Ended).landline_stopped().is_some());
        assert!(with(LandlineState::Suspended).landline_stopped().is_some());
    }

    #[test]
    fn keys_are_unique() {
        let b = |name: &str| Bundle {
            key: String::new(),
            kind: BundleKind::Addon,
            name: name.into(),
            name_ar: None,
            unit: Unit::Gb,
            total: 1.0,
            remaining: 1.0,
            starts_at: None,
            expires_at: None,
            state: BundleState::Active,
            settle_by: None,
            parts: Vec::new(),
        };
        let mut v = vec![b("Extra 25 GB"), b("Extra 25 GB"), b("سوشيال")];
        assign_keys(&mut v);
        assert_eq!(v[0].key, "extra-25-gb");
        assert_eq!(v[1].key, "extra-25-gb#2");
        assert_eq!(v[2].key, "addon");
    }
}
