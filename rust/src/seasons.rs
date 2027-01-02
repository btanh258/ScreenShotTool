use serde_json::Value;
use std::cell::RefCell;
use windows_sys::Win32::{
    Foundation::RECT, Graphics::Gdi::*, System::SystemInformation::GetLocalTime,
};

pub const KEYS: [&str; 6] = ["tet", "ban", "bien", "thu", "trung-thu", "noel"];
pub const NAMES: [&str; 6] = [
    "Tết Việt",
    "Hoa ban Tây Bắc",
    "Biển mùa hè",
    "Thu lá vàng",
    "Trung thu",
    "Giáng sinh",
];
pub const MODES: [&str; 3] = ["system", "light", "dark"];
pub const COLORS: [[u32; 10]; 12] = [
    [
        0xfff7ef, 0xfffdf8, 0x45211d, 0x81483e, 0xf1cfc0, 0xb02332, 0xffffff, 0xffe0d6, 0xfbece1,
        0x901828,
    ],
    [
        0x30141d, 0x401c25, 0xfff1de, 0xe3b4a4, 0x663444, 0xff9390, 0x48101c, 0x702e3c, 0x51232f,
        0xff7477,
    ],
    [
        0xfaf6fd, 0xfffcff, 0x372a48, 0x705779, 0xe5d6ec, 0x81419b, 0xffffff, 0xefdaf6, 0xf4ebf9,
        0x69317e,
    ],
    [
        0x261c34, 0x352644, 0xfceeff, 0xd4b6dd, 0x59436a, 0xe4abf5, 0x3b1745, 0x5a356a, 0x442d54,
        0xd28de7,
    ],
    [
        0xf0f9fc, 0xfcffff, 0x0f344a, 0x376475, 0xc4e1ea, 0x006c95, 0xffffff, 0xc8eff7, 0xe2f3f8,
        0x005978,
    ],
    [
        0x0c2538, 0x10334b, 0xe4f9ff, 0x9ac9de, 0x285269, 0x60dbf4, 0x092d40, 0x174f69, 0x163f59,
        0x4ac3e7,
    ],
    [
        0xfff8e9, 0xfffdf5, 0x462c16, 0x775637, 0xe8d6b6, 0x95500b, 0xffffff, 0xffe6b9, 0xfaefd9,
        0x783609,
    ],
    [
        0x2b2119, 0x392b1d, 0xfff3de, 0xe2c39c, 0x59452b, 0xffc765, 0x43270e, 0x60401d, 0x493721,
        0xf3a63c,
    ],
    [
        0xf6f6ff, 0xfdfcff, 0x26274f, 0x585a87, 0xd9d9f4, 0x5244b3, 0xffffff, 0xe5defe, 0xeeeefe,
        0x413594,
    ],
    [
        0x161932, 0x20264c, 0xf4f2ff, 0xb9bfec, 0x414773, 0xb4acff, 0x221b51, 0x403975, 0x302e5b,
        0x9c92f4,
    ],
    [
        0xf3faf8, 0xfbffff, 0x123938, 0x426664, 0xcbe5e0, 0x00695f, 0xffffff, 0xc9efe5, 0xe2f4ed,
        0x00584e,
    ],
    [
        0x0d242b, 0x123339, 0xe8faf7, 0xa7d1cf, 0x2c5359, 0x70e3cf, 0x072f2a, 0x18534f, 0x1b4044,
        0x53c8b7,
    ],
];

fn local_time() -> windows_sys::Win32::Foundation::SYSTEMTIME {
    let mut now = Default::default();
    unsafe {
        GetLocalTime(&mut now);
    }
    now
}
pub fn index(config: &Value, dark: bool) -> usize {
    let month = local_time().wMonth;
    resolve(config["season"].as_str().unwrap_or("auto"), month) * 2 + usize::from(dark)
}

fn resolve(key: &str, month: u16) -> usize {
    KEYS.iter()
        .position(|&s| s == key)
        .unwrap_or((month as usize - 1) / 2)
}

