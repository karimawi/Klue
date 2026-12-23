//! The four looks: Klue's own yellow on light or dark, or each carrier's colours.

use klue_core::{Carrier, widget::Colours};

pub(super) const INK: &str = "#1D1B1B";
const PAPER: &str = "#F5F1EA";
const YELLOW: &str = "#FFBE32";

/// A tank's colours.
pub(super) struct Tank {
    /// The empty part, and text on it.
    pub air: &'static str,
    pub text: &'static str,
    /// The package at the bottom, then what adds to it.
    pub layers: &'static [&'static str],
    pub on: &'static str,
    /// The same when it's running low.
    pub low: &'static [&'static str],
    pub on_low: &'static str,
}

const HONEY: &[&str] = &[YELLOW, "#F0A21B", "#D98810", "#C27707"];

pub(super) fn tank(carrier: Carrier, look: Colours) -> Tank {
    use Colours::{Carrier as Brand, CarrierDark as BrandDark, Dark, Light};
    use klue_core::Carrier::{Etisalat, Orange, Vodafone, We};
    let t = |air, text, layers, on, low, on_low| Tank { air, text, layers, on, low, on_low };
    const WHITE: &str = "#FFFFFF";
    match (look, carrier) {
        (Light, _) => t("#EBE8E2", INK, HONEY, INK, &["#C8321E", "#A92715", "#8C1D0E"], WHITE),
        (Dark, _) => t("#2B2828", PAPER, HONEY, INK, &["#FF6B57", "#E9543F", "#D2432F"], INK),
        (Brand, We) => t("#E6DDF0", "#1E1430", &["#5C2C91", "#7545AA", "#9C2799", "#7F1F7D"], WHITE, &["#C21F3A", "#A3182F", "#851224"], WHITE),
        (BrandDark, We) => t("#251A35", "#F3EEF8", &["#7545AA", "#9C2799", "#5C2C91", "#7F1F7D"], WHITE, &["#FF6F7D", "#E85866", "#D04351"], "#18111F"),
        (Brand, Vodafone) => t("#EBEBEB", "#333333", &["#E60000", "#BD0000", "#990000", "#7A0000"], WHITE, &["#990000", "#7A0000", "#5C0000"], WHITE),
        (BrandDark, Vodafone) => t("#2B2B2B", "#F4F4F4", &["#E60000", "#BD0000", "#990000", "#7A0000"], WHITE, &["#FF8A7A", "#EA7363", "#D45E4E"], "#1A1A1A"),
        (Brand, Orange) => t("#EEEEEE", "#000000", &["#FF7900", "#DE6900", "#C25C00", "#A84F00"], "#000000", &["#CD3C14", "#AD300E", "#8F260A"], WHITE),
        (BrandDark, Orange) => t("#2A2A2A", WHITE, &["#FF7900", "#DE6900", "#C25C00", "#A84F00"], "#000000", &["#FF4D4D", "#E63C3C", "#CC2E2E"], "#000000"),
        (Brand, Etisalat) => t("#E1DEE6", "#191329", &["#E00800", "#BB0700", "#960500", "#780400"], WHITE, &["#960500", "#780400", "#5C0300"], WHITE),
        (BrandDark, Etisalat) => t("#2B2340", "#F4F3F5", &["#E00800", "#BB0700", "#960500", "#780400"], WHITE, &["#FF8578", "#EA6E61", "#D45A4D"], "#191329"),
    }
}

/// A poster's colours.
pub(super) struct Poster {
    pub ground: &'static str,
    pub text: &'static str,
    /// The big number.
    pub number: &'static str,
    /// The bar's parts, each with how solid it is.
    pub parts: [(&'static str, f32); 4],
    /// The bar under way in a graph.
    pub now: &'static str,
}

pub(super) fn poster(carrier: Carrier, look: Colours) -> Poster {
    use Colours::{Carrier as Brand, CarrierDark as BrandDark, Dark, Light};
    use klue_core::Carrier::{Etisalat, Orange, Vodafone, We};
    let branded = |ground, text, number| {
        let parts = if number == text { [(number, 1.0), (number, 0.7), (text, 0.45), (text, 0.3)] } else { [(number, 1.0), (text, 1.0), (text, 0.55), (text, 0.3)] };
        Poster { ground, text, number, parts, now: number }
    };
    match (look, carrier) {
        (Light, _) => Poster { ground: "#F5F4F1", text: INK, number: INK, parts: [(INK, 1.0), ("#D07F0A", 1.0), ("#F5B52E", 1.0), ("#8B857C", 1.0)], now: "#D07F0A" },
        (Dark, _) => Poster { ground: INK, text: PAPER, number: YELLOW, parts: [(YELLOW, 1.0), (PAPER, 1.0), (PAPER, 0.55), (PAPER, 0.32)], now: YELLOW },
        (Brand, We) => branded("#5C2C91", "#FFFFFF", "#FFFFFF"),
        (BrandDark, We) => branded("#211233", "#F3EEF8", "#BE9BE6"),
        (Brand, Vodafone) => branded("#E60000", "#FFFFFF", "#FFFFFF"),
        (BrandDark, Vodafone) => branded("#1A1A1A", "#F4F4F4", "#FF3B3B"),
        (Brand, Orange) => branded("#FF7900", "#000000", "#000000"),
        (BrandDark, Orange) => branded("#000000", "#FFFFFF", "#FF7900"),
        (Brand, Etisalat) => branded("#E00800", "#FFFFFF", "#FFFFFF"),
        (BrandDark, Etisalat) => branded("#191329", "#F4F3F5", "#FF6B5E"),
    }
}

/// Between the tanks of a widget with several lines.
pub(super) fn gap(look: Colours) -> &'static str {
    match look {
        Colours::Light | Colours::Carrier => "#FFFFFF",
        Colours::Dark => "#141212",
        Colours::CarrierDark => "#0D0B10",
    }
}
