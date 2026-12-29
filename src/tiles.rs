//! Sade widget'ların içeriği ve tıklanınca yaptıkları. Yalnızca barda duran
//! widget'lar için çalışır; barda olmayanın zamanlayıcısı da kurulmaz.

use std::cell::{Cell, Ref, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::io;

use serde::{Deserialize, Serialize};
use slint::{Global, Image, Model, ModelRc, Timer, TimerMode, VecModel};
use windows::Win32::Foundation::{RECT, SYSTEMTIME};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW};
use windows::core::{PCWSTR, w};

use crate::lang::tr;
use crate::almanac::{self, CITIES};
use crate::audio::Device;
use crate::calendar::Date;
use crate::cards::{self, clock as hm};
use crate::catalog;
use crate::countdown::Countdown;
use crate::feeds::SLOW_LIMITS;
use crate::finance::{self, Asset, Range};
use crate::lens::Job;
use crate::matching::one_line;
use crate::meters;
use crate::weather::Forecast;
use crate::widgets::{Card, Kind};
use crate::trayhost::Click;
use crate::{App, Data, Tile, clipboard, icon, keys, launch, menu, quick, recent, system, tray, trayhost, with_app};

const HISTORY: usize = 24;
const FLASH: Duration = Duration::from_secs(2);
const MINUTE: Duration = Duration::from_secs(60);
/// Klavye ve fareye bu kadar dakika dokunulmazsa ara verilmiş sayılır.
const AWAY: u32 = 5;
const DAY: i64 = 1440;

/// Her gün işaretlenen bir alışkanlık.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Habit {
    pub name: String,
    /// Tamamlandığı günler, eskiden yeniye.
    #[serde(default)]
    pub days: Vec<String>,
}

impl Habit {
    pub fn done(&self, day: Date) -> bool {
        self.days.contains(&day.iso())
    }

    pub fn toggle(&mut self, day: Date) {
        if self.done(day) {
            self.days.retain(|d| *d != day.iso());
        } else {
            self.days.push(day.iso());
        }
    }

    /// Bugün daha işaretlenmediyse dünkü seri bozulmuş sayılmaz.
    pub fn streak(&self, today: Date) -> usize {
        let from: i64 = if self.done(today) { 0 } else { 1 };
        (from..).take_while(|back| self.done(today.add_days(-back))).count()
    }
}

/// Bilgisayar kapansa da kalan sayılar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub city: usize,
    pub counter: i64,
    pub water: u32,
    pub water_day: String,
    /// Hisse widget'ında gezilenler. Yahoo Finance simgeleri, dosyadan değiştirilebilir.
    pub stocks: Vec<String>,
    pub stock: usize,
    /// Gece yarısından beri dakika.
    pub alarm: u32,
    /// Kurulduysa çalacağı an: 1970'ten beri yerel dakika.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_at: Option<i64>,
    pub work_end: u32,
    pub break_after: u32,
    /// Alarm çaldıktan sonra ertesi güne yeniden kurulsun mu?
    pub alarm_daily: bool,
    /// Zamanlayıcının seçili dakikası.
    pub timer: u32,
    /// Pomodoro'nun çalışma ve mola dakikaları.
    pub work: u32,
    pub rest: u32,
    /// Pomodoro'nun sıradaki bölümü kendiliğinden başlasın mı?
    pub flow: bool,
    pub water_goal: u32,
    pub counter_step: i64,
    pub screen_minutes: u32,
    pub screen_day: String,
    pub habits: Vec<Habit>,
}

impl Default for Saved {
    fn default() -> Self {
        let stocks = ["THYAO.IS", "ASELS.IS", "GARAN.IS", "KCHOL.IS", "TUPRS.IS", "AAPL", "MSFT", "NVDA", "GOOGL", "TSLA"];
        Self {
            city: 0,
            counter: 0,
            water: 0,
            water_day: String::new(),
            stocks: stocks.map(str::to_owned).to_vec(),
            stock: 0,
            alarm: 450,
            alarm_at: None,
            work_end: 1080,
            break_after: 50,
            alarm_daily: false,
            timer: 5,
            work: 25,
            rest: 5,
            flow: false,
            water_goal: 8,
            counter_step: 1,
            screen_minutes: 0,
            screen_day: String::new(),
            habits: vec![],
        }
    }
}

/// Alarmın bir sonraki çalacağı an.
fn next_alarm(now: i64, alarm: u32) -> i64 {
    let today = now - now.rem_euclid(DAY) + alarm as i64;
    if today > now { today } else { today + DAY }
}

/// Kullanıcının klavye veya fareye son dokunuşundan beri geçen dakika.
fn idle_minutes() -> u32 {
    use windows::Win32::System::SystemInformation::GetTickCount;
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetLastInputInfo(&mut info);
        GetTickCount().wrapping_sub(info.dwTime) / 60_000
    }
}

/// Bir süredir klavyeye ve fareye dokunulmadı.
pub fn is_idle() -> bool {
    idle_minutes() >= AWAY
}

#[derive(Clone, Copy, Default)]
struct Stopwatch {
    before: Duration,
    since: Option<Instant>,
}

impl Stopwatch {
    fn elapsed(&self, now: Instant) -> Duration {
        self.before + self.since.map_or(Duration::ZERO, |at| now.duration_since(at))
    }
}

pub struct Tiles {
    model: Rc<VecModel<Tile>>,
    history: Rc<VecModel<f32>>,
    /// Okun arkasındaki ızgarada görünenler.
    tray_rows: RefCell<Vec<tray::Row>>,
    tray_known: RefCell<Vec<tray::Entry>>,
    tray_live: RefCell<Vec<trayhost::Live>>,
    tray_click: Cell<Option<(usize, Instant)>>,
    file: PathBuf,
    pub notes: crate::notes::Notes,
    /// Hatırlatmalara en son bakılan dakika.
    reminded: Cell<i64>,
    saved: RefCell<Saved>,
    /// Dosyanın son bilinen hali: elle değiştirildiği buradan anlaşılır.
    on_disk: RefCell<String>,
    /// Dosya açılışta okunamadı: okunana kadar üstüne yazılmaz.
    locked: Cell<bool>,
    stopwatch: Cell<Stopwatch>,
    pomodoro: Cell<Option<Countdown>>,
    resting: Cell<bool>,
    /// En son yenilendiğinde barda olanlar.
    shown: RefCell<Vec<Kind>>,
    /// Farenin üstünde durduğu widget'ın ortası.
    pub center: Cell<f32>,
    /// Haber widget'larında kaçıncı başlık gösteriliyor?
    stories: RefCell<HashMap<usize, usize>>,
    /// Ara vermeden geçen dakikalar.
    busy: Cell<u32>,
    last_minute: Cell<i64>,
    second_timer: Timer,
    flash_timer: Timer,
}

fn tile(glyph: &str, text: impl Into<slint::SharedString>) -> Tile {
    Tile { glyph: glyph.into(), text: text.into(), ..Default::default() }
}

/// Sıfırsa boş kalan sayı.
fn some(count: usize) -> String {
    if count == 0 { String::new() } else { count.to_string() }
}

fn ring(value: f32, text: String) -> Tile {
    Tile { value, text: text.into(), ..Default::default() }
}

/// Tek program varken "en dolu" olan da odur, tekerlek boşuna dönmesin.
fn limit_views(tools: usize) -> usize {
    if tools > 1 { tools + 1 } else { 1 }
}

fn percent(value: i32) -> Tile {
    Tile { warn: value >= 90, chars: 4, ..ring(value as f32 / 100.0, trf!("%{}", value)) }
}

const WEATHER: &[Kind] = &[
    Kind::Weather,
    Kind::Tomorrow,
    Kind::Hourly,
    Kind::Rain,
    Kind::Wind,
    Kind::Humidity,
    Kind::Uv,
    Kind::Sun,
    Kind::Air,
];

const QUOTES: [Kind; 8] =
    [Kind::Dollar, Kind::Euro, Kind::Sterling, Kind::Gold, Kind::Bitcoin, Kind::Ethereum, Kind::Bist, Kind::Stock];

const STORIES: [Kind; 7] =
    [Kind::Headlines, Kind::WorldNews, Kind::Economy, Kind::Tech, Kind::Sport, Kind::Health, Kind::Culture];

/// Saat widget'ı saniyeyi gösteriyor mu? Dik barın enine sığmaz.
fn clock_ticks(app: &App) -> bool {
    let config = app.bar.config();
    config.clock_seconds && !config.edge.is_upright()
}