pub fn until_midnight() -> u32 {
    let t = local_time();
    86_401_000 - ((t.wHour as u32 * 60 + t.wMinute as u32) * 60 + t.wSecond as u32) * 1000
}

pub fn blend(a: u32, b: u32, weight: u32) -> u32 {
    let chan = |shift: u32| {
        ((((a >> shift) & 255) * (255 - weight) + ((b >> shift) & 255) * weight + 127) / 255)
            << shift
    };
    chan(0) | chan(8) | chan(16)
}

const ART: [[&[u8]; 3]; 12] = [
    [
        include_bytes!("../assets/seasons/0.png"),
        include_bytes!("../assets/seasons/w0.png"),
        include_bytes!("../assets/seasons/m0.png"),
    ],
    [
        include_bytes!("../assets/seasons/1.png"),
        include_bytes!("../assets/seasons/w1.png"),
        include_bytes!("../assets/seasons/m1.png"),
    ],
    [
        include_bytes!("../assets/seasons/2.png"),
        include_bytes!("../assets/seasons/w2.png"),
        include_bytes!("../assets/seasons/m2.png"),
    ],
    [
        include_bytes!("../assets/seasons/3.png"),
        include_bytes!("../assets/seasons/w3.png"),
        include_bytes!("../assets/seasons/m3.png"),
    ],
    [
        include_bytes!("../assets/seasons/4.png"),
        include_bytes!("../assets/seasons/w4.png"),
        include_bytes!("../assets/seasons/m4.png"),
    ],
    [
        include_bytes!("../assets/seasons/5.png"),
        include_bytes!("../assets/seasons/w5.png"),
        include_bytes!("../assets/seasons/m5.png"),
    ],
    [
        include_bytes!("../assets/seasons/6.png"),
        include_bytes!("../assets/seasons/w6.png"),
        include_bytes!("../assets/seasons/m6.png"),
    ],
    [
        include_bytes!("../assets/seasons/7.png"),
        include_bytes!("../assets/seasons/w7.png"),
        include_bytes!("../assets/seasons/m7.png"),
    ],
    [
        include_bytes!("../assets/seasons/8.png"),
        include_bytes!("../assets/seasons/w8.png"),
        include_bytes!("../assets/seasons/m8.png"),
    ],
    [
        include_bytes!("../assets/seasons/9.png"),
        include_bytes!("../assets/seasons/w9.png"),
        include_bytes!("../assets/seasons/m9.png"),
    ],
    [
        include_bytes!("../assets/seasons/10.png"),
        include_bytes!("../assets/seasons/w10.png"),
        include_bytes!("../assets/seasons/m10.png"),
    ],
    [
        include_bytes!("../assets/seasons/11.png"),
        include_bytes!("../assets/seasons/w11.png"),
        include_bytes!("../assets/seasons/m11.png"),
    ],
];
#[derive(Clone, Copy, PartialEq)]
pub enum Panel {
    Menu,
    Prompt,
    Rail,
    Inspector,
}
#[derive(Clone, Copy, PartialEq)]
struct Key {
    id: usize,
    w: u32,
    h: u32,
    radius: u32,
    fade: Option<u32>,
    panel: Option<Panel>,
    background: u32,
}
thread_local! { static CACHE:RefCell<Vec<(Key,Vec<u32>)>>=const{RefCell::new(Vec::new())}; }

// With a fixed toolbar height, resizing the window only changes the horizontal crop.
thread_local! { static STRIP:RefCell<Option<(usize,image::RgbImage)>>=const{RefCell::new(None)}; }
fn illustration(id: usize, variant: usize) -> image::RgbImage {
    // These bundled illustrations are 8-bit RGB PNGs. Decode straight into the crop source.
    use image::{ImageDecoder, codecs::png::PngDecoder};
    let decoder =
        PngDecoder::new(std::io::Cursor::new(ART[id][variant])).expect("embedded landscape");
    let (width, height) = decoder.dimensions();
    let mut pixels = image::RgbImage::new(width, height);
    decoder
        .read_image(pixels.as_mut())
        .expect("embedded RGB pixels");
    pixels
}

