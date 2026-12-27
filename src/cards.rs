//! Kartların içeriği ve üstlerine tıklanınca yaptıkları. Yalnızca açık olan
//! kartlar doldurulur.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use slint::{Global, Image, Model, ModelRc, VecModel};

use crate::lang::tr;
use crate::almanac::{self, CITIES};
use crate::calendar::Date;
use crate::catalog::{self, Pixels};
use crate::finance::{self, Asset, Range};
use crate::gauges::link_speed;
use crate::meters::size;
use crate::news::Topic;
use crate::widgets::{Card, Kind};
use crate::{App, CardState, Line, PanelData, Setting, apps, clipboard, launch, recent, with_app};

/// Kartta yeri olmayan hatalar bildirim olarak görünür.
pub fn tell(app: &App, name: &'static str, detail: String) {
    crate::log(&format!("{name}: {detail}"));
    app.notice.show(app, crate::notice::News { glyph: "\u{E7BA}", name: name.into(), detail, ..Default::default() });
}

/// Satır silme düğmeleri 0'dan başlar, kartın altındaki düğmeler buradan.
const BUTTONS: usize = 1000;
/// Hesap makinesinde sonuca tıklandı; ondan öncekiler tuşların sırası.
const COPY: usize = 21;
/// Grafik kartının çizim alanı.
const CHART: (f64, f64) = (434.0, 160.0);
/// Çeviricinin para birimleri.
const MONEY: [&str; 4] = ["TRY", "USD", "EUR", "GBP"];

/// Süreler kartında gösterilen uygulama sayısı.
const USED: usize = 20;

/// Zamanlayıcının tek tıkla başlayan süreleri, dakika.
/// Ajandada satırın çanı: silme düğmesinin sırasına eklenir.
const BELL: usize = 1000;
const READY: [u32; 5] = [5, 10, 15, 30, 60];

pub struct Cards {
    states: Rc<VecModel<CardState>>,
    lines: Vec<Rc<VecModel<Line>>>,
    icons: RefCell<HashMap<String, Image>>,
    pub topic: Cell<Topic>,
    pub asset: RefCell<Asset>,
    range: Cell<Range>,
    /// Kur çeviriciye yazılan tutar, yazıldığı gibi.
    amount: RefCell<String>,
    money: Cell<usize>,
    /// Son dosyalar kartı indirilenleri mi gösteriyor?
    pub downloads: Cell<bool>,
    /// Ajandada seçili gün, bugünse `None`.
    pub agenda_day: Cell<Option<Date>>,
    /// Oklarla gezilen ay; seçili günün ayıysa `None`.
    pub agenda_month: Cell<Option<Date>>,
    /// Hesap makinesi.
    desk: RefCell<crate::calculator::Desk>,
}

pub fn line(glyph: &str, title: impl Into<slint::SharedString>) -> Line {
    Line { glyph: glyph.into(), title: title.into(), share: -1.0, ..Default::default() }
}

pub fn list<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

pub fn words(texts: &[&str]) -> ModelRc<slint::SharedString> {
    list(texts.iter().map(|t| (*t).into()).collect())
}

fn number(name: &str, value: String) -> Setting {
    Setting { name: name.into(), value: value.into(), ..Default::default() }
}

fn switch(name: &str, on: bool) -> Setting {
    Setting { name: name.into(), switch: true, on, ..Default::default() }
}

/// Eski dizi yerinde güncellenir: basılı tutulan düğme elden kaçmasın.
pub fn keep<T: Clone + PartialEq + 'static>(old: &ModelRc<T>, new: ModelRc<T>) -> ModelRc<T> {
    if old.row_count() != new.row_count() || new.row_count() == 0 {
        return if old.row_count() == new.row_count() { old.clone() } else { new };
    }
    for (row, item) in new.iter().enumerate() {
        if old.row_data(row).as_ref() != Some(&item) {
            old.set_row_data(row, item);
        }
    }
    old.clone()
}

/// Satırlar yerinde değişir; aynı kalan satır, hele farenin altındaki,
/// baştan çizilmesin.
pub fn sync_rows<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    while model.row_count() > rows.len() {
        model.remove(model.row_count() - 1);
    }
    for (i, row) in rows.into_iter().enumerate() {
        match model.row_data(i) {
            Some(old) if old == row => {}
            Some(_) => model.set_row_data(i, row),
            None => model.push(row),
        }
    }
}

pub fn step(value: usize, by: i32, count: usize) -> usize {
    (value as i32 + by).rem_euclid(count as i32) as usize
}

impl Cards {
    pub fn new() -> Self {
        let lines: Vec<Rc<VecModel<Line>>> = Card::ALL.iter().map(|_| Rc::default()).collect();
        let states: Vec<CardState> = lines
            .iter()
            .map(|lines: &Rc<VecModel<Line>>| CardState { lines: ModelRc::from(lines.clone()), value: -1.0, ..Default::default() })
            .collect();
        Self {
            states: Rc::new(states.into()),
            lines,
            icons: RefCell::default(),
            topic: Cell::new(Topic::Headlines),
            asset: RefCell::new(Asset::Dollar),
            range: Cell::default(),
            amount: RefCell::new("100".into()),
            money: Cell::new(1),
            downloads: Cell::default(),
            agenda_day: Cell::default(),
            agenda_month: Cell::default(),
            desk: RefCell::default(),
        }
    }

