//! Hızlı ayarlar paneli. Kutular yerinde çalışır; ağ, Bluetooth, ses çıkışı
//! gibi seçimi olanların kendi sayfası var. Windows'un ayarı sağ tıkta durur.

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::time::Duration;

use slint::{ComponentHandle, Global, ModelRc, Timer, TimerMode, VecModel};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_D, VK_LWIN};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, HWND_BROADCAST, SendNotifyMessageW, WM_SETTINGCHANGE};
use windows::core::w;

use crate::lang::tr;
use crate::audio::{Audio, Device, Level};
use crate::brightness::Brightness;
use crate::layout::{KEYS, Switch};
use crate::network::{Network, Radio, Status};
use crate::widgets::Kind;
use crate::{App, Data, Quick, QuickKey, QuickRow, QuickTile, cards, keys, launch, menu, popup, registry, screen, with_app};

const WIDTH: f32 = 364.0;
const HEIGHT: f32 = 620.0;
const GAP: f32 = 10.0;
const FADE: Duration = Duration::from_millis(150);
const PERSONALIZE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Network,
    Bluetooth,
    /// Yeni Bluetooth cihazı arama.
    Pair,
    Output,
    Power,
    Project,
}

/// Sayfadaki bir satıra tıklanınca yapılacak iş.
#[derive(Clone, Debug, PartialEq)]
enum Job {
    Nothing,
    Copy(String),
    Wifi(String),
    LeaveWifi,
    Device(usize),
    Pair(String),
    Output(String),
    Power(usize),
    Plan(windows::core::GUID),
    Project(usize),
}

struct SwitchInfo {
    glyph: &'static str,
    name: &'static str,
    /// Sağ tıktaki "Ayarlara git".
    settings: &'static str,
    page: Option<Page>,
}

fn info(switch: Switch) -> SwitchInfo {
    let (glyph, name, settings, page) = match switch {
        Switch::Network => ("\u{E701}", tr("Ağ"), "ms-settings:network", Some(Page::Network)),
        Switch::Bluetooth => ("\u{E702}", "Bluetooth", "ms-settings:bluetooth", Some(Page::Bluetooth)),
        Switch::Output => ("\u{E7F5}", tr("Ses çıkışı"), "ms-settings:sound", Some(Page::Output)),
        Switch::Power => ("\u{EC49}", tr("Güç modu"), "ms-settings:powersleep", Some(Page::Power)),
        Switch::Dark => ("\u{E708}", tr("Koyu mod"), "ms-settings:colors", None),
        Switch::Night => ("\u{F08C}", tr("Gece ışığı"), "ms-settings:nightlight", None),
        Switch::Awake => ("\u{EC32}", tr("Uyanık tut"), "ms-settings:powersleep", None),
        Switch::Mic => ("\u{E720}", tr("Mikrofon"), "ms-settings:sound", None),
        Switch::Capture => ("\u{E8C6}", tr("Ekran alıntısı"), "ms-settings:easeofaccess-keyboard", None),
        Switch::Project => ("\u{EBC6}", tr("Yansıt"), "ms-settings:display", Some(Page::Project)),
        Switch::Focus => ("\u{E7BE}", tr("Odaklan"), "ms-settings:quiethours", None),
        Switch::Icons => ("\u{E8A9}", tr("Simgeler"), "ms-settings:personalization", None),
        Switch::ScreenOff => ("\u{E7E8}", tr("Ekranı kapat"), "ms-settings:powersleep", None),
        Switch::Desktop => ("\u{E7F4}", tr("Masaüstü"), "ms-settings:multitasking", None),
        Switch::Lock => ("\u{E72E}", tr("Kilitle"), "ms-settings:signinoptions", None),
        Switch::Files => ("\u{E8B7}", tr("Dosyalar"), "ms-settings:storagesense", None),
        Switch::Saver => ("\u{E8BE}", tr("Enerji tasarrufu"), "ms-settings:powersleep", None),
    };
    SwitchInfo { glyph, name, settings, page }
}

pub struct QuickBox {
    pub ui: Quick,
    hwnd: HWND,
    audio: Audio,
    network: Network,
    brightness: Brightness,
    status: RefCell<Status>,
    screen: Cell<Option<f32>>,
    before: Cell<HWND>,
    hide_timer: Timer,
    page: Cell<Option<Page>>,
    jobs: RefCell<Vec<Job>>,
    tiles: RefCell<Vec<QuickTile>>,
    rows: RefCell<Vec<QuickRow>>,
    awake: Cell<bool>,
    /// Son istenen tasarruf halinin uygulanıp uygulanmadığına bakar.
    saver: Timer,
}

