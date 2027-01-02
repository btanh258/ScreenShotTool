use crate::{seasons, settings};
use serde_json::{Value, json};
use std::path::PathBuf;

const KEY: &str = "beautify_presets";
pub(super) const BUILTIN_COUNT: usize = 7 + seasons::NAMES.len();
// Keep the three original config values stable. Illustrated backgrounds use
// the same light/dark pairs as the application, not the current system theme.
pub(super) const ART_START: usize = 3;
pub(super) const BACKGROUND_COUNT: usize = ART_START + seasons::COLORS.len();

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Style {
    pub padding: u32,
    pub radius: u32,
    pub shadow: u32,
    pub background: usize,
    pub start: u32,
    pub end: u32,
    pub wallpaper: PathBuf,
    pub frame: usize,
    pub ratio: usize,
    pub watermark: String,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            padding: 48,
            radius: 16,
            shadow: 45,
            background: 0,
            start: 0x1d3170,
            end: 0x68e0d3,
            wallpaper: PathBuf::new(),
            frame: 0,
            ratio: 0,
            watermark: String::new(),
        }
    }
}

impl Style {
    fn encode(&self) -> Value {
        json!({"padding":self.padding, "radius":self.radius, "shadow":self.shadow,
            "background":self.background, "start":self.start, "end":self.end,
            "wallpaper":self.wallpaper, "frame":self.frame, "ratio":self.ratio, "watermark":self.watermark})
    }

    fn decode(v: &Value) -> Option<Self> {
        let number = |k: &str, max: u64| v[k].as_u64().filter(|&n| n <= max).map(|n| n as u32);
        let watermark = v["watermark"].as_str()?;
        let wallpaper = v["wallpaper"].as_str()?;
        if watermark.chars().count() > 80
            || watermark.contains('\0')
            || wallpaper.contains('\0')
            || wallpaper.len() > 32768
        {
            return None;
        }
        Some(Self {
            padding: number("padding", 512)?,
            radius: number("radius", 256)?,
            shadow: number("shadow", 100)?,
            background: number("background", (BACKGROUND_COUNT - 1) as u64)? as usize,
            start: number("start", 0xffffff)?,
            end: number("end", 0xffffff)?,
            wallpaper: wallpaper.into(),
            frame: number("frame", 4)? as usize,
            ratio: number("ratio", 4)? as usize,
            watermark: watermark.into(),
        })
    }
}

fn builtins() -> Vec<(String, Style)> {
    let mut list: Vec<_> = [
        ("Đại dương", 0x1d3170, 0x68e0d3, 0, 0),
        ("Hoàng hôn", 0x663696, 0xffc472, 0, 0),
        ("Sáng", 0xf9fbff, 0xcbd8ef, 0, 0),
        ("Windows 11 · Lam ngọc", 0x0f346d, 0x81c6ff, 1, 1),
        ("macOS · Bình minh", 0xa83d72, 0xffd19a, 2, 2),
        ("iPhone · Tím khói", 0x302b55, 0xb3a8eb, 3, 4),
        ("Android · Bạc hà", 0x115347, 0x9cf2c1, 4, 4),
    ]
    .into_iter()
    .map(|(name, start, end, frame, ratio)| {
        (
            name.into(),
            Style {
                start,
                end,
                frame,
                ratio,
                ..Style::default()
            },
        )
    })
    .collect();
    for (i, name) in seasons::NAMES.iter().enumerate() {
        let light = seasons::COLORS[i * 2];
        let dark = seasons::COLORS[i * 2 + 1];
        list.push((
            name.to_string(),
            Style {
                background: ART_START + i * 2 + usize::from(matches!(i, 4 | 5)),
                padding: 88,
                start: light[9],
                end: seasons::blend(dark[5], light[7], 110),
                ..Style::default()
            },
        ));
    }
    list
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= 64 && !name.chars().any(char::is_control)
}

fn from_config(config: &Value) -> Vec<(String, Style)> {
    let mut list = builtins();
    if let Some(saved) = config[KEY].as_object() {
        for (name, value) in saved {
            if valid_name(name)
                && !list
                    .iter()
                    .any(|(n, _)| n.to_lowercase() == name.to_lowercase())
                && let Some(style) = Style::decode(value)
            {
                list.push((name.clone(), style));
            }
        }
    }
    list
}

pub(super) fn presets() -> Vec<(String, Style)> {
    from_config(&settings::load())
}

fn change(config: &Value, name: &str, style: &Style) -> Result<Value, String> {
    let name = name.trim();
    if !valid_name(name) {
        return Err("Tên mẫu cần từ 1 đến 64 ký tự.".into());
    }
    if builtins()
        .iter()
        .any(|(n, _)| n.to_lowercase() == name.to_lowercase())
    {
        return Err("Hãy chọn tên khác với các mẫu có sẵn.".into());
    }
    let value = style.encode();
    if Style::decode(&value).as_ref() != Some(style) {
        return Err("Thông số mẫu không hợp lệ.".into());
    }
    let mut saved = match &config[KEY] {
        Value::Null => serde_json::Map::new(),
        Value::Object(map) => map.clone(),
        _ => return Err("Không đọc được danh sách mẫu đã lưu. Cấu hình được giữ nguyên.".into()),
    };
    if saved
        .keys()
        .any(|n| n != name && n.to_lowercase() == name.to_lowercase())
    {
        return Err("Tên mẫu đã có. Hãy chọn đúng tên để cập nhật hoặc nhập tên mới.".into());
    }
    saved.insert(name.into(), value);
    Ok(Value::Object(saved))
}

pub(super) fn save_preset(name: &str, style: &Style) -> Result<(), String> {
    settings::set(KEY, change(&settings::load(), name, style)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_illustration_and_brightness_when_saving_a_custom_frame() {
        for (i, (_, preset)) in builtins().iter().skip(7).enumerate() {
            assert_eq!((preset.background - ART_START) / 2, i);
            for tone in 0..2 {
                let s = Style {
                    frame: 2,
                    background: ART_START + i * 2 + tone,
                    ..preset.clone()
                };
                let mut cfg = json!({});
                cfg[KEY] = change(&cfg, "Bộ ảnh", &s).unwrap();
                assert_eq!(from_config(&cfg).last().unwrap().1, s);
            }
        }
        let bad = Style {
            background: BACKGROUND_COUNT,
            ..Style::default()
        };
        assert!(Style::decode(&bad.encode()).is_none());
    }
    #[test]
    fn custom_styles_round_trip_without_overwriting_builtins() {
        let mut config = json!({});
        let mut s = Style {
            frame: 4,
            ratio: 3,
            wallpaper: "E:/Hình nền/biển.png".into(),
            background: 2,
            watermark: "© Tâm".into(),
            ..Style::default()
        };
        let defaults = from_config(&config);
        assert_eq!(defaults.len(), BUILTIN_COUNT);
        assert!(
            seasons::NAMES
                .iter()
                .all(|name| defaults.iter().any(|(n, _)| n == name))
        );
        assert!(change(&config, "TẾT VIỆT", &s).is_err());
        for radius in [16, 0, 50] {
            s.radius = radius;
            config[KEY] = change(&config, "Mẫu thử", &s).unwrap();
            let reloaded = from_config(&serde_json::from_str(&config.to_string()).unwrap());
            assert_eq!(reloaded.len(), BUILTIN_COUNT + 1);
            assert_eq!(reloaded.last().unwrap().1, s);
        }
        config[KEY]["Mẫu thử"]["padding"] = json!(99999999);
        assert_eq!(from_config(&config), defaults);
    }
}
