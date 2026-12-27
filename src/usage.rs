//! Hangi uygulama öndeyken ne kadar zaman geçti. Yalnızca widget'ı ya da kartı
//! ortadayken sayılır; bilgisayardan çıkmaz, pencere başlığı ve açılan dosya
//! yazılmaz, yedi günden eskisi silinir.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::calendar::Date;
use crate::store::Store;
use crate::widgets::{Card, Kind};
use crate::{App, apps, catalog, gauges, tiles};

/// Kendi yazdığımız bu dosya değişince ayarlar yeniden okunmaz.
pub const FILE: &str = "apptime.toml";
/// Saklanan gün sayısı, bugünle birlikte.
const DAYS: i64 = 7;
/// İki sayım arasında bundan uzun süre geçtiyse bilgisayar uyumuştur.
const LONGEST: Duration = Duration::from_secs(90);
/// Her pencere değişiminde diske yazılmaz.
const SAVE_AFTER: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Day {
    date: String,
    /// Program ve önde geçirdiği saniye.
    apps: BTreeMap<String, u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    days: Vec<Day>,
}

impl Book {
    fn add(&mut self, today: Date, program: &str, seconds: u32) {
        let date = today.iso();
        if self.days.last().is_none_or(|d| d.date != date) {
            self.days.retain(|d| d.date != date && Date::parse(&d.date).is_some_and(|d| (0..DAYS).contains(&(today.to_days() - d.to_days()))));
            self.days.push(Day { date, ..Default::default() });
        }
        let apps = &mut self.days.last_mut().unwrap().apps;
        // Güncellenince klasörü değişen uygulama iki satır olmasın, yeni yeriyle sürsün.
        let known = apps.keys().find(|known| apps::same(known, program)).cloned();
        let before = known.and_then(|known| apps.remove(&known)).unwrap_or_default();
        apps.insert(program.to_owned(), before.saturating_add(seconds));
    }

    /// Bugünün ya da son yedi günün toplamı, uzun süre önce.
    fn totals(&self, today: Date, week: bool) -> Vec<(String, u32)> {
        let mut totals: Vec<(String, u32)> = Vec::new();
        let age = |day: &Day| Date::parse(&day.date).map(|d| today.to_days() - d.to_days());
        for day in self.days.iter().rev().filter(|d| age(d).is_some_and(|age| if week { (0..DAYS).contains(&age) } else { age == 0 })) {
            for (program, seconds) in &day.apps {
                match totals.iter_mut().find(|(known, _)| apps::same(known, program)) {
                    Some((_, total)) => *total = total.saturating_add(*seconds),
                    None => totals.push((program.clone(), *seconds)),
                }
            }
        }
        totals.sort_by_key(|(_, seconds)| std::cmp::Reverse(*seconds));
        totals
    }
}

/// Bir uygulamanın toplamı.
pub struct Used {
    pub program: String,
    pub name: String,
    pub minutes: u32,
}

pub struct Usage {
    store: Store<Book>,
    /// Diske yazılmayı bekleyenler de içinde.
    book: RefCell<Book>,
    /// Öndeki program ve sayılmaya başladığı an.
    front: RefCell<Option<(String, Instant)>>,
    /// Bir saniyenin altında kalan artıklar kaybolmasın.
    rest: Cell<Duration>,
    saved: Cell<Option<Instant>>,
    /// Diskte olmayan bir şey var.
    changed: Cell<bool>,
    /// Programların okunmuş adları.
    names: RefCell<HashMap<String, String>>,
    /// Kart son yedi günü mü gösteriyor?
    pub week: Cell<bool>,
}

impl Usage {
    pub fn new(dir: &Path) -> Self {
        let store: Store<Book> = Store::new(dir, FILE, "uygulama süreleri");
        let book = RefCell::new(store.get().clone());
        Self { store, book, front: RefCell::default(), rest: Cell::default(), saved: Cell::default(), changed: Cell::default(), names: RefCell::default(), week: Cell::default() }
    }