impl Tiles {
    pub fn new(dir: &std::path::Path) -> Self {
        let file = dir.join("widgets.toml");
        let read = crate::config::read_at_start(&file);
        let locked = read.as_ref().is_err_and(|e| {
            crate::log(&format!("widget kayıtları açılamadı, yeniden denenecek: {e}"));
            true
        });
        let on_disk = read.ok().flatten().unwrap_or_default();
        let saved = toml::from_str(&on_disk).unwrap_or_else(|e| {
            crate::log(&format!("widget kayıtları okunamadı: {e}"));
            crate::config::set_aside(&file);
            Saved::default()
        });
        let tiles: Vec<Tile> = Kind::ALL.iter().map(|k| tile(k.info().glyph, "")).collect();
        let tiles = Self {
            model: Rc::new(tiles.into()),
            history: Rc::new(vec![0.0; HISTORY].into()),
            tray_rows: RefCell::default(),
            tray_known: RefCell::default(),
            tray_live: RefCell::default(),
            tray_click: Cell::default(),
            file,
            notes: crate::notes::Notes::new(&dir),
            reminded: Cell::new(local_minutes()),
            saved: RefCell::new(saved),
            on_disk: RefCell::new(on_disk),
            locked: Cell::new(locked),
            stopwatch: Cell::default(),
            pomodoro: Cell::default(),
            resting: Cell::default(),
            shown: RefCell::default(),
            center: Cell::default(),
            stories: RefCell::default(),
            busy: Cell::default(),
            last_minute: Cell::default(),
            second_timer: Timer::default(),
            flash_timer: Timer::default(),
        };
        tiles.set(Kind::Dice, tile("\u{F158}", tr("Zar at")));
        tiles.set(Kind::Coin, tile("\u{E8C7}", tr("Yazı tura")));
        tiles.set(Kind::Decide, tile("\u{E897}", tr("Karar ver")));
        tiles
    }

    pub fn connect(&self, data: &Data) {
        data.set_tiles(ModelRc::from(self.model.clone()));
        data.set_cpu_history(ModelRc::from(self.history.clone()));
        data.on_tile_clicked(|row| {
            with_app(|app| app.tiles.clicked(app, Kind::ALL[row as usize]));
        });
        data.on_tile_pressed(|row| {
            with_app(|app| app.tiles.pressed(app, Kind::ALL[row as usize]));
        });
        data.on_tile_scrolled(|row, by| {
            with_app(|app| app.tiles.scrolled(app, Kind::ALL[row as usize], by));
        });
        data.on_tile_hovered(|row, center| {
            with_app(|app| app.tile_hovered(usize::try_from(row).ok().map(|row| Kind::ALL[row]), center));
        });
    }

    fn set(&self, kind: Kind, mut tile: Tile) {
        for text in [&mut tile.text, &mut tile.sub] {
            // Haber başlığı gibi dışarıdan gelen yazılar satır sonu taşıyabilir; barda tek satır var.
            if text.contains(['\n', '\r']) {
                *text = one_line(text).into();
            }
        }
        let row = kind as usize;
        if tile.icon.size().width == 0
            && let Some(old) = self.model.row_data(row)
        {
            tile.icon = old.icon;
        }
        if self.model.row_data(row).as_ref() != Some(&tile) {
            self.model.set_row_data(row, tile);
        }
    }

    /// Birkaç değerli görünüşler. Diziler aynıysa hiçbir şey baştan çizilmez.
    fn set_row(&self, kind: Kind, tile: Tile, values: Vec<f32>, names: Vec<slint::SharedString>) {
        let names: Vec<slint::SharedString> = names.iter().map(|name| one_line(name).into()).collect();
        let same = self.model.row_data(kind as usize).is_some_and(|old| old.more.iter().eq(values.iter().copied()) && old.names.iter().eq(names.iter().cloned()));
        if !same {
            self.set(kind, Tile { more: ModelRc::new(VecModel::from(values)), names: ModelRc::new(VecModel::from(names)), ..tile });
        }
    }

    fn shows(&self, app: &App, kinds: &[Kind]) -> bool {
        kinds.iter().any(|kind| app.board.shows(*kind))
    }

    /// Windows'un parçalarını açan widget'ların özgün simgeleri.
    fn load_icons(&self, app: &App) {
        let missing = |kind: &Kind| self.model.row_data(*kind as usize).is_some_and(|tile| tile.icon.size().width == 0);
        for kind in Kind::ALL.iter().copied().filter(|kind| app.board.shows(*kind)).filter(missing) {
            self.load_icon(kind);
        }
    }

    fn load_icon(&self, kind: Kind) {
        let Some(program) = kind.program() else { return };
        catalog::icons(vec![program.to_owned()], move |_, pixels| {
            let Some(pixels) = pixels else { return };
            crate::on_app(move |app| {
                let icon = Image::from_rgba8_premultiplied(pixels);
                if let Some(tile) = app.tiles.model.row_data(kind as usize) {
                    app.tiles.set(kind, Tile { icon, ..tile });
                }
            });
        });
    }

    /// Bardaki widget'lar veya barın görünürlüğü değişince çağrılır.
    pub fn sync(&self, app: &App) {
        let shown: Vec<Kind> = Kind::ALL.iter().copied().filter(|k| app.board.shows(*k)).collect();
        if *self.shown.borrow() != shown {
            let changed = |kind: Kind| shown.contains(&kind) != self.shown.borrow().contains(&kind);
            let (tray_changed, copied_changed) = (changed(Kind::Tray) || changed(Kind::Apps), changed(Kind::Copied));
            self.shown.replace(shown);
            self.minute(app);
            self.levels_changed(app);
            self.network_changed(app);
            self.todos_changed(app);
            self.timer_changed(app);
            self.clipboard_changed(app);
            self.windows_changed(app);
            self.update_note();
            self.show_profile(app);
            self.show_shelf(app);
            self.show_mail(app);
            self.load_icons(app);
            app.inbox.sync(app);
            app.island.show_weather(app);
            if tray_changed {
                self.sync_tray(app);
            }
            if copied_changed {
                app.watch_clipboard();
            }
        }
        app.facts.sync(app);
        self.second(app);
    }

    fn show_clock(&self, app: &App, now: &SYSTEMTIME) {
        let clock = system::clock();
        let time = if clock_ticks(app) { system::seconds(now) } else { clock.time };
        self.set(Kind::Clock, Tile { chars: time.chars().count() as i32, sub: clock.date.into(), ..tile("", time) });
    }

    /// Her dakika başında.
    pub fn minute(&self, app: &App) {
        let now = unsafe { GetLocalTime() };
        let today = Date::today();
        self.show_clock(app, &now);
        self.set(Kind::Date, Tile { sub: today.format("ddd").to_uppercase().into(), ..tile("", today.day.to_string()) });
        // "52." yalnızca Türkçe ve Almancada sıra sayısı demektir.
        let dot = if matches!(crate::lang::current(), crate::config::Language::Turkish | crate::config::Language::German) { "." } else { "" };
        let week = format!("{}{dot}", almanac::week(today));
        self.set(Kind::Week, Tile { sub: tr("hafta").into(), ..tile("", week) });
        let passed = (now.wHour as f32 * 60.0 + now.wMinute as f32) / 1440.0;
        self.set(Kind::Day, Tile { sub: tr("gün").into(), ..ring(passed, trf!("%{}", format_args!("{:.0}", (passed * 100.0).floor()))) });
        let year = almanac::year_progress(today);
        self.set(Kind::Year, Tile { sub: today.year.to_string().into(), ..ring(year, trf!("%{}", format_args!("{:.0}", (year * 100.0).floor()))) });
        self.set(Kind::NewYear, Tile { sub: tr("yılbaşına").into(), ..tile("\u{E7C1}", trf!("{} gün", almanac::days_to_new_year(today))) });
        let phase = almanac::moon(today);
        self.set(Kind::Moon, ring(phase, almanac::moon_name(phase).into()));
        self.set(Kind::Greeting, tile("", almanac::greeting(now.wHour as u32)));
        self.set(Kind::Sunny, Tile { on: almanac::is_festive(today), ..Tile::default() });
        self.set(Kind::Uptime, tile("\u{E7E8}", almanac::duration(meters::uptime_minutes())));
        self.update_city();
        let digits = [now.wHour / 10, now.wHour % 10, now.wMinute / 10, now.wMinute % 10];
        let names: Vec<slint::SharedString> = digits.iter().map(|d| d.to_string().into()).collect();
        self.set_row(Kind::Flip, Tile::default(), vec![], names);
        let lights = digits.iter().flat_map(|d| [8, 4, 2, 1].map(|bit| if d & bit != 0 { 1.0 } else { 0.0 })).collect();
        self.set_row(Kind::Binary, Tile::default(), lights, vec![]);
        self.set(Kind::Words, tile("", almanac::in_words(now.wHour as u32, now.wMinute as u32)));
        let utc = unsafe { windows::Win32::System::SystemInformation::GetSystemTime() };
        self.set(Kind::Utc, Tile { sub: "UTC".into(), ..tile("", format!("{:02}:{:02}", utc.wHour, utc.wMinute)) });
        app.usage.settle(app);
        self.usage_changed(app);
        let stamp = local_minutes();
        if self.last_minute.replace(stamp) != stamp {
            self.count_minute(app);
        }
        if self.locked.get() {
            self.reload(app);
        }
        self.check_alarm(app, stamp);
        self.check_reminders(app, stamp);
        self.update_agenda(app);
        // Kimse bakmıyorken ne ölçülür ne de internete sorulur; uyanınca bu işlev bir kez daha çalışır.
        if !app.is_asleep() {
            self.update_feeds(app);
            app.facts.minute(app);
            app.cards.refresh(app);
            if self.shows(app, &[Kind::Recycle]) {
                self.update_recycle();
            }
            let sky = [Card::Weather, Card::Hourly, Card::Sun, Card::Air];
            if self.shows(app, WEATHER) || app.board.panel().0.iter().any(|card| sky.contains(card)) {
                app.island.refresh_weather();
            }
        }
        if self.shows(app, &[Kind::Sun]) {
            app.island.with_forecast(|f| f.map(|f| self.update_sun(f)));
        }
        // Mesai geriye sayar, su ve alışkanlıklar gece yarısı sıfırlanır.
        self.update_saved();
    }