fn scaled_art(k: Key) -> image::RgbImage {
    use image::imageops::{FilterType::Triangle, crop_imm, resize};
    let (w, h) = (k.w, k.h);
    let wide = w * 10 > h * 39;
    let decode = |variant: usize| illustration(k.id, variant);
    if k.panel == Some(Panel::Prompt) {
        let source = decode(0);
        // Bleed past the baked-in rounded corners, retaining the right-hand motif.
        let margin = source.width() / 36;
        let available = source.width() - 2 * margin;
        let crop = (source.height() * w / h).clamp(available * 3 / 4, available);
        let art = crop_imm(
            &source,
            source.width() - margin - crop,
            0,
            crop,
            source.height(),
        );
        return if h * 2 > w {
            panorama(k, source, false)
        } else {
            resize(&*art, w, h, Triangle)
        };
    }
    if let Some(panel) = k.panel
        && panel != Panel::Menu
    {
        let rail = panel == Panel::Rail;
        return panorama(k, decode(if rail { 2 } else { 0 }), rail);
    }
    if wide && k.radius == 0 && h <= 192 {
        return STRIP.with_borrow_mut(|cell| {
            if cell
                .as_ref()
                .is_none_or(|(i, im)| *i != k.id || im.height() != h)
            {
                let source = decode(1);
                let width = source.width() * h / source.height();
                *cell = Some((k.id, resize(&source, width, h, Triangle)));
            }
            let (_, strip) = cell.as_ref().unwrap();
            if strip.width() >= w {
                crop_imm(strip, strip.width() - w, 0, w, h).to_image()
            } else {
                resize(strip, w, h, Triangle)
            }
        });
    }
    let source = decode(if w * 10 < h * 16 { 2 } else { wide as usize });
    let crop = (source.height() * w / h).clamp(1, source.width());
    let start = if wide {
        source.width() - crop
    } else {
        (source.width() - crop) / 2
    };
    resize(
        &*crop_imm(&source, start, 0, crop, source.height()),
        w,
        h,
        Triangle,
    )
}

// Build the extra sky once at the actual panel size. Anchor the scene at its
// natural aspect ratio and extend the negative space, never the objects.
fn panorama(k: Key, source: image::RgbImage, rail: bool) -> image::RgbImage {
    use image::{
        Rgb, RgbImage,
        imageops::{FilterType::Triangle, resize},
    };
    let (w, h) = (k.w, k.h);

    let natural = w * source.height() / source.width();
    let height = if rail {
        natural.min(h)
    } else {
        h.min(natural + h.saturating_sub(natural).min(natural) / 3)
    }
    .max(1);
    // Bleed the original rounded artwork beyond both side edges.
    let width = (height * source.width() / source.height()).max(if rail { w } else { w + w / 14 });
    let scaled = resize(&source, width, height, Triangle);
    let extra = h - height;
    let rgb = |c: u32| Rgb([(c >> 16) as u8, (c >> 8) as u8, c as u8]);
    let hex = |p: &Rgb<u8>| u32::from_be_bytes([0, p[0], p[1], p[2]]);
    let mut result = RgbImage::from_pixel(w, h, rgb(k.background));
    let sky = hex(scaled.get_pixel(width / 6, height / 10));
    let top = k.background;
    let horizon = if rail { k.background } else { sky };
    let feather = if rail { 0 } else { (height / 4).min(extra) };
    for y in 0..extra + feather {
        let base = blend(top, horizon, y * 255 / (extra + feather).max(1));
        for x in 0..w {
            result.put_pixel(x, y, rgb(base));
        }
    }
    for (x, y, p) in scaled.enumerate_pixels() {
        let shift = if rail { 0 } else { (width - w) / 2 };
        let dx = x as i32 - shift as i32;
        if dx < 0 || dx >= w as i32 {
            continue;
        }
        let pixel = if y < feather {
            let t = y as f32 / feather as f32;
            rgb(blend(
                hex(result.get_pixel(dx as u32, extra + y)),
                hex(p),
                (255. * t * t * (3. - 2. * t)) as u32,
            ))
        } else {
            *p
        };
        result.put_pixel(dx as u32, extra + y, pixel);
    }
    if extra >= w / 10 {
        sky_details(&mut result, k.id, extra, rail, None);
    }
    result
}

