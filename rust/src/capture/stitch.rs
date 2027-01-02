//! Downward-only scrolling. Keep one growing image, not a list of full frames.
use image::RgbaImage;
use std::hash::{DefaultHasher, Hasher};

pub(super) const MAX_PIXELS: usize = 24_000_000;
const LIMIT: &str = "Ảnh cuộn đã đạt giới hạn 24 triệu điểm ảnh. Hãy lưu phần đã chụp.";
const MEMORY: &str = "Không đủ bộ nhớ để ghép ảnh cuộn.";
const NO_MATCH: &str =
    "Không xác định được phần ảnh trùng. Hãy cuộn lại gần vị trí trước và cuộn chậm hơn.";

// A popup invalidates only the columns it touches. Keep hashes, not another
// screenshot. Try the stricter complete-row registration first.
const BANDS: usize = 9;
type Row = [u64; BANDS];

pub(super) struct Stitch {
    width: u32,
    pixels: Vec<u8>,
    // Retain the last viewport as row signatures only. The last viewport's
    // sticky header is deliberately absent from the stitched pixels.
    previous: Vec<Row>,
}

impl Stitch {
    pub(super) fn new(first: RgbaImage) -> Result<Self, String> {
        if first.width() < 8 || first.height() < 16 || first.height() > 32_768 {
            return Err("Hãy chọn vùng cuộn rộng ít nhất 8 px và cao từ 16 đến 32768 px.".into());
        }
        let width = first.width();
        let len = checked_len(width, first.height() as usize)?;
        let previous = signatures(&first)?;
        let mut pixels = first.into_raw();
        pixels.truncate(len);
        Ok(Self {
            width,
            pixels,
            previous,
        })
    }

    pub(super) fn height(&self) -> u32 {
        (self.pixels.len() / (4 * self.width as usize)) as u32
    }

    /// Before capture starts, discard the viewport we just scrolled away from.
    /// Do not try to stitch upward or retain any of the intermediate rasters.
    pub(super) fn rewind(&mut self, frame: RgbaImage) -> Result<bool, String> {
        let next = Self::new(frame)?;
        if self.width != next.width || self.previous.len() != next.previous.len() {
            return Err("Kích thước vùng cuộn đã thay đổi.".into());
        }
        let moved = !stationary(&self.previous, &next.previous);
        *self = next;
        Ok(moved)
    }

    /// Return the number of new rows. All fallible work precedes the splice:
    /// if a scroll jumps too far, the caller can retry or save the good part.
    pub(super) fn push(&mut self, frame: RgbaImage) -> Result<u32, String> {
        if frame.width() != self.width || frame.height() as usize != self.previous.len() {
            return Err("Kích thước vùng cuộn đã thay đổi.".into());
        }
        let current = signatures(&frame)?;
        if current == self.previous || local_overlay(&self.previous, &current) {
            return Ok(0);
        }
        let (shift, seam) = match registration(&self.previous, &current) {
            Ok(pair) => pair,
            // A blinking caret or clock does not mean another scroll. Prefer
            // a real alignment above so tiny final increments are not lost.
            Err(NO_MATCH) if stationary(&self.previous, &current) => return Ok(0),
            Err(error) => return Err(error.into()),
        };
        let height = self.height() as usize;
        let len = checked_len(self.width, height + shift)?;
        let stride = self.width as usize * 4;
        self.pixels
            .try_reserve_exact(len - self.pixels.len())
            .map_err(|_| MEMORY)?;
        // Cut inside the common content, not at a possibly stationary footer.
        // This preserves the first header and only the latest footer.
        self.pixels
            .truncate((height - current.len() + shift + seam) * stride);
        self.pixels
            .extend_from_slice(&frame.as_raw()[seam * stride..current.len() * stride]);
        self.previous = current;
        Ok(shift as u32)
    }

    pub(super) fn finish(self) -> RgbaImage {
        let height = self.height();
        RgbaImage::from_raw(self.width, height, self.pixels).expect("complete RGBA rows")
    }
}

fn stationary(old: &[Row], new: &[Row]) -> bool {
    let tolerance = old.len() / 20;
    old.iter()
        .zip(new)
        .filter(|(a, b)| a != b)
        .take(tolerance + 1)
        .count()
        <= tolerance
        || local_overlay(old, new)
}

// A notification can slide or disappear on a stationary page. Only dismiss
// a local change when other detailed content proves that the page stood still.
fn local_overlay(old: &[Row], new: &[Row]) -> bool {
    let (mut left, mut right, mut top, mut bottom) = (BANDS, 0, old.len(), 0);
    for (y, (a, b)) in old.iter().zip(new).enumerate() {
        if a == b {
            continue;
        }
        top = top.min(y);
        bottom = y + 1;
        for i in 0..BANDS {
            if a[i] != b[i] {
                left = left.min(i);
                right = right.max(i + 1);
            }
        }
    }
    if left == BANDS {
        return true;
    }
    if right - left > 4 || (bottom - top) * 3 > old.len() * 2 {
        return false;
    }
    (0..BANDS).filter(|i| !(left..right).contains(i)).any(|i| {
        old.windows(2)
            .filter(|w| w[0][i] != w[1][i])
            .take(6)
            .count()
            >= 6
    })
}

