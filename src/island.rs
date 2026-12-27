//! Ada ve kart paneli. Adaya tıklayınca bütün kartlar, bir widget'a
//! tıklayınca yalnızca onun kartı açılır. Kartların genel içeriği `cards`
//! modülünde; müzik, sayaç, hava durumu, takvim ve yapılacaklar burada.

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use std::{fs, io};

use slint::{ComponentHandle, Global, Image, ModelRc, Timer, TimerMode, VecModel};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_LOOP};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
use windows::core::{PCWSTR, w};

use crate::lang::tr;
use crate::almanac;
use crate::calendar::{self, Date};
use crate::config::Edge;
use crate::countdown::{self, Countdown};
use crate::geometry::{Rect, Spot};
use crate::media::{Media, Playing, Update};
use crate::todos::Todos;
use crate::weather::{self, Forecast, Place};
use crate::widgets::{Card, Kind};
use crate::{App, Bar, Data, DayCell, ForecastDay, Hour, MailLetter, NoticeRow, Panel, PanelData, PlaceItem, TodoItem, popup, with_app};

const CLOSE_DELAY: Duration = Duration::from_millis(280);
/// Panelin ekran kenarına en az uzaklığı.
const EDGE: f32 = 10.0;
/// Widget'a tıklanarak açılan panel, fare içine girmezse bu kadar bekler.
const LINGER: Duration = Duration::from_secs(4);
/// Kapanma animasyonu bu sürede biter.
const FADE: Duration = Duration::from_millis(270);
const SECOND: Duration = Duration::from_secs(1);
const RING: Duration = Duration::from_secs(30);
const WEATHER_AGE: Duration = Duration::from_secs(30 * 60);
const WEATHER_RETRY: Duration = Duration::from_secs(30);

/// Panel penceresinin boyu ve barla arası, mantıksal piksel.
const WIDTH: f32 = 700.0;
const GAP: f32 = 8.0;
/// Dik barın yanında panele en az bu kadar boy ayrılır.
const BESIDE: f32 = 640.0;

pub struct Island {
    bar: slint::Weak<Bar>,
    panel: Panel,
    hwnd: HWND,
    media: Media,
    playing: RefCell<Option<(Playing, Instant)>>,
    countdown: Cell<Option<Countdown>>,
    todos: RefCell<Todos>,
    /// Takvimde görünen ay ve seçili gün.
    month: Cell<Date>,
    day: Cell<Option<Date>>,
    place_file: PathBuf,
    place: RefCell<Option<Place>>,
    places: RefCell<Vec<Place>>,
    fetched: Cell<Option<Instant>>,
    /// Hava durumunun en son sorulduğu an, cevap gelmese de.
    tried: Cell<Option<Instant>>,
    /// Son istek cevapsız kaldı.
    unreachable: Cell<bool>,
    forecast: RefCell<Option<Forecast>>,
    /// Panel penceresinin yüksekliği: barın üstünde kalan yer.
    room: Cell<f32>,
    /// Pencerenin eni; dar ekranda kartlar daralır.
    wide: Cell<f32>,
    ringing: Cell<bool>,

    /// Adanın ortası, bara göre mantıksal piksel, ve genişliği.
    anchor: Cell<(f32, f32)>,
    over_island: Cell<bool>,
    /// Panelin görünen parçası, ekran pikseli.
    surface: Cell<Rect>,
    /// Klavye paneldeyse, ondan önce kimde olduğu.
    keyboard_from: Cell<Option<HWND>>,
    /// Karttan dosya sürükleniyor; fare uzaklaşsa da panel kapanmasın.
    held: Cell<bool>,
    hover_timer: Timer,
    hide_timer: Timer,
    countdown_timer: Timer,
    media_timer: Timer,
    ring_timer: Timer,
}

fn call(action: impl FnOnce(&Island, &App)) {
    with_app(|app| action(&app.island, app));
}

pub fn connect_media(data: &Data) {
    data.on_media_toggle(|| call(|i, _| i.media.toggle()));
    data.on_media_next(|| call(|i, _| i.media.next()));
    data.on_media_previous(|| call(|i, _| i.media.previous()));
    data.on_media_seek(|to| {
        call(|i, _| {
            let length = i.playing.borrow().as_ref().map(|(p, _)| p.length);
            i.media.seek(length.unwrap_or_default().mul_f32(to.clamp(0.0, 1.0)));
        })
    });
    data.on_media_volume_set(|to| {
        with_app(|app| app.mixer.set_music(to));
    });
    data.on_media_mute(|| {
        with_app(|app| app.mixer.toggle_music());
    });
    data.on_media_volume_scrolled(|by| {
        with_app(|app| app.mixer.nudge_music(app, by as f32 * 0.02));
    });
    data.on_timer_cancel(|| call(|i, _| i.cancel_timer()));
}

pub fn connect_hover(data: &Data) {
    data.on_island_hovered(|on, center, width| {
        call(|i, _| {
            i.over_island.set(on);
            i.anchor.set((center, width));
            i.hover_changed();
        })
    });
    data.on_island_clicked(|center, width| {
        call(|i, app| {
            i.anchor.set((center, width));
            i.clicked(app);
        })
    });
}

