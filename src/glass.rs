//! Cam tema: açılan pencerenin arkası görünür, yalnızca hafifçe yumuşar.
//!
//! Pencerelerimiz saydamlığını kendisi çizdiği için Windows'un hazır bulanıklığı
//! yuvarlak köşelere ve açılış hareketine uymuyor, miktarı da ayarlanamıyor.
//! Onun yerine pencere açılırken ekrana bir kez bakılır; açık durdukça iş
//! yapmaz, kapanınca görüntü bırakılır. Görüntü yalnızca bellekte durur.
//! Barın arkasında ise bulanıklık yoktur, duvar kağıdı canlı görünür. Barın
//! camlı stillerinde arkaya duvar kağıdının işlenmiş bir parçası konur; o da
//! yalnızca duvar kağıdı, stil ya da barın yeri değişince yeniden hazırlanır.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use slint::{ComponentHandle, Image, Rgb8Pixel, SharedPixelBuffer};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;

use crate::Theme;
use crate::geometry::Rect;
use crate::themes::Style;
use crate::{lens, monitors};

/// Yumuşatma yarı boyda yapılır: sonuç aynı görünür, iş dörtte bire iner.
const CELL: usize = 2;
/// Ortadan iki yana ağırlıklar, toplamı `WHOLE`. Yaklaşık 3 noktalık yumuşaklık:
/// arkadaki yazı okunmaz ama pencereler ve resimler seçilir.
const WEIGHTS: [u16; 7] = [1, 3, 6, 7, 6, 3, 1];
const WHOLE: u16 = 27;
const REACH: usize = WEIGHTS.len() / 2;
/// Arka arkaya açılan pencereler aynı görüntüyü kullanır, ama sonsuza kadar değil.
const FRESH: Duration = Duration::from_secs(60);

/// Yarı boya inip yumuşatılmış ekran.
struct Soft {
    cells: Vec<[u8; 3]>,
    columns: usize,
    /// Ekrandaki yeri, fiziksel piksel.
    area: Rect,
}

struct Taken {
    soft: Soft,
    image: Image,
    at: Instant,
}

