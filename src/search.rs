//! Win tuşuyla açılan arama: uygulamalar, ayarlar, dosyalar, hesap ve
//! zamanlayıcı.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use std::fs;

use slint::{ComponentHandle, Image, Model, ModelRc, Timer, TimerMode, VecModel};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Shutdown::*;
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR};

use crate::lang::tr;
use crate::catalog::{self, Pixels, Program, SETTINGS};
use crate::matching::{fold, score};
use crate::widgets::Kind;
use crate::{App, Letter, Search, SearchRow as Row, calculator, files, popup, recent, with_app};

const WIDTH: f32 = 860.0;
const HEIGHT: f32 = 600.0;
const GAP: f32 = 12.0;
const FADE: Duration = Duration::from_millis(210);
/// Yazı durduktan bu kadar sonra dosyalar aranır.
const FILE_DELAY: Duration = Duration::from_millis(180);
const SHOWN: usize = 8;
const FILES: usize = 5;
/// Simgelerin ekrandaki boyu, `search.slint` ile aynı.
const ICON: f32 = 34.0;
/// Boş aramada sol sütun: mozaikteki uygulamalar ve son dosyalar.
const TOPS: usize = 10;
const RECENTS: usize = 4;
/// Her aramanın sonunda duran satırlar.
const ALWAYS: usize = 2;

#[derive(Clone, Debug, PartialEq)]
enum Target {
    Program(String),
    Open(String),
    Copy(String),
    Timer(Duration),
    Todo(String),
    Do(Order),
}

/// Aramadan verilen kısa komutlar: "ses 40", "karanlık mod".
#[derive(Clone, Copy, Debug, PartialEq)]
enum Order {
    Volume(f32),
    Brightness(f32),
    Mute,
    Dark,
    Night,
    Awake,
    ScreenOff,
    Lock,
    Desktop,
    Pomodoro,
}

const ORDERS: [(Order, &str, &str, &str); 8] = [
    (Order::Mute, "Sesi kapat veya aç", "sessiz ses kapat aç mute", "\u{E74F}"),
    (Order::Dark, "Koyu modu aç veya kapat", "koyu karanlık mod açık dark", "\u{E708}"),
    (Order::Night, "Gece ışığını aç veya kapat", "gece ışığı mavi göz", "\u{F08C}"),
    (Order::Awake, "Bilgisayarı uyanık tut", "uyanık uyuma uykuya geçme", "\u{EC32}"),
    (Order::ScreenOff, "Ekranı kapat", "ekran kapat monitör", "\u{E7E8}"),
    (Order::Lock, "Bilgisayarı kilitle", "kilitle kilit lock", "\u{E72E}"),
    (Order::Desktop, "Masaüstünü göster", "masaüstü küçült hepsini", "\u{E7F4}"),
    (Order::Pomodoro, "Pomodoro başlat veya duraklat", "pomodoro odaklan çalış", "\u{E7BE}"),
];

/// "ses 40", "parlaklık %60".
fn level(text: &str) -> Option<Order> {
    let (word, value) = text.trim().rsplit_once(' ')?;
    let value: f32 = value.trim_matches('%').parse().ok().filter(|v| (0.0..=100.0).contains(v))?;
    match fold(word).as_str() {
        "ses" | "volume" | "sound" => Some(Order::Volume(value / 100.0)),
        "parlaklik" | "isik" | "brightness" => Some(Order::Brightness(value / 100.0)),
        _ => None,
    }
}

/// "100 dolar", "25,5 euro", "500 tl dolar". İkinci para yazılmazsa lira.
fn money(text: &str) -> Option<(f64, &'static str, &'static str)> {
    let folded = fold(text);
    let mut words = folded.split_whitespace().filter(|w| !["kac", "ka", "to", "in", "eder"].contains(w));
    let amount = crate::finance::amount(words.next()?).filter(|a| *a > 0.0)?;
    let currency = |word: &str| match word {
        "dolar" | "dollar" | "dollars" | "usd" | "$" => Some("USD"),
        "euro" | "eur" | "avro" => Some("EUR"),
        "sterlin" | "gbp" | "pound" => Some("GBP"),
        "tl" | "lira" | "try" => Some("TRY"),
        _ => None,
    };
    let from = currency(words.next()?)?;
    let to = match words.next() {
        Some(word) => currency(word)?,
        None if from == "TRY" => "USD",
        None => "TRY",
    };
    (from != to).then_some((amount, from, to))
}

