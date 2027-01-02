//! One-pass presentation layer. The editable image stays in the caller's document;
//! neither previews nor wallpapers are cached between calls.
use super::style::Style;
use image::{ImageDecoder, RgbaImage};
use windows_sys::Win32::Graphics::GdiPlus as gp;
use windows_sys::core::w;

const MAX_PIXELS: u32 = 32 * 1024 * 1024;
const MAX_SIDE: u32 = 65_535;
const TOO_LARGE: &str = "Ảnh sau khi làm đẹp quá lớn. Hãy giảm khoảng đệm hoặc cắt ảnh.";
const TEXT_ERROR: &str = "Không thể vẽ chữ ký trên ảnh.";

#[derive(Clone, Copy)]
struct Layout {
    width: u32,
    height: u32,
    left: u32,
    top: u32,
    w: u32,
    h: u32,
    side: u32,
    header: u32,
    bottom: u32,
    caption: u32,
    radius: f32,
}

fn layout(width: u32, height: u32, s: &Style) -> Result<Layout, String> {
    if width == 0 || height == 0 {
        return Err("Ảnh trống, không thể làm đẹp.".into());
    }
    if width > MAX_SIDE || height > MAX_SIDE || width > MAX_PIXELS / height {
        return Err(TOO_LARGE.into());
    }
    if s.padding > 512
        || s.radius > 256
        || s.shadow > 100
        || s.background >= super::style::BACKGROUND_COUNT
        || s.frame > 4
        || s.ratio > 4
    {
        return Err("Thông số làm đẹp ảnh không hợp lệ.".into());
    }
    let short = width.min(height);
    let bar = (width / 30).clamp(22, 64);
    let bezel = (short / 52).clamp(4, 24);
    let (side, header, bottom) = match s.frame {
        1 | 2 => (2, bar, 2),
        3 => (bezel, (4 * bezel).max(28), 3 * bezel),
        4 => (bezel, (3 * bezel).max(26), 2 * bezel),
        _ => (0, 0, 0),
    };
    // A signature lives in the bottom margin, never on top of the document.
    let caption = if s.watermark.trim().is_empty() {
        0
    } else {
        (short / 20).clamp(30, 112)
    };
    let pad = s.padding;
    let horizontal = 2 * (pad + side);
    let vertical = pad + header + bottom + caption.max(pad);
    let mut w = width;
    let mut h = height;
    let (out_w, out_h) = if s.ratio == 0 {
        (width + horizontal, height + vertical)
    } else {
        let (a, b) = [(1, 1), (16, 9), (4, 3), (1, 1), (9, 16)][s.ratio];
        // Integer multiples ensure an exact output aspect ratio. If extending
        // a long page would exhaust the budget, shrink the content uniformly.
        let units = (width + horizontal)
            .div_ceil(a)
            .max((height + vertical).div_ceil(b));
        let cap = (MAX_PIXELS / (a * b)).isqrt().min(MAX_SIDE / a.max(b));
        if units > cap {
            let fit = ((cap * a - horizontal) as f64 / width as f64)
                .min((cap * b - vertical) as f64 / height as f64);
            w = ((width as f64 * fit).round() as u32).max(1);
            h = ((height as f64 * fit).round() as u32).max(1);
        }
        (a * units.min(cap), b * units.min(cap))
    };
    if out_w > MAX_SIDE || out_h > MAX_SIDE || out_w > MAX_PIXELS / out_h {
        return Err(TOO_LARGE.into());
    }
    Ok(Layout {
        width: out_w,
        height: out_h,
        left: (out_w - w) / 2,
        top: pad + header + (out_h - h - vertical) / 2,
        w,
        h,
        side,
        header,
        bottom,
        caption,
        radius: (s.radius as f32).min(w.min(h) as f32 / 2.),
    })
}

pub(super) fn content_rect(
    width: u32,
    height: u32,
    style: &Style,
) -> Result<(u32, u32, u32, u32), String> {
    let l = layout(width, height, style)?;
    Ok((l.left, l.top, l.w, l.h))
}

pub(super) fn apply(image: &RgbaImage, style: &Style) -> Result<RgbaImage, String> {
    let l = layout(image.width(), image.height(), style)?;
    render(image, style, l, l.width, l.height)
}

