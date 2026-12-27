//! Alt+Tab ekranı. Tuşlar `keys` modülünden gelir, canlı pencere görüntülerini
//! Windows'un pencere yöneticisi (DWM) çizer.

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::lang::tr;
use crate::keys::Action;
use crate::matching::{fold, score};
use crate::{App, SwitchItem, Switcher, apps, popup, with_app};

/// Hızlı Alt+Tab'da ekran hiç görünmeden önceki pencereye geçilir.
const SHOW_DELAY: Duration = Duration::from_millis(35);
/// Yazılana uyan pencere yoksa önerilen kurulu uygulama sayısı.
const PROGRAMS: usize = 4;
/// Aranırken üstte yazıya ayrılan yer.
const SEARCH: f32 = 44.0;

const PAD: f32 = 26.0;
const MIN_WIDTH: f32 = 420.0;
const GAP: f32 = 22.0;
/// Görüntünün altında isme ayrılan yer.
const NAME: f32 = 44.0;
/// Öndeki pencerenin boyu; pencere çoğaldıkça küçülür.
const HEIGHTS: [f32; 4] = [360.0, 320.0, 285.0, 250.0];
/// Yanındakiler ve daha arkadakiler, öndekine göre.
const NEAR: f32 = 0.6;
const FAR: f32 = 0.46;
const GLIDE: Duration = Duration::from_millis(190);

/// Barın üstündeki önizleme kartında görüntünün çevresi: yanlar ve alt 10, üstte başlık 38.
pub const SIDE: f32 = 10.0;
pub const HEADER: f32 = 38.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Sahnedeki pencere: görüntüsünün yeri ve ne kadar göründüğü.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    shown: f32,
}

impl Spot {
    fn toward(self, to: Spot, t: f32) -> Spot {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Spot { x: mix(self.x, to.x), y: mix(self.y, to.y), width: mix(self.width, to.width), height: mix(self.height, to.height), shown: mix(self.shown, to.shown) }
    }
}

/// Seçilince öne gelecek pencere ya da açılacak uygulama.
#[derive(Clone, Debug, PartialEq)]
enum Target {
    Window(HWND),
    Program { id: String, name: String },
}

/// Bir pencerenin canlı görüntüsü. Bırakılınca kaldırılır.
pub struct Thumbnail {
    id: isize,
    pub width: f32,
    pub height: f32,
}

impl Drop for Thumbnail {
    fn drop(&mut self) {
        let _ = unsafe { DwmUnregisterThumbnail(self.id) };
    }
}

pub struct WindowSwitcher {
    ui: Switcher,
    hwnd: HWND,
    /// Bütün pencereler, en son kullanılan önce.
    all: RefCell<Vec<HWND>>,
    /// Ekranda görünenler.
    targets: RefCell<Vec<Target>>,
    query: RefCell<String>,
    thumbnails: RefCell<Vec<Option<Thumbnail>>>,
    ratios: RefCell<Vec<f32>>,
    /// Tahtanın eni, öndeki pencerenin boyu ve üstte aramaya ayrılan yer.
    frame: Cell<(f32, f32, f32)>,
    scale: Cell<f32>,
    /// Ekrandaki yerler; seçim değişince `from`'dan `to`'ya kayar.
    spots: RefCell<Vec<Spot>>,
    from: RefCell<Vec<Spot>>,
    to: RefCell<Vec<Spot>>,
    since: Cell<Option<Instant>>,
    glide: Timer,
    items: Rc<VecModel<SwitchItem>>,
    selected: Cell<usize>,
    show_timer: Timer,
    /// Alt basılı ve pencere seçiliyor.
    active: Cell<bool>,
    /// Klavye, geçiş açılmadan önce bu penceredeydi (yalnızca fareyle açılınca).
    before: Cell<Option<HWND>>,
}

