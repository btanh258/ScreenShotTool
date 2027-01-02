mod beautify;
mod canvas;
mod chrome;
mod color_dialog;
mod color_model;
mod color_spectrum;
mod document;
mod files;
mod graphics;
mod screen_picker;
mod style;
mod style_dialog;

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use image::{RgbaImage, imageops};
use serde_json::json;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, EM_LIMITTEXT, EM_SETSEL, WM_MOUSELEAVE};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use canvas::{BaseLayout, CanvasBase};
use chrome::{Action, Chrome, CopyFeedback, SWATCHES, Theme, colorref, wide};
use document::{Annotation, Area, Document, Point, TOOLS, Tool, draw_bounds, point, stroke_width};
pub(crate) use graphics::initialize as initialize_gdiplus;
use graphics::{Graphics, Raster};

const CLASS: *const u16 = w!("ScreenShotToolRustEditor");
const WM_FLUSH_WIDTH: u32 = WM_APP + 106;
const WM_SYNC: u32 = WM_APP + 100;
const WM_EDITOR_KEY: u32 = WM_APP + 101;
const WM_EDIT_FINISH: u32 = WM_APP + 102;
const WM_WIDTH_SLIDER: u32 = WM_APP + 103;
const WM_SCROLL_TO: u32 = WM_APP + 105;
const WM_WIDTH_FINISH: u32 = WM_APP + 104;
const EDIT_FIELD: usize = 2100;
const COPY_TIMER: usize = 4;
const WIDTH_TIMER: usize = 3;
const STATUS_TIMER: usize = 1;
const SEASON_TIMER: usize = 2;
pub(crate) fn sync_preferences() {
    WINDOWS.with(|windows| {
        for &window in windows.borrow().iter() {
            unsafe {
                PostMessageW(window, WM_SYNC, 0, 0);
            }
        }
    });
}

thread_local! { static WINDOWS: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) }; }

pub(crate) fn show_from_tray() -> Result<(), String> {
    // Drop the list borrow before ShowWindow re-enters WM_ACTIVATE.
    let Some(hwnd) = WINDOWS.with_borrow(|list| list.last().copied()) else {
        // Opening the editor must never reveal the clipboard or capture history.
        return open_document(Source::Blank);
    };
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        let popup = GetLastActivePopup(hwnd);
        let target = if IsWindowEnabled(hwnd) == 0 && IsWindowVisible(popup) != 0 {
            popup
        } else {
            hwnd
        };
        SetForegroundWindow(target);
    }
    Ok(())
}

pub fn open_named(image: RgbaImage, name: Option<PathBuf>) -> Result<(), String> {
    open_document(Source::Image(image, name))
}

pub(crate) fn rescue_capture(image: RgbaImage, suggested: PathBuf) -> Result<(), String> {
    open_document(Source::Recovery(image, suggested))
}

// The tray can exit before individual editors receive WM_DESTROY.
pub(crate) fn flush_preferences() {
    let windows = WINDOWS.with(|list| list.borrow().clone());
    for hwnd in windows {
        unsafe {
            SendMessageW(hwnd, WM_FLUSH_WIDTH, 0, 0);
        }
    }
}

enum Source {
    Image(RgbaImage, Option<PathBuf>),
    Blank,
    Recovery(RgbaImage, PathBuf),
}

fn blank_color(theme: Theme) -> u32 {
    if theme.high_contrast {
        theme.window
    } else if theme.dark {
        theme.panel
    } else {
        0xffffff
    }
}

fn blank_canvas(theme: Theme) -> RgbaImage {
    let [_, r, g, b] = blank_color(theme).to_be_bytes();
    RgbaImage::from_pixel(1280, 720, image::Rgba([r, g, b, 255]))
}

fn open_document(source: Source) -> Result<(), String> {
    if !graphics::initialize() || !register() {
        return Err("Không thể khởi tạo trình chỉnh sửa ảnh.".into());
    }
    let recovery = matches!(source, Source::Recovery(..));
    let state = State::new(source)?;
    let title = wide(&state.window_title());
    let mut state = Some(state);
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            CLASS,
            title.as_ptr(),
            WS_POPUP
                | WS_THICKFRAME
                | WS_SYSMENU
                | WS_MINIMIZEBOX
                | WS_MAXIMIZEBOX
                | WS_CLIPCHILDREN,
            ((GetSystemMetrics(SM_CXSCREEN) - 1180) / 2).max(0),
            ((GetSystemMetrics(SM_CYSCREEN) - 740) / 2).max(0),
            1180,
            740,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            (&mut state as *mut Option<State>).cast(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        ShowWindow(hwnd, SW_MAXIMIZE);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        UpdateWindow(hwnd);
        if recovery {
            crate::tray::message(
                hwnd,
                "Ảnh chưa được lưu",
                "Không thể sao chép hoặc lưu ảnh vào lịch sử. Nhấn Ctrl+S để lưu ảnh này.",
            );
        }
    }
    Ok(())
}

fn register() -> bool {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    *REGISTERED.get_or_init(|| unsafe {
        let instance = GetModuleHandleW(null());
        let icon = LoadIconW(instance, std::ptr::without_provenance(1));
        RegisterClassW(&WNDCLASSW {
            hInstance: instance,
            lpszClassName: CLASS,
            lpfnWndProc: Some(window_proc),
            style: CS_DBLCLKS,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        }) != 0
    })
}

struct TextDraft {
    hwnd: HWND,
    font: HFONT,
    brush: HBRUSH,
    value: Annotation,
    index: Option<usize>,
}

impl Drop for TextDraft {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            DeleteObject(self.font);
            DeleteObject(self.brush);
        }
    }
}

impl TextDraft {
    fn update_background(&mut self) {
        unsafe {
            DeleteObject(self.brush);
            self.brush = if self.value.text_background {
                CreateSolidBrush(colorref(self.value.color))
            } else {
                null_mut()
            };
            InvalidateRect(self.hwnd, null(), 1);
        }
    }
}

#[derive(Clone, Copy)]
enum DragMode {
    Draw,
    Region,
    Move,
    Marquee,
    Pan,
}

struct Drag {
    kind: DragMode,
    start: Point,
    end: Point,
    points: Vec<Point>,
    axis: Option<bool>,
    original_scroll: Point,
}

pub(crate) struct PaintBuffer {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    size: (i32, i32),
}

impl PaintBuffer {
    pub(crate) fn control<T>(
        slot: &RefCell<Option<Self>>,
        item: &DRAWITEMSTRUCT,
        paint: impl FnOnce(&DRAWITEMSTRUCT) -> T,
    ) -> T {
        let r = item.rcItem;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let Ok(mut buffer) = slot.try_borrow_mut() else {
            return paint(item);
        };
        if buffer.as_ref().is_none_or(|b| b.size.0 < w || b.size.1 < h) {
            let size = buffer
                .as_ref()
                .map_or((w, h), |b| (w.max(b.size.0), h.max(b.size.1)));
            *buffer = PaintBuffer::new(item.hDC, size);
        }
        if let Some(b) = buffer.as_ref() {
            let mut copy = *item;
            copy.hDC = b.dc;
            // Menu rows are offset in the destination DC. Paint only the
            // current row in local coordinates, then present it in one blit.
            copy.rcItem = RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            unsafe {
                let saved = SaveDC(b.dc);
                IntersectClipRect(b.dc, 0, 0, w, h);
                let result = paint(&copy);
                RestoreDC(b.dc, saved);
                BitBlt(item.hDC, r.left, r.top, w, h, b.dc, 0, 0, SRCCOPY);
                result
            }
        } else {
            paint(item)
        }
    }

    fn new(target: HDC, size: (i32, i32)) -> Option<Self> {
        if size.0 <= 0 || size.1 <= 0 {
            return None;
        }
        unsafe {
            let dc = CreateCompatibleDC(target);
            if dc.is_null() {
                return None;
            }
            let bitmap = CreateCompatibleBitmap(target, size.0, size.1);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            if previous.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                previous,
                size,
            })
        }
    }
}

impl Drop for PaintBuffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WheelTarget {
    Swatch,
    Rail,
    Panel,
    Zoom,
    Pan,
    Width,
}

struct State {
    hwnd: HWND,
    chrome: Option<Chrome>,
    theme: Theme,
    draw_brush: HBRUSH,
    paint_buffer: Option<PaintBuffer>,
    canvas_base: RefCell<CanvasBase>,
    doc: Document,
    blank: bool,
    filename: Option<PathBuf>,
    tool: Tool,
    selected: HashSet<usize>,
    drag: Option<Drag>,
    crop: Option<Area>,
    text: Option<TextDraft>,
    text_preview_size: Cell<Option<(i32, f32, f32)>>,
    cursor: Option<Point>,
    cursor_screen: Option<Point>,
    view: Area,
    origin: Point,
    scroll: Point,
    zoom: f32,
    fit: bool,
    inspector: bool,
    drawer: bool,
    color: u32,
    width: i32,
    text_background: bool,
    status: String,
    keys: [Option<crate::tray::Shortcut>; 4],
    slider_start: Option<i32>,
    pending_width: Option<i32>,
    wheel_delta: i32,
    wheel_target: WheelTarget,
    button_buffer: RefCell<Option<PaintBuffer>>,
}

impl Drop for State {
    fn drop(&mut self) {
        self.text.take();
        unsafe {
            DeleteObject(self.draw_brush);
        }
    }
}

impl State {
    fn new(source: Source) -> Result<Self, String> {
        let config = crate::settings::load();
        let theme = Theme::from_config(&config);
        let blank = matches!(source, Source::Blank);
        let (image, filename, exported) = match source {
            Source::Image(image, name) => (image, name, true),
            Source::Blank => (blank_canvas(theme), None, true),
            Source::Recovery(image, suggested) => (image, Some(suggested), false),
        };
        if image.width() == 0 || image.height() == 0 {
            return Err("Ảnh trống.".into());
        }
        let mut doc = Document::new(image)?;
        doc.set_exported(exported);
        let mut state = Self {
            hwnd: null_mut(),
            chrome: None,
            theme,
            draw_brush: unsafe { CreateSolidBrush(colorref(theme.input)) },
            paint_buffer: None,
            canvas_base: RefCell::default(),
            doc,
            blank,
            filename,
            tool: Tool::Select,
            selected: HashSet::new(),
            drag: None,
            crop: None,
            text: None,
            text_preview_size: Cell::new(None),
            cursor: None,
            cursor_screen: None,
            view: Area::default(),
            origin: point(0.0, 0.0),
            scroll: point(0.0, 0.0),
            zoom: 1.0,
            fit: true,
            inspector: true,
            drawer: false,
            color: 0xff0000,
            width: 4,
            text_background: false,
            status: String::new(),
            keys: [None, None, None, None],
            slider_start: None,
            pending_width: None,
            wheel_delta: 0,
            wheel_target: WheelTarget::Width,
            button_buffer: RefCell::new(None),
        };
        state.preferences(&config);
        Ok(state)
    }

    fn load_preferences(&mut self) {
        self.preferences(&crate::settings::load());
    }
    fn preferences(&mut self, settings: &serde_json::Value) {
        let previous = (self.color, self.width);
        if let Some(value) = settings["color"].as_str().and_then(color_model::parse_hex) {
            self.color = value;
        }
        let width = settings["width"]
            .as_i64()
            .or_else(|| settings["width"].as_str()?.parse().ok())
            .unwrap_or(4);
        if self.pending_width.is_none() && self.slider_start.is_none() {
            let next = width.clamp(1, 50) as i32;
            if self.width != next && !self.hwnd.is_null() {
                self.dirty_width();
            }
            self.width = next;
        }
        for (index, (name, default)) in [
            ("undo", "Ctrl+Z"),
            ("redo", "Ctrl+Y"),
            ("delete", "Delete"),
            ("edit_text", "Double-click"),
        ]
        .into_iter()
        .enumerate()
        {
            let value = settings["editor_hotkeys"][name].as_str().unwrap_or(default);
            self.keys[index] = crate::tray::Shortcut::parse(value, index < 2, index == 3)
                .or_else(|| crate::tray::Shortcut::parse(default, index < 2, index == 3));
        }
        if !self.hwnd.is_null() {
            let theme = Theme::from_config(settings);
            if theme != self.theme {
                self.set_theme(theme);
                self.refresh_controls();
            } else if self.color != previous.0 {
                self.refresh_controls();
            } else if self.width != previous.1 {
                self.dirty_width();
                self.refresh_width();
            }
        }
    }