fn checked_len(width: u32, height: usize) -> Result<usize, String> {
    (width as usize)
        .checked_mul(height)
        .filter(|&n| n <= MAX_PIXELS)
        .map(|n| n * 4)
        .ok_or_else(|| LIMIT.into())
}

fn signatures(image: &RgbaImage) -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    rows.try_reserve_exact(image.height() as usize)
        .map_err(|_| MEMORY)?;
    let stride = image.width() as usize * 4;
    // Ignore moving scrollbars at either edge for matching only.
    let inset = 4 * (image.width() as usize / 8).min(24);
    for row in image
        .as_raw()
        .chunks_exact(stride)
        .take(image.height() as usize)
    {
        let inner = &row[inset..stride - inset];
        rows.push(std::array::from_fn(|i| {
            let mut hash = DefaultHasher::new();
            hash.write(&inner[i * inner.len() / BANDS..(i + 1) * inner.len() / BANDS]);
            hash.finish()
        }));
    }
    Ok(rows)
}

fn registration(old: &[Row], new: &[Row]) -> Result<(usize, usize), &'static str> {
    match alignment(old, new) {
        Err(NO_MATCH) => {}
        other => return other,
    }
    let mut before = Vec::new();
    let mut after = Vec::new();
    before.try_reserve_exact(old.len()).map_err(|_| MEMORY)?;
    after.try_reserve_exact(new.len()).map_err(|_| MEMORY)?;
    let mut votes = [(0usize, 0usize); BANDS];
    let mut n = 0;
    for band in 0..BANDS {
        before.clear();
        after.clear();
        before.extend(old.iter().map(|r| r[band]));
        after.extend(new.iter().map(|r| r[band]));
        if before == after {
            continue;
        }
        match alignment(&before, &after) {
            Ok(pair) => {
                votes[n] = pair;
                n += 1;
            }
            Err(NO_MATCH) => {}
            Err(e) => return Err(e),
        }
    }
    // Ignore blank, stationary and repetitive strips. A moving popup cannot
    // dictate the join by itself. Reject ties instead of guessing an offset.
    if n < 3 {
        return Err(NO_MATCH);
    }
    let votes = &mut votes[..n];
    votes.sort_unstable();
    let shift = votes[n / 2].0;
    let matching = votes.iter().filter(|v| v.0 == shift).count();
    if matching < 3 || matching * 3 < n * 2 {
        return Err(NO_MATCH);
    }
    let mid = votes
        .iter()
        .filter(|v| v.0 == shift)
        .nth(matching / 2)
        .unwrap()
        .1;
    // Prefer cutting on an unobstructed row near the agreed seam, without
    // moving into a fixed header or footer.
    let stop = new.len() - shift;
    let range = stop / 4;
    let seam = (mid.saturating_sub(range)..(mid + range + 1).min(stop))
        .min_by_key(|&i| {
            let mismatches = old[i + shift]
                .iter()
                .zip(new[i])
                .filter(|(a, b)| **a != *b)
                .count();
            (mismatches, i.abs_diff(mid))
        })
        .unwrap_or(mid);
    Ok((shift, seam))
}

