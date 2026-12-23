//! WE (Telecom Egypt), through the my.te.eg self-care API.
//!
//! Sign-in is `GenerateCaptcha` (a token, plus an image once WE wants a human) and then
//! `userAuthenticate`, with the home internet's landline number. After that: `queryBalance`,
//! `getSubscribedOfferings`, `queryFreeUnit`, and when they work, `queryRechargeLogCz` and
//! `querySubscribers`.
//!
//! The same account holds its other lines: `getAssociatedLines` lists them (home internet,
//! landlines for calls, WE Mobile), and `switchAccount` moves to one and answers with a token
//! for reading it. A sign-in is kept for [`KEEP_FOR`], so reading the other lines, or lines
//! refreshed around the same time, doesn't sign in and solve a captcha again.
//!
//! Home internet runs on a landline and stops with it. When the account can see that landline
//! (WE Ardy on the same number), reading the internet checks it too.
//!
//! WE's edge drops clients that don't look like a browser, hence Chrome's TLS fingerprint.
//! The web app on my.te.eg signs its requests; api-my.te.eg still takes unsigned ones.

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use chrono::Utc;
use serde_json::{Value, json};
use wreq::header::{ACCEPT, ACCEPT_LANGUAGE, HeaderMap, HeaderName, HeaderValue, ORIGIN, REFERER};

use super::FetchContext;
use crate::{
    Bundle, BundleKind, BundleState, FetchError, LineType, Unit, Usage,
    model::{Fee, Landline, LandlineState, LineInfo, Payment, PaymentKind, Speed, order_bundles},
    captcha::{clean_code, decode_data_uri},
    format::{self, tidy_name},
    http,
    json::{self as j},
    model::assign_keys,
};

const PORTAL: &str = "https://my.te.eg/";
const SITE: &str = "https://my.te.eg";
const API: &str = "https://api-my.te.eg/echannel/service/besapp/base/rest/busiservice";
const CAPTCHA_URL: &str = "https://captcha.te.eg/api/Captcha/GenerateCaptcha";

/// Extra captchas to try when the solver isn't sure. Fetching one is free; a wrong code
/// costs a sign-in attempt.
pub const CAPTCHA_REROLLS: usize = 8;
/// Delay between rerolls.
const REROLL_PAUSE: Duration = Duration::from_millis(600);

/// How long WE blocks captchas, or sign-ins after too many wrong ones.
pub const BLOCK_BACKOFF: Duration = Duration::from_secs(3700);
/// How long a sign-in is used for more reads.
pub const KEEP_FOR: Duration = Duration::from_secs(10 * 60);

/// Signed-in accounts by their landline number, in memory only.
static KEPT: Mutex<BTreeMap<String, Arc<Kept>>> = Mutex::new(BTreeMap::new());

#[derive(Debug, Clone)]
pub struct CaptchaChallenge {
    pub token: String,
    /// JPEG bytes, when WE wants the code typed.
    pub image: Option<Vec<u8>>,
    pub status: Option<String>,
}

impl CaptchaChallenge {
    pub fn needs_code(&self) -> bool {
        self.image.is_some()
    }
}

/// A signed-in session.
pub struct Authenticated {
    csrf_token: String,
    /// Sent as `u-token` when listing and switching lines.
    utoken: Option<String>,
    subscriber_id: String,
    account_id: String,
    pub owner_name: Option<String>,
    payment: Option<PaymentKind>,
    status: Option<String>,
}

/// Another line on the account, after switching to it.
struct Switched {
    headers: HeaderMap,
    subscriber: Value,
    subscriber_id: String,
    account_id: Option<String>,
}

/// One sign-in, with its own cookie jar.
pub struct WeSession {
    client: wreq::Client,
    number: String,
    /// `FBB` + the number without its leading zero, e.g. `FBB223584417`.
    fbb_id: String,
}

impl WeSession {
    pub fn new(number: &str) -> Result<Self, FetchError> {
        let number = crate::format::normalize(number, LineType::Landline)?;
        let fbb_id = format!("FBB{}", &number[1..]);
        Ok(Self { client: http::browser_client(crate::Carrier::We)?, number, fbb_id })
    }

    /// Seeds cookies like the website does. Errors don't matter here.
    pub async fn warm_up(&self) {
        if let Err(e) = self.client.get(PORTAL).send().await {
            tracing::debug!("WE portal seed failed: {e}");
        }
        let url = format!("{API}/v1/common/querySysParams");
        if let Err(e) = self.client.post(url).headers(api_headers(None, None)).json(&json!({})).send().await {
            tracing::debug!("WE querySysParams failed: {e}");
        }
    }

    pub async fn captcha(&self, ctx: &FetchContext<'_>) -> Result<CaptchaChallenge, FetchError> {
        let mut headers = cors_headers();
        headers.insert(ACCEPT_LANGUAGE, HeaderValue::from_static("en-US,en;q=0.9"));
        let resp = self
            .client
            .post(CAPTCHA_URL)
            .headers(headers)
            .json(&json!({ "merchantName": "E-Care", "serviceName": "Login", "identifier": self.number }))
            .send()
            .await?;
        let v = http::json_body(resp, "WE captcha").await?;
        ctx.dump("we-captcha", &v);

        let status = j::text(&v["status"]);
        let token = j::text(&v["token"]).unwrap_or_default();
        tracing::info!(
            status = status.as_deref().unwrap_or("-"),
            require_interaction = j::truthy(&v["requireInteraction"]),
            "WE captcha"
        );
        if status.as_deref().is_some_and(|s| s.eq_ignore_ascii_case("blocked")) || token.is_empty() {
            let until = Utc::now() + chrono::Duration::from_std(BLOCK_BACKOFF).unwrap_or_default();
            return Err(FetchError::CaptchaBlocked(until));
        }
        let image = if j::truthy(&v["requireInteraction"]) {
            v["captcha"].as_str().and_then(decode_data_uri)
        } else {
            None
        };
        Ok(CaptchaChallenge { token, image, status })
    }

    /// `code` is the captcha answer, when the challenge had an image.
    pub async fn sign_in(
        &self,
        password: &str,
        challenge: &CaptchaChallenge,
        code: Option<&str>,
        ctx: &FetchContext<'_>,
    ) -> Result<Authenticated, FetchError> {
        let mut payload = json!({
            "acctId": self.fbb_id,
            "password": password,
            "appLocale": "en-US",
            "isSelfcare": "Y",
            "isMobile": "N",
            "imgCacheKey": challenge.token,
        });
        if let Some(code) = code {
            payload["imgCode"] = Value::String(code.to_string());
        }
        let resp = self
            .client
            .post(format!("{API}/v1/auth/userAuthenticate"))
            .headers(api_headers(None, None))
            .json(&payload)
            .send()
            .await?;
        let v = http::json_body(resp, "WE sign-in").await?;
        ctx.dump("we-auth", &v);
        if !ret_ok(&v) {
            return Err(classify_auth_failure(&v, code.is_some()));
        }
        let body = &v["body"];
        let csrf_token = j::text(&body["token"]).ok_or_else(|| missing("body.token"))?;
        let utoken = j::text(&body["utoken"]).or_else(|| j::text(&body["uToken"]));
        let subscriber_id = j::text(&body["subscriber"]["subscriberId"]).ok_or_else(|| missing("body.subscriber.subscriberId"))?;
        let account_id = j::text(&body["account"]["acctId"]).ok_or_else(|| missing("body.account.acctId"))?;
        let subscriber = &body["subscriber"];
        Ok(Authenticated {
            csrf_token,
            utoken,
            subscriber_id,
            account_id,
            owner_name: owner_name(body, &self.number),
            payment: payment_kind(subscriber),
            // BES status 2 is active; other codes aren't shown.
            status: (j::text(&subscriber["status"]).as_deref() == Some("2")).then(|| "Active".to_string()),
        })
    }

    /// A POST to the API, read as JSON.
    async fn post(&self, headers: &HeaderMap, path: &str, body: Value, what: &str) -> Result<Value, FetchError> {
        let resp = self.client.post(format!("{API}/{path}")).headers(headers.clone()).json(&body).send().await?;
        http::json_body(resp, what).await
    }

    /// The signed-in home internet line.
    pub async fn read_usage(&self, auth: &Authenticated, ctx: &FetchContext<'_>) -> Result<Usage, FetchError> {
        let headers = api_headers(Some(&auth.csrf_token), None);
        let balance_egp = self.balance(&headers, &auth.account_id, ctx).await;

        let offers = self.post(&headers, "cz/v1/auth/getSubscribedOfferings", json!({ "msisdn": self.fbb_id, "numberServiceType": "FBB" }), "WE offerings").await?;
        ctx.dump("we-offerings", &offers);
        if !ret_ok(&offers) {
            return Err(carrier_error(&offers, "offerings"));
        }
        let package = main_offering(&offers).ok_or_else(|| missing("offeringList[].mainOfferingId"))?;

        let body = json!({ "subscriberId": auth.subscriber_id, "mainOfferId": package.id });
        let units = self.post(&headers, "cz/cbs/bb/queryFreeUnit", body, "WE quota").await?;
        ctx.dump("we-free-units", &units);
        if !ret_ok(&units) {
            return Err(carrier_error(&units, "quota"));
        }
        let mut usage = build_usage(&units, Some(&package), balance_egp, auth.owner_name.clone())?;
        set_prices(&mut usage, LineType::Landline, &offers);

        // Optional extras.
        let (plan, since) = self.subscriber_plan(&headers, &auth.subscriber_id, ctx).await.unwrap_or_default();
        usage.info = LineInfo { plan, plan_ar: None, speed: package.speed, payment: auth.payment, status: auth.status.clone(), number: None, since, valid_until: None };
        usage.payments = self.recharges(&headers, &auth.subscriber_id, ctx).await;
        Ok(usage)
    }

