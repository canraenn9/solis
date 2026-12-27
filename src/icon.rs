//! Pencerelerin simgelerini Slint görüntüsüne çevirir.

use std::ffi::c_void;

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, PROPERTYKEY, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF, SIIGBF_CROPTOSQUARE, SIIGBF_ICONONLY};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HRESULT, HSTRING, PWSTR};

const SIZE_PX: i32 = 32;
/// Pencere simgelerinin arayüzdeki boyu.
pub const APP: f32 = 22.0;
/// Fare üstündeyken çıkabildiği en büyük boy.
const GROWN: u32 = 30;

type Pixels = SharedPixelBuffer<Rgba8Pixel>;

/// Pencerenin simgesi ve `number`ı.
pub fn of_window(hwnd: HWND, store_app: bool) -> (Face, isize) {
    let own = window_icon(hwnd);
    // Mağaza uygulamalarının penceresi ortak bir çerçeveye ait, simgesi kimliğinden bulunur.
    let from_window = || own.and_then(pixels_of).map(|p| Image::from_rgba8_premultiplied(plate(p)));
    let from_app = || app_id(hwnd).and_then(|id| shell_image(&format!("shell:AppsFolder\\{id}")));
    let from_exe = || exe_path(hwnd).and_then(|path| shell_image(&path));
    let image = if store_app { from_app().or_else(from_window) } else { from_window().or_else(from_app) };
    (Face::of(&image.or_else(from_exe).unwrap_or_default()), own.map_or(0, |icon| icon.0 as isize))
}

/// Pencerenin verdiği simgenin numarası, vermiyorsa 0. Değişmediyse simgeyi
/// yeniden çizmeye gerek yoktur.
pub fn number(hwnd: HWND) -> isize {
    window_icon(hwnd).map_or(0, |icon| icon.0 as isize)
}

fn window_icon(hwnd: HWND) -> Option<HICON> {
    let ask = |which: u32| {
        let mut result = 0usize;
        // Yanıt vermeyen uygulama barı bekletmesin.
        let ok = unsafe {
            SendMessageTimeoutW(hwnd, WM_GETICON, WPARAM(which as usize), LPARAM(0), SMTO_ABORTIFHUNG, 60, Some(&mut result))
        };
        (ok.0 != 0 && result != 0).then_some(result)
    };
    let class = |index| Some(unsafe { GetClassLongPtrW(hwnd, index) }).filter(|icon| *icon != 0);
    ask(ICON_BIG)
        .or_else(|| class(GCLP_HICON))
        .or_else(|| ask(ICON_SMALL2))
        .or_else(|| class(GCLP_HICONSM))
        .map(|icon| HICON(icon as *mut c_void))
}

pub fn app_id(hwnd: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        property(&store, &PKEY_AppUserModel_ID)
    }
}

/// Özelliğin yazı hali; boşsa yoktur.
pub fn property(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    unsafe {
        let text = PropVariantToStringAlloc(&store.GetValue(key).ok()?).ok()?;
        let owned = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const c_void));
        owned.filter(|t| !t.trim().is_empty())
    }
}

/// Pencerenin söylediği kimlik, yoksa paketinin kimliği.
pub fn any_id(hwnd: HWND) -> Option<String> {
    app_id(hwnd).or_else(|| package_id(hwnd))
}

/// Mağaza paketinden çalışan sürecin kimliği. Penceresi kendi kimliğini
/// söylemeyen uygulamalar (Claude gibi) için.
pub fn package_id(hwnd: HWND) -> Option<String> {
    package_of(crate::apps::process_of(hwnd))
}

pub fn package_of(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 256];
        let mut len = buffer.len() as u32;
        let result = GetApplicationUserModelId(process, &mut len, Some(PWSTR(buffer.as_mut_ptr())));
        let _ = CloseHandle(process);
        (result.is_ok() && len > 1).then(|| String::from_utf16_lossy(&buffer[..len as usize - 1]))
    }
}

pub fn exe_path(hwnd: HWND) -> Option<String> {
    process_path(crate::apps::process_of(hwnd))
}

pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        result.ok()?;
        Some(String::from_utf16_lossy(&buffer[..len as usize]))
    }
}