#[derive(Clone)]
struct Entry {
    title: String,
    detail: String,
    glyph: &'static str,
    /// Simgesi kabuktan okunacak ad.
    icon: Option<String>,
    letter: String,
    target: Target,
}

pub struct SearchBox {
    ui: Search,
    hwnd: HWND,
    programs: RefCell<Vec<(String, Program)>>,
    icons: RefCell<HashMap<String, Image>>,
    /// Uygulama kimliği → kaç kez açıldı.
    usage: RefCell<HashMap<String, u32>>,
    usage_file: PathBuf,
    /// Windows'un tuttuğu açılış sayıları; bizimkiler birikene kadar sıralamaya yarar.
    habits: HashMap<String, u32>,
    /// Mozaiğin iki büyük kutusundaki simgelerin iri halleri.
    large: RefCell<HashMap<String, Image>>,
    /// Önce sol sütun, sonra liste.
    entries: RefCell<Vec<Entry>>,
    /// `entries`in kaçı sol sütunda?
    base: Cell<usize>,
    aside: Rc<VecModel<Row>>,
    rows: Rc<VecModel<Row>>,
    recents: RefCell<Vec<recent::File>>,
    /// Uygulama seçilen klasör ve uygulamaların bardaki adları.
    folder: RefCell<Option<String>>,
    pinned_as: RefCell<HashMap<String, String>>,
    before: Cell<HWND>,
    hide_timer: Timer,
    file_timer: Timer,
    /// Kaçıncı arama; öncekinden geç gelen dosyalar listeye girmez.
    file_turn: Cell<u32>,
}

impl SearchBox {
    pub async fn new(dir: &std::path::Path) -> Result<Self, Box<dyn Error>> {
        let ui = Search::new()?;
        let hwnd = popup::hwnd(ui.window()).await?;
        popup::prepare(hwnd, false);
        crate::glass::watch(hwnd, &ui);
        popup::on_leave(hwnd, || {
            with_app(|app| app.search.close(false));
        });
        let usage_file = dir.join("usage.toml");
        let usage = fs::read_to_string(&usage_file).ok().and_then(|text| toml::from_str(&text).ok()).unwrap_or_default();
        let habits = crate::habits::read();
        let search = Self {
            ui,
            hwnd,
            programs: RefCell::default(),
            icons: RefCell::default(),
            usage: RefCell::new(usage),
            usage_file,
            habits,
            large: RefCell::default(),
            entries: RefCell::default(),
            base: Cell::default(),
            aside: Rc::default(),
            rows: Rc::default(),
            recents: RefCell::default(),
            folder: RefCell::default(),
            pinned_as: RefCell::default(),
            before: Cell::default(),
            hide_timer: Timer::default(),
            file_timer: Timer::default(),
            file_turn: Cell::default(),
        };
        search.ui.set_results(ModelRc::from(search.rows.clone()));
        search.ui.set_aside(ModelRc::from(search.aside.clone()));
        search.ui.on_aside_action(|row, which| {
            with_app(|app| app.search.aside_action(row as usize, which));
        });
        search.ui.on_edited(|text| {
            with_app(|app| app.search.edited(&text));
        });
        search.ui.on_chosen(|row, admin| {
            with_app(|app| app.search.choose(app, row as usize, admin));
        });
        search.ui.on_dismissed(|| {
            with_app(|app| app.search.close(true));
        });
        search.ui.on_power(|which| {
            with_app(|app| {
                app.search.close(true);
                power(which);
            });
        });
        search.load_programs();
        Ok(search)
    }

    pub fn ui(&self) -> &Search {
        &self.ui
    }

    /// Kurlar geldi: yazılan bir çeviriyse sonucu göster.
    pub fn prices_changed(&self) {
        let text = self.ui.get_query();
        if self.ui.get_open() && money(&text).is_some() {
            self.again();
        }
    }

    /// Aynı yazıyı yeniden arar, kullanıcının seçtiği satır seçili kalır.
    fn again(&self) {
        let chosen = |entry: &Entry| (entry.title.clone(), entry.icon.clone());
        let selected = self.ui.get_selected().max(0) as usize;
        let before = self.entries.borrow().get(selected).map(chosen).filter(|_| selected > 0);
        self.edited(&self.ui.get_query());
        if let Some(row) = before.and_then(|before| self.entries.borrow().iter().skip(1).position(|e| chosen(e) == before)) {
            self.ui.set_selected(row as i32 + 1);
        }
    }

