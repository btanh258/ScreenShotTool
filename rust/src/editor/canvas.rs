use std::ptr::null_mut;
use std::rc::{Rc, Weak};

use windows_sys::Win32::Graphics::Gdi::*;

use super::PaintBuffer;
use super::chrome::{self, Theme, colorref};
use super::document::Area;
use super::graphics::{Graphics, Raster};

// Keep one small patch around the most recent damage. Its bitmap is at most
// 512 × 512 pixels, even when the document or the viewport is much larger.
const MAX_DAMAGE_EDGE: f32 = 256.0;
const PATCH_MARGIN: f32 = 128.0;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct BaseLayout {
    image: Area,
    clipped: Area,
    zoom: f32,
    checker: (u32, u32),
    tile: i32,
}

impl BaseLayout {
    pub(super) fn new(image: Area, clipped: Area, zoom: f32, theme: Theme, scale: f32) -> Self {
        let checker = if theme.high_contrast {
            (theme.window, theme.muted)
        } else if theme.dark {
            (0x48403a, 0x3a332f)
        } else {
            (0xfffbf7, 0xe5dcd4)
        };
        Self {
            image,
            clipped,
            zoom,
            checker,
            tile: (10.0 * scale).round().max(1.0) as i32,
        }
    }

    fn draw(self, dc: HDC, update: HRGN, dirty: Area, raster: &Raster) -> bool {
        let (lighter, darker) = self.checker;
        let tile = self.tile as f32;
        let ox = self.image.x;
        let oy = self.image.y;
        chrome::fill(dc, dirty, lighter);
        let x0 = ((dirty.x - ox) / tile).floor() as i32;
        let y0 = ((dirty.y - oy) / tile).floor() as i32;
        let x1 = ((dirty.right() - ox) / tile).ceil() as i32;
        let y1 = ((dirty.bottom() - oy) / tile).ceil() as i32;
        unsafe {
            let brush = CreateSolidBrush(colorref(darker));
            for y in y0..y1 {
                let first = x0 + ((x0 + y + 1) & 1);
                for x in (first..x1).step_by(2) {
                    let cell = Area::new(ox + x as f32 * tile, oy + y as f32 * tile, tile, tile);
                    // Preserve the checker at filtered edges, even on opaque images.
                    if raster.opaque
                        && cell.x > ox + 2.
                        && cell.y > oy + 2.
                        && cell.right() < self.image.right() - 2.
                        && cell.bottom() < self.image.bottom() - 2.
                    {
                        continue;
                    }
                    FillRect(dc, &chrome::box_rect(cell.intersect(dirty)), brush);
                }
            }
            DeleteObject(brush);
        }
        Graphics::from_dc(dc).is_some_and(|g| {
            g.clip(self.clipped);
            g.clip_region(update);
            g.image(raster, self.image, self.zoom)
        })
    }
}

#[derive(Default)]
pub(super) struct CanvasBase {
    patch: Option<Patch>,
}

struct Patch {
    buffer: PaintBuffer,
    raster: Weak<Raster>,
    layout: BaseLayout,
    screen: Area,
}

impl Patch {
    fn new(dc: HDC, dirty: Area, raster: &Rc<Raster>, layout: BaseLayout) -> Option<Self> {
        // Fractional nearest-neighbor scaling can pick an adjacent source
        // pixel when GDI+ moves the image to a different viewport origin.
        if dirty.width > MAX_DAMAGE_EDGE
            || dirty.height > MAX_DAMAGE_EDGE
            || (layout.zoom > 1.0 && layout.zoom.fract() != 0.0)
        {
            return None;
        }
        let screen = dirty
            .inflate(PATCH_MARGIN)
            .intersect(layout.clipped.round());
        let buffer = PaintBuffer::new(dc, (screen.width as i32, screen.height as i32))?;
        let rendered = unsafe {
            if SetViewportOrgEx(
                buffer.dc,
                -(screen.x as i32),
                -(screen.y as i32),
                null_mut(),
            ) == 0
            {
                return None;
            }
            let rendered = layout.draw(buffer.dc, null_mut(), screen, raster);
            SetViewportOrgEx(buffer.dc, 0, 0, null_mut());
            rendered
        };
        rendered.then(|| Self {
            buffer,
            raster: Rc::downgrade(raster),
            layout,
            screen,
        })
    }

