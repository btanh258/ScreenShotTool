#[derive(Clone, Copy, Debug)]
pub(super) struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

impl Hsv {
    pub(super) fn from_rgb(rgb: u32, fallback_hue: f32) -> Self {
        let red = ((rgb >> 16) & 0xff) as f32;
        let green = ((rgb >> 8) & 0xff) as f32;
        let blue = (rgb & 0xff) as f32;
        let maximum = red.max(green).max(blue);
        let minimum = red.min(green).min(blue);
        let chroma = maximum - minimum;
        let v = maximum / 255.0;

        if chroma == 0.0 {
            return Self {
                h: fallback_hue,
                s: 0.0,
                v,
            };
        }

        let sector = if maximum == red {
            (green - blue) / chroma
        } else if maximum == green {
            (blue - red) / chroma + 2.0
        } else {
            (red - green) / chroma + 4.0
        };
        Self {
            h: (sector * 60.0).rem_euclid(360.0),
            s: chroma / maximum,
            v,
        }
    }

    pub(super) fn rgb(self) -> u32 {
        tint_rgb(
            hue_rgb(self.h),
            self.s.clamp(0.0, 1.0),
            self.v.clamp(0.0, 1.0) * 255.0,
        )
    }

    pub(super) fn from_hsl(h: f32, s: f32, l: f32) -> Self {
        let chroma = 2.0 * l.min(1.0 - l) * s;
        let v = l + chroma / 2.0;
        let s = if v == 0.0 { 0.0 } else { chroma / v };
        Self { h, s, v }
    }

    pub(super) fn hsl(self) -> [f32; 3] {
        let chroma = self.v * self.s;
        let lightness = self.v - chroma / 2.0;
        let maximum_chroma = 2.0 * lightness.min(1.0 - lightness);
        let saturation = if maximum_chroma == 0.0 {
            0.0
        } else {
            (chroma / maximum_chroma).min(1.0)
        };
        [self.h, saturation, lightness]
    }
}

pub(super) fn parse_hex(input: &str) -> Option<u32> {
    let digits = input.strip_prefix('#').unwrap_or(input);
    if !matches!(digits.len(), 3 | 6) || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    if digits.len() == 6 {
        return Some(value);
    }
    let red = (value >> 8) * 17;
    let green = ((value >> 4) & 0xf) * 17;
    let blue = (value & 0xf) * 17;
    Some((red << 16) | (green << 8) | blue)
}

fn hue_rgb(hue: f32) -> [f32; 3] {
    let sector = hue.rem_euclid(360.0) / 60.0;
    let index = sector as u32;
    let fraction = sector - index as f32;
    match index {
        0 => [1.0, fraction, 0.0],
        1 => [1.0 - fraction, 1.0, 0.0],
        2 => [0.0, 1.0, fraction],
        3 => [0.0, 1.0 - fraction, 1.0],
        4 => [fraction, 0.0, 1.0],
        _ => [1.0, 0.0, 1.0 - fraction],
    }
}

fn tint_rgb(hue: [f32; 3], saturation: f32, value_byte: f32) -> u32 {
    let tint = value_byte * saturation;
    let white = value_byte - tint;
    let [red, green, blue] = hue.map(|channel| (white + tint * channel + 0.5) as u32);
    (red << 16) | (green << 8) | blue
}

pub(super) fn sv_bitmap(hue: f32, width: usize, height: usize) -> Vec<u32> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let hue = hue_rgb(hue);
    let saturation_step = 1.0 / (width - 1).max(1) as f32;
    let value_steps = (height - 1).max(1);
    let value_step = 255.0 / value_steps as f32;
    let mut pixels = Vec::with_capacity(width * height);
    for y in 0..height {
        let value_byte = (value_steps - y) as f32 * value_step;
        for x in 0..width {
            pixels.push(tint_rgb(hue, x as f32 * saturation_step, value_byte));
        }
    }
    pixels
}

pub(super) fn hue_bitmap(width: usize) -> Vec<u32> {
    let hue_step = 360.0 / width.saturating_sub(1).max(1) as f32;
    (0..width)
        .map(|x| tint_rgb(hue_rgb(x as f32 * hue_step), 1.0, 255.0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_and_hsv_round_trip() {
        for red in (0..=255).step_by(5) {
            for green in (0..=255).step_by(17) {
                for blue in (0..=255).step_by(17) {
                    let rgb = (red << 16) | (green << 8) | blue;
                    let hsv = Hsv::from_rgb(rgb, 210.0);
                    assert_eq!(hsv.rgb(), rgb);
                    let [hue, saturation, lightness] = hsv.hsl();
                    assert_eq!(Hsv::from_hsl(hue, saturation, lightness).rgb(), rgb);
                }
            }
        }
    }

    #[test]
    fn achromatic_colors_keep_the_previous_hue() {
        for rgb in [0x000000, 0x808080, 0xffffff] {
            let hsv = Hsv::from_rgb(rgb, 360.0);
            assert_eq!(hsv.h, 360.0);
            assert_eq!(hsv.s, 0.0);
            assert_eq!(hsv.v, (rgb & 0xff) as f32 / 255.0);
        }
    }

    #[test]
    fn hsl_preserves_hue_and_handles_lightness_endpoints() {
        for lightness in [0.0, 1.0] {
            assert_eq!(
                Hsv::from_hsl(300.0, 0.5, lightness).hsl(),
                [300.0, 0.0, lightness]
            );
        }
        assert_eq!(Hsv::from_hsl(120.0, 0.5, 0.5).rgb(), 0x40bf40);
        assert_eq!(Hsv::from_hsl(360.0, 1.0, 0.5).hsl(), [360.0, 1.0, 0.5]);
    }

    #[test]
    fn accepts_three_and_six_hex_digits_without_signs_or_whitespace() {
        assert_eq!(parse_hex("#aB3"), Some(0xaabb33));
        assert_eq!(parse_hex("aB3"), Some(0xaabb33));
        assert_eq!(parse_hex("#0aB3F5"), Some(0x0ab3f5));
        assert_eq!(parse_hex("000000"), Some(0x000000));

        for invalid in [
            "", "#", "#ab", "abc0", "12345678", "#12g", "##af", "+ab", "-abcde", "# abc", "abc ",
            "aé",
        ] {
            assert_eq!(parse_hex(invalid), None, "{invalid:?}");
        }
    }

    #[test]
    fn gradient_fills_rows_top_to_bottom() {
        assert_eq!(
            sv_bitmap(120.0, 3, 3),
            [
                0xffffff, 0x80ff80, 0x00ff00, 0x808080, 0x408040, 0x008000, 0, 0, 0
            ]
        );
        assert_eq!(
            hue_bitmap(7),
            [
                0xff0000, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000
            ]
        );
    }

    #[test]
    fn gradient_supports_empty_and_single_pixel_axes() {
        assert!(sv_bitmap(0.0, 0, 2).is_empty());
        assert!(sv_bitmap(0.0, 2, 0).is_empty());
        assert_eq!(sv_bitmap(240.0, 2, 1), [0xffffff, 0x0000ff]);
        assert_eq!(sv_bitmap(240.0, 1, 2), [0xffffff, 0]);
        assert!(hue_bitmap(0).is_empty());
        assert_eq!(hue_bitmap(1), [0xff0000]);
    }
}