    /// The prepaid balance; optional.
    async fn balance(&self, headers: &HeaderMap, account_id: &str, ctx: &FetchContext<'_>) -> Option<f64> {
        match self.post(headers, "cbs/ar/queryBalance", json!({ "acctId": account_id }), "WE balance").await {
            Ok(v) => {
                ctx.dump("we-balance", &v);
                ret_ok(&v).then(|| j::num(&v["body"]["balanceInfo"][0]["totalAmount"])).flatten().map(egp)
            }
            Err(e) => {
                tracing::debug!("WE balance unavailable: {e}");
                None
            }
        }
    }

    /// The line's product ("WE IOE VDSL Primary Prepaid", "WE Ardy prepaid FTTH - Quarterly")
    /// and activation date.
    async fn subscriber_plan(
        &self,
        headers: &HeaderMap,
        subscriber_id: &str,
        ctx: &FetchContext<'_>,
    ) -> Option<(Option<String>, Option<chrono::DateTime<Utc>>)> {
        let body = json!({ "subscriberId": subscriber_id, "startNum": 0, "pageSize": 10 });
        let v = self.post(headers, "cz/v1/customer/querySubscribers", body, "WE subscribers").await.ok()?;
        ctx.dump("we-subscribers", &v);
        let list = v["body"]["subscriberList"].as_array()?;
        let line = list.iter().find(|s| j::text(&s["subscriberId"]).as_deref() == Some(subscriber_id)).or(list.first())?;
        Some((j::text(&line["primaryOfferingName"]), j::epoch_ms(&line["activeDate"])))
    }

    /// Recharges in the last 90 days (30 if WE refuses 90).
    async fn recharges(&self, headers: &HeaderMap, subscriber_id: &str, ctx: &FetchContext<'_>) -> Option<Vec<Payment>> {
        let now = Utc::now().timestamp_millis();
        for days in [90i64, 30] {
            let body = json!({
                "subscriberId": subscriber_id,
                "startTime": now - days * 86_400_000,
                "endTime": now,
                "startNum": 0,
                "pageSize": 20,
                "channelIds": RECHARGE_CHANNELS,
            });
            let v = self.post(headers, "cbs/ar/queryRechargeLogCz", body, "WE recharges").await.ok()?;
            ctx.dump("we-recharges", &v);
            if let Some(list) = parse_recharges(&v) {
                return Some(list);
            }
        }
        None
    }

    /// The lines on the signed-in account, its own home internet among them.
    async fn associated_lines(&self, auth: &Authenticated, ctx: &FetchContext<'_>) -> Result<Vec<AssociatedLine>, FetchError> {
        let headers = api_headers(Some(&auth.csrf_token), auth.utoken.as_deref());
        let body = json!({ "subscriberId": auth.subscriber_id, "serviceNumber": self.fbb_id });
        let v = self.post(&headers, "v1/account/getAssociatedLines", body, "WE lines").await?;
        ctx.dump("we-lines", &v);
        if !ret_ok(&v) {
            return Err(carrier_error(&v, "lines"));
        }
        Ok(parse_associated_lines(&v))
    }

    /// Switches to `line`. The answer has a token for that line; the sign-in's own token stays
    /// for switching and listing lines.
    async fn switch_to(&self, auth: &Authenticated, line: &AssociatedLine, ctx: &FetchContext<'_>) -> Result<Switched, FetchError> {
        let headers = api_headers(Some(&auth.csrf_token), auth.utoken.as_deref());
        let body = json!({ "subsId": auth.subscriber_id, "servNumber": line.serv_number, "channel": "702" });
        let mut v = self.post(&headers, "v1/account/switchAccount", body, "WE switch").await?;
        ctx.dump("we-switch", &v);
        if !ret_ok(&v) {
            return Err(carrier_error(&v, "switch"));
        }
        let switched = &mut v["body"];
        let token = j::text(&switched["token"]).ok_or_else(|| missing("switchAccount body.token"))?;
        let subscriber = switched["subscriber"].take();
        Ok(Switched {
            headers: api_headers(Some(&token), None),
            subscriber_id: j::text(&subscriber["subscriberId"]).unwrap_or_else(|| line.subscriber_id.clone()),
            account_id: j::text(&switched["account"]["acctId"]),
            subscriber,
        })
    }

    /// What a line that was switched to is subscribed to.
    async fn offerings(&self, headers: &HeaderMap, line: &AssociatedLine, ctx: &FetchContext<'_>) -> Result<Value, FetchError> {
        let service = match line.line {
            LineType::Voice => "FV",
            LineType::Mobile => "mobile",
            LineType::Landline => "FBB",
        };
        let body = json!({ "msisdn": line.serv_number, "numberServiceType": service, "groupId": "" });
        let offers = self.post(headers, "cz/v1/auth/getSubscribedOfferings", body, "WE offerings").await?;
        ctx.dump("we-offerings", &offers);
        Ok(offers)
    }

    /// Whether the landline at `line` works, and what it takes to bring it back when it doesn't.
    async fn read_landline(&self, auth: &Authenticated, line: &AssociatedLine, ctx: &FetchContext<'_>) -> Result<Landline, FetchError> {
        let switched = self.switch_to(auth, line, ctx).await?;
        let offers = self.offerings(&switched.headers, line, ctx).await?;
        if !ret_ok(&offers) {
            return Err(carrier_error(&offers, "offerings"));
        }
        let mut landline = parse_landline(&switched.subscriber, &offers, Utc::now());
        if landline.state == LandlineState::Ended {
            let balance = match &switched.account_id {
                Some(account_id) => self.balance(&switched.headers, account_id, ctx).await,
                None => None,
            };
            let mut usage = line_usage(line.line, &Value::Null, None, balance, None);
            set_prices(&mut usage, line.line, &offers);
            landline.recharge = usage.recharge(line.line);
        }
        Ok(landline)
    }

    /// Switches to `line` and reads it.
    async fn read_switched(&self, auth: &Authenticated, line: &AssociatedLine, ctx: &FetchContext<'_>) -> Result<Usage, FetchError> {
        let Switched { headers, subscriber, subscriber_id, account_id } = self.switch_to(auth, line, ctx).await?;
        let balance_egp = match &account_id {
            Some(account_id) => self.balance(&headers, account_id, ctx).await,
            None => None,
        };
        let offers = self.offerings(&headers, line, ctx).await?;
        let main = if ret_ok(&offers) { main_offering(&offers) } else { None };

        let mut body = json!({ "subscriberId": subscriber_id, "needQueryPoint": true });
        if let Some(main) = &main {
            body["mainOfferId"] = Value::String(main.id.clone());
        }
        let units = self.post(&headers, "cz/cbs/bb/queryFreeUnit", body, "WE units").await?;
        ctx.dump("we-free-units", &units);
        if !ret_ok(&units) {
            return Err(carrier_error(&units, "units"));
        }
        let mut usage = line_usage(line.line, &units, main.as_ref(), balance_egp, auth.owner_name.clone());
        if ret_ok(&offers) {
            set_prices(&mut usage, line.line, &offers);
        }

        let (product, since) = self.subscriber_plan(&headers, &subscriber_id, ctx).await.unwrap_or_default();
        // A mobile line's main offering is its tariff ("12 PT"); a landline's product names it.
        let (plan, plan_ar) = match line.line {
            LineType::Mobile => (main.as_ref().and_then(|m| m.name.clone()).or(product), main.as_ref().and_then(|m| m.name_ar.clone())),
            _ => (product, None),
        };
        usage.info = LineInfo {
            plan,
            plan_ar,
            speed: None,
            payment: payment_kind(&subscriber),
            status: (j::text(&subscriber["status"]).as_deref() == Some("2")).then(|| "Active".to_string()),
            number: Some(line.number.clone()),
            since,
            valid_until: None,
        };
        usage.payments = self.recharges(&headers, &subscriber_id, ctx).await;
        Ok(usage)
    }

    /// Back to the signed-in line after reading another one. WE answers with an empty body.
    async fn switch_back(&self, auth: &Authenticated, ctx: &FetchContext<'_>) {
        let headers = api_headers(Some(&auth.csrf_token), auth.utoken.as_deref());
        let body = json!({ "subsId": auth.subscriber_id, "servNumber": self.fbb_id, "channel": "702" });
        match self.post(&headers, "v1/account/switchAccount", body, "WE switch back").await {
            Ok(v) => ctx.dump("we-switch-back", &v),
            Err(e) => tracing::debug!("WE: switching back failed: {e}"),
        }
    }
}

/// The channels the website sends to `queryRechargeLogCz`.
const RECHARGE_CHANNELS: [&str; 15] = ["A", "0", "1", "2", "3", "4", "5", "6", "7", "11", "12", "13", "601", "702", "704"];

/// A recharge's `rechargeMethod`, from WE's `CZ_TRANSACTION_TYPE` dictionary: English, Arabic.
pub fn recharge_method(code: &str) -> Option<(&'static str, &'static str)> {
    Some(match code {
        "0" => ("Voucher", "كارت شحن"),
        "1" => ("Cash", "نقدي"),
        "2" => ("EVC", "EVC"),
        "3" => ("Cash rollback", "التراجع النقدي"),
        _ => return None,
    })
}