    /// En çok açılan uygulamalar: ad ve kimlik.
    pub fn favorites(&self, count: usize) -> Vec<(String, String)> {
        let programs = self.programs.borrow();
        let mut order: Vec<&Program> = programs.iter().map(|(_, p)| p).collect();
        order.sort_by_key(|p| std::cmp::Reverse((self.used(&p.id), self.habits.get(&p.id).copied().unwrap_or(0))));
        order.into_iter().take(count).map(|p| (p.name.clone(), p.id.clone())).collect()
    }

    /// `query` sadeleştirilmiş olmalı.
    pub fn find_programs(&self, query: &str, count: usize) -> Vec<(String, String)> {
        let programs = self.programs.borrow();
        let mut ranked: Vec<(u32, &Program)> =
            programs.iter().filter_map(|(name, p)| Some((score(query, name)? + self.used(&p.id).min(20) * 5, p))).collect();
        ranked.sort_by_key(|(points, _)| std::cmp::Reverse(*points));
        ranked.into_iter().take(count).map(|(_, p)| (p.name.clone(), p.id.clone())).collect()
    }

    /// Uygulamanın simgesi. İlk sorulduğunda boştur, okununca pencere geçişi yenilenir.
    pub fn icon(&self, id: &str) -> Image {
        let name = catalog::shell_name(id);
        if let Some(icon) = self.icons.borrow().get(&name) {
            return icon.clone();
        }
        self.load_icons(vec![name]);
        Image::default()
    }

    pub fn start_program(&self, id: &str) {
        *self.usage.borrow_mut().entry(id.to_owned()).or_default() += 1;
        self.save_usage();
        open(&catalog::shell_name(id), false);
    }

    fn obey(&self, app: &App, order: Order) {
        match order {
            Order::Volume(to) => app.quick.set_volume(to),
            Order::Brightness(to) => app.quick.set_brightness(app, to),
            Order::Mute => app.quick.toggle_mute(crate::audio::Device::Speaker),
            Order::Dark => crate::quick::toggle_dark(),
            Order::Night => crate::screen::toggle_warm(),
            Order::Awake => app.quick.toggle_awake(app),
            Order::ScreenOff => crate::screen::turn_off(app.bar.hwnd()),
            Order::Lock => crate::lock(),
            Order::Desktop => crate::keys::shortcut(&[
                windows::Win32::UI::Input::KeyboardAndMouse::VK_LWIN,
                windows::Win32::UI::Input::KeyboardAndMouse::VK_D,
            ]),
            Order::Pomodoro => app.tiles.toggle_pomodoro(app),
        }
    }

    /// Yeni kurulan uygulamalar da görünsün diye her açılışta tazelenir.
    fn load_programs(&self) {
        catalog::programs(|programs| {
            crate::on_app(move |app| app.search.programs_loaded(programs));
        });
    }

    fn programs_loaded(&self, programs: Vec<Program>) {
        let same = {
            let old = self.programs.borrow();
            old.len() == programs.len() && old.iter().zip(&programs).all(|((_, old), new)| old == new)
        };
        if same {
            return;
        }
        self.programs.replace(programs.into_iter().map(|p| (fold(&p.name), p)).collect());
        self.again();
    }

    /// Klasöre konacak uygulamaları seçtirir.
    pub fn pick_for(&self, app: &App, folder: &str) {
        let Some((name, _)) = app.apps.folder_apps(folder) else { return };
        self.open(app);
        self.folder.replace(Some(folder.to_owned()));
        self.ui.set_picking(name.into());
        self.edited("");
        let ids: Vec<String> = self.programs.borrow().iter().map(|(_, p)| p.id.clone()).collect();
        catalog::worker(move || {
            let known: Vec<(String, String)> = ids.into_iter().map(|id| (catalog::program_of(&id), id)).map(|(program, id)| (id, program)).collect();
            crate::on_app(move |app| {
                app.search.pinned_as.borrow_mut().extend(known);
                app.search.publish();
            });
        });
    }

    /// Uygulamayı seçili klasöre koyar, içindeyse çıkarır.
    fn toggle_in_folder(&self, folder: String, id: String, name: String) {
        catalog::worker(move || {
            let program = catalog::program_of(&id);
            crate::on_app(move |app| {
                if app.apps.folder_of(&program).as_deref() == Some(&folder) {
                    app.apps.take_out(&program, false);
                } else if !app.apps.put_in_folder(&folder, &program, &name) {
                    crate::folders::tell_full(app);
                }
                app.search.pinned_as.borrow_mut().insert(id, program);
                app.search.publish();
            });
        });
    }

