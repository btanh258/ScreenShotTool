use serde_json::Value;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_DELETE, VK_ESCAPE, VK_F1, VK_F12, VK_RETURN,
    VK_SPACE,
};

pub(super) const CAPTIONS: [&str; 5] = [
    "Chụp màn hình",
    "Hoàn tác",
    "Làm lại",
    "Xóa vùng chọn",
    "Sửa văn bản",
];
pub(super) const ACTIONS: [&str; 5] = ["capture_hotkey", "undo", "redo", "delete", "edit_text"];
pub(super) const DEFAULTS: [&str; 5] = ["Alt+X", "Ctrl+Z", "Ctrl+Y", "Delete", "Double-click"];
const MODIFIERS: [(&str, u32); 4] = [
    ("Ctrl", MOD_CONTROL),
    ("Alt", MOD_ALT),
    ("Shift", MOD_SHIFT),
    ("Win", MOD_WIN),
];

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Shortcut {
    pub key: u32,
    pub modifiers: u32,
    pub text: String,
}

impl Shortcut {
    pub(crate) fn parse(
        value: &str,
        require_modifier: bool,
        allow_double_click: bool,
    ) -> Option<Self> {
        let value = value.trim();
        if allow_double_click && value.eq_ignore_ascii_case("double-click") {
            return Some(Self {
                key: 0,
                modifiers: 0,
                text: "Double-click".into(),
            });
        }

        let mut tokens = value.rsplit(['+', '-']).map(str::trim);
        let key = tokens.next()?.to_ascii_uppercase();
        let mut modifiers = 0;
        for token in tokens {
            let mask = match token.to_ascii_uppercase().as_str() {
                "CTRL" | "CONTROL" | "CONTROL_L" | "CONTROL_R" => MOD_CONTROL,
                "ALT" => MOD_ALT,
                "SHIFT" => MOD_SHIFT,
                "WIN" => MOD_WIN,
                _ => return None,
            };
            if modifiers & mask != 0 {
                return None;
            }
            modifiers |= mask;
        }
        if require_modifier && modifiers == 0 {
            return None;
        }

        let key = match key.as_str() {
            "DEL" | "DELETE" => VK_DELETE,
            "ESC" | "ESCAPE" => VK_ESCAPE,
            "SPACE" => VK_SPACE,
            "ENTER" | "RETURN" => VK_RETURN,
            _ if key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric() => {
                u16::from(key.as_bytes()[0])
            }
            _ => {
                let number: u16 = key.strip_prefix('F')?.parse().ok()?;
                if !(1..=12).contains(&number) {
                    return None;
                }
                VK_F1 + number - 1
            }
        };

        Self::from_key(key, modifiers)
    }

    pub(super) fn from_key(key: u16, modifiers: u32) -> Option<Self> {
        let name = match key {
            0x30..=0x39 | 0x41..=0x5a => char::from_u32(u32::from(key))?.to_string(),
            VK_F1..=VK_F12 => format!("F{}", key - VK_F1 + 1),
            VK_DELETE => "Delete".to_owned(),
            VK_ESCAPE => "Esc".to_owned(),
            VK_SPACE => "Space".to_owned(),
            VK_RETURN => "Enter".to_owned(),
            _ => return None,
        };
        let text = MODIFIERS
            .into_iter()
            .filter(|&(_, mask)| modifiers & mask != 0)
            .map(|(name, _)| name)
            .chain(std::iter::once(name.as_str()))
            .collect::<Vec<_>>()
            .join("+");
        Some(Self {
            key: u32::from(key),
            modifiers,
            text,
        })
    }
}

pub(super) fn configured(config: &Value) -> [String; 5] {
    std::array::from_fn(|index| {
        let group = if index == 0 {
            config
        } else {
            &config["editor_hotkeys"]
        };
        group[ACTIONS[index]]
            .as_str()
            .and_then(|value| Shortcut::parse(value, index < 3, index == 4))
            .map_or_else(|| DEFAULTS[index].to_owned(), |key| key.text)
    })
}