impl Island {
    pub async fn new(bar: &Bar, dir: &std::path::Path) -> Result<Self, Box<dyn Error>> {
        let panel = Panel::new()?;
        let hwnd = popup::hwnd(panel.window()).await?;
        popup::prepare(hwnd, false);
        crate::glass::watch(hwnd, &panel);
        crate::shelf::accept(hwnd);
        popup::on_leave(hwnd, || {
            with_app(|app| app.island.keyboard_left());
        });
        let media = Media::start(|update| {
            crate::on_app(move |app| app.island.media_changed(app, update));
        });
        let place_file = dir.join("weather.toml");
        let place = read_place(&place_file).unwrap_or_else(|e| {
            if e.kind() != io::ErrorKind::NotFound {
                crate::log(&format!("hava durumu şehri okunamadı: {e}"));
            }
            None
        });
        let today = Date::today();
        let island = Self {
            bar: bar.as_weak(),
            panel,
            hwnd,
            media,
            playing: RefCell::default(),
            countdown: Cell::default(),
            todos: RefCell::new(Todos::load(dir.join("todos.toml"))),
            month: Cell::new(today),
            day: Cell::default(),
            place_file,
            place: RefCell::new(place),
            places: RefCell::default(),
            fetched: Cell::default(),
            tried: Cell::default(),
            unreachable: Cell::default(),
            forecast: RefCell::default(),
            room: Cell::new(700.0),
            wide: Cell::new(WIDTH),
            ringing: Cell::default(),
            anchor: Cell::default(),
            over_island: Cell::default(),
            surface: Cell::default(),
            keyboard_from: Cell::default(),
            held: Cell::default(),
            hover_timer: Timer::default(),
            hide_timer: Timer::default(),
            countdown_timer: Timer::default(),
            media_timer: Timer::default(),
            ring_timer: Timer::default(),
        };
        island.connect(bar);
        Ok(island)
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn panel(&self) -> &Panel {
        &self.panel
    }

    /// Bar ve panel aynı verinin ayrı kopyalarını gösterir.
    fn each(&self, set: impl Fn(&Data)) {
        if let Some(bar) = self.bar.upgrade() {
            set(&Data::get(&bar));
        }
        with_app(|app| app.twins.each(|twin| set(&Data::get(&twin.ui))));
        set(&Data::get(&self.panel));
    }

    fn connect(&self, bar: &Bar) {
        connect_media(&Data::get(bar));
        connect_media(&Data::get(&self.panel));
        connect_hover(&Data::get(bar));

        self.panel.on_hover_changed(|_| call(|i, _| i.hover_changed()));
        self.panel.on_shaped(|x, y, w, h| call(|i, app| i.shape(app, x, y, w, h)));
        let data = PanelData::get(&self.panel);
        data.on_wants_keyboard(|| {
            call(|i, _| {
                let before = popup::take_keyboard(i.hwnd);
                // İkinci yazı alanına geçerken klavye zaten bizdedir.
                if before != i.hwnd || i.keyboard_from.get().is_none() {
                    i.keyboard_from.set(Some(before));
                }
            })
        });
        data.on_escaped(|| {
            call(|i, _| i.close())
        });
        data.on_card_moved(|row, column, line| call(|_, app| app.board.card_dropped(row as usize, column, line)));
        data.on_card_removed(|row| call(|_, app| app.board.card_removed(row as usize)));
        data.on_card_added(|row| call(|_, app| app.board.card_moved(row as usize, usize::MAX)));

        data.on_weather_search(|name| call(|i, _| i.search_place(&name)));
        data.on_weather_pick(|row| call(|i, _| i.pick_place(row as usize)));
        data.on_weather_refresh(|| call(|i, _| i.fetch_weather()));

        data.on_todo_add(|text| {
            call(|i, _| {
                i.todos.borrow_mut().add(&text, i.day.get());
                i.update_todos();
            })
        });
        data.on_todo_toggle(|row| {
            call(|i, _| {
                let index = i.todos.borrow().order().get(row as usize).copied();
                if let Some(index) = index {
                    i.todos.borrow_mut().toggle(index);
                    i.update_todos();
                }
            })
        });
        data.on_todo_remove(|row| {
            call(|i, _| {
                let index = i.todos.borrow().order().get(row as usize).copied();
                if let Some(index) = index {
                    i.todos.borrow_mut().remove(index);
                    i.update_todos();
                }
            })
        });
        data.on_month_shift(|months| {
            call(|i, _| {
                i.month.set(i.month.get().shift_month(months));
                i.update_calendar();
            })
        });
        data.on_day_clicked(|cell| {
            call(|i, _| {
                let day = calendar::page(i.month.get())[cell as usize];
                i.day.set((i.day.get() != Some(day)).then_some(day));
                i.update_todos();
            })
        });
        let weekdays: Vec<slint::SharedString> =
            calendar::page(Date::today())[..7].iter().map(|day| crate::lang::weekday(*day).into()).collect();
        data.set_weekdays(ModelRc::new(VecModel::from(weekdays)));
        self.update_todos();
        self.show_place();
    }

    // Açılıp kapanma

    fn hover_changed(&self) {
        if self.panel.get_open() && !self.over_island.get() && !self.cursor_inside() {
            self.hover_timer.start(TimerMode::SingleShot, CLOSE_DELAY, || {
                with_app(|app| app.island.close_if_left());
            });
        } else {
            self.hover_timer.stop();
        }
    }

    /// Panel yalnızca tıklayınca açılır: fare müzik düğmelerine giderken büyümesin.
    fn clicked(&self, app: &App) {
        if self.panel.get_open() && self.panel.get_solo() < 0 {
            self.close();
        } else if !app.bar.editing.get() {
            self.open(app);
        }
    }

    pub fn is_open(&self) -> bool {
        self.panel.get_open()
    }

    fn cursor_inside(&self) -> bool {
        let mut at = POINT::default();
        let r = self.surface.get();
        self.panel.get_open()
            && unsafe { GetCursorPos(&mut at) }.is_ok()
            && (r.left..r.right).contains(&at.x)
            && (r.top..r.bottom).contains(&at.y)
    }

    pub fn close_if_left(&self) {
        // Telefon eşleşirken göz telefonda, fare başka yerde olur.
        let busy = with_app(|app| app.link.is_busy()).unwrap_or_default();
        if !busy && !self.held.get() && !self.over_island.get() && !self.cursor_inside() && self.keyboard_from.get().is_none() && !self.panel.get_editing() {
            self.close();
        }
    }

    pub fn open(&self, app: &App) {
        self.open_with(app, None);
    }

    fn open_with(&self, app: &App, solo: Option<Card>) {
        app.close_popups();
        // Açık olan panel az önce kapandıysa gecikmeli gizleme yenisini götürmesin.
        self.hide_timer.stop();
        let rect = app.here().rect();
        let scale = app.scale();
        let (_, width) = self.anchor.get();
        if let Some(screen) = app.here().monitor().map(|m| m.area) {
            let free = match app.here().config().edge {
                Edge::Top => (screen.bottom - rect.bottom) as f32 / scale - GAP,
                Edge::Bottom => (rect.top - screen.top) as f32 / scale - GAP,
                // Panel adanın hizasından başlar; orada az yer varsa yukarı kayar.
                Edge::Left | Edge::Right => {
                    let length = app.bar_length();
                    let center = self.anchor.get().0;
                    (center.max(length - center) + crate::REACH).max(BESIDE).min(length - EDGE)
                }
            };
            let room = (free - EDGE).clamp(300.0, 1000.0);
            let wide = app.fit((WIDTH, room), EDGE).0;
            if self.room.replace(room) != room || self.wide.replace(wide) != wide {
                self.panel.set_room(room);
                self.panel.set_wide(wide);
                self.panel.window().set_size(slint::LogicalSize::new(wide, room));
            }
        }
        let spot = self.spot(app);
        self.panel.set_at_top(spot.from_top);
        self.panel.set_solo(solo.map_or(-1, |card| card as i32));
        self.cards_changed(app);
        self.panel.set_island_width(width);
        // Dik barda panel bara bitişik kenarından büyür.
        self.panel.set_anchor(match app.here().config().edge {
            Edge::Left => 0.0,
            Edge::Right => self.wide.get(),
            _ => self.anchor.get().0 - (spot.x - rect.left) as f32 / scale,
        });
        popup::place(self.hwnd, spot.x, spot.y);
        self.panel.invoke_report_shape();
        self.day.set(None);
        app.cards.agenda_day.set(None);
        app.cards.agenda_month.set(None);
        self.month.set(Date::today());
        self.update_todos();
        self.refresh_weather();
        popup::show_quietly(self.hwnd);
        if let Err(e) = self.panel.show() {
            return crate::log(&format!("panel açılamadı: {e}"));
        }
        self.panel.set_open(true);
        self.cards_opened(app);
        if !self.over_island.get() {
            // Tıklamayla açıldı: fare hiç girmezse de kapanabilsin.
            self.hover_timer.start(TimerMode::SingleShot, LINGER, || {
                with_app(|app| app.island.close_if_left());
            });
        }
    }

    fn cards_opened(&self, app: &App) {
        app.facts.card_opened(app);
        app.mixer.sync(app);
        app.cards.refresh(app);
        app.inbox.sync(app);
        app.tiles.second(app);
        self.update_position();
    }

    fn spot(&self, app: &App) -> Spot {
        app.place_beside(self.anchor.get().0, (self.wide.get(), self.room.get()), GAP, EDGE, Some(crate::REACH))
    }

    /// Tıklanan widget'ın kartını üstünde açar, zaten açıksa kapatır.
    pub fn toggle_card(&self, app: &App, card: Card, center: f32) {
        // Aynı kartı kullanan başka bir widget kartı kapatmaz, kendi yerinde açar.
        let same = self.panel.get_open() && self.panel.get_solo() == card as i32 && (self.anchor.get().0 - center).abs() < 1.0;
        if same {
            return self.close();
        }
        self.anchor.set((center, 120.0));
        self.over_island.set(false);
        self.open_with(app, Some(card));
    }

    /// Kartı widget'ının, o barda değilse adanın üstünde açar; açıksa açık kalır.
    pub fn open_card(&self, app: &App, card: Card, kind: Kind) {
        let center = app.board.center_of(kind).or_else(|| app.board.center_of(Kind::Island)).unwrap_or(self.anchor.get().0);
        if self.panel.get_open() && self.panel.get_solo() == card as i32 {
            return;
        }
        self.toggle_card(app, card, center);
    }

    /// Açık kartın yerine başkasını gösterir.
    pub fn switch_card(&self, app: &App, card: Card) {
        self.panel.set_solo(card as i32);
        self.panel.invoke_report_shape();
        self.cards_opened(app);
    }

    pub fn open_from_menu(&self, app: &App) {
        let center = app.board.center_of(Kind::Island).unwrap_or(self.anchor.get().0);
        self.anchor.set((center, 120.0));
        self.open(app);
    }

    /// O an ekranda olan kartlar.
    pub fn visible_cards(&self, app: &App) -> Vec<Card> {
        if !self.panel.get_open() {
            return Vec::new();
        }
        match self.panel.get_solo() {
            solo if solo >= 0 => vec![Card::ALL[solo as usize]],
            _ => app.board.panel().0,
        }
    }

    pub fn with_forecast<T>(&self, action: impl FnOnce(Option<&Forecast>) -> T) -> T {
        action(self.forecast.borrow().as_ref())
    }

    pub fn has_place(&self) -> bool {
        self.place.borrow().is_some()
    }

    pub fn close(&self) {
        self.hover_timer.stop();
        self.media_timer.stop();
        if let Some(before) = self.keyboard_from.take() {
            popup::return_keyboard(self.hwnd, before);
        }
        if !self.panel.get_open() {
            return;
        }
        self.panel.set_open(false);
        self.panel.set_editing(false);
        PanelData::get(&self.panel).set_weather_picking(false);
        with_app(|app| {
            app.scenes.leave();
            app.mail.leave();
            app.link.leave(app);
        });
        // Yarım kalan arama, kart yeniden açılınca karşısına çıkmasın.
        if !self.places.borrow().is_empty() || !self.has_place() {
            self.show_places(Ok(Vec::new()));
            PanelData::get(&self.panel).set_weather_status("".into());
        }
        self.hide_timer.start(TimerMode::SingleShot, FADE, || {
            with_app(|app| {
                let _ = app.island.panel.hide();
                app.facts.sync(app);
                app.tiles.second(app);
                app.mixer.sync(app);
            });
        });
    }

    /// Klavye panelde ve fare adanın üstünde değil. Adadaki düğmelere basmak
    /// açık paneli kapatmamalı.
    pub fn holds_keyboard(&self) -> bool {
        self.keyboard_from.get().is_some() && !self.over_island.get()
    }

    /// Bırakınca panel, fare dışarıdaysa birazdan kapanır.
    pub fn hold_open(&self, on: bool) {
        self.held.set(on);
        if !on {
            self.hover_timer.start(TimerMode::SingleShot, CLOSE_DELAY, || {
                with_app(|app| app.island.close_if_left());
            });
        }
    }

    /// Kullanıcının yazdığı pencere; panel klavyeyi aldıysa ondan önceki.
    pub fn typing_into(&self) -> HWND {
        self.keyboard_from.get().unwrap_or_else(|| unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() })
    }