    fn copy(&self, dc: HDC, dirty: Area) -> bool {
        unsafe {
            BitBlt(
                dc,
                dirty.x as i32,
                dirty.y as i32,
                dirty.width as i32,
                dirty.height as i32,
                self.buffer.dc,
                (dirty.x - self.screen.x) as i32,
                (dirty.y - self.screen.y) as i32,
                SRCCOPY,
            ) != 0
        }
    }
}

impl CanvasBase {
    pub(super) fn draw(
        &mut self,
        dc: HDC,
        update: HRGN,
        dirty: Area,
        raster: &Rc<Raster>,
        layout: BaseLayout,
    ) {
        if self.patch.as_ref().is_some_and(|patch| {
            patch.raster.as_ptr() != Rc::as_ptr(raster) || patch.layout != layout
        }) {
            self.patch = None;
        }
        if self
            .patch
            .as_ref()
            .is_none_or(|patch| !patch.screen.encloses(dirty))
        {
            if let Some(patch) = Patch::new(dc, dirty, raster, layout) {
                self.patch = Some(patch);
            } else {
                layout.draw(dc, update, dirty, raster);
                return;
            }
        }
        if !self
            .patch
            .as_ref()
            .is_some_and(|patch| patch.copy(dc, dirty))
        {
            layout.draw(dc, update, dirty, raster);
        }
    }
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    use super::*;
    use crate::editor::document::{Annotation, Document, Tool, point};
    use crate::editor::graphics;

    fn buffer(size: (i32, i32)) -> PaintBuffer {
        assert!(graphics::initialize());
        unsafe {
            let dc = GetDC(null_mut());
            assert!(!dc.is_null());
            let result = PaintBuffer::new(dc, size);
            ReleaseDC(null_mut(), dc);
            result.unwrap()
        }
    }

    #[test]
    fn opaque_checker_skip_matches_full_background() {
        let a = buffer((160, 160));
        let b = buffer(a.size);
        let mut raster =
            Raster::from_rgba(RgbaImage::from_pixel(100, 100, Rgba([12, 80, 140, 255]))).unwrap();
        assert!(raster.opaque);
        for zoom in [0.63, 1.0, 1.45] {
            let image = Area::new(1.25, 2.75, 100. * zoom, 100. * zoom);
            let layout = BaseLayout::new(image, image, zoom, Theme::new(false), 1.25);
            raster.opaque = false;
            assert!(layout.draw(a.dc, null_mut(), image.round(), &raster));
            raster.opaque = true;
            assert!(layout.draw(b.dc, null_mut(), image.round(), &raster));
            for y in (3..image.bottom() as i32).step_by(5) {
                for x in (2..image.right() as i32).step_by(5) {
                    unsafe {
                        assert_eq!(GetPixel(a.dc, x, y), GetPixel(b.dc, x, y));
                    }
                }
            }
        }
    }

