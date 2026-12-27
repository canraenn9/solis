//! Oyun mağazalarının herkese açık listeleri: Epic Games'in bedava verdikleri ve
//! Steam'in indirimleri. Hesaba bağlanılmaz; tıklanan oyun tarayıcıda, mağazanın
//! kendi sayfasında açılır.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use windows::Win32::Globalization::GetUserDefaultGeoName;

use crate::calendar::Date;
use crate::config::Language;
use crate::lang::current;
use crate::{finance, http};

const EPIC_PAGE: &str = "https://store.epicgames.com/free-games";

/// Bedava verilen oyun. Zamanlar 1970'ten beri geçen dakika, dünya saatiyle.
#[derive(Clone, Debug, PartialEq)]
pub struct Gift {
    pub title: String,
    pub link: String,
    pub from: i64,
    pub until: i64,
}

impl Gift {
    pub fn is_open(&self, now: i64) -> bool {
        self.from <= now
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Deal {
    pub title: String,
    pub link: String,
    pub percent: u32,
    pub price: String,
    pub before: String,
}

/// 1970'ten beri geçen dakika, dünya saatiyle.
pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs() as i64 / 60)
}

/// Süresi bitenler düşer; şu an bedava olanlar önce, sonra sıradakiler.
pub fn standing(gifts: &[Gift], now: i64) -> Vec<Gift> {
    let mut left: Vec<Gift> = gifts.iter().filter(|g| now < g.until).cloned().collect();
    left.sort_by_key(|g| if g.is_open(now) { (0, g.until) } else { (1, g.from) });
    left
}

/// Bekletir, ayrı iş parçacığından çağrılmalı.
pub fn gifts() -> Result<Vec<Gift>, String> {
    let locale = match current() {
        Language::Turkish => "tr",
        Language::German => "de",
        Language::Spanish => "es-ES",
        Language::French => "fr",
        Language::Portuguese => "pt-BR",
        Language::Russian => "ru",
        Language::Arabic => "ar",
        Language::Chinese => "zh-CN",
        _ => "en-US",
    };
    let country = country();
    read_gifts(&http::get("store-site-backend-static.ak.epicgames.com", &format!("/freeGamesPromotions?locale={locale}&country={country}"))?)
}

/// Bekletir, ayrı iş parçacığından çağrılmalı.
pub fn deals() -> Result<Vec<Deal>, String> {
    let language = match current() {
        Language::Turkish => "turkish",
        Language::German => "german",
        Language::Spanish => "spanish",
        Language::French => "french",
        Language::Portuguese => "brazilian",
        Language::Russian => "russian",
        Language::Arabic => "arabic",
        Language::Chinese => "schinese",
        _ => "english",
    };
    let country = country();
    read_deals(&http::get("store.steampowered.com", &format!("/api/featuredcategories?cc={country}&l={language}"))?)
}

/// Windows'ta seçili ülkenin iki harfi. Fiyatlar ve bedava oyunlar ülkeye göre değişir.
fn country() -> String {
    let mut name = [0u16; 16];
    let len = unsafe { GetUserDefaultGeoName(&mut name) };
    let name = String::from_utf16_lossy(&name[..(len.max(1) - 1) as usize]);
    // Bölge yerine "001" gibi bir numara da gelebilir.
    if name.len() == 2 && name.bytes().all(|b| b.is_ascii_alphabetic()) { name.to_uppercase() } else { "US".into() }
}

fn read_gifts(body: &str) -> Result<Vec<Gift>, String> {
    let body: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let games = body["data"]["Catalog"]["searchStore"]["elements"].as_array().ok_or("beklenmedik cevap")?;
    let mut gifts: Vec<Gift> = Vec::new();
    for game in games {
        let Some(title) = game["title"].as_str().map(str::trim).filter(|t| !t.is_empty()) else { continue };
        for list in ["promotionalOffers", "upcomingPromotionalOffers"] {
            let groups = game["promotions"][list].as_array().into_iter().flatten();
            for offer in groups.flat_map(|group| group["promotionalOffers"].as_array().into_iter().flatten()) {
                // Aynı listede yüzdeli indirimler de durur; 0, fiyatın sıfırı demektir.
                if offer["discountSetting"]["discountPercentage"].as_i64() != Some(0) {
                    continue;
                }
                let (Some(from), Some(until)) = (minute(&offer["startDate"]), minute(&offer["endDate"])) else { continue };
                gifts.push(Gift { title: title.to_owned(), link: page(game), from, until });
            }
        }
    }
    Ok(gifts)
}

/// Oyunun mağaza sayfası; adresi bilinmiyorsa bedava oyunların sayfası.
fn page(game: &Value) -> String {
    let slugs = [&game["catalogNs"]["mappings"][0]["pageSlug"], &game["offerMappings"][0]["pageSlug"], &game["productSlug"]];
    let plain = |slug: &str| !slug.is_empty() && slug.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let slug = slugs.into_iter().filter_map(Value::as_str).map(|slug| slug.trim_end_matches("/home")).find(|slug| plain(slug));
    slug.map_or_else(|| EPIC_PAGE.to_owned(), |slug| format!("https://store.epicgames.com/p/{slug}"))
}