    /// Öndeki pencere değişince ve her dakika başında: geçen süre, o ana kadar
    /// önde duran programa yazılır.
    pub fn settle(&self, app: &App) {
        let before = self.front.take();
        if !app.board.shows(Kind::AppTime) && !app.board.has_card(Card::Usage) {
            return self.save();
        }
        let now = Instant::now();
        // Tam ekran film ve oyun kolu fareye dokunulmadan da kullanımdır.
        let present = !app.bar.is_away() && (!tiles::is_idle() || app.is_covered());
        if present {
            if let Some((program, since)) = before {
                self.count(&program, now.duration_since(since).min(LONGEST));
            }
            self.front.replace(app.apps.in_use().map(|program| (program, now)));
        }
        if self.saved.get().is_none_or(|at| at.elapsed() >= SAVE_AFTER) {
            self.save();
        }
    }

    fn count(&self, program: &str, passed: Duration) {
        let passed = passed + self.rest.get();
        self.rest.set(Duration::from_nanos(passed.subsec_nanos() as u64));
        if passed.as_secs() > 0 {
            self.book.borrow_mut().add(Date::today(), program, passed.as_secs() as u32);
            self.changed.set(true);
        }
    }

    /// Kapanırken: son dakika da sayılsın.
    pub fn close(&self, app: &App) {
        self.settle(app);
        self.save();
    }

    pub fn save(&self) {
        self.saved.set(Some(Instant::now()));
        if !self.changed.take() {
            return;
        }
        self.store.change(|book| book.clone_from(&self.book.borrow()));
    }

    fn name(&self, program: &str) -> String {
        let read = || {
            if !program.starts_with("shell:") {
                return gauges::program_name(program);
            }
            catalog::display_name(program).unwrap_or_else(|| program.rsplit(['\\', '!']).next().unwrap_or(program).to_owned())
        };
        self.names.borrow_mut().entry(program.to_owned()).or_insert_with(read).clone()
    }

    pub fn clear(&self) {
        self.book.take();
        self.front.take();
        self.rest.take();
        self.changed.set(true);
        self.save();
    }

    /// En az bir dakika kullanılanlar, çok kullanılan önce.
    pub fn list(&self, week: bool) -> Vec<Used> {
        let totals = self.book.borrow().totals(Date::today(), week);
        let used = totals.into_iter().filter(|(_, seconds)| *seconds >= 60);
        used.map(|(program, seconds)| Used { name: self.name(&program), program, minutes: seconds / 60 }).collect()
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_week_is_kept_and_updated_apps_stay_one() {
        let today = Date::new(2026, 12, 27);
        let mut book = Book::default();
        book.add(today.add_days(-7), "C:\\eski.exe", 500);
        book.add(today.add_days(-1), "C:\\a\\app-1.0.1\\x.exe", 60);
        book.add(today, "C:\\a\\app-1.0.2\\x.exe", 30);
        book.add(today, "C:\\b.exe", 45);
        book.add(today, "C:\\B.exe", 5);
        assert_eq!(book.days.len(), 2);
        assert_eq!(book.totals(today, false), [("C:\\B.exe".into(), 50), ("C:\\a\\app-1.0.2\\x.exe".into(), 30)]);
        assert_eq!(book.totals(today, true), [("C:\\a\\app-1.0.2\\x.exe".into(), 90), ("C:\\B.exe".into(), 50)]);
        let text = toml::to_string(&book).unwrap();
        assert_eq!(toml::from_str::<Book>(&text).unwrap(), book);
    }

    #[test]
    fn a_clock_set_back_starts_over() {
        let today = Date::new(2026, 12, 27);
        let mut book = Book::default();
        book.add(today, "C:\\a.exe", 60);
        book.add(today.add_days(-1), "C:\\a.exe", 60);
        assert_eq!(book.totals(today.add_days(-1), false), [("C:\\a.exe".into(), 60)]);
    }
}
