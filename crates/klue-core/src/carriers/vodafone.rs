//! Vodafone Egypt mobile lines, through the web.vodafone.com.eg Keycloak login and DXL API.
//!
//! Sign-in posts the number and password to Keycloak's login form, then trades the code from
//! the `/ar/KClogin` redirect for an access token. Usage comes from `usageConsumptionReport`;
//! the plan name, the Flex bundle's state (`pim/product`) and payments are optional extras.
//! The plan and the Flex page are read in Arabic too, for the plan's Arabic name.
//!
//! The report adds a bundle's extras into it: the rollover from the last cycle and extra quotas
//! given with an upgrade show as one bucket. The product inventory (`pim/product`, the internet's
//! `MIProfile` and the Flex page's) counts each on its own, so the bucket is split into them when
//! the counts add up. `usagemng/usage?@type=DetailedAggregated` says what was used on calls and
//! messages, which the web app shows as "Consumption".
//!
//! The token's `userInfo` claim has the line's profile. Its signature isn't checked: it
//! comes straight from Vodafone over TLS and is only read.

use std::collections::HashMap;

use base64::Engine;
use chrono::{DateTime, Utc};
use rand::Rng;
use regex::Regex;
use serde_json::Value;
use wreq::header::{ACCEPT, ACCEPT_LANGUAGE, CONTENT_TYPE, LOCATION, ORIGIN, REFERER};

use super::FetchContext;
use crate::{
    Bundle, BundleKind, BundleState, Consumption, FetchError, LineType, Unit, Usage,
    format::{self, tidy_name},
    http, json as j,
    model::{LineInfo, Payment, PaymentKind, assign_keys, order_groups},
    store::Lang,
};

const BASE: &str = "https://web.vodafone.com.eg";
const OIDC: &str = "https://web.vodafone.com.eg/auth/realms/vf-realm/protocol/openid-connect";
const REDIRECT_URI: &str = "https://web.vodafone.com.eg/ar/KClogin";
const HTML_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,image/webp,image/apng,*/*;q=0.8";

pub async fn fetch(number: &str, password: &str, ctx: &FetchContext<'_>) -> Result<Usage, FetchError> {
    let msisdn = crate::format::normalize(number, LineType::Mobile)?;
    let client = http::browser_client(crate::Carrier::Vodafone)?;

    // Login page.
    let nonce: String = (0..10).map(|_| rand::rng().random_range(b'a'..=b'z') as char).collect();
    let auth_url = format!(
        "{OIDC}/auth?client_id=website&redirect_uri={}&state={}&response_mode=query&response_type=code&scope=openid&nonce={nonce}&kc_locale=en",
        url::form_urlencoded::byte_serialize(REDIRECT_URI.as_bytes()).collect::<String>(),
        uuid::Uuid::new_v4(),
    );
    let page = get_following_redirects(&client, &auth_url).await?;
    let action = login_form_action(&page)
        .ok_or_else(|| FetchError::Unexpected("Vodafone's login page has no login form".into()))?;

    // Credentials. Success redirects to KClogin with the code.
    let resp = client
        .post(&action)
        .header(ACCEPT, HTML_ACCEPT)
        .header(ORIGIN, BASE)
        .header(REFERER, &auth_url)
        .form(&[("username", msisdn.as_str()), ("password", password)])
        .send()
        .await?;
    let location = resp.headers().get(LOCATION).and_then(|l| l.to_str().ok()).map(str::to_string);
    let code = match location.as_deref().and_then(|l| query_param(l, "code")) {
        Some(code) => code,
        None => return Err(login_error(&resp.text().await.unwrap_or_default())),
    };

    let resp = client
        .post(format!("{OIDC}/token"))
        .header(ACCEPT, "*/*")
        .header(ORIGIN, BASE)
        .header(REFERER, REDIRECT_URI)
        .form(&[
            ("code", code.as_str()),
            ("grant_type", "authorization_code"),
            ("client_id", "website"),
            ("redirect_uri", REDIRECT_URI),
        ])
        .send()
        .await?;
    let token = http::json_body(resp, "Vodafone token").await?;
    let access_token = j::text(&token["access_token"])
        .ok_or_else(|| FetchError::Unexpected("Vodafone didn't return an access token".into()))?;

    let claims = token_claims(&access_token);
    if let Some(claims) = &claims {
        ctx.dump("vf-claims", claims);
    }
    let mut profile = claims.as_ref().map(profile_from_claims).unwrap_or_default();
    if profile.name.is_none() {
        profile.name = userinfo_name(&client, &access_token).await;
    }

    // Usage.
    let resp = dxl_get(
        &client,
        &format!("{BASE}/services/dxl/usage/usageConsumptionReport?bucket.product.publicIdentifier={msisdn}&@type=aggregated"),
        &access_token,
        &msisdn,
    )
    .send()
    .await?;
    let report = http::json_body(resp, "Vodafone usage").await?;
    ctx.dump("vf-usage", &report);
    // The plan's name, which also names a Flex line's package, and what it costs.
    let (plan, plan_ar, plan_cost) = match &profile.plan_code {
        Some(code) => {
            let en = plan_info(&client, code, Lang::En, ctx).await;
            let ar = plan_info(&client, code, Lang::Ar, ctx).await;
            (en.as_ref().and_then(|p| p.name.clone()), ar.and_then(|p| p.name), en.and_then(|p| p.cost))
        }
        None => (None, None, None),
    };
    let payer = profile.user_id.clone().unwrap_or_else(|| msisdn.clone());

    // A bucket that adds products together is split by the product inventory: the internet's
    // for data, the Flex page's for Flexes. Only lines with such a bucket ask for it.
    let mut products = Vec::new();
    let mut names_ar = HashMap::new();
    let mut internet_page = None;
    if merges_products(&report, "data")
        && let Some(v) = product_inventory(&client, &access_token, &msisdn, "MIProfile", Lang::En, ctx).await
    {
        products.extend(parse_products(&v));
        internet_page = Some(v);
        if let Some(ar) = product_inventory(&client, &access_token, &msisdn, "MIProfile", Lang::Ar, ctx).await {
            names_ar.extend(product_names_ar(&ar));
        }
    }
    // Flex bundles can be borrowed or frozen; the Flex page says which, and until when.
    let flex_page = if has_bucket(&report, "flex") { flex_profile(&client, &access_token, &payer, Lang::En, ctx).await } else { None };
    let mut flex = flex_page.as_ref().and_then(parse_flex_status);
    let flex_split = flex_page.is_some() && merges_products(&report, "flex");
    if flex.as_ref().is_some_and(|f| f.plan.is_some()) || flex_split {
        let ar = flex_profile(&client, &access_token, &payer, Lang::Ar, ctx).await;
        if let Some(flex) = &mut flex {
            flex.plan_ar = ar.as_ref().and_then(parse_flex_status).and_then(|s| s.plan).and_then(|p| format::arabic(&p));
        }
        if flex_split && let Some(ar) = &ar {
            names_ar.extend(product_names_ar(ar));
        }
    }
    if flex_split && let Some(v) = &flex_page {
        products.extend(parse_products(v));
    }
    let mut usage = parse_usage_with(&report, profile.name.clone(), plan.as_deref(), plan_ar.as_deref(), &products, &names_ar, Utc::now())?;

    // Optional extras.
    usage.info = LineInfo {
        plan_ar: plan_ar.filter(|_| plan.is_some()),
        plan: plan.or_else(|| profile.tariff.clone()),
        speed: None,
        payment: profile.payment,
        status: profile.status.clone(),
        number: profile.msisdn.clone(),
        since: None,
        valid_until: None,
    };
    if let Some(flex) = &flex
        && usage.bundles.iter().any(|b| b.kind == BundleKind::Flex)
    {
        apply_flex_status(&mut usage, flex);
    }
    usage.renewal_egp = renewal_price(usage.package_name.as_deref(), plan_cost);
    usage.renewal_taxed_egp = usage.renewal_egp.and_then(|price| flex_page.iter().chain(&internet_page).find_map(|v| taxed_price(v, price)));
    usage.consumption = consumption(&client, &access_token, &msisdn, ctx).await;
    usage.payments = payment_history(&client, &access_token, &payer, ctx).await;
    Ok(usage)
}

/// What Vodafone lists a package at `price` for with taxes: its products have the price taken
/// from the balance (`OPT-IN`, 120) and the one paid for it (`OPT-IN-TAX`, 171.43).
fn taxed_price(products: &Value, price: f64) -> Option<f64> {
    let listed = |p: &Value, trigger: &str| {
        p["productPrice"].as_array()?.iter().find_map(|l| {
            let is = l["priceCharacteristic"].as_array()?.iter().any(|c| j::text(&c["name"]).as_deref() == Some("PriceTrigger") && j::text(&c["value"]).as_deref() == Some(trigger));
            is.then(|| j::num(&l["price"]["taxIncludedAmount"]["value"])).flatten()
        })
    };
    products
        .as_array()?
        .iter()
        .filter(|p| listed(p, "OPT-IN").is_some_and(|l| (l - price).abs() < 0.005))
        .find_map(|p| listed(p, "OPT-IN-TAX"))
        .filter(|t| *t > price && *t < price * 2.0)
}

