//! Hazır temalar, vurgu renkleri ve barın biçimi. Kullanıcı bunları düzenleme
//! ekranından ya da `config.toml` içinden seçer.

use serde::{Deserialize, Serialize};

use crate::config::Language;
use crate::palette::{Colors, Tone};

/// Ayar dosyasında adıyla duran seçenekler. İlki varsayılandır.
macro_rules! choices {
    ($(#[$doc:meta])* $name:ident { $($kind:ident $id:literal $title:literal;)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $name { $($kind),* }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$kind),*];

            pub fn id(self) -> &'static str {
                match self { $(Self::$kind => $id),* }
            }

            pub fn title(self) -> &'static str {
                match self { $(Self::$kind => crate::lang::tr($title)),* }
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::ALL[0]
            }
        }
    };
}

choices!(Theme {
    Wallpaper "wallpaper" "Duvar kağıdı";
    WallpaperLight "wallpaper-light" "Duvar kağıdı, açık";
    System "system" "Windows'a uyan";
    Glass "glass" "Cam";
    GlassLight "glass-light" "Cam, açık";
    Graphite "graphite" "Grafit";
    Black "black" "Tam siyah";
    Midnight "midnight" "Gece mavisi";
    Forest "forest" "Orman";
    Plum "plum" "Mürdüm";
    Coffee "coffee" "Kahve";
    Cherry "cherry" "Vişne";
    Paper "paper" "Kâğıt";
    Cloud "cloud" "Bulut";
    Mint "mint" "Nane";
    Lavender "lavender" "Lavanta";
    Peach "peach" "Şeftali";
    Rose "rose" "Gül";
});

choices!(Accent {
    Auto "auto" "Temanınki";
    Blue "blue" "Mavi";
    Teal "teal" "Turkuaz";
    Green "green" "Yeşil";
    Yellow "yellow" "Sarı";
    Orange "orange" "Turuncu";
    Red "red" "Kırmızı";
    Pink "pink" "Pembe";
    Violet "violet" "Mor";
    Plain "plain" "Renksiz";
});

choices!(
    /// Köşelerin yuvarlaklığı.
    Shape {
        Soft "soft" "Yumuşak";
        Round "round" "Yuvarlak";
        Sharp "sharp" "Köşeli";
    }
);

choices!(
    /// Widget'ların arkasındaki zemin.
    Surface {
        Islands "islands" "Adacıklar";
        Strip "strip" "Tek şerit";
        Bare "bare" "Zeminsiz";
        Classic "classic" "Klasik";
    }
);

const fn hex(rgb: u32) -> [u8; 3] {
    [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8]
}

const fn dark(board: u32, panel: u32, accent: u32) -> Colors {
    Colors { light: false, board: hex(board), panel: hex(panel), accent: hex(accent), on_accent: hex(0x101114) }
}

const fn light(board: u32, panel: u32, accent: u32) -> Colors {
    Colors { light: true, board: hex(board), panel: hex(panel), accent: hex(accent), on_accent: hex(0xffffff) }
}

impl Surface {
    pub fn is_classic(self) -> bool {
        self == Self::Classic
    }
}

impl Theme {
    /// Renkleri duvar kağıdından mı gelir?
    pub fn follows_wallpaper(self) -> bool {
        matches!(self, Self::Wallpaper | Self::WallpaperLight | Self::System) || self.is_glass()
    }

    /// Zemin yerine arkasındaki görüntü mü görünür?
    pub fn is_glass(self) -> bool {
        matches!(self, Self::Glass | Self::GlassLight)
    }

    /// `tone`: duvar kağıdının tonu, `system_light`: Windows açık temada mı?
    pub fn colors(self, tone: Tone, system_light: bool) -> Colors {
        match self {
            Self::Wallpaper | Self::Glass => tone.dark(),
            Self::WallpaperLight | Self::GlassLight => tone.light(),
            Self::System if system_light => tone.light(),
            Self::System => tone.dark(),
            Self::Graphite => dark(0x111215, 0x1b1c20, 0xe4e6ec),
            Self::Black => dark(0x000000, 0x000000, 0xffffff),
            Self::Midnight => dark(0x0a1020, 0x131b30, 0x8ab4ff),
            Self::Forest => dark(0x0b1410, 0x14211b, 0x7fdcab),
            Self::Plum => dark(0x150d1b, 0x20162a, 0xd6a8ff),
            Self::Coffee => dark(0x16100c, 0x231a14, 0xf2b98c),
            Self::Cherry => dark(0x190c10, 0x27141a, 0xff9fb2),
            Self::Paper => light(0xefeae0, 0xfbf8f2, 0xa8502c),
            Self::Cloud => light(0xe6eaf2, 0xf8faff, 0x2a62e0),
            Self::Mint => light(0xdcebe3, 0xf3faf6, 0x0f7550),
            Self::Lavender => light(0xe6def3, 0xf8f4fe, 0x7246c8),
            Self::Peach => light(0xf5e0d2, 0xfff6f0, 0xb84a20),
            Self::Rose => light(0xf5dde3, 0xfff4f6, 0xb8325a),
        }
    }
}

