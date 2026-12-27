//! Postaların biçimi: başlıklar, harf kodlamaları ve gövdeden okunur yazı.
//! HTML hiç çalıştırılmaz, içindeki resimler indirilmez; yalnızca yazısı alınır.

use windows::Win32::Globalization::{MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};

/// İç içe geçmiş bölümlerde en çok bu kadar derine inilir.
const DEEP: u32 = 8;

pub fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for part in bytes.chunks(3) {
        let all = u32::from_be_bytes([0, part[0], *part.get(1).unwrap_or(&0), *part.get(2).unwrap_or(&0)]);
        for i in 0..4 {
            out.push(if i <= part.len() { LETTERS[(all >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

/// Satır sonlarını ve tanınmayan harfleri atlar.
pub fn from_base64(text: &[u8]) -> Vec<u8> {
    let (mut out, mut all, mut bits) = (Vec::with_capacity(text.len() * 3 / 4), 0u32, 0);
    for &letter in text {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        all = all << 6 | value as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((all >> bits) as u8);
        }
    }
    out
}

fn from_quoted(text: &[u8], header: bool) -> Vec<u8> {
    let (mut out, mut i) = (Vec::with_capacity(text.len()), 0);
    let hex = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16)).map(|d| d as u8);
    while let Some(&letter) = text.get(i) {
        i += 1;
        match letter {
            b'_' if header => out.push(b' '),
            b'=' => {
                if let (Some(high), Some(low)) = (hex(text.get(i)), hex(text.get(i + 1))) {
                    out.push(high << 4 | low);
                    i += 2;
                } else if text.get(i) == Some(&b'\n') {
                    i += 1;
                } else if text.get(i..i + 2) == Some(b"\r\n") {
                    i += 2;
                } else {
                    out.push(b'=');
                }
            }
            _ => out.push(letter),
        }
    }
    out
}

/// Harf kümesinin Windows'taki numarası.
fn page(charset: &str) -> u32 {
    let name = charset.trim().trim_matches('"').to_ascii_lowercase();
    match name.as_str() {
        "iso-8859-9" | "latin5" => 1254,
        "iso-8859-1" | "latin1" | "us-ascii" | "ascii" => 1252,
        "koi8-r" => 20866,
        "koi8-u" => 21866,
        "gb2312" | "gbk" | "gb18030" => 936,
        "big5" => 950,
        "shift_jis" | "shift-jis" | "sjis" => 932,
        "euc-jp" => 51932,
        "iso-2022-jp" => 50220,
        "euc-kr" | "ks_c_5601-1987" => 949,
        name => name
            .strip_prefix("windows-")
            .or_else(|| name.strip_prefix("cp"))
            .and_then(|n| n.parse().ok())
            .or_else(|| name.strip_prefix("iso-8859-").and_then(|n| n.parse::<u32>().ok()).map(|n| 28590 + n))
            .unwrap_or(65001),
    }
}

pub fn letters(bytes: &[u8], charset: &str) -> String {
    let page = page(charset);
    if page == 65001 || bytes.is_empty() {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    unsafe {
        let size = MultiByteToWideChar(page, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None);
        let mut wide = vec![0u16; size.max(0) as usize];
        MultiByteToWideChar(page, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut wide));
        if wide.is_empty() { String::from_utf8_lossy(bytes).into_owned() } else { String::from_utf16_lossy(&wide) }
    }
}

/// `=?utf-8?B?…?=` parçalarını açar.
pub fn words(text: &[u8]) -> String {
    let text = String::from_utf8_lossy(text);
    let (mut out, mut rest, mut glued) = (String::new(), text.as_ref(), false);
    while let Some(start) = rest.find("=?") {
        let mut parts = rest[start + 2..].splitn(4, '?');
        let word = (parts.next(), parts.next(), parts.next(), parts.next());
        let (Some(charset), Some(kind), Some(data), Some(after)) = word else { break };
        let Some(after) = after.strip_prefix('=').filter(|_| matches!(kind, "B" | "b" | "Q" | "q")) else {
            out.push_str(&rest[..start + 2]);
            (rest, glued) = (&rest[start + 2..], false);
            continue;
        };
        // İki kodlu parçanın arasındaki boşluk yazıya dahil değildir.
        if !(glued && rest[..start].trim().is_empty()) {
            out.push_str(&rest[..start]);
        }
        let bytes = if kind.eq_ignore_ascii_case("b") { from_base64(data.as_bytes()) } else { from_quoted(data.as_bytes(), true) };
        out.push_str(&letters(&bytes, charset.split('*').next().unwrap_or_default()));
        (rest, glued) = (after, true);
    }
    out + rest
}

/// Başlıklar: katlanmış satırlar birleşmiş, adlar küçük harf.
pub struct Headers(Vec<(String, Vec<u8>)>);

impl Headers {
    fn read(raw: &[u8]) -> Self {
        let mut all: Vec<(String, Vec<u8>)> = Vec::new();
        for line in raw.split(|b| *b == b'\n') {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if line.first().is_some_and(|b| b" \t".contains(b)) {
                if let Some((_, value)) = all.last_mut() {
                    value.push(b' ');
                    value.extend_from_slice(line.trim_ascii());
                }
            } else if let Some(at) = line.iter().position(|b| *b == b':') {
                all.push((String::from_utf8_lossy(&line[..at]).trim().to_ascii_lowercase(), line[at + 1..].trim_ascii().to_vec()));
            }
        }
        Self(all)
    }

    pub fn raw(&self, name: &str) -> &[u8] {
        self.0.iter().find(|(n, _)| n == name).map_or(&[], |(_, value)| value)
    }

    pub fn text(&self, name: &str) -> String {
        words(self.raw(name)).chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_owned()
    }
}

/// Başlıkları gövdeden ayırır.
pub fn split(raw: &[u8]) -> (Headers, &[u8]) {
    let mut at = 0;
    while let Some(end) = raw[at..].iter().position(|b| *b == b'\n') {
        let line = &raw[at..at + end];
        at += end + 1;
        if line.is_empty() || line == b"\r" {
            return (Headers::read(&raw[..at]), &raw[at..]);
        }
    }
    (Headers::read(raw), &[])
}

/// `text/html; charset="utf-8"` içinden bir değer.
fn value(header: &str, name: &str) -> Option<String> {
    header.split(';').skip(1).find_map(|part| {
        let (key, value) = part.split_once('=')?;
        key.trim().eq_ignore_ascii_case(name).then(|| value.trim().trim_matches('"').to_owned())
    })
}

#[derive(Default)]
struct Found {
    plain: Option<String>,
    html: Option<String>,
    files: Vec<String>,
}

/// Postanın okunur yazısı ve eklerinin adları.
pub fn body(raw: &[u8]) -> (String, Vec<String>) {
    let mut found = Found::default();
    walk(raw, 0, &mut found);
    let text = found.plain.filter(|t| !t.trim().is_empty()).or_else(|| found.html.map(|h| strip(&h))).unwrap_or_default();
    (tidy(&text), found.files)
}

fn walk(raw: &[u8], depth: u32, found: &mut Found) {
    let (headers, body) = split(raw);
    let kind = String::from_utf8_lossy(headers.raw("content-type")).into_owned();
    let what = kind.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    if let Some(edge) = value(&kind, "boundary").filter(|b| !b.is_empty() && what.starts_with("multipart/") && depth < DEEP) {
        let edge = format!("--{edge}").into_bytes();
        let mut starts: Vec<usize> = Vec::new();
        let mut at = 0;
        // Sınır yalnızca satır başında geçerlidir.
        for line in body.split_inclusive(|b| *b == b'\n') {
            if line.starts_with(&edge) {
                starts.push(at);
            }
            at += line.len();
        }
        starts.push(body.len());
        for pair in starts.windows(2) {
            let part = &body[pair[0]..pair[1]];
            let Some(first) = part.iter().position(|b| *b == b'\n') else { continue };
            if !part[edge.len()..first].starts_with(b"--") {
                walk(&part[first + 1..], depth + 1, found);
            }
        }
        return;
    }
    let place = headers.text("content-disposition");
    let name = value(&place, "filename").or_else(|| value(&words(kind.as_bytes()), "name"));
    if place.to_ascii_lowercase().starts_with("attachment") || !(what.is_empty() || what.starts_with("text/")) {
        if let Some(name) = name {
            found.files.push(name);
        }
        return;
    }
    let bytes = match String::from_utf8_lossy(headers.raw("content-transfer-encoding")).trim().to_ascii_lowercase().as_str() {
        "base64" => from_base64(body),
        "quoted-printable" => from_quoted(body, false),
        _ => body.to_vec(),
    };
    let text = letters(&bytes, &value(&kind, "charset").unwrap_or_default());
    let slot = if what == "text/html" { &mut found.html } else { &mut found.plain };
    if slot.is_none() {
        *slot = Some(text);
    }
}

/// HTML'nin yazısı: etiketler atılır, satırlar kalır.
fn strip(html: &str) -> String {
    let (mut out, mut rest) = (String::new(), html);
    while let Some(at) = rest.find('<') {
        push_words(&mut out, &rest[..at]);
        rest = &rest[at..];
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.find("-->").map_or("", |end| &after[end + 3..]);
            continue;
        }
        let Some(end) = rest.find('>') else { return out };
        let tag: String = rest[1..end].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '/').collect::<String>().to_ascii_lowercase();
        rest = &rest[end + 1..];
        match tag.trim_end_matches('/') {
            name @ ("style" | "script" | "head" | "title") => {
                let close = format!("</{name}");
                let end = (0..rest.len()).find(|i| rest.as_bytes()[*i..].get(..close.len()).is_some_and(|b| b.eq_ignore_ascii_case(close.as_bytes())));
                rest = end.map_or("", |at| &rest[at..]);
            }
            "br" | "p" | "/p" | "div" | "/div" | "tr" | "/tr" | "li" | "h1" | "h2" | "h3" | "/h1" | "/h2" | "/h3" | "/table" => out.push('\n'),
            "td" => out.push(' '),
            _ => {}
        }
    }
    push_words(&mut out, rest);
    out
}

/// Kaynaktaki satır sonları HTML'de boşluktur.
fn push_words(out: &mut String, text: &str) {
    let mut space = out.ends_with([' ', '\n']) || out.is_empty();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        let c = if c == '&' {
            match rest.char_indices().take(10).find(|(_, c)| *c == ';').map(|(end, _)| (&rest[..end], end)).and_then(|(name, end)| Some((entity(name)?, end))) {
                Some((c, end)) => {
                    rest = &rest[end + 1..];
                    c
                }
                None => '&',
            }
        } else {
            c
        };
        if c.is_whitespace() && c != '\u{a0}' {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(if c == '\u{a0}' { ' ' } else { c });
            space = false;
        }
    }
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "rsquo" => '’',
        "lsquo" => '‘',
        "ldquo" => '“',
        "rdquo" => '”',
        "bull" => '•',
        "middot" => '·',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "euro" => '€',
        "zwnj" | "zwj" | "shy" => '\u{200b}',
        name => {
            let number = name.strip_prefix('#')?;
            let code = number.strip_prefix(['x', 'X']).map_or_else(|| number.parse().ok(), |hex| u32::from_str_radix(hex, 16).ok())?;
            char::from_u32(code)?
        }
    })
}