pub(super) fn validate(inputs: &[String; 5]) -> Result<[String; 5], String> {
    let mut values: [String; 5] = std::array::from_fn(|_| String::new());
    for (index, input) in inputs.iter().enumerate() {
        let caption = CAPTIONS[index];
        let input = if index == 4 && input.trim().is_empty() {
            DEFAULTS[index]
        } else {
            input
        };
        let shortcut = Shortcut::parse(input, index < 3, index == 4)
            .ok_or_else(|| format!("«{caption}» cần một tổ hợp hợp lệ."))?;
        // State::key checks custom bindings first. Do not let them hide built-in actions.
        let reserved = match shortcut.text.as_str() {
            "Ctrl+O" => Some("Mở ảnh"),
            "Ctrl+S" => Some("Lưu ảnh"),
            "Ctrl+C" => Some("Sao chép"),
            "Ctrl+V" => Some("Dán ảnh vào trang trống"),
            "Ctrl+A" => Some("Chọn tất cả"),
            "Ctrl+0" => Some("Thu phóng vừa khung"),
            "Enter" | "Esc" => Some("Xác nhận hoặc hủy cắt"),
            "Space" => Some("Di chuyển ảnh"),
            "F1" => Some("Giới thiệu"),
            "Alt+F4" => Some("Đóng cửa sổ"),
            key if key.len() == 1 && key.as_bytes()[0].is_ascii_digit() => Some("Chọn công cụ"),
            _ => None,
        };
        if let Some(action) = reserved {
            return Err(format!(
                "{} đã dùng cho «{action}». Hãy chọn phím khác.",
                shortcut.text
            ));
        }
        if let Some(conflict) = values[..index]
            .iter()
            .position(|value| value == &shortcut.text)
        {
            return Err(format!(
                "«{caption}» trùng phím với «{}».",
                CAPTIONS[conflict]
            ));
        }
        values[index] = shortcut.text;
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_legacy_aliases_and_modifier_order() {
        let key = Shortcut::parse("Shift-control_l-return", true, false).unwrap();
        assert_eq!(key.modifiers, MOD_SHIFT | MOD_CONTROL);
        assert_eq!(key.key, u32::from(VK_RETURN));
        assert_eq!(key.text, "Ctrl+Shift+Enter");
        assert_eq!(
            Shortcut::parse("alt+F12", true, false).unwrap().text,
            "Alt+F12"
        );
    }

    #[test]
    fn rejects_incomplete_duplicate_or_unknown_keys() {
        for value in ["", "Ctrl", "Ctrl+Ctrl+X", "Ctrl+F13", "Ctrl++X", "Ctrl+?"] {
            assert!(Shortcut::parse(value, true, false).is_none(), "{value}");
        }
        assert!(Shortcut::parse("Delete", true, false).is_none());
        assert!(Shortcut::parse("Double-click", false, false).is_none());
    }

    #[test]
    fn fixed_editor_bindings_cannot_be_shadowed() {
        for key in [
            "CONTROL-s",
            "Ctrl+C",
            "Ctrl+V",
            "Ctrl+A",
            "Ctrl+O",
            "Ctrl+0",
            "RETURN",
            "Escape",
            "Space",
            "F1",
            "0",
            "9",
            "Alt+F4",
        ] {
            let mut keys = DEFAULTS.map(str::to_owned);
            keys[3] = key.into();
            assert!(validate(&keys).is_err(), "{key}");
        }
        let mut keys = DEFAULTS.map(str::to_owned);
        keys[3] = "Ctrl+Shift+S".into();
        assert!(validate(&keys).is_ok());
    }

    #[test]
    fn validates_cross_action_conflicts_and_blank_text_binding() {
        let mut values = DEFAULTS.map(str::to_owned);
        values[4].clear();
        assert_eq!(validate(&values).unwrap()[4], DEFAULTS[4]);
        values[0] = "CONTROL-z".into();
        assert!(validate(&values).unwrap_err().contains("Chụp màn hình"));
    }
}
