//! Pencere düzenleri: açık pencerelerin yerini adıyla saklar, tek tıkla geri
//! getirir. Kapanmış programları da açıp yerine koyar. Düzen, ekran bölünüp
//! bölmelere uygulama seçilerek de kurulabilir.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use slint::{Timer, TimerMode};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::lang::tr;
use crate::cards::{line, list};
use crate::geometry::Rect;
use crate::store::{Store, drop_row};
use crate::widgets::{Card, Kind};
use crate::{App, CardState, Line, SceneItem, SlotItem, apps, popup, search, with_app};

const MOST: usize = 20;
/// Açılan programın penceresi en çok bu kadar beklenir.
const PATIENCE: Duration = Duration::from_secs(40);
/// Yeni pencere önce kendi hatırladığı yere gider; ondan sonra taşınır.
const SETTLE: Duration = Duration::from_millis(700);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum State {
    Normal,
    Maximized,
    Minimized,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Spot {
    program: String,
    title: String,
    state: State,
    /// Görev çubuğu alanı çıkarılmış ekran ölçüleri: sol, üst, sağ, alt.
    #[serde(default)]
    place: [i32; 4],
    /// Bölmeyle kurulan düzende ekranın payı: sol, üst, en, boy. Her ekranda
    /// oranını korur; yeri açılırken hesaplanır.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    part: Option<[f32; 4]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Scene {
    name: String,
    /// En üstteki pencere önce.
    windows: Vec<Spot>,
    /// Düzende olmayan pencereler küçültülür.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    alone: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    scenes: Vec<Scene>,
}

pub struct Scenes {
    store: Store<Book>,
    /// Programı açılmakta olan yerler.
    waiting: RefCell<Vec<Spot>>,
    until: Cell<Option<Instant>>,
    /// Penceresi açılmış, taşınmayı bekleyenler.
    settling: RefCell<Vec<(HWND, Spot)>>,
    timer: Timer,
    /// Yeni açılanların ikinci yerleşmesi; başka düzene geçilince iptal olur.
    again: Timer,
    /// Kurulmakta olan düzen.
    draft: RefCell<Option<Draft>>,
    /// Programların ekranda yazan adı; dosyadan okunduğu için bir kez sorulur.
    labels: RefCell<HashMap<String, String>>,
}

/// Ekranın hazır bölünüşleri: sol, üst, en, boy.
const SHAPES: [&[[f32; 4]]; 7] = [
    &[[0.0, 0.0, 0.5, 1.0], [0.5, 0.0, 0.5, 1.0]],
    &[[0.0, 0.0, 0.66, 1.0], [0.66, 0.0, 0.34, 1.0]],
    &[[0.0, 0.0, 0.6, 1.0], [0.6, 0.0, 0.4, 0.5], [0.6, 0.5, 0.4, 0.5]],
    &[[0.0, 0.0, 0.25, 1.0], [0.25, 0.0, 0.5, 1.0], [0.75, 0.0, 0.25, 1.0]],
    &[[0.0, 0.0, 0.5, 0.5], [0.5, 0.0, 0.5, 0.5], [0.0, 0.5, 0.5, 0.5], [0.5, 0.5, 0.5, 0.5]],
    &[[0.0, 0.0, 1.0, 0.65], [0.0, 0.65, 0.5, 0.35], [0.5, 0.65, 0.5, 0.35]],
    &[[0.0, 0.0, 1.0, 1.0]],
];

/// Kartın düğme sıraları.
pub const SHAPE: usize = 10;
pub const SLOT: usize = 30;
pub const CLEAR: usize = 40;
pub const REMOVE: usize = 100;
pub const EDIT: usize = 200;
pub const CHOOSE: usize = 500;

#[derive(Clone, Default)]
struct Draft {
    name: String,
    shape: usize,
    /// Bölmelere seçilen programlar.
    slots: Vec<Option<String>>,
    active: usize,
    alone: bool,
    search: String,
    /// Aranınca bulunan ya da açık olan programlar: ad ve program.
    choices: Vec<(String, String)>,
}

/// Her yere bir pencere: önce başlığı da aynı olan, sonra aynı programın kalanı.
fn assign(spots: &[Spot], open: &[(String, String)]) -> Vec<Option<usize>> {
    let mut found = vec![None; spots.len()];
    for by_title in [true, false] {
        for (i, spot) in spots.iter().enumerate() {
            if found[i].is_none() {
                let free = |at: &usize| !found.contains(&Some(*at));
                let fits = |at: &usize| apps::same(&open[*at].0, &spot.program) && (!by_title || open[*at].1 == spot.title);
                let at = (0..open.len()).filter(free).find(fits);
                found[i] = at;
            }
        }
    }
    found
}

/// `SetWindowPlacement`, ekranın tamamına değil çalışma alanına göre ölçer.
fn work_offset(rect: &RECT) -> POINT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromRect(rect, MONITOR_DEFAULTTONEAREST), &mut info);
    }
    POINT { x: info.rcWork.left - info.rcMonitor.left, y: info.rcWork.top - info.rcMonitor.top }
}