impl Accent {
    /// Koyu ve açık zeminde okunan iki hali.
    fn pair(self) -> Option<[u32; 2]> {
        Some(match self {
            Self::Auto => return None,
            Self::Blue => [0x8ab4ff, 0x2a62e0],
            Self::Teal => [0x6fdbe0, 0x0d7280],
            Self::Green => [0x86dd9a, 0x1f7a3c],
            Self::Yellow => [0xf0d060, 0x7f6200],
            Self::Orange => [0xffb27a, 0xb04a10],
            Self::Red => [0xff9a94, 0xc02f2c],
            Self::Pink => [0xffa3cf, 0xb4307c],
            Self::Violet => [0xcdb0ff, 0x7246c8],
            Self::Plain => [0xf0f1f5, 0x33363f],
        })
    }

    pub fn apply(self, colors: Colors) -> Colors {
        match self.pair() {
            Some([_, bright]) if colors.light => Colors { accent: hex(bright), on_accent: hex(0xffffff), ..colors },
            Some([soft, _]) => Colors { accent: hex(soft), on_accent: hex(0x101114), ..colors },
            None => colors,
        }
    }
}

/// Yazı, iri yazı ve simge yazı tipleri. Windows 11'inkiler Windows 10'da yoktur;
/// oradaki simge yazı tipi aynı numaralarla aynı simgeleri taşır.
pub fn fonts() -> [&'static str; 3] {
    static FOUND: std::sync::LazyLock<[&str; 3]> = std::sync::LazyLock::new(|| {
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let has = |file: &str| std::path::Path::new(&windows).join("Fonts").join(file).exists();
        let [text, display, icons] = choose(has("SegUIVar.ttf"), has("SegoeIcons.ttf"));
        // Bu yazılar Windows'un yeni yazı tipinde yoktur.
        match crate::lang::current() {
            Language::Arabic | Language::Persian => ["Segoe UI", "Segoe UI", icons],
            Language::Chinese => ["Microsoft YaHei UI", "Microsoft YaHei UI", icons],
            _ => [text, display, icons],
        }
    });
    *FOUND
}

fn choose(variable: bool, fluent: bool) -> [&'static str; 3] {
    let [text, display] = if variable { ["Segoe UI Variable Text", "Segoe UI Variable Display"] } else { ["Segoe UI"; 2] };
    [text, display, if fluent { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" }]
}

impl Accent {
    /// Bir widget'a seçilince arayüzdeki tonu; `theme.slint` ile aynı sayılar.
    pub fn hue(self) -> Option<f32> {
        Some(match self {
            Self::Auto => return None,
            Self::Red => 1025.0,
            Self::Orange => 1055.0,
            Self::Yellow => 1092.0,
            Self::Green => 1148.0,
            Self::Teal => 1188.0,
            Self::Blue => 1250.0,
            Self::Violet => 1300.0,
            Self::Pink => 1350.0,
            Self::Plain => 2000.0,
        })
    }
}

impl Shape {
    /// `height` boyundaki bir kutunun köşesi.
    pub fn radius(self, height: f32) -> f32 {
        match self {
            Self::Soft => (height * 0.41).min(18.0),
            Self::Round => height / 2.0,
            Self::Sharp => 5.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::contrast;

    #[test]
    fn windows_10_gets_its_own_fonts() {
        assert_eq!(choose(false, false), ["Segoe UI", "Segoe UI", "Segoe MDL2 Assets"]);
        assert_eq!(choose(true, true)[2], "Segoe Fluent Icons");
    }

    #[test]
    fn everything_is_readable_in_every_theme() {
        for tone in [Tone::default(), Tone { h: 0.15, accent_s: 0.85, surface_s: 0.16 }, Tone { h: 0.66, accent_s: 0.6, surface_s: 0.16 }] {
            for theme in Theme::ALL {
                for accent in Accent::ALL {
                    let c = accent.apply(theme.colors(tone, true));
                    let text = if c.light { [26, 27, 32] } else { [242, 243, 247] };
                    let of = |a, b| contrast(a, b);
                    assert!(of(text, c.panel) > 10.0, "{theme:?}");
                    assert!(of(c.accent, c.panel) > 4.5, "{theme:?} {accent:?}: {}", of(c.accent, c.panel));
                    assert!(of(c.accent, c.on_accent) > 4.5, "{theme:?} {accent:?}: {}", of(c.accent, c.on_accent));
                }
            }
        }
    }

    #[test]
    fn names_are_the_ones_in_the_file() {
        fn all<T: serde::de::DeserializeOwned + PartialEq + Copy + std::fmt::Debug>(list: &[T], id: fn(T) -> &'static str) {
            for item in list {
                let read: std::collections::HashMap<String, T> = toml::from_str(&format!("a = \"{}\"", id(*item))).unwrap();
                assert_eq!(read["a"], *item);
            }
        }
        all(Theme::ALL, Theme::id);
        all(Accent::ALL, Accent::id);
        all(Shape::ALL, Shape::id);
        all(Surface::ALL, Surface::id);
    }
}