    /// Klavye artık yeni açılan pencerenin.
    pub fn forget_keyboard(&self) {
        self.keyboard_from.take();
    }

    /// Kullanıcı yazarken başka pencereye geçti.
    fn keyboard_left(&self) {
        if self.keyboard_from.take().is_some() && !self.over_island.get() && !self.cursor_inside() {
            self.close();
        }
    }

    fn shape(&self, app: &App, x: f32, y: f32, width: f32, height: f32) {
        let scale = app.scale();
        let Spot { x: left, y: top, .. } = self.spot(app);
        let [x, y, width, height] = [x, y, width, height].map(|v| (v * scale).round() as i32);
        popup::clip(self.hwnd, x, y, width, height);
        self.surface.set(Rect { left: left + x, top: top + y, right: left + x + width, bottom: top + y + height });
    }

    pub fn toggle_music(&self) {
        self.media.toggle();
    }

    /// Kalan oran, yazısı ve bitip bitmediği.
    pub fn countdown(&self) -> Option<(f32, String, bool)> {
        let now = Instant::now();
        self.countdown.get().map(|c| (c.progress(now), c.text(now), c.is_over(now)))
    }

    pub fn countdown_runs(&self) -> bool {
        self.countdown.get().is_some_and(|c| c.is_running())
    }

