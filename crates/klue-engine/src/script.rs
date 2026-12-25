//! The script a phone shows a widget with: Scriptable's on an iPhone, or an app that runs the
//! same scripts on Android. Everything chosen in the wizard is in it, ready to paste.

use klue_core::widget::{Show, Widget};

use crate::remote::PORT;

const TEMPLATE: &str = include_str!("../assets/widget.js");

/// What a widget's script needs besides its choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script<'a> {
    pub widget: &'a Widget,
    /// Its lines' names, in the widget's order, for the comments.
    pub names: &'a [String],
    /// Where the phone reaches the server, from [`address`].
    pub address: &'a str,
    /// The widget's own key.
    pub key: &'a str,
    /// The server answers there with the certificate it made itself, not one a phone trusts.
    pub own_certificate: bool,
}

/// `203.0.113.7`, `klue.example.com:9443` or `https://klue.example.com`, as the start of a
/// widget's address. Without a port it's Klue Server's own, but for a whole `https://` link,
/// which means what it says.
pub fn address(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches('/');
    let text = text.strip_prefix("klue://").map_or(text, |t| t.split('#').next().unwrap_or(t));
    let (link, rest) = match text.strip_prefix("https://") {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (host, path) = rest.split_once('/').map_or((rest, ""), |(h, p)| (h, p));
    let bare_v6 = host.matches(':').count() > 1 && !host.starts_with('[');
    let host = if bare_v6 { format!("[{host}]") } else { host.to_string() };
    let (name, port) = match host.rsplit_once(':') {
        Some((name, port)) if !host.ends_with(']') => (name, Some(port.parse::<u16>().ok()?)),
        _ => (host.as_str(), None),
    };
    let plain = |s: &str, more: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c));
    if name.trim_matches(['[', ']', '.', '-']).is_empty() || !plain(name, ".-:[]") || !plain(path, "/-._~") {
        return None;
    }
    let port = match (port, link) {
        (Some(p), _) => format!(":{p}"),
        (None, true) => String::new(),
        (None, false) => format!(":{PORT}"),
    };
    Some(format!("https://{name}{port}{}{path}", if path.is_empty() { "" } else { "/" }))
}

/// The name or number in an address from [`address`].
pub fn host(address: &str) -> &str {
    let host = address.trim_start_matches("https://").split('/').next().unwrap_or_default();
    let host = if host.ends_with(']') { host } else { host.rsplit_once(':').map_or(host, |(h, _)| h) };
    host.trim_matches(['[', ']'])
}