/// Windows ayarı uygulayınca haber verir ve kutu yenilenir. Uygulamadıysa
/// (yönetici kapatmış olabilir) kullanıcı ayar sayfasında bulsun.
fn toggle_saver(check: &Timer, on: bool) {
    screen::set_saving(on);
    check.start(TimerMode::SingleShot, Duration::from_millis(1500), move || {
        if screen::is_saving() != on {
            launch("ms-settings:powersleep");
        }
    });
}

fn later(action: fn(&App)) {
    crate::on_ui(move || {
        with_app(action);
    });
}

impl QuickBox {
    pub async fn new() -> Result<Self, Box<dyn Error>> {
        let ui = Quick::new()?;
        ui.global::<crate::Resize>().on_at(crate::icon::sized);
        let hwnd = popup::hwnd(ui.window()).await?;
        popup::prepare(hwnd, false);
        crate::glass::watch(hwnd, &ui);
        popup::on_leave(hwnd, || {
            with_app(|app| {
                // Kutunun sağ tık menüsü açılınca panel yerinde kalsın.
                if !app.menu.is_open() {
                    app.quick.close(false);
                }
            });
        });
        let quick = Self {
            ui,
            hwnd,
            audio: Audio::start(
                || later(|app| app.quick.levels_changed(app)),
                || {
                    later(|app| {
                        app.quick.audio.reconnect();
                        app.mixer.devices_changed();
                        app.quick.levels_changed(app);
                    })
                },
            ),
            network: Network::start(|status| {
                crate::on_app(move |app| app.quick.network_changed(app, status));
            }),
            brightness: Brightness::start(|level| {
                crate::on_app(move |app| {
                    app.quick.screen.set(level);
                    app.quick.levels_changed(app);
                });
            }),
            status: RefCell::default(),
            screen: Cell::default(),
            before: Cell::default(),
            hide_timer: Timer::default(),
            page: Cell::default(),
            jobs: RefCell::default(),
            tiles: RefCell::default(),
            rows: RefCell::default(),
            awake: Cell::default(),
            saver: Timer::default(),
        };
        quick.connect();
        quick.brightness.read();
        Ok(quick)
    }

    fn connect(&self) {
        fn call(action: impl FnOnce(&QuickBox, &App)) {
            with_app(|app| action(&app.quick, app));
        }
        let ui = &self.ui;
        ui.on_shaped(|y, height| {
            call(|q, app| {
                let [y, width, height] = [y, WIDTH, height].map(|v| (v * app.scale()).round() as i32);
                popup::clip(q.hwnd, 0, y, width, height);
            })
        });
        ui.on_escaped(|| call(|q, app| if q.page.get().is_some() { q.go_back(app) } else { q.close(true) }));
        ui.on_set_volume(|to| call(|q, _| q.audio.set(Device::Speaker, to)));
        ui.on_mute_volume(|| call(|q, _| q.audio.toggle_mute(Device::Speaker)));
        ui.on_set_microphone(|to| call(|q, _| q.audio.set(Device::Microphone, to)));
        ui.on_mute_microphone(|| call(|q, _| q.audio.toggle_mute(Device::Microphone)));
        ui.on_set_brightness(|to| call(|q, app| q.set_brightness(app, to)));
        ui.on_tile_clicked(|row| call(|q, app| q.tile_clicked(app, row as usize)));
        ui.on_key_clicked(|row| {
            // Kart açılırken bu panel kapanır; tuş kendi tıklamasının içinde silinmesin.
            crate::on_app(move |app| {
                let Some(kind) = app.quick.keys(app).get(row as usize).copied() else { return };
                if app.quick.ui.get_editing() {
                    return app.board.toggle_key(kind);
                }
                if let Some(result) = app.tiles.key(app, kind) {
                    app.quick.ui.set_key_note(result.into());
                }
            });
        });
        ui.on_tile_expanded(|row| {
            call(|q, app| {
                if let Some(page) = q.shown(app).get(row as usize).and_then(|s| info(*s).page) {
                    q.open_page(app, Some(page));
                }
            })
        });
        ui.on_tile_menu(|row| {
            call(|q, app| {
                if let Some(switch) = q.shown(app).get(row as usize) {
                    let info = info(*switch);
                    app.menu.open_here(app, menu::settings_items_of(info.name, info.settings));
                }
            })
        });
        ui.on_row_clicked(|row| call(|q, app| q.row_clicked(app, row as usize)));
        ui.on_row_menu(|_| {
            call(|q, app| {
                if let Some((_, name, uri)) = q.page.get().map(page_info) {
                    app.menu.open_here(app, menu::settings_items_of(name, uri));
                }
            })
        });
        ui.on_password_given(|row, text| {
            call(|q, app| {
                let job = q.jobs.borrow().get(row as usize).cloned();
                if let Some(Job::Wifi(name)) = job.filter(|_| !text.is_empty()) {
                    app.wifi.connect(&name, Some(text.into()));
                    q.refresh(app);
                }
            })
        });
        ui.on_page_switched(|| {
            call(|q, _| match q.page.get() {
                Some(Page::Network) => q.network.toggle(Radio::Wifi),
                Some(Page::Bluetooth) => q.network.toggle(Radio::Bluetooth),
                _ => {}
            })
        });
        ui.on_page_acted(|| {
            call(|q, app| match q.page.get() {
                Some(Page::Bluetooth) => {
                    app.bluetooth.scan(true);
                    q.open_page(app, Some(Page::Pair));
                }
                Some(Page::Network) => {
                    app.wifi.scan();
                    q.refresh(app);
                }
                _ => {}
            })
        });
        ui.on_page_settings(|| {
            call(|q, _| {
                if let Some((_, _, uri)) = q.page.get().map(page_info) {
                    q.leave_to(uri);
                }
            })
        });
        ui.on_voice_moved(|row, to| {
            with_app(|app| app.mixer.set(row as usize, to));
        });
        ui.on_voice_muted(|row| {
            with_app(|app| app.mixer.toggle_mute(row as usize));
        });
        ui.on_back(|| call(|q, app| q.go_back(app)));
        ui.on_edit_toggled(|| {
            call(|q, app| {
                q.ui.set_editing(!q.ui.get_editing());
                q.refresh(app);
            })
        });
        ui.on_open_settings(|| call(|q, _| q.leave_to("ms-settings:")));
        ui.on_lock(|| {
            call(|q, _| q.close(true));
            crate::lock();
        });
    }