/// What the package costs each time it renews, without taxes. Flex packages and bundles say so
/// in their names ("Flex 100", "New Plus Bundle 98 LE"); else the plan's cost. Fakka cards
/// are bought once, not renewed.
fn renewal_price(package: Option<&str>, plan_cost: Option<f64>) -> Option<f64> {
    static FLEX: std::sync::LazyLock<Option<Regex>> = std::sync::LazyLock::new(|| Regex::new(r"(?i)^flex\s+(\d+(?:\.\d+)?)\b").ok());
    static PRICED: std::sync::LazyLock<Option<Regex>> = std::sync::LazyLock::new(|| Regex::new(r"(?i)\b(\d+(?:\.\d+)?)\s*(?:LE|EGP)\b").ok());
    let from_name = package
        .map(str::trim)
        .filter(|p| !p.to_lowercase().starts_with("fakka"))
        .and_then(|p| FLEX.as_ref()?.captures(p).or_else(|| PRICED.as_ref()?.captures(p)))
        .and_then(|c| c[1].parse::<f64>().ok());
    from_name.or(plan_cost).filter(|p| *p > 0.0)
}

/// The Flex page's view of the line's Flex bundle (`isFlexTariff` in
/// `pim/product?@type=FlexFaceLiftProfile`).
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct FlexStatus {
    /// `None` for states that aren't shown ("grace": expired, waiting to renew).
    pub state: Option<BundleState>,
    /// `AFBFreezeDate`: when a borrowed bundle freezes unless it's paid.
    pub settle_by: Option<DateTime<Utc>>,
    /// The plan as the Flex page names it ("Flex 115"); fresher than [`plan_name`].
    pub plan: Option<String>,
    /// The same, in Arabic.
    pub plan_ar: Option<String>,
}

/// The `Accept-Language` the web app sends for `lang`.
fn accept_language(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "en-US,en;q=0.9",
        Lang::Ar => "AR",
    }
}

/// The Flex page's products: the Flex bundle's state, and each product's Flexes.
async fn flex_profile(client: &wreq::Client, access_token: &str, msisdn: &str, lang: Lang, ctx: &FetchContext<'_>) -> Option<Value> {
    let url = format!("{BASE}/services/dxl/pim/product?relatedParty.id={msisdn}&@type=FlexFaceLiftProfile");
    let resp = dxl_get_in(client, &url, access_token, msisdn, lang).send().await.ok()?;
    let v = http::json_body(resp, "Vodafone flex status")
        .await
        .inspect_err(|e| tracing::info!("Vodafone flex status unavailable: {e}"))
        .ok()?;
    ctx.dump(if lang == Lang::Ar { "vf-flex-ar" } else { "vf-flex" }, &v);
    Some(v)
}

/// The products of one kind on the line (`MIProfile` for the internet), as the web app's
/// bundle pages ask for them.
async fn product_inventory(client: &wreq::Client, access_token: &str, msisdn: &str, kind: &str, lang: Lang, ctx: &FetchContext<'_>) -> Option<Value> {
    let url = format!("{BASE}/services/dxl/pim/product?relatedParty.id={msisdn}&place.@referredType=Local&@type={kind}");
    let resp = dxl_get_in(client, &url, access_token, msisdn, lang).send().await.ok()?;
    let v = http::json_body(resp, "Vodafone products")
        .await
        .inspect_err(|e| tracing::info!("Vodafone products unavailable: {e}"))
        .ok()?;
    ctx.dump(&format!("vf-products-{}", if lang == Lang::Ar { "ar" } else { "en" }), &v);
    Some(v)
}

/// What the line used on calls and messages: the web app's "Consumption".
async fn consumption(client: &wreq::Client, access_token: &str, msisdn: &str, ctx: &FetchContext<'_>) -> Option<Consumption> {
    let url = format!("{BASE}/services/dxl/usagemng/usage?@type=DetailedAggregated&relatedParty.id={msisdn}");
    let resp = dxl_get(client, &url, access_token, msisdn).send().await.ok()?;
    let v = http::json_body(resp, "Vodafone consumption")
        .await
        .inspect_err(|e| tracing::info!("Vodafone consumption unavailable: {e}"))
        .ok()?;
    ctx.dump("vf-consumption", &v);
    parse_consumption(&v)
}

/// Each kind's quantity is `usageCharacteristic`'s "quantity", and what it took from the
/// balance `ratedProductUsage`'s amount. Calls add up every network (`VOICE_ONNET`,
/// `VOICE_XNET`, `VOICE_NATIONAL`, plain `VOICE`, and their `_EXTRA`s), as the web app does;
/// they're minutes on Flex lines too, where they cost Flexes rather than money. The internet's
/// figure (`MI`) isn't read: its unit isn't known.
pub(crate) fn parse_consumption(v: &Value) -> Option<Consumption> {
    let add = |slot: &mut Option<f64>, x: f64| *slot = Some(slot.unwrap_or(0.0) + x);
    let mut out = Consumption::default();
    for item in v.as_array()? {
        let Some(kind) = j::text(&item["type"]).map(|t| t.to_ascii_uppercase()) else { continue };
        let characteristics = item["usageCharacteristic"].as_array();
        let quantity = characteristics
            .into_iter()
            .flatten()
            .find(|c| j::text(&c["name"]).is_some_and(|n| n.eq_ignore_ascii_case("quantity")))
            .or_else(|| characteristics.and_then(|c| c.first()))
            .and_then(|c| j::num(&c["value"]));
        let Some(quantity) = quantity.filter(|q| *q >= 0.0) else { continue };
        let charged = j::num(&item["ratedProductUsage"][0]["taxIncludedRatingAmount"]).filter(|a| *a >= 0.0);
        if kind.starts_with("VOICE") {
            add(&mut out.calls, quantity);
            if kind.starts_with("VOICE_ONNET") {
                add(&mut out.calls_onnet, quantity);
            }
            if let Some(egp) = charged {
                add(&mut out.calls_egp, egp);
            }
        } else if kind.starts_with("SMS") {
            add(&mut out.sms, quantity);
        }
    }
    out.calls_egp = out.calls_egp.map(|e| (e * 100.0).round() / 100.0);
    (out.calls.is_some() || out.sms.is_some()).then_some(out)
}

pub(crate) fn parse_flex_status(v: &Value) -> Option<FlexStatus> {
    let characteristic = |p: &Value, name: &str| {
        p["characteristic"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|c| j::text(&c["name"]).is_some_and(|n| n.eq_ignore_ascii_case(name)))
            .map(|c| c["value"].clone())
    };
    let tariff = v
        .as_array()?
        .iter()
        .find(|p| characteristic(p, "isFlexTariff").and_then(|y| j::text(&y)).is_some_and(|y| y.eq_ignore_ascii_case("y")))?;
    let state = j::text(&tariff["status"]).and_then(|s| {
        if s.eq_ignore_ascii_case("active") { Some(BundleState::Active) } else { state_named(&s) }
    });
    let settle_by = characteristic(tariff, "AFBFreezeDate").and_then(|d| j::iso_datetime(&d).or_else(|| j::epoch_ms(&d)));
    Some(FlexStatus { state, settle_by, plan: j::text(&tariff["productSpecification"]["name"]), plan_ar: None })
}

/// The Flex page wins over the usage report for the Flex bundle's state and the plan.
/// Only a borrowed bundle keeps a settle-by date.
pub(crate) fn apply_flex_status(usage: &mut Usage, flex: &FlexStatus) {
    if let Some(plan) = &flex.plan {
        usage.package_name = Some(plan.clone());
        usage.package_name_ar = flex.plan_ar.clone();
        usage.info.plan = Some(plan.clone());
        usage.info.plan_ar = flex.plan_ar.clone();
    }
    let Some(bundle) = plan_flex_bundle(&mut usage.bundles) else {
        return;
    };
    if flex.plan.is_some() {
        bundle.name_ar = flex.plan_ar.clone();
    }
    if let Some(state) = flex.state {
        bundle.state = state;
    }
    bundle.settle_by = flex.settle_by.filter(|_| bundle.state == BundleState::Borrowed);
}

/// A Flex plan's own bundle: the largest Flex one.
fn plan_flex_bundle(bundles: &mut [Bundle]) -> Option<&mut Bundle> {
    bundles.iter_mut().filter(|b| b.kind == BundleKind::Flex).max_by(|a, b| a.total.total_cmp(&b.total))
}

/// A DXL request with the web app's headers.
fn dxl_get(client: &wreq::Client, url: &str, access_token: &str, msisdn: &str) -> wreq::RequestBuilder {
    dxl_get_in(client, url, access_token, msisdn, Lang::En)
}

/// [`dxl_get`] in `lang`.
fn dxl_get_in(client: &wreq::Client, url: &str, access_token: &str, msisdn: &str, lang: Lang) -> wreq::RequestBuilder {
    client
        .get(url)
        .header("msisdn", msisdn)
        .header("clientId", "WebsiteConsumer")
        .bearer_auth(access_token)
        .header(ACCEPT, "application/json")
        .header(CONTENT_TYPE, "application/json")
        .header(ACCEPT_LANGUAGE, accept_language(lang))
        .header(ORIGIN, BASE)
        .header(REFERER, REDIRECT_URI)
}

/// `@type` and `useCase` of the web app's "Recharge & bills history" request.
const PAYMENTS_TYPE: &str = "creditCardHistory";