// Adapt the native wide illustration to the exposed margin, not the full
// screenshot height. A normal cover crop would hide the scene behind the shot.
pub(crate) fn screenshot_art(
    id: usize,
    width: u32,
    height: u32,
    bottom: u32,
    top: u32,
    target: (u32, u32),
) -> image::RgbImage {
    use image::{
        Rgb, RgbImage,
        imageops::{FilterType::Triangle, crop_imm, resize},
    };
    let source = illustration(id, 1);
    let w = target.0.min(2048);
    let h = target.1.min(2048);
    let scaled_y = |n: u32| ((n as f32 * h as f32 / height as f32).round() as u32).min(h);
    let scene_height = (bottom * 11 / 10)
        .min(width / 3)
        .max(width.div_ceil(25))
        .min(height)
        .max(1);
    let crop = (source.height() * width / scene_height).clamp(1, source.width());
    let scene_h = scaled_y(scene_height).max(1);
    let extra = h - scene_h;
    let landscape = resize(
        &*crop_imm(&source, source.width() - crop, 0, crop, source.height()),
        w,
        scene_h,
        Triangle,
    );
    let rgb = |c: u32| Rgb([(c >> 16) as u8, (c >> 8) as u8, c as u8]);
    let sky = landscape.get_pixel(w / 8, 0).0;
    let horizon = u32::from_be_bytes([0, sky[0], sky[1], sky[2]]);
    let zenith = blend(
        COLORS[id][0],
        COLORS[id][5],
        if id % 2 == 1 { 28 } else { 88 },
    );
    let mut result = RgbImage::new(w, h);
    for y in 0..extra {
        let color = rgb(blend(zenith, horizon, 255 * y / extra));
        for x in 0..w {
            result.put_pixel(x, y, color);
        }
    }
    let feather = (scene_h / 9).min(extra);
    for (x, y, pixel) in landscape.enumerate_pixels() {
        let p = if y < feather {
            let [r, g, b] = pixel.0;
            rgb(blend(
                horizon,
                u32::from_be_bytes([0, r, g, b]),
                255 * (y + 1) / feather,
            ))
        } else {
            *pixel
        };
        result.put_pixel(x, extra + y, p);
    }
    if extra > 0 {
        sky_details(
            &mut result,
            id,
            extra,
            false,
            Some(scaled_y(top).min(extra)),
        );
    }
    result
}