pub fn header(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // Satırlar yukarıdan aşağı.
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    }
}

const BYTES: usize = (SIZE_PX * SIZE_PX * 4) as usize;

fn shell_image(name: &str) -> Option<Image> {
    square(name, SIZE_PX, SIIGBF_ICONONLY, 1).map(Image::from_rgba8_premultiplied)
}

/// Dosyanın veya `shell:` adının simgesi. Windows hazır değilse kısa süre bekler;
/// arayüzün iş parçacığından çağrılmaz.
pub fn shell_pixels(name: &str, size: i32) -> Option<Pixels> {
    square(name, size, SIIGBF_ICONONLY, 3)
}

/// Resim dosyasının ortasından kare bir küçük görüntü.
pub fn thumbnail(path: &str, size: i32) -> Option<Pixels> {
    square(path, size, SIIGBF_CROPTOSQUARE, 1)
}

/// `E_PENDING`: kabuk simgeyi henüz hazırlamadı.
const E_PENDING: HRESULT = HRESULT(0x8000_000Au32 as i32);

fn get_image(factory: &IShellItemImageFactory, size: i32, flags: SIIGBF, tries: u32) -> Option<HBITMAP> {
    for attempt in 1..=tries {
        match unsafe { factory.GetImage(SIZE { cx: size, cy: size }, flags) } {
            Ok(bitmap) => return Some(bitmap),
            Err(e) if e.code() == E_PENDING && attempt < tries => std::thread::sleep(std::time::Duration::from_millis(25)),
            Err(_) => return None,
        }
    }
    None
}

fn square(name: &str, size: i32, flags: SIIGBF, tries: u32) -> Option<Pixels> {
    unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(name), None).ok()?;
        let bitmap = get_image(&factory, size, flags, tries)?;
        let dc = CreateCompatibleDC(None);
        let mut pixels = vec![0u8; (size * size * 4) as usize];
        let mut info = header(size, size);
        let rows = GetDIBits(dc, bitmap, 0, size as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        (rows == size).then(|| pixels_from(&pixels, size)).map(|p| if flags == SIIGBF_ICONONLY { plate(p) } else { p })
    }
}

/// Simge siyah ve beyaz zemine çizilir, aradaki fark saydamlığı verir. Böylece
/// saydamlık bilgisi olmayan eski simgeler de doğru çıkar.
pub fn pixels_of(icon: HICON) -> Option<Pixels> {
    let black = unsafe { draw_on(icon, 0x00)? };
    let white = unsafe { draw_on(icon, 0xff)? };
    let mut pixels = black;
    for (pixel, white) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(white.as_chunks::<4>().0) {
        pixel[3] = alpha([pixel[0], pixel[1], pixel[2]], [white[0], white[1], white[2]]);
    }
    pixels.iter().any(|b| *b != 0).then(|| pixels_from(&pixels, SIZE_PX))
}

fn alpha(on_black: [u8; 3], on_white: [u8; 3]) -> u8 {
    let see_through = (0..3).map(|i| on_white[i].saturating_sub(on_black[i])).max().unwrap_or(0);
    // Çarpılmış renk, saydamlıktan büyük olamaz.
    (255 - see_through).max(on_black.into_iter().max().unwrap_or(0))
}

unsafe fn draw_on(icon: HICON, background: u8) -> Option<Vec<u8>> {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut bits: *mut c_void = std::ptr::null_mut();
        let pixels = CreateDIBSection(Some(dc), &header(SIZE_PX, SIZE_PX), DIB_RGB_COLORS, &mut bits, None, 0).ok().and_then(|bitmap| {
            let old = SelectObject(dc, bitmap.into());
            std::ptr::write_bytes(bits.cast::<u8>(), background, BYTES);
            let drawn = DrawIconEx(dc, 0, 0, icon, SIZE_PX, SIZE_PX, 0, None, DI_NORMAL);
            let _ = GdiFlush();
            let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), BYTES).to_vec();
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap.into());
            drawn.ok().map(|()| pixels)
        });
        let _ = DeleteDC(dc);
        pixels
    }
}