    /// Kutular: düzenlerken hepsi, yoksa seçilenler.
    fn shown(&self, app: &App) -> Vec<Switch> {
        if self.ui.get_editing() { Switch::ALL.to_vec() } else { app.board.switches() }
    }

    /// İkinci sayfadaki tuşlar: düzenlerken hepsi, yoksa seçilenler.
    fn keys(&self, app: &App) -> Vec<Kind> {
        let mut keys = app.board.keys();
        keys.retain(|k| KEYS.contains(k));
        if self.ui.get_editing() {
            keys.extend(KEYS.iter().filter(|k| !app.board.keys().contains(k)));
        }
        keys
    }

    fn tile_clicked(&self, app: &App, row: usize) {
        let Some(switch) = self.shown(app).get(row).copied() else { return };
        if self.ui.get_editing() {
            return app.board.toggle_switch(switch);
        }
        let status = self.status();
        match switch {
            // Kablolu bağlantı tek tıkla kopmasın, ayrıntısı açılsın.
            Switch::Network if status.wifi.is_none() => self.open_page(app, Some(Page::Network)),
            Switch::Network => self.network.toggle(Radio::Wifi),
            Switch::Bluetooth if status.bluetooth.is_none() => self.open_page(app, Some(Page::Bluetooth)),
            Switch::Bluetooth => self.network.toggle(Radio::Bluetooth),
            Switch::Output | Switch::Power | Switch::Project => self.open_page(app, info(switch).page),
            Switch::Dark => toggle_dark(),
            Switch::Night => screen::toggle_warm(),
            Switch::Awake => self.toggle_awake(app),
            Switch::Mic => self.audio.toggle_mute(Device::Microphone),
            Switch::Capture => self.leave_to("ms-screenclip:"),
            Switch::Focus => app.tiles.toggle_pomodoro(app),
            Switch::Icons => {
                screen::toggle_icons();
                // Explorer isteği biraz sonra yerine getirir.
                Timer::single_shot(Duration::from_millis(200), || {
                    with_app(|app| app.quick.refresh(app));
                });
            }
            Switch::ScreenOff => {
                self.close(true);
                // Parmak fareden kalkmadan kapanırsa ekran hemen geri açılır.
                Timer::single_shot(Duration::from_millis(600), || {
                    with_app(|app| screen::turn_off(app.bar.hwnd()));
                });
            }
            Switch::Desktop => {
                self.close(false);
                keys::shortcut(&[VK_LWIN, VK_D]);
            }
            Switch::Lock => {
                self.close(true);
                crate::lock();
            }
            Switch::Files => self.leave_to("explorer.exe"),
            Switch::Saver => toggle_saver(&self.saver, !screen::is_saving()),
        }
        self.refresh(app);
    }