impl WindowSwitcher {
    pub async fn new() -> Result<Self, Box<dyn Error>> {
        let ui = Switcher::new()?;
        let hwnd = popup::hwnd(ui.window()).await?;
        popup::prepare(hwnd, false);
        crate::glass::watch(hwnd, &ui);
        popup::on_leave(hwnd, || {
            with_app(|app| app.switcher.dismiss(false));
        });
        let switcher = Self {
            ui,
            hwnd,
            all: RefCell::default(),
            targets: RefCell::default(),
            query: RefCell::default(),
            thumbnails: RefCell::default(),
            ratios: RefCell::default(),
            frame: Cell::default(),
            scale: Cell::new(1.0),
            spots: RefCell::default(),
            from: RefCell::default(),
            to: RefCell::default(),
            since: Cell::default(),
            glide: Timer::default(),
            items: Rc::default(),
            selected: Cell::default(),
            show_timer: Timer::default(),
            active: Cell::default(),
            before: Cell::default(),
        };
        switcher.ui.set_items(ModelRc::from(switcher.items.clone()));
        switcher.ui.on_chosen(|i| {
            with_app(|app| {
                app.switcher.select(i as usize);
                app.switcher.finish(app, true);
            });
        });
        // Kart kendi tıklamasının içindeyken silinmesin.
        switcher.ui.on_closed(|i| {
            crate::on_app(move |app| {
                app.switcher.select(i as usize);
                app.switcher.close_selected(app);
            });
        });
        Ok(switcher)
    }

    pub fn ui(&self) -> &Switcher {
        &self.ui
    }

    pub fn key(&self, app: &App, action: Action) {
        if !self.active.get() {
            if matches!(action, Action::Next | Action::Previous) {
                self.start(app, action);
            }
            return;
        }
        let count = self.targets.borrow().len();
        let selected = self.selected.get();
        match action {
            Action::Next | Action::Down if count > 0 => self.select((selected + 1) % count),
            Action::Previous | Action::Up if count > 0 => self.select((selected + count - 1) % count),
            Action::Close => self.close_selected(app),
            // Esc önce yazıyı siler, yazı yoksa vazgeçer.
            Action::Cancel if !self.query.borrow().is_empty() && self.before.get().is_none() => self.search(app, String::new()),
            Action::Cancel | Action::Lost => self.finish(app, false),
            Action::Done => self.finish(app, true),
            Action::Type(key, scan) => {
                if let Some(letter) = crate::keys::letter(key, scan) {
                    self.typed(app, letter);
                }
            }
            Action::Erase => {
                let mut query = self.query.borrow().clone();
                query.pop();
                self.search(app, query);
            }
            _ => {}
        }
    }

    /// Aranan uygulamanın simgesi okundu.
    pub fn icons_changed(&self, app: &App) {
        for (row, target) in self.targets.borrow().iter().enumerate() {
            if let (Target::Program { id, .. }, Some(item)) = (target, self.items.row_data(row)) {
                self.items.set_row_data(row, SwitchItem { icon: crate::icon::fit(&app.search.icon(id), crate::icon::APP), ..item });
            }
        }
    }

    fn typed(&self, app: &App, letter: char) {
        let empty = self.query.borrow().is_empty();
        // Yazı yokken rakam, o sıradaki pencereye hemen geçer.
        if let Some(digit) = letter.to_digit(10).filter(|d| empty && *d > 0) {
            if self.ui.window().is_visible() && (digit as usize) <= self.targets.borrow().len() {
                self.select(digit as usize - 1);
                self.finish(app, true);
            }
            return;
        }
        let query = format!("{}{letter}", self.query.borrow());
        self.search(app, query);
    }

    /// Yazılana uyan pencereleri, hiçbiri uymuyorsa kurulu uygulamaları gösterir.
    fn search(&self, app: &App, query: String) {
        let folded = fold(query.trim());
        let all = self.all.borrow().clone();
        let targets: Vec<Target> = if folded.is_empty() {
            all.into_iter().map(Target::Window).collect()
        } else {
            let mut ranked: Vec<(u32, HWND)> = all
                .into_iter()
                .filter_map(|hwnd| {
                    let title = fold(&app.apps.describe(hwnd).0);
                    let program = app.apps.program_of(hwnd).map(|p| fold(p.rsplit('\\').next().unwrap_or(&p))).unwrap_or_default();
                    let points = score(&folded, &title).into_iter().chain(score(&folded, &program)).max()?;
                    Some((points, hwnd))
                })
                .collect();
            // Eşit puanda en son kullanılan önce kalır.
            ranked.sort_by_key(|(points, _)| std::cmp::Reverse(*points));
            let windows: Vec<Target> = ranked.into_iter().map(|(_, hwnd)| Target::Window(hwnd)).collect();
            if windows.is_empty() {
                app.search.find_programs(&folded, PROGRAMS).into_iter().map(|(name, id)| Target::Program { id, name }).collect()
            } else {
                windows
            }
        };
        self.query.replace(query);
        self.targets.replace(targets);
        self.selected.set(0);
        self.show_timer.stop();
        self.show(app);
    }