    pub fn extend_timer(&self, by: Duration) {
        if let Some(mut countdown) = self.countdown.get() {
            countdown.add(by);
            self.countdown.set(Some(countdown));
            self.update_timer();
        }
    }

    /// Başlatır, duraklatır, bittiyse kapatır.
    pub fn toggle_timer(&self, minutes: u32) {
        match self.countdown.get() {
            None => self.start_timer(Duration::from_secs(minutes as u64 * 60)),
            Some(countdown) if countdown.is_over(Instant::now()) => self.cancel_timer(),
            Some(mut countdown) => {
                countdown.toggle(Instant::now());
                self.countdown.set(Some(countdown));
                self.update_timer();
            }
        }
    }

    /// Bitmemiş ilk iş, bitenlerin sayısı ve toplam.
    pub fn todo_summary(&self) -> (Option<String>, usize, usize) {
        let todos = self.todos.borrow();
        let items = todos.items();
        let first = todos.order().into_iter().map(|i| &items[i]).find(|t| !t.done).map(|t| t.text.clone());
        (first, items.iter().filter(|t| t.done).count(), items.len())
    }

    pub fn refresh_weather(&self) {
        // İnternet yokken her bakışta yeniden denenmesin.
        let tried = self.tried.get().is_some_and(|at| at.elapsed() < WEATHER_RETRY);
        if !tried && self.fetched.get().is_none_or(|at| at.elapsed() > WEATHER_AGE) {
            self.fetch_weather();
        }
    }