/// Pencerenin zeminine verilen görüntü ve pencereye göre yeri, mantıksal piksel.
#[derive(Default)]
struct View {
    image: Image,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

struct Pane {
    hwnd: HWND,
    corner: Cell<(i32, i32)>,
    show: Box<dyn Fn(View)>,
}

#[derive(Default)]
struct State {
    /// Cam tema seçiliyse açık mı koyu mu olduğu.
    light: Cell<Option<bool>>,
    panes: RefCell<Vec<Pane>>,
    taken: RefCell<Option<Taken>>,
}

thread_local! {
    static STATE: State = State::default();
}

/// Bundan sonra pencere her yerleştirildiğinde arkası ona verilir.
pub fn watch<T: ComponentHandle + 'static>(hwnd: HWND, ui: &T)
where
    for<'a> Theme<'a>: slint::Global<'a, T>,
{
    let weak = ui.as_weak();
    let show = move |view: View| {
        if let Some(ui) = weak.upgrade() {
            let theme = ui.global::<Theme>();
            theme.set_behind(view.image);
            theme.set_behind_x(view.x);
            theme.set_behind_y(view.y);
            theme.set_behind_width(view.width);
            theme.set_behind_height(view.height);
        }
    };
    STATE.with(|s| s.panes.borrow_mut().push(Pane { hwnd, corner: Cell::default(), show: Box::new(show) }));
}

/// Pencere birazdan (`x`, `y`) noktasında görünecek ya da oraya taşınıyor.
pub fn placed(hwnd: HWND, x: i32, y: i32) {
    STATE.with(|s| {
        let Some(light) = s.light.get() else { return };
        let panes = s.panes.borrow();
        let Some(pane) = panes.iter().find(|p| p.hwnd == hwnd) else { return };
        pane.corner.set((x, y));
        let screen = monitors::at(POINT { x, y }).area;
        // Başka bir penceremiz açıkken yeniden bakılırsa onun da resmi çıkardı.
        let usable = s.taken.borrow().as_ref().is_some_and(|t| t.soft.area == screen && t.at.elapsed() < FRESH);
        let others = panes.iter().any(|p| visible(p.hwnd));
        // Yalnızca yeri değişen açık pencere kendi resmini zemini yapmasın.
        if !(usable && others) && !visible(hwnd) {
            let whole = screen.right > screen.left && screen.bottom > screen.top;
            let taken = whole.then(|| lens::grab(screen)).flatten().map(|bgra| {
                let soft = Soft::of(bgra.as_chunks::<4>().0, screen);
                Taken { image: soft.picture(light), soft, at: Instant::now() }
            });
            s.taken.replace(taken);
        }
        s.dress(pane);
    });
}

/// Gizlenen pencerenin görüntüsü bırakılır. Pencerenin kendi mesajının içinden
/// çağrıldığı için iş sıraya konur.
pub fn hidden(hwnd: HWND) {
    if !STATE.with(|s| s.light.get().is_some() && s.panes.borrow().iter().any(|p| p.hwnd == hwnd)) {
        return;
    }
    let window = hwnd.0 as isize;
    crate::on_ui(move || {
        STATE.with(|s| {
            let panes = s.panes.borrow();
            let gone = panes.iter().find(|p| p.hwnd.0 as isize == window && !visible(p.hwnd));
            if let Some(pane) = gone {
                (pane.show)(View::default());
            }
            if !panes.iter().any(|p| visible(p.hwnd)) {
                s.taken.take();
            }
        });
    });
}

/// Tema değişti. `light`: cam tema seçiliyse açık mı?
pub fn set(light: Option<bool>) {
    STATE.with(|s| {
        if s.light.replace(light) == light {
            return;
        }
        let Some(light) = light else {
            s.taken.take();
            return s.panes.borrow().iter().for_each(|p| (p.show)(View::default()));
        };
        if let Some(taken) = &mut *s.taken.borrow_mut() {
            taken.image = taken.soft.picture(light);
        }
        s.panes.borrow().iter().filter(|p| visible(p.hwnd)).for_each(|p| s.dress(p));
    });
}

fn visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd) }.as_bool()
}

impl State {
    fn dress(&self, pane: &Pane) {
        let (x, y) = pane.corner.get();
        let screen = monitors::at(POINT { x, y }).area;
        let taken = self.taken.borrow();
        // Pencere açıkken cam temaya geçildiyse ekrana bakmak pencerenin kendisini
        // de çekerdi; o zaman zemini daha dolu ve bulanıksız olur.
        let Some(Taken { image, soft: Soft { area, .. }, .. }) = taken.as_ref().filter(|t| t.soft.area == screen) else {
            return (pane.show)(View::default());
        };
        // Pencere henüz öteki ekrana taşınmamış olabilir; ölçek gideceği yerinkidir.
        let scale = monitors::at(POINT { x, y }).scale();
        (pane.show)(View {
            image: image.clone(),
            x: (area.left - x) as f32 / scale,
            y: (area.top - y) as f32 / scale,
            width: (area.right - area.left) as f32 / scale,
            height: (area.bottom - area.top) as f32 / scale,
        });
    }
}