/// Görünmez harfleri ve üst üste boş satırları atar.
fn tidy(text: &str) -> String {
    let mut out = String::new();
    let mut blank = 0;
    for line in text.lines() {
        let line: String = line.chars().filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{34f}' | '\u{feff}' | '\u{ad}') && (!c.is_control() || *c == '\t')).collect();
        let line = line.trim_end();
        blank = if line.trim().is_empty() { blank + 1 } else { 0 };
        if blank < 2 && !(out.is_empty() && blank > 0) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.trim_end().to_owned()
}

/// `"Ayşe" <ayse@ornek.com>` → ad ve adres.
pub fn person(text: &str) -> (String, String) {
    match text.rsplit_once('<') {
        Some((name, address)) => {
            let address = address.split('>').next().unwrap_or_default().trim().to_owned();
            let name = name.trim().trim_matches('"').trim().to_owned();
            (if name.is_empty() { address.clone() } else { name }, address)
        }
        None => (text.trim().to_owned(), text.trim().to_owned()),
    }
}

/// Tek bir posta adresi mi? Başlığa ya da sunucuya komut sokulamaz.
pub fn is_address(text: &str) -> bool {
    let plain = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || "!#$%&'*+-/=?^_`{|}~.".contains(c));
    text.len() < 255 && text.rsplit_once('@').is_some_and(|(name, host)| plain(name) && plain(host) && host.contains('.') && !host.starts_with('.') && !host.ends_with('.'))
}