/// Card top-ups. `payer` is the token's `userInfo.userId`, else its `msisdn`.
async fn payment_history(client: &wreq::Client, access_token: &str, payer: &str, ctx: &FetchContext<'_>) -> Option<Vec<Payment>> {
    let url = format!("{BASE}/services/dxl/paymentmng/payment?payer.id={payer}&@type={PAYMENTS_TYPE}");
    let resp = dxl_get(client, &url, access_token, payer)
        .header("useCase", PAYMENTS_TYPE)
        .header("api_id", "WEB")
        .send()
        .await
        .ok()?;
    match http::json_body(resp, "Vodafone payments").await {
        Ok(v) => {
            ctx.dump("vf-payments", &v);
            let payments = parse_payments(&v);
            if payments.is_none() {
                tracing::info!("Vodafone payment history isn't a list; leaving it out");
            }
            payments
        }
        Err(e) => {
            tracing::info!("Vodafone payment history unavailable: {e}");
            None
        }
    }
}

/// `paymentmng/payment`, amounts in piastres. With no payments in its 90-day window
/// Vodafone returns an error object with `reason: "No Data Found"`.
pub(crate) fn parse_payments(v: &Value) -> Option<Vec<Payment>> {
    if j::text(&v["reason"]).is_some_and(|r| r.eq_ignore_ascii_case("no data found")) {
        return Some(Vec::new());
    }
    let mut out: Vec<Payment> = v
        .as_array()?
        .iter()
        .filter_map(|p| {
            let at = j::iso_datetime(&p["paymentDate"])?;
            let amount = j::num(&p["amount"]["value"])? / 100.0;
            let card = j::text(&p["paymentMethod"]["id"])
                .and_then(|id| {
                    let last4: String = id.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
                    (last4.len() >= 4).then(|| format!("Card •••• {}", &last4[last4.len() - 4..]))
                });
            let kind = j::text(&p["paymentItem"][0]["@type"]).map(|t| humanize(&t));
            Some(Payment { at, amount_egp: amount, method: card.or(kind), method_ar: None, channel: None, channel_ar: None, reference: j::text(&p["id"]), balance_after: None })
        })
        .collect();
    out.sort_by_key(|p| std::cmp::Reverse(p.at));
    Some(out)
}

/// The plan from the content API, by `serviceClassCode`.
struct Plan {
    /// "Worry Free 14 PT". In Arabic, only if the name really is Arabic.
    name: Option<String>,
    /// What it costs a month without taxes ("100 EGP"); a tariff without a fee says "N/A".
    cost: Option<f64>,
}

async fn plan_info(client: &wreq::Client, code: &str, lang: Lang, ctx: &FetchContext<'_>) -> Option<Plan> {
    let segment = if lang == Lang::Ar { "ar" } else { "en" };
    let url = format!("{BASE}/o/VodafoneDDLRecordRest/records/get/{segment}/233987/PlanID/{code}");
    let resp = client.get(url).header(ACCEPT, "application/json").header(REFERER, BASE).send().await.ok()?;
    let v = http::json_body(resp, "Vodafone plan").await.ok()?;
    ctx.dump(if lang == Lang::Ar { "vf-plan-ar" } else { "vf-plan" }, &v);
    Some(Plan { name: parse_plan_name(&v, lang), cost: parse_plan_cost(&v) })
}

fn parse_plan_cost(v: &Value) -> Option<f64> {
    static NUMBER: std::sync::LazyLock<Option<Regex>> = std::sync::LazyLock::new(|| Regex::new(r"(\d+(?:\.\d+)?)").ok());
    let text = j::text(&v["PlanCost"]).or_else(|| j::text(&v["eDesc"]["PlanCost"]))?;
    NUMBER.as_ref()?.captures(&text)?[1].parse().ok().filter(|c: &f64| *c > 0.0)
}

fn parse_plan_name(v: &Value, lang: Lang) -> Option<String> {
    let name = j::text(&v["PlanName"]).or_else(|| j::text(&v["eDesc"]["PlanName"])).filter(|n| n != "N/A");
    match lang {
        Lang::En => name,
        Lang::Ar => name.and_then(|n| format::arabic(&n)),
    }
}

async fn get_following_redirects(client: &wreq::Client, url: &str) -> Result<String, FetchError> {
    let mut url = url.to_string();
    for _ in 0..5 {
        let resp = client.get(&url).header(ACCEPT, HTML_ACCEPT).send().await?;
        if resp.status().is_redirection() {
            let next = resp.headers().get(LOCATION).and_then(|l| l.to_str().ok()).unwrap_or_default();
            url = url::Url::parse(&url)
                .and_then(|base| base.join(next))
                .map_err(|e| FetchError::Unexpected(format!("bad redirect: {e}")))?
                .to_string();
            continue;
        }
        return Ok(resp.text().await?);
    }
    Err(FetchError::Unexpected("too many redirects on Vodafone's login page".into()))
}