    fn set_theme(&mut self, theme: Theme) {
        let previous = self.theme;
        // The blank sheet is real image data, including when copied or saved.
        // Only an untouched sheet may follow the palette. Never recolor
        // imported pixels, annotations, saved files or undo/redo history.
        if self.can_paste() && blank_color(previous) != blank_color(theme) {
            match Document::new(blank_canvas(theme)) {
                Ok(doc) => self.doc = doc,
                Err(error) => self.feedback(error),
            }
        }
        self.theme = theme;
        self.theme.apply(self.hwnd);
        if (previous.scene != self.theme.scene
            || previous.high_contrast != self.theme.high_contrast)
            && let Some(chrome) = &self.chrome
        {
            chrome.theme_scrollbars(self.theme);
        }
        unsafe {
            DeleteObject(self.draw_brush);
            self.draw_brush = CreateSolidBrush(colorref(self.theme.input));
            if let Some(chrome) = &self.chrome {
                InvalidateRect(chrome.width_input, null(), 1);
            }
        }
        self.invalidate();
    }

    fn scale(&self) -> f32 {
        self.chrome.as_ref().map_or(1.0, |chrome| chrome.scale)
    }

    fn window_title(&self) -> String {
        self.filename
            .as_ref()
            .and_then(|path| path.file_name())
            .map_or_else(
                || "ScreenShotTool".into(),
                |name| format!("{}  ·  ScreenShotTool", name.to_string_lossy()),
            )
    }

    fn layout(&mut self) {
        let mut rect = RECT::default();
        unsafe {
            GetClientRect(self.hwnd, &mut rect);
        }
        if let Some(chrome) = &mut self.chrome {
            chrome.configure(
                rect.right as f32,
                rect.bottom as f32,
                self.inspector,
                self.drawer,
            );
        }
        self.layout_canvas();
        self.position_text();
        self.invalidate();
    }

    fn layout_canvas(&mut self) {
        let Some(chrome) = &self.chrome else { return };
        let mut view = chrome.layout.stage.inflate(-16.0 * chrome.scale);
        view.width = view.width.max(1.0);
        view.height = view.height.max(1.0);
        let snapshot = self.doc.current();
        let area = snapshot.output_area();
        let content = snapshot.content();
        let scale = snapshot.scale();
        if self.fit {
            self.zoom = scale
                * (view.width / area.width)
                    .min(view.height / area.height)
                    .clamp(0.001, 1.0);
        }
        let output_zoom = self.zoom / scale;
        let width = (area.width * output_zoom).round();
        let height = (area.height * output_zoom).round();
        let strip = 15.0 * chrome.scale;
        let h = width > view.width || (height > view.height && width > view.width - strip);
        let v = height > view.height || (h && height > view.height - strip);
        if h {
            view.height = (view.height - strip).max(1.0);
        }
        if v {
            view.width = (view.width - strip).max(1.0);
        }
        self.view = view;
        self.scroll.X = self.scroll.X.clamp(0.0, (width - view.width).max(0.0));
        self.scroll.Y = self.scroll.Y.clamp(0.0, (height - view.height).max(0.0));
        self.origin = point(
            (view.x + (view.width - width).max(0.0) / 2.0 - self.scroll.X).round()
                + content.x * output_zoom,
            (view.y + (view.height - height).max(0.0) / 2.0 - self.scroll.Y).round()
                + content.y * output_zoom,
        );
        let show_scroll = !chrome.layout.drawer;
        chrome::place(
            chrome.horizontal,
            (h && show_scroll).then_some(Area::new(view.x, view.bottom() + 2.0, view.width, strip)),
        );
        chrome::place(
            chrome.vertical,
            (v && show_scroll).then_some(Area::new(view.right() + 2.0, view.y, strip, view.height)),
        );
        if h {
            chrome::scroll_info(
                chrome.horizontal,
                width as i32,
                view.width as i32,
                self.scroll.X as i32,
            );
        }
        if v {
            chrome::scroll_info(
                chrome.vertical,
                height as i32,
                view.height as i32,
                self.scroll.Y as i32,
            );
        }
        self.cursor = self
            .cursor_screen
            .and_then(|screen| self.point_on_image(screen));
    }

    fn to_image(&self, p: Point) -> Point {
        point(
            (p.X - self.origin.X) / self.zoom,
            (p.Y - self.origin.Y) / self.zoom,
        )
    }

    fn point_on_image(&self, screen: Point) -> Option<Point> {
        let image = self.to_image(screen);
        let area = self.doc.area();
        let covered = self
            .chrome
            .as_ref()
            .is_some_and(|chrome| chrome.layout.dock.is_some_and(|dock| dock.contains(screen)));
        (!covered
            && self.view.contains(screen)
            && area.contains(image)
            && image.X < area.right()
            && image.Y < area.bottom())
        .then_some(image)
    }

    fn set_zoom(&mut self, zoom: f32, anchor: Point) {
        let previous = self.to_image(anchor);
        self.fit = false;
        self.zoom = zoom.clamp(0.001, 16.0);
        self.layout_canvas();
        let mapped = self.to_image(anchor);
        self.scroll.X += (previous.X - mapped.X) * self.zoom;
        self.scroll.Y += (previous.Y - mapped.Y) * self.zoom;
        self.layout();
    }

    fn fit(&mut self) {
        self.fit = true;
        self.scroll = point(0.0, 0.0);
        self.layout();
    }