    fn start(&self, app: &App, action: Action) {
        let windows = apps::by_recency();
        if windows.is_empty() {
            return;
        }
        app.close_popups();
        // Listenin başı öndeki pencere; önde kimse yoksa ilk pencere seçilir.
        let first = if windows[0] == apps::foreground() { 1 % windows.len() } else { 0 };
        self.selected.set(if action == Action::Previous { windows.len() - 1 } else { first });
        self.targets.replace(windows.iter().copied().map(Target::Window).collect());
        self.all.replace(windows);
        self.query.borrow_mut().clear();
        self.active.set(true);
        self.show_timer.start(TimerMode::SingleShot, SHOW_DELAY, || {
            with_app(|app| app.switcher.show(app));
        });
    }

    /// Fareyle açılır ve bir pencere seçilene kadar durur.
    pub fn open_sticky(&self, app: &App) {
        if self.active.get() {
            return;
        }
        self.start(app, Action::Next);
        if self.active.get() {
            self.show_timer.stop();
            self.show(app);
            self.before.set(Some(popup::take_keyboard(self.hwnd)));
            crate::keys::hold(true);
        }
    }

    /// Fareyle mi açıldı?
    pub fn is_sticky(&self) -> bool {
        self.before.get().is_some()
    }

    /// Kullanıcı başka yere tıkladı ya da başka bir şey açtı.
    pub fn dismiss(&self, give_back: bool) {
        if let Some(before) = self.before.take() {
            if give_back {
                popup::return_keyboard(self.hwnd, before);
            }
            self.end();
        }
    }

    fn select(&self, index: usize) {
        if index >= self.targets.borrow().len() {
            return;
        }
        self.selected.set(index);
        self.ui.set_selected(index as i32);
        // Ekran daha açılmadıysa yerler açılırken hesaplanır.
        if self.spots.borrow().is_empty() {
            return;
        }
        self.from.replace(self.spots.borrow().clone());
        self.to.replace(self.arranged());
        self.since.set(Some(Instant::now()));
        if !self.glide.running() {
            self.glide.start(TimerMode::Repeated, Duration::from_millis(12), || {
                with_app(|app| app.switcher.step());
            });
        }
    }

    fn arranged(&self) -> Vec<Spot> {
        let (board, height, top) = self.frame.get();
        stage(&self.ratios.borrow(), self.selected.get(), height, board, top)
    }

    /// Kaymanın bir adımı. Yerine varınca zamanlayıcı durur.
    fn step(&self) {
        let t = self.since.get().map_or(1.0, |at| (at.elapsed().as_secs_f32() / GLIDE.as_secs_f32()).min(1.0));
        let eased = 1.0 - (1.0 - t).powi(3);
        let spots: Vec<Spot> = self.from.borrow().iter().zip(self.to.borrow().iter()).map(|(a, b)| a.toward(*b, eased)).collect();
        if t >= 1.0 {
            self.glide.stop();
        }
        self.put(spots);
    }

    /// Kartları ve canlı görüntüleri verilen yerlere koyar.
    fn put(&self, spots: Vec<Spot>) {
        let scale = self.scale.get();
        for (i, (spot, preview)) in spots.iter().zip(self.thumbnails.borrow().iter()).enumerate() {
            if let Some(item) = self.items.row_data(i) {
                self.items.set_row_data(i, SwitchItem { x: spot.x, y: spot.y, width: spot.width, height: spot.height, shown: spot.shown, ..item });
            }
            if let Some(preview) = preview {
                preview.paint(spot.x, spot.y, spot.width, spot.height, spot.shown, scale);
            }
        }
        self.spots.replace(spots);
    }