impl Soft {
    /// `pixels` mavi, yeşil, kırmızı sırasıyla `area` boyunda.
    fn of(pixels: &[[u8; 4]], area: Rect) -> Self {
        let width = (area.right - area.left).max(1) as usize;
        let columns = width.div_ceil(CELL);
        let mut small = Vec::with_capacity(columns * (pixels.len() / width).div_ceil(CELL));
        for band in pixels.chunks(width * CELL) {
            let (top, bottom) = band.split_at(width.min(band.len()));
            let bottom = if bottom.is_empty() { top } else { bottom };
            small.extend(top.chunks(CELL).zip(bottom.chunks(CELL)).map(|(a, b)| {
                let sum = |c: usize| [a[0], a[a.len() - 1], b[0], b[b.len() - 1]].iter().map(|p| p[c] as u16).sum::<u16>();
                [2, 1, 0].map(|c| (sum(c) / 4) as u8)
            }));
        }
        let rows = small.len() / columns;
        let mut cells = Vec::with_capacity(small.len());
        let mut line = vec![[0u8; 3]; columns + 2 * REACH];
        let mut sums = vec![[0u16; 3]; columns];
        for y in 0..rows {
            sums.fill([0; 3]);
            // Kenarda son satır ve sütun sürer.
            for (i, weight) in WEIGHTS.iter().enumerate() {
                let from = (y + i).saturating_sub(REACH).min(rows - 1) * columns;
                for (sum, cell) in sums.iter_mut().zip(&small[from..from + columns]) {
                    (0..3).for_each(|c| sum[c] += weight * cell[c] as u16);
                }
            }
            for (to, sum) in line[REACH..].iter_mut().zip(&sums) {
                *to = sum.map(|v| (v / WHOLE) as u8);
            }
            let (first, last) = (line[REACH], line[REACH + columns - 1]);
            line[..REACH].fill(first);
            line[REACH + columns..].fill(last);
            cells.extend(line.windows(WEIGHTS.len()).map(|near| {
                [0, 1, 2].map(|c| (near.iter().zip(WEIGHTS).map(|(p, w)| p[c] as u16 * w).sum::<u16>() / WHOLE) as u8)
            }));
        }
        Self { cells, columns, area }
    }

    /// Ekranın kendi boyunda, temaya göre ışığı ayarlanmış görüntü.
    fn picture(&self, light: bool) -> Image {
        let (width, height) = ((self.area.right - self.area.left) as usize, (self.area.bottom - self.area.top) as usize);
        let levels = level_lut(light);
        let cells: Vec<[u8; 3]> = self.cells.iter().map(|c| calm(*c, &levels)).collect();
        let last = cells.len() / self.columns - 1;
        // Her nokta kendi hücresinden dörtte üç, en yakın komşusundan dörtte bir alır.
        let near = |i: usize, last: usize| (i / 2, if i % 2 == 0 { (i / 2).saturating_sub(1) } else { (i / 2 + 1).min(last) });
        let mix = |a: [u8; 3], b: [u8; 3]| [0, 1, 2].map(|c| ((a[c] as u16 * 3 + b[c] as u16 + 2) / 4) as u8);
        let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(width as u32, height as u32);
        let mut line = Vec::with_capacity(self.columns);
        for (y, row) in pixels.make_mut_slice().chunks_mut(width).enumerate() {
            let (own, next) = near(y, last);
            let cells = |row: usize| &cells[row * self.columns..][..self.columns];
            line.clear();
            line.extend(cells(own).iter().zip(cells(next)).map(|(a, b)| mix(*a, *b)));
            for (x, to) in row.iter_mut().enumerate() {
                let (own, next) = near(x, self.columns - 1);
                let [r, g, b] = mix(line[own], line[next]);
                *to = Rgb8Pixel { r, g, b };
            }
        }
        Image::from_rgb8(pixels)
    }
}

/// Yazının okunması için parlaklığın yeni değeri ve rengin payı. Koyu temada
/// koyu yerler olduğu gibi kalır, yalnızca parlaklar kısılır; açık temada tersi.
fn level(bright: f32, light: bool) -> (f32, f32) {
    let press = |v: f32| MOST * (1.0 - (-v / (MOST * 0.75)).exp());
    if light { (255.0 - press(255.0 - bright), 0.7) } else { (press(bright), 0.86 * (press(bright) / bright.max(1.0)).min(1.0)) }
}

/// Koyu temada arkanın en fazla parlaklığı, açık temada en fazla koyuluğu.
const MOST: f32 = 106.0;

/// Tamsayı ölçekli (x256) parlaklık ve doygunluk tablosu.
fn level_lut(light: bool) -> [(i32, i32); 256] {
    std::array::from_fn(|i| {
        let (to, vivid) = level(i as f32, light);
        ((to * 256.0) as i32, (vivid * 256.0) as i32)
    })
}

#[inline]
fn calm(color: [u8; 3], levels: &[(i32, i32); 256]) -> [u8; 3] {
    let bright = (54 * color[0] as u32 + 183 * color[1] as u32 + 19 * color[2] as u32) >> 8;
    let (to, vivid) = levels[bright as usize];
    let bright = bright as i32;
    color.map(|v| ((to + (v as i32 - bright) * vivid) >> 8).clamp(0, 255) as u8)
}