fn spot(hwnd: HWND, program: String, title: String) -> Option<Spot> {
    let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe {
        GetWindowPlacement(hwnd, &mut placement).ok()?;
        let mut rect = placement.rcNormalPosition;
        let state = if IsIconic(hwnd).as_bool() {
            State::Minimized
        } else if IsZoomed(hwnd).as_bool() {
            State::Maximized
        } else {
            // Kenara yaslanmış pencerenin asıl yeri kayıtlı yerinden farklıdır.
            GetWindowRect(hwnd, &mut rect).ok()?;
            let by = work_offset(&rect);
            rect = RECT { left: rect.left - by.x, top: rect.top - by.y, right: rect.right - by.x, bottom: rect.bottom - by.y };
            State::Normal
        };
        Some(Spot { program, title, state, place: [rect.left, rect.top, rect.right, rect.bottom], part: None })
    }
}

/// Pencerenin görünmeyen kenarı: sol, üst, sağ, alt. Yan yana duran pencerelerin
/// arasında boşluk kalmasın diye yer bununla genişletilir.
fn rim(hwnd: HWND) -> [i32; 4] {
    let (mut whole, mut seen) = (RECT::default(), RECT::default());
    let read = unsafe {
        !IsIconic(hwnd).as_bool()
            && !IsZoomed(hwnd).as_bool()
            && GetWindowRect(hwnd, &mut whole).is_ok()
            && DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut seen).cast(), size_of::<RECT>() as u32).is_ok()
    };
    let rim = [seen.left - whole.left, seen.top - whole.top, whole.right - seen.right, whole.bottom - seen.bottom];
    if read && rim.iter().all(|side| (0..=24).contains(side)) { rim } else { [0; 4] }
}

/// Ekran payının, `work` içindeki yeri; Windows'un istediği ölçüyle.
fn share([x, y, width, height]: [f32; 4], area: Rect, work: Rect) -> [i32; 4] {
    let (w, h) = ((work.right - work.left) as f32, (work.bottom - work.top) as f32);
    let at = |from: i32, part: f32, size: f32| from + (part * size).round() as i32;
    [at(area.left, x, w), at(area.top, y, h), at(area.left, x + width, w), at(area.top, y + height, h)]
}

fn put(hwnd: HWND, spot: &Spot) {
    let [mut left, mut top, mut right, mut bottom] = spot.place;
    if spot.part.is_some() {
        let rim = rim(hwnd);
        (left, top, right, bottom) = (left - rim[0], top - rim[1], right + rim[2], bottom + rim[3]);
    }
    let set = |show: SHOW_WINDOW_CMD| {
        let placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            // Cevap vermeyen pencere bizi bekletmesin.
            flags: WPF_ASYNCWINDOWPLACEMENT,
            showCmd: show.0 as u32,
            rcNormalPosition: RECT { left, top, right, bottom },
            ..Default::default()
        };
        // Yönetici olarak açılmış pencere taşınamaz, yerinde kalır.
        let _ = unsafe { SetWindowPlacement(hwnd, &placement) };
    };
    match spot.state {
        State::Normal => set(SW_SHOWNOACTIVATE),
        // Tam ekran pencere önce doğru ekrana taşınır.
        State::Maximized => {
            set(SW_SHOWNOACTIVATE);
            set(SW_SHOWMAXIMIZED);
        }
        State::Minimized => set(SW_SHOWMINNOACTIVE),
    }
}