    pub fn connect(&self, data: &PanelData) {
        data.set_states(ModelRc::from(self.states.clone()));
        data.set_decimal(crate::lang::separators().1.to_string().into());
        data.on_line_clicked(|card, line| {
            with_app(|app| app.cards.line_clicked(app, Card::ALL[card as usize], line as usize));
        });
        data.on_card_action(|card, which| {
            with_app(|app| app.cards.action(app, Card::ALL[card as usize], which as usize));
        });
        data.on_setting_changed(|card, row, by| {
            with_app(|app| app.cards.setting(app, Card::ALL[card as usize], row as usize, by));
        });
        data.on_card_text(|card, text| {
            with_app(|app| app.cards.text(app, Card::ALL[card as usize], &text));
        });
        // Sürükleme bırakılana kadar dönmez; kartın kendi olayının içinde beklemesin.
        data.on_card_dragged(|card, row| {
            if Card::ALL[card as usize] == Card::Shelf {
                crate::on_app(move |app| app.shelf.drag(app, row as usize));
            }
        });
        data.on_scene_search(|text| {
            with_app(|app| {
                app.scenes.search(app, &text);
                app.cards.refresh_only(app, &[Card::Scenes]);
            });
        });
        data.on_note_search(|text| {
            with_app(|app| {
                app.tiles.notes.search(&text);
                app.cards.refresh_only(app, &[Card::Notes]);
            });
        });
        crate::mail::Post::connect(&data);
        data.on_note_item(|text| {
            with_app(|app| {
                app.tiles.notes.add_item(&text);
                app.tiles.update_note();
                app.cards.refresh_only(app, &[Card::Notes]);
            });
        });
        data.on_note_book_named(|name| {
            with_app(|app| app.tiles.notes.name_book(&name));
        });
        data.on_note_remind(|text| {
            with_app(|app| app.cards.remind(app, &text)).unwrap_or_default().into()
        });
        data.on_agenda_reading(|text| {
            let today = Date::today();
            let found = crate::when::read(&text, today, almanac::minute_of_day());
            let day = found.day.or(found.minute.map(|_| today)).map(|d| crate::island::day_name(d, today));
            let time = found.minute.map(|m| format!("{:02}:{:02}", m / 60, m % 60));
            [day, time].into_iter().flatten().collect::<Vec<_>>().join(" ").into()
        });
        data.on_card_scrolled(|card, by| {
            with_app(|app| app.cards.scrolled(app, Card::ALL[card as usize], by));
        });
    }

    pub fn refresh(&self, app: &App) {
        for card in app.island.visible_cards(app) {
            self.fill(app, card);
        }
    }

    fn setting(&self, app: &App, card: Card, row: usize, by: i32) {
        let tiles = &app.tiles;
        let minutes = |value: u32| (value as i32 + by).clamp(1, 180) as u32;
        match (card, row) {
            (Card::Timer, _) => {
                tiles.change_saved(|s| s.timer = minutes(s.timer));
                tiles.timer_changed(app);
            }
            (Card::Pomodoro, 0) => tiles.change_pomodoro(app, |s| s.work = minutes(s.work)),
            (Card::Pomodoro, 1) => tiles.change_pomodoro(app, |s| s.rest = minutes(s.rest)),
            (Card::Pomodoro, _) => tiles.change_saved(|s| s.flow = !s.flow),
            (Card::Alarm, 0) => tiles.move_alarm(by * 60),
            (Card::Alarm, 1) => tiles.move_alarm(by),
            (Card::Alarm, _) => tiles.change_saved(|s| s.alarm_daily = !s.alarm_daily),
            (Card::Workend, _) => tiles.change_saved(|s| s.work_end = (s.work_end as i32 + by * 5).rem_euclid(1440) as u32),
            (Card::Break, _) => tiles.change_saved(|s| s.break_after = (s.break_after as i32 + by * 5).clamp(10, 180) as u32),
            (Card::Water, _) => tiles.change_saved(|s| s.water_goal = (s.water_goal as i32 + by).clamp(1, 30) as u32),
            (Card::Counter, _) => tiles.change_saved(|s| s.counter_step = (s.counter_step + by as i64).clamp(1, 1000)),
            _ => {}
        }
        self.refresh_only(app, &[card]);
    }

    pub fn refresh_only(&self, app: &App, cards: &[Card]) {
        for card in app.island.visible_cards(app).into_iter().filter(|c| cards.contains(c)) {
            self.fill(app, card);
        }
    }

    fn fill(&self, app: &App, card: Card) {
        let (state, lines) = self.state(app, card);
        let model = &self.lines[card as usize];
        sync_rows(model, lines);
        let old = self.states.row_data(card as usize).unwrap_or_default();
        let state = CardState {
            lines: ModelRc::from(model.clone()),
            settings: keep(&old.settings, state.settings),
            actions: keep(&old.actions, state.actions),
            ..state
        };
        if old != state {
            self.states.set_row_data(card as usize, state);
        }
    }

    /// Dosyanın veya programın simgesi; ilk istendiğinde arka planda okunur.
    pub fn icon(&self, name: &str) -> Image {
        if let Some(icon) = self.icons.borrow().get(name) {
            return icon.clone();
        }
        let mut icons = self.icons.borrow_mut();
        // Günlerce açık kalan barda simgeler birikmesin.
        if icons.len() > 300 {
            icons.clear();
        }
        icons.insert(name.to_owned(), Image::default());
        drop(icons);
        catalog::icons(vec![name.to_owned()], |name, pixels: Option<Pixels>| {
            crate::on_app(move |app| {
                if let Some(pixels) = pixels {
                    app.cards.icons.borrow_mut().insert(name, crate::icon::fit(&Image::from_rgba8_premultiplied(pixels), 20.0));
                    app.cards.refresh_only(app, &[Card::Favorites, Card::Recent, Card::Processes, Card::Shelf, Card::Usage, Card::Scenes, Card::Inbox]);
                    app.mixer.show(app);
                }
            });
        });
        Image::default()
    }