    fn invalidate(&self) {
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    fn finish_copy(&mut self, result: Result<(), String>) {
        let feedback = match result {
            Ok(()) => {
                self.doc.set_exported(true);
                self.feedback("Đã sao chép ảnh".into());
                CopyFeedback::Copied
            }
            Err(error) => {
                self.feedback(format!("Không sao chép được ảnh · {error}"));
                CopyFeedback::Retry
            }
        };
        // Reusing the timer id restarts the interval on consecutive copies.
        if let Some(chrome) = &mut self.chrome {
            let started = unsafe { SetTimer(self.hwnd, COPY_TIMER, 2000, None) };
            chrome.set_copy_feedback(if started != 0 {
                feedback
            } else {
                CopyFeedback::Idle
            });
        }
    }

    fn reset_copy(&mut self) {
        unsafe {
            KillTimer(self.hwnd, COPY_TIMER);
        }
        if let Some(chrome) = &mut self.chrome {
            chrome.set_copy_feedback(CopyFeedback::Idle);
        }
    }

    fn invalidate_status(&self) {
        if let Some(chrome) = &self.chrome {
            self.invalidate_area(chrome.layout.status);
        }
    }

    fn feedback(&mut self, message: String) {
        self.status = message;
        unsafe {
            SetTimer(self.hwnd, STATUS_TIMER, 2600, None);
        }
        self.invalidate_status();
    }

    fn invalidate_area(&self, area: Area) {
        if area.width > 0.0 && area.height > 0.0 {
            unsafe {
                InvalidateRect(self.hwnd, &chrome::box_rect(area.inflate(1.0)), 0);
            }
        }
    }

    fn invalidate_coordinates(&self) {
        if let Some(chrome) = &self.chrome {
            let mut area = chrome.layout.status;
            area.width = 274.0 * chrome.scale;
            area.x = chrome.layout.status.right() - area.width;
            // The coordinate text is clipped to this strip. Inflating the
            // damage by one pixel would wake up the canvas and both panels.
            unsafe { InvalidateRect(self.hwnd, &chrome::box_rect(area), 0) };
        }
    }

    fn image_to_screen(&self, area: Area) -> Area {
        Area::new(
            self.origin.X + area.x * self.zoom,
            self.origin.Y + area.y * self.zoom,
            area.width * self.zoom,
            area.height * self.zoom,
        )
    }

    fn overlay_bounds(&self) -> Option<Area> {
        let scale = self.scale();
        let map = |area| self.image_to_screen(area);
        let area = if let Some(drag) = &self.drag {
            match drag.kind {
                DragMode::Pan => self.view,
                DragMode::Move => {
                    let delta = point(drag.end.X - drag.start.X, drag.end.Y - drag.start.Y);
                    let bounds = self
                        .selected
                        .iter()
                        .map(|&index| self.doc.current().items[index].bounds())
                        .reduce(Area::union)?;
                    map(Area::new(
                        bounds.x + delta.X,
                        bounds.y + delta.Y,
                        bounds.width,
                        bounds.height,
                    ))
                    .inflate(6.0 * scale)
                }
                DragMode::Marquee | DragMode::Region => {
                    map(Area::between(drag.start, drag.end)).inflate(3.0 * scale)
                }
                DragMode::Draw if self.tool.freehand() => {
                    let tail = &drag.points[drag.points.len().saturating_sub(2)..];
                    if tail.is_empty() {
                        return None;
                    }
                    let width = stroke_width(self.tool, self.width);
                    map(Area::extents(tail).inflate(width)).inflate(3.0 * scale)
                }
                DragMode::Draw => map(draw_bounds(self.tool, &[drag.start, drag.end], self.width))
                    .inflate(3.0 * scale),
            }
        } else if let Some(edit) = &self.text {
            self.text_outline(&edit.value).inflate(4.0 * scale)
        } else if self.crop.is_none() {
            let (area, _) = self.cursor_preview(self.cursor?)?;
            area.inflate(4.0 * scale)
        } else {
            return None;
        };
        Some(area.intersect(self.view.inflate(scale)))
    }

    fn placeholder_size(&self, width: i32) -> (f32, f32) {
        if let Some((cached_width, w, h)) = self.text_preview_size.get()
            && cached_width == width
        {
            return (w, h);
        }
        let (w, h) = graphics::text_size("Aa", width);
        self.text_preview_size.set(Some((width, w, h)));
        (w, h)
    }

    fn text_outline(&self, item: &Annotation) -> Area {
        if item.text.trim().is_empty() {
            let (w, h) = self.placeholder_size(item.width);
            let p = item.points[0];
            let padding = if item.text_background { 4.0 } else { 0.0 };
            self.image_to_screen(Area::new(p.X, p.Y, w, h).inflate(padding))
        } else {
            self.image_to_screen(item.bounds())
        }
    }

    fn cursor_preview(&self, p: Point) -> Option<(Area, bool)> {
        let s = self.scale();
        if self.tool.draws() || self.tool == Tool::Number {
            let width = stroke_width(self.tool, self.width);
            let p = self.image_to_screen(Area::new(p.X, p.Y, 0.0, 0.0));
            let radius = (width * self.zoom / 2.0).max(s);
            Some((p.inflate(radius), true))
        } else if self.tool == Tool::Text {
            let (w, h) = self.placeholder_size(self.width);
            let padding = if self.text_background { 4.0 } else { 0.0 };
            Some((
                self.image_to_screen(Area::new(p.X, p.Y, w, h).inflate(padding)),
                false,
            ))
        } else {
            None
        }
    }

    fn save_preference(&mut self, key: &str, value: serde_json::Value) {
        match crate::settings::set(key, value) {
            Ok(()) => WINDOWS.with(|windows| {
                for &window in windows.borrow().iter() {
                    if window != self.hwnd {
                        unsafe {
                            PostMessageW(window, WM_SYNC, 0, 0);
                        }
                    }
                }
            }),
            Err(error) => self.feedback(format!("Không lưu được tùy chọn · {error}")),
        }
    }

    fn refresh_controls(&self) {
        if let Some(chrome) = &self.chrome {
            chrome.refresh(
                self.doc.position > 0,
                self.doc.can_redo(),
                self.width,
                self.color,
                self.current_background(),
            );
        }
        self.invalidate();
    }

    fn current_background(&self) -> bool {
        if let Some(edit) = &self.text {
            return edit.value.text_background;
        }
        self.selected
            .iter()
            .copied()
            .filter(|&i| self.doc.current().items[i].tool == Tool::Text)
            .min()
            .map_or(self.text_background, |i| {
                self.doc.current().items[i].text_background
            })
    }

    fn update_selected(&mut self, mut change: impl FnMut(&mut Annotation)) {
        if self.selected.is_empty() {
            return;
        }
        let mut items = self.doc.current().items.clone();
        for &index in &self.selected {
            change(&mut items[index]);
        }
        self.doc.commit(items);
    }

    fn flush_width(&mut self) {
        if let Some(width) = self.pending_width.take() {
            unsafe {
                KillTimer(self.hwnd, WIDTH_TIMER);
            }
            self.save_preference("width", json!(width));
        }
    }

    fn refresh_width(&self) {
        if let Some(c) = &self.chrome {
            c.refresh_width(self.width, self.doc.position > 0, self.doc.can_redo());
        }
    }

    fn dirty_width(&self) {
        if self.drag.is_some() {
            self.invalidate_area(self.view);
            return;
        }
        if let Some(area) = self.overlay_bounds() {
            self.invalidate_area(area);
        }
        if let Some(bounds) = self
            .selected
            .iter()
            .map(|&i| self.doc.current().items[i].bounds())
            .reduce(Area::union)
        {
            self.invalidate_area(
                self.image_to_screen(bounds)
                    .inflate(7. * self.scale())
                    .intersect(self.view),
            );
        }
    }

    fn change_width(&mut self, width: i32) {
        let width = width.clamp(1, 50);
        if self.width == width {
            self.refresh_width();
            return;
        }
        self.dirty_width();
        self.width = width;
        if let Some(edit) = &mut self.text {
            edit.value.set_width(width);
            self.position_text();
        } else {
            self.update_selected(|item| item.set_width(width));
        }
        self.pending_width = Some(width);
        if unsafe { SetTimer(self.hwnd, WIDTH_TIMER, 240, None) } == 0 {
            self.flush_width();
        }
        self.refresh_width();
        self.dirty_width();
        if !self.selected.is_empty()
            && let Some(c) = &self.chrome
            && let Some(d) = c.layout.dock
        {
            self.invalidate_area(c.history_rect.intersect(d));
        }
    }

    fn change_color(&mut self, color: u32) {
        self.color = color;
        if let Some(edit) = &mut self.text {
            edit.value.color = color;
            edit.update_background();
        } else {
            self.update_selected(|item| item.color = color);
        }
        self.save_preference("color", json!(format!("#{color:06x}")));
        self.refresh_controls();
    }

    fn toggle_background(&mut self) {
        let on = !self.current_background();
        self.text_background = on;
        if let Some(edit) = &mut self.text {
            edit.value.text_background = on;
            edit.update_background();
            self.position_text();
        } else if self
            .selected
            .iter()
            .any(|&i| self.doc.current().items[i].tool == Tool::Text)
        {
            self.update_selected(|item| {
                if item.tool == Tool::Text {
                    item.text_background = on
                }
            });
        }
        self.refresh_controls();
    }

    fn append(&mut self, item: Annotation) {
        let mut items = self.doc.current().items.clone();
        items.push(item);
        self.doc.commit(items);
    }

    fn remove_selected(&mut self) {
        if !self.selected.is_empty() {
            let items = self
                .doc
                .current()
                .items
                .iter()
                .enumerate()
                .filter(|(i, _)| !self.selected.contains(i))
                .map(|(_, item)| item.clone())
                .collect();
            self.doc.commit(items);
            self.selected.clear();
        }
    }
    fn clear_selection(&mut self) {
        self.drag = None;
        self.crop = None;
        self.selected.clear();
        if unsafe { GetCapture() } == self.hwnd {
            unsafe {
                ReleaseCapture();
            }
        }
    }

    fn find_item(&self, point: Point) -> Option<usize> {
        let tolerance = 5.0 * self.scale() / self.zoom;
        self.doc
            .current()
            .items
            .iter()
            .rposition(|a| a.hit(point, tolerance))
    }

    fn begin_text(&mut self, position: Point, index: Option<usize>) {
        let mut item = index.map_or_else(
            || Annotation::new(Tool::Text, [position], self.color, self.width),
            |i| self.doc.current().items[i].clone(),
        );
        if index.is_none() {
            item.text_background = self.text_background;
        }
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                w!("EDIT"),
                wide(&item.text).as_ptr(),
                WS_CHILD | WS_BORDER | WS_TABSTOP | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32,
                0,
                0,
                0,
                0,
                self.hwnd,
                EDIT_FIELD as HMENU,
                GetModuleHandleW(null()),
                null(),
            );
            if hwnd.is_null() {
                return;
            }
            SetWindowSubclass(hwnd, Some(child_proc), 1, 0);
            SendMessageW(hwnd, EM_LIMITTEXT, 16384, 0);
            let mut draft = TextDraft {
                hwnd,
                font: null_mut(),
                brush: null_mut(),
                value: item,
                index,
            };
            draft.update_background();
            self.text = Some(draft);
            self.position_text();
            SetFocus(hwnd);
            SendMessageW(hwnd, EM_SETSEL, 0, -1);
        }
        self.refresh_controls();
    }

    fn position_text(&mut self) {
        let scale = self.scale();
        let Some(outline) = self
            .text
            .as_ref()
            .map(|edit| self.text_outline(&edit.value))
        else {
            return;
        };
        let Some(edit) = &mut self.text else { return };
        let font = chrome::font(
            (edit.value.width as f32 * 4.0 * self.zoom).clamp(12.0 * scale, 200.0 * scale) as i32,
            FW_NORMAL,
            w!("Segoe UI"),
        );
        let pixel = edit.value.points[0];
        let x = (self.origin.X + pixel.X * self.zoom).clamp(
            self.view.x,
            (self.view.right() - 60.0 * scale).max(self.view.x),
        );
        let height = (edit.value.local_text_bounds().height * self.zoom + 14.0 * scale)
            .max(33.0 * scale)
            .min(self.view.height.max(33.0 * scale));
        let below = outline.bottom() + 5.0 * scale;
        let above = outline.y - 5.0 * scale - height;
        let y = if below + height <= self.view.bottom() {
            below.max(self.view.y)
        } else if above >= self.view.y {
            above
        } else {
            (self.origin.Y + pixel.Y * self.zoom)
                .clamp(self.view.y, (self.view.bottom() - height).max(self.view.y))
        };
        let width = (outline.width + 28.0 * scale)
            .max(132.0 * scale)
            .min((self.view.right() - x).max(60.0 * scale));
        unsafe {
            SendMessageW(edit.hwnd, WM_SETFONT, font as usize, 0);
            DeleteObject(edit.font);
            edit.font = font;
        }
        chrome::place(edit.hwnd, Some(Area::new(x, y, width, height)));
    }

    fn edit_selected(&mut self) {
        if self.selected.len() == 1
            && let Some(&index) = self.selected.iter().next()
        {
            let item = &self.doc.current().items[index];
            if item.tool == Tool::Text {
                self.begin_text(item.points[0], Some(index));
            }
        }
    }

    fn edit_change(&mut self) {
        let previous = self.overlay_bounds();
        if let Some(edit) = &mut self.text {
            edit.value.set_text(&read_text(edit.hwnd));
            self.position_text();
        }
        for area in [previous, self.overlay_bounds()].into_iter().flatten() {
            self.invalidate_area(area);
        }
    }

    fn finish_text(&mut self, keep: bool) {
        let Some(mut edit) = self.text.take() else {
            return;
        };
        if keep {
            let input = read_text(edit.hwnd);
            let input = input.trim();
            if input.is_empty() {
                if let Some(index) = edit.index {
                    let mut items = self.doc.current().items.clone();
                    items.remove(index);
                    self.doc.commit(items);
                    self.selected.clear();
                }
            } else {
                edit.value.set_text(input);
                if let Some(index) = edit.index {
                    let original = &self.doc.current().items[index];
                    if original.text != edit.value.text
                        || original.color != edit.value.color
                        || original.width != edit.value.width
                        || original.text_background != edit.value.text_background
                    {
                        let mut items = self.doc.current().items.clone();
                        items[index] = edit.value.clone();
                        self.doc.commit(items);
                    }
                } else {
                    self.append(edit.value.clone());
                }
            }
        }
        drop(edit);
        unsafe {
            SetFocus(self.hwnd);
        }
        self.refresh_controls();
    }

    fn mouse_down(&mut self, screen: Point, pan: bool) {
        let Some(chrome) = &self.chrome else { return };
        if !chrome.layout.stage.contains(screen)
            || chrome.layout.dock.is_some_and(|dock| dock.contains(screen))
        {
            return;
        }
        self.finish_text(true);
        if self.drawer {
            self.drawer = false;
            self.layout();
        }
        unsafe {
            SetFocus(self.hwnd);
        }
        let p = self.to_image(screen);
        let kind = if pan {
            DragMode::Pan
        } else if self.tool == Tool::Select {
            let additive = modifiers() & MOD_CONTROL != 0;
            if let Some(index) = self.find_item(p) {
                if additive && !self.selected.insert(index) {
                    self.selected.remove(&index);
                    self.refresh_controls();
                    return;
                }
                if !additive && !self.selected.contains(&index) {
                    self.selected = HashSet::from([index]);
                }
                DragMode::Move
            } else {
                if !additive {
                    self.selected.clear();
                }
                DragMode::Marquee
            }
        } else {
            if !self.doc.area().contains(p) || !self.view.contains(screen) {
                return;
            }
            if self.tool == Tool::Text {
                self.begin_text(p, None);
                return;
            }
            if self.tool == Tool::Number {
                self.doc.add_number(p, self.color, self.width);
                self.refresh_controls();
                self.invalidate();
                return;
            }
            self.crop = None;
            if self.tool.region() {
                DragMode::Region
            } else {
                DragMode::Draw
            }
        };
        self.drag = Some(Drag {
            kind,
            start: if pan { screen } else { p },
            end: p,
            points: if self.tool.freehand() {
                vec![p]
            } else {
                Vec::new()
            },
            axis: None,
            original_scroll: self.scroll,
        });
        unsafe {
            SetCapture(self.hwnd);
        }
        self.refresh_controls();
    }

    fn mouse_move(&mut self, screen: Point) {
        let previous = self.overlay_bounds();
        let old_cursor = self.cursor;
        let mut p = self.to_image(screen);
        self.cursor_screen = Some(screen);
        self.cursor = self.point_on_image(screen);
        if let Some(drag) = &mut self.drag {
            if matches!(drag.kind, DragMode::Pan) {
                self.scroll.X = drag.original_scroll.X + drag.start.X - screen.X;
                self.scroll.Y = drag.original_scroll.Y + drag.start.Y - screen.Y;
                self.layout_canvas();
                self.position_text();
                if let Some(chrome) = &self.chrome {
                    self.invalidate_area(chrome.layout.stage);
                }
                self.invalidate_coordinates();
                return;
            }
            let shift = modifiers() & MOD_SHIFT != 0;
            if !shift {
                drag.axis = None;
            } else if self.tool == Tool::Oval {
                let x = p.X - drag.start.X;
                let y = p.Y - drag.start.Y;
                let length = x.abs().max(y.abs());
                p = point(
                    drag.start.X + length.copysign(x),
                    drag.start.Y + length.copysign(y),
                );
            } else if matches!(drag.kind, DragMode::Draw | DragMode::Move)
                && self.tool != Tool::Rectangle
            {
                let horizontal = *drag.axis.get_or_insert_with(|| {
                    (p.X - drag.start.X).abs() >= (p.Y - drag.start.Y).abs()
                });
                if horizontal {
                    p.Y = drag.start.Y;
                } else {
                    p.X = drag.start.X;
                }
            }
            drag.end = p;
            if let Some(previous) = drag.points.last()
                && (p.X - previous.X).hypot(p.Y - previous.Y) > 0.2
            {
                drag.points.push(p);
            }
        }
        if self.text.is_none() {
            for area in [previous, self.overlay_bounds()].into_iter().flatten() {
                self.invalidate_area(area);
            }
        }
        let coordinate = |cursor: Point| (cursor.X as i32, cursor.Y as i32);
        if old_cursor.map(coordinate) != self.cursor.map(coordinate) {
            self.invalidate_coordinates();
        }
    }

    fn mouse_up(&mut self, screen: Point) -> Effect {
        let mut effect = Effect::None;
        if self.drag.is_none() {
            return effect;
        }
        self.mouse_move(screen);
        let drag = self.drag.take().unwrap();
        unsafe {
            ReleaseCapture();
        }
        let box_area = Area::between(drag.start, drag.end);
        match drag.kind {
            DragMode::Marquee => {
                for (index, item) in self.doc.current().items.iter().enumerate() {
                    if box_area.encloses(item.bounds()) {
                        self.selected.insert(index);
                    }
                }
            }
            DragMode::Move => {
                let offset = point(drag.end.X - drag.start.X, drag.end.Y - drag.start.Y);
                if offset.X.abs() > 0.2 || offset.Y.abs() > 0.2 {
                    self.update_selected(|a| a.move_by(offset.X, offset.Y));
                }
            }
            DragMode::Draw => {
                if !drag.points.is_empty() || box_area.width > 0.0 || box_area.height > 0.0 {
                    let points: Arc<[_]> = if self.tool.freehand() {
                        drag.points.into()
                    } else {
                        [drag.start, drag.end].into()
                    };
                    self.append(Annotation::new(self.tool, points, self.color, self.width));
                }
            }
            DragMode::Region => {
                let region = box_area.round().intersect(self.doc.area());
                if region.width > 5.0 && region.height > 5.0 {
                    match self.tool {
                        Tool::Crop => self.crop = Some(region),
                        Tool::Erase => match self.doc.erase(region) {
                            Ok(()) => self.selected.clear(),
                            Err(error) => {
                                effect = Effect::Error("Không thể xóa vùng đã chọn", error)
                            }
                        },
                        Tool::Blur => {
                            if let Err(error) = self.blur(region) {
                                effect = Effect::Error("Không thể làm mờ vùng đã chọn", error);
                            }
                        }
                        _ => {}
                    }
                }
            }
            DragMode::Pan => {}
        }
        self.refresh_controls();
        effect
    }

    fn blur(&mut self, region: Area) -> Result<(), String> {
        let source = graphics::render_region(self.doc.current(), region)?;
        let mut blurred = imageops::fast_blur(&source, 15.0);
        for (blurred, source) in blurred.pixels_mut().zip(source.pixels()) {
            blurred[3] = source[3];
        }
        let mut item = Annotation::new(
            Tool::Blur,
            [region.top_left(), region.bottom_right()],
            self.color,
            self.width,
        );
        let pixels = Raster::from_rgba(blurred).ok_or("Vùng chọn quá lớn.")?;
        item.pixels = Some(Rc::new(pixels));
        self.append(item);
        Ok(())
    }

    fn wheel(&mut self, screen: Point, event: WPARAM) {
        use windows_sys::Win32::System::SystemServices::{MK_CONTROL, MK_SHIFT};
        let Some(chrome) = &mut self.chrome else {
            return;
        };
        if self.slider_start.is_some() {
            return;
        }
        let child = unsafe {
            ChildWindowFromPointEx(
                self.hwnd,
                POINT {
                    x: screen.X as i32,
                    y: screen.Y as i32,
                },
                CWP_SKIPINVISIBLE,
            )
        };
        let action = if child.is_null() || child == self.hwnd {
            None
        } else {
            chrome::action_from_id(unsafe { GetDlgCtrlID(child) } as usize)
        };
        let target = if action == Some(Action::Custom) {
            WheelTarget::Swatch
        } else if action == Some(Action::Stroke) {
            WheelTarget::Width
        } else if chrome.layout.dock.is_some_and(|dock| dock.contains(screen)) {
            WheelTarget::Panel
        } else if chrome.layout.rail.contains(screen) {
            WheelTarget::Rail
        } else if event as u32 & MK_CONTROL != 0 {
            WheelTarget::Zoom
        } else if event as u32 & MK_SHIFT != 0 {
            WheelTarget::Pan
        } else {
            WheelTarget::Width
        };
        // High-resolution wheel messages may carry only a fraction of a notch.
        // Keep that fraction within the gesture that started it.
        if self.wheel_target != target {
            self.wheel_target = target;
            self.wheel_delta = 0;
        }
        self.wheel_delta += (event >> 16) as i16 as i32;
        let steps = (self.wheel_delta / 120).clamp(-8, 8);
        self.wheel_delta %= 120;
        if steps == 0 {
            return;
        }
        match target {
            WheelTarget::Swatch => {
                let previous = SWATCHES
                    .iter()
                    .position(|&color| color == self.color)
                    .unwrap_or(0);
                let next = (previous as i32 + steps).rem_euclid(SWATCHES.len() as i32) as usize;
                if self.color != SWATCHES[next] {
                    self.change_color(SWATCHES[next]);
                }
            }
            WheelTarget::Panel => {
                if chrome.scroll(
                    chrome.panel_scroll - steps * (46.0 * chrome.scale) as i32,
                    false,
                ) && let Some(dock) = chrome.layout.dock
                {
                    self.invalidate_area(dock);
                }
            }
            WheelTarget::Rail => {
                let rail = chrome.layout.rail;
                if chrome.scroll(
                    chrome.rail_scroll - steps * (chrome::TOOL_ROW_PITCH * chrome.scale) as i32,
                    true,
                ) {
                    self.invalidate_area(rail);
                }
            }
            WheelTarget::Zoom => self.set_zoom(self.zoom * 1.25_f32.powi(steps), screen),
            WheelTarget::Pan => {
                let stage = chrome.layout.stage;
                let previous = self.scroll.X;
                self.scroll.X -= steps as f32 * 60.0 * chrome.scale;
                self.layout_canvas();
                if previous != self.scroll.X {
                    self.position_text();
                    self.invalidate_area(stage);
                    self.invalidate_coordinates();
                }
            }
            WheelTarget::Width => {
                let next = (self.width + steps).clamp(1, 50);
                if next != self.width {
                    self.change_width(next);
                }
            }
        }
    }

    fn slider(&mut self, width: i32, done: bool) {
        if !done && self.width == width {
            return;
        }
        self.slider_start.get_or_insert(self.width);
        self.width = width;
        if done {
            self.width = self.slider_start.take().unwrap_or(width);
            self.change_width(width);
        } else {
            self.refresh_width();
        }
    }

    fn scroll(&mut self, scroll: HWND, operation: i32, target: Option<i32>) {
        let Some(chrome) = &mut self.chrome else {
            return;
        };
        let step = (25.0 * chrome.scale) as i32;
        if scroll == chrome.dock_scroll {
            let dock = chrome.layout.dock;
            if chrome.scroll(
                target.unwrap_or_else(|| {
                    chrome::scroll_position(scroll, operation, chrome.panel_scroll, step)
                }),
                false,
            ) && let Some(area) = dock
            {
                self.invalidate_area(area);
            }
            return;
        } else {
            if scroll != chrome.horizontal && scroll != chrome.vertical {
                return;
            }
            let axis = if scroll == chrome.horizontal {
                &mut self.scroll.X
            } else {
                &mut self.scroll.Y
            };
            *axis = target
                .unwrap_or_else(|| chrome::scroll_position(scroll, operation, *axis as i32, step))
                as f32;
            self.layout_canvas();
            self.position_text();
        }
        self.invalidate();
    }

    fn toggle_inspector(&mut self) {
        let Some(chrome) = &self.chrome else { return };
        if chrome.layout.all.width >= 1110.0 * chrome.scale {
            self.inspector = !self.inspector;
        } else {
            self.drawer = !self.drawer;
        }
        self.layout();
        self.refresh_controls();
    }

    fn undo(&mut self, redo: bool) {
        self.finish_text(true);
        let changed = if redo {
            self.doc.redo()
        } else {
            self.doc.undo()
        };
        if changed {
            self.clear_selection();
            self.layout();
            self.refresh_controls();
        }
    }

    fn command(&mut self, action: Action) -> Effect {
        match action {
            Action::Tool(tool) => {
                self.finish_text(true);
                self.clear_selection();
                self.tool = tool;
                if let Some(chrome) = &mut self.chrome {
                    chrome.reveal_tool(tool);
                }
                unsafe {
                    SetFocus(self.hwnd);
                }
            }
            Action::Open => {
                self.finish_text(true);
                return Effect::Open;
            }
            Action::Save => {
                self.finish_text(true);
                return Effect::Save;
            }
            Action::Copy => {
                self.finish_text(true);
                return Effect::Copy(graphics::render(self.doc.current()));
            }
            Action::Pin => {
                self.finish_text(true);
                return match graphics::render(self.doc.current()) {
                    Ok(image) => Effect::Pin(image),
                    Err(error) => Effect::Error("Không thể kết xuất ảnh", error),
                };
            }
            Action::Theme => return Effect::Appearance,
            Action::Inspector | Action::ClosePanel => self.toggle_inspector(),
            Action::About => return Effect::About,
            Action::Minimize | Action::Maximize | Action::CloseWindow => unsafe {
                let cmd = match action {
                    Action::Minimize => SC_MINIMIZE,
                    Action::CloseWindow => SC_CLOSE,
                    _ if IsZoomed(self.hwnd) != 0 => SC_RESTORE,
                    _ => SC_MAXIMIZE,
                };
                PostMessageW(self.hwnd, WM_SYSCOMMAND, cmd as usize, 0);
            },
            Action::Beautify => {
                self.finish_text(true);
                return Effect::Beautify;
            }
            Action::Shortcuts => return Effect::Shortcuts,
            Action::Undo | Action::Redo => self.undo(action == Action::Redo),
            Action::Stroke => {}
            Action::WidthDown | Action::WidthUp => {
                self.change_width(self.width + if action == Action::WidthUp { 1 } else { -1 });
                return Effect::None;
            }
            Action::Color(index) => self.change_color(SWATCHES[index]),
            Action::Random => {
                let state = unsafe { GetTickCount() }
                    .wrapping_mul(1664525)
                    .wrapping_add(1013904223);
                self.change_color(state >> 8);
            }
            Action::Custom => return Effect::Color(self.color, self.theme),
            Action::TextBackground => self.toggle_background(),
            Action::Fit => self.fit(),
            Action::ZoomOut | Action::Actual | Action::ZoomIn => {
                let zoom = match action {
                    Action::ZoomOut => self.zoom * 0.8,
                    Action::ZoomIn => self.zoom * 1.25,
                    _ => 1.0,
                };
                let anchor = point(
                    self.view.x + self.view.width / 2.0,
                    self.view.y + self.view.height / 2.0,
                );
                self.set_zoom(zoom, anchor);
            }
            Action::Transform(transform) => {
                self.finish_text(true);
                self.crop = None;
                if let Err(error) = self.doc.transform(transform, &self.selected) {
                    return Effect::Error("Không thể biến đổi ảnh", error);
                }
                self.layout();
            }
        }
        self.refresh_controls();
        Effect::None
    }

    fn style_document(&mut self, preset: Option<style::Style>) -> Result<(), String> {
        if self.doc.current().style() == preset.as_ref() {
            return Ok(());
        }
        self.doc.set_style(preset)?;
        self.clear_selection();
        self.fit();
        self.refresh_controls();
        self.invalidate();
        Ok(())
    }

    fn can_paste(&self) -> bool {
        self.blank
            && self.filename.is_none()
            && self.doc.len() == 1
            && self.drag.is_none()
            && self.crop.is_none()
            && self.text.is_none()
    }

    fn replace_image(&mut self, image: RgbaImage, name: Option<PathBuf>) -> Result<(), String> {
        let mut document = Document::new(image)?;
        document.set_exported(name.is_some());
        self.clear_selection();
        self.doc = document;
        self.blank = false;
        self.reset_copy();
        self.status.clear();
        self.filename = name;
        unsafe {
            SetWindowTextW(self.hwnd, wide(&self.window_title()).as_ptr());
        }
        self.fit();
        self.refresh_controls();
        Ok(())
    }

    fn key(&mut self, key: u32, mode: u32) -> Option<Effect> {
        let ctrl = mode == MOD_CONTROL;
        if key == VK_TAB as u32 && (mode & !MOD_SHIFT) == 0 {
            if let Some(chrome) = &mut self.chrome
                && chrome.tab(self.hwnd, mode == MOD_SHIFT)
            {
                self.invalidate();
            }
            return Some(Effect::None);
        }
        if self.text.is_some() {
            return None;
        }
        if ctrl && key == u32::from(b'V') && self.can_paste() {
            return Some(Effect::Paste);
        }
        for (index, entry) in self.keys.iter().enumerate() {
            if entry
                .as_ref()
                .is_some_and(|k| k.key == key && k.modifiers == mode)
            {
                match index {
                    0 => self.undo(false),
                    1 => self.undo(true),
                    2 => self.remove_selected(),
                    _ => self.edit_selected(),
                }
                self.refresh_controls();
                return Some(Effect::None);
            }
        }
        if ctrl {
            let effect = match key as u8 {
                b'C' => self.command(Action::Copy),
                b'S' => self.command(Action::Save),
                b'O' => self.command(Action::Open),
                b'B' => self.command(Action::Beautify),
                b'0' => self.command(Action::Fit),
                b'A' => {
                    self.selected = (0..self.doc.current().items.len()).collect();
                    self.refresh_controls();
                    Effect::None
                }
                _ => return None,
            };
            return Some(effect);
        }
        if mode == 0 && key == u32::from(b'N') {
            return Some(self.command(Action::Tool(Tool::Number)));
        }
        if mode == 0 && (u32::from(b'0')..=u32::from(b'9')).contains(&key) {
            let index = (key as usize - usize::from(b'0') + 9) % 10;
            return Some(self.command(Action::Tool(TOOLS[index])));
        }
        if key == VK_RETURN as u32
            && mode == 0
            && let Some(region) = self.crop.take()
        {
            if let Err(error) = self.doc.crop(region) {
                self.crop = Some(region);
                return Some(Effect::Error("Không thể cắt ảnh", error));
            }
            self.selected.clear();
            self.layout();
            self.refresh_controls();
            return Some(Effect::None);
        }
        if key == VK_ESCAPE as u32 && mode == 0 {
            if self.drawer {
                self.toggle_inspector();
            }
            self.clear_selection();
            self.refresh_controls();
            return Some(Effect::None);
        }
        if key == VK_F1 as u32 && mode == 0 {
            return Some(Effect::About);
        }
        if mode & !MOD_SHIFT == 0 && !self.selected.is_empty() {
            let delta = if mode == MOD_SHIFT { 10.0 } else { 1.0 };
            let (x, y) = match key as u16 {
                VK_LEFT => (-delta, 0.0),
                VK_RIGHT => (delta, 0.0),
                VK_UP => (0.0, -delta),
                VK_DOWN => (0.0, delta),
                _ => return None,
            };
            self.update_selected(|item| item.move_by(x, y));
            self.refresh_controls();
            return Some(Effect::None);
        }
        None
    }

    fn double_click(&mut self, screen: Point) {
        if self.tool != Tool::Select
            || !self.view.contains(screen)
            || !self.keys[3].as_ref().is_some_and(|key| key.key == 0)
        {
            return;
        }
        let p = self.to_image(screen);
        if let Some(index) = self.find_item(p)
            && self.doc.current().items[index].tool == Tool::Text
        {
            self.selected = HashSet::from([index]);
            self.begin_text(p, Some(index));
        }
    }

    fn paint(&mut self) {
        let mut paint = PAINTSTRUCT::default();
        unsafe {
            // Capture the disjoint update rectangles before BeginPaint validates them.
            let update = CreateRectRgn(0, 0, 0, 0);
            let has_region = !update.is_null() && GetUpdateRgn(self.hwnd, update, 0) > NULLREGION;
            let dc = BeginPaint(self.hwnd, &mut paint);
            let r = paint.rcPaint;
            if let Some(chrome) = &self.chrome
                && !dc.is_null()
                && r.left < r.right
                && r.top < r.bottom
            {
                let size = (
                    chrome.layout.all.width as i32,
                    chrome.layout.all.height as i32,
                );
                if self.paint_buffer.as_ref().is_none_or(|buffer| {
                    let (w, h) = buffer.size;
                    w < size.0 || h < size.1 || w - size.0 > 96 || h - size.1 > 96
                }) {
                    // Reuse the bitmap across small interactive resize steps.
                    let reserve = |n: i32| (n + 31) & !31;
                    self.paint_buffer = PaintBuffer::new(dc, (reserve(size.0), reserve(size.1)));
                }
                let region = if has_region { update } else { null_mut() };
                if let Some(buffer) = &self.paint_buffer {
                    SelectClipRgn(buffer.dc, region);
                    IntersectClipRect(buffer.dc, r.left, r.top, r.right, r.bottom);
                    self.draw(buffer.dc, chrome, region, r);
                    BitBlt(
                        dc,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        buffer.dc,
                        r.left,
                        r.top,
                        SRCCOPY,
                    );
                    SelectClipRgn(buffer.dc, null_mut());
                } else {
                    self.draw(dc, chrome, region, r);
                }
            }
            EndPaint(self.hwnd, &paint);
            if !update.is_null() {
                DeleteObject(update);
            }
        }
    }

    fn draw(&self, dc: HDC, chrome: &Chrome, update: HRGN, dirty: RECT) {
        let layout = &chrome.layout;
        let s = chrome.scale;
        let theme = self.theme;
        chrome::fill(dc, layout.all, theme.window);
        if dirty.top >= chrome::box_rect(layout.status).top {
            self.draw_status(dc, chrome);
            return;
        }
        chrome::fill(dc, layout.rail, theme.panel);
        chrome::fill(dc, layout.stage, theme.stage);
        self.draw_canvas(dc, update);
        if let Some(dock) = layout.dock {
            let shadow = Area::new(dock.x - 8.0 * s, dock.y, 8.0 * s, dock.height);
            if layout.drawer
                && chrome::visible(dc, shadow)
                && let Some(g) = Graphics::from_dc(dc)
            {
                g.clip_region(update);
                for offset in (1..=8).rev() {
                    g.fill(
                        Area::new(dock.x - offset as f32 * s, dock.y, s, dock.height),
                        0x16000000 - ((offset - 1) << 24),
                    );
                }
            }
            chrome::fill(dc, dock, theme.panel);
            chrome::fill(dc, Area::new(dock.x, dock.y, s, dock.height), theme.line);
        }
        chrome::fill(
            dc,
            Area::new(0.0, layout.header.bottom() - s, layout.all.width, s),
            theme.line,
        );
        chrome::fill(
            dc,
            Area::new(layout.stage.x - s, layout.stage.y, s, layout.stage.height),
            theme.line,
        );
        if chrome::visible(dc, layout.status) {
            self.draw_status(dc, chrome);
        }
        let title = self
            .filename
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy());
        let title = title.as_deref().unwrap_or("ScreenShotTool");
        let zoom = format!("{}%", (self.zoom * 100.0).round() as i32);
        chrome.chrome_text(
            dc,
            theme,
            title,
            &format!("{} / {}", self.doc.position + 1, self.doc.len()),
            &zoom,
        );
    }

    fn draw_status(&self, dc: HDC, chrome: &Chrome) {
        let layout = &chrome.layout;
        let s = chrome.scale;
        let theme = self.theme;
        chrome::fill(
            dc,
            Area::new(0.0, layout.status.y, layout.all.width, s),
            theme.line,
        );
        let zoom = format!("{}%", (self.zoom * 100.0).round() as i32);
        let area = self.doc.current().output_area();
        let mut metrics = format!(
            "{} × {} px  ·  {zoom}",
            area.width as u32, area.height as u32
        );
        if let Some(p) = self.cursor {
            metrics.push_str(&format!("  ·  {}, {}", p.X as i32, p.Y as i32));
        }
        let hint = if self.status.is_empty() && self.tool == Tool::Select && self.can_paste() {
            "Ctrl+V để dán ảnh  ·  Ctrl+O để mở ảnh"
        } else if self.status.is_empty() {
            chrome::TOOL_HINTS[self.tool as usize]
        } else {
            &self.status
        };
        let crop_status = self.crop.map(|rect| {
            format!(
                "{} × {} px  ·  Enter để cắt  ·  Esc để hủy",
                rect.width as i32, rect.height as i32
            )
        });
        let selection_status =
            (self.tool == Tool::Select && !self.selected.is_empty()).then(|| {
                format!(
                    "Đã chọn {} đối tượng · Dùng phím mũi tên để di chuyển",
                    self.selected.len()
                )
            });
        let hint = if self.status.is_empty() {
            crop_status
                .as_deref()
                .or(selection_status.as_deref())
                .unwrap_or(hint)
        } else {
            hint
        };
        chrome.status_text(dc, theme, hint, &metrics);
    }

    fn draw_canvas(&self, dc: HDC, update: HRGN) {
        let area = self.doc.area();
        let snapshot = self.doc.current();
        let content = snapshot.content();
        let output = snapshot.output_area();
        let output_zoom = self.zoom / snapshot.scale();
        let screen_area = Area::new(
            self.origin.X - content.x * output_zoom,
            self.origin.Y - content.y * output_zoom,
            output.width * output_zoom,
            output.height * output_zoom,
        );
        let clipped = screen_area.intersect(self.view);
        let border = screen_area.inflate(1.0).intersect(self.view.inflate(1.0));
        if !chrome::visible(dc, border) {
            return;
        }
        chrome::fill(dc, border, self.theme.line);

        let mut bounds = RECT::default();
        unsafe {
            let saved = SaveDC(dc);
            if saved == 0 {
                return;
            }
            let r = chrome::box_rect(clipped);
            IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
            let visible = GetClipBox(dc, &mut bounds) > NULLREGION;
            RestoreDC(dc, saved);
            if !visible {
                return;
            }
        }
        let dirty = chrome::rect_area(bounds);
        let theme = self.theme;
        self.canvas_base.borrow_mut().draw(
            dc,
            update,
            dirty,
            snapshot.display_base(),
            BaseLayout::new(screen_area, clipped, output_zoom, theme, self.scale()),
        );
        let Some(g) = Graphics::from_dc(dc) else {
            return;
        };
        g.clip(self.image_to_screen(area).intersect(clipped));
        g.clip_region(update);
        let dirty_image = Area::between(
            self.to_image(dirty.top_left()),
            self.to_image(dirty.bottom_right()),
        )
        .inflate(2.0 / self.zoom);
        let moving = self
            .drag
            .as_ref()
            .filter(|drag| matches!(drag.kind, DragMode::Move))
            .map(|drag| point(drag.end.X - drag.start.X, drag.end.Y - drag.start.Y));
        let hiding = self.text.as_ref().and_then(|edit| edit.index);
        let accent = 0xff00_0000 | theme.accent;
        g.with_saved(|| {
            g.translate_scale(self.origin, self.zoom);
            for (index, item) in snapshot.items.iter().enumerate() {
                if hiding == Some(index) {
                    continue;
                }
                let offset = moving.filter(|_| self.selected.contains(&index));
                let mut bounds = item.bounds();
                if let Some(offset) = offset {
                    bounds.x += offset.X;
                    bounds.y += offset.Y;
                }
                if !dirty_image.overlaps(bounds) {
                    continue;
                }
                if let Some(offset) = offset {
                    g.with_saved(|| {
                        g.translate_scale(offset, 1.0);
                        g.annotation(item, self.zoom);
                    });
                } else {
                    g.annotation(item, self.zoom);
                }
            }
            if let Some(drag) = &self.drag {
                if matches!(drag.kind, DragMode::Draw) && self.tool.draws() {
                    if !drag.points.is_empty()
                        || drag.start.X != drag.end.X
                        || drag.start.Y != drag.end.Y
                    {
                        let endpoints = [drag.start, drag.end];
                        let points = if self.tool.freehand() {
                            &drag.points[..]
                        } else {
                            &endpoints
                        };
                        g.stroke(self.tool, points, self.color, self.width);
                    }
                } else if matches!(drag.kind, DragMode::Region | DragMode::Marquee) {
                    let area = Area::between(drag.start, drag.end);
                    g.fill(area, 0x2000_0000 | theme.accent);
                    g.outlines(area, accent, self.scale() / self.zoom, false, true);
                }
            }
            for &index in &self.selected {
                if hiding == Some(index) {
                    continue;
                }
                let mut bounds = snapshot.items[index]
                    .bounds()
                    .inflate(3.0 * self.scale() / self.zoom);
                if let Some(offset) = moving {
                    bounds.x += offset.X;
                    bounds.y += offset.Y;
                }
                g.outlines(
                    bounds,
                    0xff201813,
                    3.0 * self.scale() / self.zoom,
                    false,
                    false,
                );
                g.outlines(bounds, accent, self.scale() / self.zoom, false, true);
            }
            if let Some(crop) = self.crop {
                for uncovered in [
                    Area::new(0.0, 0.0, area.width, crop.y),
                    Area::new(0.0, crop.bottom(), area.width, area.height - crop.bottom()),
                    Area::new(0.0, crop.y, crop.x, crop.height),
                    Area::new(crop.right(), crop.y, area.width - crop.right(), crop.height),
                ] {
                    g.fill(uncovered, 0x7300_0000);
                }
                g.outlines(crop, accent, 1.5 * self.scale() / self.zoom, false, false);
                let half = 3.0 * self.scale() / self.zoom;
                for (x, y) in [
                    (crop.x, crop.y),
                    (crop.right(), crop.y),
                    (crop.x, crop.bottom()),
                    (crop.right(), crop.bottom()),
                ] {
                    g.fill(
                        Area::new(x - half, y - half, half * 2.0, half * 2.0),
                        accent,
                    );
                }
            }
        });
        let s = self.scale();
        if let Some(edit) = &self.text {
            let outline = self.text_outline(&edit.value).inflate(s);
            g.outlines(outline, 0xdd18100b, 3.0 * s, false, false);
            g.outlines(outline, accent, s, false, true);
        } else if self.drag.is_none()
            && self.crop.is_none()
            && let Some((preview, round)) = self.cursor.and_then(|p| self.cursor_preview(p))
        {
            g.outlines(preview, 0xdd18100b, 2.5 * s, round, false);
            g.outlines(
                preview,
                if round { 0xfff8e5d5 } else { accent },
                s,
                round,
                !round,
            );
        }
    }
}