fn alignment<T: Eq>(old: &[T], new: &[T]) -> Result<(usize, usize), &'static str> {
    let mut start = 0;
    let mut end = old.len();
    while start < end && old[start] == new[start] {
        start += 1;
    }
    while end > start && old[end - 1] == new[end - 1] {
        end -= 1;
    }
    let min_overlap = ((end - start) / 5).max(8);
    // Sample transitions rather than arbitrary rows: a page of white space
    // around a few lines of text can match almost any offset otherwise.
    let mut edges = Vec::new();
    edges.try_reserve_exact(end - start).map_err(|_| MEMORY)?;
    edges.extend((start + 1..end).filter(|&i| new[i] != new[i - 1]));
    let mut found = None;
    for shift in 1..=(end - start).saturating_sub(min_overlap) {
        let stop = end - shift;
        let count = edges.partition_point(|&i| i < stop);
        if count < 3 {
            break;
        }
        // Cheap rejection makes the common path linear in viewport height.
        let samples = count.min(32);
        let mut misses = 0;
        for n in 0..samples {
            let i = edges[n * count / samples];
            if new[i] != old[i + shift] || new[i - 1] != old[i - 1 + shift] {
                misses += 1;
                if misses * 4 > samples {
                    break;
                }
            }
        }
        if misses * 4 > samples {
            continue;
        }
        let mismatches = (start..stop).filter(|&i| new[i] != old[i + shift]).count();
        if mismatches * 10 > stop - start {
            continue;
        }
        // Repeated lists/grids may support multiple perfect alignments. Do
        // not silently drop or duplicate a page when the shift is ambiguous.
        if found.is_some() {
            return Err(NO_MATCH);
        }
        found = Some((shift, start + (stop - start) / 2));
    }
    found.ok_or(NO_MATCH)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn page(y: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(80, height, |x, row| {
            let line = row + y;
            Rgba([x as u8, line as u8, (line >> 8) as u8, 255])
        })
    }

    #[test]
    fn exact_join_duplicates_and_recovery() {
        let mut s = Stitch::new(page(0, 120)).unwrap();
        assert_eq!(s.push(page(50, 120)).unwrap(), 50);
        assert_eq!(s.push(page(50, 120)).unwrap(), 0);
        assert!(s.push(page(500, 120)).is_err());
        assert!(s.push(page(10, 120)).is_err());
        assert!(s.push(page(60, 119)).is_err());
        assert_eq!(s.height(), 170);
        assert_eq!(s.push(page(51, 120)).unwrap(), 1);
        assert_eq!(s.push(page(140, 120)).unwrap(), 89);
        assert_eq!(s.finish(), page(0, 260));
    }

    #[test]
    fn small_animation_does_not_extend_or_restart_a_stationary_view() {
        let mut s = Stitch::new(page(100, 120)).unwrap();
        assert!(s.rewind(page(0, 120)).unwrap());
        let mut blink = page(0, 120);
        for y in 60..65 {
            blink.put_pixel(50, y, Rgba([0; 4]));
        }
        assert_eq!(s.push(blink).unwrap(), 0);
        assert_eq!(s.push(page(1, 120)).unwrap(), 1);
        assert_eq!(s.finish(), page(0, 121));
    }

    #[test]
    fn keeps_only_one_header_and_footer() {
        fn chrome(y: u32, height: u32) -> RgbaImage {
            let mut img = page(y, height);
            for (_, row, pixel) in img.enumerate_pixels_mut() {
                if row < 23 || row >= height - 11 {
                    *pixel = Rgba([0, 0, 0, 255]);
                }
            }
            img
        }
        let mut s = Stitch::new(chrome(0, 100)).unwrap();
        for y in [40, 80, 120] {
            assert_eq!(s.push(chrome(y, 100)).unwrap(), 40);
        }
        assert_eq!(s.finish(), chrome(0, 220));
    }

    #[test]
    fn ignores_scrollbar_and_rejects_periodic_content() {
        let mut s = Stitch::new(page(0, 80)).unwrap();
        let mut frame = page(20, 80);
        for y in 0..80 {
            frame.put_pixel(79, y, Rgba([0; 4]));
        }
        assert_eq!(s.push(frame).unwrap(), 20);
        let stripes =
            |start: u32| RgbaImage::from_fn(80, 120, |_, y| Rgba([((start + y) % 10) as u8; 4]));
        let mut s = Stitch::new(stripes(0)).unwrap();
        assert!(s.push(stripes(3)).is_err());
        assert_eq!(s.finish(), stripes(0));
    }

    #[test]
    fn joins_around_partial_popups_without_duplicate_rows() {
        let popup = |offset, show: bool| {
            let mut image = page(offset, 180);
            if show {
                for (x, y, p) in image.enumerate_pixels_mut() {
                    if (47..79).contains(&x) && (50..145).contains(&y) {
                        *p = Rgba([x as u8, 29, y as u8, 255]);
                    }
                }
            }
            image
        };
        let mut s = Stitch::new(popup(0, false)).unwrap();
        for (y, show) in [(37, true), (74, true), (111, false), (148, true)] {
            assert_eq!(s.push(popup(y, show)).unwrap(), 37);
        }
        assert_eq!(s.push(popup(148, false)).unwrap(), 0);
        let result = s.finish();
        assert_eq!(result.height(), 328);
        for y in 0..328 {
            assert_eq!(
                result.get_pixel(31, y).0,
                [31, y as u8, (y >> 8) as u8, 255]
            );
        }
    }

    #[test]
    fn moving_notification_cannot_drive_a_stationary_page() {
        let mut image = page(0, 180);
        for (x, y, p) in image.enumerate_pixels_mut() {
            if x > 53 && y > 92 {
                *p = Rgba([15, 18, 23, 255]);
            }
        }
        let mut s = Stitch::new(page(0, 180)).unwrap();
        assert_eq!(s.push(image).unwrap(), 0);
        assert!(s.push(page(600, 180)).is_err());
        assert_eq!(s.finish(), page(0, 180));
    }

    #[test]
    fn sliding_popup_with_its_own_matching_text_is_not_page_motion() {
        let popup = |start: u32| {
            let mut image = page(0, 180);
            for y in 0..80 {
                for x in 50..80 {
                    image.put_pixel(x, start + y, Rgba([51, y as u8, 77, 255]));
                }
            }
            image
        };
        let mut s = Stitch::new(popup(67)).unwrap();
        assert_eq!(s.push(popup(59)).unwrap(), 0);
        assert_eq!(s.height(), 180);
    }

    #[test]
    fn checks_bounds_before_allocation() {
        assert!(Stitch::new(RgbaImage::new(0, 0)).is_err());
        assert_eq!(checked_len(2000, 12000).unwrap(), MAX_PIXELS * 4);
        assert!(checked_len(2000, 12001).is_err());
        assert!(checked_len(2000, usize::MAX).is_err());
    }
}