    fn show(&self, app: &App) {
        let Some(screen) = app.here().monitor().map(|m| m.area) else { return };
        let scale = app.scale();
        let targets = self.targets.borrow().clone();
        let previews: Vec<Option<Thumbnail>> = targets
            .iter()
            .map(|target| match target {
                Target::Window(hwnd) => Thumbnail::of(self.hwnd, *hwnd, scale),
                Target::Program { .. } => None,
            })
            .collect();
        let ratios: Vec<f32> = targets
            .iter()
            .zip(&previews)
            .map(|(target, preview)| match (target, preview) {
                (_, Some(preview)) => limit(preview.width, preview.height),
                (Target::Window(hwnd), None) => ratio(*hwnd),
                (Target::Program { .. }, None) => 1.0,
            })
            .collect();
        let (width, height) = ((screen.right - screen.left) as f32 / scale, (screen.bottom - screen.top) as f32 / scale);
        let query = self.query.borrow().clone();
        let top = if query.is_empty() { 0.0 } else { SEARCH };
        let (board, tall) = measure(&ratios, width * 0.92, height * 0.8 - top - 2.0 * PAD - NAME);
        let total_height = if targets.is_empty() { top + PAD } else { top + 2.0 * PAD + tall + NAME };
        self.selected.set(self.selected.get().min(targets.len().saturating_sub(1)));

        let items: Vec<SwitchItem> = targets
            .iter()
            .zip(&previews)
            .map(|(target, preview)| {
                let (title, icon) = match target {
                    Target::Window(hwnd) => app.apps.describe(*hwnd),
                    Target::Program { id, name } => (name.as_str().into(), crate::icon::fit(&app.search.icon(id), crate::icon::APP)),
                };
                SwitchItem { icon, title, blank: preview.is_none(), closable: matches!(target, Target::Window(_)), ..Default::default() }
            })
            .collect();
        self.ui.set_query(query.as_str().into());
        self.ui.set_hint(
            match targets.first() {
                None => tr("Böyle bir pencere veya uygulama yok"),
                Some(Target::Program { .. }) => tr("Açık değil, bırakınca açılır"),
                Some(Target::Window(_)) => "",
            }
            .into(),
        );
        self.items.set_vec(items);
        self.ui.set_selected(self.selected.get() as i32);
        self.ui.set_board_width(board);
        self.ui.set_board_height(total_height);

        self.glide.stop();
        self.thumbnails.replace(previews);
        self.ratios.replace(ratios);
        self.frame.set((board, tall, top));
        self.scale.set(scale);
        self.put(self.arranged());

        let size = slint::LogicalSize::new(board, total_height);
        self.ui.window().set_size(size);
        let x = (screen.left + screen.right - (board * scale) as i32) / 2;
        let y = (screen.top + screen.bottom - (total_height * scale) as i32) / 2;
        popup::place(self.hwnd, x, y);
        if let Err(e) = self.ui.show() {
            crate::log(&format!("pencere geçişi açılamadı: {e}"));
        }
        popup::place(self.hwnd, x, y);
    }

    fn close_selected(&self, app: &App) {
        let index = self.selected.get();
        let Some(Target::Window(hwnd)) = self.targets.borrow().get(index).cloned() else { return };
        // Yönetici olarak açılmış pencereye mesaj gönderilemez, kartı yerinde kalır.
        if !apps::close(hwnd) {
            return;
        }
        self.targets.borrow_mut().remove(index);
        self.all.borrow_mut().retain(|h| *h != hwnd);
        if self.all.borrow().is_empty() {
            return self.finish(app, false);
        }
        self.selected.set(index.min(self.targets.borrow().len().saturating_sub(1)));
        self.show(app);
    }

    /// Ekranı kapatır, pencereye geçmez.
    fn end(&self) {
        self.active.set(false);
        self.show_timer.stop();
        self.glide.stop();
        self.thumbnails.take();
        self.spots.take();
        let _ = self.ui.hide();
        crate::keys::hold(false);
    }