    /// Saniyede bir, yalnızca saniye gösteren bir şey varken.
    pub fn second(&self, app: &App) {
        let now = Instant::now();
        let time = unsafe { GetLocalTime() };
        let shown = system::seconds(&time);
        self.set(Kind::Seconds, Tile { chars: shown.chars().count() as i32, ..tile("", shown) });
        self.show_clock(app, &time);

        let watch = self.stopwatch.get();
        let elapsed = watch.elapsed(now);
        let text = crate::countdown::format(Duration::from_secs(elapsed.as_secs()));
        self.set(Kind::Stopwatch, Tile { on: watch.since.is_some(), chars: text.len() as i32, ..tile("\u{E916}", text) });

        let mut pomodoro = self.pomodoro.get();
        if pomodoro.is_some_and(|c| c.is_over(now)) {
            self.resting.set(!self.resting.get());
            let mut next = Countdown::start(self.phase(), now);
            // Sıradaki bölüm, istenmediyse kendiliğinden başlamaz.
            if !self.saved.borrow().flow {
                next.toggle(now);
            }
            pomodoro = Some(next);
            self.pomodoro.set(pomodoro);
            chime(app);
            let (name, detail) = if self.resting.get() { (tr("Mola zamanı"), tr("Pomodoro bitti")) } else { (tr("Çalışma zamanı"), tr("Mola bitti")) };
            app.notice.show(app, crate::notice::News { glyph: "\u{E7BE}", name: name.into(), detail: detail.into(), hue: 25.0, ..Default::default() });
        }
        let shown = pomodoro.unwrap_or_else(|| Countdown::start(self.phase(), now));
        let running = pomodoro.is_some_and(|c| c.is_running());
        self.set(Kind::Pomodoro, Tile {
            sub: if self.resting.get() { tr("mola") } else if running { tr("çalış") } else { "pomodoro" }.into(),
            chars: 5,
            ..ring(shown.progress(now), shown.text(now))
        });

        let cards = app.island.visible_cards(app);
        let face = cards.contains(&Card::Clock);
        if face {
            Data::get(app.island.panel()).set_second(time.wSecond as i32);
        }
        app.cards.refresh_only(app, &[Card::Pomodoro, Card::Stopwatch]);
        if running {
            app.quick.refresh(app);
        }
        app.island.show_counter(app);
        let asleep = app.is_asleep();
        let input_visible = app.board.shows(Kind::InputLanguage);
        if input_visible {
            self.refresh_input_language();
        }
        let every_second = input_visible || self.shows(app, &[Kind::Seconds]) || (clock_ticks(app) && self.shows(app, &[Kind::Clock])) || face;
        let ticking = (every_second
            || ((self.shows(app, &[Kind::Stopwatch]) || cards.contains(&Card::Stopwatch) || self.shows(app, &[Kind::Island])) && watch.since.is_some()))
            && !asleep;
        // Pomodoro kimse bakmıyorken de bitince haber vermeli, ama arada uyandırmaz.
        if ticking || running {
            let next = if asleep {
                shown.left(now) + Duration::from_millis(5)
            } else if running && !ticking {
                shown.next_tick(now)
            } else if every_second {
                Duration::from_millis(1005 - time.wMilliseconds.min(999) as u64)
            } else {
                Duration::from_millis(1005 - elapsed.subsec_millis() as u64)
            };
            self.second_timer.start(TimerMode::SingleShot, next, || {
                with_app(|app| app.tiles.second(app));
            });
        } else {
            self.second_timer.stop();
        }
    }

    fn phase(&self) -> Duration {
        let saved = self.saved.borrow();
        MINUTE * if self.resting.get() { saved.rest } else { saved.work }
    }

    pub fn sampled(&self, app: &App) {
        let now = app.facts.now();
        let shown = percent(now.cpu.unwrap_or(0));
        self.set(Kind::Cpu, Tile { sub: "CPU".into(), ..shown.clone() });
        self.set(Kind::CpuGraph, shown);
        if let Some(cpu) = now.cpu.filter(|_| app.board.shows(Kind::CpuGraph)) {
            let mut history: Vec<f32> = self.history.iter().skip(1).collect();
            history.push(cpu as f32 / 100.0);
            self.history.set_vec(history);
        }
        self.set(Kind::Ram, Tile { sub: "RAM".into(), ..percent(now.ram) });
        let speed = |bytes| format!("{}/s", meters::size(bytes));
        self.set(Kind::Net, Tile { sub: speed(now.up).into(), ..tile("", speed(now.down)) });
    }

    /// Arka planda okunan bir ölçü geldi.
    pub fn facts_changed(&self, app: &App) {
        let now = app.facts.now();
        self.set(Kind::Gpu, Tile { sub: "GPU".into(), ..percent(now.load.gpu.unwrap_or(0)) });
        if app.board.shows(Kind::Bars) {
            let values = [now.cpu, Some(now.ram), now.load.gpu, now.load.disk].map(|v| v.unwrap_or(0) as f32 / 100.0);
            self.set_row(Kind::Bars, Tile::default(), values.to_vec(), ["CPU", "RAM", "GPU", tr("DİSK")].map(Into::into).to_vec());
        }
        let top = now.processes.first();
        self.set(Kind::TopApp, Tile {
            sub: top.map(|p| meters::size(p.bytes as f64)).unwrap_or_default().into(),
            ..tile("\u{E7B8}", top.map_or("…", |p| p.name.as_str()))
        });
        self.set(Kind::Processes, Tile { sub: tr("işlem").into(), ..tile("\u{E9F5}", now.process_count.to_string()) });
        if let Some(system) = now.drives.iter().find(|d| d.root == "C:\\").or(now.drives.first()) {
            let used = 1.0 - system.free as f32 / system.total.max(1) as f32;
            self.set(Kind::Disk, Tile { sub: tr("boş").into(), warn: used >= 0.9, ..ring(used, meters::size(system.free as f64)) });
        }
        let free: u64 = now.drives.iter().map(|d| d.free).sum();
        self.set(Kind::Drives, Tile { sub: trf!("{} disk", now.drives.len()).into(), ..tile("\u{EDA2}", meters::size(free as f64)) });
        let (text, warn) = match now.ping {
            None => ("…".to_owned(), false),
            Some(None) => (tr("Cevap yok").to_owned(), true),
            Some(Some(ms)) => (format!("{ms} ms"), ms >= 150),
        };
        self.set(Kind::Ping, Tile { warn, chars: 5, ..tile("\u{E701}", text) });
        self.set(Kind::LocalIp, tile("\u{E968}", now.adapter.as_ref().map_or(tr("Bağlı değil"), |a| a.address.as_str())));
        self.set(Kind::RecentFile, tile("\u{E81C}", now.opened.first().map_or(tr("Dosya yok"), |f| f.name.as_str())));
        let latest = now.downloads.first();
        self.set(Kind::LatestDownload, Tile {
            sub: latest.map(|f| recent::ago(f.changed)).unwrap_or_default().into(),
            ..tile("\u{E896}", latest.map_or(tr("Dosya yok"), |f| f.name.as_str()))
        });
    }

    /// Bağlı Bluetooth cihazları veya şarjları değişti.
    pub fn devices_changed(&self, app: &App) {
        let devices = app.bluetooth.devices();
        let shown = devices.iter().find(|d| d.connected && d.battery.is_some()).or(devices.iter().find(|d| d.connected));
        self.set(Kind::Headset, match shown {
            Some(d) => Tile {
                warn: d.battery.is_some_and(|b| b <= 20),
                sub: d.name.as_str().into(),
                ..tile(d.glyph(), d.battery.map_or(tr("Bağlı").into(), |b| trf!("%{}", b)))
            },
            None => Tile { sub: if devices.is_empty() { tr("Cihaz yok") } else { tr("Bağlı değil") }.into(), ..tile("\u{E7F6}", "") },
        });
    }