/// Pencereyi `screen` ekranına, `corner`ın boyuna göre verdiği köşeye taşır.
/// Başka ekrana taşınan tam boy pencere orada da tam boy kalır.
pub fn carry(hwnd: HWND, screen: &crate::monitors::Monitor, corner: impl Fn((i32, i32)) -> (i32, i32)) -> bool {
    let from = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let Some(mut spot) = spot(hwnd, String::new(), String::new()) else { return false };
    let to = unsafe { MonitorFromRect(&to_win(screen.area), MONITOR_DEFAULTTONEAREST) };
    if spot.state != State::Maximized || from == to {
        spot.state = State::Normal;
    }
    let [left, top, right, bottom] = spot.place;
    let (width, height) = (right - left, bottom - top);
    let (x, y) = corner((width, height));
    // Windows bu yeri ekranın boş alanına göre ister.
    let by = POINT { x: screen.work.left - screen.area.left, y: screen.work.top - screen.area.top };
    spot.place = [x - by.x, y - by.y, x - by.x + width, y - by.y + height];
    put(hwnd, &spot);
    true
}

fn to_win(r: crate::geometry::Rect) -> RECT {
    RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

impl Scenes {
    pub fn new(dir: &Path) -> Self {
        Self {
            store: Store::new(dir, "windows.toml", "pencere düzenleri"),
            waiting: RefCell::default(),
            until: Cell::default(),
            settling: RefCell::default(),
            timer: Timer::default(),
            again: Timer::default(),
            draft: RefCell::default(),
            labels: RefCell::default(),
        }
    }

    pub fn reload(&self) -> bool {
        self.store.reload()
    }

    pub fn names(&self) -> Vec<(String, usize)> {
        self.store.get().scenes.iter().map(|s| (s.name.clone(), s.windows.len())).collect()
    }

    /// Aynı adla kaydedilen, eskisinin yerine geçer.
    pub fn save(&self, app: &App, name: &str) {
        let name = name.trim();
        let windows: Vec<Spot> = open(app).into_iter().filter_map(|(hwnd, program, title)| spot(hwnd, program, title)).collect();
        if name.is_empty() || windows.is_empty() {
            return;
        }
        self.keep(app, Scene { name: name.into(), windows, alone: false });
    }

    fn keep(&self, app: &App, scene: Scene) {
        let saved = self.store.change(|book| {
            match book.scenes.iter().position(|s| s.name == scene.name) {
                Some(at) => book.scenes[at] = scene,
                None if book.scenes.len() < MOST => book.scenes.push(scene),
                None => return false,
            }
            true
        });
        if !saved {
            crate::cards::tell(app, tr("Düzen kaydedilemedi"), trf!("En çok {} düzen olabilir", MOST));
        }
        app.cards.refresh_only(app, &[Card::Scenes]);
    }

    pub fn remove(&self, app: &App, row: usize) {
        self.store.change(|book| drop_row(&mut book.scenes, row));
        app.cards.refresh_only(app, &[Card::Scenes]);
    }

    pub fn apply(&self, app: &App, row: usize) {
        let Some(mut scene) = self.store.get().scenes.get(row).cloned() else { return };
        if let Some(screen) = app.here().monitor() {
            for spot in &mut scene.windows {
                if let Some(part) = spot.part {
                    spot.place = share(part, screen.area, screen.work);
                }
            }
        }
        app.close_popups();
        // Yarım kalmış önceki düzen bunun pencerelerini oynatmasın.
        self.timer.stop();
        self.again.stop();
        self.settling.take();
        let open = open(app);
        let known: Vec<(String, String)> = open.iter().map(|(_, program, title)| (program.clone(), title.clone())).collect();
        let found = assign(&scene.windows, &known);
        let mut missing: Vec<Spot> = Vec::new();
        // En üstteki en son öne gelir.
        for (spot, at) in scene.windows.iter().zip(&found).rev() {
            let Some(at) = at else {
                missing.push(spot.clone());
                continue;
            };
            let hwnd = open[*at].0;
            put(hwnd, spot);
            if spot.state != State::Minimized {
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
                let _ = unsafe { SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, flags) };
            }
        }
        if let Some(at) = scene.windows.iter().zip(&found).find_map(|(spot, at)| at.filter(|_| spot.state != State::Minimized)) {
            popup::focus(open[at].0);
        }
        if scene.alone {
            for (_, (hwnd, ..)) in open.iter().enumerate().filter(|(i, _)| !found.contains(&Some(*i))) {
                let _ = unsafe { ShowWindowAsync(*hwnd, SW_SHOWMINNOACTIVE) };
            }
        }
        // Küçük ya da tam boy duran pencerenin kenarı ancak açılınca ölçülür.
        let tiled = scene.windows.iter().zip(&found).filter(|(spot, _)| spot.part.is_some()).filter_map(|(spot, at)| Some((open[(*at)?].0, spot.clone())));
        self.settling.replace(tiled.collect());
        self.settle();
        // Aynı programın iki penceresi kapalıysa program bir kez açılır.
        let mut started: Vec<&str> = Vec::new();
        for spot in &missing {
            if !started.iter().any(|p| apps::same(p, &spot.program)) {
                started.push(&spot.program);
                search::open(&apps::newest(&spot.program), false);
            }
        }
        self.until.set((!missing.is_empty()).then(|| Instant::now() + PATIENCE));
        self.waiting.replace(missing);
        app.tiles.done(Kind::Scenes, if self.until.get().is_some() { tr("Açılıyor") } else { tr("Yerleşti") });
    }

    /// Beklenen programlardan birinin penceresi açılmış olabilir.
    pub fn opened(&self, app: &App, fresh: &[HWND]) {
        let Some(until) = self.until.get() else { return };
        if Instant::now() > until {
            self.until.set(None);
            self.waiting.take();
            return;
        }
        let mut waiting = self.waiting.borrow_mut();
        for hwnd in fresh {
            let Some(program) = app.apps.program_of(*hwnd) else { continue };
            let title = app.apps.title_of(*hwnd).unwrap_or_default();
            let fits = |spot: &Spot| apps::same(&spot.program, &program);
            let at = waiting.iter().position(|s| fits(s) && s.title == title.as_str()).or_else(|| waiting.iter().position(fits));
            if let Some(at) = at {
                self.settling.borrow_mut().push((*hwnd, waiting.remove(at)));
                self.settle();
            }
        }
        if waiting.is_empty() {
            self.until.set(None);
        }
    }

    fn settle(&self) {
        if self.settling.borrow().is_empty() {
            return;
        }
        self.timer.start(TimerMode::SingleShot, SETTLE, || {
            with_app(|app| {
                let settling = app.scenes.settling.take();
                settling.iter().for_each(|(hwnd, spot)| put(*hwnd, spot));
                // Yeni açılan pencere kenarını ilk yerleşmeden sonra gösterir.
                if settling.iter().any(|(_, spot)| spot.part.is_some()) {
                    app.scenes.again.start(TimerMode::SingleShot, SETTLE / 2, move || settling.iter().filter(|(_, spot)| spot.part.is_some()).for_each(|(hwnd, spot)| put(*hwnd, spot)));
                }
            });
        });
    }

    /// Kart kapanınca yarım kalan düzen unutulur.
    pub fn leave(&self) {
        self.draft.take();
    }

    /// Kartın düğmeleri; sıraları yukarıdaki sayılar.
    pub fn act(&self, app: &App, which: usize) {
        match which {
            0 => {
                self.draft.replace(Some(Draft { slots: vec![None; SHAPES[0].len()], alone: true, ..Default::default() }));
            }
            1 => self.leave(),
            CHOOSE.. => self.change(|d| {
                if let (Some((_, program)), Some(slot)) = (d.choices.get(which - CHOOSE).cloned(), d.slots.get_mut(d.active)) {
                    *slot = Some(program);
                    // Sıradaki boş bölmeye geçilir.
                    if let Some(next) = d.slots.iter().position(Option::is_none) {
                        d.active = next;
                    }
                }
            }),
            EDIT.. => {
                let scene = self.store.get().scenes.get(which - EDIT).cloned();
                let parts: Vec<[f32; 4]> = scene.iter().flat_map(|s| &s.windows).filter_map(|w| w.part).collect();
                let shape = SHAPES.iter().position(|shape| parts.iter().all(|p| shape.contains(p))).filter(|_| !parts.is_empty());
                if let (Some(scene), Some(shape)) = (scene, shape) {
                    let slots = SHAPES[shape].iter().map(|part| scene.windows.iter().find(|w| w.part == Some(*part)).map(|w| w.program.clone())).collect();
                    self.draft.replace(Some(Draft { name: scene.name, shape, slots, alone: scene.alone, ..Default::default() }));
                }
            }
            REMOVE.. => return self.remove(app, which - REMOVE),
            CLEAR.. => self.change(|d| {
                d.active = which - CLEAR;
                if let Some(slot) = d.slots.get_mut(which - CLEAR) {
                    *slot = None;
                }
            }),
            SLOT.. => self.change(|d| d.active = which - SLOT),
            SHAPE.. => self.change(|d| {
                d.shape = (which - SHAPE).min(SHAPES.len() - 1);
                // Seçilen uygulamalar yeni bölmelere sırayla geçer.
                let mut chosen: Vec<_> = d.slots.drain(..).flatten().map(Some).collect();
                chosen.resize(SHAPES[d.shape].len(), None);
                d.slots = chosen;
                d.active = d.slots.iter().position(Option::is_none).unwrap_or(0);
            }),
            _ => self.change(|d| d.alone = !d.alone),
        }
        self.look(app);
    }

    fn change(&self, change: impl FnOnce(&mut Draft)) {
        if let Some(draft) = self.draft.borrow_mut().as_mut() {
            change(draft);
        }
    }

    pub fn search(&self, app: &App, text: &str) {
        self.change(|d| d.search = text.into());
        self.look(app);
    }

    /// Karttaki yazı alanı: kurulan düzeni ya da pencerelerin o anki yerini saklar.
    pub fn name(&self, app: &App, name: &str) {
        let Some(draft) = self.draft.borrow().clone() else { return self.save(app, name) };
        let name = name.trim();
        let windows: Vec<Spot> = SHAPES[draft.shape]
            .iter()
            .zip(&draft.slots)
            .filter_map(|(part, program)| Some(Spot { program: program.clone()?, title: String::new(), state: State::Normal, place: [0; 4], part: Some(*part) }))
            .collect();
        if name.is_empty() || windows.is_empty() {
            return;
        }
        // Adı değiştirilen düzenin eskisi kalmasın.
        if !draft.name.is_empty() && draft.name != name {
            self.store.change(|book| book.scenes.retain(|s| s.name != draft.name));
        }
        self.leave();
        self.keep(app, Scene { name: name.into(), windows, alone: draft.alone });
    }

    /// Seçilebilecek programlar: yazılmamışsa açık olanlar ve sık açılanlar.
    fn look(&self, app: &App) {
        let Some(search) = self.draft.borrow().as_ref().map(|d| d.search.clone()) else { return };
        let search = crate::matching::fold(search.trim());
        let mut choices: Vec<(String, String)> = Vec::new();
        for (_, program, _) in open(app) {
            let name = self.label(&program);
            if !choices.iter().any(|(_, p)| apps::same(p, &program)) && (search.is_empty() || crate::matching::score(&search, &crate::matching::fold(&name)).is_some()) {
                choices.push((name, program));
            }
        }
        let known = if search.is_empty() { app.search.favorites(24) } else { app.search.find_programs(&search, 24) };
        for (name, id) in known {
            let program = crate::catalog::program_of(&id);
            if !choices.iter().any(|(_, p)| apps::same(p, &program)) {
                self.labels.borrow_mut().insert(program.clone(), name.clone());
                choices.push((name, program));
            }
        }
        self.change(|d| d.choices = choices);
    }

    fn label(&self, program: &str) -> String {
        if let Some(name) = self.labels.borrow().get(program) {
            return name.clone();
        }
        let name = if program.starts_with("shell:") { crate::catalog::display_name(program).unwrap_or_default() } else { crate::gauges::program_name(program) };
        self.labels.borrow_mut().insert(program.to_owned(), name.clone());
        name
    }

    /// Kartın çizimleri: saklanan düzenler ve kurulmakta olan.
    pub fn draw(&self, app: &App) {
        let scenes = self
            .store
            .get()
            .scenes
            .iter()
            .map(|scene| {
                let screens = bounds(&scene.windows);
                let slots = scene.windows.iter().rev().filter(|w| w.state != State::Minimized || w.part.is_some());
                SceneItem {
                    name: scene.name.as_str().into(),
                    detail: trf!("{} pencere", scene.windows.len()).into(),
                    editable: scene.windows.iter().all(|w| w.part.is_some()),
                    slots: list(slots.map(|w| slot(app, w.part.unwrap_or_else(|| relative(w, screens)), Some(&w.program), String::new())).collect()),
                }
            })
            .collect();
        let draft = self.draft.borrow().clone();
        let shapes = SHAPES.iter().map(|shape| SceneItem { slots: list(shape.iter().map(|part| slot(app, *part, None, String::new())).collect()), ..Default::default() }).collect();
        app.island.show_scenes(|data| {
            data.set_scenes(crate::cards::list(scenes));
            data.set_scene_draft(draft.is_some());
            if let Some(d) = draft {
                data.set_scene_name(d.name.as_str().into());
                data.set_scene_shapes(crate::cards::list(shapes));
                data.set_scene_shape(d.shape as i32);
                data.set_scene_active(d.active as i32);
                data.set_scene_alone(d.alone);
                let slots = SHAPES[d.shape].iter().zip(&d.slots).map(|(part, program)| slot(app, *part, program.as_deref(), program.as_deref().map(|p| self.label(p)).unwrap_or_default()));
                data.set_scene_slots(list(slots.collect()));
                let choices = d.choices.iter().map(|(name, program)| Line { icon: app.cards.icon(program), on: d.slots.iter().flatten().any(|p| apps::same(p, program)), ..line("", name.as_str()) });
                data.set_scene_choices(crate::cards::keep(&data.get_scene_choices(), list(choices.collect())));
            }
        });
    }

    pub fn card(&self) -> (CardState, Vec<Line>) {
        let state = CardState {
            note: tr("Ders, oyun, iş: her biri için uygulamalarını ekranda yerlerine koy. Tek tıkla açılıp dizilirler.").into(),
            value: -1.0,
            ..Default::default()
        };
        // Düzenlerin kendisi `look` ile gider.
        (state, Vec::new())
    }
}

