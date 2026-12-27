//! Hazır metinler: tek tıkla kopyalanır ve yazılan pencereye yapıştırılır.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use slint::{Timer, TimerMode};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_V};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use crate::lang::tr;
use crate::cards::{line, tell, words};
use crate::store::{Store, drop_row};
use crate::widgets::Kind;
use crate::{App, CardState, Line, apps, clipboard, keys, with_app};

const MOST: usize = 60;
/// Panodan alınabilecek en uzun metin, harf.
const LONGEST: usize = 20_000;
/// Klavye, metnin yazılacağı pencereye dönsün.
const PASTE_DELAY: Duration = Duration::from_millis(90);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Texts {
    texts: Vec<String>,
}

pub struct Snippets {
    store: Store<Texts>,
    timer: Timer,
}

/// Kartta görünen başlık ve altındaki kısa açıklama.
fn describe(text: &str) -> (String, String) {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let title = lines.next().unwrap_or_default().chars().take(80).collect();
    let more = match lines.count() {
        0 => String::new(),
        more => trf!("{} satır", more + 1),
    };
    (title, more)
}

/// Panodakini, klavye `target` penceresine dönünce oraya yapıştırır.
pub fn paste_into(timer: &Timer, target: HWND, kind: Kind) {
    timer.start(TimerMode::SingleShot, PASTE_DELAY, move || {
        with_app(|app| {
            // Kullanıcı o arada başka pencereye geçtiyse oraya yapıştırılmaz.
            // İletişim kutusu (Bul, Farklı Kaydet) listede yoktur, onu açan pencere vardır.
            let ready = unsafe { GetForegroundWindow() } == target && app.apps.title_of(apps::foreground()).is_some();
            if ready {
                keys::shortcut(&[VK_CONTROL, VK_V]);
            }
            app.tiles.done(kind, if ready { tr("Yapıştırıldı") } else { tr("Kopyalandı") });
        });
    });
}

/// Emoji ve sembolleri pencereye yazar; panodaki yerinde kalır. Yazılamazsa kopyalanır.
pub fn type_into(timer: &Timer, target: HWND, text: String) {
    timer.start(TimerMode::SingleShot, PASTE_DELAY, move || {
        with_app(|app| {
            let ready = unsafe { GetForegroundWindow() } == target && app.apps.title_of(apps::foreground()).is_some();
            if ready {
                keys::type_text(&text);
            } else if clipboard::set(&text).is_ok() {
                app.tiles.done(Kind::Emoji, tr("Kopyalandı"));
            }
        });
    });
}

impl Snippets {
    pub fn new(dir: &Path) -> Self {
        Self { store: Store::new(dir, "snippets.toml", "hazır metinler"), timer: Timer::default() }
    }

    pub fn reload(&self) -> bool {
        self.store.reload()
    }

    pub fn add(&self, text: &str) {
        let text = text.trim_end();
        if !text.trim().is_empty() {
            self.store.change(|s| {
                s.texts.retain(|t| t != text);
                s.texts.insert(0, text.into());
                s.texts.truncate(MOST);
            });
        }
    }

    /// Bu dosya şifrelenmez; panoda kalmış bir parola fark edilmeden kaydedilmesin.
    pub fn add_copied(&self, app: &App) {
        match clipboard::text(LONGEST + 1).filter(|t| !t.trim().is_empty()) {
            None => tell(app, tr("Eklenemedi"), tr("Panoda alınabilecek bir yazı yok").into()),
            Some(text) if clipboard::looks_secret(&text) => tell(app, tr("Eklenmedi"), tr("Parola olabilir. Değilse karttaki kutuya yapıştır.").into()),
            Some(text) if text.encode_utf16().count() > LONGEST => tell(app, tr("Eklenemedi"), tr("Panodaki yazı çok uzun").into()),
            Some(text) => self.add(&text),
        }
    }

    pub fn remove(&self, row: usize) {
        self.store.change(|s| drop_row(&mut s.texts, row));
    }

    /// Metin panoda da kalır; yapıştırılacak yer yoksa kullanıcı kendisi yapıştırır.
    pub fn paste(&self, app: &App, row: usize) {
        let Some(text) = self.store.get().texts.get(row).cloned() else { return };
        if let Err(e) = clipboard::set_as_is(&text) {
            return tell(app, tr("Metin kopyalanamadı"), e.message());
        }
        let target = app.island.typing_into();
        app.island.close();
        paste_into(&self.timer, target, Kind::Snippets);
    }

    pub fn card(&self) -> (CardState, Vec<Line>) {
        let lines = self
            .store
            .get()
            .texts
            .iter()
            .map(|text| {
                let (title, detail) = describe(text);
                Line { detail: detail.into(), ..line("\u{E8C8}", title) }
            })
            .collect();
        let state = CardState {
            ask: tr("Yeni metin, Enter'a bas").into(),
            note: tr("Sık yazdıklarını ekle: adres, imza, hazır cevap. Tıklayınca yazdığın yere yapışır.").into(),
            actions: words(&[tr("Panodakini ekle")]),
            value: -1.0,
            ..Default::default()
        };
        (state, lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_are_summed_up() {
        assert_eq!(describe("Selam"), ("Selam".into(), "".into()));
        assert_eq!(describe("\n  Merhaba,\n\nnasılsın?\nGörüşürüz"), ("Merhaba,".into(), "3 satır".into()));
    }

    #[test]
    fn many_lines_survive_the_file() {
        let texts = Texts { texts: vec!["bir\niki \"üç\"\\".into(), "'dört'".into()] };
        assert_eq!(toml::from_str::<Texts>(&toml::to_string(&texts).unwrap()).unwrap(), texts);
    }
}