    /// Bugünün bitmemiş iş sayısı ve tarihli işlerin en yakını, kalan günüyle.
    pub fn todo_days(&self) -> (usize, Option<(String, i64)>) {
        let today = Date::today().to_days();
        let todos = self.todos.borrow();
        let open: Vec<(String, i64)> = todos
            .items()
            .iter()
            .filter(|t| !t.done)
            .filter_map(|t| Some((t.text.clone(), t.date()?.to_days() - today)))
            .collect();
        (open.iter().filter(|(_, days)| *days == 0).count(), open.into_iter().min_by_key(|(_, days)| *days))
    }

    pub fn cards_changed(&self, app: &App) {
        let (cards, rows) = app.board.panel();
        self.panel.set_shown_count(cards.len() as i32);
        self.panel.set_rows(rows as i32);
        app.cards.refresh(app);
    }

    // Müzik

    fn media_changed(&self, app: &App, update: Update) {
        match update {
            Update::Playing(playing) => {
                let shown = playing.clone().unwrap_or_default();
                self.each(|data| {
                    data.set_media_active(playing.is_some());
                    data.set_media_playing(shown.playing);
                    data.set_media_title(shown.title.as_str().into());
                    data.set_media_artist(shown.artist.as_str().into());
                    data.set_media_can_next(shown.can_next);
                    data.set_media_can_previous(shown.can_previous);
                });
                let before = self.music_app();
                self.playing.replace(playing.map(|p| (p, Instant::now())));
                self.update_position();
                if self.music_app() != before {
                    app.mixer.music_changed(app);
                }
            }
            Update::Cover(bytes) => {
                let cover = bytes.and_then(|bytes| Image::load_from_data(&bytes, None).ok()).unwrap_or_default();
                let [large, middle, small] = [124.0, 64.0, 24.0].map(|size| crate::icon::fit(&cover, size));
                self.each(|data| {
                    data.set_media_cover(large.clone());
                    data.set_media_cover_middle(middle.clone());
                    data.set_media_cover_small(small.clone());
                });
            }
        }
    }

    /// Müziği çalan uygulamanın Windows'taki kimliği, çalan yoksa boş.
    pub fn music_app(&self) -> String {
        self.playing.borrow().as_ref().map(|(p, _)| p.app.clone()).unwrap_or_default()
    }

    /// Müziğin ses sürgüsü şu an ekranda mı?
    pub fn shows_player(&self, app: &App) -> bool {
        let solo = self.panel.get_solo();
        self.playing.borrow().is_some()
            && self.panel.get_open()
            && (solo < 0 || Card::ALL[solo as usize] == Card::Music || self.visible_cards(app).contains(&Card::Music))
    }

    /// Müziği çalan uygulamanın kendi sesi; bilinmiyorsa sürgüsü durmaz.
    pub fn show_volume(&self, level: Option<(f32, bool, &str)>) {
        let data = Data::get(&self.panel);
        data.set_media_has_volume(level.is_some());
        if let Some((volume, muted, glyph)) = level {
            data.set_media_volume(volume);
            data.set_media_muted(muted);
            data.set_media_volume_glyph(glyph.into());
        }
    }

    /// Yalnızca panel açık, ekran görünür ve müzik çalarken saniyede bir çalışır.
    pub fn update_position(&self) {
        let playing = self.playing.borrow();
        let Some((playing, at)) = playing.as_ref().filter(|_| self.panel.get_open() && !Data::get(&self.panel).get_asleep()) else {
            return self.media_timer.stop();
        };
        let known = !playing.length.is_zero();
        let passed = if playing.playing { at.elapsed() } else { Duration::ZERO };
        let position = (playing.position + passed).min(playing.length);
        let data = Data::get(&self.panel);
        data.set_media_length(if known { clock_text(playing.length) } else { String::new() }.into());
        data.set_media_position(clock_text(position).into());
        data.set_media_progress(position.as_secs_f32() / playing.length.as_secs_f32().max(1.0));
        if playing.playing && known {
            self.media_timer.start(TimerMode::SingleShot, SECOND, || {
                with_app(|app| app.island.update_position());
            });
        } else {
            self.media_timer.stop();
        }
    }