    fn state(&self, app: &App, card: Card) -> (CardState, Vec<Line>) {
        let none = CardState { value: -1.0, ..Default::default() };
        let today = Date::today();
        let facts = app.facts.now();
        match card {
            // Bunların içeriği ayrı özelliklerden gelir.
            Card::Clock | Card::Calendar | Card::Weather | Card::Todos | Card::Music => (none, vec![]),
            Card::World => {
                let chosen = app.tiles.saved().city % CITIES.len();
                let here = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
                let here = here.wHour as i32 * 60 + here.wMinute as i32;
                let lines = CITIES
                    .iter()
                    .enumerate()
                    .map(|(i, (city, zone))| {
                        let time = almanac::time_in(zone);
                        let night = time.is_some_and(|(h, _)| !(7..20).contains(&h));
                        Line {
                            detail: time.map(|(h, m)| difference(h as i32 * 60 + m as i32 - here)).unwrap_or_default().into(),
                            value: time.map_or("--:--".into(), |(h, m)| format!("{h:02}:{m:02}")).into(),
                            on: i == chosen,
                            ..line(if night { "\u{E708}" } else { "\u{E706}" }, tr(city))
                        }
                    })
                    .collect();
                (none, lines)
            }
            Card::Sun => app.island.with_forecast(|forecast| match forecast.filter(|f| !f.sun.is_empty()) {
                Some(f) => {
                    let (up, down) = f.sun[0];
                    let now = almanac::minute_of_day();
                    let length = down.saturating_sub(up);
                    let mut lines = vec![
                        Line { value: clock(up).into(), ..line("\u{ED39}", tr("Gün doğumu")) },
                        Line { value: clock(down).into(), ..line("\u{ED3A}", tr("Gün batımı")) },
                        Line { value: trf!("{} sa {} dk", length / 60, length % 60).into(), ..line("\u{E706}", tr("Gün uzunluğu")) },
                    ];
                    lines.push(Line { value: format!("{} {}", finance::number(f.uv as f64, 1), uv_name(f.uv)).into(), ..line("\u{E7B3}", tr("En yüksek UV")) });
                    (CardState { big: next_sun(&f.sun, now).1.into(), ..none }, lines)
                }
                None => (CardState { note: no_weather(app).into(), ..none }, vec![]),
            }),
            Card::Moon => {
                let phase = almanac::moon(today);
                let until = |target: f32| {
                    let days = ((target - phase).rem_euclid(1.0) * 29.53).round() as i64;
                    let day = today.add_days(days);
                    if days == 0 { tr("Bugün").to_owned() } else { trf!("{}, {} gün", day.format("d MMM"), days) }
                };
                let lit = (1.0 - (phase * std::f32::consts::TAU).cos()) / 2.0;
                (CardState { value: phase, big: almanac::moon_name(phase).into(), ..none }, vec![
                    Line { value: trf!("%{}", format_args!("{:.0}", lit * 100.0)).into(), ..line("\u{E706}", tr("Aydınlık")) },
                    Line { value: until(0.5).into(), ..line("\u{E91F}", tr("Dolunay")) },
                    Line { value: until(0.0).into(), ..line("\u{EA3A}", tr("Yeni ay")) },
                ])
            }
            Card::Agenda => self.agenda(app, today),
            Card::Year => {
                let day = today.to_days() - Date::new(today.year, 1, 1).to_days() + 1;
                let left = almanac::days_to_new_year(today);
                let leap = Date::new(today.year, 12, 31).to_days() - Date::new(today.year, 1, 1).to_days() == 365;
                (CardState { title: today.year.to_string().into(), sub: trf!("{} gün kaldı", left).into(), value: day as f32, warn: leap, ..none }, vec![])
            }
            Card::Hourly => app.island.with_forecast(|forecast| {
                let greeting = almanac::greeting(almanac::minute_of_day() / 60);
                let lines = forecast.map_or(vec![], |f| {
                    vec![
                        line("\u{E9CA}", trf!("Hissedilen {}°", f.feels_like)),
                        line("\u{EB42}", trf!("Nem %{}", f.humidity)),
                        line("\u{EBE6}", trf!("{} km/sa {}", f.wind, f.wind_from)),
                        line("\u{E706}", format!("UV {}", finance::number(f.uv as f64, 1))),
                    ]
                });
                (CardState { title: greeting.into(), ..none }, lines)
            }),
            Card::Air => app.island.with_forecast(|forecast| match forecast.and_then(|f| f.air.clone()) {
                Some(air) => {
                    let row = |name: &str, value: f32| Line { value: format!("{value:.0}").into(), detail: "µg/m³".into(), ..line("", name) };
                    (
                        CardState { value: (air.index as f32 / 100.0).min(1.0), warn: air.index > 60, big: air.index.to_string().into(), sub: air.text().into(), ..none },
                        vec![row(tr("İnce toz (PM2,5)"), air.fine), row(tr("Toz (PM10)"), air.coarse), row(tr("Ozon"), air.ozone)],
                    )
                }
                None => (CardState { value: 0.0, big: "--".into(), note: no_weather(app).into(), ..none }, vec![]),
            }),
            Card::Timer => {
                let countdown = app.island.countdown();
                let minutes = app.tiles.saved().timer;
                let set = vec![number(tr("Süre"), trf!("{} dk", minutes))];
                match countdown {
                    Some((_, _, true)) => (CardState { value: 1.0, big: tr("Bitti").into(), actions: words(&[tr("Tamam")]), ..none }, vec![]),
                    Some((progress, text, false)) => {
                        let toggle = if app.island.countdown_runs() { tr("Duraklat") } else { tr("Sürdür") };
                        (CardState { value: progress, big: text.into(), actions: words(&[toggle, tr("+1 dk"), tr("Bitir")]), ..none }, vec![])
                    }
                    None => (
                        CardState { value: 0.0, big: format!("{minutes:02}:00").into(), settings: list(set), actions: words(&[tr("Başlat")]), ..none },
                        READY.iter().map(|m| line("", m.to_string())).collect(),
                    ),
                }
            }
            Card::Pomodoro => {
                let (progress, text, running, resting) = app.tiles.pomodoro_state();
                let saved = app.tiles.saved();
                (
                    CardState {
                        value: progress,
                        big: text.into(),
                        sub: if resting { tr("Mola") } else { tr("Çalışma") }.into(),
                        settings: list(vec![
                            number(tr("Çalışma"), trf!("{} dk", saved.work)),
                            number(tr("Mola"), trf!("{} dk", saved.rest)),
                            switch(tr("Kendiliğinden sürsün"), saved.flow),
                        ]),
                        actions: words(&[if running { tr("Duraklat") } else { tr("Başlat") }, tr("Sıfırla")]),
                        ..none
                    },
                    vec![],
                )
            }
            Card::Stopwatch => {
                let (text, running) = app.tiles.stopwatch_state();
                let toggle = if running { tr("Durdur") } else if text == "00:00" { tr("Başlat") } else { tr("Sürdür") };
                (CardState { big: text.into(), actions: words(&[toggle, tr("Sıfırla")]), ..none }, vec![])
            }
            Card::Alarm => {
                let saved = app.tiles.saved();
                let left = saved.alarm_at.map(|at| (at - crate::tiles::local_minutes()).max(0) as u64);
                (
                    CardState {
                        big: clock(saved.alarm).into(),
                        sub: if left.is_some() { tr("Kurulu") } else { tr("Kapalı") }.into(),
                        note: left.map(|m| trf!("{} sonra çalacak", almanac::duration(m))).unwrap_or_default().into(),
                        settings: list(vec![
                            number(tr("Saat"), format!("{:02}", saved.alarm / 60)),
                            number(tr("Dakika"), format!("{:02}", saved.alarm % 60)),
                            switch(tr("Her gün çalsın"), saved.alarm_daily),
                        ]),
                        actions: words(&[if left.is_some() { tr("Alarmı kapat") } else { tr("Alarmı kur") }]),
                        ..none
                    },
                    vec![],
                )
            }
            Card::Workend => {
                let end = app.tiles.saved().work_end;
                let left = end as i64 - almanac::minute_of_day() as i64;
                (
                    CardState {
                        big: if left > 0 { almanac::duration(left as u64) } else { tr("Bitti").into() }.into(),
                        note: if left > 0 { tr("sonra mesai bitiyor") } else { tr("Bugünkü mesai") }.into(),
                        settings: list(vec![number(tr("Çıkış saati"), clock(end))]),
                        ..none
                    },
                    vec![],
                )
            }
            Card::Break => {
                let (busy, saved) = (app.tiles.busy_minutes(), app.tiles.saved());
                let limit = saved.break_after.max(1);
                (
                    CardState {
                        value: busy as f32 / limit as f32,
                        warn: busy >= limit,
                        big: trf!("{} dk", busy).into(),
                        sub: trf!("Bugün {}", almanac::duration(saved.screen_minutes as u64)).into(),
                        settings: list(vec![number(tr("Haber ver"), trf!("{} dk", limit))]),
                        actions: words(&[tr("Ara verdim")]),
                        ..none
                    },
                    vec![],
                )
            }
            Card::Counter => {
                let saved = app.tiles.saved();
                (
                    CardState {
                        big: saved.counter.to_string().into(),
                        settings: list(vec![number(tr("Adım"), saved.counter_step.to_string())]),
                        actions: words(&[tr("Artır"), tr("Azalt"), tr("Sıfırla")]),
                        ..none
                    },
                    vec![],
                )
            }
            Card::Habits => {
                let saved = app.tiles.saved();
                let lines: Vec<Line> = saved
                    .habits
                    .iter()
                    .map(|h| {
                        let streak = h.streak(today);
                        Line {
                            on: h.done(today),
                            detail: if streak == 0 { tr("Bugün başla").into() } else { trf!("{} günlük seri", streak) }.into(),
                            ..line("", h.name.as_str())
                        }
                    })
                    .collect();
                let done = lines.iter().filter(|l| l.on).count();
                let state = CardState {
                    sub: if lines.is_empty() { String::new() } else { format!("{done}/{}", lines.len()) }.into(),
                    ask: tr("Yeni alışkanlık, Enter'a bas").into(),
                    note: tr("Kitap oku, spor yap… Her gün işaretle, seri uzasın.").into(),
                    ..none
                };
                (state, lines)
            }
            Card::Notes => {
                app.island.show_note(&app.tiles.notes);
                app.tiles.notes.card()
            }
            Card::Mail => app.mail.card(app),
            Card::Phone => app.link.card(app),
            Card::Inbox => (app.inbox.card(app), vec![]),
            Card::Calculator => {
                let desk = self.desk.borrow();
                (CardState { title: desk.text().into(), big: desk.result().unwrap_or_default().into(), sub: desk.last().into(), ..none }, vec![])
            }
            Card::Water => {
                let saved = app.tiles.saved();
                let goal = saved.water_goal.max(1);
                (
                    CardState {
                        value: saved.water as f32 / goal as f32,
                        big: saved.water.to_string().into(),
                        sub: trf!("/ {} bardak", goal).into(),
                        settings: list(vec![number(tr("Günlük hedef"), goal.to_string())]),
                        ..none
                    },
                    vec![],
                )
            }
            Card::System => {
                let ring = |title: &str, value: Option<i32>, detail: String| Line {
                    share: value.unwrap_or(0) as f32 / 100.0,
                    value: value.map_or("--".into(), |v| trf!("%{}", v)).into(),
                    warn: value.is_some_and(|v| v >= 90),
                    detail: detail.into(),
                    ..line("", title)
                };
                let (used, total) = crate::system::memory();
                let up = almanac::duration(crate::meters::uptime_minutes());
                (CardState { sub: trf!("{} açık", up).into(), ..none }, vec![
                    ring(tr("İşlemci"), facts.cpu, String::new()),
                    ring(tr("Bellek"), Some(facts.ram), format!("{} / {}", size(used as f64), size(total as f64))),
                    ring(tr("Ekran kartı"), facts.load.gpu, String::new()),
                    ring(tr("Disk"), facts.load.disk, String::new()),
                ])
            }
            Card::Processes => {
                let (_, total) = crate::system::memory();
                let lines = facts
                    .processes
                    .iter()
                    .take(7)
                    .map(|p| Line {
                        icon: self.icon(&p.path),
                        value: size(p.bytes as f64).into(),
                        share: p.bytes as f32 / total.max(1) as f32,
                        ..line("\u{E7B8}", p.name.as_str())
                    })
                    .collect();
                (CardState { sub: trf!("{} işlem", facts.process_count).into(), note: tr("Okunuyor…").into(), ..none }, lines)
            }
            Card::Disks => {
                let lines = facts
                    .drives
                    .iter()
                    .map(|d| {
                        let used = 1.0 - d.free as f32 / d.total.max(1) as f32;
                        let name = if d.label.is_empty() { tr("Yerel disk") } else { &d.label };
                        Line {
                            detail: trf!("{} toplam", size(d.total as f64)).into(),
                            value: trf!("{} boş", size(d.free as f64)).into(),
                            share: used,
                            warn: used >= 0.9,
                            ..line(if d.removable { "\u{E88E}" } else { "\u{EDA2}" }, format!("{name} ({})", d.root.trim_end_matches('\\')))
                        }
                    })
                    .collect();
                (CardState { note: tr("Okunuyor…").into(), ..none }, lines)
            }
            Card::Network => (CardState { title: app.quick.status().name.into(), note: tr("Bağlantı yok").into(), ..none }, network_lines(app)),
            Card::Devices => {
                let devices = app.bluetooth.devices();
                let first = devices.iter().find(|d| d.connected && d.battery.is_some()).or(devices.iter().find(|d| d.connected));
                let lines = devices
                    .iter()
                    .map(|d| Line {
                        detail: if d.connected { tr("Bağlı") } else { tr("Bağlı değil") }.into(),
                        value: d.battery.map_or(String::new(), |b| trf!("%{}", b)).into(),
                        warn: d.battery.is_some_and(|b| b <= 20),
                        on: d.connected,
                        ..line(d.glyph(), d.name.as_str())
                    })
                    .collect();
                let state = match first {
                    Some(d) => CardState {
                        title: d.name.as_str().into(),
                        sub: d.battery.map_or(tr("Bağlı, şarjını bildirmiyor").into(), |b| trf!("%{} şarj", b)).into(),
                        note: d.glyph().into(),
                        value: d.battery.unwrap_or(0) as f32 / 100.0,
                        warn: d.battery.is_some_and(|b| b <= 20),
                        ..none
                    },
                    None if app.quick.status().bluetooth.is_none() => CardState { big: tr("Bu bilgisayarda Bluetooth yok.").into(), ..none },
                    None => CardState { big: tr("Eşleşmiş cihaz yok. Hızlı paneldeki Bluetooth kutusunun okundan cihaz ekleyebilirsin.").into(), ..none },
                };
                (state, lines)
            }
            Card::Markets => {
                let lines = Asset::MARKET
                    .iter()
                    .map(|asset| {
                        app.feeds.want_quote(asset, Range::Day);
                        let quote = app.feeds.quote(asset, Range::Day);
                        Line {
                            value: quote.as_ref().map_or("…".into(), |q| asset.format(q.price)).into(),
                            detail: quote.as_ref().map(|q| finance::percent(q.change)).unwrap_or_default().into(),
                            ..line(quote.map_or("\u{E9D2}", |q| arrow(q.change)), asset.name())
                        }
                    })
                    .collect();
                (CardState { sub: tr("Gecikmeli").into(), ..none }, lines)
            }
            Card::Asset => {
                let (asset, range) = (self.asset.borrow().clone(), self.range.get());
                app.feeds.want_quote(&asset, range);
                let lines = Range::ALL.iter().map(|r| Line { on: *r == range, ..line("", r.name()) }).collect();
                let state = match app.feeds.quote(&asset, range) {
                    Some(quote) => {
                        let (path, fill) = finance::chart(&quote.points, CHART.0, CHART.1);
                        CardState {
                            big: asset.format(quote.price).into(),
                            note: tr("Fiyat gecikmeli olabilir").into(),
                            sub: finance::percent(quote.change).into(),
                            warn: quote.change < 0.0,
                            path: path.into(),
                            fill: fill.into(),
                            ..none
                        }
                    }
                    None if app.feeds.quote_failed(&asset, range) => CardState { note: tr("Fiyata ulaşılamadı, birazdan yeniden denenecek.").into(), ..none },
                    None => CardState { note: tr("Yükleniyor…").into(), ..none },
                };
                (CardState { title: asset.name().into(), ..state }, lines)
            }
            Card::Convert => {
                let rates = rates(app);
                let from = self.money.get();
                let rows = rates.map(|rates| {
                    let lira = finance::amount(&self.amount.borrow()).unwrap_or(0.0) * rates[from];
                    let mut rows: Vec<Line> = MONEY
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| *i != from)
                        .map(|(i, name)| Line { value: finance::number(lira / rates[i], 2).into(), ..line("\u{E8C8}", *name) })
                        .collect();
                    if let Some(gold) = app.feeds.quote(&Asset::Gold, Range::Day) {
                        rows.push(Line { value: trf!("{} gr", finance::number(lira / gold.price, 2)).into(), ..line("\u{E8C8}", tr("Altın")) });
                    }
                    rows
                });
                app.feeds.want_quote(&Asset::Gold, Range::Day);
                (CardState { title: self.amount.borrow().as_str().into(), big: MONEY[from].into(), note: tr("Satıra tıklayınca sonuç kopyalanır.").into(), ..none }, rows.unwrap_or_default())
            }
            Card::News => {
                let topic = self.topic.get();
                app.feeds.want_news(topic);
                let lines = app
                    .feeds
                    .news(topic)
                    .iter()
                    .take(12)
                    .map(|item| Line { detail: item.time.as_str().into(), ..line("", item.title.as_str()) })
                    .collect();
                let note = if app.feeds.failed(topic) { tr("Haberlere ulaşılamadı, birazdan yeniden denenecek.") } else { tr("Yükleniyor…") };
                (CardState { title: topic.settled().name().into(), sub: crate::news::source().into(), note: note.into(), ..none }, lines)
            }
            Card::Favorites => {
                let lines = app
                    .search
                    .favorites(7)
                    .into_iter()
                    .map(|(name, id)| Line { icon: self.icon(&catalog::shell_name(&id)), ..line("\u{E737}", name) })
                    .collect();
                (none, lines)
            }
            Card::Recent => {
                let files = if self.downloads.get() { &facts.downloads } else { &facts.opened };
                let lines = files
                    .iter()
                    .take(7)
                    .map(|f| Line { icon: self.icon(&f.path), detail: recent::ago(f.changed).into(), ..line("\u{E8A5}", f.name.as_str()) })
                    .collect();
                let title = if self.downloads.get() { tr("Son indirilenler") } else { tr("Son dosyalar") };
                (CardState { title: title.into(), note: tr("Henüz dosya yok").into(), ..none }, lines)
            }
            Card::Profiles => app.profiles.card(),
            Card::Scenes => {
                app.scenes.draw(app);
                app.scenes.card()
            }
            Card::Shelf => app.shelf.card(app),
            Card::Snippets => app.snippets.card(),
            Card::Gifts => {
                app.feeds.want_gifts();
                let now = crate::games::now();
                let gifts = app.feeds.gifts();
                let note = match &gifts {
                    Some(_) => tr("Şu an bedava oyun yok"),
                    None if app.feeds.games_failed().0 => tr("Mağazaya ulaşılamadı, birazdan yeniden denenecek."),
                    None => tr("Yükleniyor…"),
                };
                let lines = gifts
                    .unwrap_or_default()
                    .iter()
                    .map(|gift| {
                        let open = gift.is_open(now);
                        let value = if open { tr("Bedava") } else { tr("Sırada") };
                        Line { detail: gift_time(gift).into(), value: value.into(), on: open, ..line("\u{E7FC}", gift.title.as_str()) }
                    })
                    .collect();
                (CardState { sub: "Epic Games".into(), note: note.into(), ..none }, lines)
            }
            Card::Deals => {
                app.feeds.want_deals();
                let deals = app.feeds.deals();
                let note = match &deals {
                    Some(_) => tr("Şu an indirim yok"),
                    None if app.feeds.games_failed().1 => tr("Mağazaya ulaşılamadı, birazdan yeniden denenecek."),
                    None => tr("Yükleniyor…"),
                };
                let lines = deals
                    .unwrap_or_default()
                    .iter()
                    .map(|deal| Line {
                        detail: trf!("%{} indirim, eskiden {}", deal.percent, deal.before).into(),
                        value: deal.price.as_str().into(),
                        ..line("\u{E8EC}", deal.title.as_str())
                    })
                    .collect();
                (CardState { note: note.into(), ..none }, lines)
            }
            Card::Usage => {
                app.usage.settle(app);
                let week = app.usage.week.get();
                let used = app.usage.list(week);
                let total: u32 = used.iter().map(|u| u.minutes).sum();
                let most = used.first().map_or(1, |u| u.minutes) as f32;
                let lines = used
                    .iter()
                    .take(USED)
                    .map(|u| Line {
                        icon: self.icon(&u.program),
                        value: almanac::duration(u.minutes as u64).into(),
                        share: u.minutes as f32 / most,
                        ..line("\u{E7B8}", u.name.as_str())
                    })
                    .collect();
                let state = CardState {
                    title: if week { tr("Son 7 gün") } else { tr("Bugün") }.into(),
                    sub: if total > 0 { almanac::duration(total as u64) } else { String::new() }.into(),
                    note: tr("Saymaya başladı. Bir uygulamada bir dakika geçirince burada görünür.").into(),
                    ..none
                };
                (state, lines)
            }
        }
    }

    fn line_clicked(&self, app: &App, card: Card, row: usize) {
        match card {
            Card::World => app.tiles.change_saved(|s| s.city = row),
            Card::Profiles => app.profiles.switch(app, row),
            Card::Scenes => app.scenes.apply(app, row),
            Card::Shelf => app.shelf.open(app, row),
            Card::Snippets => app.snippets.paste(app, row),
            Card::Notes => app.tiles.notes.select(row),
            Card::Mail => app.mail.choose(app, row),
            Card::Phone => app.link.choose(app, row),
            Card::Inbox => app.inbox.choose(app, row),
            Card::Agenda => {
                if let Some(index) = self.agenda_index(app, row) {
                    app.island.change_todos(|todos| todos.toggle(index));
                }
            }
            Card::Timer => {
                app.tiles.change_saved(|s| s.timer = READY[row]);
                app.tiles.toggle_timer(app);
            }
            Card::Habits => app.tiles.change_saved(|s| {
                if let Some(habit) = s.habits.get_mut(row) {
                    habit.toggle(Date::today());
                }
            }),
            Card::Processes => {
                let path = app.facts.now().processes.get(row).map(|p| p.path.clone());
                if let Some(hwnd) = path.and_then(|path| apps::window_of(&path)) {
                    app.island.close();
                    crate::popup::focus(hwnd);
                }
            }
            Card::Disks => {
                let root = app.facts.now().drives.get(row).map(|d| d.root.clone());
                self.leave_to(app, root);
            }
            Card::Network => {
                let value = network_lines(app).get(row).map(|l| l.value.to_string());
                copy(value);
                app.island.close();
            }
            Card::Devices => {
                let device = app.bluetooth.devices().get(row).cloned();
                if let Some(device) = device {
                    app.bluetooth.connect(&device);
                }
            }
            Card::Markets => {
                self.asset.replace(Asset::MARKET[row].clone());
                app.island.switch_card(app, Card::Asset);
            }
            Card::Asset => self.range.set(Range::ALL[row]),
            Card::Convert => {
                copy(self.lines[card as usize].row_data(row).map(|l| l.value.to_string()));
            }
            Card::News => {
                let link = app.feeds.news(self.topic.get()).get(row).map(|item| item.link.clone());
                self.leave_to(app, link);
            }
            // Liste o anda değişmiş olabilir; satırda yazan oyun açılır.
            Card::Gifts => {
                let title = self.title_of(card, row);
                let link = app.feeds.gifts().and_then(|gifts| gifts.into_iter().find(|g| g.title == title).map(|g| g.link));
                self.leave_to(app, link);
            }
            Card::Deals => {
                let title = self.title_of(card, row);
                let link = app.feeds.deals().and_then(|deals| deals.into_iter().find(|d| d.title == title).map(|d| d.link));
                self.leave_to(app, link);
            }
            Card::Favorites => {
                let id = app.search.favorites(row + 1).pop().map(|(_, id)| catalog::shell_name(&id));
                self.leave_to(app, id);
            }
            Card::Recent => {
                let path = {
                    let facts = app.facts.now();
                    let files = if self.downloads.get() { &facts.downloads } else { &facts.opened };
                    files.get(row).map(|f| f.path.clone())
                };
                self.leave_to(app, path);
            }
            _ => {}
        }
        self.refresh_only(app, &[card]);
    }

    fn title_of(&self, card: Card, row: usize) -> String {
        self.lines[card as usize].row_data(row).map(|line| line.title.to_string()).unwrap_or_default()
    }

    fn leave_to(&self, app: &App, what: Option<String>) {
        if let Some(what) = what {
            launch(&what);
            app.island.close();
        }
    }

    fn action(&self, app: &App, card: Card, which: usize) {
        match card {
            Card::Timer => match app.island.countdown() {
                Some((.., false)) if which == 1 => app.island.extend_timer(std::time::Duration::from_secs(60)),
                Some((.., false)) if which == 2 => app.island.cancel_timer(),
                _ => app.tiles.toggle_timer(app),
            },
            // Ay okları, takvimin 42 günü, sonra satırların silme ve çan düğmeleri.
            Card::Agenda => {
                let today = Date::today();
                let day = self.agenda_day.get().unwrap_or(today);
                let month = self.agenda_month.get().unwrap_or(day);
                match which {
                    0 => self.agenda_month.set(Some(month.shift_month(-1))),
                    1 => self.agenda_month.set(Some(month.shift_month(1))),
                    2..44 => {
                        let chosen = crate::calendar::page(month)[which - 2];
                        self.agenda_day.set((chosen != today).then_some(chosen));
                        self.agenda_month.set(None);
                    }
                    _ => {
                        if let Some(index) = self.agenda_index(app, which % BELL - 100) {
                            app.island.change_todos(|todos| if which >= BELL { todos.toggle_bell(index) } else { todos.remove(index) });
                        }
                    }
                }
            }
            Card::Notes => {
                let notes = &app.tiles.notes;
                match which {
                    0 => notes.add(),
                    1 => notes.remove(),
                    2 => notes.change(|n| n.pinned = !n.pinned),
                    3 => notes.undo(),
                    4 => match crate::clipboard::set(&notes.whole()) {
                        Ok(()) => app.tiles.done(crate::widgets::Kind::Note, tr("Kopyalandı")),
                        Err(e) => crate::log(&format!("not kopyalanamadı: {e}")),
                    },
                    20 => notes.choose_book(None),
                    21..27 => notes.choose_book(Some(which - 21)),
                    100..1000 => notes.change(|n| {
                        if let Some(item) = n.item.get_mut(which - 100) {
                            item.done = !item.done;
                        }
                    }),
                    1000.. => notes.change(|n| crate::store::drop_row(&mut n.item, which - 1000)),
                    color => notes.change(|n| n.color = color - 10),
                }
                app.tiles.update_note();
            }
            Card::Stopwatch if which == 0 => app.tiles.toggle_stopwatch(app),
            Card::Stopwatch => app.tiles.reset_stopwatch(app),
            Card::Alarm => app.tiles.toggle_alarm(app),
            Card::Break => app.tiles.took_break(),
            Card::Counter => app.tiles.change_saved(|s| match which {
                0 => s.counter += s.counter_step,
                1 => s.counter -= s.counter_step,
                _ => s.counter = 0,
            }),
            Card::Calculator if which == COPY => copy(self.desk.borrow().result()),
            Card::Calculator => self.desk.borrow_mut().press(which),
            Card::Pomodoro if which == 0 => app.tiles.toggle_pomodoro(app),
            Card::Pomodoro => app.tiles.reset_pomodoro(app),
            Card::Habits => app.tiles.change_saved(|s| {
                if which < s.habits.len() {
                    s.habits.remove(which);
                }
            }),
            Card::Water => app.tiles.change_saved(|s| s.water = s.water.saturating_add_signed(if which == 0 { -1 } else { 1 })),
            Card::Convert => self.money.set(step(self.money.get(), 1, MONEY.len())),
            Card::News => self.scrolled(app, card, if which == 0 { 1 } else { -1 }),
            Card::Usage => app.usage.week.set(!app.usage.week.get()),
            Card::Asset => {
                let all = app.tiles.assets();
                let at = all.iter().position(|a| *a == *self.asset.borrow()).unwrap_or(0);
                self.asset.replace(all[step(at, if which == 0 { -1 } else { 1 }, all.len())].clone());
            }
            Card::Profiles => app.profiles.remove(app, which),
            Card::Scenes => app.scenes.act(app, which),
            Card::Mail => app.mail.act(app, which),
            Card::Phone => app.link.act(app, which),
            Card::Inbox => app.inbox.act(app, which),
            Card::Shelf if which == BUTTONS => app.shelf.copy_all(app),
            Card::Shelf if which > BUTTONS => app.shelf.clear(app),
            Card::Shelf => app.shelf.remove(app, which),
            Card::Snippets if which >= BUTTONS => app.snippets.add_copied(app),
            Card::Snippets => app.snippets.remove(which),
            _ => {}
        }
        self.refresh_only(app, &[card]);
    }

    fn text(&self, app: &App, card: Card, text: &str) {
        match card {
            Card::Habits => {
                let name = text.trim().to_owned();
                if !name.is_empty() {
                    app.tiles.change_saved(|s| s.habits.push(crate::tiles::Habit { name, days: vec![] }));
                }
            }
            Card::Agenda => {
                let day = self.agenda_day.get().unwrap_or_else(Date::today);
                app.island.change_todos(|todos| todos.add(text, Some(day)));
            }
            Card::Notes => {
                app.tiles.notes.write(text);
                app.tiles.update_note();
            }
            Card::Calculator => self.desk.borrow_mut().write(text),
            Card::Convert => *self.amount.borrow_mut() = text.into(),
            Card::Profiles => app.profiles.add(app, text),
            Card::Scenes => app.scenes.name(app, text),
            Card::Phone | Card::Inbox => app.link.reply(app, text),
            Card::Snippets => app.snippets.add(text),
            _ => {}
        }
        self.refresh_only(app, &[card]);
    }

    /// Açık notu yazılan vakitte ajandaya koyar; ne olduğunu söyler.
    fn remind(&self, app: &App, text: &str) -> String {
        let (today, now) = (Date::today(), almanac::minute_of_day());
        // Yazıda işin adı yok, yalnızca vakti var; sondaki im onun yerini tutar.
        let found = crate::when::read(&format!("{text} ·"), today, now);
        let title = app.tiles.notes.now().title().to_owned();
        // Yalnızca gün yazıldıysa sabah dokuz.
        let (Some(minute), false) = (found.minute.or(found.day.map(|_| 9 * 60)), title.is_empty()) else { return String::new() };
        let day = found.day.unwrap_or(today);
        app.island.change_todos(|todos| todos.remind(&title, day, minute));
        self.refresh_only(app, &[Card::Agenda]);
        format!("{} {:02}:{:02}", crate::island::day_name(day, today), minute / 60, minute % 60)
    }

    fn agenda_index(&self, app: &App, row: usize) -> Option<usize> {
        let today = Date::today();
        app.island.with_todos(|todos| todos.of_day(self.agenda_day.get().unwrap_or(today), today).get(row).copied())
    }

    fn agenda(&self, app: &App, today: Date) -> (CardState, Vec<Line>) {
        let day = self.agenda_day.get().unwrap_or(today);
        let month = self.agenda_month.get().unwrap_or(day);
        let (lines, days) = app.island.with_todos(|todos| {
            let lines: Vec<Line> = todos
                .of_day(day, today)
                .into_iter()
                .map(|i| {
                    let todo = &todos.items()[i];
                    let late = !todo.done && todo.date().is_some_and(|d| d < today);
                    Line {
                        value: todo.time.clone().unwrap_or_default().into(),
                        detail: todo.date().filter(|_| late).map(|d| crate::island::day_name(d, today)).unwrap_or_default().into(),
                        share: todo.minute().filter(|_| !late).map_or(-1.0, |m| m as f32 / 1440.0),
                        on: todo.done,
                        warn: late,
                        ..line(if todo.time.is_none() { "" } else if todo.quiet { "\u{E7ED}" } else { "\u{EA8F}" }, todo.text.as_str())
                    }
                })
                .collect();
            let days: Vec<crate::DayCell> = crate::calendar::page(month)
                .into_iter()
                .map(|cell| {
                    let count = todos.items().iter().filter(|t| !t.done && t.date() == Some(cell)).count();
                    crate::DayCell {
                        number: cell.day.to_string().into(),
                        in_month: cell.month == month.month,
                        today: cell == today,
                        selected: cell == day,
                        marked: count > 0,
                        count: count as i32,
                    }
                })
                .collect();
            (lines, days)
        });
        app.island.show_agenda(days);
        let left = lines.iter().filter(|l| !l.on).count();
        let state = CardState {
            title: day.format("d MMMM dddd").into(),
            big: month.format("MMMM yyyy").into(),
            sub: if day == today { tr("Bugün").into() } else { crate::island::day_name(day, today).into() },
            note: match (lines.len(), left) {
                (0, _) => String::new(),
                (_, 0) => tr("Hepsi bitti").into(),
                (_, left) => trf!("{} iş kaldı", left),
            }
            .into(),
            value: if day == today { almanac::minute_of_day() as f32 / 1440.0 } else { -1.0 },
            ..Default::default()
        };
        (state, lines)
    }

    fn scrolled(&self, app: &App, card: Card, by: i32) {
        match card {
            Card::News => {
                let topics = crate::news::topics();
                let at = topics.iter().position(|topic| *topic == self.topic.get()).unwrap_or(0);
                self.topic.set(topics[step(at, -by, topics.len())]);
            }
            Card::Asset | Card::Usage => self.action(app, card, (by < 0) as usize),
            _ => {}
        }
        self.refresh_only(app, &[card]);
    }
}