    /// Fiyat veya haber geldi.
    pub fn feeds_changed(&self, app: &App) {
        for kind in QUOTES.into_iter().filter(|k| app.board.shows(*k)) {
            let Some(asset) = self.asset_of(kind) else { continue };
            let quote = app.feeds.quote(&asset, Range::Day);
            self.set(kind, match quote {
                Some(q) => Tile {
                    sub: asset.short().into(),
                    on: true,
                    warn: q.change < 0.0,
                    glyph: finance::percent(q.change).into(),
                    path: finance::chart(&q.points, 100.0, 40.0).0.into(),
                    ..tile("", asset.format(q.price))
                },
                None => Tile { sub: asset.short().into(), ..tile("", "…") },
            });
        }
        for kind in STORIES.into_iter().filter(|k| app.board.shows(*k)) {
            let Some(topic) = cards::topic_of(kind) else { continue };
            let items = app.feeds.news(topic);
            let missing = if app.feeds.failed(topic) { tr("Habere ulaşılamadı") } else { tr("Yükleniyor…") };
            let at = self.stories.borrow().get(&(kind as usize)).copied().unwrap_or(0);
            let title = items.get(at % items.len().max(1)).map_or(missing, |item| item.title.as_str());
            self.set(kind, tile(kind.info().glyph, title));
        }
        let (gifts_failed, deals_failed) = app.feeds.games_failed();
        let missing = |failed| if failed { tr("Mağazaya ulaşılamadı") } else { tr("Yükleniyor…") };
        let at = |kind: Kind, count: usize| self.stories.borrow().get(&(kind as usize)).copied().unwrap_or(0) % count.max(1);
        if app.board.shows(Kind::FreeGame) {
            let gifts = app.feeds.gifts();
            let shown = gifts.as_ref().map(|gifts| gifts.get(at(Kind::FreeGame, gifts.len())));
            self.set(Kind::FreeGame, match shown {
                Some(Some(gift)) => Tile { sub: cards::gift_time(gift).into(), ..tile("\u{E7FC}", gift.title.as_str()) },
                Some(None) => tile("\u{E7FC}", tr("Şu an bedava oyun yok")),
                None => tile("\u{E7FC}", missing(gifts_failed)),
            });
        }
        if app.board.shows(Kind::Deals) {
            let deals = app.feeds.deals();
            let shown = deals.as_ref().map(|deals| deals.get(at(Kind::Deals, deals.len())));
            self.set(Kind::Deals, match shown {
                Some(Some(deal)) => Tile { sub: format!("-{} {}", trf!("%{}", deal.percent), deal.price).into(), ..tile("\u{E8EC}", deal.title.as_str()) },
                Some(None) => tile("\u{E8EC}", tr("Şu an indirim yok")),
                None => tile("\u{E8EC}", missing(deals_failed)),
            });
        }
        if app.board.shows(Kind::Limits) {
            let reports = app.feeds.limits();
            // Önce dolmaya en yakın olan, tekerlekle programlar tek tek.
            let shown = reports.as_ref().and_then(|reports| match at(Kind::Limits, limit_views(reports.len())) {
                0 => reports.iter().filter(|r| r.fullest().is_some()).max_by(|a, b| a.fullest().map_or(0.0, |l| l.used).total_cmp(&b.fullest().map_or(0.0, |l| l.used))),
                which => reports.get(which - 1),
            });
            self.set(Kind::Limits, match shown {
                Some(report) => Tile { sub: report.tool.short().into(), ..report.fullest().map_or(ring(0.0, "–".into()), |limit| percent(limit.percent())) },
                None => ring(0.0, if reports.is_some() { "–" } else { "…" }.into()),
            });
        }
    }

    /// Bugün en çok kullanılan uygulama.
    pub fn usage_changed(&self, app: &App) {
        if app.board.shows(Kind::AppTime) {
            self.set(Kind::AppTime, match app.usage.list(false).first() {
                Some(top) => Tile { sub: almanac::duration(top.minutes as u64).into(), ..tile("\u{E916}", top.name.as_str()) },
                None => tile("\u{E916}", tr("Saymaya başladı")),
            });
        }
    }

    /// Bardaki fiyat ve haberler eskidiyse yenilerini ister.
    fn update_feeds(&self, app: &App) {
        for asset in QUOTES.into_iter().filter(|k| app.board.shows(*k)).filter_map(|k| self.asset_of(k)) {
            app.feeds.want_quote(&asset, Range::Day);
        }
        for topic in STORIES.into_iter().filter(|k| app.board.shows(*k)).filter_map(cards::topic_of) {
            app.feeds.want_news(topic);
        }
        if app.board.shows(Kind::FreeGame) {
            app.feeds.want_gifts();
        }
        if app.board.shows(Kind::Deals) {
            app.feeds.want_deals();
        }
        if app.board.shows(Kind::Limits) {
            app.feeds.want_limits(SLOW_LIMITS);
        }
        self.feeds_changed(app);
    }

    pub fn asset_of(&self, kind: Kind) -> Option<Asset> {
        Some(match kind {
            Kind::Dollar => Asset::Dollar,
            Kind::Euro => Asset::Euro,
            Kind::Sterling => Asset::Sterling,
            Kind::Gold => Asset::Gold,
            Kind::Bitcoin => Asset::Bitcoin,
            Kind::Ethereum => Asset::Ethereum,
            Kind::Bist => Asset::Bist,
            Kind::Stock => {
                let saved = self.saved.borrow();
                Asset::Stock(saved.stocks.get(saved.stock % saved.stocks.len().max(1))?.clone())
            }
            _ => return None,
        })
    }

    /// Grafik kartında gezilebilenler.
    pub fn assets(&self) -> Vec<Asset> {
        Asset::MARKET.into_iter().chain(self.saved.borrow().stocks.iter().cloned().map(Asset::Stock)).collect()
    }

    /// Kopyalanan yazı yalnızca bu widget bardayken okunur ve bellekte kalır.
    pub fn clipboard_changed(&self, app: &App) {
        if app.board.shows(Kind::Copied) {
            let text = clipboard::text(4096).unwrap_or_default();
            let line: String = one_line(&text).chars().take(60).collect();
            let shown = if line.is_empty() {
                tr("Yazı yok").into()
            } else if clipboard::looks_secret(&text) {
                tr("Gizli yazı").into()
            } else {
                line
            };
            self.set(Kind::Copied, tile("\u{E8C8}", shown));
        }
    }

    pub fn windows_changed(&self, app: &App) {
        self.set(Kind::WindowCount, tile("\u{E737}", app.apps.open_count().to_string()));
    }

    /// Mola ve ekran süresi: bilgisayar başında geçen dakikalar.
    fn count_minute(&self, app: &App) {
        if !self.shows(app, &[Kind::Break, Kind::ScreenTime]) && !app.board.panel().0.contains(&Card::Break) {
            return;
        }
        self.start_day();
        let away = is_idle();
        // Ekran kilitliyken geçen süre sayılmaz; oyun ve film sayılır.
        if !away && app.bar.is_away() {
            return;
        }
        self.busy.set(if away { 0 } else { self.busy.get() + 1 });
        if !away {
            let mut saved = self.saved.borrow_mut();
            saved.screen_minutes += 1;
            // Her dakika diske yazılmaz.
            if saved.screen_minutes.is_multiple_of(5) {
                drop(saved);
                self.save();
            }
        }
        let limit = self.saved.borrow().break_after;
        if self.busy.get() == limit && (app.board.shows(Kind::Break) || app.board.panel().0.contains(&Card::Break)) {
            chime(app);
            app.notice.show(app, crate::notice::News {
                glyph: "\u{EC32}",
                name: tr("Biraz ara ver").into(),
                detail: trf!("{} dakikadır aralıksız çalışıyorsun", limit),
                hue: 165.0,
                ..Default::default()
            });
        }
    }

    fn check_alarm(&self, app: &App, now: i64) {
        let Some(at) = self.saved.borrow().alarm_at else { return };
        if now < at {
            return;
        }
        self.change_saved(|s| s.alarm_at = s.alarm_daily.then(|| next_alarm(now, s.alarm)));
        // Bilgisayar o saatte kapalıysa saatler sonra çalmasın.
        if now - at <= 30 {
            let time = hm(self.saved.borrow().alarm);
            if app.island.alarm(app, &time) {
                return;
            }
            app.notice.show(app, crate::notice::News {
                glyph: "\u{EA8F}",
                name: time,
                detail: tr("Alarm").into(),
                hue: 25.0,
                action: Some((tr("Kapat"), |app| app.island.stop_ringing())),
                stay: true,
                ..Default::default()
            });
        }
    }

    /// Saati gelen işler. Çanı kapatılan iş haber vermez.
    fn check_reminders(&self, app: &App, now: i64) {
        // Bilgisayar o saatte kapalıysa saatler sonra haber vermesin.
        let since = self.reminded.replace(now).max(now - 30);
        let due: Vec<(String, u32)> = app.island.with_todos(|todos| {
            let at = |t: &crate::todos::Todo| Some(t.date()?.to_days() * DAY + t.minute()? as i64);
            todos.items().iter().filter(|t| !t.done && !t.quiet && at(t).is_some_and(|m| m > since && m <= now)).filter_map(|t| Some((t.text.clone(), t.minute()?))).collect()
        });
        let Some((_, minute)) = due.first() else { return };
        unsafe {
            let _ = PlaySoundW(w!("Notification.Reminder"), None, SND_ALIAS | SND_ASYNC);
        }
        app.notice.show(app, crate::notice::News {
            glyph: "\u{EA8F}",
            detail: hm(*minute),
            name: due.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>().join(", "),
            hue: 12.0,
            action: Some((tr("Tamam"), |_| {})),
            stay: true,
            ..Default::default()
        });
    }

    /// Kalan oran, yazı, çalışıyor mu, molada mı.
    pub fn pomodoro_state(&self) -> (f32, String, bool, bool) {
        let now = Instant::now();
        let shown = self.pomodoro.get().unwrap_or_else(|| Countdown::start(self.phase(), now));
        let running = self.pomodoro.get().is_some_and(|c| c.is_running());
        (shown.progress(now), shown.text(now), running, self.resting.get())
    }

    pub fn toggle_pomodoro(&self, app: &App) {
        let now = Instant::now();
        self.pomodoro.set(Some(match self.pomodoro.get() {
            Some(mut countdown) => {
                countdown.toggle(now);
                countdown
            }
            None => Countdown::start(self.phase(), now),
        }));
        self.second(app);
        app.quick.refresh(app);
    }

