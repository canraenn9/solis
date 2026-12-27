//! Takvim hesabı. Hafta pazartesi başlar.

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Date {
    pub fn new(year: i32, month: u32, day: u32) -> Self {
        Self { year, month, day }
    }

    pub fn today() -> Self {
        let now = unsafe { GetLocalTime() };
        Self::new(now.wYear as i32, now.wMonth as u32, now.wDay as u32)
    }

    /// 1970-01-01'den bu yana geçen gün (Hinnant'ın civil_from_days yöntemi).
    pub fn to_days(self) -> i64 {
        let y = self.year as i64 - (self.month <= 2) as i64;
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let mp = (self.month as i64 + 9) % 12;
        let doy = (153 * mp + 2) / 5 + self.day as i64 - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }

    pub fn from_days(days: i64) -> Self {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        Self::new((yoe + era * 400 + (month <= 2) as i64) as i32, month as u32, (doy - (153 * mp + 2) / 5 + 1) as u32)
    }

    /// 0 pazartesi, 6 pazar.
    pub fn weekday(self) -> i64 {
        (self.to_days() + 3).rem_euclid(7)
    }

    pub fn add_days(self, days: i64) -> Self {
        Self::from_days(self.to_days() + days)
    }

    /// Ayın ilk gününü `months` ay kaydırır.
    pub fn shift_month(self, months: i32) -> Self {
        let index = self.year * 12 + self.month as i32 - 1 + months;
        Self::new(index.div_euclid(12), index.rem_euclid(12) as u32 + 1, 1)
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.splitn(3, '-');
        let date = Self::new(parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        // 31 Şubat gibi olmayan günleri eler.
        ((1..=12).contains(&date.month) && Self::from_days(date.to_days()) == date).then_some(date)
    }

    pub fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Windows'un bölge ayarındaki dille, örneğin "MMMM yyyy".
    pub fn format(self, pattern: &str) -> String {
        let time = SYSTEMTIME {
            wYear: self.year as u16,
            wMonth: self.month as u16,
            wDay: self.day as u16,
            ..Default::default()
        };
        crate::lang::date(&time, pattern)
    }
}

/// 1970'ten beri saniye → posta başlığındaki tarih.
pub fn mail_date(seconds: i64) -> String {
    let date = Date::from_days(seconds.div_euclid(86_400));
    let clock = seconds.rem_euclid(86_400);
    let day = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][date.weekday() as usize];
    let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][date.month as usize - 1];
    format!("{day}, {} {month} {} {:02}:{:02}:{:02} +0000", date.day, date.year, clock / 3600, clock / 60 % 60, clock % 60)
}

/// Bir anın kısa yazılışı: bugünse saati, değilse günü.
pub fn when(seconds: i64) -> String {
    let ticks = (seconds + 11_644_473_600).max(0) as u64 * 10_000_000;
    let time = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        if FileTimeToSystemTime(&time, &mut utc).is_err() || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err() {
            return String::new();
        }
    }
    let date = Date::new(local.wYear as i32, local.wMonth as u32, local.wDay as u32);
    if date == Date::today() { format!("{:02}:{:02}", local.wHour, local.wMinute) } else { date.format("d MMM") }
}

/// Ayın takvim sayfası: pazartesiyle başlayan 6 hafta.
pub fn page(month: Date) -> [Date; 42] {
    let first = Date { day: 1, ..month };
    let start = first.to_days() - first.weekday();
    std::array::from_fn(|i| Date::from_days(start + i as i64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_round_trip() {
        assert_eq!(Date::new(1970, 1, 1).to_days(), 0);
        for days in [-1, 0, 58, 59, 60, 11_016, 20_811, 47_541] {
            assert_eq!(Date::from_days(days).to_days(), days);
        }
        assert_eq!(Date::new(2024, 2, 28).add_days(1), Date::new(2024, 2, 29));
        assert_eq!(Date::new(2026, 12, 31).add_days(1), Date::new(2027, 1, 1));
    }

    #[test]
    fn weekdays_start_on_monday() {
        assert_eq!(Date::new(2026, 12, 24).weekday(), 3); // Perşembe
        assert_eq!(Date::new(2026, 12, 28).weekday(), 0);
    }

    #[test]
    fn page_covers_the_month() {
        let page = page(Date::new(2026, 12, 24));
        assert_eq!(page[0], Date::new(2026, 11, 30));
        assert_eq!(page[1], Date::new(2026, 12, 1));
        assert_eq!(page[41], Date::new(2027, 1, 10));
    }

    #[test]
    fn months_shift_over_the_year() {
        assert_eq!(Date::new(2026, 12, 24).shift_month(1), Date::new(2027, 1, 1));
        assert_eq!(Date::new(2026, 1, 31).shift_month(-1), Date::new(2025, 12, 1));
    }

    #[test]
    fn impossible_dates_are_rejected() {
        assert_eq!(Date::parse("2026-02-31"), None);
        assert_eq!(Date::parse("2026-13-01"), None);
        assert_eq!(Date::parse(&Date::new(2026, 12, 24).iso()), Some(Date::new(2026, 12, 24)));
    }
}