    pub fn toggle_awake(&self, app: &App) {
        let on = !self.awake.get();
        self.awake.set(on);
        screen::keep_awake(on);
        self.refresh(app);
    }

    fn open_page(&self, app: &App, page: Option<Page>) {
        self.page.set(page);
        self.ui.set_page_mixes(page == Some(Page::Output));
        app.mixer.sync(app);
        if page == Some(Page::Network) {
            app.facts.refresh_adapter(app);
            if self.status().wifi == Some(true) {
                app.wifi.scan();
            }
        }
        if page == Some(Page::Bluetooth) {
            app.bluetooth.refresh();
        }
        self.refresh(app);
    }

    fn go_back(&self, app: &App) {
        if app.wifi.stop_asking() {
            return self.refresh(app);
        }
        if self.page.get() == Some(Page::Pair) {
            app.bluetooth.scan(false);
            return self.open_page(app, Some(Page::Bluetooth));
        }
        self.open_page(app, None);
        self.ui.invoke_reset();
    }

    fn row_clicked(&self, app: &App, row: usize) {
        let Some(job) = self.jobs.borrow().get(row).cloned() else { return };
        match job {
            Job::Nothing => {}
            Job::Copy(text) => {
                cards::copy(Some(text));
                self.ui.set_page_status(tr("Kopyalandı.").into());
                return;
            }
            Job::Wifi(name) => app.wifi.connect(&name, None),
            Job::LeaveWifi => app.wifi.leave(),
            Job::Device(index) => {
                if let Some(device) = app.bluetooth.devices().get(index) {
                    app.bluetooth.connect(device);
                }
            }
            Job::Pair(id) => app.bluetooth.pair(&id),
            Job::Output(id) => self.audio.choose(&id),
            Job::Power(which) => screen::set_power_mode(which),
            Job::Plan(id) => screen::set_plan(id),
            Job::Project(which) => {
                self.close(true);
                screen::project(which);
            }
        }
        self.refresh(app);
    }

    /// Kutuları ve açık sayfayı yeniden doldurur. Panel kapalıyken boş durur.
    pub fn refresh(&self, app: &App) {
        if !self.ui.get_open() {
            return;
        }
        let chosen = app.board.switches();
        let tiles: Vec<QuickTile> =
            self.shown(app).into_iter().map(|switch| QuickTile { chosen: chosen.contains(&switch), ..self.tile(app, switch) }).collect();
        if *self.tiles.borrow() != tiles {
            self.ui.set_tiles(crate::cards::keep(&self.ui.get_tiles(), ModelRc::new(VecModel::from(tiles.clone()))));
            self.tiles.replace(tiles);
        }

        let chosen = app.board.keys();
        let keys = self
            .keys(app)
            .into_iter()
            .map(|kind| {
                let info = kind.info();
                QuickKey { icon: kind.program().map(|program| app.cards.icon(program)).unwrap_or_default(), glyph: info.glyph.into(), name: info.title.into(), hue: info.hue, chosen: chosen.contains(&kind) }
            })
            .collect();
        self.ui.set_keys(cards::keep(&self.ui.get_keys(), cards::list(keys)));

        let page = self.page.get();
        let status = self.status();
        self.ui.set_page(page.map_or("", |p| page_info(p).0).into());
        let switch = match page {
            Some(Page::Network) => status.wifi,
            Some(Page::Bluetooth) => status.bluetooth,
            _ => None,
        };
        self.ui.set_page_has_switch(switch.is_some());
        self.ui.set_page_on(switch == Some(true));
        let action = match page {
            Some(Page::Bluetooth) if status.bluetooth == Some(true) => tr("Yeni cihaz ekle"),
            Some(Page::Network) if status.wifi == Some(true) => tr("Ağları yeniden ara"),
            _ => "",
        };
        self.ui.set_page_action(action.into());

        let (text, rows) = page.map_or((String::new(), vec![]), |page| self.rows(app, page));
        self.ui.set_page_status(text.into());
        let (rows, jobs): (Vec<QuickRow>, Vec<Job>) = rows.into_iter().unzip();
        self.jobs.replace(jobs);
        // Parola yazılırken satırlar baştan kurulmasın.
        if *self.rows.borrow() != rows {
            self.ui.set_asking(rows.iter().any(|row| row.asking));
            self.ui.set_rows(ModelRc::new(VecModel::from(rows.clone())));
            self.rows.replace(rows);
        }
    }

