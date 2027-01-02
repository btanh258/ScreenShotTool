use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use image::RgbaImage;
use windows_sys::Win32::Graphics::{Gdi::*, GdiPlus::*};
use windows_sys::core::w;

use super::document::{Annotation, Area, Point, Snapshot, Tool, arrow_head, point, stroke_width};

const PIXEL_FORMAT_ARGB: i32 = 0x26200a;
const PIXEL_FORMAT_PARGB: i32 = 0x0e200b;

pub fn contrasting_ink(rgb: u32) -> u32 {
    let lightness = ((rgb >> 16) & 255) * 299 + ((rgb >> 8) & 255) * 587 + (rgb & 255) * 114;
    if lightness < 128_000 { 0xffffff } else { 0 }
}

pub fn initialize() -> bool {
    static GDI_PLUS: OnceLock<Option<usize>> = OnceLock::new();
    GDI_PLUS
        .get_or_init(|| {
            let startup = GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            };
            let mut token = 0;
            (unsafe { GdiplusStartup(&mut token, &startup, null_mut()) } == Ok).then_some(token)
        })
        .is_some()
}

struct Bitmap {
    raw: *mut GpBitmap,
    width: i32,
    height: i32,
}

pub struct Raster {
    // GDI+ retains the address until the bitmap is disposed. Drop it before the buffer.
    bitmap: Bitmap,
    bgra: RgbaImage,
    pub(super) opaque: bool,
}

impl Raster {
    pub fn from_rgba(mut image: RgbaImage) -> Option<Self> {
        swap_red_blue(&mut image);
        Self::from_bgra(image)
    }

    pub fn from_bgra(mut bgra: RgbaImage) -> Option<Self> {
        // Opaque BGRA is already premultiplied. For translucent pixels, keep straight alpha
        // so edits and export can recover every original channel, including at alpha zero.
        let format = if bgra.as_raw().iter().skip(3).step_by(4).all(|&a| a == 255) {
            PIXEL_FORMAT_PARGB
        } else {
            PIXEL_FORMAT_ARGB
        };
        let bitmap = unsafe { Bitmap::from_bgra(&mut bgra, format) }?;
        Some(Self {
            bitmap,
            bgra,
            opaque: format == PIXEL_FORMAT_PARGB,
        })
    }

    pub fn bgra(&self) -> &RgbaImage {
        &self.bgra
    }

    pub(super) fn rgba(&self) -> RgbaImage {
        let mut image = self.bgra.clone();
        swap_red_blue(&mut image);
        image
    }
}

fn swap_red_blue(image: &mut RgbaImage) {
    for pixel in image.as_mut().as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
}

impl Bitmap {
    // The caller must keep the pixel buffer allocated and inaccessible to Rust writes
    // until the bitmap is disposed.
    unsafe fn from_bgra(image: &mut RgbaImage, format: i32) -> Option<Self> {
        let (width, height) = image.dimensions();
        let width = i32::try_from(width).ok()?;
        let height = i32::try_from(height).ok()?;
        let stride = width.checked_mul(4)?;
        let mut raw = null_mut();
        let result = unsafe {
            GdipCreateBitmapFromScan0(width, height, stride, format, image.as_mut_ptr(), &mut raw)
        };
        (result == Ok).then_some(Self { raw, width, height })
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe {
                GdipDisposeImage(self.raw.cast());
            }
        }
    }
}

pub struct Graphics(*mut GpGraphics);

impl Graphics {
    pub fn from_dc(dc: HDC) -> Option<Self> {
        let mut raw = null_mut();
        let status = unsafe { GdipCreateFromHDC(dc, &mut raw) };
        Self::create(status, raw)
    }

    fn from_bitmap(bitmap: &Bitmap) -> Option<Self> {
        let mut raw = null_mut();
        let status = unsafe { GdipGetImageGraphicsContext(bitmap.raw.cast(), &mut raw) };
        Self::create(status, raw)
    }

    fn create(status: Status, raw: *mut GpGraphics) -> Option<Self> {
        if status != Ok {
            return None;
        }
        unsafe {
            GdipSetPageUnit(raw, UnitPixel);
            GdipSetSmoothingMode(raw, SmoothingModeAntiAlias);
            GdipSetTextRenderingHint(raw, TextRenderingHintAntiAliasGridFit);
            GdipSetPixelOffsetMode(raw, PixelOffsetModeHalf);
        }
        Some(Self(raw))
    }

