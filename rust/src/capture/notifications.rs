// A XAML host can cover a whole monitor or several stacked banners. Work with
// the frozen pixels: the live host may disappear as soon as we take focus.
use super::native::{Bounds, Surface, scale};
use std::collections::VecDeque;

#[derive(Clone, Copy)]
struct Line {
    left: i32,
    right: i32,
    y: i32,
}

struct Scan<'a> {
    pixels: &'a [u8],
    stride: usize,
    screen: Bounds,
    radius: i32,
    step: i32,
}

pub(super) fn cards(surface: &Surface, screen: Bounds, dpi: u32) -> Vec<Bounds> {
    let screen = screen.intersect(surface.bounds());
    let dpi = dpi.clamp(96, 480);
    let step = scale(10, dpi).clamp(8, 30);
    let min_width = scale(150, dpi);
    let max_width = scale(650, dpi);
    let min_height = scale(42, dpi);
    let max_height = scale(440, dpi);
    let scan = Scan {
        pixels: surface.bytes(),
        stride: surface.width as usize * 4,
        screen,
        radius: scale(22, dpi),
        step,
    };
    let mut tops = VecDeque::<Line>::new();
    let mut result = Vec::new();
    let mut budget = 192;
    // Skip columns, never rows. Downsampling in both axes loses 1px borders.
    for y in screen.top..screen.bottom - 1 {
        let mut x = screen.left;
        while x < screen.right {
            let a = scan.at(x, y);
            let b = scan.at(x, y + 1);
            let left = x;
            x += step;
            if a.abs_diff(b) < 10 {
                continue;
            }
            while x < screen.right
                && scan.at(x, y).abs_diff(a) <= 32
                && scan.at(x, y + 1).abs_diff(b) <= 32
                && scan.at(x, y).abs_diff(scan.at(x, y + 1)) >= 8
            {
                x += step;
            }
            if x - left < min_width - scan.radius || x - left > max_width {
                continue;
            }
            let line = Line {
                left,
                right: x - step,
                y,
            };
            for &top in tops.iter().rev() {
                if y - top.y > max_height {
                    break;
                }
                if y - top.y < min_height
                    || (top.left - left).abs() > scan.radius
                    || (top.right - line.right).abs() > scan.radius
                {
                    continue;
                }
                if budget == 0 {
                    return result;
                }
                budget -= 1;
                if let Some(card) = scan.check(top, line) {
                    if result
                        .iter()
                        .all(|prev: &Bounds| prev.intersect(card).area() == 0)
                    {
                        result.push(card);
                    }
                    break;
                }
            }
            if tops.len() == 96 {
                tops.pop_front();
            }
            tops.push_back(line);
        }
    }
    result
}

