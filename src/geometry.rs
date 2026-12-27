//! Barın ekrandaki yerinin hesabı. Win32 çağrısı içermez.

use crate::config::Edge;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    /// Ortak alanları var mı? Yalnızca kenarları değiyorsa yoktur.
    pub fn overlaps(self, other: Self) -> bool {
        self.left < other.right && other.left < self.right && self.top < other.bottom && other.top < self.bottom
    }

    /// Bu yer ekranın o kenarına dayanıyor mu?
    pub fn touches(self, screen: Self, edge: Edge) -> bool {
        match edge {
            Edge::Top => self.top <= screen.top,
            Edge::Bottom => self.bottom >= screen.bottom,
            Edge::Left => self.left <= screen.left,
            Edge::Right => self.right >= screen.right,
        }
    }

    /// Barla pencerelere kalan alan arasında boşluk var mı?
    pub fn gap(self, work: Self, edge: Edge) -> bool {
        match edge {
            Edge::Top => work.top > self.bottom,
            Edge::Bottom => work.bottom < self.top,
            Edge::Left => work.left > self.right,
            Edge::Right => work.right < self.left,
        }
    }
}

/// %100 ölçekteki yüksekliği ekranın ölçeğine çevirir.
pub fn scale(height: u32, dpi: u32) -> i32 {
    ((height * dpi + 48) / 96) as i32
}

/// `area` içinde, verilen kenara yapışık `height` piksellik şerit.
pub fn strip(area: Rect, edge: Edge, height: i32) -> Rect {
    match edge {
        Edge::Top => Rect { bottom: area.top + height, ..area },
        Edge::Bottom => Rect { top: area.bottom - height, ..area },
        Edge::Left => Rect { right: area.left + height, ..area },
        Edge::Right => Rect { left: area.right - height, ..area },
    }
}

/// Barın yanında açılan pencerenin sol üst köşesi ve içeriğin pencerenin üstüne
/// mi altına mı yaslanacağı.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
    pub from_top: bool,
}

/// Barın yanında açılan pencereye kalan en ve boy; `gap` dört yanda boş kalır.
pub fn room(screen: Rect, bar: Rect, edge: Edge, gap: i32) -> (i32, i32) {
    let (wide, tall) = match edge {
        Edge::Top => (screen.right - screen.left, screen.bottom - bar.bottom),
        Edge::Bottom => (screen.right - screen.left, bar.top - screen.top),
        Edge::Left => (screen.right - bar.right, bar.bottom - bar.top),
        Edge::Right => (bar.left - screen.left, bar.bottom - bar.top),
    };
    ((wide - 2 * gap).max(1), (tall - 2 * gap).max(1))
}