    pub fn with_saved(&self, draw: impl FnOnce()) {
        let mut state = 0;
        unsafe {
            GdipSaveGraphics(self.0, &mut state);
        }
        draw();
        unsafe {
            GdipRestoreGraphics(self.0, state);
        }
    }

    pub fn clip(&self, area: Area) {
        unsafe {
            GdipSetClipRect(
                self.0,
                area.x,
                area.y,
                area.width,
                area.height,
                CombineModeIntersect,
            );
        }
    }

    pub fn clip_region(&self, region: HRGN) {
        if !region.is_null() {
            unsafe {
                GdipSetClipHrgn(self.0, region, CombineModeIntersect);
            }
        }
    }

    pub fn translate_scale(&self, origin: Point, zoom: f32) {
        self.multiply_transform(point(zoom, 0.0), point(0.0, zoom), origin);
    }

    fn multiply_transform(&self, x: Point, y: Point, origin: Point) {
        let mut matrix = null_mut();
        unsafe {
            if GdipCreateMatrix2(x.X, x.Y, y.X, y.Y, origin.X, origin.Y, &mut matrix) == Ok {
                GdipMultiplyWorldTransform(self.0, matrix, MatrixOrderPrepend);
                GdipDeleteMatrix(matrix);
            }
        }
    }

    pub fn image(&self, raster: &Raster, area: Area, zoom: f32) -> bool {
        let image = &raster.bitmap;
        unsafe {
            let mode = if zoom >= 1.0 {
                InterpolationModeNearestNeighbor
            } else {
                InterpolationModeHighQualityBilinear
            };
            GdipSetInterpolationMode(self.0, mode);
            GdipDrawImageRectRect(
                self.0,
                image.raw.cast(),
                area.x,
                area.y,
                area.width,
                area.height,
                0.0,
                0.0,
                image.width as f32,
                image.height as f32,
                UnitPixel,
                null(),
                0,
                null_mut(),
            ) == Ok
        }
    }

    pub fn outlines(&self, area: Area, color: u32, width: f32, ellipse: bool, dashed: bool) {
        if let Some(pen) = Pen::new(color, width) {
            unsafe {
                if dashed {
                    GdipSetPenDashStyle(pen.0, DashStyleDash);
                }
                if ellipse {
                    GdipDrawEllipse(
                        self.0,
                        pen.0,
                        area.x,
                        area.y,
                        area.width.max(0.01),
                        area.height.max(0.01),
                    );
                } else {
                    GdipDrawRectangle(
                        self.0,
                        pen.0,
                        area.x,
                        area.y,
                        area.width.max(0.01),
                        area.height.max(0.01),
                    );
                }
            }
        }
    }

    pub fn fill(&self, area: Area, color: u32) {
        if let Some(brush) = Brush::new(color) {
            unsafe {
                GdipFillRectangle(
                    self.0,
                    brush.0.cast(),
                    area.x,
                    area.y,
                    area.width,
                    area.height,
                );
            }
        }
    }

    pub fn annotation(&self, annotation: &Annotation, zoom: f32) {
        let points = &annotation.points;
        if annotation.tool == Tool::Text {
            self.text_annotation(annotation);
            return;
        }
        if let Some(pixels) = &annotation.pixels {
            self.image(pixels, Area::between(points[0], points[1]), zoom);
            return;
        }
        self.stroke(annotation.tool, points, annotation.color, annotation.width);
        if annotation.tool == Tool::Number {
            self.marker_label(annotation);
        }
    }

    fn marker_label(&self, item: &Annotation) {
        let area = item.bounds();
        let ink = 0xff00_0000 | contrasting_ink(item.color);
        let size = area.width * (0.55_f32).min(1.3 / item.text.len() as f32);
        let (Some(text), Some(brush)) = (
            Text::with_style(&item.text, size, FontStyleBold),
            Brush::new(ink),
        ) else {
            return;
        };
        let layout = RectF {
            X: area.x,
            Y: area.y,
            Width: area.width,
            Height: area.height,
        };
        unsafe {
            GdipSetStringFormatAlign(text.format, StringAlignmentCenter);
            GdipSetStringFormatLineAlign(text.format, StringAlignmentCenter);
            GdipDrawString(
                self.0,
                text.data.as_ptr(),
                text.data.len() as i32,
                text.font,
                &layout,
                text.format,
                brush.0.cast(),
            );
        }
    }