/// Where a recharge was paid (its `channelId`), from WE's `CBS_RECHARGE_CHANNEL` dictionary:
/// English, Arabic.
pub fn recharge_channel(code: &str) -> Option<(&'static str, &'static str)> {
    Some(match code {
        "0" => ("Phone (IVR)", "الخدمات الصوتية"),
        "1" => ("USSD code", "الكود المختصر"),
        "2" => ("SMS", "الرسائل النصية"),
        "3" | "702" => ("WE website", "موقع وي"),
        "4" | "601" => ("Point of sale", "نقاط البيع"),
        "5" | "7" => ("System", "النظام"),
        "6" => ("Auto payment", "الدفع التلقائي"),
        "11" => ("Online", "أونلاين"),
        "12" | "704" => ("My WE app", "تطبيق ماي وي"),
        "13" => ("Authorized dealer", "تاجر معتمد"),
        _ => return None,
    })
}

/// Amounts are in 1/10000 EGP, like `queryBalance`.
pub(crate) fn parse_recharges(v: &Value) -> Option<Vec<Payment>> {
    if !ret_ok(v) {
        return None;
    }
    let mut out: Vec<Payment> = v["body"]["rechargeList"]
        .as_array()?
        .iter()
        .filter_map(|r| {
            let code = j::text(&r["rechargeMethod"]);
            let method = code.as_deref().and_then(recharge_method);
            let channel = j::text(&r["channelId"]).as_deref().and_then(recharge_channel);
            Some(Payment {
                at: j::epoch_ms(&r["tradeTime"])?,
                amount_egp: egp(j::num(&r["rechargeAmount"])?),
                method: method.map(|m| m.0.to_string()).or(code),
                method_ar: method.map(|m| m.1.to_string()),
                channel: channel.map(|c| c.0.to_string()),
                channel_ar: channel.map(|c| c.1.to_string()),
                reference: j::text(&r["transId"]),
                balance_after: j::num(&r["newBalanceAmount"]).map(egp),
            })
        })
        .collect();
    out.sort_by_key(|p| std::cmp::Reverse(p.at));
    Some(out)
}

/// WE amounts are in 1/10000 EGP.
fn egp(amount: f64) -> f64 {
    (amount / 10_000.0 * 100.0).round() / 100.0
}

/// Reads a line through the My WE account that signs in with `sign_in` (its home internet's
/// landline number): that home internet itself, or one of the account's landlines or mobile
/// lines, `target` if given, else the first of that kind.
pub async fn fetch(line: LineType, sign_in: &str, target: Option<&str>, password: &str, ctx: &FetchContext<'_>) -> Result<Usage, FetchError> {
    let (kept, reused) = open(sign_in, password, ctx).await?;
    match kept.read(line, target, ctx).await {
        // A kept sign-in can stop working before it's dropped: sign in again, once.
        Err(e @ (FetchError::Carrier(_) | FetchError::Unexpected(_))) if reused => {
            tracing::info!("WE: the kept sign-in failed ({e}); signing in again");
            forget(sign_in);
            let (kept, _) = open(sign_in, password, ctx).await?;
            kept.read(line, target, ctx).await
        }
        other => other,
    }
}

/// The account's lines besides the `line` at `number`, read through the kept sign-in.
pub async fn other_lines(line: LineType, sign_in: &str, number: &str, password: &str, ctx: &FetchContext<'_>) -> Vec<(LineType, Usage)> {
    match open(sign_in, password, ctx).await {
        Ok((kept, _)) => kept.others(line, number, ctx).await,
        Err(e) => {
            tracing::info!("WE: no other lines read: {e}");
            Vec::new()
        }
    }
}

/// A signed-in account. Its lines are read one at a time, since a switch moves the session.
struct Kept {
    session: WeSession,
    auth: Authenticated,
    password: String,
    at: Instant,
    busy: tokio::sync::Mutex<()>,
    /// The last read switched away from the signed-in line.
    away: AtomicBool,
}

/// The kept sign-in for `sign_in`, else a new one. The flag says it was kept.
async fn open(sign_in: &str, password: &str, ctx: &FetchContext<'_>) -> Result<(Arc<Kept>, bool), FetchError> {
    let key = format::normalize(sign_in, LineType::Landline)?;
    let kept = KEPT.lock().ok().and_then(|k| k.get(&key).filter(|k| k.password == password && k.at.elapsed() < KEEP_FOR).cloned());
    if let Some(kept) = kept {
        tracing::debug!("WE: using the kept sign-in");
        return Ok((kept, true));
    }
    let session = WeSession::new(&key)?;
    session.warm_up().await;
    let first = session.captcha(ctx).await?;
    let s = &session;
    let reroll = move || async move {
        tokio::time::sleep(REROLL_PAUSE).await;
        s.captcha(ctx).await
    };
    let (challenge, code) = solve_captcha(first, reroll, ctx).await?;
    let auth = session.sign_in(password, &challenge, code.as_deref(), ctx).await?;
    let kept = Arc::new(Kept { session, auth, password: password.to_string(), at: Instant::now(), busy: tokio::sync::Mutex::new(()), away: AtomicBool::new(false) });
    if let Ok(mut all) = KEPT.lock() {
        all.retain(|_, k| k.at.elapsed() < KEEP_FOR);
        all.insert(key, kept.clone());
    }
    Ok((kept, false))
}

fn forget(sign_in: &str) {
    if let (Ok(key), Ok(mut all)) = (format::normalize(sign_in, LineType::Landline), KEPT.lock()) {
        all.remove(&key);
    }
}

impl Kept {
    async fn read(&self, line: LineType, target: Option<&str>, ctx: &FetchContext<'_>) -> Result<Usage, FetchError> {
        let _one_at_a_time = self.busy.lock().await;
        if line == LineType::Landline && target.is_none_or(|t| t == self.session.number) {
            return self.read_own(ctx).await;
        }
        let lines = self.session.associated_lines(&self.auth, ctx).await?;
        let found = lines.iter().find(|l| l.line == line && target.is_none_or(|t| l.number == t)).ok_or(FetchError::NoLine(line))?;
        self.read_line(found, ctx).await
    }

    /// Every line but the `line` at `number`.
    async fn others(&self, line: LineType, number: &str, ctx: &FetchContext<'_>) -> Vec<(LineType, Usage)> {
        let _one_at_a_time = self.busy.lock().await;
        let lines = match self.session.associated_lines(&self.auth, ctx).await {
            Ok(lines) => lines,
            Err(e) => {
                tracing::info!("WE: couldn't list the account's lines: {e}");
                return Vec::new();
            }
        };
        let mut out = Vec::new();
        for other in lines.iter().filter(|l| !(l.line == line && l.number == number)) {
            match self.read_line(other, ctx).await {
                Ok(usage) => out.push((other.line, usage)),
                Err(e) => tracing::info!("WE: couldn't read the account's {:?} line: {e}", other.line),
            }
        }
        out
    }

    async fn read_line(&self, line: &AssociatedLine, ctx: &FetchContext<'_>) -> Result<Usage, FetchError> {
        if line.subscriber_id == self.auth.subscriber_id {
            let mut usage = self.read_own(ctx).await?;
            usage.info.number = Some(line.number.clone());
            return Ok(usage);
        }
        self.away.store(true, Ordering::Relaxed);
        self.session.read_switched(&self.auth, line, ctx).await
    }

    /// The signed-in home internet, switching back to it first if a read went elsewhere.
    async fn read_own(&self, ctx: &FetchContext<'_>) -> Result<Usage, FetchError> {
        if self.away.swap(false, Ordering::Relaxed) {
            self.session.switch_back(&self.auth, ctx).await;
        }
        let mut usage = self.session.read_usage(&self.auth, ctx).await?;
        usage.landline = self.landline(ctx).await;
        Ok(usage)
    }

    /// The landline the home internet runs on, when this account can see it.
    async fn landline(&self, ctx: &FetchContext<'_>) -> Option<Landline> {
        let read = async {
            let lines = self.session.associated_lines(&self.auth, ctx).await?;
            let Some(line) = under_the_internet(&lines, &self.session.number) else { return Ok(None) };
            self.away.store(true, Ordering::Relaxed);
            self.session.read_landline(&self.auth, line, ctx).await.map(Some)
        };
        read.await.unwrap_or_else(|e: FetchError| {
            tracing::info!("WE: couldn't check the internet's landline: {e}");
            None
        })
    }
}

/// A line on the account, as `getAssociatedLines` lists it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AssociatedLine {
    pub subscriber_id: String,
    /// How WE writes it: `FBB` and the landline without its 0 for home internet, else the
    /// number without its 0.
    pub serv_number: String,
    pub line: LineType,
    /// In Klue's format, `0223584417` or `01501234567`.
    pub number: String,
}

pub(crate) fn parse_associated_lines(v: &Value) -> Vec<AssociatedLine> {
    v["body"]["AssociatedNumbers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| {
            let serv_number = j::text(&l["servNumber"])?;
            let (line, number) = classify_number(&serv_number)?;
            Some(AssociatedLine { subscriber_id: j::text(&l["subscriberId"])?, serv_number, line, number })
        })
        .collect()
}

/// The landline that the home internet at `number` runs on: the one on the same number.
fn under_the_internet<'a>(lines: &'a [AssociatedLine], number: &str) -> Option<&'a AssociatedLine> {
    lines.iter().find(|l| l.line == LineType::Voice && l.number == number)
}

/// What a `servNumber` is: `FBB` and a landline for home internet, 10 digits from 1 for a
/// mobile line, else a landline for calls. WE's `networkType` codes differ from one of its
/// calls to the next, so they aren't used.
fn classify_number(serv_number: &str) -> Option<(LineType, String)> {
    let fbb = serv_number.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("fbb"));
    let digits = format::digits(serv_number);
    let bare = digits.trim_start_matches('0');
    let line = if fbb {
        LineType::Landline
    } else if bare.len() == 10 && bare.starts_with('1') {
        LineType::Mobile
    } else {
        LineType::Voice
    };
    format::normalize(&digits, line).ok().map(|number| (line, number))
}

