use std::borrow::Cow;

use gpui_kit::Keystroke;

use super::combo::KeyCombo;

const CYRILLIC_ROWS: [(&str, &str); 3] = [
    ("йцукенгшщзхъ", "qwertyuiop[]"),
    ("фывапролджэ", "asdfghjkl;'"),
    ("ячсмитьбю", "zxcvbnm,."),
];

const SHIFTED_SYMBOLS: [(char, &str); 21] = [
    ('?', "/"),
    ('+', "="),
    ('_', "-"),
    ('<', ","),
    ('>', "."),
    (':', ";"),
    ('"', "'"),
    ('{', "["),
    ('}', "]"),
    ('|', "\\"),
    ('~', "`"),
    ('!', "1"),
    ('@', "2"),
    ('#', "3"),
    ('$', "4"),
    ('%', "5"),
    ('^', "6"),
    ('&', "7"),
    ('*', "8"),
    ('(', "9"),
    (')', "0"),
];

pub fn parse_keystroke(keystroke: &Keystroke) -> Option<KeyCombo> {
    let modifiers = keystroke.modifiers;
    let (key, is_shifted_symbol) = resolve_physical_key(&keystroke.key)?;
    Some(KeyCombo {
        code: find_code(&key)?,
        has_mod: modifiers.control || modifiers.platform,
        has_shift: modifiers.shift || is_shifted_symbol,
        has_alt: modifiers.alt,
    })
}

fn resolve_physical_key(key: &str) -> Option<(String, bool)> {
    let mut chars = key.chars();
    let (Some(first), None) = (chars.next(), chars.next()) else {
        return Some((key.to_string(), false));
    };
    if let Some((_, base)) = SHIFTED_SYMBOLS.iter().find(|(symbol, _)| *symbol == first) {
        return Some((base.to_string(), true));
    }
    let lower = first.to_lowercase().next().unwrap_or(first);
    for (letters, positions) in CYRILLIC_ROWS {
        if let Some(index) = letters.chars().position(|letter| letter == lower) {
            return positions.chars().nth(index).map(|c| (c.to_string(), false));
        }
    }
    if lower == 'ё' {
        return Some(("`".to_string(), false));
    }
    Some((lower.to_string(), false))
}

fn find_code(key: &str) -> Option<Cow<'static, str>> {
    let code_name = match key {
        "space" => "Space",
        "left" => "ArrowLeft",
        "right" => "ArrowRight",
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "escape" => "Escape",
        "enter" => "Enter",
        "tab" => "Tab",
        "backspace" => "Backspace",
        "delete" => "Delete",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "insert" => "Insert",
        "-" => "Minus",
        "=" => "Equal",
        "/" => "Slash",
        "\\" => "Backslash",
        "[" => "BracketLeft",
        "]" => "BracketRight",
        "," => "Comma",
        "." => "Period",
        ";" => "Semicolon",
        "'" => "Quote",
        "`" => "Backquote",
        _ => "",
    };
    if !code_name.is_empty() {
        return Some(Cow::Borrowed(code_name));
    }
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(letter), None) if letter.is_ascii_lowercase() => {
            Some(Cow::Owned(format!("Key{}", letter.to_ascii_uppercase())))
        }
        (Some(digit), None) if digit.is_ascii_digit() => Some(Cow::Owned(format!("Digit{digit}"))),
        (Some('f'), Some(_)) if key[1..].parse::<u8>().is_ok() => {
            Some(Cow::Owned(key.to_uppercase()))
        }
        _ => None,
    }
}