    pub fn stroke(&self, tool: Tool, points: &[Point], rgb: u32, width: i32) {
        let color = if tool == Tool::Highlight {
            0x7800_0000
        } else {
            0xff00_0000
        } | rgb;
        let size = stroke_width(tool, width);
        if points.len() == 1 {
            if let Some(brush) = Brush::new(color) {
                unsafe {
                    GdipFillEllipse(
                        self.0,
                        brush.0.cast(),
                        points[0].X - size / 2.0,
                        points[0].Y - size / 2.0,
                        size,
                        size,
                    );
                }
            }
            return;
        }
        match tool {
            Tool::Rectangle | Tool::Oval => self.outlines(
                Area::between(points[0], points[1]),
                color,
                size,
                tool == Tool::Oval,
                false,
            ),
            Tool::Arrow => {
                let head = arrow_head(points[0], points[1], width);
                let end = point((head[1].X + head[2].X) / 2.0, (head[1].Y + head[2].Y) / 2.0);
                self.lines(&[points[0], end], color, size);
                if let Some(brush) = Brush::new(color) {
                    unsafe {
                        GdipFillPolygon(
                            self.0,
                            brush.0.cast(),
                            head.as_ptr(),
                            head.len() as i32,
                            FillModeWinding,
                        );
                    }
                }
            }
            _ => self.lines(points, color, size),
        }
    }

    fn lines(&self, points: &[Point], color: u32, width: f32) {
        if let Some(pen) = Pen::new(color, width) {
            unsafe {
                GdipDrawLines(self.0, pen.0, points.as_ptr(), points.len() as i32);
            }
        }
    }

    fn text_annotation(&self, annotation: &Annotation) {
        let Some(text) = Text::new(&annotation.text, annotation.width) else {
            return;
        };
        self.with_saved(|| {
            self.multiply_transform(annotation.text_x, annotation.text_y, annotation.points[0]);
            let mut ink = annotation.color;
            if annotation.text_background {
                self.fill(
                    annotation.local_text_bounds(),
                    0xff00_0000 | annotation.color,
                );
                ink = contrasting_ink(ink);
            }
            if let Some(brush) = Brush::new(0xff00_0000 | ink) {
                unsafe {
                    GdipDrawString(
                        self.0,
                        text.data.as_ptr(),
                        text.data.len() as i32,
                        text.font,
                        &RectF::default(),
                        text.format,
                        brush.0.cast(),
                    );
                }
            }
        });
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.0);
        }
    }
}

struct Pen(*mut GpPen);

impl Pen {
    fn new(color: u32, width: f32) -> Option<Self> {
        let mut pen = null_mut();
        unsafe {
            if GdipCreatePen1(color, width, UnitPixel, &mut pen) != Ok {
                return None;
            }
            GdipSetPenStartCap(pen, LineCapRound);
            GdipSetPenEndCap(pen, LineCapRound);
            GdipSetPenLineJoin(pen, LineJoinRound);
        }
        Some(Self(pen))
    }
}

impl Drop for Pen {
    fn drop(&mut self) {
        unsafe {
            GdipDeletePen(self.0);
        }
    }
}

struct Brush(*mut GpSolidFill);

impl Brush {
    fn new(color: u32) -> Option<Self> {
        let mut raw = null_mut();
        (unsafe { GdipCreateSolidFill(color, &mut raw) } == Ok).then_some(Self(raw))
    }
}

impl Drop for Brush {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                GdipDeleteBrush(self.0.cast());
            }
        }
    }
}

struct Text {
    data: Vec<u16>,
    font: *mut GpFont,
    format: *mut GpStringFormat,
}

impl Text {
    fn new(value: &str, width: i32) -> Option<Self> {
        Self::with_style(value, (width * 4) as f32, FontStyleRegular)
    }

    fn with_style(value: &str, size: f32, style: i32) -> Option<Self> {
        unsafe {
            let mut result = Self {
                data: value.encode_utf16().collect(),
                font: null_mut(),
                format: null_mut(),
            };
            let mut family = null_mut();
            if GdipCreateFontFamilyFromName(w!("Segoe UI"), null_mut(), &mut family) != Ok {
                return None;
            }
            let status = GdipCreateFont(family, size, style, UnitPixel, &mut result.font);
            GdipDeleteFontFamily(family);
            if status != Ok || GdipStringFormatGetGenericTypographic(&mut result.format) != Ok {
                return None;
            }
            Some(result)
        }
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        unsafe {
            if !self.font.is_null() {
                GdipDeleteFont(self.font);
            }
            if !self.format.is_null() {
                GdipDeleteStringFormat(self.format);
            }
        }
    }
}