    fn aside_action(&self, row: usize, which: i32) {
        let Some(entry) = self.entries.borrow().get(row).cloned() else { return };
        self.close(true);
        match (which, entry.target) {
            (0, Target::Program(id)) => {
                let name = entry.title;
                catalog::worker(move || {
                    let program = catalog::program_of(&id);
                    crate::on_app(move |app| {
                        if !app.apps.is_pinned(&program) {
                            app.apps.toggle_pin(&program, &name);
                        }
                    });
                });
            }
            (_, Target::Open(path)) => crate::menu::reveal(&path),
            _ => {}
        }
    }

    pub fn toggle(&self, app: &App) {
        if self.ui.get_open() { self.close(true) } else { self.open(app) }
    }

    fn open(&self, app: &App) {
        self.hide_timer.stop();
        app.close_popups();
        let center = if app.here().config().edge.is_upright() { app.board.center_of(Kind::Start).or_else(|| app.board.center_of(Kind::SearchBox)).unwrap_or(0.0) } else { app.bar_length() / 2.0 };
        let spot = app.beside(center, fit!(app, self.ui, (WIDTH, HEIGHT), GAP), GAP);
        self.ui.set_at_top(spot.from_top);
        self.folder.take();
        self.ui.set_picking("".into());
        popup::place(self.hwnd, spot.x, spot.y);
        self.ui.invoke_reset();
        self.edited("");
        if let Err(e) = self.ui.show() {
            return crate::log(&format!("arama açılamadı: {e}"));
        }
        self.before.set(popup::take_keyboard(self.hwnd));
        self.ui.invoke_reset();
        self.ui.set_open(true);
        self.load_programs();
        catalog::worker(|| {
            let files = recent::opened(RECENTS);
            crate::on_app(move |app| {
                let search = &app.search;
                if *search.recents.borrow() != files {
                    search.recents.replace(files);
                    // Kullanıcı bu arada yazmaya ya da gezmeye başladıysa liste oynamasın.
                    if search.ui.get_open() && search.ui.get_grid() && search.ui.get_selected() == 0 {
                        search.show_programs();
                    }
                }
            });
        });
    }

    pub fn is_open(&self) -> bool {
        self.ui.get_open()
    }

    /// `give_back`: klavye, arama açılmadan önceki pencereye dönsün mü?
    pub fn close(&self, give_back: bool) {
        self.file_timer.stop();
        if !self.ui.get_open() {
            return;
        }
        self.ui.set_open(false);
        if give_back {
            popup::return_keyboard(self.hwnd, self.before.get());
        }
        self.hide_timer.start(TimerMode::SingleShot, FADE, || {
            with_app(|app| {
                let search = &app.search;
                let _ = search.ui.hide();
                // Görülen her dosyanın simgesi sonsuza kadar saklanmaz.
                if search.icons.borrow().len() > 600 {
                    search.icons.borrow_mut().clear();
                    search.large.borrow_mut().clear();
                }
            });
        });
    }

    fn edited(&self, text: &str) {
        self.file_timer.stop();
        let turn = self.file_turn.get().wrapping_add(1);
        self.file_turn.set(turn);
        self.ui.set_powering(false);
        let text = text.trim().to_owned();
        self.ui.set_grid(text.is_empty());
        if text.is_empty() {
            self.show_programs();
        } else {
            self.base.set(0);
            let mut entries = self.search(&text);
            if self.folder.borrow().is_some() {
                entries.retain(|e| matches!(e.target, Target::Program(_)));
            }
            self.show(entries);
        }
        self.ui.set_selected(0);
        self.ui.invoke_rewind();
        if text.chars().count() >= 2 && self.folder.borrow().is_none() {
            self.file_timer.start(TimerMode::SingleShot, FILE_DELAY, move || {
                let text = text.clone();
                catalog::worker(move || match files::find(&text, FILES) {
                    Ok(found) => {
                        crate::on_app(move |app| app.search.files_found(turn, found));
                    }
                    Err(e) => crate::log(&format!("dosya araması yapılamadı: {e}")),
                });
            });
        }
    }

    fn used(&self, id: &str) -> u32 {
        self.usage.borrow().get(id).copied().unwrap_or(0)
    }

