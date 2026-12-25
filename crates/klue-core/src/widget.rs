//! What a phone's widget shows and how it looks: the choices the app's wizard makes, that
//! Klue Server reads from a widget's address. klue-report draws them.

use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};

use crate::store::Lang;

/// A choice written as a word in a widget's address and in what's saved.
macro_rules! choice {
    ($(#[$doc:meta])* $name:ident { $($(#[$vdoc:meta])* $variant:ident = $id:literal,)+ }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
        pub enum $name {
            $($(#[$vdoc])* #[serde(rename = $id)] $variant,)+
        }

        impl $name {
            pub const ALL: &[$name] = &[$($name::$variant),+];

            pub fn id(self) -> &'static str {
                match self { $($name::$variant => $id,)+ }
            }

            pub fn parse(text: &str) -> Option<$name> {
                Self::ALL.iter().copied().find(|c| c.id().eq_ignore_ascii_case(text))
            }
        }
    };
}

choice! {
    /// What a widget is about.
    Show {
        /// What's left, everything that adds to it included, and the balance.
        #[default]
        Quota = "quota",
        /// What was used, over the stretch in [`By`].
        Usage = "usage",
    }
}

choice! {
    /// The stretch a usage widget covers.
    By {
        /// Hour by hour, with yesterday behind.
        Today = "today",
        /// The last seven days.
        Week = "week",
        /// Day by day since the renewal, with the cycle before behind.
        #[default]
        Cycle = "cycle",
        /// Each cycle against its quota.
        Cycles = "cycles",
        /// Calendar months.
        Months = "months",
    }
}

choice! {
    Style {
        /// The widget is a tank, filled up to what's left.
        #[default]
        Tank = "tank",
        /// One big number, with a bar split into what makes it up.
        Poster = "poster",
    }
}

choice! {
    /// Klue's own colours or the carrier's, on light or dark.
    Colours {
        Light = "light",
        Dark = "dark",
        #[default]
        Carrier = "carrier",
        CarrierDark = "carrier-dark",
    }
}

choice! {
    Size {
        Small = "small",
        #[default]
        Medium = "medium",
        Large = "large",
        /// iPhone Lock Screen, round.
        Circle = "circle",
        /// iPhone Lock Screen, wide.
        Rectangle = "rectangle",
        /// Android's, in Home Screen cells.
        W2x2 = "2x2",
        W4x1 = "4x1",
        W4x2 = "4x2",
        W4x3 = "4x3",
    }
}

impl Size {
    pub const IPHONE: [Size; 5] = [Size::Small, Size::Medium, Size::Large, Size::Circle, Size::Rectangle];
    pub const ANDROID: [Size; 4] = [Size::W2x2, Size::W4x1, Size::W4x2, Size::W4x3];

    /// How big it's drawn, in points.
    pub fn points(self) -> (f32, f32) {
        match self {
            Size::Small => (158.0, 158.0),
            Size::Medium => (338.0, 158.0),
            Size::Large => (338.0, 354.0),
            Size::Circle => (72.0, 72.0),
            Size::Rectangle => (160.0, 72.0),
            Size::W2x2 => (130.0, 220.0),
            Size::W4x1 => (276.0, 102.0),
            Size::W4x2 => (276.0, 220.0),
            Size::W4x3 => (276.0, 338.0),
        }
    }

    pub fn is_android(self) -> bool {
        Self::ANDROID.contains(&self)
    }

    /// On the iPhone's Lock Screen: one colour, on nothing, for the phone to tint.
    pub fn is_lock_screen(self) -> bool {
        matches!(self, Size::Circle | Size::Rectangle)
    }

    /// The nearest size on an Android, or on an iPhone.
    pub fn on_android(self, android: bool) -> Size {
        match (self, android) {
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

    /// Whether several lines fit.
    pub fn takes_several(self) -> bool {
        matches!(self, Size::Large | Size::W4x3)
    }
}

/// The most lines one widget shows.
pub const MOST_LINES: usize = 6;

/// A widget's choices.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Widget {
    /// Ids, in order. Several show what's left on each, on the large sizes.
    pub lines: Vec<String>,
    #[serde(rename = "type", deserialize_with = "known")]
    pub show: Show,
    /// For usage widgets.
    #[serde(deserialize_with = "known")]
    pub by: By,
    #[serde(deserialize_with = "known")]
    pub style: Style,
    #[serde(deserialize_with = "known")]
    pub look: Colours,
    /// The size it was made for. On an iPhone the widget itself says which size it is.
    #[serde(deserialize_with = "known")]
    pub size: Size,
    #[serde(deserialize_with = "known")]
    pub lang: Lang,
}

/// A choice this version doesn't know yet reads as the default, so one widget made by a newer
/// Klue can't hide the rest.
fn known<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

/// An option in a widget's address with a value it doesn't take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unknown {
    pub option: &'static str,
    pub value: String,
    /// What it takes, separated by commas.
    pub takes: String,
}

impl std::fmt::Display for Unknown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}={} isn't one of: {}", self.option, self.value, self.takes)
    }
}