/// Ekranda bu boyda duracak görüntü. Çizici küçültürken nokta atladığı için
/// kenarlar tırtıklı olmasın diye küçültme burada, alan ortalamasıyla yapılır.
/// Kare olmayan görüntünün ortası alınır. Büyütme yapılmaz.
pub fn fit(image: &Image, size: f32) -> Image {
    let size = (size * scale()).round() as u32;
    match image.to_rgba8_premultiplied() {
        Some(pixels) if pixels.width().min(pixels.height()) > size && size > 0 => Image::from_rgba8_premultiplied(shrink(&pixels, size)),
        _ => image.clone(),
    }
}

/// Barda duran simge: olağan hali, fare üstündeyken büyüyen halleri ve rengi.
#[derive(Clone, Default, PartialEq)]
pub struct Face {
    pub icon: Image,
    pub grown: Image,
    pub glow: slint::Color,
}

impl Face {
    pub fn of(image: &Image) -> Self {
        let Some(pixels) = image.to_rgba8_premultiplied().filter(|p| p.width() > 0) else { return Self::default() };
        Self { icon: fit(image, APP), grown: steps(|size| shrink(&pixels, size)), glow: glow(&pixels) }
    }

    /// Klasörün içindeki ilk dört uygulama.
    pub fn group(icons: &[Image]) -> Self {
        let side = |size: f32| (size * scale()).round() as u32;
        let icon = group(icons, side(APP));
        Self { glow: glow(&icon), icon: Image::from_rgba8_premultiplied(icon), grown: steps(|size| group(icons, size)) }
    }
}

/// `APP`ten büyük her boy, en büyüğünün eninde kareler halinde alt alta.
fn steps(draw: impl Fn(u32) -> Pixels) -> Image {
    let sizes: Vec<u32> = (APP as u32 + 1..=GROWN).map(|size| (size as f32 * scale()).round() as u32).collect();
    let side = sizes[sizes.len() - 1];
    let mut whole = Pixels::new(side, side * sizes.len() as u32);
    for (i, size) in sizes.iter().enumerate() {
        let step = draw(*size);
        let rows = whole.make_mut_slice().chunks_mut(side as usize).skip(i * side as usize);
        for (to, from) in rows.zip(step.as_slice().chunks(*size as usize)) {
            to[..from.len()].copy_from_slice(from);
        }
    }
    Image::from_rgba8_premultiplied(whole)
}

/// Simgenin baskın rengi, koyu ve açık zeminde görünecek parlaklıkta.
fn glow(pixels: &Pixels) -> slint::Color {
    let tone = crate::palette::from_pixels(pixels.as_slice().iter().filter(|p| p.a > 200).map(|p| [p.r, p.g, p.b]));
    let [r, g, b] = tone.glow();
    slint::Color::from_rgb_u8(r, g, b)
}

/// En çok dört küçük simge, `side` boyunda tek bir simgede.
fn group(icons: &[Image], side: u32) -> Pixels {
    let small = (if icons.len() == 1 { 14.0 } else { 10.0 } / APP * side as f32).round() as u32;
    let mut whole = Pixels::new(side, side);
    for (i, icon) in icons.iter().take(4).enumerate() {
        let Some(pixels) = icon.to_rgba8_premultiplied().filter(|p| p.width() > 0) else { continue };
        let pixels = shrink(&pixels, small);
        let end = side - small;
        let (left, top) = match (icons.len(), i) {
            (1, _) => (end / 2, end / 2),
            (2, i) => (end * i as u32, end / 2),
            (_, i) => (end * (i as u32 % 2), end * (i as u32 / 2)),
        };
        for y in 0..small {
            let to = ((top + y) * side + left) as usize;
            let from = (y * small) as usize;
            whole.make_mut_slice()[to..to + small as usize].copy_from_slice(&pixels.as_slice()[from..from + small as usize]);
        }
    }
    whole
}

fn scale() -> f32 {
    crate::monitors::primary().map_or(1.0, |m| m.scale())
}

