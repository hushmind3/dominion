//! Key name / character → X keysym mapping for the X11 transport.
//! Unknown names are refused, never guessed.

pub const KEYSYM_SHIFT_L: u32 = 0xffe1;
pub const KEYSYM_SHIFT_R: u32 = 0xffe2;

/// X keysym for a character: Latin-1 codepoints are their own keysym,
/// everything else uses the Unicode keysym range `0x01000000 + cp`.
pub fn keysym_for_char(ch: char) -> u32 {
    match ch {
        '\n' | '\r' => 0xff0d, // Return
        '\t' => 0xff09,        // Tab
        _ if (ch as u32) < 0x100 => ch as u32,
        _ => 0x0100_0000 + ch as u32,
    }
}

/// Tool-facing key name → keysym. Unknown names are refused, never
/// guessed; single characters type as themselves.
pub fn keysym_for_key_name(name: &str) -> Result<u32, String> {
    let lower = name.trim().to_lowercase();
    let keysym = match lower.as_str() {
        "enter" | "return" => 0xff0d,
        "escape" | "esc" => 0xff1b,
        "tab" => 0xff09,
        "space" => 0x0020,
        "backspace" => 0xff08,
        "delete" | "del" => 0xffff,
        "insert" | "ins" => 0xff63,
        "home" => 0xff50,
        "end" => 0xff57,
        "pageup" | "pgup" | "prior" => 0xff55,
        "pagedown" | "pgdn" | "next" => 0xff56,
        "up" | "arrowup" => 0xff52,
        "down" | "arrowdown" => 0xff54,
        "left" | "arrowleft" => 0xff51,
        "right" | "arrowright" => 0xff53,
        "capslock" => 0xffe5,
        "numlock" => 0xff7f,
        "scrolllock" => 0xff14,
        "printscreen" | "prtsc" | "print" => 0xff61,
        "pause" => 0xff13,
        "menu" => 0xff67,
        "ctrl" | "control" => 0xffe3,
        "alt" => 0xffe9,
        "shift" => 0xffe1,
        "super" | "win" | "meta" => 0xffeb,
        "minus" => 0x002d,
        "equal" => 0x003d,
        "comma" => 0x002c,
        "period" => 0x002e,
        "slash" => 0x002f,
        "backslash" => 0x005c,
        "semicolon" => 0x003b,
        "apostrophe" | "quote" => 0x0027,
        "bracketleft" => 0x005b,
        "bracketright" => 0x005d,
        "grave" | "backtick" => 0x0060,
        other => {
            if let Some(rest) = other.strip_prefix('f') {
                if let Ok(number) = rest.parse::<u32>() {
                    if (1..=35).contains(&number) {
                        return Ok(0xffbe + number - 1); // F1..
                    }
                }
            }
            let mut chars = name.trim().chars();
            if let (Some(only), None) = (chars.next(), chars.next()) {
                return Ok(keysym_for_char(only));
            }
            return Err(format!("지원하지 않는 키: {name}"));
        }
    };
    Ok(keysym)
}

pub fn keysym_for_modifier(name: &str) -> Result<u32, String> {
    Ok(match name.trim().to_lowercase().as_str() {
        "ctrl" | "control" => 0xffe3,
        "alt" | "menu" => 0xffe9,
        "shift" => 0xffe1,
        "super" | "win" | "meta" | "cmd" | "command" => 0xffeb,
        other => return Err(format!("지원하지 않는 수식자: {other}")),
    })
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keysym_mapping_covers_ascii_unicode_and_names() {
        assert_eq!(keysym_for_char('a'), 0x61);
        assert_eq!(keysym_for_char('A'), 0x41);
        assert_eq!(keysym_for_char('\n'), 0xff0d);
        assert_eq!(keysym_for_char('한'), 0x0100_0000 + '한' as u32);
        assert_eq!(keysym_for_key_name("Enter").unwrap(), 0xff0d);
        assert_eq!(keysym_for_key_name("ArrowUp").unwrap(), 0xff52);
        assert_eq!(keysym_for_key_name("f12").unwrap(), 0xffbe + 11);
        assert_eq!(keysym_for_key_name("q").unwrap(), 0x71);
        assert!(keysym_for_key_name("f99").is_err());
        assert!(keysym_for_key_name("nonsense").is_err());
        assert_eq!(keysym_for_modifier("ctrl").unwrap(), 0xffe3);
        assert!(keysym_for_modifier("fn").is_err());
    }
}