/// The `action` of Keycloak's `<form id="kc-form-login">`.
fn login_form_action(html: &str) -> Option<String> {
    let form = Regex::new(r#"(?is)<form\b[^>]*\bid\s*=\s*["']kc-form-login["'][^>]*>"#).ok()?.find(html)?;
    let action = Regex::new(r#"(?is)\baction\s*=\s*["']([^"']+)["']"#).ok()?.captures(form.as_str())?;
    Some(action[1].replace("&amp;", "&"))
}

fn query_param(url: &str, name: &str) -> Option<String> {
    let parsed = url::Url::parse(url).or_else(|_| url::Url::parse(BASE).and_then(|b| b.join(url))).ok()?;
    parsed.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned())
}

/// A failed sign-in re-renders the login page with a message.
fn login_error(html: &str) -> FetchError {
    let message = Regex::new(r#"(?is)<span[^>]*(?:id\s*=\s*["']input-error["']|class\s*=\s*["'][^"']*kc-feedback-text[^"']*["'])[^>]*>(.*?)</span>"#)
        .ok()
        .and_then(|re| re.captures(html).map(|c| c[1].trim().to_string()))
        .map(|m| Regex::new(r"<[^>]+>").map(|tags| tags.replace_all(&m, "").trim().to_string()).unwrap_or(m))
        .filter(|m| !m.is_empty());
    match message {
        Some(m) if m.to_lowercase().contains("invalid") || m.to_lowercase().contains("password") => FetchError::BadCredentials,
        Some(m) => FetchError::Carrier(m),
        None if html.contains("kc-form-login") => FetchError::BadCredentials,
        None => FetchError::Unexpected("Vodafone didn't redirect after sign-in".into()),
    }
}

/// The JWT's claims. The signature isn't checked (see the module docs).
fn token_claims(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// The line's profile, from the token.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Profile {
    pub name: Option<String>,
    pub msisdn: Option<String>,
    /// How DXL calls address the line: `userId`, else `msisdn`.
    pub user_id: Option<String>,
    pub payment: Option<PaymentKind>,
    pub status: Option<String>,
    /// Rate plan code (`serviceClassCode`), for [`plan_name`].
    pub plan_code: Option<String>,
    /// Plan label for when [`plan_name`] fails.
    pub tariff: Option<String>,
}

pub(crate) fn profile_from_claims(claims: &Value) -> Profile {
    let info = &claims["userInfo"];
    let full = [j::text(&info["firstName"]), j::text(&info["lastName"])].into_iter().flatten().collect::<Vec<_>>().join(" ");
    let kind = j::text(&info["contractType"]).or_else(|| j::text(&info["customerType"])).unwrap_or_default().to_ascii_lowercase();
    Profile {
        name: tidy_name(&full).or_else(|| name_from_claims(claims)),
        msisdn: j::text(&info["msisdn"]),
        user_id: [&info["userId"], &info["msisdn"]]
            .into_iter()
            .filter_map(j::text)
            .find(|id| id.chars().all(|c| c.is_ascii_digit())),
        payment: match kind.as_str() {
            "prepaid" => Some(PaymentKind::Prepaid),
            "postpaid" => Some(PaymentKind::Postpaid),
            _ => None,
        },
        status: j::text(&info["contractStatus"]).map(|s| humanize(&s)),
        plan_code: j::text(&info["serviceClassCode"]),
        tariff: j::text(&info["serviceClassName"]).map(|s| humanize(&s)),
    }
}

/// `SOME_CODE_name` -> `Some code name`.
fn humanize(raw: &str) -> String {
    let words = raw.replace('_', " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = if words.chars().any(|c| c.is_ascii_lowercase()) { words } else { words.to_lowercase() };
    let mut cs = lower.chars();
    cs.next().map(|f| f.to_uppercase().collect::<String>() + cs.as_str()).unwrap_or_default()
}

async fn userinfo_name(client: &wreq::Client, access_token: &str) -> Option<String> {
    let resp = client.get(format!("{OIDC}/userinfo")).bearer_auth(access_token).header(ACCEPT, "application/json").send().await.ok()?;
    name_from_claims(&http::json_body(resp, "Vodafone userinfo").await.ok()?)
}

fn name_from_claims(claims: &Value) -> Option<String> {
    let joined = [j::text(&claims["given_name"]), j::text(&claims["family_name"])]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    j::text(&claims["name"])
        .and_then(|n| tidy_name(&n))
        .or_else(|| tidy_name(&joined))
}

/// Fakka/Mared cards don't report their size: EGP -> (units, days).
const FAKKA_CARDS: [(&str, f64, u32); 4] = [("26", 750.0, 10), ("19.5", 550.0, 7), ("16.5", 425.0, 6), ("13", 300.0, 2)];

/// `plan` is the plan's display name. A Flex line's package is its plan ("Flex 100"):
/// the flex bucket can be called something else, like "AFB Freeze Quota" while frozen.
#[cfg(test)]
pub(crate) fn parse_usage(
    report: &Value,
    owner_name: Option<String>,
    plan: Option<&str>,
    plan_ar: Option<&str>,
    now: DateTime<Utc>,
) -> Result<Usage, FetchError> {
    parse_usage_with(report, owner_name, plan, plan_ar, &[], &HashMap::new(), now)
}

/// [`parse_usage`], splitting a bucket that adds products together into them when the product
/// inventory's `products` add up to it. `names_ar` has their Arabic names, by id.
pub(crate) fn parse_usage_with(
    report: &Value,
    owner_name: Option<String>,
    plan: Option<&str>,
    plan_ar: Option<&str>,
    products: &[ProductQuota],
    names_ar: &HashMap<String, String>,
    now: DateTime<Utc>,
) -> Result<Usage, FetchError> {
    let items = report
        .as_array()
        .ok_or_else(|| FetchError::Unexpected("Vodafone's usage report isn't a list".into()))?;
    let mut balance_egp = None;
    let mut owed_egp = 0.0;
    let mut tariff_name = None;
    // Each bucket's bundles: one, or the products it adds together.
    let mut groups: Vec<Vec<Bundle>> = Vec::new();

    for item in items {
        let kind_raw = item["@type"].as_str().unwrap_or_default().to_ascii_lowercase();
        for bucket in item["bucket"].as_array().into_iter().flatten() {
            let product = product_name(bucket);
            if kind_raw == "tariff" {
                tariff_name = tariff_name.or(product);
                for bal in bucket["bucketBalance"].as_array().into_iter().flatten() {
                    if bal["@type"].as_str().is_some_and(|t| t.eq_ignore_ascii_case("remaining")) {
                        balance_egp = j::num(&bal["remainingValue"]["amount"]).map(|a| (a * 100.0).round() / 100.0);
                    }
                }
                continue;
            }
            let balance = &bucket["bucketBalance"][0];
            let units = balance["remainingValue"]["units"].as_str().unwrap_or_default();
            let usage_type = bucket["usageType"].as_str().unwrap_or_default().to_ascii_lowercase();
            // What the line owes, e.g. for a borrowed bundle.
            if usage_type == "negativebalance" {
                if let Some(amount) = j::num(&balance["remainingValue"]["amount"]).filter(|a| *a < 0.0) {
                    owed_egp -= amount * money_factor(units);
                }
                continue;
            }
            if is_internal_counter(&kind_raw, &usage_type, units) {
                continue;
            }
            let Some(remaining) = j::num(&balance["remainingValue"]["amount"]) else { continue };
            if remaining <= 0.0 && is_grace_counter(bucket) {
                continue;
            }
            let used = j::num(&bucket["bucketCounter"][0]["value"]["amount"]).unwrap_or(0.0);
            let (unit, factor) = unit_of(units);
            let mut total = remaining + used;
            if kind_raw == "fakka_and_mared"
                && let Some(card_units) = product.as_deref().and_then(fakka_card_units) {
                    total = total.max(card_units);
                }
            if total <= 0.0 {
                continue;
            }
            // MBs that can be used as minutes ("Megabytes to Minutes"): not internet.
            let conversion = usage_type == "mbs_to_minutes";
            let kind = match kind_raw.as_str() {
                _ if conversion => BundleKind::Other,
                "data" => BundleKind::Data,
                "flex" => BundleKind::Flex,
                "voice" | "minutes" | "mins" | "onnet" | "offnet" => BundleKind::Minutes,
                "sms" => BundleKind::Sms,
                k if k.contains("social") => BundleKind::Social,
                _ if matches!(unit, Unit::Gb | Unit::Mb) => BundleKind::Addon,
                _ => BundleKind::Other,
            };
            let valid = if balance["validFor"].is_object() { &balance["validFor"] } else { &bucket["validFor"] };
            let named = if conversion { Some("Megabytes to minutes".to_string()) } else { bucket_name(bucket) };
            let bundle = Bundle {
                key: String::new(),
                kind,
                name_ar: match &named {
                    _ if conversion => Some("تحويل الميجابايتس لدقائق".into()),
                    Some(name) => fakka_card_ar(name),
                    None => default_name_ar(kind, &kind_raw).map(str::to_string),
                },
                name: named.unwrap_or_else(|| default_name(kind, &kind_raw)),
                unit,
                total: total * factor,
                remaining: remaining * factor,
                starts_at: j::iso_datetime(&valid["startDateTime"]),
                expires_at: j::iso_datetime(&valid["endDateTime"]),
                state: bucket_state(bucket),
                settle_by: None,
                parts: Vec::new(),
            };
            groups.push(split(&bundle, &bucket_products(bucket), products, names_ar).unwrap_or_else(|| vec![bundle]));
        }
    }

    order_groups(&mut groups);
    let mut bundles: Vec<Bundle> = groups.into_iter().flatten().collect();
    assign_keys(&mut bundles);

    // Package name: the tariff bucket, else the plan (Flex lines), else a bundle. The plan's
    // Arabic name only fits a tariff with the same name.
    let has_flex = bundles.iter().any(|b| b.kind == BundleKind::Flex);
    let with_plan_ar = |name: &str| (name.to_string(), plan_ar.filter(|_| plan == Some(name)).map(str::to_string));
    let named = match (tariff_name, plan.filter(|_| has_flex)) {
        (Some(tariff), _) => Some(with_plan_ar(&tariff)),
        (None, plan) => plan.map(with_plan_ar),
    };
    // A Flex line's Flex bundle is the plan's quota, so it takes the plan's Arabic name.
    if has_flex
        && let Some((_, Some(ar))) = &named
        && let Some(flex) = plan_flex_bundle(&mut bundles)
    {
        flex.name_ar = Some(ar.clone());
    }

    let main = bundles.first().ok_or_else(|| FetchError::Unexpected("Vodafone returned no bundles for this line".into()))?;
    let flex = bundles.iter().find(|b| b.kind == BundleKind::Flex);
    let (package_name, package_name_ar) = named
        .or_else(|| flex.map(|b| (b.name.clone(), b.name_ar.clone())))
        .unwrap_or_else(|| (main.name.clone(), main.name_ar.clone()));
    let renews_at = main
        .expires_at
        .or_else(|| bundles.iter().find_map(|b| b.expires_at));
    Ok(Usage {
        owner_name,
        package_name: Some(package_name),
        package_name_ar,
        balance_egp,
        owed_egp: (owed_egp > 0.0).then(|| (owed_egp * 100.0).round() / 100.0),
        renewal_egp: None,
        renewal_taxed_egp: None,
        fees: Vec::new(),
        landline: None,
        subscribed_at: main.starts_at,
        renews_at,
        bundles,
        fetched_at: now,
        info: LineInfo::default(),
        payments: None,
        consumption: None,
    })
}

/// Internal counters, not quotas: the monetary pool in piastres ("ACP/RX", "Stamp Tax"...),
/// refund caps, and flags like "Mared/Trio Flex Flag".
fn is_internal_counter(kind_raw: &str, usage_type: &str, units: &str) -> bool {
    let units = units.trim().to_ascii_uppercase();
    matches!(usage_type, "monetary" | "money")
        || (kind_raw == "others" && usage_type == "units")
        || matches!(units.as_str(), "PT" | "PTS" | "PIASTER" | "PIASTERS" | "PIASTRES" | "MONEY")
}

/// EGP per unit: Vodafone counts money in piastres ("PT") or pounds ("LE").
fn money_factor(units: &str) -> f64 {
    match units.trim().to_ascii_uppercase().as_str() {
        "PT" | "PTS" | "PIASTER" | "PIASTERS" | "PIASTRES" => 0.01,
        _ => 1.0,
    }
}

/// `"Status": "borrowed"` or `"frozen"`, on the bucket or on its product.
fn bucket_state(bucket: &Value) -> BundleState {
    let from_products = bucket["product"].as_array().into_iter().flatten().flat_map(|p| {
        p["characteristics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| j::text(&c["characteristicName"]).is_some_and(|n| n.eq_ignore_ascii_case("status")))
            .filter_map(|c| j::text(&c["characteristicValue"]))
    });
    j::text(&bucket["Status"]).into_iter().chain(from_products).find_map(|s| state_named(&s)).unwrap_or_default()
}

/// `None` for states treated as usable.
fn state_named(status: &str) -> Option<BundleState> {
    match status.trim().to_ascii_lowercase().as_str() {
        "borrowed" => Some(BundleState::Borrowed),
        "frozen" => Some(BundleState::Frozen),
        _ => None,
    }
}

/// `Grace_Flex` buckets (`DataFlexes`/`VoiceFlexes`) count flexes used on credit while a
/// bundle is borrowed or frozen; the bundle itself has the quota.
fn is_grace_counter(bucket: &Value) -> bool {
    bucket["product"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|p| [j::text(&p["id"]), j::text(&p["name"])])
        .flatten()
        .any(|s| s.eq_ignore_ascii_case("grace_flex"))
}

/// The names of the products a bucket lists.
fn bucket_products(bucket: &Value) -> Vec<String> {
    match &bucket["product"] {
        Value::Array(items) => items.iter().filter_map(|p| j::text(&p["name"])).collect(),
        other => j::text(&other["name"]).or_else(|| j::text(&bucket["name"])).into_iter().collect(),
    }
}

/// A bucket can list the plan's bundle with its extras (a rollover, an extra quota given with
/// an upgrade); the bundle names it.
fn bucket_name(bucket: &Value) -> Option<String> {
    let names = bucket_products(bucket);
    let pick = names
        .iter()
        .find(|n| !is_extra(n))
        .or_else(|| names.iter().find(|n| !n.to_ascii_lowercase().contains("rollover")))
        .or(names.first())?;
    clean_name(pick)
}

/// Rollovers, upgrade quotas and gifts: what comes with a bundle, not the bundle.
fn is_extra(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["rollover", "upgrade", "extra quota", "gift", "bonus"].iter().any(|w| name.contains(w))
}

/// Drops suffixes like "(Flex inactive/Mass)" and spaces dashes.
fn clean_name(raw: &str) -> Option<String> {
    let without_note = Regex::new(r"\s*\([^)]*\)\s*$").map(|re| re.replace(raw, "").into_owned()).unwrap_or_else(|_| raw.to_string());
    let spaced = Regex::new(r"\s*-\s*").map(|re| re.replace_all(&without_note, " - ").into_owned()).unwrap_or(without_note);
    let name = if spaced.contains('_') { humanize(&spaced) } else { spaced };
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}

/// One product's own quota in the product inventory (`pim/product`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ProductQuota {
    pub id: String,
    /// `productSpecification.name`.
    pub name: Option<String>,
    pub description: Option<String>,
    pub role: Role,
    pub unit: Unit,
    pub remaining: f64,
    pub used: f64,
    pub total: f64,
    pub starts_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub frozen: bool,
}

/// What a product is to its bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// The plan's own bundle (`@type` "basic").
    Plan,
    /// What was left of the last cycle.
    Rollover,
    /// An extra quota: given with an upgrade, a gift.
    Extra,
}

/// The quotas in a product inventory: "Data" terms in MB or GB, and Flexes. Not money, not
/// "MBs_to_Minutes", not the `DataFlexes`/`VoiceFlexes` grace counters.
pub(crate) fn parse_products(v: &Value) -> Vec<ProductQuota> {
    let mut out = Vec::new();
    for p in v.as_array().into_iter().flatten() {
        for term in p["productTerm"].as_array().into_iter().flatten() {
            let quota = &term["quota"];
            let kind = j::text(&term["@type"]).or_else(|| j::text(&term["@baseType"])).unwrap_or_default();
            let units = j::text(&quota["units"]).unwrap_or_default();
            let (unit, factor) = unit_of(&units);
            let wanted = match unit {
                Unit::Mb | Unit::Gb => kind.eq_ignore_ascii_case("data"),
                Unit::Flex => units.eq_ignore_ascii_case("flex") || units.eq_ignore_ascii_case("flexes"),
                _ => false,
            };
            let (Some(remaining), Some(total)) = (j::num(&quota["amount"]), j::num(&quota["total"])) else { continue };
            if !wanted || total <= 0.0 || remaining < 0.0 {
                continue;
            }
            let used = j::num(&quota["consumed"]).unwrap_or(total - remaining).max(0.0);
            let name = j::text(&p["productSpecification"]["name"]);
            let description = j::text(&p["description"]);
            let product_type = j::text(&p["@type"]).unwrap_or_default();
            let rollover = [name.as_deref(), description.as_deref(), Some(product_type.as_str()), j::text(&term["name"]).as_deref()]
                .into_iter()
                .flatten()
                .any(|s| s.to_ascii_lowercase().contains("rollover"));
            let role = if rollover {
                Role::Rollover
            } else if product_type.eq_ignore_ascii_case("basic") {
                Role::Plan
            } else {
                Role::Extra
            };
            let valid = &term["validFor"];
            let when = |v: &Value| j::epoch_ms(v).or_else(|| j::iso_datetime(v));
            out.push(ProductQuota {
                id: j::text(&p["id"]).or_else(|| j::text(&p["productOffering"]["id"])).or_else(|| name.clone()).unwrap_or_default(),
                name,
                description,
                role,
                unit,
                remaining: remaining * factor,
                used: used * factor,
                total: total * factor,
                starts_at: when(&valid["startDateTime"]),
                expires_at: when(&valid["endDateTime"]),
                frozen: j::text(&p["status"]).is_some_and(|s| s.eq_ignore_ascii_case("frozen")),
            });
        }
    }
    out
}

/// Product names by id, from the inventory read in Arabic, where Vodafone has them in Arabic.
pub(crate) fn product_names_ar(v: &Value) -> HashMap<String, String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let id = j::text(&p["id"]).or_else(|| j::text(&p["productOffering"]["id"]))?;
            let name = j::text(&p["productSpecification"]["name"]).or_else(|| j::text(&p["description"])).and_then(|n| format::arabic(&n))?;
            Some((id, name))
        })
        .collect()
}