    /// Boş arama: çok açılanlar, son dosyalar ve alfabetik bütün uygulamalar.
    fn show_programs(&self) {
        let mut entries: Vec<Entry> = self.favorites(TOPS).into_iter().map(|(name, id)| program_entry(&Program { name, id })).collect();
        self.ui.set_tops(entries.len() as i32);
        if self.folder.borrow().is_none() {
            entries.extend(self.recents.borrow().iter().map(|file| Entry { detail: recent::ago(file.changed), ..file_entry(file.name.clone(), file.path.clone()) }));
        }
        self.base.set(entries.len());
        let programs = self.programs.borrow();
        let firsts = first_letters(programs.iter().map(|(_, p)| p.name.as_str()));
        self.ui.set_letters(ModelRc::new(VecModel::from(firsts.iter().map(|(row, name)| Letter { name: name.as_str().into(), row: *row as i32 }).collect::<Vec<_>>())));
        entries.extend(programs.iter().map(|(_, p)| program_entry(p)));
        for (row, letter) in firsts {
            entries[self.base.get() + row].letter = letter;
        }
        drop(programs);
        self.show(entries);
    }

    fn search(&self, text: &str) -> Vec<Entry> {
        let query = fold(text);
        let mut entries = Vec::new();
        if let Some(value) = calculator::evaluate(text) {
            entries.push(Entry {
                title: value.clone(),
                detail: trf!("{} sonucu. Enter kopyalar.", text),
                glyph: "\u{E8EF}",
                icon: None,
                letter: String::new(),
                target: Target::Copy(value),
            });
        }
        if let Some(length) = calculator::duration(text) {
            entries.push(Entry {
                title: trf!("Zamanlayıcı: {}", crate::countdown::format(length)),
                detail: tr("Enter başlatır").into(),
                glyph: "\u{E916}",
                icon: None,
                letter: String::new(),
                target: Target::Timer(length),
            });
        }

        if let Some(order) = level(text) {
            let (name, glyph, to) = match order {
                Order::Volume(to) => (tr("Ses"), "\u{E995}", to),
                Order::Brightness(to) => (tr("Parlaklık"), "\u{E706}", to),
                _ => unreachable!("yalnızca bu ikisi döner"),
            };
            entries.push(Entry { title: format!("{name}: {}", trf!("%{}", format_args!("{:.0}", to * 100.0))), detail: tr("Enter uygular").into(), glyph, icon: None, letter: String::new(), target: Target::Do(order) });
        }
        if let Some((amount, from, to)) = money(text) {
            let result = with_app(|app| crate::cards::convert(app, amount, from, to)).flatten();
            entries.push(match result {
                Some(value) => {
                    let value = crate::finance::number(value, 2);
                    Entry {
                        title: format!("{value} {to}"),
                        detail: trf!("{} {}. Enter kopyalar.", crate::finance::number(amount, 2), from),
                        glyph: "\u{E8AB}",
                        icon: None,
                        letter: String::new(),
                        target: Target::Copy(value),
                    }
                }
                None => Entry {
                    title: tr("Kurlar alınıyor…").into(),
                    detail: tr("Birazdan burada görünür").into(),
                    glyph: "\u{E8AB}",
                    icon: None,
                    letter: String::new(),
                    target: Target::Copy(String::new()),
                },
            });
        }

        let mut ranked: Vec<(u32, Entry)> = Vec::new();
        for (order, name, words, glyph) in ORDERS {
            let by_word = || score(&query, &fold(tr(words))).filter(|p| *p >= 450);
            if let Some(points) = score(&query, &fold(tr(name))).max(by_word()).filter(|_| query.chars().count() >= 3) {
                ranked.push((points, Entry { title: tr(name).into(), detail: tr("Komut").into(), glyph, icon: None, letter: String::new(), target: Target::Do(order) }));
            }
        }
        for (name, program) in self.programs.borrow().iter() {
            if let Some(points) = score(&query, name) {
                ranked.push((points + self.used(&program.id).min(20) * 5 + self.habits.get(&program.id).copied().unwrap_or(0).min(30), program_entry(program)));
            }
        }
        for setting in SETTINGS {
            let by_word = || score(&query, &fold(tr(setting.words))).filter(|p| *p >= 450).map(|p| p / 2);
            // Aynı puanda uygulama önce gelsin.
            if let Some(points) = score(&query, &fold(tr(setting.name))).or_else(by_word) {
                ranked.push((points.saturating_sub(60), setting_entry(setting)));
            }
        }
        if self.folder.borrow().is_some() {
            ranked.retain(|(_, entry)| matches!(entry.target, Target::Program(_)));
        }
        ranked.sort_by_key(|(points, _)| std::cmp::Reverse(*points));
        entries.extend(ranked.into_iter().take(SHOWN).map(|(_, entry)| entry));
        entries.extend(always(text));
        entries
    }