    fn tile(&self, app: &App, switch: Switch) -> QuickTile {
        let SwitchInfo { glyph, name, page, .. } = info(switch);
        let status = self.status();
        let on_off = |on: bool| if on { tr("Açık") } else { tr("Kapalı") }.to_owned();
        let mut glyph = glyph;
        let mut missing = false;
        let (on, detail) = match switch {
            Switch::Network => {
                glyph = network_glyph(&status);
                let on = !status.name.is_empty();
                (on, if on { status.name.clone() } else if status.wifi == Some(false) { tr("Wi-Fi kapalı").into() } else { tr("Bağlı değil").into() })
            }
            Switch::Bluetooth => {
                missing = status.bluetooth.is_none();
                let connected = app.bluetooth.devices().iter().find(|d| d.connected).map(|d| d.name.clone());
                let on = status.bluetooth == Some(true);
                (on, if missing { tr("Alıcı yok").into() } else { connected.filter(|_| on).unwrap_or_else(|| on_off(on)) })
            }
            Switch::Output => {
                let output = self.audio.outputs().into_iter().find(|o| o.chosen);
                (output.is_some(), output.map_or(tr("Cihaz yok").into(), |o| o.name))
            }
            Switch::Power => {
                let mode = screen::power_mode();
                if let Some(mode) = mode {
                    glyph = screen::POWER_MODES[mode].1;
                }
                let name = match mode {
                    Some(mode) => [tr("Verimli"), tr("Dengeli"), tr("Performans")][mode].into(),
                    None => screen::plans().into_iter().find(|p| p.active).map_or(tr("Bilinmiyor").into(), |p| p.name),
                };
                (mode == Some(2), name)
            }
            Switch::Dark => (is_dark(), on_off(is_dark())),
            Switch::Night => (screen::is_warm(), on_off(screen::is_warm())),
            Switch::Saver => (screen::is_saving(), on_off(screen::is_saving())),
            Switch::Awake => (self.awake.get(), if self.awake.get() { tr("Uyumayacak").into() } else { tr("Kapalı").into() }),
            Switch::Mic => {
                let level = self.level(Device::Microphone);
                missing = !level.present;
                let on = level.present && !level.muted;
                if !on {
                    glyph = "\u{F781}";
                }
                (on, if missing { tr("Takılı değil").into() } else { on_off(on) })
            }
            Switch::Focus => {
                let (_, text, running, resting) = app.tiles.pomodoro_state();
                (running, if running { format!("{} {text}", if resting { tr("Mola") } else { tr("Çalışma") }) } else { trf!("{} dakika", app.tiles.saved().work) })
            }
            Switch::Icons => (screen::icons_shown(), if screen::icons_shown() { tr("Görünüyor") } else { tr("Gizli") }.into()),
            Switch::Capture | Switch::Project | Switch::ScreenOff | Switch::Desktop | Switch::Lock | Switch::Files => (false, String::new()),
        };
        QuickTile { glyph: glyph.into(), name: name.into(), detail: detail.into(), on, expands: page.is_some(), missing, chosen: false }
    }