fn sky_details(
    result: &mut image::RgbImage,
    id: usize,
    extra: u32,
    rail: bool,
    visible_top: Option<u32>,
) {
    use image::Rgb;
    let w = result.width();
    let rgb = |c: u32| Rgb([(c >> 16) as u8, (c >> 8) as u8, c as u8]);
    let hex = |p: &Rgb<u8>| u32::from_be_bytes([0, p[0], p[1], p[2]]);
    let palette = COLORS[id];
    let season = id / 2;
    let scale = w as f32 / if rail { 146. } else { 318. };
    let color = if rail {
        palette[5]
    } else if id % 2 == 1 {
        0xffebc2
    } else {
        0xffffff
    };
    // Small antialiased ellipses form glints, drifting petals and fireworks.
    let mut oval = |cx: f32, cy: f32, rx: f32, ry: f32, tint: u32, opacity: f32| {
        let size = visible_top.map_or(scale, |top| scale.min(top.max(12) as f32 / 36.));
        let (rx, ry) = ((rx * size).max(0.6), (ry * size).max(0.6));
        for y in ((cy - ry - 1.) as u32)..((cy + ry + 2.) as u32).min(extra) {
            for x in ((cx - rx - 1.) as u32)..((cx + rx + 2.) as u32).min(w) {
                let d = ((x as f32 - cx) / rx).hypot((y as f32 - cy) / ry);
                let a = opacity * ((1. - d) * rx.min(ry) + 0.5).clamp(0., 1.);
                let p = result.get_pixel_mut(x, y);
                *p = rgb(blend(hex(p), tint, (a * 255.) as u32));
            }
        }
    };
    let count = ((extra as f32 / scale) / 8.).clamp(5., 120.) as u32;
    for i in 0..count {
        let t = (i as f32 + 0.5) / count as f32;
        let x = w as f32 * (0.08 + 0.84 * ((i * 71 + season as u32 * 23) % 113) as f32 / 113.);
        let y = extra as f32 * t;
        let a = if rail { 0.08 + 0.38 * t } else { 0.5 };
        let r = if i % 4 == 0 { 1.75 } else { 0.92 };
        oval(x, y, r, r, color, a);
        if i % 5 == 0 {
            oval(x, y, 0.8, 4., color, a);
            oval(x, y, 3., 0.8, color, a);
        }
    }
    if extra as f32 > 52. * scale || visible_top.is_some_and(|t| t >= 8) {
        let groups = (extra as f32 / (112. * scale)).ceil().clamp(1., 8.) as usize;
        for j in 0..groups {
            let t = (j as f32 + 0.5) / groups as f32;
            let x = w as f32
                * if rail {
                    [0.32, 0.72, 0.43][j % 3]
                } else {
                    [0.71, 0.24, 0.53][j % 3]
                };
            let (x, y, scale) = if let Some(top) = visible_top {
                if j == 0 {
                    (
                        w as f32 * 0.12,
                        top as f32 * 0.48,
                        scale.min(top as f32 / 47.),
                    )
                } else {
                    (
                        w as f32 * if j % 2 == 0 { 0.033 } else { 0.967 },
                        t * extra as f32,
                        scale * 0.45,
                    )
                }
            } else {
                (x, t * extra as f32, scale)
            };
            let scale = scale * [0.8, 1.13, 0.68, 0.94][j % 4];
            let a = if rail { 0.18 + t * 0.52 } else { 0.76 };
            match season {
                0 | 5 => {
                    let n = if season == 0 { 13 } else { 6 };
                    for ray in 0..n {
                        let (dx, dy) = (std::f32::consts::TAU * ray as f32 / n as f32).sin_cos();
                        for step in 0..5 {
                            let r = if season == 0 {
                                5. + step as f32 * 3.5
                            } else {
                                step as f32 * 2.7
                            };
                            oval(x + dx * r * scale, y + dy * r * scale, 1., 1., color, a);
                        }
                    }
                }
                3 => {
                    for step in -5_i32..=5 {
                        let r = (6 - step.abs()) as f32;
                        oval(
                            x + step as f32 * scale,
                            y - step as f32 * scale,
                            r * 0.8,
                            1.8,
                            if rail { color } else { 0xc97223 },
                            a * 0.6,
                        );
                    }
                }
                1 => {
                    for petal in 0..5 {
                        let (dx, dy) = (petal as f32 * std::f32::consts::TAU / 5.).sin_cos();
                        oval(x + dx * 5. * scale, y + dy * 5. * scale, 3., 3.8, color, a);
                    }
                    oval(x, y, 2., 2., 0xf8b947, a);
                }
                2 => {
                    oval(x, y, 23., 3., color, a);
                    oval(x - 6. * scale, y - 3. * scale, 9., 5., color, a);
                    oval(x + 4. * scale, y - 3. * scale, 7., 4., color, a);
                }
                _ => {
                    oval(x, y, 1.6, 9., color, a);
                    oval(x, y, 7., 1.6, color, a);
                    oval(x + 14. * scale, y - 8. * scale, 1., 3., color, a);
                }
            }
        }
    }
}