pub(super) fn preview(
    image: &RgbaImage,
    style: &Style,
    max_width: u32,
    max_height: u32,
) -> Result<RgbaImage, String> {
    if max_width == 0 || max_height == 0 {
        return Err("Vùng xem trước trống.".into());
    }
    let l = layout(image.width(), image.height(), style)?;
    let zoom = (max_width as f64 / l.width as f64)
        .min(max_height as f64 / l.height as f64)
        .min(1.);
    render(
        image,
        style,
        l,
        ((l.width as f64 * zoom).round() as u32).max(1),
        ((l.height as f64 * zoom).round() as u32).max(1),
    )
}

type Rgb = [f32; 3];
fn rgb(value: u32) -> Rgb {
    let [_, r, g, b] = value.to_be_bytes();
    [r as f32, g as f32, b as f32]
}
fn mix(from: Rgb, to: Rgb, amount: f32) -> Rgb {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * amount)
}
fn over(base: Rgb, pixel: &image::Rgba<u8>, coverage: f32) -> Rgb {
    let [r, g, b, a] = pixel.0;
    mix(
        base,
        [r as f32, g as f32, b as f32],
        coverage * a as f32 / 255.,
    )
}

// Distances in output pixels. Coverage is evaluated at pixel centres.
fn rounded(x: f32, y: f32, half_w: f32, half_h: f32, r: f32) -> f32 {
    let dx = x.abs() - half_w + r;
    let dy = y.abs() - half_h + r;
    if dx > 0. && dy > 0. {
        (dx * dx + dy * dy).sqrt() - r
    } else {
        dx.max(dy) - r
    }
}

// Signed distances in a 14-unit icon grid. The group on each side is scaled
// to fit between the device rim and camera, independent of image height.
fn status_icon(x: f32, y: f32, right: bool, iphone: bool) -> f32 {
    if right {
        // Wi-Fi: concentric arcs and a dot at the bottom of the fan.
        let dx = x - 10.;
        let dy = y - 5.;
        let r = dx.hypot(dy);
        let wifi = ((r - 10.5).abs().min((r - 6.3).abs()) - 1.15)
            .max(dx.abs() + dy * 1.13)
            .min(r - 1.95);
        let bx = x - 36.;
        let shell = rounded(bx, y, 10.8, 5.4, 2.5).abs() - 0.72;
        let charge = rounded(bx + 1.8, y, 6.9, 3.35, 1.15);
        let cap = rounded(bx - 13., y, 0.85, 2.15, 0.8);
        return wifi.min(shell.min(charge).min(cap));
    }
    let signal = if iphone {
        let mut bars = f32::INFINITY;
        for i in 0..4 {
            let h = 2. + 1.4 * i as f32;
            bars = bars.min(rounded(x - 2. - i as f32 * 4.7, y - 6. + h, 1.75, h, 0.85));
        }
        bars
    } else {
        // Android's triangular signal meter, with a small unfilled tip.
        (x - 16.)
            .max(y - 6.)
            .max((16. - x) * 0.83 - y - 6.)
            .max(-y - 3.5)
    };
    let x = x - 29.;
    let line = |x: f32, y: f32, hw: f32, hh: f32| (x.abs() - hw).max(y.abs() - hh);
    let five = line(x, y + 5.2, 4., 0.95)
        .min(line(x + 3., y + 2.9, 1., 2.6))
        .min(line(x - 0.25, y + 0.55, 3.4, 0.95))
        .min(line(x - 3., y - 2.3, 1., 2.95))
        .min(line(x + 0.15, y - 5.1, 3.85, 0.95));
    let gx = x - 11.8;
    let g = ((gx.hypot(y) - 5.15).abs() - 1.)
        .max((gx - 2.).min(-y - 0.15))
        .min(line(gx - 3.2, y - 0.8, 2.9, 0.95))
        .min(line(gx - 5.15, y - 2.5, 0.95, 2.4));
    signal.min(five).min(g)
}