    /// Sayfanın üstündeki yazı ve satırları.
    fn rows(&self, app: &App, page: Page) -> (String, Vec<(QuickRow, Job)>) {
        let row = |glyph: &str, title: &str, detail: String, on: bool, job: Job| {
            let clickable = job != Job::Nothing;
            (QuickRow { glyph: glyph.into(), title: title.into(), detail: detail.into(), on, asking: false, clickable }, job)
        };
        let status = self.status();
        match page {
            Page::Network => {
                let mut rows = Vec::new();
                if status.wifi == Some(true) {
                    for spot in app.wifi.spots() {
                        let current = status.wireless && status.name == spot.name;
                        let detail = if current { tr("Bağlı, ayrılmak için tıkla") } else if spot.locked { tr("Parolalı") } else { tr("Parolasız") };
                        let glyph = network_glyph(&Status { name: spot.name.clone(), wireless: true, bars: spot.bars, ..Default::default() });
                        let job = if current { Job::LeaveWifi } else { Job::Wifi(spot.name.clone()) };
                        let mut entry = row(glyph, &spot.name, detail.into(), current, job);
                        entry.0.asking = app.wifi.is_asking(&spot.name);
                        rows.push(entry);
                    }
                }
                let wired = !status.wireless && !status.name.is_empty();
                if wired || rows.is_empty() {
                    if wired {
                        let detail = if status.online { tr("Kabloyla bağlı, internet var") } else { tr("Kabloyla bağlı, internet yok") };
                        rows.insert(0, row("\u{E839}", &status.name, detail.into(), true, Job::Nothing));
                    }
                    for line in cards::network_lines(app) {
                        rows.push(row(&line.glyph, &line.title, line.value.to_string(), false, Job::Copy(line.value.into())));
                    }
                }
                let text = match () {
                    _ if status.wifi == Some(true) => app.wifi.status(),
                    _ if status.wifi == Some(false) => tr("Wi-Fi kapalı.").into(),
                    _ if status.name.is_empty() => tr("Ağ bağlantısı yok.").into(),
                    _ => tr("Adreslere tıklayınca kopyalanır.").into(),
                };
                (text, rows)
            }
            Page::Bluetooth => {
                let rows: Vec<_> = app
                    .bluetooth
                    .devices()
                    .iter()
                    .enumerate()
                    .map(|(i, d)| {
                        let state = if d.connected { tr("Bağlı") } else { tr("Bağlı değil") };
                        let detail = d.battery.map_or(state.into(), |b| trf!("{}, şarj %{}", state, b));
                        row(d.glyph(), &d.name, detail, d.connected, Job::Device(i))
                    })
                    .collect();
                let text = match status.bluetooth {
                    None => tr("Bu bilgisayarda Bluetooth alıcısı bulunamadı.").into(),
                    Some(false) => tr("Bluetooth kapalı.").into(),
                    Some(true) if rows.is_empty() && app.bluetooth.status().is_empty() => tr("Eşleşmiş cihaz yok.").into(),
                    Some(true) => app.bluetooth.status(),
                };
                (text, rows)
            }
            Page::Pair => {
                let found = app.bluetooth.found();
                (app.bluetooth.status(), found.into_iter().map(|f| row("\u{E702}", &f.name, tr("Eşleştirmek için tıkla").into(), false, Job::Pair(f.id))).collect())
            }
            Page::Output => {
                let outputs = self.audio.outputs();
                let text = if outputs.is_empty() { tr("Takılı ses çıkışı yok.") } else { "" };
                (text.into(), outputs.into_iter().map(|o| row(output_glyph(&o.name), &o.name, o.card, o.chosen, Job::Output(o.id))).collect())
            }
            Page::Power => {
                let mode = screen::power_mode();
                let modes = screen::POWER_MODES.iter().enumerate().map(|(i, (name, glyph, _))| row(glyph, tr(name), String::new(), mode == Some(i), Job::Power(i)));
                let plans = screen::plans().into_iter().map(|p| row("\u{E945}", &p.name, tr("Güç planı").into(), p.active, Job::Plan(p.id)));
                (String::new(), modes.chain(plans).collect())
            }
            Page::Project => {
                if screen::connected_screens() < 2 {
                    return (tr("İkinci bir ekran bağlı değil.").into(), vec![]);
                }
                (String::new(), screen::PROJECTIONS.iter().enumerate().map(|(i, (name, glyph))| row(glyph, tr(name), String::new(), false, Job::Project(i))).collect())
            }
        }
    }

    fn leave_to(&self, what: &str) {
        self.close(false);
        launch(what);
    }

    /// `center`: açan widget'ın ortası, bara göre mantıksal piksel.
    pub fn toggle(&self, app: &App, center: f32) {
        if self.ui.get_open() {
            // İçinden açılmış menü sahipsiz kalmasın.
            return app.close_popups();
        }
        self.hide_timer.stop();
        app.close_popups();
        self.brightness.read();
        self.network.read();
        self.levels_changed(app);
        self.page.set(None);
        self.ui.set_page_mixes(false);
        self.ui.set_editing(false);
        self.ui.set_side(0);
        self.ui.set_key_note("".into());
        let spot = app.beside(center, fit!(app, self.ui, (WIDTH, HEIGHT), GAP), GAP);
        self.ui.set_at_top(spot.from_top);
        popup::place(self.hwnd, spot.x, spot.y);
        self.ui.invoke_report_shape();
        if let Err(e) = self.ui.show() {
            return crate::log(&format!("hızlı ayarlar açılamadı: {e}"));
        }
        self.before.set(popup::take_keyboard(self.hwnd));
        self.ui.invoke_reset();
        self.ui.set_open(true);
        self.refresh(app);
        app.bluetooth.refresh();
    }

