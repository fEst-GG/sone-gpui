use std::borrow::Cow;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyCombo {
    pub code: Cow<'static, str>,
    #[serde(rename = "mod")]
    pub has_mod: bool,
    #[serde(rename = "shift")]
    pub has_shift: bool,
    #[serde(rename = "alt")]
    pub has_alt: bool,
}

impl KeyCombo {
    pub const fn plain(code: &'static str) -> Self {
        Self::with(code, false, false, false)
    }

    pub const fn with(code: &'static str, has_mod: bool, has_shift: bool, has_alt: bool) -> Self {
        Self {
            code: Cow::Borrowed(code),
            has_mod,
            has_shift,
            has_alt,
        }
    }

    #[allow(dead_code)]
    pub fn format_combo(&self) -> String {
        let mut parts = Vec::new();
        if self.has_mod {
            parts.push("Ctrl".to_string());
        }
        if self.has_alt {
            parts.push("Alt".to_string());
        }
        if self.has_shift {
            parts.push("Shift".to_string());
        }
        parts.push(format_code(&self.code));
        parts.join(" + ")
    }
}

#[allow(dead_code)]
fn format_code(code: &str) -> String {
    let code_name = match code {
        "ArrowUp" => "↑",
        "ArrowDown" => "↓",
        "ArrowLeft" => "←",
        "ArrowRight" => "→",
        "Escape" => "Esc",
        "Delete" => "Del",
        "PageUp" => "PgUp",
        "PageDown" => "PgDn",
        "Equal" => "=",
        "Minus" => "-",
        "Slash" => "/",
        "Backslash" => "\\",
        "BracketLeft" => "[",
        "BracketRight" => "]",
        "Comma" => ",",
        "Period" => ".",
        "Semicolon" => ";",
        "Quote" => "'",
        "Backquote" => "`",
        _ => "",
    };
    if !code_name.is_empty() {
        return code_name.to_string();
    }
    if let Some(letter) = code.strip_prefix("Key") {
        return letter.to_string();
    }
    if let Some(digit) = code.strip_prefix("Digit") {
        return digit.to_string();
    }
    code.to_string()
}