/// `center`: açan widget'ın bar boyunca ortası. `gap` bara, `margin` barın iki
/// ucuna uzaklık. `reach`: dik barda pencere widget'ın ortasından bu kadar önce
/// başlar; yoksa ortası widget'ın hizasına gelir.
pub fn beside(bar: Rect, edge: Edge, center: i32, (width, height): (i32, i32), gap: i32, margin: i32, reach: Option<i32>) -> Spot {
    let inside = |at: i32, size: i32, length: i32| at.min(length - size - margin).max(margin);
    if !edge.is_upright() {
        let x = bar.left + inside(center - width / 2, width, bar.right - bar.left);
        let y = if edge == Edge::Top { bar.bottom + gap } else { bar.top - height - gap };
        return Spot { x, y, from_top: edge == Edge::Top };
    }
    let x = if edge == Edge::Left { bar.right + gap } else { bar.left - width - gap };
    let length = bar.bottom - bar.top;
    let from_top = center * 2 <= length;
    let y = match reach {
        None => inside(center - height / 2, height, length),
        Some(reach) if from_top => inside(center - reach, height, length),
        // Sığmayan pencerenin içeriği alta yaslıdır; altı ekranda kalsın.
        Some(reach) => (center + reach - height).max(margin).min(length - height - margin),
    };
    Spot { x, y: bar.top + y, from_top }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };

    #[test]
    fn bar_overlaps_free_space_only_when_its_space_is_not_kept() {
        let screen = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };
        let bar = strip(screen, Edge::Bottom, 42);
        assert!(!bar.overlaps(Rect { bottom: 1038, ..screen }));
        assert!(bar.overlaps(Rect { top: 42, ..screen }));
    }

    #[test]
    fn a_bar_left_hanging_is_noticed() {
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            assert!(strip(SCREEN, edge, 45).touches(SCREEN, edge));
            assert!(!strip(SCREEN, edge, 45).gap(SCREEN, edge));
        }
        assert!(strip(SCREEN, Edge::Bottom, 45).gap(Rect { bottom: 987, ..SCREEN }, Edge::Bottom));
        let above_the_taskbar = strip(Rect { bottom: 1032, ..SCREEN }, Edge::Bottom, 45);
        assert!(!above_the_taskbar.touches(SCREEN, Edge::Bottom));
    }

    #[test]
    fn strip_sticks_to_the_edge() {
        assert_eq!(strip(SCREEN, Edge::Top, 44), Rect { bottom: 44, ..SCREEN });
        assert_eq!(strip(SCREEN, Edge::Bottom, 44), Rect { top: 1036, ..SCREEN });
    }

    #[test]
    fn strip_stays_above_the_windows_taskbar() {
        let free = Rect { bottom: 1032, ..SCREEN };
        assert_eq!(strip(free, Edge::Bottom, 44), Rect { top: 988, bottom: 1032, ..SCREEN });
    }

    #[test]
    fn height_follows_display_scale() {
        assert_eq!(scale(44, 96), 44);
        assert_eq!(scale(44, 120), 55);
        assert_eq!(scale(44, 144), 66);
    }

    #[test]
    fn side_bars_cling_to_their_edge() {
        let screen = Rect { left: 100, top: 0, right: 2020, bottom: 1080 };
        assert_eq!(strip(screen, Edge::Left, 64), Rect { right: 164, ..screen });
        assert_eq!(strip(screen, Edge::Right, 64), Rect { left: 1956, ..screen });
    }

    #[test]
    fn popups_get_what_is_left_beside_the_bar() {
        let left = |edge| room(SCREEN, strip(SCREEN, edge, 80), edge, 10);
        assert_eq!([Edge::Top, Edge::Bottom].map(left), [(1900, 980); 2]);
        assert_eq!([Edge::Left, Edge::Right].map(left), [(1820, 1060); 2]);
    }

    #[test]
    fn popups_open_beside_the_bar_and_stay_on_the_screen() {
        let screen = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };
        let spot = |edge, center, size, reach| {
            let s = beside(strip(screen, edge, 60), edge, center, size, 8, 10, reach);
            (s.x, s.y, s.from_top)
        };
        assert_eq!(spot(Edge::Bottom, 960, (300, 200), Some(20)), (810, 812, false));
        assert_eq!(spot(Edge::Top, 5, (300, 200), Some(20)), (10, 68, true));
        assert_eq!(spot(Edge::Bottom, 1900, (300, 200), None), (1610, 812, false));
        assert_eq!(spot(Edge::Left, 100, (300, 200), Some(20)), (68, 80, true));
        assert_eq!(spot(Edge::Right, 1000, (300, 200), Some(20)), (1552, 820, false));
        assert_eq!(spot(Edge::Right, 1075, (300, 200), Some(20)), (1552, 870, false));
        assert_eq!(spot(Edge::Left, 540, (300, 200), None), (68, 440, true));
        // Ekrandan uzun pencere: içeriğin yaslandığı uç görünür kalır.
        assert_eq!(spot(Edge::Left, 100, (300, 1200), Some(20)).1, 10);
        assert_eq!(spot(Edge::Left, 900, (300, 1200), Some(20)).1, 1080 - 1200 - 10);
    }
}
