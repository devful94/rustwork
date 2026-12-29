//! Pure-Rust Persian/Arabic shaping, RTL visual ordering, Jalali calendar math,
//! and Persian search normalization (zero external ICU bloat).

/// Converts ASCII digits `0..=9` to Persian digits `۰..=۹`.
pub fn to_fa_digits(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '0' => '۰',
            '1' => '۱',
            '2' => '۲',
            '3' => '۳',
            '4' => '۴',
            '5' => '۵',
            '6' => '۶',
            '7' => '۷',
            '8' => '۸',
            '9' => '۹',
            other => other,
        })
        .collect()
}

/// Normalizes Persian/Arabic digits and letter variants for fast search matching.
pub fn normalize_search(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter_map(|c| match c {
            'ي' | 'ى' => Some('ی'),
            'ك' => Some('ک'),
            '\u{200C}' | '\u{0640}' => None,
            '۰'..='۹' => char::from_digit((c as u32) - ('۰' as u32), 10),
            '٠'..='٩' => char::from_digit((c as u32) - ('٠' as u32), 10),
            '×' => Some('*'),
            '÷' => Some('/'),
            '−' => Some('-'),
            other => Some(other),
        })
        .collect::<String>()
        .to_lowercase()
}

/// Returns true if the character belongs to the Persian/Arabic script block.
pub fn is_arabic_letter(c: char) -> bool {
    matches!(
        c,
        '\u{0621}'..='\u{064A}'
            | '\u{067E}'
            | '\u{0686}'
            | '\u{0698}'
            | '\u{06A9}'
            | '\u{06AF}'
            | '\u{06CC}'
    )
}

pub fn has_rtl(s: &str) -> bool {
    s.chars().any(is_arabic_letter)
}