fn frame_ink(kind: usize, x: f32, y: f32, l: Layout, rim: f32, aa: f32) -> Rgb {
    let w = (l.w + 2 * l.side) as f32;
    let h = (l.h + l.header + l.bottom) as f32;
    let bar = l.header as f32;
    let ink = |base, color, d: f32| mix(rgb(base), rgb(color), (0.5 - d / aa).clamp(0., 1.));
    if kind <= 2 {
        let face = if kind == 1 { 0xf3f6fa } else { 0xe8e8ec };
        if y > bar - 1. || w < 28. {
            return rgb(0xb4bdcc);
        }
        let u = (w / 6.).min(bar);
        let cy = y - bar * 0.5;
        if kind == 2 {
            for (i, color) in [0xff6058, 0xffbd44, 0x28c840].into_iter().enumerate() {
                let dx = x - u * (0.53 + i as f32 * 0.58);
                let d = (dx * dx + cy * cy).sqrt() - u * 0.19;
                if d < aa {
                    return ink(face, color, d);
                }
            }
        } else {
            let dx = w - x;
            let cross = dx - u * 0.62;
            let square = dx - u * 1.87;
            let line = dx - u * 3.12;
            let t = (u * 0.017).max(0.55);
            let d = ((cross.abs() - cy.abs()).abs() * 0.707 - t)
                .max(cross.abs().max(cy.abs()) - u * 0.14)
                .min(((square.abs().max(cy.abs()) - u * 0.13).abs()) - t)
                .min((line.abs() - u * 0.15).max(cy.abs() - t));
            if x < u * 1.2 {
                let logo = (x - u * 0.6).abs();
                return ink(
                    face,
                    0x1976d2,
                    (logo.max(cy.abs()) - u * 0.2).max(t - logo.min(cy.abs())),
                );
            }
            return ink(face, 0x343a44, d);
        }
        return rgb(face);
    }
    let iphone = kind == 3;
    let body = if iphone { 0x191a1f } else { 0x303c43 };
    let bevel = if iphone { 0xb7b2ad } else { 0x859ca4 };
    if rim > -(l.side as f32 * 0.32) {
        return ink(
            body,
            bevel,
            (-rim - l.side as f32 * 0.18).abs() - l.side as f32 * 0.11,
        );
    }
    let dx = x - w * 0.5;
    if y < bar {
        let cy = y - bar * 0.53;
        let r = bar * 0.23;
        let length = if iphone {
            (w * 0.14).min(bar * 1.45).max(r)
        } else {
            r
        };
        let inset = l.side as f32 * 1.5 + bar * 0.20;
        let unit = (bar / 30.).min((w * 0.5 - length - inset) / 56.);
        if unit >= 0.44 && dx.abs() > length + unit * 2. {
            let right = dx > 0.;
            let u = if right {
                50. - (w - x - inset) / unit
            } else {
                (x - inset) / unit
            };
            if (-2.0..=52.).contains(&u) {
                return ink(
                    body,
                    0xf5f8ff,
                    status_icon(u, cy / unit, right, iphone) * unit,
                );
            }
        }
        let d = rounded(dx, cy, length, r, r);
        let lens = dx - (length - r) * 0.9;
        if lens * lens + cy * cy < r * r * 0.31 {
            return rgb(0x25324d);
        }
        return ink(body, 0x050608, d);
    }
    if y > h - l.bottom as f32 {
        let thickness = l.bottom as f32 * 0.077;
        return ink(
            body,
            0xe5e7eb,
            rounded(
                dx,
                y - h + l.bottom as f32 * 0.5,
                w * if iphone { 0.15 } else { 0.105 },
                thickness,
                thickness,
            ),
        );
    }
    rgb(body)
}

fn wallpaper(style: &Style) -> Result<RgbaImage, String> {
    let decoder = image::ImageReader::open(&style.wallpaper)
        .and_then(image::ImageReader::with_guessed_format)
        .map_err(|e| format!("Không mở được hình nền: {e}"))?
        .into_decoder()
        .map_err(|e| e.to_string())?;
    let (w, h) = decoder.dimensions();
    if w == 0
        || h == 0
        || w > MAX_SIDE
        || h > MAX_SIDE
        || w > 16_777_216 / h
        || decoder.total_bytes() > 64 * 1024 * 1024
    {
        return Err("Hãy chọn hình nền nhỏ hơn 16 megapixel.".into());
    }
    // Reuse load_image's decoder path after the header check. Do not reopen
    // the file: it might change size between the check and the actual decode.
    crate::tray::decode_image(decoder)
}