/// Whether an address from [`address`] works on the same network alone: this computer, or a
/// home's own numbers.
pub fn is_local(address: &str) -> bool {
    let host = host(address);
    match host.parse::<std::net::IpAddr>() {
        // A VPN such as Tailscale hands out 100.64.0.0/10: it works wherever the VPN does.
        Ok(std::net::IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(std::net::IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
        Err(_) => host == "localhost" || host.ends_with(".local") || !host.contains('.'),
    }
}

impl Script<'_> {
    /// What to call the script in the phone's app.
    pub fn title(&self) -> String {
        let lines = self.names.join(", ");
        let what = if self.widget.show == Show::Usage { "usage" } else { "remaining quota" };
        // On one line of a comment, whatever a line is called.
        let title: String = format!("Klue: {lines}, {what}").chars().map(|c| if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '{' | '}') { ' ' } else { c }).collect();
        title
    }

    /// The script's file, named after it.
    pub fn file_name(&self) -> String {
        let plain: String = self.title().chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { ' ' } else { c }).collect();
        format!("{}.js", plain.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    /// The picture's own link, for apps that show one from a link. The key says what the
    /// widget shows.
    pub fn link(&self) -> String {
        format!("{}/widget.png?key={}", self.address, self.key)
    }

    pub fn text(&self) -> String {
        let w = self.widget;
        let quoted = |s: &str| serde_json::Value::from(s).to_string();
        let takes = |all: Vec<&str>| all.join(", ");
        let ids = w.lines.iter().map(|l| quoted(l)).collect::<Vec<_>>().join(", ");
        let options: Vec<(&str, String, String)> = vec![
            ("server", quoted(self.address), "where the phone reaches Klue Server".into()),
            ("key", quoted(self.key), "gets this widget's picture and nothing else".into()),
            ("lines", format!("[{ids}]"), self.title().trim_start_matches("Klue: ").rsplit_once(", ").map_or(String::new(), |(l, _)| l.to_string())),
            ("type", quoted(w.show.id()), takes(Show::ALL.iter().map(|c| c.id()).collect())),
            ("by", quoted(w.by.id()), format!("for usage: {}", takes(klue_core::widget::By::ALL.iter().map(|c| c.id()).collect()))),
            ("style", quoted(w.style.id()), takes(klue_core::widget::Style::ALL.iter().map(|c| c.id()).collect())),
            ("look", quoted(w.look.id()), takes(klue_core::widget::Colours::ALL.iter().map(|c| c.id()).collect())),
            (
                "size",
                quoted(w.size.id()),
                if w.size.is_android() { takes(klue_core::widget::Size::ANDROID.iter().map(|c| c.id()).collect()) } else { "for the preview; on the Home Screen, the widget's own".into() },
            ),
            ("language", quoted(if w.lang == klue_core::store::Lang::Ar { "ar" } else { "en" }), "en, ar".into()),
            ("refreshMinutes", "15".into(), "the phone may take longer".into()),
            ("keepHours", "6".into(), "how long the last picture stays while the server is away".into()),
            ("ownCertificate", self.own_certificate.to_string(), "false if your address has a certificate phones trust".into()),
        ];
        let config: Vec<String> = options.into_iter().map(|(name, value, says)| format!("  {name}: {value}, // {says}")).collect();
        TEMPLATE.replace("{{title}}", &self.title()).replace("{{config}}", &config.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use klue_core::{store::Lang, widget::*};

    use super::*;

    #[test]
    fn addresses_keep_what_they_say() {
        for (given, base) in [
            ("203.0.113.7", "https://203.0.113.7:8443"),
            (" klue.example.com:9443/ ", "https://klue.example.com:9443"),
            ("https://klue.example.com", "https://klue.example.com"),
            ("https://example.com:444/klue/", "https://example.com:444/klue"),
            ("klue://203.0.113.7:8443#secret.print", "https://203.0.113.7:8443"),
            ("2001:db8::7", "https://[2001:db8::7]:8443"),
            ("[2001:db8::7]:9443", "https://[2001:db8::7]:9443"),
        ] {
            assert_eq!(address(given).as_deref(), Some(base), "{given}");
        }
        for wrong in ["", "https://", "a b", "host:port", "\"};alert(1)//", "http://203.0.113.7", "klue.example.com/?x=1"] {
            assert_eq!(address(wrong), None, "{wrong}");
        }
        for local in ["localhost", "127.0.0.1", "192.168.1.20", "10.0.0.4:9000", "[::1]:8443", "fd00::5", "nas.local", "nas"] {
            assert!(is_local(&address(local).unwrap()), "{local}");
        }
        for reachable in ["203.0.113.7", "klue.example.com", "https://klue.example.com/x", "100.101.102.103", "2001:db8::7"] {
            assert!(!is_local(&address(reachable).unwrap()), "{reachable}");
        }
    }

    #[test]
    fn a_script_has_every_choice_in_it() {
        let widget = Widget { lines: vec!["a-1".into(), "b-2".into()], show: Show::Usage, by: By::Week, style: Style::Poster, look: Colours::CarrierDark, size: Size::Large, lang: Lang::Ar };
        let names = ["Home \"net\"\nalert(1)".to_string(), "ماما".to_string()];
        let script = Script { widget: &widget, names: &names, address: "https://203.0.113.7:8443", key: "k3y", own_certificate: true };
        assert_eq!(script.link(), "https://203.0.113.7:8443/widget.png?key=k3y");
        assert_eq!(script.file_name(), "Klue Home net alert(1), ماما, usage.js");
        let script = script.text();
        for says in [
            "// Klue: Home \"net\" alert(1), ماما, usage\n",
            "  server: \"https://203.0.113.7:8443\", //",
            "  key: \"k3y\", //",
            "  lines: [\"a-1\", \"b-2\"], // Home \"net\" alert(1), ماما\n",
            "  type: \"usage\", // quota, usage\n",
            "  by: \"week\", // for usage: today, week, cycle, cycles, months\n",
            "  style: \"poster\", // tank, poster\n",
            "  look: \"carrier-dark\", // light, dark, carrier, carrier-dark\n",
            "  language: \"ar\", // en, ar\n",
            "  ownCertificate: true, //",
        ] {
            assert!(script.contains(says), "{says}\n{script}");
        }
        assert!(!script.contains("{{"));
        assert!(script.starts_with("// Variables used by Scriptable."));
    }
}