/// (isolated, final, initial, medial) forms in Unicode Arabic Presentation Forms-B.
fn forms(c: char) -> Option<(char, char, char, char)> {
    let f = match c {
        'ء' => ('\u{FE80}', '\u{FE80}', '\u{FE80}', '\u{FE80}'),
        'آ' => ('\u{FE81}', '\u{FE82}', '\u{FE81}', '\u{FE82}'),
        'أ' => ('\u{FE83}', '\u{FE84}', '\u{FE83}', '\u{FE84}'),
        'ؤ' => ('\u{FE85}', '\u{FE86}', '\u{FE85}', '\u{FE86}'),
        'إ' => ('\u{FE87}', '\u{FE88}', '\u{FE87}', '\u{FE88}'),
        'ئ' => ('\u{FE89}', '\u{FE8A}', '\u{FE8B}', '\u{FE8C}'),
        'ا' => ('\u{FE8D}', '\u{FE8E}', '\u{FE8D}', '\u{FE8E}'),
        'ب' => ('\u{FE8F}', '\u{FE90}', '\u{FE91}', '\u{FE92}'),
        'ة' => ('\u{FE93}', '\u{FE94}', '\u{FE93}', '\u{FE94}'),
        'ت' => ('\u{FE95}', '\u{FE96}', '\u{FE97}', '\u{FE98}'),
        'ث' => ('\u{FE99}', '\u{FE9A}', '\u{FE9B}', '\u{FE9C}'),
        'ج' => ('\u{FE9D}', '\u{FE9E}', '\u{FE9F}', '\u{FEA0}'),
        'ح' => ('\u{FEA1}', '\u{FEA2}', '\u{FEA3}', '\u{FEA4}'),
        'خ' => ('\u{FEA5}', '\u{FEA6}', '\u{FEA7}', '\u{FEA8}'),
        'د' => ('\u{FEA9}', '\u{FEAA}', '\u{FEA9}', '\u{FEAA}'),
        'ذ' => ('\u{FEAB}', '\u{FEAC}', '\u{FEAB}', '\u{FEAC}'),
        'ر' => ('\u{FEAD}', '\u{FEAE}', '\u{FEAD}', '\u{FEAE}'),
        'ز' => ('\u{FEAF}', '\u{FEB0}', '\u{FEAF}', '\u{FEB0}'),
        'س' => ('\u{FEB1}', '\u{FEB2}', '\u{FEB3}', '\u{FEB4}'),
        'ش' => ('\u{FEB5}', '\u{FEB6}', '\u{FEB7}', '\u{FEB8}'),
        'ص' => ('\u{FEB9}', '\u{FEBA}', '\u{FEBB}', '\u{FEBC}'),
        'ض' => ('\u{FEBD}', '\u{FEBE}', '\u{FEBF}', '\u{FEC0}'),
        'ط' => ('\u{FEC1}', '\u{FEC2}', '\u{FEC3}', '\u{FEC4}'),
        'ظ' => ('\u{FEC5}', '\u{FEC6}', '\u{FEC7}', '\u{FEC8}'),
        'ع' => ('\u{FEC9}', '\u{FECA}', '\u{FECB}', '\u{FECC}'),
        'غ' => ('\u{FECD}', '\u{FECE}', '\u{FECF}', '\u{FED0}'),
        'ف' => ('\u{FED1}', '\u{FED2}', '\u{FED3}', '\u{FED4}'),
        'ق' => ('\u{FED5}', '\u{FED6}', '\u{FED7}', '\u{FED8}'),
        'ك' | 'ک' => ('\u{FB8E}', '\u{FB8F}', '\u{FB90}', '\u{FB91}'),
        'ل' => ('\u{FEDD}', '\u{FEDE}', '\u{FEDF}', '\u{FEE0}'),
        'م' => ('\u{FEE1}', '\u{FEE2}', '\u{FEE3}', '\u{FEE4}'),
        'ن' => ('\u{FEE5}', '\u{FEE6}', '\u{FEE7}', '\u{FEE8}'),
        'ه' => ('\u{FEE9}', '\u{FEEA}', '\u{FEEB}', '\u{FEEC}'),
        'و' => ('\u{FEED}', '\u{FEEE}', '\u{FEED}', '\u{FEEE}'),
        'ي' | 'ی' => ('\u{FBFC}', '\u{FBFD}', '\u{FBFE}', '\u{FBFF}'),
        'پ' => ('\u{FB56}', '\u{FB57}', '\u{FB58}', '\u{FB59}'),
        'چ' => ('\u{FB7A}', '\u{FB7B}', '\u{FB7C}', '\u{FB7D}'),
        'ژ' => ('\u{FB8A}', '\u{FB8B}', '\u{FB8A}', '\u{FB8B}'),
        'گ' => ('\u{FB92}', '\u{FB93}', '\u{FB94}', '\u{FB95}'),
        _ => return None,
    };
    Some(f)
}

/// True if the character connects to the following character in cursive joining.
fn connects_next(c: char) -> bool {
    !matches!(
        c,
        'ء' | 'آ' | 'أ' | 'ؤ' | 'إ' | 'ا' | 'ة' | 'د' | 'ذ' | 'ر' | 'ز' | 'ژ' | 'و'
    ) && forms(c).is_some()
}