    // Zamanlayıcı

    pub fn start_timer(&self, length: Duration) {
        self.stop_ringing();
        self.countdown.set(Some(Countdown::start(length, Instant::now())));
        self.update_timer();
    }

    pub fn cancel_timer(&self) {
        self.stop_ringing();
        self.countdown.set(None);
        self.update_timer();
    }

    fn update_timer(&self) {
        let now = Instant::now();
        let countdown = self.countdown.get();
        let over = countdown.is_some_and(|c| c.is_over(now));
        self.each(|data| {
            data.set_timer_active(countdown.is_some());
            data.set_timer_running(countdown.is_some_and(|c| c.is_running()));
            data.set_timer_text(countdown.map(|c| c.text(now)).unwrap_or_default().into());
            data.set_timer_progress(countdown.map_or(0.0, |c| c.progress(now)));
        });
        match countdown {
            Some(countdown) if countdown.is_running() && !over => {
                self.countdown_timer.start(TimerMode::SingleShot, countdown.next_tick(now), || {
                    with_app(|app| app.island.update_timer());
                });
            }
            _ => self.countdown_timer.stop(),
        }
        with_app(|app| app.tiles.timer_changed(app));
        if over && !Data::get(&self.panel).get_timer_over() {
            self.each(|data| data.set_timer_over(true));
            self.ring();
        }
    }

    pub fn ring(&self) {
        if with_app(|app| app.bar.config().timer_sound) == Some(true) {
            // Windows'un kendi alarm sesi, kullanıcının ses şemasından.
            unsafe {
                let _ = PlaySoundW(w!("Notification.Looping.Alarm"), None, SND_ALIAS | SND_ASYNC | SND_LOOP);
            }
            self.ringing.set(true);
        }
        self.ring_timer.start(TimerMode::SingleShot, RING, || {
            with_app(|app| app.island.silence());
        });
    }

    fn silence(&self) {
        self.ring_timer.stop();
        if self.ringing.replace(false) {
            unsafe {
                let _ = PlaySoundW(PCWSTR::null(), None, Default::default());
            }
        }
    }

    pub fn stop_ringing(&self) {
        self.silence();
        self.each(|data| data.set_timer_over(false));
    }

    // Takvim ve yapılacaklar

    /// Dosya elle değiştirilmiş olabilir.
    pub fn reload_todos(&self) {
        if self.todos.borrow_mut().reload() {
            self.update_todos();
        }
    }

    /// Listeyi değiştirir ve gösteren her yeri yeniler.
    pub fn change_todos(&self, change: impl FnOnce(&mut Todos)) {
        change(&mut self.todos.borrow_mut());
        self.update_todos();
    }

    pub fn with_todos<T>(&self, read: impl FnOnce(&Todos) -> T) -> T {
        read(&self.todos.borrow())
    }

    pub fn show_scenes(&self, fill: impl FnOnce(PanelData)) {
        fill(PanelData::get(&self.panel));
    }

    pub fn show_note(&self, notes: &crate::notes::Notes) {
        let data = PanelData::get(&self.panel);
        let open = notes.now();
        let (color, pinned) = (open.color % crate::notes::COLORS, open.pinned);
        let items: Vec<TodoItem> = open.item.into_iter().map(|i| TodoItem { text: i.text.into(), done: i.done, ..Default::default() }).collect();
        data.set_note_items(crate::cards::keep(&data.get_note_items(), ModelRc::new(VecModel::from(items))));
        let (counts, book, name) = notes.books();
        data.set_note_books(crate::cards::keep(&data.get_note_books(), ModelRc::new(VecModel::from(counts.to_vec()))));
        data.set_note_book(book.map_or(-1, |b| b as i32));
        data.set_note_book_name(name.into());
        data.set_note_color(color as i32);
        data.set_note_pinned(pinned);
    }

    pub fn show_mail(&self, stage: i32, letter: MailLetter, busy: bool) {
        let data = PanelData::get(&self.panel);
        data.set_mail_stage(stage);
        data.set_mail_letter(letter);
        data.set_mail_busy(busy);
    }

    pub fn show_phone(&self, stage: i32, answer: String, files: bool) {
        let data = PanelData::get(&self.panel);
        data.set_phone_files(files);
        data.set_phone_stage(stage);
        data.set_phone_answer(answer.into());
    }

    pub fn show_inbox(&self, rows: ModelRc<NoticeRow>, filter: usize, quiet: bool, answer: String) {
        let data = PanelData::get(&self.panel);
        data.set_inbox(crate::cards::keep(&data.get_inbox(), rows));
        data.set_inbox_filter(filter as i32);
        data.set_inbox_quiet(quiet);
        data.set_phone_answer(answer.into());
    }