/// Whether the report has a bucket of this kind (its `@type`, as "data" or "flex").
fn has_bucket(report: &Value, kind: &str) -> bool {
    report.as_array().into_iter().flatten().any(|item| {
        j::text(&item["@type"]).is_some_and(|t| t.eq_ignore_ascii_case(kind)) && item["bucket"].as_array().is_some_and(|b| !b.is_empty())
    })
}

/// Whether a bucket of this kind adds several products together.
fn merges_products(report: &Value, kind: &str) -> bool {
    report.as_array().into_iter().flatten().any(|item| {
        j::text(&item["@type"]).is_some_and(|t| t.eq_ignore_ascii_case(kind)) && item["bucket"].as_array().into_iter().flatten().any(|b| bucket_products(b).len() > 1)
    })
}

/// The products a bucket adds together, when `products` has them: as many as it lists or
/// fewer, whose quotas add up to its remaining and used amounts one way only. The plan's own
/// comes first, with the bucket's name and kind; the rest are add-ons.
fn split(bundle: &Bundle, listed: &[String], products: &[ProductQuota], names_ar: &HashMap<String, String>) -> Option<Vec<Bundle>> {
    let data = |u: Unit| matches!(u, Unit::Mb | Unit::Gb);
    let candidates: Vec<&ProductQuota> = products.iter().filter(|p| if data(bundle.unit) { data(p.unit) } else { p.unit == bundle.unit }).collect();
    if listed.len() < 2 || candidates.len() < 2 || candidates.len() > 12 || !matches!(bundle.kind, BundleKind::Data | BundleKind::Flex | BundleKind::Addon) {
        return None;
    }
    let in_unit = |x: f64, unit: Unit| match (unit, bundle.unit) {
        (Unit::Gb, Unit::Mb) => x * 1024.0,
        (Unit::Mb, Unit::Gb) => x / 1024.0,
        _ => x,
    };
    let close = |a: f64, b: f64| (a - b).abs() <= (b.abs() * 0.005).max(1.0);
    let mut found: Option<Vec<&ProductQuota>> = None;
    for mask in 1u32..(1 << candidates.len()) {
        let n = mask.count_ones() as usize;
        if n < 2 || n > listed.len() {
            continue;
        }
        let parts: Vec<&ProductQuota> = candidates.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, p)| *p).collect();
        let remaining: f64 = parts.iter().map(|p| in_unit(p.remaining, p.unit)).sum();
        let used: f64 = parts.iter().map(|p| in_unit(p.used, p.unit)).sum();
        if close(remaining, bundle.remaining) && close(used, bundle.used()) {
            if found.is_some() {
                // Two ways to add up: unsure which, so it stays one bundle.
                return None;
            }
            found = Some(parts);
        }
    }
    let mut parts = found?;
    let lead = parts.iter().position(|p| p.role == Role::Plan).or_else(|| {
        parts.iter().enumerate().filter(|(_, p)| p.role != Role::Rollover).max_by(|a, b| a.1.total.total_cmp(&b.1.total)).map(|(i, _)| i)
    })?;
    let lead = parts.remove(lead);
    let mut out = vec![Bundle {
        total: in_unit(lead.total, lead.unit),
        remaining: in_unit(lead.remaining, lead.unit),
        name_ar: bundle.name_ar.clone().or_else(|| names_ar.get(&lead.id).cloned()),
        starts_at: lead.starts_at.or(bundle.starts_at),
        expires_at: lead.expires_at.or(bundle.expires_at),
        ..bundle.clone()
    }];
    let flex = bundle.unit == Unit::Flex;
    for p in parts {
        let rollover = p.role == Role::Rollover;
        let listed_name = listed.iter().find(|n| rollover && n.to_ascii_lowercase().contains("rollover")).and_then(|n| clean_name(n));
        let name = listed_name
            .or_else(|| p.name.as_deref().and_then(clean_name))
            .or_else(|| p.description.as_deref().and_then(clean_name))
            .unwrap_or_else(|| if rollover { "Rollover".into() } else { "Extra quota".into() });
        let name_ar = names_ar.get(&p.id).cloned().or_else(|| {
            Some(match (rollover, flex) {
                (true, true) => "فليكسات مترحلة",
                (true, false) => "ميجابايتس مترحلة",
                (false, _) => "كمية إضافية",
            }.to_string())
        });
        out.push(Bundle {
            key: String::new(),
            kind: BundleKind::Addon,
            name,
            name_ar,
            unit: bundle.unit,
            total: in_unit(p.total, p.unit),
            remaining: in_unit(p.remaining, p.unit),
            starts_at: p.starts_at.or(bundle.starts_at),
            expires_at: p.expires_at.or(bundle.expires_at),
            state: if p.frozen { BundleState::Frozen } else { BundleState::Active },
            settle_by: None,
            parts: Vec::new(),
        });
    }
    Some(out)
}

