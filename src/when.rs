//! Yazının içindeki gün ve saat: "yarın 15.00 dişçi", "cuma raporu gönder",
//! "3 ocak bilet al", "2 saat sonra fırını kapat".

use crate::calendar::Date;
use crate::matching::fold;

const DAY: i64 = 1440;

#[derive(Debug, Default, PartialEq)]
pub struct When {
    /// Gün ve saat sözleri çıkınca kalan yazı.
    pub text: String,
    pub day: Option<Date>,
    /// Gece yarısından beri dakika.
    pub minute: Option<u32>,
}

/// Türkçe ve İngilizce adlar her dilde anlaşılır, ötekiler Windows'tan sorulur.
const WEEK: [[&str; 2]; 7] = [["pazartesi", "monday"], ["sali", "tuesday"], ["carsamba", "wednesday"], ["persembe", "thursday"], ["cuma", "friday"], ["cumartesi", "saturday"], ["pazar", "sunday"]];
const MONTHS: [[&str; 2]; 12] = [
    ["ocak", "january"], ["subat", "february"], ["mart", "march"], ["nisan", "april"], ["mayis", "may"], ["haziran", "june"],
    ["temmuz", "july"], ["agustos", "august"], ["eylul", "september"], ["ekim", "october"], ["kasim", "november"], ["aralik", "december"],
];