    pub fn show_agenda(&self, days: Vec<DayCell>) {
        let data = PanelData::get(&self.panel);
        data.set_agenda_days(crate::cards::keep(&data.get_agenda_days(), ModelRc::new(VecModel::from(days))));
    }

    pub fn add_todo(&self, text: &str) {
        self.todos.borrow_mut().add(text, None);
        self.update_todos();
    }

    pub fn update_todos(&self) {
        let today = Date::today();
        let todos = self.todos.borrow();
        let rows: Vec<TodoItem> = todos
            .order()
            .into_iter()
            .map(|i| {
                let todo = &todos.items()[i];
                let date = todo.date();
                TodoItem {
                    text: todo.text.as_str().into(),
                    done: todo.done,
                    day: [date.map(|d| day_name(d, today)), todo.time.clone()].into_iter().flatten().collect::<Vec<_>>().join(" ").into(),
                    late: !todo.done && date.is_some_and(|d| d < today),
                }
            })
            .collect();
        drop(todos);
        let data = PanelData::get(&self.panel);
        data.set_todos(ModelRc::new(VecModel::from(rows)));
        data.set_todo_day(self.day.get().map(|d| day_name(d, today)).unwrap_or_default().into());
        self.update_calendar();
        self.update_sky();
        with_app(|app| app.tiles.todos_changed(app));
    }

    /// Panelin başındaki ufuk ve adadaki küçük güneş.
    pub fn update_sky(&self) {
        let now = almanac::minute_of_day();
        let forecast = self.forecast.borrow();
        // Şehir seçilmediyse orta bir gün.
        let sun = forecast.as_ref().and_then(|f| f.sun.first().copied()).unwrap_or((420, 1140));
        let (at, night) = almanac::sky(now, sun);
        let note = self.day_note(now, forecast.as_ref());
        self.each(|data| {
            data.set_sun(at);
            data.set_night(night);
            data.set_greeting(almanac::greeting(now / 60).into());
            data.set_day_note(note.as_str().into());
        });
    }

    /// Önce sıradaki saatli iş, yoksa kalan işler, o da yoksa hava.
    fn day_note(&self, now: u32, forecast: Option<&Forecast>) -> String {
        let today = Date::today();
        let todos = self.todos.borrow();
        let left: Vec<_> = todos.of_day(today, today).into_iter().map(|i| &todos.items()[i]).filter(|t| !t.done).collect();
        if let Some((time, todo)) = left.iter().filter(|t| t.date() == Some(today) && t.minute() >= Some(now)).find_map(|t| Some((t.time.as_deref()?, t))) {
            return format!("{time} {}", todo.text);
        }
        match (left.len(), forecast) {
            (0, Some(f)) => format!("{}° {}", f.temperature, f.text),
            (0, None) => String::new(),
            (n, _) => trf!("{} iş seni bekliyor", n),
        }
    }

    pub fn update_calendar(&self) {
        let (today, month, selected) = (Date::today(), self.month.get(), self.day.get());
        let marked: Vec<Date> = self.todos.borrow().items().iter().filter(|t| !t.done).filter_map(|t| t.date()).collect();
        let days: Vec<DayCell> = calendar::page(month)
            .into_iter()
            .map(|day| DayCell {
                number: day.day.to_string().into(),
                in_month: day.month == month.month,
                today: day == today,
                selected: Some(day) == selected,
                marked: marked.contains(&day),
                ..Default::default()
            })
            .collect();
        let data = PanelData::get(&self.panel);
        data.set_month(month.format("MMMM yyyy").into());
        data.set_days(ModelRc::new(VecModel::from(days)));
    }

    // Hava durumu

    pub fn show_place(&self) {
        let data = PanelData::get(&self.panel);
        data.set_weather_city(self.place.borrow().as_ref().map(|p| p.name.as_str()).unwrap_or_default().into());
        data.set_weather_temperature("".into());
        data.set_weather_status("".into());
        self.forecast.take();
        self.update_sky();
        with_app(|app| self.show_weather(app));
    }

    /// Son tahmini bara ve kartlara yazar. Saat başı da değişir.
    pub fn show_weather(&self, app: &App) {
        let forecast = self.forecast.borrow();
        let hours: Vec<Hour> = forecast
            .iter()
            .flat_map(|f| &f.hours)
            .map(|h| Hour {
                name: h.time.as_str().into(),
                sky: h.sky as i32,
                degrees: format!("{}°", h.degrees).into(),
                rain: if h.rain >= 10 { trf!("%{}", h.rain) } else { String::new() }.into(),
            })
            .collect();
        self.each(|data| data.set_hours(ModelRc::new(VecModel::from(hours.clone()))));
        let missing = match (self.place.borrow().is_some(), self.unreachable.get()) {
            (false, _) => tr("Şehir seç"),
            (true, false) => tr("Yükleniyor…"),
            (true, true) => tr("Ulaşılamadı"),
        };
        app.tiles.weather_changed(forecast.as_ref(), missing);
        drop(forecast);
        app.cards.refresh_only(app, &[Card::Sun, Card::Hourly, Card::Air]);
    }

