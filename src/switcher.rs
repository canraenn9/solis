//! Alt+Tab ekranı. Tuşlar `keys` modülünden gelir, canlı pencere görüntülerini
//! Windows'un pencere yöneticisi (DWM) çizer.

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::rc::Rc;
use std::time::Duration;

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

const PAD: f32 = 16.0;
const MIN_WIDTH: f32 = 340.0;
const GAP: f32 = 8.0;
/// Kartın içinde görüntünün çevresi: yanlar ve alt 10, üstte başlık 38.
pub const SIDE: f32 = 10.0;
pub const HEADER: f32 = 38.0;
/// Pencere sayısı arttıkça görüntüler küçülür.
const HEIGHTS: [f32; 5] = [190.0, 150.0, 120.0, 95.0, 75.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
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
    places: RefCell<Vec<Place>>,
    thumbnails: RefCell<Vec<Thumbnail>>,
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
            places: RefCell::default(),
            thumbnails: RefCell::default(),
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
            Action::Next if count > 0 => self.select((selected + 1) % count),
            Action::Previous if count > 0 => self.select((selected + count - 1) % count),
            Action::Up | Action::Down => self.select(vertical(&self.places.borrow(), selected, action == Action::Down)),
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
        if index < self.targets.borrow().len() {
            self.selected.set(index);
            self.ui.set_selected(index as i32);
        }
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
        let (mut places, mut total_width, mut total_height) = arrange(&ratios, width * 0.86, height * 0.8 - top);
        places.iter_mut().for_each(|p| p.y += top);
        total_height += top;
        if targets.is_empty() {
            (total_width, total_height) = (0.0, top + PAD);
        }
        if !query.is_empty() && total_width < MIN_WIDTH {
            // Dar tahtada arama yazısı sığsın.
            places.iter_mut().for_each(|p| p.x += (MIN_WIDTH - total_width) / 2.0);
            total_width = MIN_WIDTH;
        }
        // Sığmayan pencereler listeden düşer; sonuncular en eski olanlardır.
        self.targets.borrow_mut().truncate(places.len());
        self.selected.set(self.selected.get().min(places.len().saturating_sub(1)));

        let items: Vec<SwitchItem> = targets
            .iter()
            .zip(&places)
            .zip(&previews)
            .map(|((target, place), preview)| {
                let (title, icon) = match target {
                    Target::Window(hwnd) => app.apps.describe(*hwnd),
                    Target::Program { id, name } => (name.as_str().into(), crate::icon::fit(&app.search.icon(id), crate::icon::APP)),
                };
                let closable = matches!(target, Target::Window(_));
                SwitchItem { x: place.x, y: place.y, width: place.width, height: place.height, icon, title, blank: preview.is_none(), closable }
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
        self.ui.set_board_width(total_width);
        self.ui.set_board_height(total_height);

        // Sığmayan kartların görüntüsü burada bırakılır.
        self.thumbnails.replace(
            previews
                .into_iter()
                .zip(&places)
                .filter_map(|(preview, place)| {
                    let preview = preview?;
                    preview.draw(*place, scale);
                    Some(preview)
                })
                .collect(),
        );
        self.places.replace(places);

        let size = slint::LogicalSize::new(total_width, total_height);
        self.ui.window().set_size(size);
        let x = (screen.left + screen.right - (total_width * scale) as i32) / 2;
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
        self.thumbnails.take();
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

    /// Oranı bozmadan karta sığdırır ve ortalar.
    pub fn draw(&self, place: Place, scale: f32) {
        let (width, height) = (place.width - 2.0 * SIDE, place.height - HEADER - SIDE);
        let fit = (width / self.width).min(height / self.height);
        let (w, h) = (self.width * fit, self.height * fit);
        let (x, y) = (place.x + SIDE + (width - w) / 2.0, place.y + HEADER + (height - h) / 2.0);
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE,
            rcDestination: RECT {
                left: (x * scale) as i32,
                top: (y * scale) as i32,
                right: ((x + w) * scale) as i32,
                bottom: ((y + h) * scale) as i32,
            },
            fVisible: true.into(),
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

/// Kartları satırlara dizer ve tahtanın boyunu verir. Sığana kadar küçültür.
fn arrange(ratios: &[f32], max_width: f32, max_height: f32) -> (Vec<Place>, f32, f32) {
    let mut best = (Vec::new(), 0.0, 0.0);
    for height in HEIGHTS {
        best = rows(ratios, height, max_width);
        if best.2 <= max_height {
            return best;
        }
    }
    // En küçük boyda bile sığmıyorsa taşan satırlar atılır.
    best.0.retain(|place| place.y + place.height + PAD <= max_height);
    let bottom = best.0.iter().map(|p| p.y + p.height).fold(0.0, f32::max);
    (best.0, best.1, bottom + PAD)
}

fn rows(ratios: &[f32], height: f32, max_width: f32) -> (Vec<Place>, f32, f32) {
    let card_height = height + HEADER + SIDE;
    let mut lines: Vec<Vec<f32>> = vec![Vec::new()];
    let line_width = |line: &[f32]| line.iter().sum::<f32>() + GAP * line.len().saturating_sub(1) as f32;
    for ratio in ratios {
        let width = height * ratio + 2.0 * SIDE;
        let last = lines.last_mut().expect("en az bir satır var");
        if !last.is_empty() && line_width(last) + GAP + width + 2.0 * PAD > max_width {
            lines.push(vec![width]);
        } else {
            last.push(width);
        }
    }
    let inner = lines.iter().map(|line| line_width(line)).fold(0.0, f32::max);
    let mut places = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let mut x = PAD + (inner - line_width(line)) / 2.0;
        for &width in line {
            places.push(Place { x, y: PAD + row as f32 * (card_height + GAP), width, height: card_height });
            x += width + GAP;
        }
    }
    (places, inner + 2.0 * PAD, 2.0 * PAD + lines.len() as f32 * (card_height + GAP) - GAP)
}

/// Bir üst veya alt satırda, ortası en yakın kart. O yönde satır yoksa aynı kart.
fn vertical(places: &[Place], from: usize, down: bool) -> usize {
    let Some(current) = places.get(from) else { return from };
    let center = |p: &Place| p.x + p.width / 2.0;
    let next_row = places
        .iter()
        .map(|p| p.y)
        .filter(|y| if down { *y > current.y } else { *y < current.y })
        .min_by(|a, b| (a - current.y).abs().total_cmp(&(b - current.y).abs()));
    places
        .iter()
        .enumerate()
        .filter(|(_, p)| Some(p.y) == next_row)
        .min_by(|(_, a), (_, b)| (center(a) - center(current)).abs().total_cmp(&(center(b) - center(current)).abs()))
        .map_or(from, |(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn few_windows_fit_in_one_row() {
        let (places, width, height) = arrange(&[1.6, 1.6, 1.6], 1650.0, 860.0);
        assert!(places.iter().all(|p| p.y == PAD));
        assert_eq!(width, 2.0 * PAD + 3.0 * (190.0 * 1.6 + 20.0) + 2.0 * GAP);
        assert_eq!(height, 2.0 * PAD + 190.0 + HEADER + SIDE);
    }

    #[test]
    fn many_windows_shrink_and_stay_on_screen() {
        for count in [8, 15, 30, 80] {
            let (places, width, height) = arrange(&vec![1.6; count], 1650.0, 860.0);
            assert!(!places.is_empty() && width <= 1650.0 && height <= 860.0, "{count}: {width}x{height}");
            assert!(count > 30 || places.len() == count, "{count}");
            assert!(places.iter().all(|p| p.x >= PAD - 0.1 && p.x + p.width <= width - PAD + 0.1));
        }
    }

    #[test]
    fn minimized_windows_keep_their_picture() {
        assert!(drawable(1920.0, 1040.0, true));
        assert!(drawable(150.0, 100.0, false));
        assert!(!drawable(200.0, 108.0, true));
        assert!(!drawable(0.0, 0.0, false));
    }

    #[test]
    fn up_and_down_pick_the_nearest_card() {
        let at = |x, y| Place { x, y, width: 100.0, height: 50.0 };
        let places = [at(0.0, 0.0), at(110.0, 0.0), at(220.0, 0.0), at(60.0, 60.0), at(170.0, 60.0)];
        assert_eq!(vertical(&places, 2, true), 4);
        assert_eq!(vertical(&places, 0, true), 3);
        assert_eq!(vertical(&places, 4, false), 2);
        assert_eq!(vertical(&places, 1, false), 1);
    }
}