    /// Uygulamaların sesi ekranda mı?
    pub fn shows_mixer(&self) -> bool {
        self.ui.get_open() && self.page.get() == Some(Page::Output)
    }

    pub fn is_open(&self) -> bool {
        self.ui.get_open()
    }

    /// Menüsü kapanınca kullanıcı panele değil başka yere geçtiyse kapanır.
    pub fn close_if_left(&self) {
        if unsafe { GetForegroundWindow() } != self.hwnd {
            self.close(false);
        }
    }

    pub fn close(&self, give_back: bool) {
        if !self.ui.get_open() {
            return;
        }
        self.ui.set_open(false);
        if self.page.get() == Some(Page::Pair) {
            with_app(|app| app.bluetooth.scan(false));
        }
        if give_back {
            popup::return_keyboard(self.hwnd, self.before.get());
        }
        self.hide_timer.start(TimerMode::SingleShot, FADE, || {
            with_app(|app| {
                let _ = app.quick.ui.hide();
                app.mixer.sync(app);
            });
        });
    }

    pub fn level(&self, device: Device) -> Level {
        self.audio.level(device)
    }

    pub fn screen(&self) -> Option<f32> {
        self.screen.get()
    }

    pub fn status(&self) -> Status {
        self.status.borrow().clone()
    }

    pub fn toggle_mute(&self, device: Device) {
        self.audio.toggle_mute(device);
    }

    /// Tuşlardan birinin simgesi hazır oldu.
    pub fn icon_came(&self, app: &App) {
        if self.ui.get_open() {
            self.refresh(app);
        }
    }

    pub fn set_volume(&self, to: f32) {
        self.audio.set(Device::Speaker, to);
    }

    pub fn change_volume(&self, app: &App, device: Device, by: f32) {
        let level = self.audio.level(device);
        if level.present {
            let volume = (level.volume + by).clamp(0.0, 1.0);
            self.audio.set(device, volume);
            // Sesi açmak sessizi de kaldırır, kısmak sıfıra inene kadar.
            let muted = level.muted && volume == 0.0;
            let glyph = match device {
                Device::Speaker => volume_glyph(Level { volume, muted, ..level }),
                Device::Microphone if muted => "\u{F781}",
                Device::Microphone => "\u{E720}",
            };
            match device {
                Device::Speaker => app.show_volume(glyph, volume),
                Device::Microphone => app.show_level(glyph, volume),
            }
        }
    }

    /// Klavyenin sessiz tuşu.
    pub fn mute_by_key(&self, app: &App) {
        let level = self.audio.level(Device::Speaker);
        if level.present {
            self.audio.toggle_mute(Device::Speaker);
            let level = Level { muted: !level.muted, ..level };
            app.show_volume(volume_glyph(level), if level.muted { 0.0 } else { level.volume });
        }
    }

    pub fn set_brightness(&self, app: &App, to: f32) {
        if self.screen.get().is_some() {
            // Monitörün cevabı beklenmez, sürgü elin altında kalsın.
            self.screen.set(Some(to.clamp(0.0, 1.0)));
            self.brightness.set(to);
            self.levels_changed(app);
        }
    }

    pub fn levels_changed(&self, app: &App) {
        let (speaker, microphone) = (self.level(Device::Speaker), self.level(Device::Microphone));
        self.ui.set_volume(speaker.volume);
        self.ui.set_volume_present(speaker.present);
        self.ui.set_volume_muted(speaker.muted);
        self.ui.set_microphone(microphone.volume);
        self.ui.set_microphone_present(microphone.present);
        self.ui.set_microphone_muted(microphone.muted);
        self.ui.set_brightness(self.screen.get().unwrap_or(0.0));
        self.ui.set_brightness_present(self.screen.get().is_some());
        app.each_data(|data| data.set_volume_glyph(volume_glyph(speaker).into()));
        app.tiles.levels_changed(app);
        self.refresh(app);
    }