    #[test]
    fn cached_base_matches_direct_rendering_through_fit_and_nearest_zoom() {
        assert!(graphics::initialize());
        let original = RgbaImage::from_fn(420, 380, |x, y| {
            Rgba([x as u8, y as u8, (x * y) as u8, (x + y) as u8])
        });
        let raster = Document::new(original).unwrap().current().base.clone();
        let expected = buffer((340, 300));
        let actual = buffer(expected.size);
        let mut base = CanvasBase::default();
        let theme = Theme::new(false);
        let view = Area::new(29.2, 33.3, 311.0, 266.0);
        let dirty = Area::new(177.0, 163.0, 155.0, 124.0);
        for zoom in [0.63, 0.73, 0.89, 1.0, 1.35, 2.0] {
            let image = Area::new(-11.0, 7.0, 420.0 * zoom, 380.0 * zoom);
            let layout = BaseLayout::new(image, view.intersect(image), zoom, theme, 1.25);
            let dirty = dirty.intersect(layout.clipped.round());
            assert!(layout.draw(expected.dc, null_mut(), layout.clipped.round(), &raster));

            chrome::fill(actual.dc, dirty, 0xff00ff);
            let bounds = chrome::box_rect(dirty);
            unsafe {
                let first = CreateRectRgn(bounds.left, bounds.top, bounds.right, bounds.top + 30);
                let second =
                    CreateRectRgn(bounds.left, bounds.bottom - 30, bounds.right, bounds.bottom);
                assert_eq!(CombineRgn(first, first, second, RGN_OR), COMPLEXREGION);
                DeleteObject(second);
                SelectClipRgn(actual.dc, first);
                base.draw(actual.dc, first, dirty, &raster, layout);
                if zoom == 1.35 {
                    assert!(base.patch.is_none());
                    SelectClipRgn(expected.dc, first);
                    assert!(layout.draw(expected.dc, first, dirty, &raster));
                    SelectClipRgn(expected.dc, null_mut());
                } else {
                    assert!(base.patch.as_ref().unwrap().screen.encloses(dirty));
                }
                SelectClipRgn(actual.dc, null_mut());
                DeleteObject(first);
                for x in bounds.left..bounds.right {
                    for y in bounds.top..bounds.bottom {
                        let expected = if y < bounds.top + 30 || y >= bounds.bottom - 30 {
                            GetPixel(expected.dc, x, y)
                        } else {
                            colorref(0xff00ff)
                        };
                        assert_eq!(
                            GetPixel(actual.dc, x, y),
                            expected,
                            "zoom {zoom}, ({x}, {y})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn cached_base_tracks_undo_redo_panning_and_checkerboard_changes() {
        let buffer = buffer((64, 64));
        let mut doc =
            Document::new(RgbaImage::from_pixel(64, 64, Rgba([65, 97, 232, 255]))).unwrap();
        let mut base = CanvasBase::default();
        let dirty = Area::new(6.0, 6.0, 6.0, 6.0);
        let theme = Theme::new(false);
        let area = doc.area();
        let layout = BaseLayout::new(area, area, 1.0, theme, 1.0);
        let paint = |base: &mut CanvasBase, doc: &Document, layout: BaseLayout| {
            base.draw(buffer.dc, null_mut(), dirty, &doc.current().base, layout);
            assert_eq!(
                base.patch.as_ref().unwrap().raster.as_ptr(),
                Rc::as_ptr(&doc.current().base)
            );
            unsafe { GetPixel(buffer.dc, 7, 7) }
        };
        let opaque = colorref(0x4161e8);
        assert_eq!(paint(&mut base, &doc, layout), opaque);
        let original_bitmap = base.patch.as_ref().unwrap().buffer.bitmap;
        doc.commit(vec![Annotation::new(Tool::Pen, [point(7.0, 7.0)], 0, 3)]);
        assert_eq!(paint(&mut base, &doc, layout), opaque);
        assert_eq!(base.patch.as_ref().unwrap().buffer.bitmap, original_bitmap);

        doc.erase(Area::new(0.0, 0.0, 8.0, 8.0)).unwrap();
        assert_eq!(paint(&mut base, &doc, layout), colorref(layout.checker.0));
        assert!(doc.undo());
        assert_eq!(paint(&mut base, &doc, layout), opaque);
        assert!(doc.redo());
        assert_eq!(paint(&mut base, &doc, layout), colorref(layout.checker.0));

        let panned = Area::new(-8.0, 0.0, area.width, area.height);
        let panned_layout = BaseLayout::new(panned, panned.intersect(area), 1.0, theme, 1.0);
        assert_eq!(paint(&mut base, &doc, panned_layout), opaque);
        assert_eq!(paint(&mut base, &doc, layout), colorref(layout.checker.0));

        let mut contrast = theme;
        contrast.high_contrast = true;
        contrast.window = 0x112233;
        contrast.muted = 0xaabbcc;
        let contrast_layout = BaseLayout::new(area, area, 1.0, contrast, 1.0);
        assert_eq!(
            paint(&mut base, &doc, contrast_layout),
            colorref(contrast.window)
        );
        let scaled_layout = BaseLayout::new(area, area, 1.0, contrast, 0.5);
        // The point now lies in the darker tile next to the top-left tile.
        unsafe {
            let dirty = Area::new(0.0, 0.0, 20.0, 20.0);
            base.draw(
                buffer.dc,
                null_mut(),
                dirty,
                &doc.current().base,
                scaled_layout,
            );
            assert_eq!(GetPixel(buffer.dc, 7, 3), colorref(contrast.muted));
        }
    }
}