/// "2026-12-27T16:00:00.000Z"
fn minute(date: &Value) -> Option<i64> {
    let (day, time) = date.as_str()?.split_once('T')?;
    let part = |at: usize| time.get(at..at + 2)?.parse::<i64>().ok();
    Some(Date::parse(day)?.to_days() * 1440 + part(0)? * 60 + part(3)?)
}

fn read_deals(body: &str) -> Result<Vec<Deal>, String> {
    let body: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let items = body["specials"]["items"].as_array().ok_or("beklenmedik cevap")?;
    let mut deals: Vec<Deal> = Vec::new();
    for item in items {
        let kind = match item["type"].as_i64() {
            Some(1) => "sub",
            Some(2) => "bundle",
            _ => "app",
        };
        let read = || {
            let (id, currency) = (item["id"].as_u64()?, item["currency"].as_str()?);
            Some(Deal {
                title: item["name"].as_str()?.trim().to_owned(),
                link: format!("https://store.steampowered.com/{kind}/{id}/"),
                percent: item["discount_percent"].as_u64().filter(|p| (1..=100).contains(p))? as u32,
                price: money(item["final_price"].as_f64()?, currency),
                before: money(item["original_price"].as_f64()?, currency),
            })
        };
        // Aynı oyun listede iki kez bulunabiliyor.
        if let Some(deal) = read().filter(|d| !d.title.is_empty() && !deals.iter().any(|known| known.link == d.link)) {
            deals.push(deal);
        }
    }
    Ok(deals)
}

/// Fiyatlar yüzde birlik parayla gelir.
fn money(cents: f64, currency: &str) -> String {
    let amount = finance::number(cents / 100.0, 2);
    match currency {
        "USD" => format!("${amount}"),
        "EUR" => format!("{amount} €"),
        "GBP" => format!("£{amount}"),
        "TRY" => format!("{amount} ₺"),
        // Kuruşu olmayan paralar da yüzde birlik gelir.
        _ if cents % 100.0 == 0.0 => format!("{} {currency}", finance::number(cents / 100.0, 0)),
        _ => format!("{amount} {currency}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPIC: &str = r#"{"data":{"Catalog":{"searchStore":{"elements":[
        {"title":"Sıradaki","productSlug":"[]","promotions":{"promotionalOffers":[],"upcomingPromotionalOffers":[{"promotionalOffers":[
            {"startDate":"2026-12-27T16:00:00.000Z","endDate":"2026-12-28T16:00:00.000Z","discountSetting":{"discountPercentage":0}}]}]}},
        {"title":"Bugünkü","productSlug":"bugunku/home","promotions":{"promotionalOffers":[{"promotionalOffers":[
            {"startDate":"2026-12-26T16:00:00.000Z","endDate":"2026-12-27T16:00:00.000Z","discountSetting":{"discountPercentage":0}}]}],"upcomingPromotionalOffers":[]}},
        {"title":"Yalnızca indirimli","promotions":{"promotionalOffers":[{"promotionalOffers":[
            {"startDate":"2026-12-26T16:00:00.000Z","endDate":"2027-01-27T16:00:00.000Z","discountSetting":{"discountPercentage":40}}]}],"upcomingPromotionalOffers":[]}},
        {"title":"Kampanyasız","promotions":null}]}}}}"#;

    #[test]
    fn free_games_follow_the_clock() {
        let gifts = read_gifts(EPIC).unwrap();
        let change = Date::new(2026, 12, 27).to_days() * 1440 + 16 * 60;
        let names = |now| standing(&gifts, now).iter().map(|g| (g.title.clone(), g.is_open(now))).collect::<Vec<_>>();
        assert_eq!(names(change - 1), [("Bugünkü".into(), true), ("Sıradaki".into(), false)]);
        assert_eq!(names(change), [("Sıradaki".into(), true)]);
        assert!(names(change + 1440).is_empty());
        assert_eq!(standing(&gifts, change - 1)[0].link, "https://store.epicgames.com/p/bugunku");
        assert_eq!(standing(&gifts, change - 1)[1].link, EPIC_PAGE);
        assert!(read_gifts("{}").is_err());
    }

    #[test]
    fn deals_are_read_once_and_odd_ones_are_dropped() {
        let body = r#"{"specials":{"items":[
            {"id":10,"type":0,"name":"Oyun","discount_percent":75,"original_price":5999,"final_price":1499,"currency":"USD"},
            {"id":10,"type":0,"name":"Oyun","discount_percent":75,"original_price":5999,"final_price":1499,"currency":"USD"},
            {"id":7,"type":2,"name":"Paket","discount_percent":20,"original_price":100000,"final_price":80000,"currency":"KZT"},
            {"id":8,"type":0,"name":"İndirimsiz","discount_percent":0,"original_price":null,"final_price":0,"currency":"USD"}]}}"#;
        let deals = read_deals(body).unwrap();
        assert_eq!(deals.len(), 2);
        assert_eq!((deals[0].price.as_str(), deals[0].before.as_str(), deals[0].percent), ("$14,99", "$59,99", 75));
        assert_eq!((deals[1].link.as_str(), deals[1].price.as_str()), ("https://store.steampowered.com/bundle/7/", "800 KZT"));
    }

    #[test]
    #[ignore = "internete çıkar"]
    fn the_stores_still_answer() {
        println!("{} {:#?} {:#?}", country(), standing(&gifts().unwrap(), now()), deals().unwrap());
    }
}
