//! Arama kutusundaki küçük hesaplar: "12*3,5", "%18 of 240" veya "240'ın %18'i"
//! yerine "240 %18", "10 dk".

use std::time::Duration;

/// İfade bir hesap değilse `None`. Tek başına sayı da hesap sayılmaz.
pub fn evaluate(text: &str) -> Option<String> {
    let text = text.trim();
    if !text.contains(|c: char| c.is_ascii_digit()) || !text.contains(['+', '-', '*', '/', '%', '^', 'x', 'X', '(', '×', '÷']) {
        return None;
    }
    let tokens = tokens(text)?;
    if matches!(tokens[..], [Token::Number(_)]) || matches!(tokens[..], [Token::Op('-'), Token::Number(_)]) {
        return None;
    }
    let mut parser = Parser { tokens: &tokens, at: 0 };
    let value = parser.sum()?;
    (parser.at == tokens.len() && value.is_finite()).then(|| show(value))
}

/// Hesap makinesi kartının tuşları, karttaki sırasıyla: silme `<`, temizleme `C`.
const KEYS: &str = "789/456*123-0,<+C()%=";

/// Barın kendi hesap makinesi: yazılan işlem ve bir önceki sonuç.
#[derive(Default)]
pub struct Desk {
    text: String,
    last: String,
    /// Az önce `=` ile bitti; yeni sayı baştan başlar, işlem işareti sonuçla sürer.
    done: bool,
}

impl Desk {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn last(&self) -> &str {
        &self.last
    }

    /// İşlem yarım değilse o anki sonucu.
    pub fn result(&self) -> Option<String> {
        evaluate(&self.text)
    }

    pub fn write(&mut self, text: &str) {
        self.text = text.chars().take(80).collect();
        self.done = false;
    }

    pub fn press(&mut self, key: usize) {
        let Some(key) = KEYS.chars().nth(key) else { return };
        let done = std::mem::take(&mut self.done);
        match key {
            'C' if self.text.is_empty() => self.last.clear(),
            'C' => self.text.clear(),
            '<' => _ = self.text.pop(),
            '=' => {
                if let Some(result) = self.result() {
                    self.last = format!("{} =", self.text);
                    self.text = result;
                    self.done = true;
                }
            }
            _ => {
                if done && (key.is_ascii_digit() || matches!(key, ',' | '(')) {
                    self.text.clear();
                }
                let key = match key {
                    '/' => '÷',
                    '*' => '×',
                    ',' => crate::lang::separators().1,
                    _ => key,
                };
                // Arka arkaya iki işlem yazılmaz, sonuncusu geçer.
                let sign = |c: char| matches!(c, '÷' | '×' | '+' | '-');
                if sign(key) && self.text.ends_with(sign) {
                    self.text.pop();
                }
                if self.text.chars().count() < 80 {
                    self.text.push(key);
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Token {
    Number(f64),
    Op(char),
}

fn tokens(text: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_digit() || c == ',' || c == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || matches!(chars[i], ',' | '.')) {
                i += 1;
            }
            tokens.push(Token::Number(number(&chars[start..i].iter().collect::<String>())?));
            continue;
        }
        tokens.push(Token::Op(match c {
            '+' | '-' | '*' | '/' | '^' | '(' | ')' | '%' => c,
            'x' | 'X' | '×' => '*',
            '÷' | ':' => '/',
            _ => return None,
        }));
        i += 1;
    }
    Some(tokens)
}

fn english_number(text: &str) -> Option<f64> {
    if text.find('.').is_some_and(|dot| text.rfind(',').is_some_and(|comma| comma > dot)) {
        return european_number(text);
    }
    // "1,250" bin iki yüz elli; "12,5" ise Avrupa'da yazılan ondalıktır.
    let decimal = !text.contains('.') && text.split_once(',').is_some_and(|(whole, part)| !part.contains(',') && (part.len() != 3 || whole == "0"));
    text.replace(',', if decimal { "." } else { "" }).parse().ok()
}

/// Türkçe yazım: ondalık virgül, binlik nokta. "1250.5" gibi noktalı ondalık da okunur.
pub fn number(text: &str) -> Option<f64> {
    if crate::lang::separators().1 == '.' {
        return english_number(text);
    }
    european_number(text)
}

fn european_number(text: &str) -> Option<f64> {
    // İkisi birden varsa ondalık ayracı sondakidir: "1,250.5".
    if text.find(',').is_some_and(|comma| text.rfind('.').is_some_and(|dot| dot > comma)) {
        return text.replace(',', "").parse().ok();
    }
    if text.contains(',') {
        return text.replace('.', "").replacen(',', ".", 1).parse().ok();
    }
    let mut groups = text.split('.');
    let first = groups.next().unwrap_or_default();
    let mut rest = groups.peekable();
    // "1.250" bin iki yüz elli, "0.250" ise çeyrek.
    let thousands = rest.peek().is_some() && (1..=3).contains(&first.len()) && first != "0" && rest.all(|g| g.len() == 3);
    if thousands { text.replace('.', "").parse().ok() } else { text.parse().ok() }
}

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
}

impl Parser<'_> {
    fn take(&mut self, wanted: &[char]) -> Option<char> {
        match self.tokens.get(self.at) {
            Some(Token::Op(op)) if wanted.contains(op) => {
                self.at += 1;
                Some(*op)
            }
            _ => None,
        }
    }

    fn sum(&mut self) -> Option<f64> {
        let mut left = self.product()?;
        while let Some(op) = self.take(&['+', '-']) {
            let before = self.at;
            let right = self.product()?;
            // "200 + %10" ve "200 + 10%": yüzde, soldaki sayının yüzdesi.
            let right = if self.is_percent(before) { left * right } else { right };
            left = if op == '+' { left + right } else { left - right };
        }
        Some(left)
    }