fn shrink(from: &Pixels, size: u32) -> Pixels {
    let (width, height) = (from.width(), from.height());
    let side = width.min(height);
    let (left, top) = ((width - side) / 2, (height - side) / 2);
    let step = side as f32 / size as f32;
    // Hedef noktanın kapladığı kaynak noktalar ve payları.
    let spans: Vec<Vec<(u32, f32)>> = (0..size)
        .map(|i| {
            let (start, end) = (i as f32 * step, ((i + 1) as f32 * step).min(side as f32));
            (start as u32..end.ceil() as u32).map(|p| (p, end.min(p as f32 + 1.0) - start.max(p as f32))).collect()
        })
        .collect();
    let source = from.as_slice();
    let mut to = Pixels::new(size, size);
    for (at, pixel) in to.make_mut_slice().iter_mut().enumerate() {
        let mut sum = [0f32; 4];
        let mut weight = 0f32;
        for (y, share_y) in &spans[at / size as usize] {
            for (x, share_x) in &spans[at % size as usize] {
                let p = source[((top + y) * width + left + x) as usize];
                let share = share_x * share_y;
                weight += share;
                for (total, value) in sum.iter_mut().zip([p.r, p.g, p.b, p.a]) {
                    *total += value as f32 * share;
                }
            }
        }
        let [r, g, b, a] = sum.map(|v| (v / weight).round() as u8);
        *pixel = Rgba8Pixel { r, g, b, a };
    }
    to
}

/// Windows bazı simgeleri saydamlığıyla çarpılmış verir, bazılarını çarpılmamış.
/// Rengi saydamlığını aşan bir nokta varsa çarpılmamıştır; öyle çizilirse
/// kenarlarda taşan renkler belirir.
fn pixels_from(bgra: &[u8], size: i32) -> Pixels {
    let pixels = bgra.as_chunks::<4>().0;
    let raw = pixels.iter().any(|&[b, g, r, a]| r.max(g).max(b) > a.saturating_add(2));
    let opaque = raw && pixels.iter().all(|p| p[3] == 0);
    let mut buffer = Pixels::new(size as u32, size as u32);
    for (to, &[b, g, r, a]) in buffer.make_mut_slice().iter_mut().zip(pixels) {
        let a = if opaque { 255 } else { a };
        let by = |c: u8| if raw { ((c as u32 * a as u32 + 127) / 255) as u8 } else { c };
        *to = Rgba8Pixel { r: by(r), g: by(g), b: by(b), a };
    }
    buffer
}

/// Başka yerden hazır gelen simge de her temada görünsün.
pub fn visible(image: Image) -> Image {
    image.to_rgba8_premultiplied().filter(|p| p.width() > 0).map_or(image, |p| Image::from_rgba8_premultiplied(rim(p)))
}

/// Bembeyaz simge açık temada, simsiyah simge koyu temada kaybolur. Öyle olan
/// simgeye yakışan zeminin tonu: beyaza siyah (0), siyaha beyaz (255).
fn ink(pixels: &Pixels) -> Option<u32> {
    let (mut full, mut pale, mut dark) = (0, 0, 0);
    for p in pixels.as_slice().iter().filter(|p| p.a > 128) {
        full += 1;
        pale += (p.r.min(p.g).min(p.b) as u32 * 100 >= p.a as u32 * 88) as usize;
        dark += (p.r.max(p.g).max(p.b) as u32 * 100 <= p.a as u32 * 22) as usize;
    }
    let most = full * 97 / 100;
    if pale > most {
        Some(0)
    } else if dark > most {
        Some(255)
    } else {
        None
    }
}

