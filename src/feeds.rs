//! Fiyatlar ve haberler. Yalnızca gösterilenler istenir, tazeyken yeniden sorulmaz.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};

use crate::finance::{self, Asset, Quote, Range};
use crate::games::{self, Deal, Gift};
use crate::news::{self, Item, Topic};
use crate::{App, catalog};

const QUOTE_AGE: Duration = Duration::from_secs(5 * 60);
const NEWS_AGE: Duration = Duration::from_secs(15 * 60);
/// Mağazaların listeleri günde bir iki kez değişir.
const GAMES_AGE: Duration = Duration::from_secs(60 * 60);
/// Hata sonrası bu kadar beklenir.
const RETRY: Duration = Duration::from_secs(60);

struct Shelf<K, V> {
    ready: HashMap<K, (V, Instant)>,
    /// Yoldaki istekler ve sıra numaraları. Bu arada unutulanın cevabı geçersizdir.
    asked: HashMap<K, u32>,
    turn: u32,
    failed: HashMap<K, Instant>,
}

impl<K, V> Default for Shelf<K, V> {
    fn default() -> Self {
        Self { ready: HashMap::new(), asked: HashMap::new(), turn: 0, failed: HashMap::new() }
    }
}

impl<K: Hash + Eq + Clone, V> Shelf<K, V> {
    /// İstenmesi gerekiyorsa işaretler ve cevabın getireceği sıra numarasını döner.
    fn ask(&mut self, key: &K, age: Duration, now: Instant) -> Option<u32> {
        let fresh = |at: &Instant, age| now.duration_since(*at) < age;
        if self.ready.get(key).is_some_and(|(_, at)| fresh(at, age)) || self.failed.get(key).is_some_and(|at| fresh(at, RETRY)) || self.asked.contains_key(key) {
            return None;
        }
        self.turn += 1;
        self.asked.insert(key.clone(), self.turn);
        Some(self.turn)
    }

    fn answer(&mut self, key: K, turn: u32, value: Result<V, String>, now: Instant) {
        if self.asked.get(&key) != Some(&turn) {
            return;
        }
        self.asked.remove(&key);
        match value {
            Ok(value) => {
                self.failed.remove(&key);
                self.ready.insert(key, (value, now));
            }
            Err(_) => {
                self.failed.insert(key, now);
            }
        }
    }
}

#[derive(Default)]
pub struct Feeds {
    quotes: RefCell<Shelf<(Asset, Range), Quote>>,
    news: RefCell<Shelf<Topic, Vec<Item>>>,
    gifts: RefCell<Shelf<(), Vec<Gift>>>,
    deals: RefCell<Shelf<(), Vec<Deal>>>,
}

impl Feeds {
    pub fn quote(&self, asset: &Asset, range: Range) -> Option<Quote> {
        self.quotes.borrow().ready.get(&(asset.clone(), range)).map(|(quote, _)| quote.clone())
    }

    pub fn news(&self, topic: Topic) -> Vec<Item> {
        self.news.borrow().ready.get(&topic.settled()).map(|(items, _)| items.clone()).unwrap_or_default()
    }

    pub fn quote_failed(&self, asset: &Asset, range: Range) -> bool {
        self.quotes.borrow().failed.contains_key(&(asset.clone(), range))
    }

    pub fn failed(&self, topic: Topic) -> bool {
        self.news.borrow().failed.contains_key(&topic.settled())
    }

    pub fn want_quote(&self, asset: &Asset, range: Range) {
        let key = (asset.clone(), range);
        let Some(turn) = self.quotes.borrow_mut().ask(&key, QUOTE_AGE, Instant::now()) else { return };
        catalog::worker(move || {
            let quote = finance::fetch(&key.0, key.1).inspect_err(|e| crate::log(&format!("fiyat alınamadı ({}): {e}", key.0.name())));
            arrived(move |app| app.feeds.quotes.borrow_mut().answer(key, turn, quote, Instant::now()));
        });
    }

    /// Epic Games'te bedava olanlar, sonra sıradakiler. Daha gelmediyse `None`.
    pub fn gifts(&self) -> Option<Vec<Gift>> {
        self.gifts.borrow().ready.get(&()).map(|(gifts, _)| games::standing(gifts, games::now()))
    }

    pub fn deals(&self) -> Option<Vec<Deal>> {
        self.deals.borrow().ready.get(&()).map(|(deals, _)| deals.clone())
    }

    pub fn want_gifts(&self) {
        let Some(turn) = self.gifts.borrow_mut().ask(&(), GAMES_AGE, Instant::now()) else { return };
        catalog::worker(move || {
            let gifts = games::gifts().inspect_err(|e| crate::log(&format!("bedava oyunlar alınamadı: {e}")));
            arrived(move |app| app.feeds.gifts.borrow_mut().answer((), turn, gifts, Instant::now()));
        });
    }

    pub fn want_deals(&self) {
        let Some(turn) = self.deals.borrow_mut().ask(&(), GAMES_AGE, Instant::now()) else { return };
        catalog::worker(move || {
            let deals = games::deals().inspect_err(|e| crate::log(&format!("indirimler alınamadı: {e}")));
            arrived(move |app| app.feeds.deals.borrow_mut().answer((), turn, deals, Instant::now()));
        });
    }

    /// Epic ve Steam'in son denemesi olmadı mı?
    pub fn games_failed(&self) -> (bool, bool) {
        (self.gifts.borrow().failed.contains_key(&()), self.deals.borrow().failed.contains_key(&()))
    }

    pub fn want_news(&self, topic: Topic) {
        let topic = topic.settled();
        let Some(turn) = self.news.borrow_mut().ask(&topic, NEWS_AGE, Instant::now()) else { return };
        catalog::worker(move || {
            let items = news::fetch(topic).inspect_err(|e| crate::log(&format!("haberler alınamadı ({}): {e}", topic.name())));
            arrived(move |app| app.feeds.news.borrow_mut().answer(topic, turn, items, Instant::now()));
        });
    }
}

fn arrived(store: impl FnOnce(&App) + Send + 'static) {
    crate::on_app(move |app| {
        store(app);
        app.tiles.feeds_changed(app);
        app.cards.refresh(app);
        app.search.prices_changed();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_asked_twice_while_fresh() {
        let (t, s) = (Instant::now(), Duration::from_secs);
        let mut shelf: Shelf<u8, u8> = Shelf::default();
        let first = shelf.ask(&1, s(300), t).unwrap();
        assert!(shelf.ask(&1, s(300), t).is_none());
        shelf.answer(1, first, Err("yok".into()), t);
        assert!(shelf.ask(&1, s(300), t + s(30)).is_none());
        let second = shelf.ask(&1, s(300), t + s(61)).unwrap();
        shelf.answer(1, second, Ok(7), t + s(61));
        assert!(shelf.ask(&1, s(300), t + s(300)).is_none());
        assert!(shelf.ask(&1, s(300), t + s(361)).is_some());
    }
}