fn slot(app: &App, [x, y, width, height]: [f32; 4], program: Option<&str>, name: String) -> SlotItem {
    SlotItem { x, y, width, height, filled: program.is_some(), icon: program.map(|p| app.cards.icon(p)).unwrap_or_default(), name: name.into() }
}

/// Düzendeki pencerelerin durduğu ekranların bütünü.
fn bounds(windows: &[Spot]) -> RECT {
    let screens = windows.iter().filter(|w| w.part.is_none()).map(|w| {
        let [left, top, right, bottom] = w.place;
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = unsafe { GetMonitorInfoW(MonitorFromRect(&RECT { left, top, right, bottom }, MONITOR_DEFAULTTONEAREST), &mut info) };
        info.rcMonitor
    });
    screens
        .reduce(|a, b| RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) })
        .unwrap_or_default()
}

/// Saklanan yerin, ekranların bütünündeki payı.
fn relative(spot: &Spot, all: RECT) -> [f32; 4] {
    if spot.state == State::Maximized && all.right - all.left > 0 {
        return relative(&Spot { state: State::Normal, place: { let r = bounds(std::slice::from_ref(spot)); [r.left, r.top, r.right, r.bottom] }, ..spot.clone() }, all);
    }
    let (w, h) = ((all.right - all.left).max(1) as f32, (all.bottom - all.top).max(1) as f32);
    let x = |v: i32| ((v - all.left) as f32 / w).clamp(0.0, 1.0);
    let y = |v: i32| ((v - all.top) as f32 / h).clamp(0.0, 1.0);
    let [left, top, right, bottom] = spot.place;
    [x(left), y(top), x(right) - x(left), y(bottom) - y(top)]
}