/// Up to 1 + [`CAPTCHA_REROLLS`] captchas go to the solver before the user is asked.
/// Returns the latest challenge, the only one WE accepts.
async fn solve_captcha<F, Fut>(
    mut challenge: CaptchaChallenge,
    mut reroll: F,
    ctx: &FetchContext<'_>,
) -> Result<(CaptchaChallenge, Option<String>), FetchError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<CaptchaChallenge, FetchError>>,
{
    let answer = |code: Option<String>| code.map(|c| clean_code(&c)).filter(|c| !c.is_empty());
    if let Some(solver) = ctx.solver {
        for attempt in 0..=CAPTCHA_REROLLS {
            if attempt > 0 {
                challenge = reroll().await?;
            }
            let Some(image) = challenge.image.as_deref() else { return Ok((challenge, None)) };
            if let Some(code) = answer(solver.solve(image).await) {
                tracing::info!(solver = solver.name(), rerolls = attempt, "WE captcha read");
                return Ok((challenge, Some(code)));
            }
        }
        tracing::info!(captchas = CAPTCHA_REROLLS + 1, "WE captcha: the solver declined every one");
    }
    let Some(image) = challenge.image.as_deref() else { return Ok((challenge, None)) };
    let ask = ctx.ask.ok_or(FetchError::CaptchaUnsolved)?;
    let code = answer(ask.solve(image).await).ok_or(FetchError::CaptchaUnsolved)?;
    Ok((challenge, Some(code)))
}

fn cors_headers() -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(ACCEPT, HeaderValue::from_static("application/json, text/plain, */*"));
    h.insert(ORIGIN, HeaderValue::from_static(SITE));
    h.insert(REFERER, HeaderValue::from_static(PORTAL));
    h.insert(HeaderName::from_static("sec-fetch-dest"), HeaderValue::from_static("empty"));
    h.insert(HeaderName::from_static("sec-fetch-mode"), HeaderValue::from_static("cors"));
    h.insert(HeaderName::from_static("sec-fetch-site"), HeaderValue::from_static("same-site"));
    h
}

fn api_headers(csrf_token: Option<&str>, utoken: Option<&str>) -> HeaderMap {
    let mut h = cors_headers();
    h.insert(HeaderName::from_static("channelid"), HeaderValue::from_static("702"));
    h.insert(HeaderName::from_static("isselfcare"), HeaderValue::from_static("true"));
    if let Some(t) = csrf_token.and_then(|t| HeaderValue::from_str(t).ok()) {
        h.insert(HeaderName::from_static("csrftoken"), t);
    }
    if let Some(t) = utoken.and_then(|t| HeaderValue::from_str(t).ok()) {
        h.insert(HeaderName::from_static("u-token"), t);
    }
    h
}

/// BES `paymentType`: 0 prepaid, 1 postpaid.
fn payment_kind(subscriber: &Value) -> Option<PaymentKind> {
    match j::text(&subscriber["paymentType"]).as_deref() {
        Some("0") => Some(PaymentKind::Prepaid),
        Some("1") => Some(PaymentKind::Postpaid),
        _ => None,
    }
}

fn ret_ok(v: &Value) -> bool {
    j::text(&v["header"]["retCode"]).as_deref() == Some("0")
}

fn missing(what: &str) -> FetchError {
    FetchError::Unexpected(format!("WE response has no {what}"))
}

/// `retMsg`, else `errorMsg` or `description`.
fn message(v: &Value) -> Option<String> {
    let header = &v["header"];
    ["retMsg", "errorMsg", "description"].iter().find_map(|k| j::text(&header[*k]))
}

fn carrier_error(v: &Value, what: &str) -> FetchError {
    match message(v) {
        Some(msg) => FetchError::Carrier(msg),
        None => FetchError::Unexpected(format!(
            "WE {what} failed (retCode {})",
            j::text(&v["header"]["retCode"]).unwrap_or_else(|| "?".into())
        )),
    }
}

fn classify_auth_failure(v: &Value, sent_code: bool) -> FetchError {
    let msg = message(v).unwrap_or_default();
    let m = msg.to_lowercase();
    let mentions = |words: &[&str]| words.iter().any(|w| m.contains(w));
    // Too many wrong sign-ins lock the line for an hour, and retrying inside that hour can
    // keep it locked.
    if mentions(&["maximum number", "too many", "try again after", "الحد الأقصى"]) {
        return FetchError::CaptchaBlocked(Utc::now() + chrono::Duration::from_std(BLOCK_BACKOFF).unwrap_or_default());
    }
    if mentions(&["captcha", "verification code", "verify code", "image code", "imgcode", "check code"]) {
        return if sent_code { FetchError::CaptchaRejected } else { FetchError::Carrier(msg) };
    }
    if mentions(&["password", "incorrect", "invalid", "wrong", "not exist", "does not match"]) {
        return FetchError::BadCredentials;
    }
    carrier_error(v, "sign-in")
}

/// WE's field names aren't documented; these are the usual Huawei BES ones. Set
/// `KLUE_DEBUG_DIR` to see what an account returns.
fn owner_name(body: &Value, number: &str) -> Option<String> {
    let candidates = [
        j::find_text(&body["customer"], &["custName", "customerName", "name"]),
        {
            let first = j::find_text(body, &["firstName"]);
            let middle = j::find_text(body, &["middleName"]);
            let last = j::find_text(body, &["lastName"]);
            first.map(|f| [Some(f), middle, last].into_iter().flatten().collect::<Vec<_>>().join(" "))
        },
        j::find_text(body, &["custName", "customerName", "acctName", "accountName", "subscriberName", "userName"]),
    ];
    candidates
        .into_iter()
        .flatten()
        .filter(|n| crate::format::digits(n) != crate::format::digits(number) || n.chars().any(char::is_alphabetic))
        .find_map(|n| tidy_name(&n))
}

/// The package from `getSubscribedOfferings`: the entry flagged `main`. The list also has
/// add-ons, in no particular order.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct MainOffering {
    /// What `queryFreeUnit` wants as `mainOfferId`.
    pub id: String,
    pub name: Option<String>,
    /// `offerArName`, if it's actually Arabic.
    pub name_ar: Option<String>,
    pub speed: Option<Speed>,
    pub subscribed_at: Option<chrono::DateTime<Utc>>,
    pub renews_at: Option<chrono::DateTime<Utc>>,
}

pub(crate) fn main_offering(v: &Value) -> Option<MainOffering> {
    let list = v["body"]["offeringList"].as_array()?;
    let flagged = list.iter().find(|o| j::truthy(&o["main"]));
    let id = flagged
        .and_then(|o| j::text(&o["mainOfferingId"]).or_else(|| j::text(&o["offerId"])))
        .or_else(|| list.iter().find_map(|o| j::text(&o["mainOfferingId"])))?;
    let main = flagged.or_else(|| list.iter().find(|o| j::text(&o["offerId"]).as_deref() == Some(id.as_str())));
    Some(MainOffering {
        name: main.and_then(|o| shallow_text(o, &["offerEnName", "offeringName", "offerArName"])),
        name_ar: main.and_then(|o| shallow_text(o, &["offerArName"])).and_then(|n| format::arabic(&n)),
        speed: main.and_then(offering_speed),
        subscribed_at: main.and_then(|o| j::epoch_ms(&o["subscriptionDate"])),
        renews_at: main.and_then(|o| j::epoch_ms(&o["renewalDate"])),
        id,
    })
}

fn offerings(v: &Value) -> impl Iterator<Item = &Value> {
    v["body"]["offeringList"].as_array().into_iter().flatten()
}

/// Prices are in ten-thousandths of a pound, like balances.
fn offering_price(offering: &Value) -> Option<f64> {
    j::num(&offering["price"]).filter(|p| *p > 0.0).map(egp)
}

/// Stopped until the balance covers it.
fn is_stopped(offering: &Value) -> bool {
    j::text(&offering["status"]).as_deref() == Some("4")
}

/// Type "R": taken again each cycle.
fn is_recurring(offering: &Value) -> bool {
    j::text(&offering["offerDetails"]["offeringType"]).as_deref() == Some("R")
}

/// What renews each cycle: the package, unless WE says it doesn't renew (a postpaid
/// landline), and add-ons that renew with it, not one-time top-ups. What has stopped isn't
/// "renewable" either, but it's what the next recharge pays for.
fn renews(offering: &Value) -> bool {
    let main = j::truthy(&offering["main"]);
    let one_time = offering["property"].as_array().is_some_and(|ps| ps.iter().any(|p| j::text(&p["id"]).as_deref() == Some("C_O_One_Time_Quota") && j::text(&p["value"]).as_deref() == Some("Y")));
    let waiting = is_stopped(offering) && (main || is_recurring(offering));
    (main || j::truthy(&offering["addOn"])) && (offering["renewable"].as_bool() != Some(false) || waiting) && !one_time
}

/// The package and its price: the main offering, or when that's free, like a mobile line's
/// tariff, the add-on that costs the most.
fn package(v: &Value) -> Option<(&Value, f64)> {
    let priced = || offerings(v).filter(|o| renews(o)).filter_map(|o| Some((o, offering_price(o)?)));
    priced().find(|(o, _)| j::truthy(&o["main"])).or_else(|| priced().max_by(|a, b| a.1.total_cmp(&b.1)))
}