impl Widget {
    /// Sets an option from a widget's address, and says whether there is one by that name.
    pub fn set(&mut self, option: &str, value: &str) -> Result<bool, Unknown> {
        fn choose<T: Copy>(option: &'static str, value: &str, all: &[T], id: fn(T) -> &'static str, found: Option<T>) -> Result<T, Unknown> {
            found.ok_or_else(|| Unknown { option, value: value.to_string(), takes: all.iter().map(|c| id(*c)).collect::<Vec<_>>().join(", ") })
        }
        match option {
            "line" | "lines" => self.lines = value.split(',').map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect(),
            "type" => self.show = choose("type", value, Show::ALL, Show::id, Show::parse(value))?,
            "by" => self.by = choose("by", value, By::ALL, By::id, By::parse(value))?,
            "style" => self.style = choose("style", value, Style::ALL, Style::id, Style::parse(value))?,
            "look" => self.look = choose("look", value, Colours::ALL, Colours::id, Colours::parse(value))?,
            "size" => self.size = choose("size", value, Size::ALL, Size::id, Size::parse(value))?,
            "lang" => {
                self.lang = match value.to_ascii_lowercase().as_str() {
                    "en" => Lang::En,
                    "ar" => Lang::Ar,
                    _ => return Err(Unknown { option: "lang", value: value.to_string(), takes: "en, ar".into() }),
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Every option but the lines, as the address writes them, in its order. `by` is left out
    /// where it does nothing.
    pub fn options(&self) -> Vec<(&'static str, &'static str)> {
        let mut out = vec![("type", self.show.id())];
        if self.show == Show::Usage {
            out.push(("by", self.by.id()));
        }
        out.extend([("style", self.style.id()), ("look", self.look.id()), ("size", self.size.id()), ("lang", if self.lang == Lang::Ar { "ar" } else { "en" })]);
        out
    }

    /// Picks a line, or puts it back: a usage widget has one, and one always stays picked.
    /// `false` when there's no room for more.
    pub fn pick(&mut self, id: &str) -> bool {
        if self.show == Show::Usage {
            self.lines = vec![id.to_string()];
        } else if let Some(i) = self.lines.iter().position(|l| l == id) {
            if self.lines.len() > 1 {
                self.lines.remove(i);
            }
        } else if self.lines.len() < MOST_LINES {
            self.lines.push(id.to_string());
        } else {
            return false;
        }
        true
    }

    /// Keeps the choices possible: several lines are for what's left, on a large widget.
    pub fn settle(&mut self) {
        if self.show == Show::Usage {
            self.lines.truncate(1);
        }
        if self.lines.len() > 1 && !self.size.takes_several() {
            self.size = if self.size.is_android() { Size::W4x3 } else { Size::Large };
        }
    }

    /// Whether it shows what's left on more than one line.
    pub fn several(&self) -> bool {
        self.show == Show::Quota && self.lines.len() > 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_read_back_as_they_are_written() {
        let mut w = Widget { lines: vec!["a".into(), "b".into()], show: Show::Usage, by: By::Months, style: Style::Poster, look: Colours::CarrierDark, size: Size::W4x3, lang: Lang::Ar };
        let mut read = Widget::default();
        for (option, value) in w.options() {
            assert_eq!(read.set(option, value), Ok(true));
        }
        assert_eq!(read.set("line", "a, b,"), Ok(true));
        assert_eq!(read, w);
        w.show = Show::Quota;
        assert!(w.several() && w.options().iter().all(|(o, _)| *o != "by"));
    }

    #[test]
    fn choices_stay_possible() {
        let mut w = Widget { lines: vec!["a".into()], size: Size::Small, ..Widget::default() };
        assert!(w.pick("b"));
        w.settle();
        assert_eq!(w.size, Size::Large);
        w.size = w.size.on_android(true);
        assert_eq!(w.size, Size::W4x3);
        w.show = Show::Usage;
        w.settle();
        assert_eq!((w.lines.as_slice(), w.size), (["a".to_string()].as_slice(), Size::W4x3));
        for size in Size::ALL {
            assert!(size.on_android(true).is_android() && !size.on_android(false).is_android(), "{size:?}");
        }
    }

    #[test]
    fn lines_are_picked_and_put_back() {
        let mut w = Widget { lines: vec!["a".into()], ..Widget::default() };
        assert!(w.pick("a") && w.lines == ["a"]);
        for id in ["b", "c", "d", "e", "f"] {
            assert!(w.pick(id));
        }
        assert!(!w.pick("g") && w.lines.len() == MOST_LINES);
        assert!(w.pick("a") && w.lines == ["b", "c", "d", "e", "f"]);
        w.show = Show::Usage;
        assert!(w.pick("g") && w.lines == ["g"]);
    }

    #[test]
    fn a_wrong_value_says_what_the_option_takes() {
        let mut w = Widget::default();
        let e = w.set("style", "neon").unwrap_err();
        assert_eq!(e.to_string(), "style=neon isn't one of: tank, poster");
        assert_eq!(w.set("colour", "red"), Ok(false));
        assert_eq!(w, Widget::default());
    }

    #[test]
    fn a_choice_from_a_newer_klue_reads_as_the_default() {
        let w: Widget = serde_json::from_str(r#"{"lines":["x"],"type":"usage","style":"hologram","by":"decades","look":"dark","size":"small","lang":"ar"}"#).unwrap();
        assert_eq!((w.show, w.style, w.by, w.look, w.size, w.lang), (Show::Usage, Style::Tank, By::Cycle, Colours::Dark, Size::Small, Lang::Ar));
        let json = serde_json::to_value(&w).unwrap();
        assert_eq!((json["type"].as_str(), json["look"].as_str(), json["size"].as_str()), (Some("usage"), Some("dark"), Some("small")));
    }
}