pub fn text_size(value: &str, width: i32) -> (f32, f32) {
    let Some(text) = Text::new(value, width) else {
        return (0.0, 0.0);
    };
    let mut bounds = RectF::default();
    unsafe {
        let dc = GetDC(null_mut());
        if !dc.is_null() {
            if let Some(g) = Graphics::from_dc(dc) {
                GdipMeasureString(
                    g.0,
                    text.data.as_ptr(),
                    text.data.len() as i32,
                    text.font,
                    &RectF::default(),
                    text.format,
                    &mut bounds,
                    null_mut(),
                    null_mut(),
                );
            }
            ReleaseDC(null_mut(), dc);
        }
    }
    (bounds.Width, bounds.Height)
}

pub fn render(snapshot: &Snapshot) -> Result<RgbaImage, String> {
    if let Some(presentation) = &snapshot.presentation {
        let mut image = presentation.raster.bgra().clone();
        if !snapshot.items.is_empty() {
            let error = || "Không thể kết xuất chú thích.".to_string();
            let output =
                unsafe { Bitmap::from_bgra(&mut image, PIXEL_FORMAT_ARGB) }.ok_or_else(error)?;
            let g = Graphics::from_bitmap(&output).ok_or_else(error)?;
            g.clip(presentation.content);
            let scale = snapshot.scale();
            g.translate_scale(presentation.content.top_left(), scale);
            for item in &snapshot.items {
                g.annotation(item, scale);
            }
        }
        swap_red_blue(&mut image);
        return Result::Ok(image);
    }
    render_source(snapshot)
}

pub(super) fn render_source(snapshot: &Snapshot) -> Result<RgbaImage, String> {
    let (width, height) = snapshot.base.bgra().dimensions();
    render_region(snapshot, Area::new(0.0, 0.0, width as f32, height as f32))
}