pub fn release_editor_cache() {
    STRIP.with_borrow_mut(|slot| *slot = None);
    CACHE.with_borrow_mut(Vec::clear);
}
fn render(k: Key) -> Vec<u32> {
    let w = k.w;
    let h = k.h;
    let scaled = scaled_art(k);
    let r = k.radius.min(w / 2).min(h / 2);
    let mut out = Vec::with_capacity((w * h) as usize);
    for (x, y, p) in scaled.enumerate_pixels() {
        let mut color = u32::from_be_bytes([0, p[0], p[1], p[2]]);
        if matches!(k.panel, Some(Panel::Menu | Panel::Prompt)) {
            // Keep the left side legible and feather the picture into the native menu margins.
            let smooth = |t: f32| {
                let t = t.clamp(0., 1.);
                t * t * (3. - 2. * t)
            };
            let u = x as f32 / w as f32;
            let v = y as f32 / h as f32;
            let opacity = if k.panel == Some(Panel::Prompt) {
                // Keep the scene continuous under the caption, text and controls.
                // The top right corner hosts the close button.
                let detail = smooth((u - 0.40) / 0.47);
                let close = smooth((u - 0.82) / 0.10) * (1. - smooth((v - 0.20) / 0.16));
                let body = smooth((v - 0.30) / 0.26);
                0.09 + detail * (0.48 - 0.40 * body) * (1. - 0.85 * close)
                    + 0.07 * smooth((v - 0.84) / 0.16)
            } else {
                let sky = 0.08 + 0.92 * smooth((u - 0.28) / 0.54);
                let edges = smooth(v / 0.14)
                    * smooth((w - 1 - x) as f32 / (h as f32 * 0.16))
                    * smooth(x as f32 / (h as f32 * 0.28));
                let bottom = smooth((h - 1 - y) as f32 / (h as f32 * 0.32));
                sky * edges * bottom
            };
            color = blend(k.background, color, (255. * opacity).round() as u32);
        } else if k.panel == Some(Panel::Inspector) {
            // Blend the complete sky, including particles, into the exact panel color.
            let t = (y as f32 / (h as f32 * 0.50)).min(1.);
            color = blend(
                k.background,
                color,
                (255. * t * t * (3. - 2. * t)).round() as u32,
            );
        } else if let Some(fade) = k.fade {
            // Feather the panorama into the toolbar using a smoothstep ramp.
            if k.radius == 0 && fade != 0 {
                let span = (h * 2).min(w / 2).max(1);
                let t = ((w - 1 - x) as f32 / span as f32).min(1.);
                color = blend(k.background, color, (128. * t * t * (3. - 2. * t)) as u32);
            }
            if x < fade {
                let a = (x as f32 / fade as f32).powi(3);
                color = blend(color, k.background, ((1. - a) * 242.) as u32);
            }
        } else {
            // Keep the whole landscape faint under labels and controls.
            color = blend(color, k.background, 198);
        }
        let dx = r.saturating_sub(x.min(w - 1 - x));
        let dy = r.saturating_sub(y.min(h - 1 - y));
        if dx > 0 && dy > 0 {
            let distance = (dx as f32 - 0.5).hypot(dy as f32 - 0.5);
            let mix = (distance - r as f32 + 0.5).clamp(0., 1.);
            color = blend(color, k.background, (mix * 255.) as u32);
        }
        out.push(color);
    }
    out
}

// Cache only composited, visible-size DIBs. Drawing an unchanged strip is one blit.
pub fn art(dc: HDC, rect: RECT, id: usize, radius: i32, fade: i32, background: u32) {
    draw_art(
        dc,
        rect,
        id,
        radius,
        Some(fade.max(0) as u32),
        background,
        None,
    );
}

pub fn toast_background(dc: HDC, rect: RECT, id: usize, background: u32) {
    draw_art(dc, rect, id, 0, None, background, None);
}