/// What renewing the package costs, without taxes.
pub(crate) fn renewal_price(v: &Value) -> Option<f64> {
    package(v).map(|(_, price)| price)
}

/// What the line pays besides its package. WE's "Required balance" adds the add-ons of type
/// "R" (recurring) to the package, a router's rent or installment among them, and even one it
/// says isn't renewable or that's stopped until the balance covers it.
pub(crate) fn other_payments(v: &Value) -> Vec<Fee> {
    let Some((package, _)) = package(v) else { return Vec::new() };
    offerings(v)
        .filter(|o| !std::ptr::eq(*o, package) && !j::truthy(&o["main"]) && !j::truthy(&o["primary"]))
        .filter(|o| renews(o) || is_recurring(o))
        .filter_map(|o| {
            let label = |keys: &[&str]| shallow_text(o, keys).map(|n| n.split_whitespace().collect::<Vec<_>>().join(" "));
            Some(Fee {
                name: label(&["offerEnName", "offeringName", "offerArName"]).unwrap_or_else(|| "Add-on".into()),
                name_ar: label(&["offerArName"]).and_then(|n| format::arabic(&n)),
                egp: offering_price(o)?,
                due_at: j::epoch_ms(&o["renewalDate"]),
            })
        })
        .collect()
}

/// What renewing a landline's calls costs with taxes. Minutes to mobiles have a table tax as
/// well as the VAT, so WE lists Ardy 40 at 45.60, Ardy 50 at 57.50 and Ardy 80 at 94.40.
fn ardy_taxed_price(v: &Value) -> Option<f64> {
    let (offering, price) = package(v)?;
    let name = shallow_text(offering, &["offerEnName", "offeringName"]).unwrap_or_default().to_lowercase();
    let rate = match name.split("ardy").nth(1).and_then(|rest| rest.split_whitespace().next()) {
        Some("50") => 1.15,
        Some("80") => 1.18,
        _ => 1.0 + format::VAT,
    };
    Some((price * rate * 100.0).round() / 100.0)
}

/// The prices in `offers`, on the usage of a `line`.
fn set_prices(usage: &mut Usage, line: LineType, offers: &Value) {
    usage.renewal_egp = renewal_price(offers);
    usage.renewal_taxed_egp = if line == LineType::Voice { ardy_taxed_price(offers) } else { None };
    usage.fees = other_payments(offers);
}

/// The landline under a home internet line, from the line itself and what it's subscribed to.
/// WE's page calls a line with `status` 3 "Receiving Calls Only" and 4 "Suspended". The first
/// is also a service it sells, and only the second takes the internet down, so 3 counts only
/// on a prepaid line with nothing left to run on. A package with 4 has stopped.
fn parse_landline(subscriber: &Value, offers: &Value, now: chrono::DateTime<Utc>) -> Landline {
    let main = offerings(offers).find(|o| j::truthy(&o["main"]));
    let renews_at = main.and_then(|o| j::epoch_ms(&o["renewalDate"]));
    let status = j::text(&subscriber["status"]);
    let suspended = status.as_deref() == Some("4");
    let postpaid = payment_kind(subscriber) == Some(PaymentKind::Postpaid);
    let package_stopped = main.is_some_and(is_stopped);
    // Renewed at midnight, but not always on the dot.
    let overdue = main.is_some_and(renews) && renews_at.is_some_and(|at| at + chrono::Duration::days(1) < now);
    let nothing_left = main.is_none() && matches!(status.as_deref(), Some("3" | "4"));
    let state = if !postpaid && (package_stopped || overdue || nothing_left) {
        LandlineState::Ended
    } else if suspended {
        LandlineState::Suspended
    } else {
        LandlineState::Active
    };
    let name = |keys: &[&str]| main.and_then(|o| shallow_text(o, keys));
    Landline { state, package: name(&["offerEnName", "offeringName", "offerArName"]), package_ar: name(&["offerArName"]).and_then(|n| format::arabic(&n)), renews_at, recharge: None }
}

/// Speeds in kbit/s: `C_O_DOWNLOAD_RATE_NORMAL` (30720 = 30 Mbit/s), `C_O_UPLOAD_RATE_NORMAL`
/// and `C_O_DOWNLOAD_RATE_DEGRADE` (after the quota).
fn offering_speed(offering: &Value) -> Option<Speed> {
    let properties = offering["property"].as_array()?;
    let rate = |id: &str| {
        properties
            .iter()
            .find(|p| j::text(&p["id"]).is_some_and(|i| i.eq_ignore_ascii_case(id)))
            .and_then(|p| j::num(&p["value"]))
            .filter(|v| *v > 0.0 && *v < f64::from(u32::MAX))
            .map(|v| v.round() as u32)
    };
    Some(Speed {
        down_kbps: rate("C_O_DOWNLOAD_RATE_NORMAL")?,
        up_kbps: rate("C_O_UPLOAD_RATE_NORMAL"),
        throttled_kbps: rate("C_O_DOWNLOAD_RATE_DEGRADE"),
    })
}

fn free_unit_details(v: &Value) -> impl Iterator<Item = (&Value, &Value)> {
    v["body"].as_array().into_iter().flatten().flat_map(|group| {
        group["freeUnitBeanDetailList"].as_array().into_iter().flatten().map(move |detail| (group, detail))
    })
}

/// The package's own bundle: `originType` "Main Quota" on home internet, "Your Main Bundle |
/// On-net" on a landline; top-ups have "WE TOPUP".
fn is_main_quota(detail: &Value) -> bool {
    match shallow_text(detail, &["originType"]) {
        Some(origin) => {
            let origin = origin.to_ascii_lowercase();
            origin.contains("main quota") || origin.contains("main bundle")
        }
        None => shallow_text(detail, &["itemCode"]).is_some_and(|c| c.contains("_Primary_")),
    }
}

/// WE Mobile's internet: all of it counts as the line's data, not add-ons to a package.
fn is_mobile_data(group: &Value) -> bool {
    shallow_text(group, &["freeUnitType"]).is_some_and(|t| t.to_ascii_uppercase().contains("MOBILE_INTERNET"))
}

/// Bundles from `queryFreeUnit`, largest with something left first. If WE doesn't mark the
/// package quota, the first data bundle is taken as it.
pub(crate) fn parse_free_units(v: &Value) -> Vec<Bundle> {
    let mut out: Vec<Bundle> = Vec::new();
    for (group, detail) in free_unit_details(v) {
        let (Some(total), Some(remaining)) = (j::num(&detail["initialAmount"]), j::num(&detail["currentAmount"])) else {
            continue;
        };
        let unit_label = shallow_text(detail, &["measureUnitName", "measureUnit", "unitName"])
            .or_else(|| shallow_text(group, &["measureUnit"]))
            .unwrap_or_default();
        let (unit, factor) = unit_of(&unit_label);
        // Unnamed top-ups are named after their origin; the group label belongs to the package.
        let name = shallow_text(detail, &["offeringName", "freeUnitTypeName", "freeUnitName"])
            .or_else(|| shallow_text(detail, &["originType"]).filter(|_| !is_main_quota(detail)).map(|o| tidy_label(&o)))
            .or_else(|| shallow_text(group, &["offeringName", "freeUnitTypeName", "freeUnitName", "freeUnitType"]))
            .map(|n| tidy_offer(&n))
            .unwrap_or_else(|| if out.is_empty() { "Home internet".into() } else { "Add-on".into() });
        let kind = match unit {
            Unit::Minutes => BundleKind::Minutes,
            Unit::Sms => BundleKind::Sms,
            Unit::Units => BundleKind::Other,
            _ if is_main_quota(detail) || is_mobile_data(group) => BundleKind::Data,
            _ => BundleKind::Addon,
        };
        let (starts_at, expires_at) = (j::epoch_ms(&detail["effectiveTime"]), j::epoch_ms(&detail["expireTime"]));
        // The same bundle twice is this month's and what's left of last month's (WE Mobile):
        // one bundle, as WE's app shows it, running to the later end.
        if let Some(same) = out.iter_mut().find(|b| b.name == name && b.unit == unit && b.kind == kind) {
            same.total += total * factor;
            same.remaining += remaining * factor;
            same.starts_at = same.starts_at.max(starts_at);
            same.expires_at = same.expires_at.max(expires_at);
            continue;
        }
        out.push(Bundle {
            key: String::new(),
            kind,
            name,
            name_ar: None,
            unit,
            total: total * factor,
            remaining: remaining * factor,
            starts_at,
            expires_at,
            state: BundleState::Active,
            settle_by: None,
            parts: Vec::new(),
        });
    }
    order_bundles(&mut out);
    if !out.iter().any(|b| b.kind == BundleKind::Data)
        && let Some(main) = out.first_mut()
        && matches!(main.unit, Unit::Gb | Unit::Mb)
    {
        main.kind = BundleKind::Data;
    }
    assign_keys(&mut out);
    out
}

/// "Nitro Prime 29. Prepaid" -> "Nitro Prime 29".
fn tidy_offer(name: &str) -> String {
    let mut name = name.trim();
    for suffix in [". Prepaid", ". Postpaid", " - Prepaid", " - Postpaid"] {
        let cut = name.len().saturating_sub(suffix.len());
        if cut > 0 && name.get(cut..).is_some_and(|end| end.eq_ignore_ascii_case(suffix)) {
            name = &name[..cut];
        }
    }
    name.trim_end_matches('.').trim().to_string()
}