    fn files_found(&self, turn: u32, found: Vec<files::Found>) {
        // Bu arada yazı değiştiyse sonuç eskimiştir.
        if !self.ui.get_open() || self.file_turn.get() != turn || found.is_empty() {
            return;
        }
        let mut entries = self.entries.borrow().clone();
        // Uygulama olarak zaten görünen kısayol bir de dosya diye çıkmasın.
        let shown = |file: &files::Found| catalog::is_shortcut(&file.path) && entries.iter().any(|e| matches!(e.target, Target::Program(_)) && fold(&file.name).starts_with(&fold(&e.title)));
        let found: Vec<files::Found> = found.into_iter().filter(|file| !shown(file)).collect();
        let at = entries.len().saturating_sub(ALWAYS);
        // Dosyalar araya girince seçim, altındaki satırda kalsın.
        let selected = self.ui.get_selected();
        if selected >= at as i32 && selected > 0 {
            self.ui.set_selected(selected + found.len() as i32);
        }
        entries.splice(
            at..at,
            found.into_iter().map(|file| file_entry(file.name, file.path)),
        );
        self.show(entries);
    }

    fn show(&self, entries: Vec<Entry>) {
        let missing: Vec<String> = {
            let icons = self.icons.borrow();
            let mut missing: Vec<String> =
                entries.iter().filter_map(|e| e.icon.clone()).filter(|name| !icons.contains_key(name)).collect();
            let mut seen = HashSet::new();
            missing.retain(|name| seen.insert(name.clone()));
            missing
        };
        self.entries.replace(entries);
        self.publish();
        self.load_icons(missing);
    }

    fn load_icons(&self, missing: Vec<String>) {
        if missing.is_empty() {
            return;
        }
        // Aynı simge iki kez istenmesin.
        self.icons.borrow_mut().extend(missing.iter().map(|name| (name.clone(), Image::default())));
        // Liste uzunsa simgeler okundukça parça parça görünsün.
        let batch: std::sync::Mutex<Vec<(String, Pixels)>> = Default::default();
        let total = missing.len();
        let done = std::sync::atomic::AtomicUsize::new(0);
        catalog::icons(missing, move |name, pixels| {
            let mut batch = batch.lock().unwrap_or_else(|e| e.into_inner());
            batch.extend(pixels.map(|pixels| (name, pixels)));
            let count = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if count == total || batch.len() >= 12 {
                let ready = std::mem::take(&mut *batch);
                crate::on_app(move |app| app.search.icons_loaded(ready));
            }
        });
    }

    fn icons_loaded(&self, icons: Vec<(String, Pixels)>) {
        let first: Vec<String> = self.entries.borrow().iter().take(TOPS).filter_map(|e| e.icon.clone()).collect();
        for (name, pixels) in icons.iter().filter(|(name, _)| first.contains(name)) {
            self.large.borrow_mut().insert(name.clone(), crate::icon::fit(&Image::from_rgba8_premultiplied(pixels.clone()), 48.0));
        }
        self.icons
            .borrow_mut()
            .extend(icons.into_iter().map(|(name, pixels)| (name, crate::icon::fit(&Image::from_rgba8_premultiplied(pixels), ICON))));
        self.publish();
        with_app(|app| app.switcher.icons_changed(app));
    }

    fn publish(&self) {
        let (icons, large, known) = (self.icons.borrow(), self.large.borrow(), self.pinned_as.borrow());
        let inside: Vec<String> = with_app(|app| app.apps.folder_apps(self.folder.borrow().as_deref()?)).flatten().map(|(_, apps)| apps.into_iter().map(|a| a.program).collect()).unwrap_or_default();
        let base = self.base.get();
        let mut rows: Vec<Row> = self
            .entries
            .borrow()
            .iter()
            .enumerate()
            .map(|(i, entry)| {
                let big = entry.icon.as_ref().filter(|_| base > 0 && (i == 0 || i == TOPS - 1)).and_then(|name| large.get(name));
                let (kind, on) = match &entry.target {
                    Target::Program(id) => (1, known.get(id).is_some_and(|program| inside.iter().any(|p| crate::apps::same(p, program)))),
                    Target::Open(_) if entry.icon.is_some() => (2, false),
                    _ => (0, false),
                };
                let mut icon = big.or_else(|| icons.get(entry.icon.as_ref()?)).cloned().unwrap_or_default();
                if (TOPS..base).contains(&i) {
                    icon = crate::icon::fit(&icon, 24.0);
                }
                Row {
                    icon,
                    glyph: entry.glyph.into(),
                    title: entry.title.as_str().into(),
                    detail: entry.detail.as_str().into(),
                    letter: entry.letter.as_str().into(),
                    kind,
                    on,
                }
            })
            .collect();
        let list = rows.split_off(base.min(rows.len()));
        for (model, new) in [(&self.aside, rows), (&self.rows, list)] {
            // Boyu değişen liste tek seferde yenilenir, yüzlerce satır tek tek eklenmez.
            if model.row_count() == new.len() { crate::cards::sync_rows(model, new) } else { model.set_vec(new) }
        }
    }