enum Effect {
    None,
    Open,
    Paste,
    About,
    Appearance,
    Context(POINT, [bool; 3]),
    Beautify,
    Shortcuts,
    Save,
    Copy(Result<RgbaImage, String>),
    Pin(RgbaImage),
    Color(u32, Theme),
    Error(&'static str, String),
}

// Choose the destination before rendering. Cancel and every failure leave the editor open.
fn save_document(hwnd: HWND, cell: &RefCell<State>) {
    let name = cell.borrow().filename.clone();
    let result = files::choose_save(hwnd, name.as_deref()).and_then(|path| {
        let Some(path) = path else {
            return Ok(None);
        };
        let image = graphics::render(cell.borrow().doc.current())?;
        files::save(&image, &path)?;
        Ok(Some(path))
    });
    match result {
        Ok(Some(path)) => {
            let mut state = cell.borrow_mut();
            state.doc.set_exported(true);
            state.feedback(format!(
                "Đã lưu {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ));
            state.filename = Some(path);
            unsafe {
                SetWindowTextW(hwnd, wide(&state.window_title()).as_ptr());
            }
            if let Some(chrome) = &state.chrome {
                state.invalidate_area(chrome.layout.header);
            }
        }
        Ok(None) => {}
        Err(error) => crate::tray::message(hwnd, "Không lưu được ảnh", &error),
    }
}

fn run_effect(hwnd: HWND, cell: &RefCell<State>, effect: Effect) {
    match effect {
        Effect::None => {}
        Effect::Paste => {
            // Delayed clipboard rendering may pump messages. Hold no State
            // borrow during the read and re-check the destination afterwards.
            let result = crate::capture::read_image(hwnd);
            let mut state = cell.borrow_mut();
            if unsafe { IsWindow(hwnd) } != 0 && state.can_paste() {
                match result.and_then(|image| state.replace_image(image, None)) {
                    Ok(()) => state.feedback("Đã dán ảnh · Ctrl+S để lưu".into()),
                    Err(error) => state.feedback(error),
                }
            }
        }
        Effect::Open => {
            if let Some(path) = crate::tray::choose_image(hwnd) {
                let result = crate::tray::load_image(&path).and_then(|image| {
                    if cell.borrow().doc.needs_export() {
                        open_named(image, Some(path))
                    } else {
                        cell.borrow_mut().replace_image(image, Some(path))
                    }
                });
                if let Err(error) = result {
                    crate::tray::message(hwnd, "Không mở được ảnh", &error);
                }
            }
        }
        Effect::About => crate::tray::show_about(hwnd),
        Effect::Context(point, flags) => {
            use crate::tray::menu::{self, EditCommand as C};
            if let Some(choice) = menu::editor_menu(hwnd, point, flags)
                && unsafe { IsWindow(hwnd) } != 0
            {
                let action = match choice {
                    C::Copy => Action::Copy,
                    C::Save => Action::Save,
                    C::Pin => Action::Pin,
                    C::Undo => Action::Undo,
                    C::Redo => Action::Redo,
                    C::Fit => Action::Fit,
                    C::Appearance => Action::Theme,
                    C::Delete => {
                        let mut state = cell.borrow_mut();
                        state.remove_selected();
                        state.refresh_controls();
                        state.invalidate();
                        return;
                    }
                };
                let next = cell.borrow_mut().command(action);
                run_effect(hwnd, cell, next);
            }
        }
        Effect::Appearance => crate::tray::appearance(hwnd),
        Effect::Beautify => {
            // Release the editor borrow before running a nested Windows message loop.
            let (image, current) = {
                let state = cell.borrow();
                let snapshot = state.doc.current();
                (graphics::render_source(snapshot), snapshot.style().cloned())
            };
            let choice = image.and_then(|image| style_dialog::show(hwnd, image, current));
            if unsafe { IsWindow(hwnd) } == 0 {
                return;
            }
            let result = choice.and_then(|preset| match preset {
                Some(style) => cell.borrow_mut().style_document(style),
                None => Ok(()),
            });
            if let Err(error) = result {
                crate::tray::message(hwnd, "Không thể làm đẹp ảnh", &error);
            }
        }
        Effect::Shortcuts => crate::tray::edit_shortcuts(hwnd),
        Effect::Save => {
            save_document(hwnd, cell);
        }
        Effect::Copy(rendered) => {
            let result = rendered.and_then(|image| crate::capture::copy_image(&image));
            cell.borrow_mut().finish_copy(result);
        }
        Effect::Pin(image) => match crate::capture::pin(image) {
            Ok(()) => cell.borrow_mut().feedback("Đã ghim ảnh".into()),
            Err(error) => crate::tray::message(hwnd, "Không ghim được ảnh", &error),
        },
        Effect::Color(color, theme) => match color_dialog::choose(hwnd, color, theme) {
            Ok(Some(rgb)) => cell.borrow_mut().change_color(rgb),
            Ok(None) => {}
            Err(error) => crate::tray::message(hwnd, "Không thể chọn màu", &error),
        },
        Effect::Error(title, error) => crate::tray::message(hwnd, title, &error),
    }
}

fn read_text(hwnd: HWND) -> String {
    let count = unsafe { GetWindowTextLengthW(hwnd) }.max(0) as usize;
    let mut text = vec![0u16; count + 1];
    let len = unsafe { GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&text[..len])
}

fn modifiers() -> u32 {
    (if key_down(VK_CONTROL) { MOD_CONTROL } else { 0 })
        | (if key_down(VK_SHIFT) { MOD_SHIFT } else { 0 })
        | (if key_down(VK_MENU) { MOD_ALT } else { 0 })
        | (if key_down(VK_LWIN) || key_down(VK_RWIN) {
            MOD_WIN
        } else {
            0
        })
}

fn key_down(key: u16) -> bool {
    unsafe { GetKeyState(key as i32) < 0 }
}

fn location(l: LPARAM) -> Point {
    point((l as u16 as i16) as f32, ((l >> 16) as u16 as i16) as f32)
}

fn hwnd_at(parent: HWND, l: LPARAM) -> Point {
    let p = location(l);
    let mut native = POINT {
        x: p.X as i32,
        y: p.Y as i32,
    };
    unsafe {
        ScreenToClient(parent, &mut native);
    }
    point(native.x as f32, native.y as f32)
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(lparam as *const CREATESTRUCTW);
            if create.lpCreateParams.is_null() {
                return 0;
            }
            let incoming = &mut *create.lpCreateParams.cast::<Option<State>>();
            let Some(mut state) = incoming.take() else {
                return 0;
            };
            state.hwnd = hwnd;
            SetWindowLongPtrW(
                hwnd,
                GWLP_USERDATA,
                Rc::into_raw(Rc::new(RefCell::new(state))) as isize,
            );
            return DefWindowProcW(hwnd, message, wparam, lparam);
        }
        let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<State>;
        if raw.is_null() {
            return DefWindowProcW(hwnd, message, wparam, lparam);
        }
        Rc::increment_strong_count(raw);
        let cell = Rc::from_raw(raw);
        if message == WM_ACTIVATE && wparam & 0xffff != WA_INACTIVE as usize {
            WINDOWS.with_borrow_mut(|list| {
                if list.last() != Some(&hwnd)
                    && let Some(i) = list.iter().position(|&win| win == hwnd)
                {
                    list[i..].rotate_left(1);
                }
            });
        }
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(raw));
            WINDOWS.with(|windows| {
                let mut windows = windows.borrow_mut();
                windows.retain(|&window| window != hwnd);
                if windows.is_empty() {
                    crate::seasons::release_editor_cache();
                }
            });
            return DefWindowProcW(hwnd, message, wparam, lparam);
        }
        let outcome = if let Ok(mut state) = cell.try_borrow_mut() {
            dispatch(&mut state, message, wparam, lparam)
        } else {
            None
        };
        if let Some((result, effect)) = outcome {
            run_effect(hwnd, &cell, effect);
            result
        } else {
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
    }
}