    fn is_percent(&self, start: usize) -> bool {
        self.at - start == 2 && self.tokens[start..self.at].contains(&Token::Op('%'))
    }

    fn product(&mut self) -> Option<f64> {
        let mut left = self.power()?;
        loop {
            match self.take(&['*', '/']) {
                Some('*') => left *= self.power()?,
                Some(_) => left /= self.power()?,
                // "240 %18": 240'ın yüzde 18'i.
                None if self.tokens.get(self.at) == Some(&Token::Op('%')) => left *= self.power()?,
                None => return Some(left),
            }
        }
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.unary()?;
        if self.take(&['^']).is_some() { Some(base.powf(self.power()?)) } else { Some(base) }
    }

    fn unary(&mut self) -> Option<f64> {
        if self.take(&['-']).is_some() {
            return Some(-self.unary()?);
        }
        if self.take(&['%']).is_some() {
            return Some(self.unary()? / 100.0);
        }
        let value = if self.take(&['(']).is_some() {
            let value = self.sum()?;
            self.take(&[')'])?;
            value
        } else {
            let Some(Token::Number(value)) = self.tokens.get(self.at) else { return None };
            self.at += 1;
            *value
        };
        // Sonraki bir sayıysa yüzde ona aittir: "240 %18".
        let next_is_number = matches!(self.tokens.get(self.at + 1), Some(Token::Number(_)));
        if !next_is_number && self.take(&['%']).is_some() { Some(value / 100.0) } else { Some(value) }
    }
}

fn show(value: f64) -> String {
    let text = format!("{:.8}", value);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { crate::lang::decimal(text.to_owned()) }
}

/// "10 dk", "1 saat 30 dk", "45 sn", "5 dakika çay" gibi süreler.
pub fn duration(text: &str) -> Option<Duration> {
    let mut seconds = 0u64;
    let mut found = false;
    let lower = text.to_lowercase();
    // Birim sayıya bitişik yazılmış olabilir: "10dk".
    let mut spaced = String::new();
    let mut last_digit = false;
    for c in lower.chars() {
        if c.is_alphabetic() && last_digit {
            spaced.push(' ');
        }
        last_digit = c.is_ascii_digit();
        spaced.push(c);
    }
    let mut words = spaced.split_whitespace();
    while let Some(word) = words.next() {
        let amount: u64 = word.parse().ok()?;
        let unit = match words.next()? {
            "sn" | "saniye" | "s" | "sec" | "second" | "seconds" => 1,
            "dk" | "dakika" | "m" | "min" | "minute" | "minutes" => 60,
            "sa" | "saat" | "h" | "hour" | "hours" => 3600,
            _ => return None,
        };
        seconds += amount.checked_mul(unit)?;
        found = true;
    }
    (found && (1..=24 * 3600).contains(&seconds)).then(|| Duration::from_secs(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eq(text: &str, value: &str) {
        assert_eq!(evaluate(text).as_deref(), Some(value), "{text}");
    }

    #[test]
    fn english_commas_are_read_by_their_place() {
        assert_eq!(["1,250", "12,5", "0,125", "1,250.5", "1,000,000", "1.250,5"].map(|t| english_number(t).unwrap()), [1250.0, 12.5, 0.125, 1250.5, 1e6, 1250.5]);
        assert_eq!(number("1,250.5"), Some(1250.5));
    }

    #[test]
    fn arithmetic_follows_precedence() {
        eq("2+3*4", "14");
        eq("(2+3)*4", "20");
        eq("2^3^2", "512");
        eq("-4 + 10", "6");
        eq("7 x 8", "56");
        eq("0,1+0,2", "0,3");
    }

    #[test]
    fn turkish_numbers_and_percent() {
        eq("1.250,50 * 2", "2501");
        eq("1.250*2", "2500");
        eq("1.000.000/4", "250000");
        eq("0.250*2", "0,5");
        eq("12.5*2", "25");
        eq("240 %18", "43,2");
        eq("%18 * 240", "43,2");
        eq("200 + %10", "220");
        eq("200 - 10%", "180");
    }

    #[test]
    fn ordinary_text_is_not_a_calculation() {
        for text in ["", "42", "-5", "opera", "7-zip", "1/0", "2+", "c++", "(3", "wi-fi 6"] {
            assert_eq!(evaluate(text), None, "{text}");
        }
    }

    #[test]
    fn the_desk_carries_the_result_on() {
        let mut desk = Desk::default();
        let press = |desk: &mut Desk, keys: &str| keys.chars().for_each(|k| desk.press(KEYS.find(k).unwrap()));
        press(&mut desk, "12*+3");
        assert_eq!((desk.text(), desk.result().as_deref()), ("12+3", Some("15")));
        press(&mut desk, "=");
        assert_eq!((desk.text(), desk.last()), ("15", "12+3 ="));
        press(&mut desk, "*2=");
        assert_eq!(desk.text(), "30");
        // Sonuçtan sonra yazılan sayı yeni işlemdir.
        press(&mut desk, "7<8");
        assert_eq!(desk.text(), "8");
        press(&mut desk, "C");
        assert_eq!((desk.text(), desk.last()), ("", "15×2 ="));
    }

    #[test]
    fn durations_are_read() {
        assert_eq!(duration("10 dk"), Some(Duration::from_secs(600)));
        assert_eq!(duration("10dk"), Some(Duration::from_secs(600)));
        assert_eq!(duration("1 saat 30 dakika"), Some(Duration::from_secs(5400)));
        assert_eq!(duration("45 sn"), Some(Duration::from_secs(45)));
        for text in ["10", "dk", "10 elma", "0 dk", "99 saat"] {
            assert_eq!(duration(text), None, "{text}");
        }
    }
}