    fn choose(&self, app: &App, row: usize, admin: bool) {
        let Some(entry) = self.entries.borrow().get(row).cloned() else { return };
        match entry.target {
            Target::Program(id) if self.folder.borrow().is_some() => {
                let folder = self.folder.borrow().clone().unwrap_or_default();
                self.toggle_in_folder(folder, id, entry.title);
            }
            Target::Do(order) => {
                self.close(true);
                self.obey(app, order);
            }
            Target::Program(id) => {
                *self.usage.borrow_mut().entry(id.clone()).or_default() += 1;
                self.save_usage();
                // Öne geçme hakkı bizdeyken başlat, sonra kapan.
                let what = catalog::shell_name(&id);
                if admin { open(&what, true) } else { open_now(&what, false) }
                self.close(false);
            }
            Target::Open(what) => {
                if admin { open(&what, true) } else { open_now(&what, false) }
                self.close(false);
            }
            // Kurlar daha gelmedi, kopyalanacak bir şey yok.
            Target::Copy(text) if text.is_empty() => {}
            Target::Copy(text) => {
                self.close(true);
                if let Err(e) = crate::clipboard::set(&text) {
                    crate::log(&format!("kopyalanamadı: {e}"));
                }
            }
            Target::Timer(length) => {
                self.close(true);
                app.island.start_timer(length);
            }
            Target::Todo(text) => {
                self.close(true);
                app.island.add_todo(&text);
            }
        }
    }

    fn save_usage(&self) {
        // Sıralı yazılsın ki dosya her seferinde baştan karışmasın.
        let usage: std::collections::BTreeMap<_, _> = self.usage.borrow().clone().into_iter().collect();
        crate::config::save_toml(&self.usage_file, &usage, "kullanım sayıları");
    }
}

fn program_entry(program: &Program) -> Entry {
    Entry {
        title: program.name.clone(),
        detail: tr("Uygulama").into(),
        glyph: "\u{E737}",
        icon: Some(catalog::shell_name(&program.id)),
        letter: String::new(),
        target: Target::Program(program.id.clone()),
    }
}

fn file_entry(name: String, path: String) -> Entry {
    Entry { title: name, detail: folder_of(&path), glyph: "\u{E8A5}", icon: Some(path.clone()), letter: String::new(), target: Target::Open(path) }
}

/// Her harfin ilk uygulaması; harfle başlamayanlar baştaki "#" altında toplanır.
fn first_letters<'a>(names: impl Iterator<Item = &'a str>) -> Vec<(usize, String)> {
    let mut found: Vec<(usize, String)> = vec![];
    for (row, name) in names.enumerate() {
        // Liste sadeleştirilmiş ada göre sıralı: Ç ile C yan yana.
        let letter = fold(name).chars().next().filter(|c| c.is_alphabetic()).map_or("#".into(), |c| c.to_uppercase().to_string());
        if found.last().is_none_or(|(_, last)| *last != letter) && !found.iter().any(|(_, l)| *l == letter) {
            found.push((row, letter));
        }
    }
    found
}

fn setting_entry(setting: &catalog::Setting) -> Entry {
    Entry {
        title: tr(setting.name).into(),
        detail: tr("Windows ayarı").into(),
        glyph: "\u{E713}",
        icon: None,
        letter: String::new(),
        target: Target::Open(setting.uri.into()),
    }
}

/// Her aramanın sonunda duran seçenekler.
fn always(text: &str) -> [Entry; ALWAYS] {
    let query: String = crate::http::encode(text);
    [
        Entry {
            title: trf!("Web'de ara: {}", text),
            detail: tr("Varsayılan tarayıcıda açılır").into(),
            glyph: "\u{E774}",
            icon: None,
            letter: String::new(),
            target: Target::Open(format!("https://www.google.com/search?q={query}")),
        },
        Entry {
            title: trf!("Yapılacaklara ekle: {}", text),
            detail: tr("Dinamik adanın listesine").into(),
            glyph: "\u{E73A}",
            icon: None,
            letter: String::new(),
            target: Target::Todo(text.into()),
        },
    ]
}