/// Bedava oyunun bitmesine ya da başlamasına kalan süre.
pub fn gift_time(gift: &crate::games::Gift) -> String {
    let now = crate::games::now();
    let left = |until: i64| almanac::duration((until - now).max(0) as u64);
    if gift.is_open(now) { trf!("{} kaldı", left(gift.until)) } else { trf!("{} sonra", left(gift.from)) }
}

/// Liranın kendisi ve üç para biriminin lira fiyatı. Kurlar gelmediyse `None`.
fn rates(app: &App) -> Option<[f64; 4]> {
    let mut rates = [1.0; 4];
    let mut complete = true;
    for (slot, asset) in rates[1..].iter_mut().zip([Asset::Dollar, Asset::Euro, Asset::Sterling]) {
        app.feeds.want_quote(&asset, Range::Day);
        match app.feeds.quote(&asset, Range::Day).filter(|q| q.price > 0.0) {
            Some(quote) => *slot = quote.price,
            None => complete = false,
        }
    }
    complete.then_some(rates)
}

/// "100 dolar kaç lira" gibi aramalar da aynı kurları kullanır.
pub fn convert(app: &App, amount: f64, from: &str, to: &str) -> Option<f64> {
    let at = |name: &str| MONEY.iter().position(|m| *m == name);
    let (from, to) = (at(from)?, at(to)?);
    let rates = rates(app)?;
    Some(amount * rates[from] / rates[to])
}