    pub fn reset_pomodoro(&self, app: &App) {
        self.pomodoro.set(None);
        self.resting.set(false);
        self.second(app);
        app.quick.refresh(app);
    }

    /// Süresi değişen bölüm sürüyorsa geçen kısmı korunur.
    pub fn change_pomodoro(&self, app: &App, change: impl FnOnce(&mut Saved)) {
        self.change_saved(change);
        let now = Instant::now();
        self.pomodoro.set(self.pomodoro.get().map(|mut countdown| {
            countdown.resize(self.phase(), now);
            countdown
        }));
        self.second(app);
        app.quick.refresh(app);
    }

    /// Kronometrenin yazısı ve çalışıp çalışmadığı.
    pub fn stopwatch_state(&self) -> (String, bool) {
        let watch = self.stopwatch.get();
        (crate::countdown::format(Duration::from_secs(watch.elapsed(Instant::now()).as_secs())), watch.since.is_some())
    }

    pub fn toggle_stopwatch(&self, app: &App) {
        let (watch, now) = (self.stopwatch.get(), Instant::now());
        self.stopwatch.set(match watch.since {
            Some(_) => Stopwatch { before: watch.elapsed(now), since: None },
            None => Stopwatch { since: Some(now), ..watch },
        });
        self.second(app);
    }

    pub fn toggle_alarm(&self, app: &App) {
        // Çalarken basan kurmak değil susturmak ister.
        if app.island.is_alarming() {
            return app.island.stop_alarm();
        }
        if app.notice.is_staying() {
            app.island.stop_ringing();
            return app.notice.close();
        }
        let now = local_minutes();
        self.change_saved(|s| s.alarm_at = if s.alarm_at.is_some() { None } else { Some(next_alarm(now, s.alarm)) });
    }

    /// Kurulu alarmın saati, yoksa boş.
    pub fn alarm_text(&self) -> String {
        self.saved.borrow().alarm_at.map(|at| hm(at.rem_euclid(DAY) as u32)).unwrap_or_default()
    }

    pub fn snooze(&self) {
        self.change_saved(|s| s.alarm_at = Some(local_minutes() + 5));
    }

    /// Durdurulmuş ama sıfırlanmamış kronometre.
    pub fn stopwatch_waits(&self) -> bool {
        !self.stopwatch.get().before.is_zero()
    }

    /// Saat değişince kurulu alarm da yeni saate geçer.
    pub fn move_alarm(&self, by: i32) {
        let now = local_minutes();
        self.change_saved(|s| {
            s.alarm = (s.alarm as i32 + by).rem_euclid(DAY as i32) as u32;
            s.alarm_at = s.alarm_at.map(|_| next_alarm(now, s.alarm));
        });
    }

    /// Aralıksız geçen dakikalar.
    pub fn busy_minutes(&self) -> u32 {
        self.busy.get()
    }

    pub fn took_break(&self) {
        self.busy.set(0);
        self.update_saved();
    }

    pub fn toggle_timer(&self, app: &App) {
        app.island.toggle_timer(self.saved.borrow().timer);
    }