fn dispatch(
    state: &mut State,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> Option<(LRESULT, Effect)> {
    let hwnd = state.hwnd;
    let mut effect = Effect::None;
    let mut result = 0;
    unsafe {
        match message {
            WM_CREATE => {
                let chrome = Chrome::new(hwnd, GetDpiForWindow(hwnd));
                chrome.theme_scrollbars(state.theme);
                state.chrome = Some(chrome);
                state.theme.apply(hwnd);
                SetTimer(hwnd, SEASON_TIMER, crate::seasons::until_midnight(), None);
                WINDOWS.with(|windows| windows.borrow_mut().push(hwnd));
                state.layout();
                state.refresh_controls();
            }
            WM_TIMER if wparam == SEASON_TIMER => {
                state.load_preferences();
                SetTimer(hwnd, SEASON_TIMER, crate::seasons::until_midnight(), None);
            }
            WM_TIMECHANGE => {
                state.load_preferences();
                SetTimer(hwnd, SEASON_TIMER, crate::seasons::until_midnight(), None);
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYNC => state.load_preferences(),
            // Modal dialogs notify us on commit. Reactivation alone changes no pixels.
            WM_NCHITTEST => {
                result = DefWindowProcW(hwnd, message, wparam, lparam);
                if result == HTCLIENT as isize
                    && let Some(chrome) = &state.chrome
                {
                    let p = hwnd_at(hwnd, lparam);
                    if chrome.layout.header.contains(p)
                        && ChildWindowFromPointEx(
                            hwnd,
                            POINT {
                                x: p.X as i32,
                                y: p.Y as i32,
                            },
                            CWP_SKIPINVISIBLE,
                        ) == hwnd
                    {
                        result = HTCAPTION as isize;
                    }
                }
            }
            WM_GETMINMAXINFO => {
                if lparam != 0 {
                    let info = &mut *(lparam as *mut MINMAXINFO);
                    let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
                    // A resizable popup defaults to the entire display. Preserve its
                    // invisible resize border while excluding the taskbar on any edge.
                    let mut bounds = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    if GetMonitorInfoW(
                        MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                        &mut bounds,
                    ) != 0
                    {
                        let work = bounds.rcWork;
                        let display = bounds.rcMonitor;
                        let mut frame = RECT::default();
                        windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi(
                            &mut frame,
                            GetWindowLongW(hwnd, GWL_STYLE) as u32,
                            0,
                            0,
                            GetDpiForWindow(hwnd).max(96),
                        );
                        info.ptMaxPosition.x = work.left - display.left + frame.left;
                        info.ptMaxPosition.y = work.top - display.top + frame.top;
                        info.ptMaxSize.x = work.right - work.left + frame.right - frame.left;
                        info.ptMaxSize.y = work.bottom - work.top + frame.bottom - frame.top;
                    }
                    info.ptMinTrackSize.x = (690.0 * dpi) as i32;
                    info.ptMinTrackSize.y = (500.0 * dpi) as i32;
                }
            }
            WM_DPICHANGED => {
                if let Some(chrome) = &mut state.chrome {
                    chrome.resize_dpi((wparam & 0xffff) as u32);
                }
                let rect = &*(lparam as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                state.layout();
            }
            WM_SIZE if wparam == SIZE_MINIMIZED as usize => {
                state.paint_buffer = None;
                *state.canvas_base.get_mut() = CanvasBase::default();
                *state.button_buffer.get_mut() = None;
            }
            WM_SIZE => state.layout(),
            WM_ERASEBKGND => result = 1,
            WM_PAINT => state.paint(),
            WM_CONTEXTMENU
                if wparam == hwnd as usize && state.drag.is_none() && state.text.is_none() =>
            {
                let mut point = POINT {
                    x: lparam as i16 as i32,
                    y: (lparam >> 16) as i16 as i32,
                };
                if lparam == -1 {
                    point = POINT {
                        x: (state.view.x + state.view.width / 2.) as i32,
                        y: (state.view.y + state.view.height / 2.) as i32,
                    };
                    ClientToScreen(hwnd, &mut point);
                }
                effect = Effect::Context(
                    point,
                    [
                        state.doc.position > 0,
                        state.doc.can_redo(),
                        !state.selected.is_empty(),
                    ],
                );
            }
            WM_MEASUREITEM
                if lparam != 0
                    && crate::tray::menu::measure(
                        &mut *(lparam as *mut windows_sys::Win32::UI::Controls::MEASUREITEMSTRUCT),
                    ) =>
            {
                result = 1
            }
            WM_DRAWITEM
                if lparam != 0 && crate::tray::menu::draw(&*(lparam as *const DRAWITEMSTRUCT)) =>
            {
                result = 1
            }
            WM_DRAWITEM => {
                if let Some(chrome) = &state.chrome {
                    let draw = &*(lparam as *const DRAWITEMSTRUCT);
                    PaintBuffer::control(&state.button_buffer, draw, |item| {
                        chrome.draw_button(
                            item,
                            state.theme,
                            state.tool,
                            state.color,
                            state.width,
                            state.current_background(),
                        );
                    });
                    result = 1;
                }
            }
            WM_CTLCOLOREDIT => {
                let dc = wparam as HDC;
                let mut ink = state.theme.text;
                let mut background = state.theme.input;
                let mut brush = state.draw_brush;
                if !state.theme.high_contrast
                    && let Some(edit) = &state.text
                    && edit.hwnd == lparam as HWND
                {
                    if edit.value.text_background && !edit.brush.is_null() {
                        background = edit.value.color;
                        ink = graphics::contrasting_ink(background);
                        brush = edit.brush;
                    } else {
                        ink = edit.value.color;
                    }
                }
                SetTextColor(dc, colorref(ink));
                SetBkColor(dc, colorref(background));
                result = brush as LRESULT;
            }
            WM_COMMAND if IsWindowEnabled(hwnd) == 0 => return Some((0, Effect::None)),
            WM_COMMAND => {
                let id = wparam & 0xffff;
                let code = (wparam >> 16) as u32;
                if code == BN_CLICKED
                    && let Some(action) = chrome::action_from_id(id)
                {
                    effect = state.command(action);
                }
                if id == EDIT_FIELD && code == EN_CHANGE {
                    state.edit_change();
                }
                if id == chrome::WIDTH_FIELD && code == EN_KILLFOCUS {
                    if let Ok(width) = read_text(lparam as HWND).parse() {
                        state.change_width(width);
                    } else {
                        state.refresh_controls();
                    }
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK
                if state
                    .chrome
                    .as_ref()
                    .is_some_and(|chrome| chrome.focus_width_at(location(lparam))) => {}
            WM_LBUTTONDOWN | WM_MBUTTONDOWN => state.mouse_down(
                location(lparam),
                message == WM_MBUTTONDOWN || key_down(VK_SPACE),
            ),
            WM_LBUTTONUP | WM_MBUTTONUP => effect = state.mouse_up(location(lparam)),
            WM_LBUTTONDBLCLK => {
                let p = location(lparam);
                state.double_click(p);
                if state.text.is_none() {
                    state.mouse_down(p, false);
                }
            }
            WM_MOUSEMOVE => {
                if state.cursor_screen.is_none() {
                    let mut tracker = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tracker);
                }
                state.mouse_move(location(lparam));
            }
            WM_MOUSELEAVE => {
                if state.drag.is_none()
                    && state.text.is_none()
                    && let Some(area) = state.overlay_bounds()
                {
                    state.invalidate_area(area);
                }
                if state.cursor.is_some() {
                    state.invalidate_coordinates();
                }
                state.cursor = None;
                state.cursor_screen = None;
            }
            WM_MOUSEWHEEL => state.wheel(hwnd_at(hwnd, lparam), wparam),
            WM_TIMER if wparam == WIDTH_TIMER => state.flush_width(),
            WM_DESTROY => {
                state.flush_width();
                return None;
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                if state.drag.take().is_some() {
                    state.invalidate_area(state.view);
                }
                return None;
            }
            WM_SETCURSOR if lparam as u16 == HTCLIENT as u16 => {
                let mut p = POINT::default();
                GetCursorPos(&mut p);
                ScreenToClient(hwnd, &mut p);
                let p = point(p.x as f32, p.y as f32);
                let blocked = state
                    .chrome
                    .as_ref()
                    .is_some_and(|chrome| chrome.layout.dock.is_some_and(|a| a.contains(p)));
                let cursor = if !blocked && state.view.contains(p) {
                    if key_down(VK_SPACE)
                        || state
                            .drag
                            .as_ref()
                            .is_some_and(|d| matches!(d.kind, DragMode::Pan))
                    {
                        IDC_HAND
                    } else if state.tool == Tool::Text {
                        IDC_IBEAM
                    } else if state.tool != Tool::Select {
                        IDC_CROSS
                    } else {
                        IDC_ARROW
                    }
                } else {
                    IDC_ARROW
                };
                SetCursor(LoadCursorW(null_mut(), cursor));
                result = 1;
            }
            WM_HSCROLL | WM_VSCROLL if lparam != 0 => {
                state.scroll(lparam as HWND, wparam as u16 as i32, None)
            }
            WM_SCROLL_TO if lparam != 0 => {
                state.scroll(lparam as HWND, SB_THUMBTRACK, Some(wparam as i32))
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_EDITOR_KEY => {
                effect = state.key(wparam as u32, modifiers())?;
                result = 1;
            }
            WM_EDIT_FINISH => state.finish_text(wparam != 0),
            WM_WIDTH_SLIDER if wparam == 0 => {
                if let Some(start) = state.slider_start.take() {
                    state.width = start;
                    state.refresh_width();
                }
            }
            WM_WIDTH_SLIDER => state.slider(wparam as i32, lparam != 0),
            WM_WIDTH_FINISH => {
                if wparam != 0
                    && let Some(chrome) = &state.chrome
                    && let Ok(width) = read_text(chrome.width_input).parse()
                {
                    state.change_width(width);
                } else {
                    state.refresh_controls();
                }
                SetFocus(hwnd);
            }
            WM_TIMER if wparam == STATUS_TIMER => {
                KillTimer(hwnd, STATUS_TIMER);
                state.status.clear();
                state.invalidate_status();
            }
            WM_TIMER if wparam == COPY_TIMER => state.reset_copy(),
            WM_FLUSH_WIDTH => state.flush_width(),
            WM_CLOSE if IsWindowEnabled(hwnd) == 0 => return Some((0, Effect::None)),
            _ => return None,
        }
    }
    Some((result, effect))
}

unsafe extern "system" fn child_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    hovering: usize,
) -> LRESULT {
    unsafe {
        let id = GetDlgCtrlID(hwnd) as usize;
        let parent = GetParent(hwnd);
        let editor = id == EDIT_FIELD;
        let width = id == chrome::WIDTH_FIELD;
        let slider = chrome::action_from_id(id) == Some(Action::Stroke);
        if message == WM_ERASEBKGND && chrome::action_from_id(id).is_some() {
            return 1;
        }
        match message {
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(child_proc), 1);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                if editor || width {
                    if wparam == VK_ESCAPE as usize
                        || (wparam == VK_RETURN as usize && !(editor && key_down(VK_SHIFT)))
                    {
                        SendMessageW(
                            parent,
                            if editor {
                                WM_EDIT_FINISH
                            } else {
                                WM_WIDTH_FINISH
                            },
                            usize::from(wparam == VK_RETURN as usize),
                            0,
                        );
                        return 0;
                    }
                    if wparam == VK_TAB as usize && !editor {
                        SendMessageW(parent, WM_EDITOR_KEY, wparam, lparam);
                        return 0;
                    }
                } else if wparam == VK_RETURN as usize {
                    SendMessageW(hwnd, BM_CLICK, 0, 0);
                    return 0;
                } else if slider && matches!(wparam as u16, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) {
                    let action = if matches!(wparam as u16, VK_LEFT | VK_DOWN) {
                        Action::WidthDown
                    } else {
                        Action::WidthUp
                    };
                    let id = (1000..1043)
                        .find(|&id| chrome::action_from_id(id) == Some(action))
                        .unwrap_or_default();
                    SendMessageW(parent, WM_COMMAND, id, 0);
                    return 0;
                } else if SendMessageW(parent, WM_EDITOR_KEY, wparam, lparam) != 0 {
                    return 0;
                }
            }
            WM_CHAR
                if (editor || width)
                    && (wparam == VK_ESCAPE as usize
                        || (width && wparam == VK_TAB as usize)
                        || (wparam == VK_RETURN as usize && !(editor && key_down(VK_SHIFT)))) =>
            {
                return 0;
            }
            WM_CHAR
                if !editor
                    && !width
                    && (wparam == VK_RETURN as usize || wparam == VK_TAB as usize) =>
            {
                return 0;
            }
            WM_MOUSEMOVE if !editor && !width && hovering == 0 => {
                let mut tracker = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tracker) != 0 {
                    SetWindowSubclass(hwnd, Some(child_proc), 1, 1);
                }
                InvalidateRect(hwnd, null(), 0);
            }
            WM_MOUSELEAVE if hovering != 0 => {
                SetWindowSubclass(hwnd, Some(child_proc), 1, 0);
                InvalidateRect(hwnd, null(), 0);
            }
            WM_CAPTURECHANGED if slider => {
                InvalidateRect(hwnd, null(), 0);
            }
            WM_SETFOCUS | WM_KILLFOCUS if width => {
                let mut field = RECT::default();
                GetWindowRect(hwnd, &mut field);
                MapWindowPoints(null_mut(), parent, (&mut field as *mut RECT).cast(), 2);
                let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
                let frame = chrome::box_rect(chrome::rect_area(field).inflate(4.0 * scale));
                InvalidateRect(parent, &frame, 0);
            }
            WM_MOUSEWHEEL if chrome::action_from_id(id) == Some(Action::Custom) => {
                return SendMessageW(parent, message, wparam, lparam);
            }
            _ => {}
        }
        if slider && message == WM_CAPTURECHANGED {
            SendMessageW(parent, WM_WIDTH_SLIDER, 0, 0);
        }
        if slider
            && (message == WM_LBUTTONDOWN
                || message == WM_LBUTTONUP
                || (message == WM_MOUSEMOVE && GetCapture() == hwnd))
        {
            if message == WM_LBUTTONDOWN {
                SetFocus(hwnd);
                SetCapture(hwnd);
            }
            let mut r = RECT::default();
            GetClientRect(hwnd, &mut r);
            let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
            let inset = chrome::stroke_inset(scale);
            let value = (49.0
                * ((location(lparam).X - inset) / (r.right as f32 - inset * 2.0).max(1.0))
                    .clamp(0.0, 1.0))
            .round() as usize
                + 1;
            SendMessageW(
                parent,
                WM_WIDTH_SLIDER,
                value,
                isize::from(message == WM_LBUTTONUP),
            );
            if message == WM_LBUTTONUP {
                ReleaseCapture();
            }
            return 0;
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_sheet_uses_seasonal_dark_paper_and_respects_system_contrast() {
        for (i, season) in crate::seasons::KEYS.iter().enumerate() {
            let mut theme = Theme::from_config(&json!({"season":season,"theme":"dark"}));
            if !theme.high_contrast {
                assert_eq!(blank_color(theme), crate::seasons::COLORS[2 * i + 1][1]);
                let [_, r, g, b] = theme.panel.to_be_bytes();
                let canvas = blank_canvas(theme);
                assert_eq!(canvas.dimensions(), (1280, 720));
                assert_eq!(canvas.get_pixel(0, 0).0, [r, g, b, 255]);
                assert_eq!(canvas.get_pixel(1279, 719).0, [r, g, b, 255]);
                theme.dark = false;
                assert_eq!(blank_color(theme), 0xffffff);
            }
            theme.high_contrast = true;
            theme.window = 0x123456;
            assert_eq!(blank_color(theme), 0x123456);
        }
    }

    #[test]
    fn paste_only_targets_an_untouched_tray_canvas() {
        assert!(graphics::initialize());
        let canvas = || RgbaImage::new(24, 24);
        let mut state = State::new(Source::Blank).unwrap();
        let paste =
            |s: &mut State| matches!(s.key(u32::from(b'V'), MOD_CONTROL), Some(Effect::Paste));
        assert!(paste(&mut state));
        state.crop = Some(Area::new(1., 2., 3., 4.));
        assert!(!paste(&mut state));
        state.crop = None;
        state.doc.commit(vec![]);
        assert!(!paste(&mut state));
        assert!(state.doc.undo());
        assert!(!paste(&mut state)); // Redo history must not be discarded.
        assert!(!paste(
            &mut State::new(Source::Image(canvas(), None)).unwrap()
        ));
        assert!(!paste(
            &mut State::new(Source::Recovery(canvas(), "recovery.png".into())).unwrap()
        ));
    }

    #[test]
    fn editor_markers_and_styles_share_undo_without_changing_the_capture_name() {
        assert!(graphics::initialize() && register());
        let name = PathBuf::from("Screenshot_Test_2027-01-02_110347.png");
        let image = RgbaImage::from_pixel(300, 200, image::Rgba([40, 90, 180, 255]));
        let mut state = Some(State::new(Source::Image(image, Some(name.clone()))).unwrap());
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                CLASS,
                w!("Marker test"),
                WS_POPUP,
                0,
                0,
                1180,
                740,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                (&mut state as *mut Option<State>).cast(),
            );
            assert!(!hwnd.is_null());
            let cell = &*(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<State>);
            {
                let mut s = cell.borrow_mut();
                s.keys.fill_with(|| None);
                assert!(!s.doc.needs_export());
                assert!(matches!(s.key(b'N' as u32, 0), Some(Effect::None)));
                assert_eq!(s.tool, Tool::Number);
                let center = s.image_to_screen(Area::new(150., 100., 0., 0.));
                s.mouse_down(point(center.x, center.y), false);
                assert_eq!(&*s.doc.current().items[0].text, "1");
                assert!(matches!(
                    s.key(b'B' as u32, MOD_CONTROL),
                    Some(Effect::Beautify)
                ));
                for (_, preset) in style::presets().into_iter().take(style::BUILTIN_COUNT) {
                    s.style_document(Some(preset.clone())).unwrap();
                    let size = s.doc.current().output_area();
                    assert!(size.width > 300. && s.doc.current().items.len() == 1);
                    s.style_document(Some(preset)).unwrap();
                    assert_eq!(size, s.doc.current().output_area());
                    let screen = s.image_to_screen(Area::new(150., 100., 0., 0.));
                    let mapped = s.to_image(screen.top_left());
                    assert!((mapped.X - 150.).abs() < 0.01 && (mapped.Y - 100.).abs() < 0.01);
                    s.undo(false);
                    assert_eq!(s.doc.current().output_area().width, 300.);
                    assert_eq!(s.doc.current().items.len(), 1);
                }
                s.undo(true);
                assert!(s.doc.current().output_area().width > 300. && s.doc.needs_export());
                assert_eq!(s.filename.as_ref(), Some(&name));
            }
            DestroyWindow(hwnd);
        }
    }

    #[test]
    fn ctrl_v_pastes_png_into_the_same_hidden_editor() {
        assert!(graphics::initialize() && register());
        let mut state = Some(State::new(Source::Blank).unwrap());
        unsafe {
            // Use the real editor procedure with a hidden window and simulated clipboard results.
            let hwnd = CreateWindowExW(
                0,
                CLASS,
                w!("Paste test"),
                WS_POPUP,
                0,
                0,
                1180,
                740,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                (&mut state as *mut Option<State>).cast(),
            );
            assert!(!hwnd.is_null());
            let cell = &*(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<State>);
            // Only change key state on the test thread. The test clipboard
            // supplies PNG bytes without touching the user's clipboard.
            let mut old = [0u8; 256];
            assert_ne!(GetKeyboardState(old.as_mut_ptr()), 0);
            let mut keys = [0u8; 256];
            keys[VK_CONTROL as usize] = 128;
            let paste = |data| {
                crate::capture::TEST_CLIPBOARD.set(Some(data));
                assert_ne!(SetKeyboardState(keys.as_ptr()), 0);
                SendMessageW(hwnd, WM_KEYDOWN, b'V' as usize, 1);
                SetKeyboardState(old.as_ptr());
            };
            let dark = Theme::from_config(&json!({"theme":"dark","season":"noel"}));
            let light = Theme::new(false);
            for theme in [light, dark] {
                cell.borrow_mut().set_theme(theme);
                let s = cell.borrow();
                let [_, r, g, b] = blank_color(theme).to_be_bytes();
                assert_eq!(
                    s.doc.current().base.bgra().get_pixel(512, 320).0,
                    [b, g, r, 255]
                );
                assert!(s.can_paste());
            }
            paste(vec![0; 8]);
            assert!(cell.borrow().can_paste());
            assert!(crate::capture::TEST_CLIPBOARD.take().is_none());
            let image = RgbaImage::from_pixel(61, 38, image::Rgba([145, 92, 18, 127]));
            paste(crate::settings::encode_png(&image).unwrap());
            cell.borrow_mut().set_theme(light);
            {
                let state = cell.borrow();
                let pixels = state.doc.current().base.bgra();
                assert_eq!(pixels.dimensions(), image.dimensions());
                assert_eq!(pixels.get_pixel(19, 27).0, [18, 92, 145, 127]);
                assert!(state.doc.needs_export() && state.fit && !state.can_paste());
                assert!(state.filename.is_none() && state.status.contains("Ctrl+S"));
            }
            paste(vec![0; 8]);
            assert!(crate::capture::TEST_CLIPBOARD.take().is_some());
            assert!(DestroyWindow(hwnd) != 0);
        }
    }

    #[test]
    fn copy_button_tracks_result_and_resets_without_touching_the_clipboard() {
        assert!(graphics::initialize() && register());
        let mut state = Some(
            State::new(Source::Recovery(
                RgbaImage::new(24, 24),
                "recovery.png".into(),
            ))
            .unwrap(),
        );
        unsafe {
            // Use the real editor procedure with a hidden window and simulated clipboard results.
            let hwnd = CreateWindowExW(
                0,
                CLASS,
                w!("Copy test"),
                WS_POPUP,
                0,
                0,
                1180,
                740,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                (&mut state as *mut Option<State>).cast(),
            );
            assert!(!hwnd.is_null());
            let cell = &*(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<State>);
            let button = GetDlgItem(hwnd, 1002);
            assert_eq!(read_text(button), "Sao chép");
            cell.borrow_mut().finish_copy(Err("busy".into()));
            assert!(cell.borrow().doc.needs_export());
            assert_eq!(read_text(button), "Thử lại");
            cell.borrow_mut().finish_copy(Ok(()));
            assert!(!cell.borrow().doc.needs_export());
            assert_eq!(read_text(button), "Đã chép");
            cell.borrow_mut().finish_copy(Ok(()));
            SendMessageW(hwnd, WM_TIMER, COPY_TIMER, 0);
            assert_eq!(read_text(button), "Sao chép");
            assert!(DestroyWindow(hwnd) != 0);
        }
    }
}