/// "WE TOPUP " -> "WE Topup".
fn tidy_label(raw: &str) -> String {
    raw.split_whitespace()
        .map(|w| {
            if w.chars().count() > 2 && w.chars().any(char::is_alphabetic) && !w.chars().any(char::is_lowercase) {
                let mut cs = w.chars();
                cs.next().map(|f| f.to_string() + &cs.as_str().to_lowercase()).unwrap_or_default()
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Unit names, or the codes in WE's `CBS_MEASURE_UNIT` dictionary. Home internet answers
/// without a unit are in GB.
fn unit_of(label: &str) -> (Unit, f64) {
    match label.trim().to_ascii_uppercase().as_str() {
        "GB" | "1109" => (Unit::Gb, 1.0),
        "MB" | "1108" => (Unit::Mb, 1.0),
        "KB" | "1107" => (Unit::Mb, 1.0 / 1024.0),
        "BYTES" | "1106" => (Unit::Mb, 1.0 / (1024.0 * 1024.0)),
        "MIN" | "MINUTES" | "1004" => (Unit::Minutes, 1.0),
        "SEC" | "SECOND" | "SECONDS" | "1003" => (Unit::Minutes, 1.0 / 60.0),
        "SMS" | "1101" => (Unit::Sms, 1.0),
        "UNIT" | "UNITS" | "TIMES" | "1006" | "10000" => (Unit::Units, 1.0),
        _ => (Unit::Gb, 1.0),
    }
}

fn shallow_text(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| j::text(&v[*k]))
}

/// A landline's or mobile line's usage, read after switching to it. A landline's package is
/// its main offering ("WE Ardy 40 - Quarterly"). A mobile line's main offering is its tariff
/// ("12 PT"), so its package is its biggest bundle ("Nitro Prime 29"). A line can have no
/// bundle at all, only a balance.
pub(crate) fn line_usage(line: LineType, units: &Value, main: Option<&MainOffering>, balance_egp: Option<f64>, owner_name: Option<String>) -> Usage {
    let bundles = parse_free_units(units);
    let first = bundles.first();
    let (package_name, package_name_ar) = match line {
        LineType::Mobile => (first.map(|b| b.name.clone()), None),
        _ => (main.and_then(|m| m.name.clone()).or_else(|| first.map(|b| b.name.clone())), main.and_then(|m| m.name_ar.clone())),
    };
    Usage {
        owner_name,
        package_name,
        package_name_ar,
        balance_egp,
        owed_egp: None,
        renewal_egp: None,
        renewal_taxed_egp: None,
        fees: Vec::new(),
        landline: None,
        subscribed_at: first.and_then(|b| b.starts_at).or_else(|| main.and_then(|m| m.subscribed_at)),
        renews_at: first.and_then(|b| b.expires_at).or_else(|| main.and_then(|m| m.renews_at)),
        bundles,
        fetched_at: Utc::now(),
        info: LineInfo::default(),
        payments: None,
        consumption: None,
    }
}

/// Name and cycle dates come from the package quota, not a bigger top-up. Only the package
/// has an Arabic name.
pub(crate) fn build_usage(
    units: &Value,
    package: Option<&MainOffering>,
    balance_egp: Option<f64>,
    owner_name: Option<String>,
) -> Result<Usage, FetchError> {
    let mut bundles = parse_free_units(units);
    let offering = package.cloned().unwrap_or_default();
    let has_quota = free_unit_details(units).any(|(_, d)| is_main_quota(d));
    if has_quota && let Some(quota) = bundles.iter_mut().find(|b| b.kind == BundleKind::Data) {
        quota.name_ar = offering.name_ar.clone();
    }
    let first = bundles.first().ok_or_else(|| FetchError::empty_line(crate::Carrier::We))?;
    let quota = has_quota.then(|| bundles.iter().find(|b| b.kind == BundleKind::Data)).flatten();
    Ok(Usage {
        owner_name,
        package_name: quota.map(|q| q.name.clone()).or(offering.name).or_else(|| Some(first.name.clone())),
        package_name_ar: offering.name_ar,
        balance_egp,
        owed_egp: None,
        renewal_egp: None,
        renewal_taxed_egp: None,
        fees: Vec::new(),
        landline: None,
        subscribed_at: quota.and_then(|q| q.starts_at).or(offering.subscribed_at).or(first.starts_at),
        renews_at: quota.and_then(|q| q.expires_at).or(offering.renews_at).or(first.expires_at),
        bundles,
        fetched_at: Utc::now(),
        info: LineInfo::default(),
        payments: None,
        consumption: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Value {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn the_renewal_price_is_the_package_and_the_add_ons_that_renew_with_it() {
        // The package at 395; the 400 GB top-up was bought once.
        assert_eq!(renewal_price(&fixture("we_offerings.json")), Some(395.0));
        // A landline's quarterly package.
        let mut ardy = fixture("we_offerings_ardy.json");
        assert_eq!((renewal_price(&ardy), ardy_taxed_price(&ardy)), (Some(120.0), Some(136.8)));
        // The one with minutes to mobiles pays more tax.
        let main = ardy["body"]["offeringList"].as_array_mut().unwrap().iter_mut().find(|o| o["main"] == true).unwrap();
        main["offerEnName"] = json!("WE Ardy 80");
        main["price"] = json!(800000);
        assert_eq!((renewal_price(&ardy), ardy_taxed_price(&ardy)), (Some(80.0), Some(94.4)));
        // A mobile line's tariff is free; its bundle renews at 29.
        assert_eq!(renewal_price(&fixture("we_offerings_mobile.json")), Some(29.0));
        // A postpaid landline's package says it doesn't renew: it's billed.
        let mut postpaid = fixture("we_offerings_ardy.json");
        for o in postpaid["body"]["offeringList"].as_array_mut().unwrap() {
            o["renewable"] = Value::Bool(false);
        }
        assert_eq!(renewal_price(&postpaid), None);
    }

    #[test]
    fn a_router_is_paid_besides_the_package() {
        // WE's "Required balance" for this line is 405: the package at 395 and the router at 10.
        // The router wasn't covered on its day, so it's stopped and "not renewable".
        let offers = fixture("we_offerings_router.json");
        assert_eq!(renewal_price(&offers), Some(395.0));
        let fees = other_payments(&offers);
        assert_eq!(fees.len(), 1);
        assert_eq!((fees[0].name.as_str(), fees[0].name_ar.as_deref(), fees[0].egp), ("PREMIUM Router", Some("راوتر PREMIUM"), 10.0));
        assert_eq!(fees[0].due_at.unwrap().to_rfc3339(), "2026-12-10T22:00:00+00:00");

        let mut usage = line_usage(LineType::Landline, &Value::Null, None, Some(5.0), None);
        set_prices(&mut usage, LineType::Landline, &offers);
        assert_eq!(usage.recharge(LineType::Landline).unwrap().split(false), (390.0, Some(10.0)));

        // Lines with nothing else to pay: the top-up was bought once, and a landline's extras
        // are free.
        for lone in ["we_offerings.json", "we_offerings_ardy.json", "we_offerings_mobile.json"] {
            assert_eq!(other_payments(&fixture(lone)), [], "{lone}");
        }
    }

    #[test]
    fn a_mobile_line_with_two_bundles_pays_for_one_and_the_other() {
        let mut offers = fixture("we_offerings_mobile.json");
        let list = offers["body"]["offeringList"].as_array_mut().unwrap();
        let mut second = list.iter().find(|o| o["addOn"] == true).unwrap().clone();
        second["offerEnName"] = json!("Social 5");
        second["price"] = json!(50000);
        list.insert(0, second);
        assert_eq!(renewal_price(&offers), Some(29.0));
        let fees = other_payments(&offers);
        assert_eq!(fees.iter().map(|f| (f.name.as_str(), f.egp)).collect::<Vec<_>>(), [("Social 5", 5.0)]);
    }

    #[test]
    fn the_landline_under_the_internet_is_the_one_on_its_number() {
        let lines = parse_associated_lines(&fixture("we_lines.json"));
        let internet = lines.iter().find(|l| l.line == LineType::Landline).unwrap();
        let landline = under_the_internet(&lines, &internet.number).unwrap();
        assert_eq!((landline.line, &landline.number), (LineType::Voice, &internet.number));
        assert_eq!(under_the_internet(&lines, "0233333333"), None);
        // An account that sees only its own internet.
        assert_eq!(under_the_internet(std::slice::from_ref(internet), &internet.number), None);
    }

    #[test]
    fn a_landline_that_needs_renewing_is_told_from_one_that_works() {
        let now = "2026-11-24T10:00:00Z".parse().unwrap();
        let offers = fixture("we_offerings_ardy.json");
        let state = |status: &str, offers: &Value, now| parse_landline(&json!({ "status": status, "paymentType": "0" }), offers, now).state;
        let working = parse_landline(&json!({ "status": "2", "paymentType": "0" }), &offers, now);
        assert_eq!((working.state, working.package.as_deref()), (LandlineState::Active, Some("WE Ardy 40 - Quarterly")));
        assert_eq!(working.renews_at.unwrap().to_rfc3339(), "2026-12-09T22:00:00+00:00");

        // Its package stopped, and WE says it isn't renewable any more. What it takes is still known.
        let mut stopped = offers.clone();
        let main = stopped["body"]["offeringList"].as_array_mut().unwrap().iter_mut().find(|o| o["main"] == true).unwrap();
        main["status"] = json!("4");
        main["renewable"] = json!(false);
        assert_eq!(state("2", &stopped, now), LandlineState::Ended);
        assert_eq!(state("3", &stopped, now), LandlineState::Ended);
        assert_eq!((renewal_price(&stopped), ardy_taxed_price(&stopped)), (Some(120.0), Some(136.8)));
        // Its day passed: a few hours are WE being late, two days aren't.
        assert_eq!(state("2", &offers, "2026-12-10T03:00:00Z".parse().unwrap()), LandlineState::Active);
        assert_eq!(state("2", &offers, "2026-12-11T23:00:00Z".parse().unwrap()), LandlineState::Ended);
        // Receiving calls only doesn't stop the internet while the package runs. Suspended does.
        assert_eq!(state("3", &offers, now), LandlineState::Active);
        assert_eq!(state("4", &offers, now), LandlineState::Suspended);
        let none = json!({ "body": { "offeringList": [] } });
        assert_eq!((state("4", &none, now), state("3", &none, now), state("2", &none, now)), (LandlineState::Ended, LandlineState::Ended, LandlineState::Active));
        // A postpaid one has a bill to pay, not a package to renew.
        let postpaid = |status: &str, offers: &Value| parse_landline(&json!({ "status": status, "paymentType": "1" }), offers, now).state;
        assert_eq!((postpaid("4", &stopped), postpaid("3", &offers)), (LandlineState::Suspended, LandlineState::Active));
    }

    #[test]
    fn parses_free_units() {
        // An older shape that doesn't say which bucket is the package's: the first is.
        let package = MainOffering { id: "1".into(), name: Some("Super 140".into()), ..Default::default() };
        let usage = build_usage(&fixture("we_free_units.json"), Some(&package), Some(12.5), None).unwrap();
        assert_eq!(usage.bundles.len(), 2);
        let main = usage.main().unwrap();
        assert_eq!(main.kind, BundleKind::Data);
        assert_eq!(main.total, 140.0);
        assert!((main.remaining - 62.4).abs() < 1e-9);
        assert_eq!(usage.extras()[0].name, "Extra 25 GB");
        assert_eq!(usage.renews_at.unwrap().timestamp(), 1_764_892_800);
        assert_eq!(usage.subscribed_at.unwrap().timestamp(), 1_762_300_800);
        assert_eq!(usage.package_name.as_deref(), Some("Super 140"));
    }

    #[test]
    fn finds_the_main_offering_anywhere_in_the_list() {
        // The list starts with a top-up here; the package is the entry flagged `main`.
        let offers = fixture("we_offerings.json");
        let p = main_offering(&offers).unwrap();
        assert_eq!((p.id.as_str(), p.name.as_deref()), ("820058", Some("Super speed 3- (250GB)")));
        assert_eq!(p.renews_at.unwrap().to_rfc3339(), "2026-12-12T22:00:00+00:00");
        assert_eq!(p.subscribed_at.unwrap().to_rfc3339(), "2026-11-12T22:00:00+00:00");

        // No flag: use the id every entry gives as `mainOfferingId`.
        let mut unflagged = offers.clone();
        for o in unflagged["body"]["offeringList"].as_array_mut().unwrap() {
            o.as_object_mut().unwrap().remove("main");
        }
        assert_eq!(main_offering(&unflagged).unwrap(), p);
        assert!(main_offering(&json!({"header": {"retCode": "0"}, "body": {"offeringList": []}})).is_none());
    }

    #[test]
    fn package_and_dates_come_from_the_main_quota_not_a_bigger_topup() {
        let package = main_offering(&fixture("we_offerings.json"));
        let usage = build_usage(&fixture("we_free_units_topups.json"), package.as_ref(), None, None).unwrap();
        let rows: Vec<_> = usage.bundles.iter().map(|b| (b.name.as_str(), b.kind, b.key.as_str())).collect();
        // Largest first (the 400 GB top-up); the unnamed top-up is named after its origin.
        assert_eq!(
            rows,
            [
                ("Giga Tank - 400 GB", BundleKind::Addon, "giga-tank-400-gb"),
                ("Super 3 speed (250 GB)", BundleKind::Data, "super-3-speed-250-gb"),
                ("WE Topup", BundleKind::Addon, "we-topup"),
            ]
        );
        assert_eq!(usage.package_name.as_deref(), Some("Super 3 speed (250 GB)"));
        assert_eq!(usage.renews_at.unwrap().to_rfc3339(), "2026-12-12T22:00:00+00:00");
        assert_eq!(usage.subscribed_at.unwrap().to_rfc3339(), "2026-11-13T12:57:00+00:00");

        // No main quota left in the list: name and dates from the subscribed offering.
        let mut topups_only = fixture("we_free_units_topups.json");
        topups_only["body"][0]["freeUnitBeanDetailList"].as_array_mut().unwrap().remove(1);
        let usage = build_usage(&topups_only, package.as_ref(), None, None).unwrap();
        assert_eq!(usage.package_name.as_deref(), Some("Super speed 3- (250GB)"));
        assert_eq!(usage.renews_at.unwrap().to_rfc3339(), "2026-12-12T22:00:00+00:00");
        assert_eq!(usage.bundles[0].kind, BundleKind::Data);
    }

    #[test]
    fn tidies_origin_labels() {
        assert_eq!(tidy_label("WE TOPUP "), "WE Topup");
        assert_eq!(tidy_label("Main Quota"), "Main Quota");
    }

    #[test]
    fn falls_back_to_addon_when_main_is_empty() {
        let mut v = fixture("we_free_units.json");
        v["body"][0]["freeUnitBeanDetailList"][0]["currentAmount"] = json!(0);
        let bundles = parse_free_units(&v);
        assert_eq!(bundles[0].name, "Extra 25 GB");
        assert_eq!(bundles[0].kind, BundleKind::Data);
    }

    #[test]
    fn parses_recharges_newest_first() {
        let v = json!({"header": {"retCode": "0"}, "body": {"totalRecord": 2, "rechargeList": [
            {"serviceNumber": "FBB200000000", "rechargeAmount": "4000000", "currencyId": "1046", "channelId": "702",
             "rechargeMethod": "1", "tradeTime": 1793000000000i64, "transId": "T1", "newBalanceAmount": "4685963"},
            {"serviceNumber": "FBB200000000", "rechargeAmount": "1000000", "currencyId": "1046", "channelId": "A",
             "rechargeMethod": "0", "tradeTime": 1795000000000i64, "transId": "T2", "newBalanceAmount": "1685963"}
        ]}});
        let list = parse_recharges(&v).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].amount_egp, list[0].method.as_deref(), list[0].balance_after), (100.0, Some("Voucher"), Some(168.6)));
        assert_eq!((list[1].amount_egp, list[1].method.as_deref(), list[1].reference.as_deref()), (400.0, Some("Cash"), Some("T1")));
        // Where it was paid, in both languages; a channel WE's dictionary doesn't name is left out.
        assert_eq!((list[1].channel.as_deref(), list[1].channel_in(crate::store::Lang::Ar), list[1].method_in(crate::store::Lang::Ar)), (Some("WE website"), Some("موقع وي"), Some("نقدي")));
        assert_eq!((list[0].channel.as_deref(), list[0].channel_ar.as_deref()), (None, None));
        let app = json!({"header": {"retCode": "0"}, "body": {"rechargeList": [
            {"rechargeAmount": "1000000", "channelId": "704", "rechargeMethod": "9", "tradeTime": 1795000000000i64}]}});
        let paid = &parse_recharges(&app).unwrap()[0];
        assert_eq!((paid.channel.as_deref(), paid.method.as_deref(), paid.method_ar.as_deref()), (Some("My WE app"), Some("9"), None));
        assert!(parse_recharges(&json!({"header": {"retCode": "1", "retMsg": "x"}})).is_none());
        let empty = json!({"header": {"retCode": "0"}, "body": {"rechargeList": [], "totalRecord": 0}});
        assert_eq!(parse_recharges(&empty), Some(vec![]));
    }

    #[test]
    fn reads_measure_unit_codes() {
        // WE's own CBS_MEASURE_UNIT dictionary.
        assert_eq!(unit_of("1109"), (Unit::Gb, 1.0));
        assert_eq!(unit_of("1108"), (Unit::Mb, 1.0));
        assert_eq!(unit_of("1107"), (Unit::Mb, 1.0 / 1024.0));
        assert_eq!(unit_of("1004"), (Unit::Minutes, 1.0));
        assert_eq!(unit_of("1003"), (Unit::Minutes, 1.0 / 60.0));
        assert_eq!(unit_of("1101"), (Unit::Sms, 1.0));
        assert_eq!(unit_of("MB"), (Unit::Mb, 1.0));
        assert_eq!(unit_of(""), (Unit::Gb, 1.0));
    }

    #[test]
    fn lists_the_accounts_lines() {
        let lines = parse_associated_lines(&fixture("we_lines.json"));
        let found: Vec<(LineType, &str, &str)> = lines.iter().map(|l| (l.line, l.number.as_str(), l.serv_number.as_str())).collect();
        assert_eq!(
            found,
            [
                (LineType::Voice, "0223584417", "223584417"),
                (LineType::Mobile, "01501234567", "1501234567"),
                (LineType::Landline, "0223584417", "FBB223584417"),
            ]
        );
        assert_eq!(lines[2].subscriber_id, "2200000045");
    }

    #[test]
    fn reads_a_landlines_minutes() {
        let main = main_offering(&fixture("we_offerings_ardy.json"));
        let usage = line_usage(LineType::Voice, &fixture("we_free_units_ardy.json"), main.as_ref(), Some(9.55), None);
        assert_eq!(usage.package_name.as_deref(), Some("WE Ardy 40 - Quarterly"));
        assert_eq!(usage.package_name_ar.as_deref(), Some("باقة WE أرضى 40 - الربع سنوية"));
        let minutes = usage.main().unwrap();
        assert_eq!((minutes.kind, minutes.unit, minutes.total, minutes.remaining), (BundleKind::Minutes, Unit::Minutes, 1800.0, 1800.0));
        assert_eq!(minutes.name, "WE Ardy 40 Quarterly");
        assert_eq!(usage.renews_at.unwrap().timestamp_millis(), 1_796_940_000_000);
    }

    #[test]
    fn reads_a_mobile_lines_package_in_megabytes() {
        let main = main_offering(&fixture("we_offerings_mobile.json")).unwrap();
        // The tariff is the line's main offering; its bundle is the package.
        assert_eq!((main.id.as_str(), main.name.as_deref(), main.name_ar.as_deref()), ("12042", Some("12 PT"), Some("12 قرش")));
        let usage = line_usage(LineType::Mobile, &fixture("we_free_units_mobile.json"), Some(&main), Some(0.0), None);
        assert_eq!(usage.package_name.as_deref(), Some("Nitro Prime 29"));
        // This month's bundle and what's left of last month's, together as WE shows them.
        assert_eq!(usage.bundles.len(), 1);
        let data = usage.main().unwrap();
        assert_eq!((data.kind, data.unit, data.total), (BundleKind::Data, Unit::Mb, 2750.0));
        assert!((data.remaining - 1139.26).abs() < 1e-9);
        assert_eq!(data.expires_at.unwrap().timestamp_millis(), 1_797_458_400_000);
        assert_eq!(data.starts_at.unwrap().timestamp_millis(), 1_795_071_454_000);
        assert_eq!(usage.renews_at, data.expires_at);
    }

    #[test]
    fn tidies_offer_names() {
        assert_eq!(tidy_offer("Nitro Prime 29. Prepaid"), "Nitro Prime 29");
        assert_eq!(tidy_offer("WE Ardy 40 Quarterly"), "WE Ardy 40 Quarterly");
        assert_eq!(tidy_offer("Super 140"), "Super 140");
    }

    #[test]
    fn classifies_failures() {
        let bad = json!({"header": {"retCode": "1001", "retMsg": "The password is incorrect."}});
        assert_eq!(classify_auth_failure(&bad, false), FetchError::BadCredentials);
        let cap = json!({"header": {"retCode": "1002", "retMsg": "Verification code error"}});
        assert_eq!(classify_auth_failure(&cap, true), FetchError::CaptchaRejected);
        let other = json!({"header": {"retCode": "9", "retMsg": "System busy"}});
        assert_eq!(classify_auth_failure(&other, false), FetchError::Carrier("System busy".into()));
        // Messages can come as `errorMsg` instead of `retMsg`.
        let busy = json!({"header": {"retCode": "9999", "errorMsg": "System busy"}});
        assert_eq!(classify_auth_failure(&busy, false), FetchError::Carrier("System busy".into()));
    }

    #[test]
    fn too_many_wrong_sign_ins_pause_them_for_an_hour() {
        // Not a wrong password, though the message says "incorrect".
        match classify_auth_failure(&fixture("we_auth_locked.json"), true) {
            FetchError::CaptchaBlocked(until) => {
                let wait = until - Utc::now();
                assert!(wait > chrono::Duration::minutes(59) && wait < chrono::Duration::minutes(65), "{wait}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn reads_the_package_speed() {
        // "Super speed 2-(400GB)": 30 Mbit/s down, 3 up, 256 kbit/s after the quota.
        let package = main_offering(&fixture("we_offerings.json")).unwrap();
        assert_eq!(package.speed, Some(Speed { down_kbps: 30720, up_kbps: Some(3072), throttled_kbps: Some(256) }));
        // Packages without the properties have no speed.
        let bare = json!({"body": {"offeringList": [{"main": true, "offerId": "1", "offerEnName": "X", "property": [{"id": "C_O_MONTHLY_FEE", "value": "0"}]}]}});
        assert_eq!(main_offering(&bare).unwrap().speed, None);
    }

    #[test]
    fn the_package_and_its_quota_take_the_arabic_offering_name() {
        let offers = fixture("we_offerings.json");
        let package = main_offering(&offers).unwrap();
        assert_eq!(package.name_ar.as_deref(), Some("سرعة سوبر 3-(250 جيجابايت)"));
        let usage = build_usage(&fixture("we_free_units_topups.json"), Some(&package), None, None).unwrap();
        assert_eq!(usage.package_in(crate::store::Lang::Ar), Some("سرعة سوبر 3-(250 جيجابايت)"));
        assert_eq!(usage.package_in(crate::store::Lang::En), Some("Super 3 speed (250 GB)"));
        let quota = usage.bundles.iter().find(|b| b.kind == BundleKind::Data).unwrap();
        assert_eq!(quota.name_in(crate::store::Lang::Ar), "سرعة سوبر 3-(250 جيجابايت)");
        // WE's "Arabic" names for top-ups are English.
        let topup = usage.bundles.iter().find(|b| b.name == "Giga Tank - 400 GB").unwrap();
        assert_eq!((topup.name_ar.as_deref(), topup.name_in(crate::store::Lang::Ar)), (None, "Giga Tank - 400 GB"));
    }

    /// Reads only the captcha whose image is `[sure_of]`.
    struct Picky {
        sure_of: u8,
        seen: std::sync::Mutex<Vec<u8>>,
    }

    impl crate::captcha::CaptchaSolver for Picky {
        fn name(&self) -> &str {
            "picky"
        }
        fn solve<'a>(&'a self, image: &'a [u8]) -> crate::captcha::BoxFuture<'a, Option<String>> {
            self.seen.lock().unwrap().push(image[0]);
            Box::pin(async move { (image[0] == self.sure_of).then(|| format!("code{}", image[0])) })
        }
    }

    fn picky(sure_of: u8) -> Picky {
        Picky { sure_of, seen: Default::default() }
    }

    fn challenge(n: u8, image: bool) -> CaptchaChallenge {
        CaptchaChallenge { token: format!("t{n}"), image: image.then(|| vec![n]), status: None }
    }

    /// Runs `solve_captcha` on fake captchas 0, 1, 2...; from `plain_from` on they have no image.
    fn run(solver: Option<&Picky>, ask: Option<&Picky>, plain_from: u8) -> (Result<(CaptchaChallenge, Option<String>), FetchError>, u8) {
        let ctx = FetchContext {
            solver: solver.map(|s| s as &dyn crate::captcha::CaptchaSolver),
            ask: ask.map(|s| s as &dyn crate::captcha::CaptchaSolver),
            debug_dir: None,
        };
        let mut next = 0u8;
        let reroll = || {
            next += 1;
            let n = next;
            async move { Ok(challenge(n, n < plain_from)) }
        };
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let result = rt.block_on(solve_captcha(challenge(0, 0 < plain_from), reroll, &ctx));
        (result, next)
    }

    #[test]
    fn answers_the_first_captcha_it_is_sure_of() {
        let model = picky(0);
        let (result, rerolls) = run(Some(&model), None, u8::MAX);
        let (c, code) = result.unwrap();
        assert_eq!((c.token.as_str(), code.as_deref(), rerolls), ("t0", Some("code0"), 0));
    }

    #[test]
    fn rerolls_until_the_solver_is_sure() {
        let model = picky(3);
        let (result, rerolls) = run(Some(&model), None, u8::MAX);
        let (c, code) = result.unwrap();
        // Signs in with the captcha it read, the latest one.
        assert_eq!((c.token.as_str(), code.as_deref(), rerolls), ("t3", Some("code3"), 3));
        assert_eq!(*model.seen.lock().unwrap(), vec![0, 1, 2, 3]);
    }

    #[test]
    fn asks_a_person_only_after_every_reroll() {
        let (model, person) = (picky(99), picky(CAPTCHA_REROLLS as u8));
        let (result, rerolls) = run(Some(&model), Some(&person), u8::MAX);
        let (c, code) = result.unwrap();
        assert_eq!(rerolls as usize, CAPTCHA_REROLLS);
        assert_eq!(model.seen.lock().unwrap().len(), CAPTCHA_REROLLS + 1);
        assert_eq!((c.token, code), (format!("t{CAPTCHA_REROLLS}"), Some(format!("code{CAPTCHA_REROLLS}"))));
    }

    #[test]
    fn gives_up_without_a_person() {
        let model = picky(99);
        assert_eq!(run(Some(&model), None, u8::MAX).0.unwrap_err(), FetchError::CaptchaUnsolved);
        assert_eq!(run(None, None, u8::MAX).0.unwrap_err(), FetchError::CaptchaUnsolved);
    }

    #[test]
    fn signs_in_without_a_code_when_no_captcha_is_shown() {
        let model = picky(99);
        // WE didn't want a code at all.
        let (c, code) = run(Some(&model), None, 0).0.unwrap();
        assert_eq!((c.token.as_str(), code), ("t0", None));
        // Or stopped wanting one after a reroll.
        let (c, code) = run(Some(&model), None, 2).0.unwrap();
        assert_eq!((c.token.as_str(), code), ("t2", None));
    }

    #[test]
    fn finds_owner_name() {
        let body = json!({"customer": {"custName": "MOSTAFA HASSAN ALI"}, "subscriber": {"subscriberId": 1}});
        assert_eq!(owner_name(&body, "0223584417").as_deref(), Some("Mostafa Hassan Ali"));
        let body = json!({"subscriber": {"firstName": "Mostafa", "lastName": "Ali"}});
        assert_eq!(owner_name(&body, "0223584417").as_deref(), Some("Mostafa Ali"));
        assert_eq!(owner_name(&json!({"account": {"acctName": "0223584417"}}), "0223584417"), None);
    }
}