pub fn network_lines(app: &App) -> Vec<Line> {
    let facts = app.facts.now();
    let Some(a) = &facts.adapter else { return vec![] };
    let mut rows = vec![
        ("\u{E968}", tr("Yerel IP"), a.address.clone()),
        ("\u{E839}", tr("Ağ geçidi"), a.gateway.clone()),
        ("\u{E774}", "DNS", a.dns.clone()),
        ("\u{EC05}", tr("Bağlantı hızı"), link_speed(a.speed)),
        ("\u{E950}", "MAC", a.hardware.clone()),
    ];
    if let Some(ping) = facts.ping {
        rows.push(("\u{E701}", tr("Gecikme"), ping.map_or(tr("Cevap yok").into(), |ms| format!("{ms} ms"))));
    }
    rows.into_iter().filter(|(_, _, value)| !value.is_empty()).map(|(glyph, name, value)| Line { value: value.into(), ..line(glyph, name) }).collect()
}

pub fn copy(text: Option<String>) {
    if let Some(text) = text
        && let Err(e) = clipboard::set(&text)
    {
        crate::log(&format!("kopyalanamadı: {e}"));
    }
}

fn no_weather(app: &App) -> &'static str {
    if app.island.has_place() { tr("Hava bilgisi bekleniyor…") } else { tr("Önce \"Beş günlük hava\" kartından şehrini yaz.") }
}