    pub fn saved(&self) -> Ref<'_, Saved> {
        self.saved.borrow()
    }

    pub fn levels_changed(&self, app: &App) {
        let show = |v: f32| trf!("%{}", format_args!("{:.0}", v * 100.0));
        let speaker = app.quick.level(Device::Speaker);
        let text = if !speaker.present { tr("Yok").into() } else if speaker.muted { tr("Sessiz").into() } else { show(speaker.volume) };
        self.set(Kind::Volume, Tile { chars: 4, ..tile(quick::volume_glyph(speaker), text) });
        let mic = app.quick.level(Device::Microphone);
        let (glyph, text) = match mic {
            m if !m.present => ("\u{F781}", tr("Yok").to_owned()),
            m if m.muted => ("\u{F781}", tr("Kapalı").to_owned()),
            m => ("\u{E720}", show(m.volume)),
        };
        self.set(Kind::Mic, Tile { warn: mic.present && mic.muted, ..tile(glyph, text) });
        let screen = app.quick.screen();
        self.set(Kind::Brightness, tile("\u{E706}", screen.map_or(tr("Yok").into(), show)));
        self.set(Kind::DarkMode, Tile { on: quick::is_dark(), ..tile("\u{E708}", "") });
    }

    pub fn network_changed(&self, app: &App) {
        let status = app.quick.status();
        let name = if status.name.is_empty() { tr("Bağlantı yok").to_owned() } else { status.name.clone() };
        // Oturum açılırken ağ bardan sonra gelir; hava durumu dakikayı beklemesin.
        if status.online && self.shows(app, WEATHER) {
            app.island.refresh_weather();
        }
        self.set(Kind::Connection, Tile { warn: !status.online, ..tile(quick::network_glyph(&status), name) });
    }

    pub fn editing_changed(&self, editing: bool) {
        self.set(Kind::Edit, Tile { on: editing, ..tile("\u{E70F}", "") });
    }

    pub fn todos_changed(&self, app: &App) {
        let (first, done, total) = app.island.todo_summary();
        self.set(Kind::Todo, match first {
            Some(text) => tile("\u{E739}", text),
            None => Tile { on: true, ..tile("\u{E73A}", if total == 0 { tr("İş yok") } else { tr("Hepsi bitti") }) },
        });
        self.set(Kind::TodoCount, ring(done as f32 / total.max(1) as f32, format!("{done}/{total}")));
        let (today, near) = app.island.todo_days();
        self.set(Kind::Today, Tile { sub: tr("bugün").into(), ..tile("\u{E8BF}", today.to_string()) });
        self.set(Kind::Deadline, match near {
            Some((text, days)) => Tile {
                warn: days <= 0,
                sub: match days {
                    ..0 => tr("gecikti").into(),
                    0 => tr("bugün").into(),
                    1 => tr("yarın").into(),
                    _ => trf!("{} gün", days).into(),
                },
                ..tile("\u{E823}", text)
            },
            None => tile("\u{E823}", tr("Tarihli iş yok")),
        });
        self.update_agenda(app);
        app.cards.refresh_only(app, &[Card::Agenda]);
    }

    /// Takvim yaprağı, sıradaki iş ve günün çizelgesi.
    fn update_agenda(&self, app: &App) {
        if !app.board.shows(Kind::Agenda) {
            return;
        }
        let today = Date::today();
        let now = almanac::minute_of_day();
        let (next, marks) = app.island.with_todos(|todos| {
            let open: Vec<_> = todos.of_day(today, today).into_iter().map(|i| &todos.items()[i]).filter(|t| !t.done).collect();
            let of_today = |t: &&&crate::todos::Todo| t.date() == Some(today);
            // Önce saati gelmemiş ilk iş, yoksa listenin başındaki.
            let next = open.iter().filter(of_today).find(|t| t.minute().is_some_and(|m| m >= now)).or(open.first());
            let marks: Vec<f32> = open.iter().filter(of_today).filter_map(|t| Some(t.minute()? as f32 / 1440.0)).collect();
            (next.map(|t| (t.text.clone(), t.minute().filter(|_| t.date() == Some(today)))), marks)
        });
        let (text, when) = match next {
            Some((text, Some(minute))) if minute >= now => (text, trf!("{}, {} sonra", hm(minute), almanac::duration((minute - now) as u64))),
            Some((text, Some(minute))) => (text, hm(minute)),
            Some((text, None)) => (text, tr("bugün").into()),
            None => (tr("Bugün boş").into(), today.format("d MMMM")),
        };
        let leaf = Tile { sub: today.format("ddd").to_uppercase().into(), value: now as f32 / 1440.0, ..tile("", today.day.to_string()) };
        let old = self.model.row_data(Kind::Agenda as usize);
        let same = old.is_some_and(|old| (old.value, &old.text) == (leaf.value, &leaf.text));
        if same {
            self.set_row(Kind::Agenda, leaf, marks, vec![text.into(), when.into()]);
        } else {
            let names: Vec<slint::SharedString> = vec![text.into(), when.into()];
            self.set(Kind::Agenda, Tile { more: ModelRc::new(VecModel::from(marks)), names: ModelRc::new(VecModel::from(names)), ..leaf });
        }
    }

    /// `missing`: tahmin yoksa yerinde ne yazacağı.
    pub fn weather_changed(&self, forecast: Option<&Forecast>, missing: &str) {
        let empty = |kind: Kind| Tile { sub: missing.into(), ..tile(kind.info().glyph, "") };
        let Some(f) = forecast else {
            for kind in WEATHER {
                self.set(*kind, empty(*kind));
            }
            return;
        };
        let sky = |sky: i32, degrees: String, text: &str| Tile {
            on: true, value: sky as f32, text: degrees.into(), sub: text.into(), ..Default::default()
        };
        self.set(Kind::Weather, sky(f.sky as i32, format!("{}°", f.temperature), f.text));
        if let Some(day) = f.days.get(1) {
            self.set(Kind::Tomorrow, sky(day.sky as i32, format!("{}° / {}°", day.high, day.low), tr("yarın")));
        }
        let rain = f.hours.iter().map(|h| h.rain).max().unwrap_or(0);
        self.set(Kind::Rain, Tile { sub: tr("yağış").into(), ..ring(rain as f32 / 100.0, trf!("%{}", rain)) });
        self.set(Kind::Wind, Tile { sub: trf!("km/sa {}", f.wind_from).into(), ..tile("\u{EBE6}", f.wind.to_string()) });
        self.set(Kind::Humidity, Tile { sub: tr("nem").into(), ..ring(f.humidity as f32 / 100.0, trf!("%{}", f.humidity)) });
        self.set(Kind::Uv, Tile { sub: cards::uv_name(f.uv).into(), ..tile("\u{E706}", format!("UV {:.0}", f.uv)) });
        self.update_sun(f);
        self.set(Kind::Air, match &f.air {
            Some(air) => Tile { warn: air.index > 60, sub: air.text().into(), ..tile("\u{E9CA}", trf!("HKİ {}", air.index)) },
            None => Tile { sub: tr("Ölçüm yok").into(), ..tile("\u{E9CA}", "") },
        });
    }

    fn update_sun(&self, f: &Forecast) {
        if !f.sun.is_empty() {
            let (rising, time) = cards::next_sun(&f.sun, almanac::minute_of_day());
            let (glyph, sub) = if rising { ("\u{ED39}", tr("doğuş")) } else { ("\u{ED3A}", tr("batış")) };
            self.set(Kind::Sun, Tile { sub: sub.into(), ..tile(glyph, time) });
        }
    }

    /// Adanın sayacı değişti veya başka süre seçildi.
    pub fn timer_changed(&self, app: &App) {
        let tile = match app.island.countdown() {
            Some((_, _, true)) => Tile { warn: true, ..ring(1.0, tr("Süre doldu").into()) },
            Some((progress, text, false)) => Tile { chars: text.len() as i32, ..ring(progress, text) },
            None => Tile { sub: tr("zamanlayıcı").into(), ..ring(0.0, trf!("{} dk", self.saved.borrow().timer)) },
        };
        self.set(Kind::Timer, tile);
        app.cards.refresh_only(app, &[Card::Timer]);
    }

    pub fn update_note(&self) {
        self.set(Kind::Note, tile("\u{E70B}", self.notes.first().unwrap_or(tr("Not ekle").into())));
    }

    fn update_city(&self) {
        if !self.shown.borrow().contains(&Kind::World) {
            return;
        }
        let (city, zone) = CITIES[self.saved.borrow().city % CITIES.len()];
        let time = almanac::time_in(zone).map_or("--:--".into(), |(h, m)| format!("{h:02}:{m:02}"));
        self.set(Kind::World, Tile { sub: tr(city).into(), ..tile("", time) });
    }

    /// Günlük sayılar yeni günde sıfırdan başlar.
    fn start_day(&self) {
        let today = Date::today().iso();
        let mut saved = self.saved.borrow_mut();
        if saved.water_day != today {
            (saved.water, saved.water_day) = (0, today.clone());
        }
        if saved.screen_day != today {
            (saved.screen_minutes, saved.screen_day) = (0, today);
        }
    }

    fn update_saved(&self) {
        self.start_day();
        let saved = self.saved.borrow();
        self.set(Kind::Water, Tile { on: saved.water >= saved.water_goal, sub: tr("bardak").into(), ..tile("\u{EB42}", saved.water.to_string()) });
        self.set(Kind::Counter, tile("\u{E8EF}", saved.counter.to_string()));
        self.set(Kind::Alarm, Tile { on: saved.alarm_at.is_some(), sub: if saved.alarm_at.is_some() { tr("kurulu") } else { tr("kapalı") }.into(), ..tile("\u{EA8F}", hm(saved.alarm)) });
        let left = saved.work_end as i64 - almanac::minute_of_day() as i64;
        self.set(Kind::WorkEnd, Tile {
            sub: trf!("{} çıkış", hm(saved.work_end)).into(),
            ..tile("\u{E821}", if left > 0 { almanac::duration(left as u64) } else { tr("Mesai bitti").into() })
        });
        let (busy, limit) = (self.busy.get(), saved.break_after.max(1));
        self.set(Kind::Break, Tile { sub: tr("mola").into(), warn: busy >= limit, ..ring(busy as f32 / limit as f32, trf!("{}/{} dk", busy, limit)) });
        self.set(Kind::ScreenTime, Tile { sub: tr("bugün").into(), ..tile("\u{E7F4}", almanac::duration(saved.screen_minutes as u64)) });
        let day = Date::today();
        let done = saved.habits.iter().filter(|h| h.done(day)).count();
        self.set(Kind::Habit, ring(done as f32 / saved.habits.len().max(1) as f32, if saved.habits.is_empty() { tr("Alışkanlık ekle").into() } else { format!("{done}/{}", saved.habits.len()) }));
        drop(saved);
        with_app(|app| app.island.show_counter(app));
    }

    pub fn change_saved(&self, change: impl FnOnce(&mut Saved)) {
        self.start_day();
        change(&mut self.saved.borrow_mut());
        self.save();
        self.update_saved();
        self.update_city();
    }

    fn save(&self) {
        // Okunamamış kayıtların üstüne varsayılanlar yazılmasın.
        if self.locked.get() {
            return;
        }
        let result = toml::to_string(&*self.saved.borrow()).map_err(io::Error::other).and_then(|text| {
            crate::config::write(&self.file, &text)?;
            self.on_disk.replace(text);
            Ok(())
        });
        if let Err(e) = result {
            crate::log(&format!("widget kayıtları yazılamadı: {e}"));
        }
    }

    /// Kullanıcı hisse listesini Not Defteri'nde değiştirmiş olabilir.
    pub fn reload(&self, app: &App) {
        // Kendi yazdığımız veya yarım kalmış dosya değil.
        let Ok(text) = crate::config::read(&self.file) else { return };
        self.locked.set(false);
        if text == *self.on_disk.borrow() {
            return;
        }
        match toml::from_str::<Saved>(&text) {
            Ok(saved) => {
                self.saved.replace(saved);
                self.on_disk.replace(text);
                self.update_saved();
                self.update_city();
                self.update_feeds(app);
                app.cards.refresh(app);
            }
            Err(e) => {
                // Bozuk hali bir kez bildirilir. Günlük de bu klasörde, her
                // satırı buraya yeniden getirir.
                self.on_disk.replace(text);
                crate::config::set_aside(&self.file);
                crate::log(&format!("widget kayıtları okunamadı: {e}"));
            }
        }
    }

    fn update_recycle(&self) {
        let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        let count = unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) }.map_or(0, |()| info.i64NumItems);
        // Çöp kutusunun simgesi boşken ve doluyken başkadır.
        let was_empty = self.model.row_data(Kind::Recycle as usize).is_none_or(|tile| tile.text.is_empty());
        if was_empty != (count == 0) {
            self.load_icon(Kind::Recycle);
        }
        self.set(Kind::Recycle, tile("\u{E74D}", if count == 0 { String::new() } else { count.to_string() }));
    }

    /// Simgesini bize bildirmemiş uygulamalar. Yalnızca ızgara açılırken okunur.
    fn update_tray(&self) {
        catalog::worker(|| {
            let entries = tray::read();
            crate::on_app(move |app| {
                app.tiles.tray_known.replace(entries);
                app.tiles.show_tray(app);
            });
        });
    }

    /// Izgara açıksa yeni haliyle doldurur.
    fn show_tray(&self, app: &App) {
        if !app.menu.shows_grid() {
            return;
        }
        let rows = tray::merge(&self.tray_live.borrow(), &self.tray_known.borrow());
        if *self.tray_rows.borrow() == rows {
            return;
        }
        self.tray_rows.replace(rows);
        app.menu.refill_grid(self.tray_cells());
    }

    fn tray_cells(&self) -> Vec<menu::Item> {
        let live = |row: &tray::Row| matches!(row, tray::Row::Live(_));
        self.tray_rows.borrow().iter().enumerate().map(|(i, row)| menu::tray_cell(i, row.name(), tray_icon(row), live(row))).collect()
    }

    /// Ok: simgeleri açar, açıksa kapatır.
    fn toggle_tray(&self, app: &App) {
        if app.menu.is_tray() {
            return app.close_popups();
        }
        app.close_popups();
        self.tray_rows.replace(tray::merge(&self.tray_live.borrow(), &self.tray_known.borrow()));
        let cells = self.tray_cells();
        if cells.is_empty() {
            app.menu.open(app, menu::empty_tray());
        } else {
            app.menu.open_grid(app, cells, self.center.get());
        }
        app.menu.mark_tray();
        self.update_tray();
    }

    /// Tepsi widget'ı bardayken simgelerin sahipleri, uygulamalar bardayken
    /// ilerlemeleri dinlenir.
    pub fn sync_tray(&self, app: &App) {
        if !self.shows(app, &[Kind::Tray, Kind::Apps]) {
            trayhost::stop();
            self.tray_live.borrow_mut().clear();
            return;
        }
        let r = app.bar.rect();
        trayhost::start(RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom }, |icons| {
            crate::on_app(move |app| {
                app.tiles.tray_live.replace(icons);
                app.tiles.show_tray(app);
            });
        }, |hwnd, progress| {
            crate::on_app(move |app| app.apps.progressed(windows::Win32::Foundation::HWND(hwnd as *mut _), progress));
        });
        if app.board.shows(Kind::Tray) {
            self.update_tray();
        }
    }

    pub fn tray_menu(&self, app: &App, row: usize) {
        match self.tray_row(app, row) {
            Some(tray::Row::Live(live)) => {
                app.hide_tooltip();
                trayhost::click(&live, Click::Right);
            }
            Some(tray::Row::Known(entry)) => {
                let icon = icon::visible(Image::load_from_data(&entry.icon, None).unwrap_or_default());
                app.menu.open(app, crate::menu::tray_items(app, &entry.name, icon, entry.path));
            }
            None => {}
        }
    }

    /// Uygulaması çökmüş simge tıklanınca listeden düşer.
    fn tray_row(&self, app: &App, row: usize) -> Option<tray::Row> {
        let found = self.tray_rows.borrow().get(row).cloned()?;
        if let tray::Row::Live(live) = &found
            && !live.alive()
        {
            self.tray_live.borrow_mut().retain(trayhost::Live::alive);
            self.show_tray(app);
            return None;
        }
        Some(found)
    }

    pub fn tray_clicked(&self, app: &App, row: usize) {
        app.hide_tooltip();
        match self.tray_row(app, row) {
            Some(tray::Row::Live(live)) => {
                // Bazı uygulamalar yalnızca çift tıklamayla açılır.
                let limit = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
                let double = self.tray_click.replace(Some((row, Instant::now()))).is_some_and(|(r, at)| r == row && at.elapsed() < limit);
                if double {
                    self.tray_click.set(None);
                }
                trayhost::click(&live, if double { Click::Double } else { Click::Left });
            }
            // Açık penceresi varsa öne gelir. Yoksa program bir daha çalıştırılır;
            // tepside duran uygulamalar buna kendi penceresini açarak cevap verir.
            Some(tray::Row::Known(entry)) => match crate::apps::window_of(&entry.path) {
                Some(hwnd) => crate::popup::focus(hwnd),
                None if tray::is_host(&entry.path) => app.peek_taskbar(),
                None => launch(&entry.path),
            },
            None => {}
        }
    }

    /// Kısa bir cevabı gösterir, sonra eski haline döner.
    fn flash(&self, kind: Kind, shown: Tile) {
        let Some(before) = self.model.row_data(kind as usize) else { return };
        // Arka arkaya tıklanırsa geri dönülecek hal bozulmasın.
        if self.flash_timer.running() {
            return;
        }
        self.set(kind, shown);
        let shown = self.model.row_data(kind as usize);
        self.flash_timer.start(TimerMode::SingleShot, FLASH, move || {
            with_app(|app| {
                // O arada değeri değiştiyse eskisi geri gelmesin.
                if app.tiles.model.row_data(kind as usize) == shown {
                    app.tiles.set(kind, before.clone());
                }
            });
        });
    }

    /// İş bitti: simge kısa süre onay işaretine döner.
    pub fn done(&self, kind: Kind, text: &str) {
        self.flash(kind, Tile { on: true, ..tile("\u{E73E}", text) });
    }

    pub fn show_color(&self, code: &str) {
        self.set(Kind::Picker, tile("\u{EF3C}", code));
    }

    pub fn show_profile(&self, app: &App) {
        self.set(Kind::Profiles, tile("\u{E748}", app.profiles.active().unwrap_or_default()));
    }

    pub fn show_mail(&self, app: &App) {
        self.set(Kind::Mail, tile("\u{E715}", some(app.mail.unread())));
    }

    pub fn show_inbox(&self, count: usize) {
        self.set(Kind::Notifications, tile("\u{E91C}", some(count)));
    }

    pub fn show_shelf(&self, app: &App) {
        let count = app.shelf.count();
        self.set(Kind::Shelf, tile("\u{E7B8}", if count == 0 { String::new() } else { count.to_string() }));
    }

    fn refresh_input_language(&self) {
        self.set(Kind::InputLanguage, tile("", keys::input_language()));
    }

    fn clicked(&self, app: &App, kind: Kind) {
        app.hide_tooltip();
        match kind {
            Kind::Start | Kind::SearchBox => app.search.toggle(app, kind == Kind::Start),
            Kind::Tray => self.toggle_tray(app),
            Kind::QuickPanel | Kind::Brightness => app.quick.toggle(app, self.center.get()),
            Kind::Edit => app.set_editing(!app.bar.editing.get()),
            // Çalan sayaç önce susar.
            Kind::Timer if app.island.countdown().is_some_and(|(.., over)| over) => app.island.cancel_timer(),
            Kind::TaskManager => launch("taskmgr.exe"),
            Kind::Battery => launch("ms-settings:powersleep"),
            Kind::Volume => app.quick.toggle_mute(Device::Speaker),
            Kind::Mic => app.quick.toggle_mute(Device::Microphone),
            Kind::DarkMode => {
                quick::toggle_dark();
                self.levels_changed(app);
            }
            Kind::Music => app.island.toggle_music(),
            Kind::InputLanguage if unsafe { GetKeyboardLayoutList(None) } == 1 => launch("ms-settings:regionlanguage"),
            Kind::InputLanguage => {
                app.make_way();
                keys::shortcut(&[VK_LWIN, VK_SPACE]);
                // Windows kısayolu işledikten sonra, saniye vuruşunu beklemeden güncelle.
                Timer::single_shot(Duration::from_millis(150), || {
                    with_app(|app| app.tiles.refresh_input_language());
                });
            }
            Kind::Desktop | Kind::TaskView => {
                app.make_way();
                keys::shortcut(&[VK_LWIN, if kind == Kind::Desktop { VK_D } else { VK_TAB }]);
            }
            // İkisi de seçileni klavyenin olduğu pencereye yazar.
            Kind::Clipboard | Kind::Copied => {
                if app.bar.config().replace_clipboard {
                    return app.clips.toggle(app);
                }
                app.close_popups();
                keys::shortcut(&[VK_LWIN, VK_V]);
            }
            Kind::Emoji if app.bar.config().replace_clipboard => app.clips.toggle_emoji(app),
            Kind::Emoji => {
                app.close_popups();
                keys::shortcut(&[VK_LWIN, VK_OEM_PERIOD]);
            }
            Kind::Explorer => launch("explorer.exe"),
            Kind::Downloads => launch("shell:Downloads"),
            Kind::Documents => launch("shell:Personal"),
            Kind::Pictures => launch("shell:My Pictures"),
            Kind::Screenshots => launch("shell:Screenshots"),
            Kind::WindowCount => app.switcher.open_sticky(app),
            Kind::Settings => launch("ms-settings:"),
            Kind::Recycle => launch("shell:RecycleBinFolder"),
            Kind::Lock => crate::lock(),
            Kind::Snip => launch("ms-screenclip:"),
            Kind::Picker => app.lens.start(app, Job::Color),
            Kind::ReadText => app.lens.start(app, Job::Text),
            Kind::Password => match clipboard::set_secret(&password()) {
                Ok(()) => self.done(kind, tr("Kopyalandı")),
                Err(e) => crate::log(&format!("şifre kopyalanamadı: {e}")),
            },
            Kind::Dice => {
                self.set(kind, tile("\u{F158}", (random_below(6) + 1).to_string()));
            }
            Kind::Coin => self.set(kind, tile("\u{E8C7}", [tr("Yazı"), tr("Tura")][random_below(2)])),
            Kind::Decide => self.set(kind, tile("\u{E897}", [tr("Evet"), tr("Hayır")][random_below(2)])),
            // Güneşin sevinci çiziminde.
            Kind::Apps | Kind::Side | Kind::Side2 | Kind::Side3 | Kind::Island | Kind::Sunny => {}
            // Kendi işi olmayan her widget kendi kartını açar.
            _ => self.open_card(app, kind),
        }
    }

    /// Hızlı paneldeki tuş. Sonucu olan iş paneli kapatmaz, sonucu orada görünür.
    pub fn key(&self, app: &App, kind: Kind) -> Option<String> {
        let stays = matches!(kind, Kind::Dice | Kind::Coin | Kind::Decide | Kind::Password | Kind::DarkMode);
        if !stays {
            // Emoji ve hazır metin, panelden önceki pencereye yazar.
            app.quick.close(true);
            self.center.set(app.board.center_of(Kind::QuickPanel).unwrap_or_else(|| self.center.get()));
        }
        self.clicked(app, kind);
        stays.then(|| match kind {
            Kind::Password => tr("Kopyalandı").into(),
            Kind::DarkMode => kind.info().title.into(),
            _ => self.model.row_data(kind as usize).map(|t| t.text.to_string()).unwrap_or_default(),
        })
    }

    /// Widget'ın kart açmadan yaptığı iş: orta tuşta ve sağ tık menüsünde.
    pub fn quick_action(&self, app: &App, kind: Kind) -> Option<&'static str> {
        Some(match kind {
            Kind::Timer if app.island.countdown().is_some_and(|(_, _, over)| over) => tr("Kapat"),
            Kind::Timer if app.island.countdown_runs() => tr("Duraklat"),
            Kind::Pomodoro if self.pomodoro_state().2 => tr("Duraklat"),
            Kind::Stopwatch if self.stopwatch_state().1 => tr("Durdur"),
            Kind::Timer | Kind::Pomodoro | Kind::Stopwatch => tr("Başlat"),
            Kind::Alarm => if self.saved.borrow().alarm_at.is_some() { tr("Alarmı kapat") } else { tr("Alarmı kur") },
            Kind::Break => tr("Ara verdim"),
            Kind::Water => tr("Bir bardak ekle"),
            Kind::Counter => tr("Artır"),
            _ => return None,
        })
    }

    pub fn pressed(&self, app: &App, kind: Kind) {
        app.hide_tooltip();
        match kind {
            Kind::Timer => self.toggle_timer(app),
            Kind::Pomodoro => self.toggle_pomodoro(app),
            Kind::Stopwatch => self.toggle_stopwatch(app),
            Kind::Alarm => self.toggle_alarm(app),
            Kind::Break => self.took_break(),
            Kind::Water => self.change_saved(|s| s.water += 1),
            Kind::Counter => self.change_saved(|s| s.counter += s.counter_step),
            _ => {}
        }
        app.cards.refresh(app);
    }

    pub fn reset_stopwatch(&self, app: &App) {
        self.stopwatch.set(Stopwatch::default());
        self.second(app);
    }

    pub fn open_card(&self, app: &App, kind: Kind) {
        if let Some(card) = kind.info().card {
            // Şehir daha seçilmediyse hangi hava widget'ı olursa olsun önce o sorulur.
            let card = if WEATHER.contains(&kind) && !app.island.has_place() { Card::Hourly } else { card };
            cards::prepare(app, kind);
            let center = app.board.center_of(kind).unwrap_or_else(|| self.center.get());
            app.board.tint_card(card, Some(kind));
            app.island.toggle_card(app, card, center);
        }
    }

    fn scrolled(&self, app: &App, kind: Kind, by: i32) {
        match kind {
            Kind::Volume | Kind::QuickPanel => app.quick.change_volume(app, Device::Speaker, by as f32 * 0.02),
            Kind::Profiles => app.profiles.step(app, -by),
            Kind::Mic => app.quick.change_volume(app, Device::Microphone, by as f32 * 0.02),
            Kind::Brightness => {
                if let Some(level) = app.quick.screen() {
                    let level = (level + by as f32 * 0.05).clamp(0.0, 1.0);
                    app.quick.set_brightness(app, level);
                    app.show_level("\u{E706}", level);
                }
            }
            Kind::World => self.change_saved(|s| s.city = cards::step(s.city, by, CITIES.len())),
            Kind::Water => self.change_saved(|s| s.water = s.water.saturating_add_signed(by)),
            Kind::Counter => self.change_saved(|s| s.counter += by as i64 * s.counter_step),
            Kind::Music => app.mixer.nudge_music(app, by as f32 * 0.02),
            Kind::Timer if app.island.countdown().is_none() => {
                self.change_saved(|s| s.timer = step(s.timer, by));
                self.timer_changed(app);
            }
            // Süren çalışmanın süresi kazara değişmesin.
            Kind::Pomodoro if !self.pomodoro_state().2 => self.change_pomodoro(app, |s| {
                let minutes = if self.resting.get() { &mut s.rest } else { &mut s.work };
                *minutes = step(*minutes, by);
            }),
            Kind::Alarm => self.move_alarm(by * 5),
            Kind::WorkEnd => self.change_saved(|s| s.work_end = (s.work_end as i32 + by * 15).rem_euclid(1440) as u32),
            Kind::Break => self.change_saved(|s| s.break_after = (s.break_after as i32 + by * 5).clamp(10, 180) as u32),
            Kind::Stock => {
                self.change_saved(|s| s.stock = cards::step(s.stock, by, s.stocks.len().max(1)));
                self.update_feeds(app);
            }
            _ if STORIES.contains(&kind) || matches!(kind, Kind::FreeGame | Kind::Deals | Kind::Limits) => {
                let count = match kind {
                    Kind::FreeGame => app.feeds.gifts().map_or(0, |g| g.len()),
                    Kind::Deals => app.feeds.deals().map_or(0, |d| d.len()),
                    Kind::Limits => app.feeds.limits().map_or(0, |r| limit_views(r.len())),
                    _ => cards::topic_of(kind).map_or(0, |t| app.feeds.news(t).len()),
                }
                .max(1);
                {
                    let mut stories = self.stories.borrow_mut();
                    let at = stories.entry(kind as usize).or_default();
                    *at = cards::step(*at, -by, count);
                }
                self.feeds_changed(app);
            }
            _ => {}
        }
        app.cards.refresh(app);
    }
}

