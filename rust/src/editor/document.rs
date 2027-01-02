use std::collections::{HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;

use image::{RgbaImage, imageops};

use super::graphics::{Raster, text_size};
use super::{beautify, style::Style};

pub type Point = windows_sys::Win32::Graphics::GdiPlus::PointF;

pub fn point(x: f32, y: f32) -> Point {
    Point { X: x, Y: y }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Area {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn between(a: Point, b: Point) -> Self {
        Self::new(
            a.X.min(b.X),
            a.Y.min(b.Y),
            (a.X - b.X).abs(),
            (a.Y - b.Y).abs(),
        )
    }

    pub fn extents(points: &[Point]) -> Self {
        let mut left = points[0].X;
        let mut top = points[0].Y;
        let mut right = left;
        let mut bottom = top;
        for p in points {
            left = left.min(p.X);
            top = top.min(p.Y);
            right = right.max(p.X);
            bottom = bottom.max(p.Y);
        }
        Self::new(left, top, right - left, bottom - top)
    }

    pub fn right(self) -> f32 {
        self.x + self.width
    }
    pub fn bottom(self) -> f32 {
        self.y + self.height
    }
    pub fn top_left(self) -> Point {
        point(self.x, self.y)
    }
    pub fn bottom_right(self) -> Point {
        point(self.right(), self.bottom())
    }

    pub fn contains(self, p: Point) -> bool {
        p.X >= self.x && p.X <= self.right() && p.Y >= self.y && p.Y <= self.bottom()
    }

    pub fn encloses(self, other: Self) -> bool {
        self.contains(other.top_left()) && self.contains(other.bottom_right())
    }

    pub fn inflate(self, amount: f32) -> Self {
        Self::new(
            self.x - amount,
            self.y - amount,
            self.width + 2.0 * amount,
            self.height + 2.0 * amount,
        )
    }

    pub fn intersect(self, other: Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        Self::new(
            x,
            y,
            (self.right().min(other.right()) - x).max(0.0),
            (self.bottom().min(other.bottom()) - y).max(0.0),
        )
    }

    pub fn overlaps(self, other: Self) -> bool {
        self.x < other.right()
            && self.right() > other.x
            && self.y < other.bottom()
            && self.bottom() > other.y
    }

    pub fn round(self) -> Self {
        Self::new(
            self.x.round(),
            self.y.round(),
            self.right().round() - self.x.round(),
            self.bottom().round() - self.y.round(),
        )
    }

    pub fn union(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Self::new(
            x,
            y,
            self.right().max(other.right()) - x,
            self.bottom().max(other.bottom()) - y,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Crop,
    Erase,
    Pen,
    Highlight,
    Rectangle,
    Oval,
    Arrow,
    Text,
    Blur,
    Number,
}

pub const TOOLS: [Tool; 10] = [
    Tool::Select,
    Tool::Crop,
    Tool::Erase,
    Tool::Pen,
    Tool::Highlight,
    Tool::Rectangle,
    Tool::Oval,
    Tool::Arrow,
    Tool::Text,
    Tool::Blur,
];

impl Tool {
    pub fn region(self) -> bool {
        matches!(self, Self::Crop | Self::Erase | Self::Blur)
    }
    pub fn freehand(self) -> bool {
        matches!(self, Self::Pen | Self::Highlight)
    }
    pub fn draws(self) -> bool {
        matches!(
            self,
            Self::Pen | Self::Highlight | Self::Rectangle | Self::Oval | Self::Arrow
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transform {
    FlipHorizontal,
    FlipVertical,
    RotateLeft,
    RotateRight,
}

impl Transform {
    fn vector(self, p: Point) -> Point {
        match self {
            Self::FlipHorizontal => point(-p.X, p.Y),
            Self::FlipVertical => point(p.X, -p.Y),
            Self::RotateLeft => point(p.Y, -p.X),
            Self::RotateRight => point(-p.Y, p.X),
        }
    }

    fn pixels(self, image: &RgbaImage) -> RgbaImage {
        match self {
            Self::FlipHorizontal => imageops::flip_horizontal(image),
            Self::FlipVertical => imageops::flip_vertical(image),
            Self::RotateLeft => imageops::rotate270(image),
            Self::RotateRight => imageops::rotate90(image),
        }
    }
}

fn raster_error() -> String {
    "Không thể cấp phát bộ nhớ cho ảnh.".into()
}

pub fn stroke_width(tool: Tool, width: i32) -> f32 {
    match tool {
        Tool::Highlight => width as f32 * 4.0,
        Tool::Number => 20.0 + width as f32 * 3.0,
        _ => width as f32,
    }
}

pub fn arrow_head(first: Point, tip: Point, width: i32) -> [Point; 3] {
    let vector = point(tip.X - first.X, tip.Y - first.Y);
    let angle = vector.Y.atan2(vector.X);
    let spread = std::f32::consts::FRAC_PI_6;
    let radius = (width as f32 * 3.0 + 4.0).min(vector.X.hypot(vector.Y) / spread.cos());
    let wing = |a: f32| point(tip.X - radius * a.cos(), tip.Y - radius * a.sin());
    [tip, wing(angle - spread), wing(angle + spread)]
}

pub fn draw_bounds(tool: Tool, points: &[Point], width: i32) -> Area {
    let area = if tool == Tool::Arrow {
        let [tip, left, right] = arrow_head(points[0], points[1], width);
        Area::extents(&[points[0], tip, left, right])
    } else {
        Area::extents(points)
    };
    area.inflate(stroke_width(tool, width) / 2.0)
}

#[derive(Clone)]
pub struct Annotation {
    pub tool: Tool,
    pub points: Arc<[Point]>,
    pub color: u32,
    pub width: i32,
    pub text: Arc<str>,
    pub text_background: bool,
    pub text_x: Point,
    pub text_y: Point,
    text_size: (f32, f32),
    pub pixels: Option<Rc<Raster>>,
}

impl Annotation {
    pub fn new(tool: Tool, points: impl Into<Arc<[Point]>>, color: u32, width: i32) -> Self {
        Self {
            tool,
            points: points.into(),
            color,
            width,
            text: Arc::from(""),
            text_background: false,
            text_x: point(1.0, 0.0),
            text_y: point(0.0, 1.0),
            text_size: (0.0, 0.0),
            pixels: None,
        }
    }

    pub fn set_text(&mut self, value: &str) {
        self.text = Arc::from(value);
        self.text_size = text_size(value, self.width);
    }

    pub fn set_width(&mut self, value: i32) {
        self.width = value;
        if self.tool == Tool::Text {
            self.text_size = text_size(&self.text, value);
        }
    }

    pub fn move_by(&mut self, x: f32, y: f32) {
        self.points = self
            .points
            .iter()
            .map(|p| point(p.X + x, p.Y + y))
            .collect();
    }

    fn transform(
        &mut self,
        operation: Transform,
        center: Point,
        offset: Point,
    ) -> Result<(), String> {
        self.points = self
            .points
            .iter()
            .map(|p| {
                let p = operation.vector(point(p.X - center.X, p.Y - center.Y));
                point(p.X + center.X + offset.X, p.Y + center.Y + offset.Y)
            })
            .collect();
        self.text_x = operation.vector(self.text_x);
        self.text_y = operation.vector(self.text_y);
        if let Some(pixels) = &self.pixels {
            let transformed =
                Raster::from_bgra(operation.pixels(pixels.bgra())).ok_or_else(raster_error)?;
            self.pixels = Some(Rc::new(transformed));
        }
        Ok(())
    }

    pub fn local_text_bounds(&self) -> Area {
        let bounds = Area::new(0.0, 0.0, self.text_size.0, self.text_size.1);
        if self.text_background {
            bounds.inflate(4.0)
        } else {
            bounds
        }
    }

    pub fn bounds(&self) -> Area {
        if self.tool == Tool::Text {
            let bounds = self.local_text_bounds();
            let origin = self.points[0];
            let map = |x: f32, y: f32| {
                point(
                    origin.X + self.text_x.X * x + self.text_y.X * y,
                    origin.Y + self.text_x.Y * x + self.text_y.Y * y,
                )
            };
            return Area::extents(&[
                map(bounds.x, bounds.y),
                map(bounds.right(), bounds.y),
                map(bounds.x, bounds.bottom()),
                map(bounds.right(), bounds.bottom()),
            ]);
        }
        if self.pixels.is_some() {
            Area::extents(&self.points)
        } else {
            draw_bounds(self.tool, &self.points, self.width)
        }
    }

    pub fn hit(&self, p: Point, tolerance: f32) -> bool {
        if !self.bounds().inflate(tolerance).contains(p) {
            return false;
        }
        if self.tool == Tool::Text || self.pixels.is_some() {
            return true;
        }
        let radius = stroke_width(self.tool, self.width) / 2.0 + tolerance;
        if self.points.len() == 1 {
            return (self.points[0].X - p.X).hypot(self.points[0].Y - p.Y) <= radius;
        }
        let bounds = Area::between(self.points[0], self.points[1]);
        match self.tool {
            Tool::Rectangle => !bounds.inflate(-radius).contains(p),
            Tool::Oval => {
                let center = point(
                    bounds.x + bounds.width / 2.0,
                    bounds.y + bounds.height / 2.0,
                );
                let x = p.X - center.X;
                let y = p.Y - center.Y;
                let a = bounds.width / 2.0;
                let b = bounds.height / 2.0;
                let outer = (x / (a + radius)).hypot(y / (b + radius));
                let inner = (x / (a - radius).max(0.01)).hypot(y / (b - radius).max(0.01));
                outer <= 1.0 && (a <= radius || b <= radius || inner >= 1.0)
            }
            Tool::Arrow => {
                let [tip, left, right] = arrow_head(self.points[0], self.points[1], self.width);
                let cross =
                    |a: Point, b: Point| (p.X - a.X) * (b.Y - a.Y) - (p.Y - a.Y) * (b.X - a.X);
                let signs = [cross(tip, left), cross(left, right), cross(right, tip)];
                signs.iter().all(|s| *s >= 0.0)
                    || signs.iter().all(|s| *s <= 0.0)
                    || segment_hit(p, self.points[0], tip, radius)
            }
            _ => self
                .points
                .windows(2)
                .any(|s| segment_hit(p, s[0], s[1], radius)),
        }
    }
}

fn segment_hit(p: Point, a: Point, b: Point, radius: f32) -> bool {
    let x = b.X - a.X;
    let y = b.Y - a.Y;
    let t = (((p.X - a.X) * x + (p.Y - a.Y) * y) / (x * x + y * y).max(0.0001)).clamp(0.0, 1.0);
    (p.X - a.X - t * x).hypot(p.Y - a.Y - t * y) <= radius
}

// Never feed a decorated raster back into styling. Keep editable pixels and
// annotation coordinates in source space, even after changing aspect ratio.
pub(super) struct Presentation {
    pub style: Style,
    pub raster: Rc<Raster>,
    pub content: Area,
}

impl Presentation {
    fn build(base: &Raster, style: Style) -> Result<Rc<Self>, String> {
        let (w, h) = base.bgra().dimensions();
        let (x, y, cw, ch) = beautify::content_rect(w, h, &style)?;
        let output = beautify::apply(&base.rgba(), &style)?;
        Ok(Rc::new(Self {
            style,
            raster: Rc::new(Raster::from_rgba(output).ok_or_else(raster_error)?),
            content: Area::new(x as f32, y as f32, cw as f32, ch as f32),
        }))
    }
}

pub struct Snapshot {
    exported: bool,
    pub(super) presentation: Option<Rc<Presentation>>,
    pub base: Rc<Raster>,
    pub items: Vec<Annotation>,
}

impl Snapshot {
    pub(super) fn display_base(&self) -> &Rc<Raster> {
        self.presentation.as_ref().map_or(&self.base, |p| &p.raster)
    }

    pub(super) fn content(&self) -> Area {
        self.presentation
            .as_ref()
            .map_or_else(|| self.output_area(), |p| p.content)
    }

    pub(super) fn output_area(&self) -> Area {
        let (w, h) = self.display_base().bgra().dimensions();
        Area::new(0., 0., w as f32, h as f32)
    }

    pub(super) fn scale(&self) -> f32 {
        let (w, h) = self.base.bgra().dimensions();
        let content = self.content();
        if w > h {
            content.width / w as f32
        } else {
            content.height / h as f32
        }
    }

    pub(super) fn style(&self) -> Option<&Style> {
        self.presentation.as_ref().map(|p| &p.style)
    }
}

pub struct Document {
    history: VecDeque<Snapshot>,
    pub position: usize,
}

impl Document {
    pub fn new(image: RgbaImage) -> Result<Self, String> {
        let base = Raster::from_rgba(image).ok_or("Ảnh quá lớn để mở trong trình chỉnh sửa.")?;
        Ok(Self {
            history: VecDeque::from([Snapshot {
                exported: true,
                presentation: None,
                base: Rc::new(base),
                items: vec![],
            }]),
            position: 0,
        })
    }

    pub fn current(&self) -> &Snapshot {
        &self.history[self.position]
    }
    pub fn needs_export(&self) -> bool {
        !self.current().exported
    }

    pub fn set_exported(&mut self, exported: bool) {
        self.history[self.position].exported = exported;
    }

    pub fn len(&self) -> usize {
        self.history.len()
    }
    pub fn can_redo(&self) -> bool {
        self.position + 1 < self.len()
    }

    pub fn area(&self) -> Area {
        let image = self.current().base.bgra();
        Area::new(0.0, 0.0, image.width() as f32, image.height() as f32)
    }

    pub fn undo(&mut self) -> bool {
        if self.position == 0 {
            return false;
        }
        self.position -= 1;
        true
    }

    pub fn redo(&mut self) -> bool {
        if !self.can_redo() {
            return false;
        }
        self.position += 1;
        true
    }

    pub fn commit(&mut self, items: Vec<Annotation>) {
        self.push(Snapshot {
            exported: false,
            presentation: self.current().presentation.clone(),
            base: self.current().base.clone(),
            items,
        });
    }

    fn last_number(&self) -> usize {
        self.current()
            .items
            .iter()
            .rev()
            .find(|item| item.tool == Tool::Number)
            .and_then(|item| item.text.parse().ok())
            .unwrap_or(0)
    }

    pub fn add_number(&mut self, p: Point, color: u32, width: i32) {
        let mut item = Annotation::new(Tool::Number, [p], color, width);
        item.text = Arc::from((self.last_number() + 1).to_string());
        let mut items = self.current().items.clone();
        items.push(item);
        self.commit(items);
    }

    pub(super) fn set_style(&mut self, style: Option<Style>) -> Result<(), String> {
        if self.current().style() == style.as_ref() {
            return Ok(());
        }
        let base = self.current().base.clone();
        let presentation = style.map(|s| Presentation::build(&base, s)).transpose()?;
        self.push(Snapshot {
            exported: false,
            presentation,
            base,
            items: self.current().items.clone(),
        });
        Ok(())
    }

    fn replace_base(&mut self, base: Raster, items: Vec<Annotation>) -> Result<(), String> {
        let presentation = self
            .current()
            .style()
            .cloned()
            .map(|s| Presentation::build(&base, s))
            .transpose()?;
        self.push(Snapshot {
            exported: false,
            presentation,
            base: Rc::new(base),
            items,
        });
        Ok(())
    }

    fn push(&mut self, snapshot: Snapshot) {
        self.history.truncate(self.position + 1);
        self.history.push_back(snapshot);
        while self.history.len() > 2
            && (self.history.len() > 201 || self.bitmap_bytes() > 192 * 1024 * 1024)
        {
            self.history.remove(1);
        }
        self.position = self.history.len() - 1;
    }

    fn bitmap_bytes(&self) -> usize {
        let mut unique = HashSet::new();
        self.history
            .iter()
            .flat_map(|s| {
                [&s.base, s.display_base()]
                    .into_iter()
                    .chain(s.items.iter().filter_map(|a| a.pixels.as_ref()))
            })
            .filter(|pixels| unique.insert(Rc::as_ptr(pixels)))
            .map(|pixels| pixels.bgra().as_raw().capacity())
            .sum()
    }

    pub fn crop(&mut self, region: Area) -> Result<(), String> {
        let old = self.current();
        let image = imageops::crop_imm(
            old.base.bgra(),
            region.x as u32,
            region.y as u32,
            region.width as u32,
            region.height as u32,
        )
        .to_image();
        let base = Raster::from_bgra(image).ok_or_else(raster_error)?;
        let mut items = old.items.clone();
        for item in &mut items {
            item.move_by(-region.x, -region.y);
        }
        self.replace_base(base, items)
    }

    pub fn erase(&mut self, region: Area) -> Result<(), String> {
        let mut image = self.current().base.bgra().clone();
        let stride = image.width() as usize * 4;
        let columns = region.x as usize * 4..region.right() as usize * 4;
        for row in image
            .as_mut()
            .chunks_exact_mut(stride)
            .take(region.bottom() as usize)
            .skip(region.y as usize)
        {
            row[columns.clone()].fill(0);
        }
        let base = Raster::from_bgra(image).ok_or_else(raster_error)?;
        self.replace_base(base, self.current().items.clone())
    }

    pub fn transform(
        &mut self,
        operation: Transform,
        selected: &HashSet<usize>,
    ) -> Result<(), String> {
        let mut items = self.current().items.clone();
        if !selected.is_empty() {
            for &index in selected {
                let item = &mut items[index];
                let a = item.bounds();
                item.transform(
                    operation,
                    point(a.x + a.width / 2.0, a.y + a.height / 2.0),
                    point(0.0, 0.0),
                )?;
            }
            self.commit(items);
            return Ok(());
        }
        let area = self.area();
        let center = point(area.width / 2.0, area.height / 2.0);
        let offset = if matches!(operation, Transform::RotateLeft | Transform::RotateRight) {
            point(center.Y - center.X, center.X - center.Y)
        } else {
            point(0.0, 0.0)
        };
        for item in &mut items {
            item.transform(operation, center, offset)?;
        }
        let transformed = operation.pixels(self.current().base.bgra());
        let base = Raster::from_bgra(transformed).ok_or_else(raster_error)?;
        self.replace_base(base, items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn markers_follow_history_and_continue_after_styling() {
        assert!(super::super::graphics::initialize());
        let mut doc = Document::new(RgbaImage::new(128, 64)).unwrap();
        doc.add_number(point(30., 32.), 0x0088ff, 4);
        doc.add_number(point(76., 32.), 0x0088ff, 4);
        assert_eq!(&*doc.current().items[1].text, "2");
        assert!(doc.current().items[1].hit(point(90., 32.), 0.));
        assert!(!doc.current().items[1].hit(point(91., 47.), 0.));
        assert!(doc.undo());
        assert_eq!(doc.last_number(), 1);
        assert!(doc.redo());
        assert_eq!(doc.last_number(), 2);
        assert!(doc.undo());
        doc.add_number(point(95., 32.), 0xff0000, 4);
        assert!(!doc.can_redo());
        let rendered = super::super::graphics::render(doc.current()).unwrap();
        assert!(rendered.pixels().any(|p| p.0 == [255, 0, 0, 255]));
        assert!(rendered.pixels().any(|p| p.0 == [255, 255, 255, 255]));
        doc.set_style(Some(Style::default())).unwrap();
        assert!(doc.current().items.len() == 2 && doc.needs_export());
        doc.add_number(point(62., 32.), 0, 6);
        assert_eq!(&*doc.current().items[2].text, "3");
        assert!(doc.undo() && doc.undo());
        assert_eq!(doc.current().items.len(), 2);
    }

    #[test]
    fn changing_style_replaces_frame_and_preserves_source_after_edits() {
        assert!(super::super::graphics::initialize());
        let mut doc =
            Document::new(RgbaImage::from_pixel(240, 140, Rgba([120, 15, 30, 255]))).unwrap();
        let original = doc.current().base.clone();
        let first = Style {
            frame: 1,
            ..Style::default()
        };
        doc.set_style(Some(first.clone())).unwrap();
        doc.set_exported(true);
        doc.set_style(Some(first.clone())).unwrap();
        assert_eq!(doc.len(), 2);
        assert!(!doc.needs_export());
        doc.add_number(point(40., 42.), 0xff0000, 4);
        let second = Style {
            frame: 4,
            ratio: 4,
            padding: 19,
            ..Style::default()
        };
        doc.set_style(Some(second.clone())).unwrap();
        let content = doc.current().content();
        let output = super::super::graphics::render(doc.current()).unwrap();
        assert_eq!(output.width() * 16, output.height() * 9);
        assert_eq!(
            output.dimensions(),
            beautify::apply(&original.rgba(), &second)
                .unwrap()
                .dimensions()
        );
        assert_eq!(
            output
                .get_pixel(content.x as u32 + 30, content.y as u32 + 42)
                .0,
            [255, 0, 0, 255]
        );
        assert!(Rc::ptr_eq(&original, &doc.current().base));
        assert!(doc.undo());
        assert_eq!(doc.current().style(), Some(&first));
        assert!(doc.redo());
        doc.crop(Area::new(10., 10., 180., 110.)).unwrap();
        assert_eq!(doc.current().style(), Some(&second));
        doc.set_style(None).unwrap();
        assert_eq!(doc.current().display_base().bgra().dimensions(), (180, 110));
        assert_eq!(doc.current().items[0].points[0].X, 30.);
        assert_eq!(doc.last_number(), 1);
    }

    #[test]
    fn export_status_follows_history_not_just_position() {
        assert!(super::super::graphics::initialize());
        let mut doc = Document::new(RgbaImage::new(16, 16)).unwrap();
        assert!(!doc.needs_export());
        doc.set_exported(false);
        doc.erase(Area::new(0., 0., 4., 4.)).unwrap();
        assert!(doc.needs_export());
        doc.set_exported(true);
        assert!(doc.undo() && doc.needs_export());
        assert!(doc.redo() && !doc.needs_export());
        assert!(doc.undo());
        doc.commit(vec![]);
        assert!(doc.needs_export() && !doc.can_redo());
    }

    #[test]
    fn history_shares_the_base_and_preserves_the_original_after_trimming() {
        assert!(super::super::graphics::initialize());
        let mut document = Document::new(RgbaImage::new(16, 16)).unwrap();
        let original = document.current().base.clone();
        for step in 0..220 {
            document.commit(vec![Annotation::new(
                Tool::Pen,
                [point(step as f32, 4.0)],
                0,
                4,
            )]);
            assert!(Rc::ptr_eq(&document.current().base, &original));
        }
        assert_eq!(document.position, 200);
        assert_eq!(document.len(), 201);
        while document.undo() {}
        assert!(document.current().items.is_empty());
        assert!(Rc::ptr_eq(&document.current().base, &original));
        assert!(document.redo());
        document.commit(Vec::new());
        assert!(!document.redo());
        assert_eq!(document.len(), 3);
    }

    #[test]
    fn crop_erase_and_rotation_keep_annotations_editable_and_undoable() {
        assert!(super::super::graphics::initialize());
        let base = RgbaImage::from_fn(8, 6, |x, y| Rgba([x as u8, y as u8, 120, 255]));
        let mut document = Document::new(base).unwrap();
        document.commit(vec![Annotation::new(
            Tool::Rectangle,
            [point(2.0, 2.0), point(5.0, 3.0)],
            0,
            2,
        )]);
        document.crop(Area::new(1.0, 1.0, 5.0, 4.0)).unwrap();
        document.erase(Area::new(0.0, 0.0, 1.0, 1.0)).unwrap();
        document
            .transform(Transform::RotateRight, &HashSet::new())
            .unwrap();

        let actual = document.current();
        assert_eq!(actual.base.bgra().dimensions(), (4, 5));
        assert_eq!(*actual.base.bgra().get_pixel(3, 0), Rgba([0; 4]));
        assert_eq!(*actual.base.bgra().get_pixel(2, 0), Rgba([120, 2, 1, 255]));
        let rectangle = &actual.items[0];
        assert_eq!(rectangle.tool, Tool::Rectangle);
        assert_eq!((rectangle.points[0].X, rectangle.points[0].Y), (3.0, 1.0));
        assert_eq!((rectangle.points[1].X, rectangle.points[1].Y), (2.0, 4.0));
        assert!(rectangle.hit(point(3.0, 2.0), 0.0));
        assert!(document.undo());
        let unrotated = document.current();
        assert_eq!(unrotated.base.bgra().dimensions(), (5, 4));
        assert_eq!(
            (
                unrotated.items[0].points[0].X,
                unrotated.items[0].points[0].Y
            ),
            (1.0, 1.0)
        );
    }
}