/// Tek renk uygulama simgesi (ChatGPT'ninki gibi), ters renkte yuvarlak köşeli
/// bir zemine oturur. Gölge, ince çizgilerin arasını doldurup logoyu bozardı.
fn plate(pixels: Pixels) -> Pixels {
    let Some(ink) = ink(&pixels) else { return pixels };
    let side = pixels.width().min(pixels.height());
    let at = |i: usize| (i as u32 % pixels.width(), i as u32 / pixels.width());
    let drawn: Vec<(u32, u32)> = pixels.as_slice().iter().enumerate().filter(|(_, p)| p.a > 24).map(|(i, _)| at(i)).collect();
    // Zaten dolu bir kare olan simgenin kendi zemini vardır.
    if drawn.len() * 10 > pixels.as_slice().len() * 9 || drawn.is_empty() {
        return pixels;
    }
    let ends = |of: fn(&(u32, u32)) -> u32| (drawn.iter().map(of).min().unwrap_or(0), drawn.iter().map(of).max().unwrap_or(0) + 1);
    let ((left, right), (top, bottom)) = (ends(|p| p.0), ends(|p| p.1));
    // Çizimin kendisi, boş kenarları olmadan, bir karenin ortasında.
    let (wide, high) = (right - left, bottom - top);
    let square = wide.max(high);
    let mut mark = Pixels::new(square, square);
    for y in 0..high {
        let to = ((y + (square - high) / 2) * square + (square - wide) / 2) as usize;
        let from = ((top + y) * pixels.width() + left) as usize;
        mark.make_mut_slice()[to..to + wide as usize].copy_from_slice(&pixels.as_slice()[from..from + wide as usize]);
    }
    let size = (side * 74 / 100).clamp(1, square);
    let mark = shrink(&mark, size);
    let mut out = Pixels::new(side, side);
    let (half, radius) = (side as f32 / 2.0, side as f32 * 0.24);
    let start = (side - size) / 2;
    let ground = if ink == 0 { [24u32, 24, 28] } else { [244, 244, 246] };
    for (i, to) in out.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (i as u32 % side, i as u32 / side);
        // Yuvarlak köşeli karenin kenarına uzaklık; kenar noktaları yarı saydam.
        let far = |v: u32| ((v as f32 + 0.5 - half).abs() - (half - radius)).max(0.0);
        let cover = ((radius - far(x).hypot(far(y)) + 0.5).clamp(0.0, 1.0) * 255.0) as u32;
        let over = if (start..start + size).contains(&x) && (start..start + size).contains(&y) {
            mark.as_slice()[((y - start) * size + x - start) as usize]
        } else {
            Rgba8Pixel::default()
        };
        let mix = |top: u8, ground: u32| (top as u32 + ground * cover / 255 * (255 - over.a as u32) / 255).min(255) as u8;
        *to = Rgba8Pixel { r: mix(over.r, ground[0]), g: mix(over.g, ground[1]), b: mix(over.b, ground[2]), a: mix(over.a, 255) };
    }
    out
}