fn folder_of(path: &str) -> String {
    std::path::Path::new(path).parent().map(|p| p.display().to_string()).unwrap_or_default()
}

/// Yönetici yetkisi isteyen program ya da ağdaki dosya geç cevap verir; menü
/// kapanırken bar takılmasın diye arka planda açılır.
pub fn open(what: &str, admin: bool) {
    let what = what.to_owned();
    crate::catalog::worker(move || open_now(&what, admin));
}

/// Windows cevap verene kadar bekler. Arama kutusu öne geçme hakkını kapanmadan
/// önce yeni pencereye böyle devreder.
fn open_now(what: &str, admin: bool) {
    let verb = HSTRING::from(if admin { "runas" } else { "open" });
    let file = HSTRING::from(what);
    let mut order = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Çağıran iş parçacığı hemen bitebilir; iş yarım kalmasın.
        fMask: SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    if let Err(e) = unsafe { ShellExecuteExW(&mut order) } {
        // Yönetici sorusuna "hayır" demek bir hata değil.
        if e.code() == ERROR_CANCELLED.to_hresult() {
            return;
        }
        // Adresin sorudan sonrası kullanıcının yazdığı şey olabilir, günlüğe girmez.
        let place = what.split(['?', '#']).next().unwrap_or_default();
        crate::log(&format!("açılamadı ({e}): {place}"));
        let detail = place.trim_end_matches('\\').rsplit('\\').next().unwrap_or(place).to_owned();
        crate::on_app(move |app| app.notice.show(app, crate::notice::News { glyph: "\u{E783}", name: tr("Açılamadı").into(), detail, ..Default::default() }));
    }
}

fn power(which: i32) {
    let result = match which {
        0 => return crate::lock(),
        1 => crate::privilege::shutdown().and_then(|()| unsafe {
            if windows::Win32::System::Power::SetSuspendState(0, 0, 0) != 0 {
                Ok(())
            } else {
                Err(windows::core::Error::from_thread())
            }
        }),
        // Kaydedilmemiş iş varsa Windows uygulamaların kapanmayı durdurmasına izin verir.
        2 => crate::privilege::shutdown().and_then(|()| unsafe { ExitWindowsEx(EWX_REBOOT, SHTDN_REASON_FLAG_PLANNED) }),
        3 => crate::privilege::shutdown().and_then(|()| unsafe {
            ExitWindowsEx(EWX_SHUTDOWN | EWX_HYBRID_SHUTDOWN | EWX_POWEROFF, SHTDN_REASON_FLAG_PLANNED)
        }),
        _ => return,
    };
    if let Err(e) = result {
        crate::log(&format!("güç komutu çalışmadı: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_appears_once() {
        let names = ["7-Zip", "Ayarlar", "Araçlar", "Çizim", "Cursor", "Word"];
        let found = first_letters(names.into_iter());
        assert_eq!(found, [(0, "#".into()), (1, "A".into()), (3, "C".into()), (5, "W".into())]);
    }

    #[test]
    fn web_query_is_encoded() {
        let [web, todo] = always("çay & süt");
        assert_eq!(web.target, Target::Open("https://www.google.com/search?q=%C3%A7ay%20%26%20s%C3%BCt".into()));
        assert_eq!(todo.target, Target::Todo("çay & süt".into()));
    }

    #[test]
    fn short_orders_are_understood() {
        assert_eq!(level("ses 40"), Some(Order::Volume(0.4)));
        assert_eq!(level("Parlaklık %60"), Some(Order::Brightness(0.6)));
        assert_eq!(level("ses 400"), None);
        assert_eq!(level("windows 11"), None);
        assert_eq!(money("100 dolar"), Some((100.0, "USD", "TRY")));
        assert_eq!(money("500 tl euro"), Some((500.0, "TRY", "EUR")));
        assert_eq!(money("100 dolar kaç tl"), Some((100.0, "USD", "TRY")));
        assert_eq!(money("5 elma"), None);
    }

    #[test]
    fn file_rows_show_their_folder() {
        assert_eq!(folder_of("C:\\a\\b\\c.txt"), "C:\\a\\b");
    }
}