    fn network_changed(&self, app: &App, status: Status) {
        app.each_data(|data| data.set_network_glyph(network_glyph(&status).into()));
        // Yalnızca sinyal gücü değiştiyse ölçüm baştan başlamaz.
        let old = self.status.replace(status.clone());
        if (old.name, old.online, old.wireless) != (status.name, status.online, status.wireless) {
            app.facts.network_changed(app);
        }
        // Sayfa açıkken Wi-Fi açıldıysa ağlar kendiliğinden aransın.
        if old.wifi != Some(true) && status.wifi == Some(true) && self.ui.get_open() && self.page.get() == Some(Page::Network) {
            app.wifi.scan();
        }
        let network = Some(self.status.borrow()).filter(|now| now.online).map(|now| now.name.clone());
        app.mail.network_changed(network);
        app.tiles.network_changed(app);
        app.cards.refresh_only(app, &[crate::widgets::Card::Network]);
        self.refresh(app);
    }

    pub fn data(&self) -> Data<'_> {
        Data::get(&self.ui)
    }
}

/// Sayfanın başlığı, menüdeki adı ve Windows ayarı.
fn page_info(page: Page) -> (&'static str, &'static str, &'static str) {
    match page {
        Page::Network => (tr("Ağ"), tr("Ağ"), "ms-settings:network"),
        Page::Bluetooth => ("Bluetooth", "Bluetooth", "ms-settings:bluetooth"),
        Page::Pair => (tr("Yeni cihaz"), "Bluetooth", "ms-settings:bluetooth"),
        Page::Output => (tr("Ses çıkışı"), tr("Ses"), "ms-settings:sound"),
        Page::Power => (tr("Güç modu"), tr("Güç"), "ms-settings:powersleep"),
        Page::Project => (tr("Yansıt"), tr("Ekran"), "ms-settings:display"),
    }
}

fn output_glyph(name: &str) -> &'static str {
    let name = name.to_lowercase();
    if ["kulak", "head", "ear", "buds"].iter().any(|w| name.contains(w)) { "\u{E7F6}" } else { "\u{E7F5}" }
}

pub fn volume_glyph(level: Level) -> &'static str {
    match level {
        Level { present: false, .. } | Level { muted: true, .. } => "\u{E74F}",
        Level { volume, .. } if volume < 0.01 => "\u{E992}",
        Level { volume, .. } if volume < 0.34 => "\u{E993}",
        Level { volume, .. } if volume < 0.67 => "\u{E994}",
        _ => "\u{E995}",
    }
}

pub fn network_glyph(status: &Status) -> &'static str {
    match status {
        Status { name, .. } if name.is_empty() => "\u{F384}",
        Status { wireless: false, .. } => "\u{E839}",
        Status { bars: 0 | 1, .. } => "\u{E872}",
        Status { bars: 2, .. } => "\u{E873}",
        Status { bars: 3, .. } => "\u{E874}",
        _ => "\u{E701}",
    }
}

pub fn is_dark() -> bool {
    registry::number(PERSONALIZE, "AppsUseLightTheme")
        .or_else(|| registry::number(PERSONALIZE, "SystemUsesLightTheme"))
        == Some(0)
}

/// Windows vurgu rengini (Kişiselleştirme > Renkler) okur.
pub fn windows_accent() -> Option<[u8; 3]> {
    const DWM: &str = "Software\\Microsoft\\Windows\\DWM";
    // AccentColor 0xAABBGGRR biçimindedir.
    if let Some(abgr) = registry::number(DWM, "AccentColor") {
        let [r, g, b, _] = abgr.to_le_bytes();
        return Some([r, g, b]);
    }
    // ColorizationColor 0xAARRGGBB biçimindedir.
    registry::number(DWM, "ColorizationColor").map(|argb| {
        let [b, g, r, _] = argb.to_le_bytes();
        [r, g, b]
    })
}

/// Windows Ayarlar > Kişiselleştirme > Renkler'deki seçimin aynısı.
pub fn toggle_dark() {
    // Store paketinin yazdığı kayıt Windows'a ulaşmaz; seçim orada yapılır.
    if crate::packaged::on() {
        return crate::launch("ms-settings:colors");
    }
    let light = is_dark() as u32;
    for name in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
        if let Err(e) = registry::set_number(PERSONALIZE, name, light) {
            return crate::log(&format!("koyu mod değiştirilemedi: {e}"));
        }
    }
    let what = w!("ImmersiveColorSet");
    let _ = unsafe { SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.0 as isize)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn muted_speaker_never_looks_loud() {
        let loud = Level { present: true, volume: 1.0, muted: false };
        assert_eq!(volume_glyph(loud), "\u{E995}");
        assert_eq!(volume_glyph(Level { muted: true, ..loud }), "\u{E74F}");
        assert_eq!(volume_glyph(Level::default()), "\u{E74F}");
    }
}
