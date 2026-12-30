const KEYWORDS: &[&str] = &[
    "2fa", "codes", "codice", "codigo", "código", "kode", "otp", "password", "pin", "код",
];
const KEYWORD_ENDINGS: &[&str] = &["code", "kod"];
const OTHER_CODES: &[&str] = &[
    "area",
    "bar",
    "country",
    "coupon",
    "discount",
    "error",
    "exit",
    "gift",
    "post",
    "postal",
    "product",
    "promo",
    "promotional",
    "qr",
    "referral",
    "sort",
    "source",
    "status",
    "voucher",
    "zip",
];
const OTHER_NUMBERS: &[&str] = &[
    "account", "aud", "cad", "card", "ending", "eur", "flight", "gbp", "inr", "invoice", "order",
    "ref", "room", "rs", "usd",
];
const FARTHEST: usize = 12;
const FARTHEST_UNCERTAIN: usize = 3;

struct Word<'a> {
    text: &'a str,
    lower: String,
    ends: bool,
}

struct Candidate {
    code: String,
    first: usize,
    last: usize,
    certain: bool,
}

pub fn find(title: &str, text: &str) -> Option<String> {
    let (heading, body) = (words(title), words(text));
    nearest(&body)
        .or_else(|| nearest(&heading))
        .or_else(|| only(&heading, &body))
}

fn nearest(words: &[Word]) -> Option<String> {
    let keywords = keywords(words);
    candidates(words)
        .into_iter()
        .filter_map(|candidate| {
            let limit = if candidate.certain {
                FARTHEST
            } else {
                FARTHEST_UNCERTAIN
            };
            keywords
                .iter()
                .map(|&keyword| {
                    if keyword < candidate.first {
                        (candidate.first - keyword, false)
                    } else {
                        (keyword.saturating_sub(candidate.last), true)
                    }
                })
                .min()
                .filter(|(distance, _)| *distance <= limit)
                .map(|place| (place, candidate.code))
        })
        .min_by_key(|(place, _)| *place)
        .map(|(_, code)| code)
}

fn only(heading: &[Word], body: &[Word]) -> Option<String> {
    if keywords(heading).is_empty() {
        return None;
    }
    let mut certain = candidates(body)
        .into_iter()
        .filter(|candidate| candidate.certain);
    let first = certain.next()?;
    certain.next().is_none().then_some(first.code)
}

fn words(text: &str) -> Vec<Word<'_>> {
    text.lines()
        .flat_map(|line| {
            let mut words: Vec<Word> = line
                .split(|letter: char| letter.is_whitespace() || ":=()[]<>\"：".contains(letter))
                .filter_map(|word| {
                    let text = word.trim_matches(|letter| ".,;!?'*#„“”‘’。，".contains(letter));
                    (!text.is_empty()).then(|| Word {
                        text,
                        lower: text.to_lowercase(),
                        ends: !word.ends_with(text),
                    })
                })
                .collect();
            if let Some(last) = words.last_mut() {
                last.ends = true;
            }
            words
        })
        .collect()
}

fn keywords(words: &[Word]) -> Vec<usize> {
    (0..words.len())
        .filter(|&place| {
            let word = words[place].lower.rsplit('-').next().unwrap_or_default();
            let ending = KEYWORD_ENDINGS
                .iter()
                .find_map(|ending| word.strip_suffix(ending));
            let before = match ending {
                Some("") => place.checked_sub(1).map_or("", |place| &words[place].lower),
                Some(start) => start,
                None => "",
            };
            (ending.is_some() || KEYWORDS.contains(&word)) && !OTHER_CODES.contains(&before)
        })
        .collect()
}

fn candidates(words: &[Word]) -> Vec<Candidate> {
    let mut found = Vec::new();
    let mut place = 0;
    while place < words.len() {
        let first = place;
        while !words[place].ends && place + 1 < words.len() && number(words[place + 1].text) {
            if !number(words[place].text) {
                break;
            }
            place += 1;
        }
        let run = &words[first..=place];
        if !counts_something_else(words, first)
            && let Some((code, certain)) = code(run)
        {
            found.push(Candidate {
                code,
                first,
                last: place,
                certain,
            });
        }
        place += 1;
    }
    found
}

fn number(text: &str) -> bool {
    text.starts_with(|letter: char| letter.is_ascii_digit() || letter == '+')
        && text
            .chars()
            .all(|letter| letter.is_ascii_digit() || "+-.,/".contains(letter))
}