/// Tepsinin küçük simgelerine zemin sığmaz; tek renk olanın çevresine ters
/// renkte ince bir gölge girer. Kendi zemininde gölge görünmez.
pub fn rim(pixels: Pixels) -> Pixels {
    let Some(ink) = ink(&pixels) else { return pixels };
    let (width, height) = (pixels.width() as usize, pixels.height() as usize);
    let from = pixels.as_slice();
    let reach = (width / 24).max(1);
    let mut out = pixels.clone();
    for (i, to) in out.make_mut_slice().iter_mut().enumerate().filter(|(i, _)| from[*i].a < 255) {
        let (x, y) = (i % width, i / width);
        let rows = y.saturating_sub(reach)..=(y + reach).min(height - 1);
        let near = rows.flat_map(|y| &from[y * width + x.saturating_sub(reach)..=y * width + (x + reach).min(width - 1)]).map(|p| p.a).max().unwrap_or(0);
        let shade = near as u32 * 6 / 10 * (255 - to.a as u32) / 255;
        let add = |c: u8| (c as u32 + shade * ink / 255).min(255) as u8;
        *to = Rgba8Pixel { r: add(to.r), g: add(to.g), b: add(to.b), a: (to.a as u32 + shade).min(255) as u8 };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Pixels, Rgba8Pixel, alpha, pixels_from, plate, rim, shrink};

    #[test]
    fn white_icons_get_a_dark_rim_and_colored_ones_stay() {
        let dot = |color: Rgba8Pixel| {
            let mut pixels = Pixels::new(5, 5);
            pixels.make_mut_slice()[12] = color;
            pixels
        };
        let white = rim(dot(Rgba8Pixel::new(255, 255, 255, 255)));
        assert_eq!(white.as_slice()[12], Rgba8Pixel::new(255, 255, 255, 255));
        assert_eq!((white.as_slice()[11], white.as_slice()[0].a), (Rgba8Pixel::new(0, 0, 0, 153), 0));
        assert_eq!(rim(dot(Rgba8Pixel::new(0, 0, 0, 255))).as_slice()[13], Rgba8Pixel::new(153, 153, 153, 153));
        assert_eq!(rim(dot(Rgba8Pixel::new(200, 30, 30, 255))).as_slice()[11].a, 0);
    }

    #[test]
    fn one_colored_app_icons_sit_on_a_plate() {
        let ring = |c: u8| {
            let mut pixels = Pixels::new(48, 48);
            for (i, p) in pixels.make_mut_slice().iter_mut().enumerate() {
                let far = (i as f32 % 48.0 - 23.5).hypot((i / 48) as f32 - 23.5);
                *p = if (16.0..20.0).contains(&far) { Rgba8Pixel::new(c, c, c, 255) } else { Rgba8Pixel::default() };
            }
            pixels
        };
        let middle = 24 * 48 + 24;
        let white = plate(ring(255));
        assert_eq!((white.width(), white.as_slice()[middle]), (48, Rgba8Pixel::new(24, 24, 28, 255)));
        assert_eq!(white.as_slice()[0].a, 0);
        assert!(white.as_slice().iter().any(|p| p.r == 255));
        assert_eq!(plate(ring(0)).as_slice()[middle], Rgba8Pixel::new(244, 244, 246, 255));
        // Renkli simge ve kendi zemini olan simge olduğu gibi kalır.
        assert_eq!(plate(ring(120)).as_slice(), ring(120).as_slice());
        let mut full = Pixels::new(48, 48);
        full.make_mut_slice().fill(Rgba8Pixel::new(255, 255, 255, 255));
        assert_eq!(plate(full.clone()).as_slice(), full.as_slice());
    }

    /// Bu bilgisayardaki uygulama simgeleri, 48 noktalık kareler halinde ham RGBA.
    #[test]
    #[ignore = "gerçek simgeleri dosyaya yazar"]
    fn write_real_icons() {
        let (send, receive) = std::sync::mpsc::channel();
        crate::catalog::programs(move |programs| send.send(programs).unwrap());
        let names = receive.recv().unwrap().into_iter().map(|p| format!("shell:AppsFolder\\{}", p.id)).collect();
        let (send, receive) = std::sync::mpsc::channel();
        crate::catalog::icons(names, move |_, pixels| send.send(pixels).unwrap());
        let bytes: Vec<u8> = receive.iter().flatten().flat_map(|p| p.as_slice().iter().flat_map(|p| [p.r, p.g, p.b, p.a]).collect::<Vec<u8>>()).collect();
        std::fs::write(std::env::var("SOLIS_OUT").unwrap(), bytes).unwrap();
    }

    #[test]
    fn colors_never_exceed_their_alpha() {
        let first = |bgra: [u8; 4]| pixels_from(&[bgra, [0; 4], [0; 4], [0; 4]].concat(), 2).as_slice()[0];
        assert_eq!(first([255, 100, 0, 128]), Rgba8Pixel { r: 0, g: 50, b: 128, a: 128 });
        assert_eq!(first([60, 100, 0, 128]), Rgba8Pixel { r: 0, g: 100, b: 60, a: 128 });
        assert_eq!(first([60, 100, 0, 0]), Rgba8Pixel { r: 0, g: 100, b: 60, a: 255 });
    }

    #[test]
    fn shrinking_averages_and_crops_the_middle() {
        let mut wide = Pixels::new(8, 4);
        for (i, p) in wide.make_mut_slice().iter_mut().enumerate() {
            let inside = (2..6).contains(&(i % 8));
            *p = Rgba8Pixel { r: if i % 2 == 0 { 200 } else { 100 }, g: if inside { 0 } else { 255 }, b: 9, a: 255 };
        }
        let small = shrink(&wide, 2);
        assert_eq!((small.width(), small.height()), (2, 2));
        assert!(small.as_slice().iter().all(|p| *p == Rgba8Pixel { r: 150, g: 0, b: 9, a: 255 }));
        assert_eq!(shrink(&wide, 3).as_slice()[4].b, 9);
    }

    #[test]
    fn alpha_comes_from_the_difference_between_backgrounds() {
        assert_eq!(alpha([0, 0, 0], [255, 255, 255]), 0);
        assert_eq!(alpha([10, 200, 30], [10, 200, 30]), 255);
        assert_eq!(alpha([64, 0, 0], [191, 127, 127]), 128);
    }
}