/// `Fri, 25 Dec 2026 14:03:00 +0300` → 1970'ten beri saniye.
pub fn date(text: &str) -> Option<i64> {
    let text = text.split_once(',').map_or(text, |(_, rest)| rest);
    let mut parts = text.split_whitespace();
    let day: i64 = parts.next()?.parse().ok()?;
    let month = parts.next()?.get(..3)?.to_ascii_lowercase();
    let month = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].iter().position(|m| *m == month)? as i64 + 1;
    let year: i64 = parts.next()?.parse().ok()?;
    let mut clock = parts.next()?.split(':').map(|n| n.parse::<i64>().ok());
    let (hour, minute, second) = (clock.next()??, clock.next()??, clock.next().flatten().unwrap_or(0));
    let zone = parts.next().and_then(|z| z.parse::<i64>().ok()).unwrap_or(0);
    let shift = (zone / 100 * 60 + zone % 100) * 60;
    // Miladi günün sıra numarası.
    let (y, m) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = 365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (153 * m + 2) / 5 + day - 1 - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - shift)
}

/// ASCII dışı harf varsa başlık kodlanır; satır sonu hiç geçmez.
pub fn header(text: &str) -> String {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    if text.is_ascii() {
        return text;
    }
    let mut out: Vec<String> = Vec::new();
    let mut part = String::new();
    for c in text.chars() {
        if part.len() + c.len_utf8() > 42 {
            out.push(std::mem::take(&mut part));
        }
        part.push(c);
    }
    out.push(part);
    out.iter().map(|p| format!("=?utf-8?B?{}?=", base64(p.as_bytes()))).collect::<Vec<_>>().join("\r\n ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_goes_both_ways() {
        for text in ["", "a", "ab", "abc", "Şükrü çok güzel"] {
            assert_eq!(from_base64(base64(text.as_bytes()).as_bytes()), text.as_bytes());
        }
        assert_eq!(base64(b"\0a\0b"), "AGEAYg==");
    }

    #[test]
    fn headers_are_decoded() {
        assert_eq!(words(b"=?UTF-8?B?w4dhecSx?= =?iso-8859-9?Q?_=FEeker?= ve"), "Çayı şeker ve");
        assert_eq!(words(b"a =?x? b"), "a =?x? b");
        let long = "Çok uzun ve Türkçe harflerle dolu bir başlık, ğüşiöç ĞÜŞİÖÇ, bitmek bilmiyor";
        let (headers, body) = split(format!("Subject: {}\r\nX: 1\r\n\r\ngövde", header(long)).leak().as_bytes());
        assert_eq!(headers.text("subject"), long);
        assert_eq!(body, "gövde".as_bytes());
        assert!(!header("a\r\nBcc: x@y.z").contains('\n'));
    }

    #[test]
    fn plain_text_wins_and_files_are_named() {
        let raw = "Content-Type: multipart/mixed; boundary=\"dis\"\r\n\r\nön\r\n--dis\r\nContent-Type: multipart/alternative; boundary=ic\r\n\r\n--ic\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nMerhaba=\r\n d=C3=BCnya\r\n--ic\r\nContent-Type: text/html\r\n\r\n<b>x</b>\r\n--ic--\r\n--dis\r\nContent-Type: application/pdf; name=\"rapor.pdf\"\r\nContent-Disposition: attachment; filename=\"rapor.pdf\"\r\n\r\nxx\r\n--dis--\r\n";
        assert_eq!(body(raw.as_bytes()), ("Merhaba dünya".into(), vec!["rapor.pdf".into()]));
    }

    #[test]
    fn html_becomes_text() {
        let html = "<html><head><title>t</title><STYLE>a{}</STYLE></head><body><p>Sayın&nbsp;Ali,</p><!-- gizli --><div>1 &lt; 2 &amp; 3\n devam<br>son &#x15F;</div><script>kötü()</script></body>";
        assert_eq!(strip(html).split_whitespace().collect::<Vec<_>>().join(" "), "Sayın Ali, 1 < 2 & 3 devam son ş");
        // Yarım kalmış ya da bozuk içerik takılmaz.
        for broken in ["<", "<style", "&", "&#xZZ;", "<style>a", "<!-- a", "ğ&ğüşiöçğ;"] {
            strip(broken);
        }
    }

    #[test]
    fn addresses_and_dates() {
        assert_eq!(person("\"Ayşe K\" <a@b.co>"), ("Ayşe K".into(), "a@b.co".into()));
        assert_eq!(person("<a@b.co>").0, "a@b.co");
        assert!(is_address("ayse.k+x@ornek.com.tr"));
        assert!(!["", "a", "a@b", "a@b.c>\r\nRCPT", "a b@c.de", "a@.c"].iter().any(|a| is_address(a)));
        assert_eq!(date("Thu, 1 Jan 1970 00:00:00 +0000"), Some(0));
        assert_eq!(date("Fri, 25 Dec 2026 14:03:00 +0300 (TRT)"), Some(1_798_196_580));
        assert_eq!(date("dün"), None);
    }
}