    fn finish(&self, app: &App, switch: bool) {
        if !self.active.get() {
            return;
        }
        let before = self.before.take();
        let target = self.targets.borrow().get(self.selected.get()).cloned().filter(|_| switch);
        // Klavye, pencere daha öndeyken geri verilir.
        if let (None, Some(before)) = (&target, before) {
            popup::return_keyboard(self.hwnd, before);
        }
        self.end();
        match target {
            Some(Target::Window(hwnd)) => popup::focus(hwnd),
            Some(Target::Program { id, .. }) => app.search.start_program(&id),
            None => {}
        }
    }
}

impl Thumbnail {
    /// Simge durumundaki pencerenin de son görüntüsü alınabilir.
    pub fn of(board: HWND, source: HWND, scale: f32) -> Option<Self> {
        unsafe {
            let id = DwmRegisterThumbnail(board, source).ok()?;
            let mut preview = Self { id, width: 0.0, height: 0.0 };
            let size = DwmQueryThumbnailSourceSize(id).ok()?;
            (preview.width, preview.height) = (size.cx as f32, size.cy as f32);
            drawable(preview.width / scale, preview.height / scale, IsIconic(source).as_bool()).then_some(preview)
        }
    }

    /// Başlığı üstte olan kartın içine çizer.
    pub fn draw(&self, place: Place, scale: f32) {
        self.paint(place.x + SIDE, place.y + HEADER, place.width - 2.0 * SIDE, place.height - HEADER - SIDE, 1.0, scale);
    }

    /// Oranı bozmadan verilen yere sığdırır ve ortalar.
    fn paint(&self, left: f32, top: f32, width: f32, height: f32, shown: f32, scale: f32) {
        let fit = (width / self.width).min(height / self.height);
        let (w, h) = (self.width * fit, self.height * fit);
        let (x, y) = (left + (width - w) / 2.0, top + (height - h) / 2.0);
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
            rcDestination: RECT {
                left: (x * scale) as i32,
                top: (y * scale) as i32,
                right: ((x + w) * scale) as i32,
                bottom: ((y + h) * scale) as i32,
            },
            opacity: (shown.clamp(0.0, 1.0) * 255.0) as u8,
            fVisible: (shown > 0.02).into(),
            ..Default::default()
        };
        let _ = unsafe { DwmUpdateThumbnailProperties(self.id, &properties) };
    }
}

/// Küçültülmüş açılıp hiç gösterilmemiş pencere için Windows 200x108'lik boş
/// bir çerçeve verir; onun yerine simge çizilir.
fn drawable(width: f32, height: f32, minimized: bool) -> bool {
    width >= 1.0 && height >= 1.0 && !(minimized && width <= 202.0 && height <= 110.0)
}

/// Görüntüsü alınamayan pencerenin en-boy oranı.
fn ratio(hwnd: HWND) -> f32 {
    let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let mut rect = RECT::default();
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = GetWindowPlacement(hwnd, &mut placement);
            rect = placement.rcNormalPosition;
        } else {
            let _ = GetWindowRect(hwnd, &mut rect);
        }
    }
    let (width, height) = ((rect.right - rect.left).max(1) as f32, (rect.bottom - rect.top).max(1) as f32);
    limit(width, height)
}

/// Aşırı uzun ve geniş pencereler sınırlanır.
pub fn limit(width: f32, height: f32) -> f32 {
    (width / height).clamp(0.7, 2.2)
}

/// Seçilenden uzaklaştıkça küçülen boy.
fn size(distance: usize) -> f32 {
    match distance {
        0 => 1.0,
        1 => NEAR,
        _ => FAR,
    }
}

fn row_width(ratios: &[f32], selected: usize, height: f32) -> f32 {
    ratios.iter().enumerate().map(|(i, ratio)| ratio * height * size(i.abs_diff(selected))).sum::<f32>() + GAP * ratios.len().saturating_sub(1) as f32
}

/// Tahtanın eni ve öndeki pencerenin boyu. En, seçim gezerken değişmesin diye
/// en geniş hale göredir.
fn measure(ratios: &[f32], max_width: f32, max_height: f32) -> (f32, f32) {
    let widest = |height: f32| (0..ratios.len()).map(|i| row_width(ratios, i, height)).fold(0.0, f32::max) + 2.0 * PAD;
    let height = HEIGHTS.into_iter().find(|h| widest(*h) <= max_width).unwrap_or(HEIGHTS[HEIGHTS.len() - 1]).min(max_height);
    (widest(height).clamp(MIN_WIDTH.min(max_width), max_width), height)
}