fn product_name(bucket: &Value) -> Option<String> {
    j::text(&bucket["product"][0]["name"])
        .or_else(|| j::text(&bucket["product"]["name"]))
        .or_else(|| j::text(&bucket["name"]))
}

/// "Fakka 19 LE" in Arabic, worded like Vodafone's own pages.
fn fakka_card_ar(name: &str) -> Option<String> {
    let price = Regex::new(r"^Fakka (\d+(?:\.\d+)?) LE$").ok()?.captures(name)?[1].to_string();
    Some(format!("فكة {price} جنيه"))
}

fn fakka_card_units(name: &str) -> Option<f64> {
    let price = Regex::new(r"(\d+(?:\.\d+)?)\s*LE").ok()?.captures(name)?[1].to_string();
    FAKKA_CARDS.iter().find(|(p, ..)| *p == price).map(|(_, units, _)| *units)
}

/// [`default_name`] in Arabic, in the words of Vodafone's `ar.json`.
fn default_name_ar(kind: BundleKind, raw: &str) -> Option<&'static str> {
    match kind {
        BundleKind::Data => Some("موبايل انترنت"),
        BundleKind::Flex => Some("فليكس"),
        BundleKind::Minutes => Some("دقائق"),
        BundleKind::Sms => Some("رسائل"),
        _ if raw == "fakka_and_mared" => Some("فكة"),
        _ => None,
    }
}

fn default_name(kind: BundleKind, raw: &str) -> String {
    match kind {
        BundleKind::Data => "Mobile data".into(),
        BundleKind::Flex => "Flex".into(),
        BundleKind::Minutes => "Minutes".into(),
        BundleKind::Sms => "SMS".into(),
        _ if raw == "fakka_and_mared" => "Fakka".into(),
        _ => {
            let mut s = raw.replace('_', " ");
            if let Some(f) = s.get_mut(0..1) {
                f.make_ascii_uppercase();
            }
            s
        }
    }
}