impl Scan<'_> {
    #[inline]
    fn at(&self, x: i32, y: i32) -> u8 {
        // The neutral outline of a toast is present in the green channel too.
        self.pixels[y as usize * self.stride + x as usize * 4 + 1]
    }

    fn check(&self, top: Line, bottom: Line) -> Option<Bounds> {
        let mid = (top.left + top.right) / 2;
        let fill = self.at(mid, top.y + 1);
        if self.at(mid, bottom.y).abs_diff(fill) > 24 {
            return None;
        }
        // A card has a quiet inner margin on all four edges. This excludes
        // horizontal rules, text baselines and pairs of rows in a list.
        let mut quiet = 0;
        let mut shadow = 0;
        let mut content = false;
        let end = bottom.y + 1;
        for x in (top.left..=top.right).step_by(self.step as usize) {
            if self.at(x, top.y + 3).abs_diff(fill) <= 18
                && self.at(x, end - 3).abs_diff(fill) <= 18
            {
                quiet += 1;
            }
            if end + 7 < self.screen.bottom {
                let near = self.at(x, end + 1);
                let far = self.at(x, end + 7);
                let between = self.at(x, end + 4);
                if far.abs_diff(near) >= 5 && between > near.min(far) && between < near.max(far) {
                    shadow += 1;
                }
            }
            if !content {
                content = (top.y + 6..end - 5)
                    .step_by(4)
                    .any(|y| self.at(x, y).abs_diff(fill) > 32);
            }
        }
        let count = (top.right - top.left) / self.step + 1;
        if !content || quiet * 5 < count * 4 {
            return None;
        }
        let left = self.side(top.left, 1, top.y, end, fill)?;
        let right = self.side(top.right, -1, top.y, end, fill)?;
        // An inner title bar or button can look like a shorter card. The
        // two vertical sides must actually stop at both horizontal edges.
        for y in [top.y - 4, end + 4] {
            if y >= self.screen.top
                && y < self.screen.bottom
                && [(left, 1), (right, -1)].into_iter().all(|(x, dx)| {
                    let inside = self.at(x + dx, y);
                    inside.abs_diff(fill) < 18 && inside.abs_diff(self.at(x, y)) >= 9
                })
            {
                return None;
            }
        }
        let card = Bounds {
            left,
            top: top.y,
            right: right + 1,
            bottom: end + 1,
        };
        // On a dark background the shadow can be effectively black. Require
        // rounded corners near a monitor edge before accepting a shadowless card.
        if shadow * 3 < count {
            let margin = (left - self.screen.left)
                .min(self.screen.right - right - 1)
                .min(top.y - self.screen.top)
                .min(self.screen.bottom - end - 1);
            let corners = [(left, 1), (right, -1)].into_iter().all(|(x, dx)| {
                [(top.y, 1), (end, -1)].into_iter().all(|(y, dy)| {
                    self.at(x + 2, y).abs_diff(self.at(x + 2, y + dy)) < 8
                        && self.at(x, y + 2 * dy).abs_diff(self.at(x + dx, y + 2 * dy)) < 8
                })
            });
            if margin > self.radius * 4 || !corners {
                return None;
            }
        }
        Some(card)
    }

    fn side(&self, start: i32, inward: i32, top: i32, end: i32, fill: u8) -> Option<i32> {
        // Walk outwards from the straight part of the rounded corners.
        for offset in -2..=self.radius + self.step {
            let x = start - offset * inward;
            let inner = x + inward;
            if x < self.screen.left
                || x >= self.screen.right
                || inner < self.screen.left
                || inner >= self.screen.right
            {
                continue;
            }
            let mut hits = 0;
            for i in 1..=9 {
                let y = top + (end - top) * i / 10;
                let inside = self.at(inner, y);
                if inside.abs_diff(fill) < 22 && inside.abs_diff(self.at(x, y)) >= 9 {
                    hits += 1;
                }
            }
            if hits >= 7 {
                return Some(x);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn gray(v: u8) -> Rgba<u8> {
        Rgba([v, v, v, 255])
    }

    fn draw(image: &mut RgbaImage, b: Bounds, light: bool, rounded: bool, shadow: bool) {
        let (border, fill, text) = if light { (181, 242, 40) } else { (60, 38, 230) };
        for y in b.top..b.bottom {
            for x in b.left..b.right {
                let dx = (x - b.left).min(b.right - x - 1);
                let dy = (y - b.top).min(b.bottom - y - 1);
                if rounded && dx + dy < 8 {
                    continue;
                }
                let v = if dx == 0 || dy == 0 || (rounded && dx + dy == 8) {
                    border
                } else if (24..44).contains(&dy) && dx > 30 {
                    text
                } else {
                    fill
                };
                image.put_pixel(x as u32, y as u32, gray(v));
            }
        }
        if shadow {
            for i in 0..8 {
                for x in b.left..b.right {
                    image.put_pixel(x as u32, (b.bottom + i) as u32, gray(181 + 7 * i as u8));
                }
            }
        }
    }

    #[test]
    fn stacked_banners_match_each_pixel_alignment_on_second_monitor() {
        let monitor = Bounds::xywh(414, 10, 840, 680);
        for dpi in [96, 120, 144, 192] {
            let mut image = RgbaImage::from_pixel(1254, 690, gray(254));
            let w = scale(364, dpi);
            let h = scale(149, dpi);
            let a = Bounds::xywh(monitor.right - w - 12, 28, w, h);
            let b = a.offset(0, h + 12);
            draw(&mut image, a, true, true, true);
            draw(&mut image, b, false, true, true);
            let surface = Surface::from_image(&image).unwrap();
            for i in 0..scale(10, dpi) {
                // Move the sampling grid by one physical pixel at a time.
                let monitor = Bounds {
                    left: monitor.left + i,
                    ..monitor
                };
                assert_eq!(
                    cards(&surface, monitor, dpi),
                    [a, b],
                    "dpi={dpi} offset={i}"
                );
                assert!(cards(&surface, Bounds::xywh(0, 0, 414, 690), 96).is_empty());
            }
        }
    }

    #[test]
    fn dark_rounded_banner_without_visible_shadow_beats_plain_box() {
        let mut image = RgbaImage::from_pixel(800, 600, gray(19));
        let a = Bounds::xywh(15, 15, 328, 105);
        let b = Bounds::xywh(15, 205, 328, 105);
        draw(&mut image, a, false, true, false);
        draw(&mut image, b, false, false, false);
        let surface = Surface::from_image(&image).unwrap();
        assert_eq!(cards(&surface, surface.bounds(), 96), [a]);
    }

    #[test]
    fn empty_and_clipped_boxes_do_not_become_notifications() {
        let mut image = RgbaImage::from_pixel(640, 480, gray(255));
        let b = Bounds::xywh(243, 210, 364, 149);
        draw(&mut image, b, true, true, true);
        let surface = Surface::from_image(&image).unwrap();
        assert!(cards(&surface, Bounds::xywh(0, 0, 480, 480), 96).is_empty());
        for y in b.top + 10..b.bottom - 10 {
            for x in b.left + 10..b.right - 10 {
                image.put_pixel(x as u32, y as u32, gray(242));
            }
        }
        let surface = Surface::from_image(&image).unwrap();
        assert!(cards(&surface, surface.bounds(), 96).is_empty());
    }
}