/// Görüntünün üstündeki tema renginin payı. `solid`: ayardaki doluluk, yüzde.
pub fn veil(solid: u32) -> f32 {
    0.02 + 0.13 * solid as f32 / 100.0
}

/// Barın arkasında görüntü değil masaüstünün kendisi vardır; ışığı ayarlanamaz; tema rengi daha çok biner.
pub fn haze(solid: u32) -> f32 {
    0.14 + 0.28 * solid as f32 / 100.0
}

/// Barın arkasına konacak görüntünün bağlı olduğu her şey.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slab {
    pub bar: Rect,
    pub screen: Rect,
    pub upright: bool,
    pub style: Style,
    pub light: bool,
    pub scale: f32,
}

impl Slab {
    /// Camın kenarı dışarıdan da ışık toplar, bulanıklık da komşusuna bakar.
    fn area(&self) -> Rect {
        let more = (44.0 * self.scale) as i32;
        let (bar, screen) = (self.bar, self.screen);
        Rect { left: (bar.left - more).max(screen.left), top: (bar.top - more).max(screen.top), right: (bar.right + more).min(screen.right), bottom: (bar.bottom + more).min(screen.bottom) }
    }

    /// Duvar kağıdına bakar. Yavaş olabilir, arayüz iş parçacığında çağrılmaz.
    pub fn paint(&self) -> Option<SharedPixelBuffer<Rgb8Pixel>> {
        let area = self.area();
        let whole = |r: Rect| r.right > r.left && r.bottom > r.top;
        (whole(area) && whole(self.bar)).then(|| crate::appearance::behind(area)).flatten().map(|pixels| self.bend(&pixels))
    }

    /// `pixels`: `area` kadar duvar kağıdı; mavi, yeşil, kırmızı sırasıyla.
    pub fn bend(&self, pixels: &[[u8; 4]]) -> SharedPixelBuffer<Rgb8Pixel> {
        let area = self.area();
        let columns = (area.right - area.left) as usize;
        let rows = pixels.len() / columns;
        let liquid = self.style == Style::Liquid;
        let reach = (if liquid { 1.6 } else { 9.0 } * self.scale).round().max(1.0) as usize;
        let mut cells: Vec<[u8; 3]> = pixels.iter().map(|p| [p[2], p[1], p[0]]).collect();
        // Üç düz ortalama üst üste binince yumuşak bir bulanıklık olur.
        for _ in 0..3 {
            blur(&mut cells, columns, 1, reach);
            blur(&mut cells, columns, columns, reach);
        }
        let levels = level_lut(self.light);
        cells.iter_mut().for_each(|c| *c = calm(*c, &levels));

        let (width, height) = ((self.bar.right - self.bar.left) as usize, (self.bar.bottom - self.bar.top) as usize);
        let (left, top) = ((self.bar.left - area.left) as f32, (self.bar.top - area.top) as f32);
        // Barın kalınlığı boyunca her noktanın camın içinden gördüğü yer; üç renk
        // kenarda birbirinden biraz ayrılır.
        let thick = if self.upright { width } else { height };
        let half = (thick as f32 / 2.0 - 4.0 * self.scale).max(1.0);
        let seen: Vec<[f32; 3]> = (0..thick)
            .map(|i| {
                let off = (i as f32 + 0.5 - thick as f32 / 2.0) / half;
                let bent = |more: f32| if liquid { off.signum() * off.abs().min(1.0).powi(5) * half * more } else { 0.0 };
                [0.72, 0.8, 0.9].map(|more| i as f32 + bent(more))
            })
            .collect();
        let at = |x: f32, y: f32, c: usize| {
            let (x, y) = (x.clamp(0.0, (columns - 1) as f32), y.clamp(0.0, (rows - 1) as f32));
            let (x0, y0) = (x as usize, y as usize);
            let (x1, y1) = ((x0 + 1).min(columns - 1), (y0 + 1).min(rows - 1));
            let (fx, fy) = (x.fract(), y.fract());
            let cell = |x: usize, y: usize| cells[y * columns + x][c] as f32;
            let (a, b) = (cell(x0, y0) * (1.0 - fx) + cell(x1, y0) * fx, cell(x0, y1) * (1.0 - fx) + cell(x1, y1) * fx);
            (a * (1.0 - fy) + b * fy) as u8
        };
        let mut picture = SharedPixelBuffer::<Rgb8Pixel>::new(width as u32, height as u32);
        for (i, to) in picture.make_mut_slice().iter_mut().enumerate() {
            let (x, y) = (i % width, i / width);
            let color = |c: usize| if self.upright { at(left + seen[x][c], top + y as f32, c) } else { at(left + x as f32, top + seen[y][c], c) };
            *to = Rgb8Pixel { r: color(0), g: color(1), b: color(2) };
        }
        picture
    }
}