/// Sıra hep aynıdır: seçilen büyür, ötekiler küçülüp geride durur. Sığmayan
/// sıra seçilenle birlikte kayar; kenara taşan pencere görünmez.
fn stage(ratios: &[f32], selected: usize, height: f32, board: f32, top: f32) -> Vec<Spot> {
    let total = row_width(ratios, selected, height);
    let widths: Vec<f32> = ratios.iter().enumerate().map(|(i, ratio)| ratio * height * size(i.abs_diff(selected))).collect();
    let start = if total + 2.0 * PAD <= board {
        (board - total) / 2.0
    } else {
        let before: f32 = widths.iter().take(selected).map(|w| w + GAP).sum();
        let middle = before + widths.get(selected).copied().unwrap_or_default() / 2.0;
        (board / 2.0 - middle).clamp(board - PAD - total, PAD)
    };
    let mut x = start;
    widths
        .iter()
        .enumerate()
        .map(|(i, &width)| {
            let distance = i.abs_diff(selected);
            let tall = height * size(distance);
            let fits = distance == 0 || x >= PAD - 1.0 && x + width <= board - PAD + 1.0;
            let spot = Spot { x, y: top + PAD + (height - tall) / 2.0, width, height: tall, shown: if !fits { 0.0 } else if distance == 0 { 1.0 } else { 0.72 } };
            x += width + GAP;
            spot
        })
        .collect()
}

/// Örnek resimler için: verilen oranlardaki pencerelerin sahnedeki yerleri.
#[cfg(test)]
pub fn sample(ratios: &[f32], chosen: usize, max_width: f32) -> (Vec<SwitchItem>, f32, f32) {
    let (board, height) = measure(ratios, max_width, 700.0);
    let items = stage(ratios, chosen, height, board, 0.0)
        .into_iter()
        .map(|s| SwitchItem { x: s.x, y: s.y, width: s.width, height: s.height, shown: s.shown, ..Default::default() })
        .collect();
    (items, board, 2.0 * PAD + height + NAME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_window_stands_out() {
        let ratios = [1.6, 1.0, 1.8];
        let (board, height) = measure(&ratios, 1766.0, 700.0);
        for chosen in 0..3 {
            let spots = stage(&ratios, chosen, height, board, 0.0);
            assert_eq!(spots[chosen].height, height);
            assert!(spots.iter().enumerate().all(|(i, s)| s.shown > 0.0 && (i == chosen || s.height < height * 0.7)));
            assert!(spots.windows(2).all(|w| w[0].x + w[0].width < w[1].x));
        }
    }

    #[test]
    fn many_windows_slide_and_stay_on_the_board() {
        for count in [8, 15, 30, 80] {
            let ratios = vec![1.6; count];
            let (board, height) = measure(&ratios, 1766.0, 700.0);
            assert!(board <= 1766.0);
            for chosen in [0, 1, count / 2, count - 1] {
                let spots = stage(&ratios, chosen, height, board, 44.0);
                assert_eq!(spots[chosen].shown, 1.0);
                let seen: Vec<_> = spots.iter().filter(|s| s.shown > 0.0).collect();
                assert!(seen.len() >= 4, "{count}/{chosen}: {}", seen.len());
                assert!(seen.iter().all(|s| s.x >= PAD - 1.1 && s.x + s.width <= board - PAD + 1.1));
            }
        }
    }

    #[test]
    fn nothing_to_show_is_no_trouble() {
        assert!(stage(&[], 0, 250.0, 420.0, 44.0).is_empty());
        assert_eq!(measure(&[], 1766.0, 700.0).0, MIN_WIDTH);
    }

    #[test]
    fn minimized_windows_keep_their_picture() {
        assert!(drawable(1920.0, 1040.0, true));
        assert!(drawable(150.0, 100.0, false));
        assert!(!drawable(200.0, 108.0, true));
        assert!(!drawable(0.0, 0.0, false));
    }
}
