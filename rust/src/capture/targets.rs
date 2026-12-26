use super::native::{Bounds, Surface};
use std::collections::{HashMap, HashSet, VecDeque};

const EDGE_CONTRAST: u8 = 24;
const SIDE_CONTRAST: u8 = 17;
const MINIMUM_WIDTH: i32 = 28;
const MINIMUM_HEIGHT: i32 = 18;
const BUCKET_WIDTH: i32 = 4;
const MAX_EDGES_PER_BUCKET: usize = 24;
const MAX_TARGETS: usize = 800;
const MAX_BUCKETS: usize = 4096;

pub(super) struct Sample {
    width: i32,
    height: i32,
    step: i32,
    pixels: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Edge {
    left: i32,
    right: i32,
    y: i32,
}

type EdgeBuckets = HashMap<(i32, i32), VecDeque<Edge>>;

impl Sample {
    pub fn from_surface(surface: &Surface) -> Self {
        let step = ((surface.width.max(surface.height) + 2047) / 2048).max(2);
        let width = surface.width / step;
        let height = surface.height / step;
        let mut pixels = Vec::with_capacity((width * height) as usize);
        let stride = surface.width as usize * 4;
        let step_pixels = step as usize;
        for row in surface
            .bytes()
            .chunks_exact(stride)
            .step_by(step_pixels)
            .take(height as usize)
        {
            for &[b, g, r, _] in row
                .as_chunks::<4>()
                .0
                .iter()
                .step_by(step_pixels)
                .take(width as usize)
            {
                let (b, g, r) = (u16::from(b), u16::from(g), u16::from(r));
                pixels.push(((b * 29 + g * 150 + r * 77) >> 8) as u8);
            }
        }
        Self {
            width,
            height,
            step,
            pixels,
        }
    }

    pub fn find(self) -> Vec<Bounds> {
        // Matching horizontal edges propose boxes. Both sides must agree before a box can snap.
        let mut edges = EdgeBuckets::new();
        let mut targets = Vec::new();
        let mut seen = HashSet::new();
        let minimum_width = (MINIMUM_WIDTH + self.step - 1) / self.step;
        let minimum_height = (MINIMUM_HEIGHT + self.step - 1) / self.step;
        for y in 1..self.height {
            let mut x = 0;
            while x < self.width {
                if !self.horizontal_contrast(x, y) {
                    x += 1;
                    continue;
                }
                let left = x;
                let mut right = x + 1;
                x += 1;
                while x < self.width && x - right <= 2 {
                    if self.horizontal_contrast(x, y) {
                        right = x + 1;
                    }
                    x += 1;
                }
                if right - left < minimum_width
                    || (right - left) * self.step > self.width * self.step - 20
                {
                    continue;
                }
                let bottom = Edge { left, right, y };
                if let Some(top) = self.match_top(&edges, bottom, minimum_height) {
                    let bounds = Bounds {
                        left: left.min(top.left) * self.step,
                        top: top.y * self.step,
                        right: right.max(top.right) * self.step,
                        bottom: y * self.step,
                    };
                    if seen.insert(bounds) {
                        targets.push(bounds);
                    }
                    if targets.len() == MAX_TARGETS {
                        return targets;
                    }
                }
                let key = (left / BUCKET_WIDTH, right / BUCKET_WIDTH);
                if edges.len() >= MAX_BUCKETS && !edges.contains_key(&key) {
                    continue;
                }
                let bucket = edges.entry(key).or_default();
                if bucket.len() == MAX_EDGES_PER_BUCKET {
                    bucket.pop_front();
                }
                bucket.push_back(bottom);
            }
        }
        targets
    }

    fn match_top(&self, edges: &EdgeBuckets, bottom: Edge, minimum_span: i32) -> Option<Edge> {
        let left_bucket = bottom.left / BUCKET_WIDTH;
        let right_bucket = bottom.right / BUCKET_WIDTH;
        let mut nearest: Option<Edge> = None;
        for left in left_bucket - 1..=left_bucket + 1 {
            for right in right_bucket - 1..=right_bucket + 1 {
                let Some(bucket) = edges.get(&(left, right)) else {
                    continue;
                };
                for &top in bucket.iter().rev() {
                    let height = bottom.y - top.y;
                    if height < minimum_span {
                        continue;
                    }
                    if nearest.is_some_and(|edge| top.y <= edge.y)
                        || height * self.step > self.height * self.step - 20
                    {
                        break;
                    }
                    if (top.left - bottom.left).abs() <= 3
                        && (top.right - bottom.right).abs() <= 3
                        && self.has_sides(top, bottom)
                    {
                        nearest = Some(top);
                        break;
                    }
                }
            }
        }
        nearest
    }

    fn horizontal_contrast(&self, x: i32, y: i32) -> bool {
        self.pixel(x, y).abs_diff(self.pixel(x, y - 1)) >= EDGE_CONTRAST
    }

    fn has_sides(&self, top: Edge, bottom: Edge) -> bool {
        let mut left_matches = 0;
        let mut right_matches = 0;
        for sample in 1..=9 {
            let y = top.y + (bottom.y - top.y) * sample / 10;
            left_matches += i32::from(self.vertical_contrast(y, (top.left + bottom.left) / 2));
            right_matches += i32::from(self.vertical_contrast(y, (top.right + bottom.right) / 2));
        }
        left_matches >= 7 && right_matches >= 7
    }

    fn vertical_contrast(&self, y: i32, expected_x: i32) -> bool {
        ((expected_x - 3).max(1)..=(expected_x + 3).min(self.width - 1))
            .any(|x| self.pixel(x, y).abs_diff(self.pixel(x - 1, y)) >= SIDE_CONTRAST)
    }

    fn pixel(&self, x: i32, y: i32) -> u8 {
        self.pixels[(y * self.width + x) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_button_without_a_native_handle_is_selectable() {
        let mut sample = Sample {
            width: 120,
            height: 90,
            step: 2,
            pixels: vec![230; 120 * 90],
        };
        for row in 27..39 {
            sample.pixels[row * 120 + 40..row * 120 + 78].fill(50);
        }
        assert_eq!(sample.find(), vec![Bounds::xywh(80, 54, 76, 24)]);
    }

    #[test]
    fn finds_rectangular_elements_without_snapping_to_horizontal_rules() {
        let mut sample = Sample {
            width: 160,
            height: 100,
            step: 2,
            pixels: vec![90; 16000],
        };
        for y in 16..43 {
            sample.pixels[(y * 160 + 48)..(y * 160 + 105)].fill(235);
        }
        sample.pixels[(67 * 160 + 20)..(67 * 160 + 80)].fill(235);
        assert_eq!(sample.find(), vec![Bounds::xywh(96, 32, 114, 54)]);
    }
}