pub fn arrow(change: f64) -> &'static str {
    if change >= 0.0 { "\u{E70E}" } else { "\u{E70D}" }
}

pub fn clock(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

/// Sıradaki güneş olayı: doğum mu, ve saati.
pub fn next_sun(sun: &[(u32, u32)], now: u32) -> (bool, String) {
    let (up, down) = sun[0];
    if now < up {
        (true, clock(up))
    } else if now < down {
        (false, clock(down))
    } else {
        (true, clock(sun.get(1).map_or(up, |day| day.0)))
    }
}

pub fn uv_name(uv: f32) -> &'static str {
    match uv {
        ..3.0 => tr("düşük"),
        ..6.0 => tr("orta"),
        ..8.0 => tr("yüksek"),
        ..11.0 => tr("çok yüksek"),
        _ => tr("aşırı"),
    }
}

/// Şehirle aradaki saat farkı, dakika.
fn difference(minutes: i32) -> String {
    // Gece yarısını geçen farklar en yakın yöne çevrilir.
    let minutes = (minutes + 720).rem_euclid(1440) - 720;
    if minutes == 0 {
        return tr("Aynı saat").into();
    }
    let part = if minutes % 60 == 0 { String::new() } else { trf!(" {} dk", minutes.abs() % 60) };
    trf!("{} sa{} {}", minutes.abs() / 60, part, if minutes > 0 { tr("ileri") } else { tr("geri") })
}