fn unit_of(units: &str) -> (Unit, f64) {
    match units.trim().to_ascii_uppercase().as_str() {
        "GB" | "GBS" | "GIGABYTE" | "GIGABYTES" => (Unit::Gb, 1.0),
        "MB" | "MBS" | "MEGABYTE" | "MEGABYTES" | "MEGA" => (Unit::Mb, 1.0),
        "KB" | "KBS" => (Unit::Mb, 1.0 / 1024.0),
        "MIN" | "MINS" | "MINUTE" | "MINUTES" => (Unit::Minutes, 1.0),
        "SEC" | "SECS" | "SECONDS" => (Unit::Minutes, 1.0 / 60.0),
        "SMS" | "MESSAGE" | "MESSAGES" => (Unit::Sms, 1.0),
        // "Flex", and Flex 5.0's split pools "DataFlexes" / "VoiceFlexes"
        u if u.contains("FLEX") => (Unit::Flex, 1.0),
        "EGP" | "LE" | "L.E" => (Unit::Egp, 1.0),
        _ => (Unit::Units, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_product_lists_its_price_with_taxes() {
        let price = |value: &str, trigger: &str| json!({ "price": { "taxIncludedAmount": { "value": value } }, "priceCharacteristic": [{ "name": "FrequencyUOM", "value": "Day" }, { "name": "PriceTrigger", "value": trigger }] });
        let products = json!([
            { "description": "Rollover", "productPrice": [price("0", "OPT-IN")] },
            { "description": "Stamp tax Credit Service", "productPrice": [] },
            { "description": "New Plus Bundle 120LE-6000Mega", "productPrice": [price("120", "OPT-IN"), price("171.43", "OPT-IN-TAX"), price("171.43", "OPT-IN-CARD")] },
        ]);
        assert_eq!(taxed_price(&products, 120.0), Some(171.43));
        assert_eq!(taxed_price(&products, 98.0), None, "another package's");
        assert_eq!(taxed_price(&json!({}), 120.0), None);
    }

    #[test]
    fn the_renewal_price_is_in_the_package_name_or_the_plan() {
        assert_eq!(renewal_price(Some("Flex 70"), None), Some(70.0));
        assert_eq!(renewal_price(Some("New Plus Bundle 98 LE - 4750Mega"), Some(5.0)), Some(98.0));
        // A frozen Flex line's package is named for the freeze; the plan says what it costs.
        assert_eq!(renewal_price(Some("AFB Freeze Quota"), Some(100.0)), Some(100.0));
        assert_eq!(renewal_price(Some("Fakka 5 LE"), None), None, "bought once");
        assert_eq!(renewal_price(Some("Worry Free 14 PT"), None), None);
        assert_eq!(parse_plan_cost(&json!({ "PlanCost": "100 EGP" })), Some(100.0));
        assert_eq!(parse_plan_cost(&json!({ "PlanCost": "N/A", "eDesc": { "PlanCost": "N/A" } })), None);
    }

    fn fixture(name: &str) -> Value {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn parses_usage_report() {
        let usage = parse_usage(&fixture("vf_usage.json"), Some("Mostafa".into()), None, None, Utc::now()).unwrap();
        assert_eq!(usage.balance_egp, Some(37.25));
        assert_eq!(usage.package_name.as_deref(), Some("Flex 70"));
        let main = usage.main().unwrap();
        assert_eq!(main.kind, BundleKind::Data);
        // Kept in the unit Vodafone states.
        assert_eq!((main.unit, main.total, main.remaining), (Unit::Mb, 12288.0, 6963.2));
        assert_eq!(usage.renews_at.unwrap().to_rfc3339(), "2026-12-01T21:59:59+00:00");
        assert_eq!(usage.subscribed_at.unwrap().to_rfc3339(), "2026-11-01T00:00:00+00:00");
        let flex = usage.bundles.iter().find(|b| b.kind == BundleKind::Flex).unwrap();
        assert_eq!((flex.remaining, flex.total, flex.unit), (1200.0, 2000.0, Unit::Flex));
        let fakka = usage.bundles.iter().find(|b| b.name.contains("26 LE")).unwrap();
        assert_eq!(fakka.total, 750.0);
    }

    #[test]
    fn keeps_units_and_drops_internal_counters() {
        let usage = parse_usage(&fixture("vf_usage_others.json"), None, Some("Worry Free 14 PT"), None, Utc::now()).unwrap();
        assert_eq!(usage.balance_egp, Some(12.5));
        // Not a Flex line: the package is the subscribed bundle, not the tariff.
        assert_eq!(usage.package_name.as_deref(), Some("New Plus Bundle 98 LE - 4750Mega"));
        assert_eq!(usage.owed_egp, None);
        assert!(usage.bundles.iter().all(|b| b.state == BundleState::Active));
        let main = usage.main().unwrap();
        assert_eq!(main.name, "New Plus Bundle 98 LE - 4750Mega");
        assert_eq!((main.unit, main.remaining, main.total), (Unit::Mb, 992.0, 4748.0));
        assert_eq!(main.expires_at.unwrap().to_rfc3339(), "2026-12-12T00:00:00+00:00");
        let names: Vec<_> = usage.bundles.iter().map(|b| b.name.as_str()).collect();
        // ACP/RX, the refund cap and the flag counter are dropped. MBs that can become minutes
        // aren't internet.
        assert_eq!(names, ["New Plus Bundle 98 LE - 4750Mega", "Megabytes to minutes"]);
        assert_eq!((usage.bundles[1].unit, usage.bundles[1].kind), (Unit::Mb, BundleKind::Other));
    }

    #[test]
    fn frozen_flex_line() {
        // Borrowed and frozen until settled: the bucket is "AFB Freeze Quota", flexes used on
        // credit are in Grace_Flex buckets, and the debt is a "Negative Balance" bucket.
        let report = fixture("vf_usage_flex_frozen.json");
        let usage = parse_usage(&report, None, Some("Flex 100"), None, Utc::now()).unwrap();
        assert_eq!(usage.package_name.as_deref(), Some("Flex 100"));
        assert_eq!(usage.balance_egp, Some(0.0));
        let rows: Vec<_> = usage.bundles.iter().map(|b| (b.name.as_str(), b.unit, b.remaining, b.total)).collect();
        assert_eq!(rows, [("AFB Freeze Quota", Unit::Flex, 4200.0, 5000.0), ("Fakka 19 LE", Unit::Units, 120.0, 425.0)]);
        assert_eq!(usage.main().unwrap().kind, BundleKind::Flex);
        // Frozen per the bucket's Status; the debt comes from "Negative Balance".
        assert_eq!(usage.main().unwrap().state, BundleState::Frozen);
        assert_eq!(usage.bundles[1].state, BundleState::Active);
        assert_eq!(usage.owed_egp, Some(104.5));
        assert_eq!(usage.renews_at.unwrap().to_rfc3339(), "2026-12-17T00:00:00+00:00");

        // Without the plan's name, the flex bucket's.
        let usage = parse_usage(&report, None, None, None, Utc::now()).unwrap();
        assert_eq!(usage.package_name.as_deref(), Some("AFB Freeze Quota"));

        // Grace flexes still to use would be shown, in flexes.
        let mut grace = report.clone();
        grace[3]["bucket"][0]["bucketBalance"][0]["remainingValue"]["amount"] = json!(50);
        let usage = parse_usage(&grace, None, None, None, Utc::now()).unwrap();
        let g = usage.bundles.iter().find(|b| b.name == "Grace Flex").unwrap();
        assert_eq!((g.unit, g.remaining, g.total), (Unit::Flex, 50.0, 750.0));
    }

    #[test]
    fn a_bucket_that_adds_extras_together_is_split_by_the_product_inventory() {
        let report = fixture("vf_usage_parts.json");
        let products = parse_products(&fixture("vf_products_mi.json"));
        // Megabytes to Minutes isn't internet, and the toggles have no quota.
        assert_eq!(products.iter().map(|p| (p.id.as_str(), p.role)).collect::<Vec<_>>(), [("MI_XC_ROLLOVER", Role::Rollover), ("467", Role::Extra), ("Plus_XC_98", Role::Plan)]);
        assert_eq!(products[2].expires_at.unwrap().to_rfc3339(), "2026-12-29T00:00:00+00:00");

        // Unsplit, the bucket is named for the plan's bundle, not the extra it lists first.
        let usage = parse_usage(&report, None, None, None, Utc::now()).unwrap();
        assert_eq!((usage.main().unwrap().name.as_str(), usage.main().unwrap().total), ("New Plus Bundle 98 LE - 4750Mega", 11500.0));

        let names_ar = HashMap::from([("467".to_string(), "كمية إضافية مع ترقية الباقة".to_string())]);
        let usage = parse_usage_with(&report, None, None, None, &products, &names_ar, Utc::now()).unwrap();
        let rows: Vec<_> = usage.bundles.iter().map(|b| (b.key.as_str(), b.kind, b.remaining, b.total)).collect();
        assert_eq!(
            rows,
            [
                ("new-plus-bundle-98-le-4750mega", BundleKind::Data, 4630.0, 4750.0),
                ("plus-rollover", BundleKind::Addon, 500.0, 2000.0),
                ("extra-quota-on-internet-bundle-upgrade", BundleKind::Addon, 4750.0, 4750.0),
                ("megabytes-to-minutes", BundleKind::Other, 590.0, 600.0),
            ]
        );
        // The plan's own stays the main quota, and the package; extras say what they are.
        assert_eq!(usage.package_name.as_deref(), Some("New Plus Bundle 98 LE - 4750Mega"));
        assert_eq!(usage.bundles[1].name_in(Lang::Ar), "ميجابايتس مترحلة");
        assert_eq!(usage.bundles[2].name_in(Lang::Ar), "كمية إضافية مع ترقية الباقة");
        // An extra without an end date ends with the bucket.
        assert_eq!(usage.bundles[2].expires_at.unwrap().to_rfc3339(), "2026-12-29T00:00:00+00:00");
        assert_eq!(usage.bundles[1].starts_at.unwrap().to_rfc3339(), "2026-11-01T00:00:00+00:00");

        // Counts that don't add up leave the bucket as it is.
        let mut off = fixture("vf_products_mi.json");
        off[1]["productTerm"][0]["quota"]["amount"] = json!(4000);
        let usage = parse_usage_with(&report, None, None, None, &parse_products(&off), &HashMap::new(), Utc::now()).unwrap();
        assert_eq!((usage.bundles.len(), usage.main().unwrap().total), (2, 11500.0));
        // So do two ways of adding up.
        let mut twice = fixture("vf_products_mi.json");
        twice.as_array_mut().unwrap().push(json!({"@type": "quota", "id": "468", "productSpecification": {"name": "Same Again"}, "productTerm": [{"@type": "Data", "quota": {"amount": 4750, "consumed": 0, "total": 4750, "units": "MB"}}]}));
        let usage = parse_usage_with(&report, None, None, None, &parse_products(&twice), &HashMap::new(), Utc::now()).unwrap();
        assert_eq!(usage.bundles.len(), 2);
        // A bucket with one product has nothing to split.
        let mut single = report.clone();
        single[1]["bucket"][0]["product"].as_array_mut().unwrap().truncate(1);
        assert!(!merges_products(&single, "data") && merges_products(&report, "data"));
    }

    #[test]
    fn a_flex_bucket_splits_by_the_flex_page() {
        // A Flex line given gift Flexes: the report adds them to the bundle.
        let report = json!([
            {"@type": "FLEX", "bucket": [{"usageType": "flex", "product": [{"id": "1", "name": "Flex 100"}, {"id": "2", "name": "Gift Flexes"}],
                "bucketBalance": [{"@type": "Remaining", "remainingValue": {"amount": 3500, "units": "Flex"}, "validFor": {"endDateTime": "2026-12-20T00:00:00.000+0000"}}],
                "bucketCounter": [{"@type": "Used", "value": {"amount": 2000, "units": "Flex"}}]}]}
        ]);
        let page = json!([
            {"id": "Flex_2024_100", "productSpecification": {"name": "Flex 100"}, "status": "Active", "characteristic": [{"name": "isFlexTariff", "value": "Y"}],
                "productTerm": [{"@type": "DataFlexes", "quota": {"amount": 0, "consumed": 0, "total": 0, "units": "DataFlexes"}}]},
            {"id": "AFB_Flex5.0", "productSpecification": {"name": "Main Bundle"}, "status": "Active", "productTerm": [{"@type": "Flex", "name": "Units", "quota": {"amount": 3000, "consumed": 2000, "total": 5000, "units": "Flex"}}]},
            {"id": "GIFT_500", "productSpecification": {"name": "Gift Flexes"}, "status": "Active", "productTerm": [{"@type": "Flex", "name": "Units", "quota": {"amount": 500, "consumed": 0, "total": 500, "units": "Flex"}}]}
        ]);
        let usage = parse_usage_with(&report, None, Some("Flex 100"), Some("فليكس ١٠٠"), &parse_products(&page), &HashMap::new(), Utc::now()).unwrap();
        let rows: Vec<_> = usage.bundles.iter().map(|b| (b.name.as_str(), b.kind, b.remaining, b.total)).collect();
        assert_eq!(rows, [("Flex 100", BundleKind::Flex, 3000.0, 5000.0), ("Gift Flexes", BundleKind::Addon, 500.0, 500.0)]);
        // The plan's Arabic name stays the Flex bundle's.
        assert_eq!(usage.main().unwrap().name_in(Lang::Ar), "فليكس ١٠٠");
    }

    #[test]
    fn reads_what_was_used_on_calls() {
        // A plain VOICE, as some lines get, and what it took from the balance.
        let used = parse_consumption(&fixture("vf_consumption.json")).unwrap();
        assert_eq!(used, Consumption { calls: Some(95.5), calls_onnet: None, calls_egp: Some(4.2), sms: Some(3.0) });
        // Every network together, as the web app adds them; the internet's figure isn't read.
        let detailed = json!([
            {"type": "VOICE_NATIONAL", "usageCharacteristic": [{"name": "quantity", "value": "20"}], "ratedProductUsage": [{"taxIncludedRatingAmount": 0.5}]},
            {"type": "MI", "usageCharacteristic": [{"name": "quantity", "value": "40960"}], "ratedProductUsage": [{"taxIncludedRatingAmount": 12.8}]},
            {"type": "VOICE_ONNET", "usageCharacteristic": [{"name": "quantity", "value": "90"}], "ratedProductUsage": [{"taxIncludedRatingAmount": 6.3}]},
            {"type": "VOICE_ONNET_EXTRA", "usageCharacteristic": [{"name": "quantity", "value": "10"}], "ratedProductUsage": [{"taxIncludedRatingAmount": 0}]},
            {"type": "VOICE_XNET", "usageCharacteristic": [{"name": "quantity", "value": "30"}], "ratedProductUsage": [{"taxIncludedRatingAmount": 1.6}]},
            {"type": "SMS_XNET", "usageCharacteristic": [{"name": "quantity", "value": "2"}], "ratedProductUsage": [{"taxIncludedRatingAmount": 0.14}]},
            {"type": "SMS_INTERNATIONAL", "usageCharacteristic": [{"name": "quantity", "value": "1"}], "ratedProductUsage": [{"taxIncludedRatingAmount": 5}]}
        ]);
        assert_eq!(parse_consumption(&detailed), Some(Consumption { calls: Some(150.0), calls_onnet: Some(100.0), calls_egp: Some(8.4), sms: Some(3.0) }));
        assert_eq!(parse_consumption(&json!([])), None);
        assert_eq!(parse_consumption(&json!({"code": "1001"})), None);
    }

    #[test]
    fn reads_the_flex_page_status() {
        let frozen = fixture("vf_flex_profile_frozen.json");
        let status = parse_flex_status(&frozen).unwrap();
        assert_eq!(status, FlexStatus { state: Some(BundleState::Frozen), settle_by: None, plan: Some("Flex 115".into()), plan_ar: None });

        // Borrowed: usable until AFBFreezeDate.
        let mut borrowed = frozen.clone();
        let tariff = borrowed.as_array_mut().unwrap().iter_mut().find(|p| p["id"] == "Flex_2024_631").unwrap();
        tariff["status"] = json!("Borrowed");
        tariff["characteristic"].as_array_mut().unwrap().push(json!({"name": "AFBFreezeDate", "value": "2026-12-10T00:00:00.000+0000"}));
        let status = parse_flex_status(&borrowed).unwrap();
        assert_eq!(status.state, Some(BundleState::Borrowed));
        assert_eq!(status.settle_by.unwrap().to_rfc3339(), "2026-12-10T00:00:00+00:00");

        // Overrides the usage report and renames the plan; only a borrowed bundle keeps a date.
        let report = fixture("vf_usage_flex_frozen.json");
        let mut usage = parse_usage(&report, None, Some("Flex 100"), None, Utc::now()).unwrap();
        apply_flex_status(&mut usage, &status);
        let main = usage.main().unwrap();
        assert_eq!((main.state, main.settle_by), (BundleState::Borrowed, status.settle_by));
        assert_eq!((usage.package_name.as_deref(), usage.info.plan.as_deref()), (Some("Flex 115"), Some("Flex 115")));
        assert_eq!(usage.bundles[1].state, BundleState::Active);

        // "Grace" isn't shown, so the report's state stays. "Active" clears it.
        let mut usage = parse_usage(&report, None, None, None, Utc::now()).unwrap();
        apply_flex_status(&mut usage, &FlexStatus { state: None, settle_by: status.settle_by, plan: None, plan_ar: None });
        assert_eq!((usage.main().unwrap().state, usage.main().unwrap().settle_by), (BundleState::Frozen, None));
        apply_flex_status(&mut usage, &FlexStatus { state: Some(BundleState::Active), ..Default::default() });
        assert_eq!(usage.main().unwrap().state, BundleState::Active);
        assert_eq!(usage.package_name.as_deref(), Some("AFB Freeze Quota"));

        assert!(parse_flex_status(&json!({"code": "1001", "reason": "No Data Found"})).is_none());
    }

    #[test]
    fn arabic_names_come_from_the_plan_record_and_the_flex_page() {
        // The plan's content record in Arabic ("/ar/" instead of "/en/").
        let record = json!({"PlanName": "ريح بالك ١٤ قرش", "eDesc": {"PlanName": "ريح بالك ١٤ قرش"}});
        assert_eq!(parse_plan_name(&record, Lang::Ar).as_deref(), Some("ريح بالك ١٤ قرش"));
        assert_eq!(parse_plan_name(&json!({"PlanName": "Worry Free 14 PT"}), Lang::Ar), None);
        assert_eq!(parse_plan_name(&json!({"PlanName": "N/A"}), Lang::En), None);

        // A Flex line: the plan names the package and its Flex bundle in Arabic too.
        let report = fixture("vf_usage_flex_frozen.json");
        let mut usage = parse_usage(&report, None, Some("Flex 100"), Some("فليكس ١٠٠"), Utc::now()).unwrap();
        assert_eq!(usage.package_name_ar.as_deref(), Some("فليكس ١٠٠"));
        let names: Vec<_> = usage.bundles.iter().map(|b| (b.name_in(Lang::Ar), b.name_in(Lang::En))).collect();
        assert_eq!(names, [("فليكس ١٠٠", "AFB Freeze Quota"), ("فكة 19 جنيه", "Fakka 19 LE")]);

        // The Arabic Flex page has the current plan's Arabic name, and wins.
        let plan_ar = parse_flex_status(&fixture("vf_flex_profile_frozen_ar.json")).and_then(|s| s.plan);
        assert_eq!(plan_ar.as_deref(), Some("فليكس 115"));
        let status = FlexStatus { plan_ar, ..parse_flex_status(&fixture("vf_flex_profile_frozen.json")).unwrap() };
        apply_flex_status(&mut usage, &status);
        assert_eq!((usage.package_in(Lang::Ar), usage.info.plan_in(Lang::Ar)), (Some("فليكس 115"), Some("فليكس 115")));
        assert_eq!(usage.main().unwrap().name_in(Lang::Ar), "فليكس 115");
        assert_eq!(usage.package_in(Lang::En), Some("Flex 115"));

        // A tariff bucket named like the plan gets its Arabic name; a stale plan record doesn't.
        let report = fixture("vf_usage.json");
        let usage = parse_usage(&report, None, Some("Flex 70"), Some("فليكس ٧٠"), Utc::now()).unwrap();
        assert_eq!((usage.package_name.as_deref(), usage.package_name_ar.as_deref()), (Some("Flex 70"), Some("فليكس ٧٠")));
        assert_eq!(usage.bundles.iter().find(|b| b.kind == BundleKind::Flex).unwrap().name_in(Lang::Ar), "فليكس ٧٠");
        let usage = parse_usage(&report, None, Some("Flex 100"), Some("فليكس ١٠٠"), Utc::now()).unwrap();
        assert_eq!((usage.package_name.as_deref(), usage.package_name_ar.as_deref()), (Some("Flex 70"), None));

        // Vodafone has no Arabic names for its bundles; unnamed ones use its Arabic wording, and
        // Megabytes to Minutes Klue's.
        let usage = parse_usage(&fixture("vf_usage_others.json"), None, Some("Worry Free 14 PT"), Some("ريح بالك ١٤ قرش"), Utc::now()).unwrap();
        assert!(usage.bundles.iter().filter(|b| b.kind != BundleKind::Other).all(|b| b.name_ar.is_none()));
        assert_eq!(usage.bundles[1].name_in(Lang::Ar), "تحويل الميجابايتس لدقائق");
        assert_eq!(usage.package_name_ar, None);
        assert_eq!(default_name_ar(BundleKind::Data, "data"), Some("موبايل انترنت"));
    }

    #[test]
    fn no_payments_is_an_empty_history() {
        assert_eq!(parse_payments(&fixture("vf_payments_none.json")), Some(vec![]));
        assert_eq!(parse_payments(&json!([])), Some(vec![]));
    }

    #[test]
    fn parses_payments_newest_first() {
        let payments = parse_payments(&fixture("vf_payments.json")).unwrap();
        assert_eq!(payments.len(), 3);
        assert_eq!(payments[0].at.to_rfc3339(), "2026-11-14T17:51:27+00:00");
        assert_eq!(payments[0].amount_egp, 140.0);
        assert_eq!(payments[0].method.as_deref(), Some("Card •••• 2222"));
        assert_eq!(payments[1].amount_egp, 145.0);
        assert_eq!(payments[2].method.as_deref(), Some("Topup via fawry"));
        assert_eq!(parse_payments(&json!({"code": "2001", "message": "Access Denied"})), None);
    }

    #[test]
    fn reads_the_token_profile() {
        let claims = json!({
            "preferred_username": "1000000000",
            "userInfo": {
                "msisdn": "01000000000",
                "firstName": "سارة",
                "lastName": "أحمد",
                "customerType": "PREPAID",
                "contractType": "prepaid",
                "contractStatus": "ACTIVE",
                "serviceClassCode": 723,
                "serviceClassName": "14pt_Raya7Balak"
            }
        });
        let p = profile_from_claims(&claims);
        assert_eq!(p.name.as_deref(), Some("سارة أحمد"));
        assert_eq!(p.msisdn.as_deref(), Some("01000000000"));
        // No userId in the token: the web app then addresses the line by its msisdn.
        assert_eq!(p.user_id.as_deref(), Some("01000000000"));
        let mut with_id = claims.clone();
        with_id["userInfo"]["userId"] = json!("1000000000");
        assert_eq!(profile_from_claims(&with_id).user_id.as_deref(), Some("1000000000"));
        with_id["userInfo"]["userId"] = json!("someone@example.com");
        assert_eq!(profile_from_claims(&with_id).user_id.as_deref(), Some("01000000000"));
        assert_eq!(p.payment, Some(PaymentKind::Prepaid));
        assert_eq!(p.status.as_deref(), Some("Active"));
        assert_eq!(p.plan_code.as_deref(), Some("723"));
        assert_eq!(p.tariff.as_deref(), Some("14pt Raya7Balak"));
        // No userInfo: standard claims still give the name.
        assert_eq!(profile_from_claims(&json!({"name": "SAMIA FAHMY"})).name.as_deref(), Some("Samia Fahmy"));
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(claims.to_string());
        assert_eq!(token_claims(&format!("h.{payload}.s")).unwrap()["userInfo"]["msisdn"], "01000000000");
    }

    #[test]
    fn finds_login_form() {
        let html = r#"<div><form id="kc-form-login" onsubmit="x" action="https://web.vodafone.com.eg/auth/realms/vf-realm/login-actions/authenticate?session_code=abc&amp;execution=e1&amp;client_id=website" method="post"></form>"#;
        assert_eq!(
            login_form_action(html).unwrap(),
            "https://web.vodafone.com.eg/auth/realms/vf-realm/login-actions/authenticate?session_code=abc&execution=e1&client_id=website"
        );
        assert!(login_form_action("<form id=\"other\" action=\"x\">").is_none());
    }

    #[test]
    fn reads_code_and_errors() {
        assert_eq!(
            query_param("https://web.vodafone.com.eg/ar/KClogin?state=s&session_state=t&code=c0de.1", "code").as_deref(),
            Some("c0de.1")
        );
        let page = r#"<form id="kc-form-login" action="x"></form><span id="input-error" class="pf-c">
            Invalid username or password.</span>"#;
        assert_eq!(login_error(page), FetchError::BadCredentials);
        let locked = r#"<span class="kc-feedback-text">Account is temporarily disabled; contact your administrator.</span>"#;
        assert!(matches!(login_error(locked), FetchError::Carrier(_)));
    }

    #[test]
    fn reads_name_claims() {
        assert_eq!(name_from_claims(&json!({"name": "SAMIA IBRAHIM FAHMY"})).as_deref(), Some("Samia Ibrahim Fahmy"));
        assert_eq!(name_from_claims(&json!({"given_name": "Samia", "family_name": "Fahmy"})).as_deref(), Some("Samia Fahmy"));
        assert_eq!(name_from_claims(&json!({"preferred_username": "01099214470"})), None);
    }
}