/// 1970'ten beri yerel dakika.
pub fn local_minutes() -> i64 {
    Date::today().to_days() * DAY + almanac::minute_of_day() as i64
}

/// Dakika seçimi: 5'e kadar birer, sonra beşer.
fn step(minutes: u32, by: i32) -> u32 {
    let next = match (minutes, by > 0) {
        (0..5, true) => minutes + 1,
        (_, true) => minutes + 5,
        (0..=5, false) => minutes.saturating_sub(1),
        (_, false) => minutes - 5,
    };
    next.clamp(1, 180)
}

fn chime(app: &App) {
    if app.bar.config().timer_sound {
        unsafe {
            let _ = PlaySoundW(w!("Notification.Default"), None, SND_ALIAS | SND_ASYNC);
        }
    }
}

/// Windows'un güvenli rastgele üretecinden, her değer eşit olasılıkla.
fn random_below(limit: usize) -> usize {
    let fair = 256 - 256 % limit;
    loop {
        let mut byte = [0u8; 1];
        if unsafe { BCryptGenRandom(None, &mut byte, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_err() {
            return 0;
        }
        if (byte[0] as usize) < fair {
            return byte[0] as usize % limit;
        }
    }
}

/// Karıştırılan harfler (l, I, 1, O, 0) kullanılmaz. Her türden en az bir tane olur.
fn password() -> String {
    const SETS: [&[u8]; 4] = [b"abcdefghijkmnpqrstuvwxyz", b"ABCDEFGHJKLMNPQRSTUVWXYZ", b"23456789", b"!@#$%&*+-="];
    let all = SETS.concat();
    let mut text: Vec<u8> = SETS.iter().map(|set| set[random_below(set.len())]).collect();
    text.extend((text.len()..16).map(|_| all[random_below(all.len())]));
    for i in (1..text.len()).rev() {
        text.swap(i, random_below(i + 1));
    }
    String::from_utf8_lossy(&text).into_owned()
}

fn tray_icon(row: &tray::Row) -> Image {
    match row {
        tray::Row::Known(entry) => icon::visible(Image::load_from_data(&entry.icon, None).unwrap_or_default()),
        tray::Row::Live(live) => live.pixels.clone().map(|p| Image::from_rgba8_premultiplied(p.0)).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_mix_every_kind_of_character() {
        let (a, b) = (password(), password());
        assert_ne!(a, b);
        for text in [a, b] {
            assert_eq!(text.len(), 16);
            assert!(text.chars().any(|c| c.is_ascii_lowercase()));
            assert!(text.chars().any(|c| c.is_ascii_uppercase()));
            assert!(text.chars().any(|c| c.is_ascii_digit()));
            assert!(text.chars().any(|c| c.is_ascii_punctuation()));
        }
    }

    #[test]
    fn dice_reach_every_side() {
        let mut seen = [false; 6];
        (0..500).for_each(|_| seen[random_below(6)] = true);
        assert_eq!(seen, [true; 6]);
    }

    #[test]
    fn minutes_step_finely_only_when_short() {
        assert_eq!([step(1, -1), step(4, 1), step(5, 1), step(10, -1), step(5, -1), step(180, 1)], [1, 5, 10, 5, 4, 180]);
    }

    #[test]
    fn alarms_ring_at_the_next_such_time() {
        let day = 20_000 * DAY;
        assert_eq!(next_alarm(day + 400, 450), day + 450);
        assert_eq!(next_alarm(day + 450, 450), day + 450 + DAY);
    }

    #[test]
    fn streaks_survive_until_the_day_ends() {
        let today = Date::new(2027, 1, 1);
        let mut habit = Habit { name: "x".into(), days: vec!["2026-12-30".into(), "2026-12-31".into()] };
        assert_eq!(habit.streak(today), 2);
        habit.toggle(today);
        assert_eq!(habit.streak(today), 3);
        habit.toggle(today);
        assert!(!habit.done(today));
        assert_eq!(habit.streak(today.add_days(1)), 0);
    }

    #[test]
    fn old_files_keep_working() {
        let saved: Saved = toml::from_str("city = 3\nwater = 2").unwrap();
        assert_eq!((saved.city, saved.water, saved.alarm, saved.stocks.len()), (3, 2, 450, 10));
        let text = toml::to_string(&Saved { habits: vec![Habit::default()], ..saved.clone() }).unwrap();
        assert_eq!(toml::from_str::<Saved>(&text).unwrap().habits.len(), 1);
    }

    #[test]
    fn cities_wrap_around() {
        assert_eq!(cards::step(0, -1, 9), 8);
        assert_eq!(cards::step(8, 1, 9), 0);
    }

    #[test]
    fn stopwatch_keeps_time_across_pauses() {
        let t = Instant::now();
        let s = Duration::from_secs;
        let running = Stopwatch { before: s(10), since: Some(t) };
        assert_eq!(running.elapsed(t + s(5)), s(15));
        assert_eq!(Stopwatch { before: s(15), since: None }.elapsed(t + s(99)), s(15));
    }
}
