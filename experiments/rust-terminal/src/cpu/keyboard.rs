use super::key_name;
/// X11 dead-key fallback for common Latin keyboard layouts.
pub(super) fn composed_key(sym: u32, pending: &mut Option<char>) -> Option<String> {
    if let Some(accent) = match sym {
        0xfe50 => Some('\u{300}'),
        0xfe51 => Some('\u{301}'),
        0xfe52 => Some('\u{302}'),
        0xfe53 => Some('\u{303}'),
        0xfe57 => Some('\u{308}'),
        0xfe5b => Some('\u{327}'),
        _ => None,
    } {
        *pending = Some(accent);
        return None;
    }
    let key = key_name(sym)?;
    let Some(mark) = pending.take() else {
        return Some(key);
    };
    if key.chars().count() != 1 {
        return Some(key);
    }
    let (chars, accents, standalone) = match mark {
        '\u{300}' => ("aeiouAEIOU", "àèìòùÀÈÌÒÙ", "`"),
        '\u{301}' => ("aeiouyAEIOUY", "áéíóúýÁÉÍÓÚÝ", "´"),
        '\u{302}' => ("aeiouAEIOU", "âêîôûÂÊÎÔÛ", "^"),
        '\u{303}' => ("aonAON", "ãõñÃÕÑ", "~"),
        '\u{308}' => ("aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ", "¨"),
        _ => ("cC", "çÇ", "¸"),
    };
    if key == " " {
        return Some(standalone.to_string());
    }
    Some(
        chars
            .find(key.as_str())
            .and_then(|i| accents.chars().nth(i))
            .map(|c| c.to_string())
            .unwrap_or(key),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn valencian_layout() {
        let mut pending = None;
        assert!(super::composed_key(0xfe50, &mut pending).is_none());
        assert_eq!(
            super::composed_key('a' as u32, &mut pending).as_deref(),
            Some("à")
        );
        assert_eq!(
            super::composed_key('ç' as u32, &mut pending).as_deref(),
            Some("ç")
        );
    }
}