/// Shapes a single logical line and produces visual LTR string order for egui rendering.
fn shape_line_rtl(line: &str) -> String {
    if !has_rtl(line) {
        return line.to_string();
    }

    let raw: Vec<char> = line.chars().collect();
    let mut shaped: Vec<char> = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let ch = raw[i];
        if ch == '\u{200C}' {
            // Zero-width non-joiner breaks shaping and is not drawn.
            i += 1;
            continue;
        }

        // Lam-Alef ligatures.
        if ch == 'ل' && i + 1 < raw.len() {
            let prev_conn = i > 0 && connects_next(raw[i - 1]);
            let lig = match raw[i + 1] {
                'آ' => Some(if prev_conn { '\u{FEF6}' } else { '\u{FEF5}' }),
                'أ' => Some(if prev_conn { '\u{FEF8}' } else { '\u{FEF7}' }),
                'إ' => Some(if prev_conn { '\u{FEFA}' } else { '\u{FEF9}' }),
                'ا' => Some(if prev_conn { '\u{FEFC}' } else { '\u{FEFB}' }),
                _ => None,
            };
            if let Some(l) = lig {
                shaped.push(l);
                i += 2;
                continue;
            }
        }

        if let Some((iso, fin, ini, med)) = forms(ch) {
            let prev_conn = i > 0 && raw[i - 1] != '\u{200C}' && connects_next(raw[i - 1]);
            let next_conn = i + 1 < raw.len()
                && raw[i + 1] != '\u{200C}'
                && connects_next(ch)
                && forms(raw[i + 1]).is_some();
            let glyph = match (prev_conn, next_conn) {
                (true, true) => med,
                (true, false) => fin,
                (false, true) => ini,
                (false, false) => iso,
            };
            shaped.push(glyph);
        } else {
            let mirrored = match ch {
                '(' => ')',
                ')' => '(',
                '[' => ']',
                ']' => '[',
                '{' => '}',
                '}' => '{',
                '«' => '»',
                '»' => '«',
                other => other,
            };
            shaped.push(mirrored);
        }
        i += 1;
    }

    // Group contiguous LTR runs (ASCII words, digits, URLs, paths) so they stay readable
    // while reversing the RTL token stream into visual order.
    let mut visual_tokens: Vec<String> = Vec::new();
    let mut idx = 0;
    while idx < shaped.len() {
        let c = shaped[idx];
        let is_ltr_start = c.is_ascii_alphanumeric() || matches!(c, '۰'..='۹' | '٠'..='٩');
        if is_ltr_start {
            let start = idx;
            idx += 1;
            while idx < shaped.len() {
                let nc = shaped[idx];
                if nc.is_ascii_alphanumeric()
                    || matches!(nc, '۰'..='۹' | '٠'..='٩' | '.' | ':' | '/' | '\\' | '-' | '_' | '%' | '+' | '@')
                {
                    idx += 1;
                } else {
                    break;
                }
            }
            let mut end = idx;
            while end > start && matches!(shaped[end - 1], '.' | ':' | '/' | '-') {
                end -= 1;
            }
            idx = end;
            let run: String = shaped[start..end].iter().collect();
            visual_tokens.push(run);
        } else {
            visual_tokens.push(c.to_string());
            idx += 1;
        }
    }

    visual_tokens.reverse();
    visual_tokens.concat()
}

/// Shapes multi-line Persian/Arabic text for `egui` while leaving pure LTR strings untouched.
pub fn fa(text: &str) -> String {
    if !has_rtl(text) {
        return text.to_string();
    }
    text.split('\n')
        .map(shape_line_rtl)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Converts a Gregorian date (year, month 1..12, day 1..31) to Jalali (Shamsi).
pub fn gregorian_to_jalali(gy: i32, gm: u32, gd: u32) -> (i32, u32, u32) {
    let g_d_m: [i32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let gy2 = if gm > 2 { gy + 1 } else { gy };
    let mut days = 355666
        + (365 * gy)
        + ((gy2 + 3) / 4)
        - ((gy2 + 99) / 100)
        + ((gy2 + 399) / 400)
        + gd as i32
        + g_d_m[(gm.saturating_sub(1) as usize).min(11)];
    let mut jy = -1595 + (33 * (days / 12053));
    days %= 12053;
    jy += 4 * (days / 1461);
    days %= 1461;
    if days > 365 {
        jy += (days - 1) / 365;
        days = (days - 1) % 365;
    }
    let (jm, jd) = if days < 186 {
        (1 + (days / 31), 1 + (days % 31))
    } else {
        (7 + ((days - 186) / 30), 1 + ((days - 186) % 30))
    };
    (jy, jm as u32, jd as u32)
}

pub fn jalali_month_name(m: u32) -> &'static str {
    match m {
        1 => "فروردین",
        2 => "اردیبهشت",
        3 => "خرداد",
        4 => "تیر",
        5 => "مرداد",
        6 => "شهریور",
        7 => "مهر",
        8 => "آبان",
        9 => "آذر",
        10 => "دی",
        11 => "بهمن",
        12 => "اسفند",
        _ => "",
    }
}

pub fn format_money_fa(val: f64) -> String {
    let neg = val < 0.0;
    let rounded = val.abs().round() as u64;
    let s = rounded.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    let formatted: String = out.chars().rev().collect();
    let fa_num = to_fa_digits(&formatted);
    if neg {
        format!("−{fa_num}")
    } else {
        fa_num
    }
}
