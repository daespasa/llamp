use super::key_name;
use x11rb::{
    connection::Connection,
    protocol::{
        xkb,
        xproto::{ConnectionExt, GetKeyboardMappingReply, KeyButMask},
    },
};

/// XKB reports the modifier rules for each key (e.g. Shift, Caps Lock,
/// level-three shift, Num Lock) and the symbols for each layout group.
/// Resolve from the event's state without a server round trip per key.
pub(super) enum Map {
    Server {
        first: u8,
        keys: Vec<xkb::KeySymMap>,
        types: Vec<xkb::KeyType>,
    },
    Core {
        first: u8,
        map: GetKeyboardMappingReply,
    },
}
impl Map {
    pub fn new(c: &impl Connection) -> anyhow::Result<Self> {
        if let Ok(map) = Self::xkb(c) {
            return Ok(map);
        }
        let first = c.setup().min_keycode;
        let map = c
            .get_keyboard_mapping(first, c.setup().max_keycode - first + 1)?
            .reply()?;
        Ok(Self::Core { first, map })
    }
    fn xkb(c: &impl Connection) -> anyhow::Result<Self> {
        anyhow::ensure!(xkb::use_extension(c, 1, 0)?.reply()?.supported);
        let id = xkb::ID::USE_CORE_KBD.into();
        let parts = xkb::MapPart::KEY_TYPES | xkb::MapPart::KEY_SYMS;
        let events = xkb::EventType::MAP_NOTIFY | xkb::EventType::NEW_KEYBOARD_NOTIFY;
        xkb::select_events(
            c,
            id,
            0u16.into(),
            events,
            parts,
            parts,
            &xkb::SelectEventsAux::default(),
        )?;
        let reply = xkb::get_map(
            c,
            id,
            parts,
            0u16.into(),
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0u16.into(),
            0,
            0,
            0,
            0,
            0,
            0,
        )?
        .reply()?;
        let (Some(keys), Some(types)) = (reply.map.syms_rtrn, reply.map.types_rtrn) else {
            anyhow::bail!("Incomplete XKB map")
        };
        Ok(Self::Server {
            first: reply.first_key_sym,
            keys,
            types,
        })
    }
    pub fn symbol(&self, code: u8, state: KeyButMask) -> Option<u32> {
        let flags = u16::from(state);
        let group = usize::from(flags >> 13 & 3);
        match self {
            Self::Server { first, keys, types } => {
                let key = keys.get(usize::from(code.checked_sub(*first)?))?;
                let count = usize::from(key.group_info & 0x0f);
                if count == 0 || key.width == 0 {
                    return None;
                }
                let g = if group < count {
                    group
                } else {
                    match key.group_info & 0xc0 {
                        0x40 => count - 1,
                        0x80 => usize::from(key.group_info >> 4 & 3).min(count - 1),
                        _ => group % count,
                    }
                };
                let kind = types.get(usize::from(*key.kt_index.get(g)?))?;
                let active = flags & u16::from(kind.mods_mask);
                let level = kind
                    .map
                    .iter()
                    .find(|e| e.active && u16::from(e.mods_mask) == active)
                    .map_or(0, |e| usize::from(e.level));
                if level >= usize::from(key.width) {
                    return None;
                }
                key.syms
                    .get(g * usize::from(key.width) + level)
                    .copied()
                    .filter(|sym| *sym != 0)
            }
            Self::Core { first, map } => {
                let n = usize::from(map.keysyms_per_keycode);
                let base = usize::from(code.checked_sub(*first)?) * n;
                let syms = map.keysyms.get(base..base + n)?;
                let start = if state.contains(KeyButMask::MOD5) && n > 4 {
                    4
                } else if (group != 0 || state.contains(KeyButMask::MOD5)) && n > 2 {
                    2
                } else {
                    0
                };
                let plain = *syms.get(start).filter(|s| **s != 0).or(syms.first())?;
                let keypad = (0xff95..=0xff9f).contains(&plain);
                let mut shift = state.contains(KeyButMask::SHIFT);
                if (keypad && state.contains(KeyButMask::MOD2))
                    || (state.contains(KeyButMask::LOCK)
                        && char::from_u32(plain).is_some_and(char::is_alphabetic))
                {
                    shift = !shift;
                }
                Some(
                    syms.get(start + usize::from(shift))
                        .copied()
                        .filter(|v| *v != 0)
                        .unwrap_or(plain),
                )
            }
        }
    }
}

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