/// Satır (`step` 1) ya da sütun (`step` bir satır) boyunca kayan ortalama.
fn blur(cells: &mut [[u8; 3]], columns: usize, step: usize, reach: usize) {
    let rows = cells.len() / columns;
    let (lines, length, stride) = if step == 1 { (rows, columns, columns) } else { (columns, rows, 1) };
    let whole = (2 * reach + 1) as u32;
    let mut line = vec![[0u8; 3]; length];
    for l in 0..lines {
        let from = l * stride;
        (0..length).for_each(|i| line[i] = cells[from + i * step]);
        // Kenarda son nokta sürer.
        let near = |i: isize| line[i.clamp(0, length as isize - 1) as usize].map(u32::from);
        let mut sum = [0u32; 3];
        (-(reach as isize)..=reach as isize).for_each(|i| (0..3).for_each(|c| sum[c] += near(i)[c]));
        for i in 0..length {
            cells[from + i * step] = sum.map(|v| (v / whole) as u8);
            let (new, old) = (near((i + reach + 1) as isize), near(i as isize - reach as isize));
            (0..3).for_each(|c| sum[c] = sum[c] + new[c] - old[c]);
        }
    }
}

/// Resim galerisi için örnek bir ekran.
#[cfg(test)]
pub fn sample(theme: &Theme<'_>, area: Rect, light: bool) {
    let (width, height) = ((area.right - area.left) as usize, (area.bottom - area.top) as usize);
    let pixels: Vec<[u8; 4]> = (0..width * height)
        .map(|i| {
            let (x, y) = (i % width, i / width);
            let window = (500..800).contains(&x) && (60..420).contains(&y);
            let ink = window && x % 90 < 60 && y % 22 < 9 && (x / 5 + y / 22) % 3 > 0;
            if ink { [40, 40, 40, 0] } else if window { [250, 250, 250, 0] } else { [(90 + x * 160 / width) as u8, (150 - y * 100 / height) as u8, (30 + (x / 3 + y / 2) % 220) as u8, 0] }
        })
        .collect();
    theme.set_behind(Soft::of(&pixels, area).picture(light));
    theme.set_behind_width(width as f32);
    theme.set_behind_height(height as f32);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MIN_SOLID;
    use crate::palette::{Tone, contrast};
    use crate::themes::Theme;

    #[test]
    fn liquid_glass_bends_only_its_edges() {
        let screen = Rect { left: 0, top: 0, right: 300, bottom: 200 };
        let bar = Rect { left: 0, top: 156, right: 300, bottom: 200 };
        let slab = |style| Slab { bar, screen, upright: false, style, light: false, scale: 1.0 };
        let paint = |style| {
            let slab = slab(style);
            let rows = (slab.area().bottom - slab.area().top) as usize;
            // Aşağı indikçe açılan bir zemin.
            slab.bend(&(0..rows * 300).map(|i| [(i / 300 * 2) as u8; 4]).collect::<Vec<_>>())
        };
        let (liquid, frosted) = (paint(Style::Liquid), paint(Style::Frosted));
        assert_eq!((liquid.width(), liquid.height()), (300, 44));
        let at = |picture: &SharedPixelBuffer<Rgb8Pixel>, y: usize| picture.as_slice()[y * 300 + 150].g as i32;
        assert!((at(&liquid, 22) - at(&frosted, 22)).abs() <= 3);
        assert!(at(&frosted, 5) - at(&liquid, 5) > 5, "{} {}", at(&frosted, 5), at(&liquid, 5));
        // Dik barda da taşma olmaz.
        let side = Slab { bar: Rect { left: 0, top: 0, right: 64, bottom: 200 }, upright: true, ..slab(Style::Liquid) };
        let area = side.area();
        assert_eq!(side.bend(&vec![[9; 4]; ((area.right - area.left) * (area.bottom - area.top)) as usize]).width(), 64);
    }

    const AREA: Rect = Rect { left: 100, top: 50, right: 420, bottom: 210 };

    fn screen(color: impl Fn(usize, usize) -> [u8; 3]) -> Soft {
        let pixels: Vec<[u8; 4]> = (0..320 * 160).map(|i| color(i % 320, i / 320)).map(|[r, g, b]| [b, g, r, 0]).collect();
        Soft::of(&pixels, AREA)
    }

    #[test]
    fn text_stays_readable_over_any_window() {
        for (theme, text) in [(Theme::Glass, [242, 243, 247]), (Theme::GlassLight, [26, 27, 32])] {
            for tone in [Tone::default(), Tone { h: 0.15, accent_s: 0.85, surface_s: 0.16 }] {
                let colors = theme.colors(tone, false);
                for back in [[255u8; 3], [0; 3], [255, 230, 0], [0, 60, 255], [255, 0, 0], [0, 255, 120], [128; 3]] {
                    let behind = calm(back, &level_lut(colors.light));
                    for (solid, least) in [(100, 4.5), (MIN_SOLID, 4.2)] {
                        let veil = veil(solid);
                        let seen = [0, 1, 2].map(|c| (behind[c] as f32 * (1.0 - veil) + colors.panel[c] as f32 * veil) as u8);
                        // Üstten vuran ışık da payını alır.
                        let seen = seen.map(|v| if colors.light { v } else { (v as f32 + (255.0 - v as f32) * 0.07) as u8 });
                        let got = contrast(text, seen);
                        assert!(got > least, "{theme:?} {back:?} %{solid}: {got}");
                    }
                }
            }
        }
    }

    #[test]
    fn edges_soften_only_a_little_and_sides_stay() {
        let soft = screen(|x, _| if x < 160 { [0; 3] } else { [255; 3] });
        let row = &soft.cells[soft.columns * 10..soft.columns * 11];
        assert!(row[..80 - REACH].iter().all(|c| *c == [0; 3]) && row[80 + REACH..].iter().all(|c| *c == [255; 3]));
        assert!(row.windows(2).all(|w| w[1][0] >= w[0][0] && w[1][0] - w[0][0] < 80));
    }

    #[test]
    fn the_picture_matches_the_screen_size() {
        let picture = screen(|x, y| if x < 160 && y < 80 { [0; 3] } else { [255; 3] }).picture(false).to_rgb8().unwrap();
        assert_eq!((picture.width(), picture.height()), (320, 160));
        let at = |x: usize, y: usize| picture.as_slice()[y * 320 + x].r;
        assert!(at(0, 0) == 0 && at(140, 60) == 0);
        assert!(at(319, 0) > 90 && at(0, 159) > 90 && at(180, 60) > 90);
        // Tek sayılı boylarda da taşma olmaz.
        let odd = Rect { left: 0, top: 0, right: 7, bottom: 5 };
        assert_eq!(Soft::of(&[[9; 4]; 35], odd).picture(true).size().width, 7);
    }

    /// Elle çalıştırılır: tam ekranda ne kadar sürdüğünü yazar.
    #[test]
    #[ignore]
    fn print_how_long_a_screen_takes() {
        let area = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };
        let mut bgra = vec![];
        for _ in 0..4 {
            let start = Instant::now();
            bgra = lens::grab(area).unwrap();
            println!("SURE|ekrana bakmak|{:?}", start.elapsed());
        }
        let start = Instant::now();
        let soft = Soft::of(bgra.as_chunks::<4>().0, area);
        println!("SURE|bulanıklık|{:?}", start.elapsed());
        let start = Instant::now();
        let picture = soft.picture(false);
        println!("SURE|resim|{:?} {:?}", start.elapsed(), picture.size());
    }
}