fn counts_something_else(words: &[Word], place: usize) -> bool {
    let before = |steps| {
        place
            .checked_sub(steps)
            .map_or("", |place| words[place].lower.as_str())
    };
    OTHER_NUMBERS.contains(&before(1))
        || (matches!(before(1), "in" | "with") && matches!(before(2), "ending" | "ends"))
}

fn code(run: &[Word]) -> Option<(String, bool)> {
    match run {
        [word] => single(word.text),
        [left, right] => halves(left.text, right.text).map(|code| (code, true)),
        _ => None,
    }
}

fn single(text: &str) -> Option<(String, bool)> {
    if let Some((left, right)) = text.split_once('-') {
        if left.len() == 1 && left.bytes().all(|byte| byte.is_ascii_uppercase()) {
            return digits(right, 4..=8).then(|| (right.to_owned(), true));
        }
        return halves(left, right).map(|code| (code, true));
    }
    if digits(text, 4..=8) {
        let year = text.len() == 4 && (text.starts_with("19") || text.starts_with("20"));
        return Some((text.to_owned(), !year));
    }
    let mixed = (5..=8).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
        && text.bytes().any(|byte| byte.is_ascii_digit());
    mixed.then(|| (text.to_owned(), false))
}

fn halves(left: &str, right: &str) -> Option<String> {
    let paired = left.len() == right.len() && digits(left, 3..=4) && digits(right, 3..=4);
    paired.then(|| format!("{left}{right}"))
}

fn digits(text: &str, length: std::ops::RangeInclusive<usize>) -> bool {
    length.contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_codes_are_found_however_they_are_written() {
        for (text, code) in [
            ("Your verification code is 123456.", "123456"),
            ("123456 is your Acme code. Don't share it.", "123456"),
            ("G-123456 is your Google verification code.", "123456"),
            ("Your WhatsApp code: 123-456", "123456"),
            ("<#> Your login code:123 456\nabCdEfGh123", "123456"),
            ("Use one-time password 0042 to sign in", "0042"),
            ("OTP is 98765432, valid for 10 minutes", "98765432"),
            ("Your security code is 2019", "2019"),
            ("Steam Guard code R4T9K", "R4T9K"),
            ("Ihr Bestätigungscode lautet 482913", "482913"),
            ("Tu código es 482913", "482913"),
            ("Il tuo codice è 482913", "482913"),
            ("482913 is your 2FA code\n@example.com #482913", "482913"),
            (
                "Enter this code to sign in:\n482913\n10 minutes left",
                "482913",
            ),
        ] {
            assert_eq!(find("Messages", text).as_deref(), Some(code), "{text}");
        }
    }

    #[test]
    fn the_code_wins_over_other_numbers_beside_it() {
        for text in [
            "Card ending 1234: use code 567890 to pay",
            "Code for the card ending in 1234 is 567890",
            "Rs 5000 at Shop. OTP 567890",
            "Your code is 567890. Call 0800 555 0142 for help",
            "Code 567890 expires on 30 12 2026",
            "Order 98765: pay $4500 with code 567890",
        ] {
            assert_eq!(find("72345", text).as_deref(), Some("567890"), "{text}");
        }
    }

    #[test]
    fn the_title_can_name_the_code_or_hold_it() {
        assert_eq!(
            find("Verification code", "482913").as_deref(),
            Some("482913")
        );
        assert_eq!(
            find("Your code is 482913", "Hello Alex, welcome back").as_deref(),
            Some("482913")
        );
        assert_eq!(find("Verification code", "482913 or 555123"), None);
    }

    #[test]
    fn ordinary_notifications_offer_no_code() {
        for text in [
            "",
            "Dinner moved to 8. Can you still pick up the cake?",
            "Your order 482913 has shipped",
            "12.40 at Corner Bakery",
            "Call me on 555 0142",
            "Your code will arrive soon",
            "Use promo code 202020 for 10% off",
            "The postcode is 90210",
            "Error code 5032 on the server",
            "Your PIN was changed at 12:30 on 2026-12-30",
            "Code review meeting about the plan for all of 2026",
            "The code costs $4500",
            "Your new code is at https://example.com/482913",
            "Code: +44 7700 900123",
        ] {
            assert_eq!(find("Alex", text), None, "{text}");
        }
    }
}