/// Açık pencereler, en üstteki önce.
fn open(app: &App) -> Vec<(HWND, String, String)> {
    apps::by_recency()
        .into_iter()
        .filter_map(|hwnd| {
            let program = app.apps.program_of(hwnd).filter(|p| !p.is_empty())?;
            Some((hwnd, program, app.apps.title_of(hwnd)?.into()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(program: &str, title: &str) -> Spot {
        Spot { program: program.into(), title: title.into(), state: State::Normal, place: [1, 2, 3, 4], part: None }
    }

    #[test]
    fn windows_find_their_own_place_first() {
        let spots = [at("a.exe", "bir"), at("a.exe", "iki"), at("b.exe", "x"), at("a.exe", "üç")];
        let open = [("b.exe", "başka"), ("A.EXE", "iki"), ("a.exe", "yeni")].map(|(p, t)| (p.to_owned(), t.to_owned()));
        assert_eq!(assign(&spots, &open), [Some(2), Some(1), Some(0), None]);
        assert_eq!(assign(&spots, &[]), [None; 4]);
    }

    #[test]
    fn parts_cover_the_screen_without_gaps() {
        // İkinci ekran, üstünde 40 noktalık bir çubuk var.
        let area = Rect { left: 1920, top: 0, right: 3840, bottom: 1080 };
        let work = Rect { left: 1920, top: 40, right: 3840, bottom: 1080 };
        for shape in SHAPES {
            assert!((shape.iter().map(|p| p[2] * p[3]).sum::<f32>() - 1.0).abs() < 0.001);
            let places: Vec<_> = shape.iter().map(|p| share(*p, area, work)).collect();
            assert_eq!(places.iter().map(|p| (p[2] - p[0]) * (p[3] - p[1])).sum::<i32>(), 1920 * 1040);
            assert!(places.iter().all(|p| p[0] >= 1920 && p[2] <= 3840 && p[1] >= 0 && p[3] <= 1040));
        }
        // Eski dosyalar da okunur.
        let old = "[[scenes]]\nname = \"a\"\n[[scenes.windows]]\nprogram = \"x\"\ntitle = \"\"\nstate = \"normal\"\nplace = [1, 2, 3, 4]\n";
        assert_eq!(toml::from_str::<Book>(old).unwrap().scenes[0].windows, [at("x", "")]);
    }

    #[test]
    fn scenes_survive_the_file() {
        let book = Book { scenes: vec![Scene { name: "İş".into(), windows: vec![at("C:\\a.exe", "\"b\""), Spot { part: Some([0.0, 0.0, 0.66, 1.0]), ..at("c", "") }], alone: true }] };
        assert_eq!(toml::from_str::<Book>(&toml::to_string(&book).unwrap()).unwrap(), book);
    }
}