pub fn render_region(snapshot: &Snapshot, region: Area) -> Result<RgbaImage, String> {
    let base = snapshot.base.bgra();
    let whole_image = region.x == 0.0
        && region.y == 0.0
        && region.width as u32 == base.width()
        && region.height as u32 == base.height();
    let mut image = if whole_image {
        base.clone()
    } else {
        image::imageops::crop_imm(
            base,
            region.x as u32,
            region.y as u32,
            region.width as u32,
            region.height as u32,
        )
        .to_image()
    };
    if !snapshot.items.is_empty() {
        let error = || "Không thể kết xuất ảnh đã chỉnh sửa.".to_string();
        let output =
            unsafe { Bitmap::from_bgra(&mut image, PIXEL_FORMAT_ARGB) }.ok_or_else(error)?;
        let g = Graphics::from_bitmap(&output).ok_or_else(error)?;
        g.translate_scale(point(-region.x, -region.y), 1.0);
        for annotation in &snapshot.items {
            if whole_image || region.overlaps(annotation.bounds().inflate(2.0)) {
                g.annotation(annotation, 1.0);
            }
        }
    }
    swap_red_blue(&mut image);
    Result::Ok(image)
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;
    use crate::editor::document::{Document, Transform};

    #[test]
    fn disjoint_paint_damage_preserves_pixels_between_invalid_rectangles() {
        assert!(initialize());
        unsafe {
            let screen = GetDC(null_mut());
            assert!(!screen.is_null());
            let buffer = crate::editor::PaintBuffer::new(screen, (24, 24)).unwrap();
            ReleaseDC(null_mut(), screen);

            let original = 0x674523;
            let updated = 0x2244aa;
            crate::editor::chrome::fill(buffer.dc, Area::new(0.0, 0.0, 24.0, 24.0), original);
            let first = CreateRectRgn(2, 2, 6, 6);
            let second = CreateRectRgn(18, 18, 22, 22);
            assert_eq!(CombineRgn(first, first, second, RGN_OR), COMPLEXREGION);
            DeleteObject(second);
            let graphics = Graphics::from_dc(buffer.dc).unwrap();
            graphics.clip_region(first);
            graphics.fill(Area::new(0.0, 0.0, 24.0, 24.0), 0xff00_0000 | updated);
            drop(graphics);
            DeleteObject(first);

            let color = crate::editor::chrome::colorref;
            assert_eq!(GetPixel(buffer.dc, 3, 3), color(updated));
            assert_eq!(GetPixel(buffer.dc, 19, 19), color(updated));
            assert_eq!(GetPixel(buffer.dc, 10, 10), color(original));
        }
    }

    #[test]
    fn annotations_composite_over_an_erased_base_without_flattening_transparency() {
        assert!(initialize());
        let original = RgbaImage::from_pixel(40, 40, Rgba([24, 66, 150, 255]));
        let mut document = Document::new(original.clone()).unwrap();
        document.erase(Area::new(3.0, 3.0, 30.0, 30.0)).unwrap();
        document.commit(vec![Annotation::new(
            Tool::Pen,
            [point(16.0, 16.0)],
            0xff7000,
            8,
        )]);
        let result = render(document.current()).unwrap();
        assert_eq!(*result.get_pixel(0, 0), Rgba([24, 66, 150, 255]));
        assert_eq!(*result.get_pixel(16, 16), Rgba([255, 112, 0, 255]));
        assert_eq!(result.get_pixel(27, 27)[3], 0);
        assert!(document.undo());
        assert_eq!(render(document.current()).unwrap().get_pixel(16, 16)[3], 0);
        assert!(document.undo());
        assert_eq!(render(document.current()).unwrap(), original);
    }

    #[test]
    fn raster_edits_and_export_keep_straight_alpha_and_invisible_rgb() {
        assert!(initialize());
        let original = RgbaImage::from_fn(20, 24, |x, y| {
            Rgba([127 + x as u8, y as u8, 13, [0, 1, 128, 255][x as usize % 4]])
        });
        let mut document = Document::new(original.clone()).unwrap();
        assert_eq!(render(document.current()).unwrap(), original);

        document.crop(Area::new(2.0, 3.0, 16.0, 18.0)).unwrap();
        document
            .transform(Transform::FlipHorizontal, &Default::default())
            .unwrap();
        let mut expected = image::imageops::flip_horizontal(
            &image::imageops::crop_imm(&original, 2, 3, 16, 18).to_image(),
        );
        document.erase(Area::new(2.0, 2.0, 3.0, 3.0)).unwrap();
        for x in 2..5 {
            for y in 2..5 {
                expected.put_pixel(x, y, Rgba([0; 4]));
            }
        }
        assert_eq!(render(document.current()).unwrap(), expected);

        document.commit(vec![Annotation::new(
            Tool::Pen,
            [point(8.0, 11.0)],
            0x914532,
            4,
        )]);
        let result = render(document.current()).unwrap();
        assert_eq!(*result.get_pixel(8, 11), Rgba([145, 69, 50, 255]));
        assert_eq!(
            image::imageops::crop_imm(&result, 0, 0, 16, 7).to_image(),
            image::imageops::crop_imm(&expected, 0, 0, 16, 7).to_image()
        );
        let region = Area::new(6.0, 10.0, 4.0, 5.0);
        assert_eq!(
            render_region(document.current(), region).unwrap(),
            image::imageops::crop_imm(&result, 6, 10, 4, 5).to_image()
        );

        while document.undo() {}
        assert_eq!(render(document.current()).unwrap(), original);
        while document.redo() {}
        assert_eq!(render(document.current()).unwrap(), result);
    }

    #[test]
    fn canvas_drawing_composites_native_raster_at_actual_size_and_fit_zoom() {
        assert!(initialize());
        let raster = Raster::from_rgba(RgbaImage::from_fn(24, 8, |x, _| match x / 8 {
            0 => Rgba([251, 63, 179, 0]),
            1 => Rgba([0, 0, 255, 128]),
            _ => Rgba([0, 255, 0, 255]),
        }))
        .unwrap();
        unsafe {
            let screen = GetDC(null_mut());
            assert!(!screen.is_null());
            let buffer = crate::editor::PaintBuffer::new(screen, (24, 8)).unwrap();
            ReleaseDC(null_mut(), screen);
            let canvas = Area::new(0.0, 0.0, 24.0, 8.0);
            let color = crate::editor::chrome::colorref;
            for zoom in [1.0, 0.5] {
                crate::editor::chrome::fill(buffer.dc, canvas, 0xff0000);
                let graphics = Graphics::from_dc(buffer.dc).unwrap();
                graphics.image(&raster, Area::new(0.0, 0.0, 24.0 * zoom, 8.0 * zoom), zoom);
                drop(graphics);
                let sample = |x| GetPixel(buffer.dc, (x as f32 * zoom) as i32, (4.0 * zoom) as i32);
                assert_eq!(sample(2), color(0xff0000));
                assert_eq!(sample(12), color(0x7f0080));
                assert_eq!(sample(20), color(0x00ff00));
            }
        }
    }
}