fn render(
    image: &RgbaImage,
    s: &Style,
    l: Layout,
    width: u32,
    height: u32,
) -> Result<RgbaImage, String> {
    let wallpaper = (s.background == 2).then(|| wallpaper(s)).transpose()?;
    let art = s.background.checked_sub(super::style::ART_START).map(|id| {
        let margin = l.height - l.top - l.h - l.bottom;
        // Use the same layout proportions for the dialog and full export.
        crate::seasons::screenshot_art(
            id,
            l.width,
            l.height,
            margin,
            l.top - l.header,
            (width, height),
        )
    });
    let sx = l.width as f32 / width as f32;
    let sy = l.height as f32 / height as f32;
    let aa = sx.max(sy);
    let left = (l.left as f32 / sx).round() as u32;
    let top = (l.top as f32 / sy).round() as u32;
    let w = (((l.left + l.w) as f32 / sx).round() as u32 - left).max(1);
    let h = (((l.top + l.h) as f32 / sy).round() as u32 - top).max(1);
    let small;
    let source = if (w, h) == image.dimensions() {
        image
    } else {
        small = image::imageops::thumbnail(image, w, h);
        &small
    };
    let start = rgb(s.start);
    let end = rgb(s.end);
    let mut out = Vec::new();
    out.try_reserve_exact((width * height * 4) as usize)
        .map_err(|_| "Không đủ bộ nhớ để làm đẹp ảnh.")?;
    let half_w = l.w as f32 * 0.5;
    let half_h = l.h as f32 * 0.5;
    let outer_w = half_w + l.side as f32;
    let outer_h = half_h + (l.header + l.bottom) as f32 * 0.5;
    let outer_r = if s.frame == 0 {
        l.radius
    } else {
        let curve = if s.frame >= 3 {
            l.side as f32 * 3.
        } else {
            l.header as f32 * 0.28
        };
        curve.min(outer_w.min(outer_h))
    };
    let blur = (s.padding as f32 * 0.68).clamp(4., 100.);
    let cover = wallpaper
        .as_ref()
        .map(|bg| (bg.width() as f32 / width as f32).min(bg.height() as f32 / height as f32))
        .unwrap_or(1.);
    for y in 0..height {
        let py = (y as f32 + 0.5) * sy - l.top as f32;
        let cy = py - half_h;
        let fy = py + l.header as f32 - outer_h;
        let ty = y as f32 / (height - 1).max(1) as f32;
        for x in 0..width {
            let cx = (x as f32 + 0.5) * sx - l.left as f32 - half_w;
            // The title/status bar already supplies the top corners. A second
            // radius on the screenshot leaves two visible scoops at the join.
            let radius = if s.frame != 0 && cy < 0. {
                0.
            } else {
                l.radius
            };
            let edge = rounded(cx, cy, half_w, half_h, radius);
            let pixel = if (left..left + w).contains(&x) && (top..top + h).contains(&y) {
                Some(source.get_pixel(x - left, y - top))
            } else {
                None
            };
            if let Some(p) = pixel
                && p[3] == 255
                && edge <= -0.5 * aa
            {
                out.extend_from_slice(&p.0);
                continue;
            }
            let mut color = if let Some(bg) = &art {
                let sample =
                    |v: u32, dim: u32, size: u32| ((2 * v + 1) * size / (2 * dim)).min(size - 1);
                bg.get_pixel(sample(x, width, bg.width()), sample(y, height, bg.height()))
                    .0
                    .map(f32::from)
            } else if let Some(bg) = &wallpaper {
                let sample = |v: u32, dim: u32, size: u32| {
                    (((v as f32 + 0.5 - dim as f32 * 0.5) * cover + size as f32 * 0.5) as u32)
                        .min(size - 1)
                };
                over(
                    start,
                    bg.get_pixel(sample(x, width, bg.width()), sample(y, height, bg.height())),
                    1.,
                )
            } else if s.background == 0 {
                let t = 0.5 * (x as f32 / (width - 1).max(1) as f32 + ty);
                mix(start, end, t * t * (3. - 2. * t))
            } else {
                start
            };
            let rim = rounded(cx, fy, outer_w, outer_h, outer_r);
            if s.shadow > 0 {
                let d = rounded(cx, fy - blur * 0.3, outer_w, outer_h, outer_r);
                let u = (0.5 - d / (2. * blur)).clamp(0., 1.);
                let shade = s.shadow as f32
                    * 0.009
                    * u
                    * u
                    * (3. - 2. * u)
                    * (1. + rim / blur).clamp(0., 1.);
                color = mix(color, [0.; 3], shade);
            }
            if s.frame != 0 && rim < aa * 0.5 {
                let frame = frame_ink(s.frame, cx + outer_w, fy + outer_h, l, rim, aa);
                color = mix(color, frame, (0.5 - rim / aa).clamp(0., 1.));
            }
            if let Some(p) = pixel {
                color = over(color, p, (0.5 - edge / aa).clamp(0., 1.));
            }
            out.extend(color.map(|v| v.round() as u8));
            out.push(255);
        }
    }
    drop(wallpaper);
    let mut result = RgbaImage::from_raw(width, height, out).ok_or(TOO_LARGE)?;
    if l.caption != 0 {
        let available =
            height.saturating_sub(((l.top + l.h + l.bottom) as f32 / sy).round() as u32);
        let band = ((l.caption as f32 / sy).round() as u32).min(available);
        watermark(&mut result, s.watermark.trim(), band)?;
    }
    Ok(result)
}