/// "15:00", "9.30", "15:00'te", "3pm". Tek sayı saat sayılmaz.
pub fn clock(word: &str) -> Option<u32> {
    let word = word.trim_end_matches(',').split(['\'', '’']).next()?.to_lowercase();
    let (word, half) = match (word.strip_suffix("am"), word.strip_suffix("pm")) {
        (Some(rest), _) => (rest.to_owned(), Some(0)),
        (_, Some(rest)) => (rest.to_owned(), Some(12)),
        _ => (word, None),
    };
    let digits = |t: &str| (!t.is_empty() && t.len() <= 2 && t.bytes().all(|b| b.is_ascii_digit())).then(|| t.parse::<u32>().ok()).flatten();
    let (hour, minute) = match word.split_once([':', '.']) {
        Some((h, m)) if m.len() == 2 => (digits(h)?, digits(m)?),
        None if half.is_some() => (digits(&word)?, 0),
        _ => return None,
    };
    let hour = match half {
        Some(_) if !(1..=12).contains(&hour) => return None,
        Some(add) => hour % 12 + add,
        None => hour,
    };
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

fn number(word: &str) -> Option<u32> {
    (word.len() <= 3 && word.bytes().all(|b| b.is_ascii_digit())).then(|| word.parse().ok()).flatten()
}

fn weekday(word: &str, names: &[String]) -> Option<i64> {
    // "cumaya", "salı", "pazartesiye": yönelme eki de olur.
    let bare = |name: &str| word == name || word.strip_prefix(name).is_some_and(|end| matches!(end, "ya" | "ye" | "a" | "e" | "yi" | "i"));
    WEEK.iter().position(|day| day.iter().any(|name| bare(name))).or_else(|| names.iter().position(|name| word == name)).map(|i| i as i64)
}

fn month(word: &str, names: &[String]) -> Option<u32> {
    let bare = |name: &str| word == name || word.strip_prefix(name).is_some_and(|end| matches!(end, "ta" | "te" | "da" | "de"));
    MONTHS.iter().position(|m| m.iter().any(|name| bare(name))).or_else(|| names.iter().position(|name| word == name)).map(|i| i as u32 + 1)
}

/// `now`: bugün gece yarısından beri dakika.
pub fn read(text: &str, today: Date, now: u32) -> When {
    let words: Vec<&str> = text.split_whitespace().collect();
    let folded: Vec<String> = words.iter().map(|w| fold(w.trim_end_matches(','))).collect();
    let monday = today.add_days(-today.weekday());
    let days: Vec<String> = (0..7).map(|i| fold(&monday.add_days(i).format("dddd"))).collect();
    let months: Vec<String> = (1..=12).map(|m| fold(&Date::new(today.year, m, 1).format("MMMM"))).collect();
    let near = [(0, "bugun", "today", crate::lang::tr("bugün")), (1, "yarin", "tomorrow", crate::lang::tr("yarın"))];
    let at = |i: usize| folded.get(i).map_or("", String::as_str);
    let later = |i: usize| matches!(at(i), "sonra" | "sonraya" | "later");

    let mut found = When::default();
    let mut week = 0;
    let mut kept = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let word = at(i);
        let mut used = 0;
        if found.minute.is_none() {
            if let Some(minute) = clock(words[i]) {
                (found.minute, used) = (Some(minute), 1);
            } else if matches!(word, "saat" | "at") {
                let next = at(i + 1).split(['\'', '’']).next().unwrap_or_default();
                if let Some(minute) = words.get(i + 1).and_then(|w| clock(w)).or_else(|| number(next).filter(|h| *h < 24).map(|h| h * 60)) {
                    (found.minute, used) = (Some(minute), 2);
                }
            }
        }
        if used == 0 && found.day.is_none() {
            if let Some((add, ..)) = near.iter().find(|(_, tr, en, own)| word == *tr || word == *en || word == fold(own)) {
                (found.day, used) = (Some(today.add_days(*add)), 1);
            } else if matches!(word, "obur" | "ertesi") && at(i + 1) == "gun" {
                (found.day, used) = (Some(today.add_days(2)), 2);
            } else if word == "haftaya" {
                (week, used) = (7, 1);
            } else if word == "next" && at(i + 1) == "week" {
                (week, used) = (7, 2);
            } else if let Some(day) = weekday(word, &days) {
                // Bugünün adı söylenmişse gelecek haftaki.
                let ahead = (day - today.weekday() - 1).rem_euclid(7) + 1;
                found.day = Some(if week > 0 { monday.add_days(7 + day) } else { today.add_days(ahead) });
                week = 0;
                used = if matches!(at(i + 1), "gunu" | "gunune") { 2 } else { 1 };
            } else {
                let pair = number(word).zip(month(at(i + 1), &months)).or_else(|| number(at(i + 1)).zip(month(word, &months)));
                let date = pair.map(|(day, month)| Date::new(today.year, month, day)).filter(|d| Date::parse(&d.iso()) == Some(*d));
                if let Some(date) = date {
                    // Geçmiş gün gelecek yılındır.
                    let next = Date { year: date.year + 1, ..date };
                    (found.day, used) = (Some(if date < today && Date::parse(&next.iso()).is_some() { next } else { date }), 2);
                }
            }
        }
        // "2 saat sonra", "10 dk sonra", "3 gün sonra"
        if used == 0 && found.day.is_none() && found.minute.is_none() && later(i + 2) {
            if let Some(count) = number(word).map(i64::from) {
                let minutes = match at(i + 1) {
                    "dk" | "dakika" | "minutes" | "min" => Some(count),
                    "saat" | "hours" | "hour" => Some(count * 60),
                    _ => None,
                };
                let days = match at(i + 1) {
                    "gun" | "days" | "day" => Some(count),
                    "hafta" | "weeks" | "week" => Some(count * 7),
                    _ => None,
                };
                if let Some(minutes) = minutes {
                    let at = now as i64 + minutes;
                    (found.day, found.minute, used) = (Some(today.add_days(at.div_euclid(DAY))), Some(at.rem_euclid(DAY) as u32), 3);
                } else if let Some(days) = days {
                    (found.day, used) = (Some(today.add_days(days)), 3);
                }
            }
        }
        if used == 0 {
            kept.push(words[i]);
            used = 1;
        }
        i += used;
    }
    if week > 0 && found.day.is_none() {
        found.day = Some(today.add_days(week));
    }
    found.text = kept.join(" ");
    if found.text.is_empty() {
        // Yalnızca gün yazılmış: işin kendisi odur.
        return When { text: words.join(" "), ..Default::default() };
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 27 Aralık 2026 pazar, 17.30.
    fn at(text: &str) -> (String, Option<String>, Option<u32>) {
        let when = read(text, Date::new(2026, 12, 27), 17 * 60 + 30);
        (when.text, when.day.map(Date::iso), when.minute)
    }

    #[test]
    fn days_and_times_are_understood() {
        let day = |d: &str| Some(d.to_owned());
        assert_eq!(at("yarın 15.00 dişçi"), ("dişçi".into(), day("2026-12-28"), Some(900)));
        assert_eq!(at("Dişçi yarın saat 15'te"), ("Dişçi".into(), day("2026-12-28"), Some(900)));
        assert_eq!(at("cuma günü raporu gönder"), ("raporu gönder".into(), day("2027-01-01"), None));
        assert_eq!(at("yarın 9:00 ·"), ("·".into(), day("2026-12-28"), Some(540)));
        assert_eq!(at("pazar 9:05 yürüyüş"), ("yürüyüş".into(), day("2027-01-03"), Some(545)));
        assert_eq!(at("haftaya salı toplantı"), ("toplantı".into(), day("2026-12-29"), None));
        assert_eq!(at("haftaya toplantı"), ("toplantı".into(), day("2027-01-03"), None));
        assert_eq!(at("3 ocak bilet al"), ("bilet al".into(), day("2027-01-03"), None));
        assert_eq!(at("dentist tomorrow 3pm"), ("dentist".into(), day("2026-12-28"), Some(900)));
        assert_eq!(at("7 saat sonra ilaç"), ("ilaç".into(), day("2026-12-28"), Some(30)));
        assert_eq!(at("3 gün sonra kargo"), ("kargo".into(), day("2026-12-30"), None));
    }

    #[test]
    fn ordinary_words_are_left_alone() {
        for text in ["2 ekmek al", "saat tamiri", "25:00 olmaz", "31 şubat olmaz", "yarınki sınav", "3.1 sürümü", "yarın"] {
            assert_eq!(at(text), (text.into(), None, None), "{text}");
        }
    }
}