/// Bir widget kendi kartını açmadan önce kartın neyi göstereceğini seçer.
pub fn prepare(app: &App, kind: Kind) {
    if let Some(asset) = app.tiles.asset_of(kind) {
        app.cards.asset.replace(asset);
    }
    if let Some(topic) = topic_of(kind) {
        app.cards.topic.set(topic);
    }
    app.cards.downloads.set(kind == Kind::LatestDownload);
    if kind == Kind::Shelf {
        app.shelf.tidy();
    }
}

pub fn topic_of(kind: Kind) -> Option<Topic> {
    Some(match kind {
        Kind::Headlines => Topic::Headlines,
        Kind::WorldNews => Topic::World,
        Kind::Economy => Topic::Economy,
        Kind::Tech => Topic::Tech,
        Kind::Sport => Topic::Sport,
        Kind::Health => Topic::Health,
        Kind::Culture => Topic::Culture,
        _ => return None,
    })
}

pub fn connect(panel: &crate::Panel, cards: &Cards) {
    cards.connect(&PanelData::get(panel));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_sun_event_follows_the_clock() {
        let sun = [(429, 991), (430, 992)];
        assert_eq!(next_sun(&sun, 100), (true, "07:09".into()));
        assert_eq!(next_sun(&sun, 600), (false, "16:31".into()));
        assert_eq!(next_sun(&sun, 1200), (true, "07:10".into()));
    }

    #[test]
    fn city_differences_take_the_short_way() {
        assert_eq!(difference(0), "Aynı saat");
        assert_eq!(difference(-180), "3 sa geri");
        assert_eq!(difference(1380), "1 sa geri");
        assert_eq!(difference(-1080), "6 sa ileri");
        assert_eq!(difference(150), "2 sa 30 dk ileri");
    }

    #[test]
    fn steps_wrap_around() {
        assert_eq!((step(0, -1, 4), step(3, 1, 4)), (3, 0));
    }
}