// Draw white Unicode text on a dark inset label. White is invariant to the
// RGBA/BGRA channel order, so GDI+ can target the output buffer directly.
#[derive(Default)]
struct Label {
    bitmap: *mut gp::GpBitmap,
    graphics: *mut gp::GpGraphics,
    family: *mut gp::GpFontFamily,
    font: *mut gp::GpFont,
    brush: *mut gp::GpSolidFill,
    format: *mut gp::GpStringFormat,
}
impl Drop for Label {
    fn drop(&mut self) {
        unsafe {
            if !self.format.is_null() {
                gp::GdipDeleteStringFormat(self.format);
            }
            if !self.brush.is_null() {
                gp::GdipDeleteBrush(self.brush.cast());
            }
            if !self.font.is_null() {
                gp::GdipDeleteFont(self.font);
            }
            if !self.family.is_null() {
                gp::GdipDeleteFontFamily(self.family);
            }
            if !self.graphics.is_null() {
                gp::GdipDeleteGraphics(self.graphics);
            }
            if !self.bitmap.is_null() {
                gp::GdipDisposeImage(self.bitmap.cast());
            }
        }
    }
}
fn watermark(image: &mut RgbaImage, value: &str, band: u32) -> Result<(), String> {
    let (width, height) = image.dimensions();
    if width < 4 || band < 2 {
        return Ok(());
    }
    if !super::graphics::initialize() {
        return Err(TEXT_ERROR.into());
    }
    let text: Vec<u16> = value.replace(['\n', '\r'], " ").encode_utf16().collect();
    let size = band as f32 * 0.46;
    let mut label = Label::default();
    let mut measured = gp::RectF::default();
    let mut rect = gp::RectF {
        X: 0.,
        Y: 0.,
        Width: width as f32,
        Height: band as f32,
    };
    let start = ((height - band) * width * 4) as usize;
    let pixels = image.as_mut()[start..].as_mut_ptr();
    unsafe {
        if gp::GdipCreateBitmapFromScan0(
            width as i32,
            band as i32,
            (width * 4) as i32,
            0x26200a,
            pixels,
            &mut label.bitmap,
        ) != gp::Ok
            || gp::GdipGetImageGraphicsContext(label.bitmap.cast(), &mut label.graphics) != gp::Ok
            || gp::GdipCreateFontFamilyFromName(
                w!("Segoe UI"),
                std::ptr::null_mut(),
                &mut label.family,
            ) != gp::Ok
            || gp::GdipCreateFont(
                label.family,
                size,
                gp::FontStyleBold,
                gp::UnitPixel,
                &mut label.font,
            ) != gp::Ok
            || gp::GdipStringFormatGetGenericTypographic(&mut label.format) != gp::Ok
            || gp::GdipCreateSolidFill(0xaa000000, &mut label.brush) != gp::Ok
            || gp::GdipMeasureString(
                label.graphics,
                text.as_ptr(),
                text.len() as i32,
                label.font,
                &gp::RectF::default(),
                label.format,
                &mut measured,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ) != gp::Ok
        {
            return Err(TEXT_ERROR.into());
        }
        let zoom = (rect.Width / (measured.Width + size * 2.)).min(1.);
        let gutter = (band as f32 * 0.14).min(rect.Width * 0.05);
        let box_width = (measured.Width + size * 1.5) * zoom;
        rect.X = (width as f32 - box_width - gutter).max(0.);
        rect.Width = box_width;
        if gp::GdipFillRectangle(
            label.graphics,
            label.brush.cast(),
            rect.X,
            gutter,
            rect.Width,
            rect.Height - 2. * gutter,
        ) != gp::Ok
            || gp::GdipSetSolidFillColor(label.brush, 0xffffffff) != gp::Ok
            || gp::GdipSetTextRenderingHint(label.graphics, gp::TextRenderingHintAntiAliasGridFit)
                != gp::Ok
            || gp::GdipSetStringFormatAlign(label.format, gp::StringAlignmentCenter) != gp::Ok
            || gp::GdipSetStringFormatLineAlign(label.format, gp::StringAlignmentCenter) != gp::Ok
            || gp::GdipScaleWorldTransform(label.graphics, zoom, zoom, gp::MatrixOrderPrepend)
                != gp::Ok
        {
            return Err(TEXT_ERROR.into());
        }
        rect.X /= zoom;
        rect.Width /= zoom;
        rect.Height /= zoom;
        if gp::GdipDrawString(
            label.graphics,
            text.as_ptr(),
            text.len() as i32,
            label.font,
            &rect,
            label.format,
            label.brush.cast(),
        ) != gp::Ok
        {
            return Err(TEXT_ERROR.into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn flat() -> Style {
        Style {
            padding: 12,
            radius: 0,
            shadow: 0,
            frame: 0,
            background: 1,
            start: 0x123456,
            ratio: 0,
            watermark: String::new(),
            ..Style::default()
        }
    }
    #[test]
    fn frames_and_ratios_preserve_every_content_pixel() {
        let image = RgbaImage::from_fn(87, 54, |x, y| Rgba([x as u8, y as u8, 39, 255]));
        let mut frames = Vec::new();
        for frame in 0..5 {
            for (ratio, (a, b)) in [(0, 0), (16, 9), (4, 3), (1, 1), (9, 16)]
                .into_iter()
                .enumerate()
            {
                let style = Style {
                    frame,
                    ratio,
                    ..flat()
                };
                let out = apply(&image, &style).unwrap();
                assert_eq!(out.width() * b, out.height() * a);
                let (x, y, w, h) = content_rect(image.width(), image.height(), &style).unwrap();
                assert_eq!(
                    image::imageops::crop_imm(&out, x, y, w, h).to_image(),
                    image
                );
                assert_eq!(out.get_pixel(0, 0).0, [18, 52, 86, 255]);
                if ratio == 0 {
                    assert!(!frames.contains(&out));
                    frames.push(out);
                }
            }
        }
    }
    #[test]
    fn framed_top_edge_is_flush_and_phone_icons_stay_above_content() {
        let image = RgbaImage::from_pixel(396, 240, Rgba([230, 80, 120, 255]));
        for frame in 1..=4 {
            let style = Style {
                frame,
                radius: 64,
                ..flat()
            };
            let layout = layout(396, 240, &style).unwrap();
            let out = apply(&image, &style).unwrap();
            let (x, y) = (layout.left, layout.top);
            for i in 0..396 {
                assert_eq!(out.get_pixel(x + i, y), image.get_pixel(i, 0));
            }
            assert_ne!(out.get_pixel(x, y + 239), image.get_pixel(0, 239));
            if frame >= 3 {
                for side in [x, x + 296] {
                    let band = image::imageops::crop_imm(
                        &out,
                        side,
                        y - layout.header + 3,
                        100,
                        layout.header - 6,
                    )
                    .to_image();
                    assert!(band.pixels().filter(|p| p[0] > 205).count() > 80);
                }
                assert_eq!(out, preview(&image, &style, 999, 999).unwrap());
            }
        }
    }

    #[test]
    fn alpha_shadow_and_rounded_corners() {
        let mut image = RgbaImage::from_pixel(101, 101, Rgba([249, 0, 21, 255]));
        image.put_pixel(50, 50, Rgba([255, 0, 0, 128]));
        let s = Style {
            radius: 12,
            shadow: 75,
            ..flat()
        };
        let out = apply(&image, &s).unwrap();
        assert_eq!(out.get_pixel(62, 62).0, [137, 26, 43, 255]);
        assert_ne!(out.get_pixel(12, 12), image.get_pixel(0, 0));
        assert_eq!(out.get_pixel(62, 12), image.get_pixel(50, 0));
        assert!(out.get_pixel(62, 113)[2] < out.get_pixel(62, 11)[2]);
        assert_eq!(out, preview(&image, &s, 500, 500).unwrap());
    }
    #[test]
    fn signature_stays_in_its_own_margin() {
        let image = RgbaImage::from_pixel(400, 220, Rgba([244, 12, 255, 255]));
        let s = Style {
            watermark: "Đặng Vũ • 2027".into(),
            padding: 0,
            ..flat()
        };
        let out = apply(&image, &s).unwrap();
        assert_eq!(
            image::imageops::crop_imm(&out, 0, 0, 400, 220).to_image(),
            image
        );
        assert!(
            out.rows()
                .skip(220)
                .flatten()
                .any(|p| p[0] > 180 && p[1] > 180 && p[2] > 180)
        );
        assert!(out.pixels().all(|p| p[3] == 255));
    }
    #[test]
    fn preview_bounded_long_pages_scaled_without_stretch() {
        let s = Style { ratio: 1, ..flat() };
        let l = layout(1200, 16000, &s).unwrap();
        assert_eq!(l.width * 9, l.height * 16);
        assert!(l.width * l.height <= MAX_PIXELS);
        assert!((l.w as f32 / l.h as f32 - 0.075).abs() < 0.001);
        let preview = preview(&RgbaImage::new(640, 920), &s, 320, 220).unwrap();
        assert_eq!(preview.dimensions(), (320, 180));
    }
    #[test]
    fn seasonal_art_is_visible_below_the_frame_in_preview_and_export() {
        use super::super::style::{ART_START, BACKGROUND_COUNT};
        let source = RgbaImage::from_pixel(260, 132, Rgba([3, 12, 19, 255]));
        let mut unique = std::collections::HashSet::new();
        for background in ART_START..BACKGROUND_COUNT {
            let style = Style {
                background,
                padding: 56,
                frame: 2,
                ..flat()
            };
            let out = apply(&source, &style).unwrap();
            let (x, y, w, h) = content_rect(260, 132, &style).unwrap();
            assert_eq!(
                image::imageops::crop_imm(&out, x, y, w, h).to_image(),
                source
            );
            let thumb = preview(&source, &style, 190, 150).unwrap();
            for img in [&out, &thumb] {
                let mut colors = std::collections::HashSet::new();
                for row in img.rows().skip((img.height() * 9 / 10) as usize) {
                    colors.extend(row.map(|p| p.0));
                }
                assert!(colors.len() > 40, "Missing illustration {background}");
            }
            assert!(unique.insert(thumb.into_raw()));
        }
        let style = Style {
            background: ART_START,
            ratio: 4,
            frame: 3,
            ..flat()
        };
        let portrait = apply(&source, &style).unwrap();
        assert_eq!(portrait.width() * 16, portrait.height() * 9);
    }

    #[test]
    fn wallpaper_fills_padding_without_changing_content() {
        let image = RgbaImage::from_pixel(46, 32, Rgba([9, 70, 200, 255]));
        let style = Style {
            background: 2,
            wallpaper: std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../docs/images/editor-dark.png"),
            ..flat()
        };
        let out = apply(&image, &style).unwrap();
        assert_ne!(out.get_pixel(0, 0).0, [18, 52, 86, 255]);
        assert_eq!(
            image::imageops::crop_imm(&out, 12, 12, 46, 32).to_image(),
            image
        );
    }

    #[test]
    fn rejects_invalid_or_excessive_allocations() {
        for (w, h) in [
            (0, 1),
            (1, 0),
            (u32::MAX, 1),
            (1, u32::MAX),
            (9000, 4500),
            (1, 65535),
        ] {
            assert!(layout(w, h, &flat()).is_err());
        }
        let image = RgbaImage::new(20, 20);
        assert!(apply(&image, &Style { frame: 5, ..flat() }).is_err());
        assert!(
            apply(
                &image,
                &Style {
                    background: 2,
                    wallpaper: Default::default(),
                    ..flat()
                }
            )
            .is_err()
        );
    }
}