pub fn panel(dc: HDC, rect: RECT, id: usize, panel: Panel, background: u32) {
    draw_art(dc, rect, id, 0, Some(0), background, Some(panel))
}
fn draw_art(
    dc: HDC,
    rect: RECT,
    id: usize,
    radius: i32,
    fade: Option<u32>,
    background: u32,
    panel: Option<Panel>,
) {
    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
    if w <= 0 || h <= 0 || w > 16384 || h > 4096 || unsafe { RectVisible(dc, &rect) } == 0 {
        return;
    }
    let k = Key {
        id,
        w: w as u32,
        h: h as u32,
        radius: radius.max(0) as u32,
        fade,
        panel,
        background,
    };
    CACHE.with_borrow_mut(|cache| {
        if let Some(pos) = cache.iter().position(|entry| entry.0 == k) {
            let entry = cache.remove(pos);
            cache.push(entry);
        } else {
            // Resize drags can generate dozens of obsolete panel sizes. Keep
            // just the latest two per surface, without evicting menu art.
            if matches!(panel, Some(Panel::Inspector | Panel::Rail))
                || (panel.is_none() && radius == 0 && fade.is_some())
            {
                let mut sizes = cache.iter().enumerate().filter(|(_, (old, _))| {
                    old.panel == panel && old.radius == 0 && old.fade.is_some() && old.id == id
                });
                if let Some((oldest, _)) = sizes.next()
                    && sizes.next().is_some()
                {
                    cache.remove(oldest);
                }
            }
            let data = render(k);
            while !cache.is_empty()
                && (cache.len() >= 16
                    || cache.iter().map(|e| e.1.len()).sum::<usize>() + data.len() > 1_048_576)
            {
                cache.remove(0);
            }
            cache.push((k, data));
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            SetDIBitsToDevice(
                dc,
                rect.left,
                rect.top,
                k.w,
                k.h,
                0,
                0,
                0,
                k.h,
                cache.last().unwrap().1.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            );
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prompt_art_reaches_all_four_edges_in_all_palettes() {
        for (id, palette) in COLORS.iter().enumerate() {
            let background = palette[0];
            for (w, h) in [(460, 152), (460, 212), (690, 228)] {
                let pixels = render(Key {
                    id,
                    w,
                    h,
                    background,
                    panel: Some(Panel::Prompt),
                    radius: 0,
                    fade: Some(0),
                });
                let at = |x: u32, y: u32| pixels[(y * w + x) as usize];
                for (x, y) in [(w / 2, 0), (w / 2, h - 1), (0, h / 2), (w - 1, h / 2)] {
                    assert_ne!(at(x, y), background, "palette {id}, {x},{y}");
                }
            }
        }
    }

    #[test]
    fn menu_art_merges_into_native_margins_in_all_palettes() {
        for (id, palette) in COLORS.iter().enumerate() {
            let background = palette[0];
            for (w, h) in [(294, 86), (441, 129)] {
                let pixels = render(Key {
                    id,
                    w,
                    h,
                    background,
                    panel: Some(Panel::Menu),
                    radius: 0,
                    fade: Some(0),
                });
                let rows = pixels.chunks_exact(w as usize);
                for (i, row) in rows.enumerate() {
                    assert_eq!(row[0], background);
                    assert_eq!(row[row.len() - 1], background);
                    if i == 0 || i + 1 == h as usize {
                        assert!(row.iter().all(|&p| p == background));
                    }
                    if i == (h / 2) as usize {
                        assert_ne!(row[row.len() * 4 / 5], background);
                    }
                }
            }
        }
    }

    #[test]
    fn inspector_fades_to_panel_without_a_frame() {
        for (id, palette) in COLORS.iter().enumerate() {
            for h in [91, 363] {
                let background = palette[1];
                let pixels = render(Key {
                    id,
                    w: 349,
                    h,
                    background,
                    panel: Some(Panel::Inspector),
                    radius: 0,
                    fade: Some(0),
                });
                assert!(pixels[..349].iter().all(|&p| p == background));
                assert_ne!(pixels[pixels.len() - 349], background);
                assert_ne!(pixels[pixels.len() - 1], background);
            }
        }
    }

    #[test]
    fn all_seasons() {
        for month in 1..=12 {
            assert_eq!(resolve("auto", month), (month as usize - 1) / 2);
            for (n, key) in KEYS.iter().enumerate() {
                assert_eq!(resolve(key, month), n)
            }
        }
        for id in 0..12 {
            for w in [94, 240, 880] {
                let pixels = render(Key {
                    id,
                    w,
                    h: 68,
                    radius: 9,
                    fade: Some(90),
                    panel: None,
                    background: 0,
                });
                assert_eq!(pixels[0], 0);
                assert_ne!(pixels[34 * w as usize + w as usize / 2], 0);
            }
        }
    }
}