    fn search_place(&self, name: &str) {
        if name.trim().is_empty() {
            return;
        }
        self.show_places(Ok(Vec::new()));
        PanelData::get(&self.panel).set_weather_status(tr("Aranıyor…").into());
        weather::find_places(
            name,
            Box::new(|result| {
                crate::on_app(move |app| app.island.show_places(result));
            }),
        );
    }

    fn show_places(&self, result: Result<Vec<Place>, String>) {
        let data = PanelData::get(&self.panel);
        let places = match result {
            Ok(places) => {
                data.set_weather_status(if places.is_empty() { tr("Bu adla bir yer bulunamadı.") } else { "" }.into());
                places
            }
            Err(e) => {
                crate::log(&format!("şehir aranamadı: {e}"));
                data.set_weather_status(tr("Hava durumu servisine ulaşılamadı.").into());
                Vec::new()
            }
        };
        let rows: Vec<PlaceItem> =
            places.iter().map(|p| PlaceItem { name: p.name.as_str().into(), region: p.region.as_str().into() }).collect();
        data.set_weather_places(ModelRc::new(VecModel::from(rows)));
        self.places.replace(places);
    }

    fn pick_place(&self, row: usize) {
        let Some(place) = self.places.borrow().get(row).cloned() else { return };
        crate::config::save_toml(&self.place_file, &place, "hava durumu şehri");
        self.place.replace(Some(place));
        self.fetched.set(None);
        self.unreachable.set(false);
        self.show_places(Ok(Vec::new()));
        self.show_place();
        PanelData::get(&self.panel).set_weather_picking(false);
        if let Some(before) = self.keyboard_from.take() {
            popup::return_keyboard(self.hwnd, before);
        }
        self.fetch_weather();
    }

    fn fetch_weather(&self) {
        let place = self.place.borrow();
        let Some(place) = place.as_ref() else { return };
        let data = PanelData::get(&self.panel);
        if data.get_weather_temperature().is_empty() {
            data.set_weather_status(tr("Yükleniyor…").into());
        }
        self.tried.set(Some(Instant::now()));
        let name = place.name.clone();
        weather::fetch(
            place,
            Box::new(move |result| {
                crate::on_app(move |app| app.island.show_forecast(&name, result));
            }),
        );
    }

    fn show_forecast(&self, city: &str, result: Result<Forecast, String>) {
        // Cevap gelene kadar şehir değişmiş olabilir.
        if self.place.borrow().as_ref().is_none_or(|p| p.name != city) {
            return;
        }
        let data = PanelData::get(&self.panel);
        let forecast = match result {
            Ok(forecast) => forecast,
            Err(e) => {
                crate::log(&format!("hava durumu alınamadı: {e}"));
                data.set_weather_status(tr("Hava durumu alınamadı.").into());
                self.unreachable.set(true);
                with_app(|app| self.show_weather(app));
                return;
            }
        };
        self.fetched.set(Some(Instant::now()));
        self.unreachable.set(false);
        let days: Vec<ForecastDay> = forecast
            .days
            .iter()
            .skip(1)
            .take(4)
            .map(|day| ForecastDay {
                name: day.date.format("dddd").into(),
                sky: day.sky as i32,
                high: format!("{}°", day.high).into(),
                low: format!("{}°", day.low).into(),
            })
            .collect();
        data.set_weather_status("".into());
        data.set_weather_sky(forecast.sky as i32);
        data.set_weather_text(forecast.text.into());
        data.set_weather_feels(trf!("Hissedilen {}°", forecast.feels_like).into());
        data.set_weather_temperature(format!("{}°", forecast.temperature).into());
        data.set_weather_days(ModelRc::new(VecModel::from(days)));
        self.forecast.replace(Some(forecast));
        self.update_sky();
        with_app(|app| self.show_weather(app));
    }
}

/// Şarkı süresi: 3:07.
fn clock_text(time: Duration) -> String {
    let text = countdown::format(Duration::from_secs(time.as_secs()));
    text.strip_prefix('0').map(str::to_owned).unwrap_or(text)
}

pub fn day_name(day: Date, today: Date) -> String {
    match day.to_days() - today.to_days() {
        -1 => tr("Dün").into(),
        0 => tr("Bugün").into(),
        1 => tr("Yarın").into(),
        _ => day.format("d MMMM"),
    }
}

fn read_place(path: &std::path::Path) -> io::Result<Option<Place>> {
    toml::from_str(&fs::read_to_string(path)?).map(Some).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn song_times_have_no_leading_zero() {
        assert_eq!(clock_text(Duration::from_millis(187_900)), "3:07");
        assert_eq!(clock_text(Duration::from_secs(754)), "12:34");
    }

    #[test]
    fn near_days_have_names() {
        let today = Date::new(2026, 12, 31);
        assert_eq!(day_name(Date::new(2027, 1, 1), today), "Yarın");
        assert_eq!(day_name(Date::new(2026, 12, 30), today), "Dün");
    }
}
