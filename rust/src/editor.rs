mod canvas;
mod chrome;
mod document;
mod files;
mod graphics;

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
use windows_sys::Win32::UI::Controls::Dialogs::{
    CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW,
};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, EM_LIMITTEXT, EM_SETSEL, WM_MOUSELEAVE};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use canvas::{BaseLayout, CanvasBase};
use chrome::{Action, Chrome, SWATCHES, Theme, colorref, wide};
use document::{Annotation, Area, Document, Point, TOOLS, Tool, draw_bounds, point, stroke_width};
pub(crate) use graphics::initialize as initialize_gdiplus;
use graphics::{Graphics, Raster};

const CLASS: *const u16 = w!("ScreenShotToolRustEditor");
const WM_SYNC: u32 = WM_APP + 100;
const WM_EDITOR_KEY: u32 = WM_APP + 101;
const WM_EDIT_FINISH: u32 = WM_APP + 102;
const WM_WIDTH_SLIDER: u32 = WM_APP + 103;
const WM_WIDTH_FINISH: u32 = WM_APP + 104;
const EDIT_FIELD: usize = 2100;
const STATUS_TIMER: usize = 1;

thread_local! { static WINDOWS: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) }; }

pub fn open(image: RgbaImage) -> Result<(), String> {
    open_named(image, None)
}

pub fn open_named(image: RgbaImage, name: Option<PathBuf>) -> Result<(), String> {
    if image.width() == 0 || image.height() == 0 {
        return Err("Ảnh trống.".into());
    }
    if !graphics::initialize() || !register() {
        return Err("Không thể khởi tạo trình chỉnh sửa ảnh.".into());
    }
    let state = State::new(Document::new(image)?, name);
    let title = wide(&state.window_title());
    let mut state = Some(state);
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            CLASS,
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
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
    }
    Ok(())
}

fn register() -> bool {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    *REGISTERED.get_or_init(|| unsafe {
        let instance = GetModuleHandleW(null());
        let icon = LoadIconW(instance, 1usize as *const u16);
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

struct PaintBuffer {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    size: (i32, i32),
}

impl PaintBuffer {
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

struct State {
    hwnd: HWND,
    chrome: Option<Chrome>,
    theme: Theme,
    draw_brush: HBRUSH,
    paint_buffer: Option<PaintBuffer>,
    canvas_base: RefCell<CanvasBase>,
    doc: Document,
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
    custom_colors: [u32; 16],
    slider_start: Option<i32>,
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
    fn new(doc: Document, filename: Option<PathBuf>) -> Self {
        let theme = Theme::new(crate::settings::dark_theme());
        let mut state = Self {
            hwnd: null_mut(),
            chrome: None,
            theme,
            draw_brush: unsafe { CreateSolidBrush(colorref(theme.input)) },
            paint_buffer: None,
            canvas_base: RefCell::default(),
            doc,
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
            custom_colors: [0; 16],
            slider_start: None,
        };
        state.load_preferences();
        state
    }

    fn load_preferences(&mut self) {
        let settings = crate::settings::load();
        if let Some(value) = settings["color"].as_str().and_then(read_color) {
            self.color = value;
        }
        let width = settings["width"]
            .as_i64()
            .or_else(|| settings["width"].as_str()?.parse().ok())
            .unwrap_or(4);
        self.width = width.clamp(1, 50) as i32;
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
            self.set_theme(crate::settings::dark_theme());
            self.refresh_controls();
        }
    }

    fn set_theme(&mut self, dark: bool) {
        let previous = self.theme;
        self.theme = Theme::new(dark);
        self.theme.apply(self.hwnd);
        if (previous.dark != self.theme.dark || previous.high_contrast != self.theme.high_contrast)
            && let Some(chrome) = &self.chrome
        {
            chrome.theme_scrollbars(self.theme);
        }
        unsafe {
            DeleteObject(self.draw_brush);
            self.draw_brush = CreateSolidBrush(colorref(self.theme.input));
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
        let area = self.doc.area();
        if self.fit {
            self.zoom = (view.width / area.width)
                .min(view.height / area.height)
                .clamp(0.02, 1.0);
        }
        let width = (area.width * self.zoom).round();
        let height = (area.height * self.zoom).round();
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
            (view.x + (view.width - width).max(0.0) / 2.0 - self.scroll.X).round(),
            (view.y + (view.height - height).max(0.0) / 2.0 - self.scroll.Y).round(),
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
        self.zoom = zoom.clamp(0.02, 16.0);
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

    fn feedback(&mut self, message: String) {
        self.status = message;
        unsafe {
            SetTimer(self.hwnd, STATUS_TIMER, 2600, None);
        }
        self.invalidate();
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
            self.invalidate_area(area);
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
        if self.tool.draws() {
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

    fn change_width(&mut self, width: i32) {
        let width = width.clamp(1, 50);
        if self.width == width {
            self.refresh_controls();
            return;
        }
        self.width = width;
        if let Some(edit) = &mut self.text {
            edit.value.set_width(width);
            self.position_text();
        } else {
            self.update_selected(|item| item.set_width(width));
        }
        self.save_preference("width", json!(width));
        self.refresh_controls();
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

    fn wheel(&mut self, screen: Point, steps: i32) {
        let Some(chrome) = &mut self.chrome else {
            return;
        };
        if chrome.layout.dock.is_some_and(|dock| dock.contains(screen)) {
            chrome.scroll(
                chrome.panel_scroll - steps * (46.0 * chrome.scale) as i32,
                false,
            );
        } else if chrome.layout.rail.contains(screen) {
            chrome.scroll(
                chrome.rail_scroll - steps * (chrome::TOOL_ROW_PITCH * chrome.scale) as i32,
                true,
            );
        } else if modifiers() & MOD_CONTROL != 0 {
            self.set_zoom(self.zoom * 1.25_f32.powi(steps), screen);
        } else if modifiers() & MOD_SHIFT != 0 {
            self.scroll.X -= steps as f32 * 60.0 * self.scale();
            self.layout_canvas();
        } else {
            self.change_width(self.width + steps);
        }
        self.invalidate();
    }

    fn slider(&mut self, width: i32, done: bool) {
        self.slider_start.get_or_insert(self.width);
        self.width = width;
        if done {
            self.width = self.slider_start.take().unwrap_or(width);
            self.change_width(width);
        } else {
            self.refresh_controls();
        }
    }

    fn scroll(&mut self, scroll: HWND, operation: i32) {
        let Some(chrome) = &mut self.chrome else {
            return;
        };
        let step = (25.0 * chrome.scale) as i32;
        if scroll == chrome.dock_scroll {
            chrome.scroll(
                chrome::scroll_position(scroll, operation, chrome.panel_scroll, step),
                false,
            );
        } else {
            let axis = if scroll == chrome.horizontal {
                &mut self.scroll.X
            } else {
                &mut self.scroll.Y
            };
            *axis = chrome::scroll_position(scroll, operation, *axis as i32, step) as f32;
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
            Action::Save | Action::Copy | Action::Pin => {
                self.finish_text(true);
                return match graphics::render(self.doc.current()) {
                    Ok(image) => Effect::Export(action, image, self.filename.clone()),
                    Err(error) => Effect::Error("Không thể kết xuất ảnh", error),
                };
            }
            Action::Theme => {
                let dark = !self.theme.dark;
                self.set_theme(dark);
                self.save_preference("theme", json!(if dark { "dark" } else { "light" }));
            }
            Action::Inspector | Action::ClosePanel => self.toggle_inspector(),
            Action::About => return Effect::About,
            Action::Shortcuts => return Effect::Shortcuts,
            Action::Undo | Action::Redo => self.undo(action == Action::Redo),
            Action::Stroke => {}
            Action::WidthDown => self.change_width(self.width - 1),
            Action::WidthUp => self.change_width(self.width + 1),
            Action::Color(index) => self.change_color(SWATCHES[index]),
            Action::Random => {
                let state = unsafe { GetTickCount() }
                    .wrapping_mul(1664525)
                    .wrapping_add(1013904223);
                self.change_color(state >> 8);
            }
            Action::Custom => return Effect::Color(self.color, self.custom_colors),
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

    fn replace_image(&mut self, image: RgbaImage, name: PathBuf) -> Result<(), String> {
        let document = Document::new(image)?;
        self.clear_selection();
        self.doc = document;
        self.filename = Some(name);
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
        for (index, entry) in self.keys.iter().enumerate() {
            if entry
                .as_ref()
                .is_some_and(|k| k.key == key && k.modifiers == mode)
            {
                match index {
                    0 => self.undo(false),
                    1 => self.undo(true),
                    2 => {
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
                if self
                    .paint_buffer
                    .as_ref()
                    .is_none_or(|buffer| buffer.size != size)
                {
                    self.paint_buffer = PaintBuffer::new(dc, size);
                }
                let region = if has_region { update } else { null_mut() };
                if let Some(buffer) = &self.paint_buffer {
                    SelectClipRgn(buffer.dc, region);
                    IntersectClipRect(buffer.dc, r.left, r.top, r.right, r.bottom);
                    self.draw(buffer.dc, chrome, region);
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
                    self.draw(dc, chrome, region);
                }
            }
            EndPaint(self.hwnd, &paint);
            if !update.is_null() {
                DeleteObject(update);
            }
        }
    }

    fn draw(&self, dc: HDC, chrome: &Chrome, update: HRGN) {
        let layout = &chrome.layout;
        let s = chrome.scale;
        let theme = self.theme;
        chrome::fill(dc, layout.all, theme.window);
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
        chrome::fill(
            dc,
            Area::new(0.0, layout.status.y, layout.all.width, s),
            theme.line,
        );
        let title = self
            .filename
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy());
        let title = title.as_deref().unwrap_or("ScreenShotTool");
        let zoom = format!("{}%", (self.zoom * 100.0).round() as i32);
        let area = self.doc.area();
        let mut metrics = format!(
            "{} × {} px  ·  {zoom}",
            area.width as u32, area.height as u32
        );
        if let Some(p) = self.cursor {
            metrics.push_str(&format!("  ·  {}, {}", p.X as i32, p.Y as i32));
        }
        let hint = if self.status.is_empty() {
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
        chrome.chrome_text(
            dc,
            theme,
            title,
            &format!("{} / {}", self.doc.position + 1, self.doc.len()),
            &zoom,
            (hint, &metrics),
        );
    }

    fn draw_canvas(&self, dc: HDC, update: HRGN) {
        let area = self.doc.area();
        let screen_area = self.image_to_screen(area);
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
        let snapshot = self.doc.current();
        self.canvas_base.borrow_mut().draw(
            dc,
            update,
            dirty,
            &snapshot.base,
            BaseLayout::new(screen_area, clipped, self.zoom, theme, self.scale()),
        );
        let Some(g) = Graphics::from_dc(dc) else {
            return;
        };
        g.clip(clipped);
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
    About,
    Shortcuts,
    Export(Action, RgbaImage, Option<PathBuf>),
    Color(u32, [u32; 16]),
    Error(&'static str, String),
}

fn run_effect(hwnd: HWND, cell: &RefCell<State>, effect: Effect) {
    match effect {
        Effect::None => {}
        Effect::Open => {
            if let Some(path) = crate::tray::choose_image(hwnd) {
                let result = crate::tray::load_image(&path)
                    .and_then(|image| cell.borrow_mut().replace_image(image, path));
                if let Err(error) = result {
                    crate::tray::message(hwnd, "Không mở được ảnh", &error);
                }
            }
        }
        Effect::About => crate::tray::show_about(hwnd),
        Effect::Shortcuts => {
            crate::tray::edit_shortcuts(hwnd);
            cell.borrow_mut().load_preferences();
            WINDOWS.with(|windows| {
                for &window in windows.borrow().iter() {
                    if window != hwnd {
                        unsafe {
                            PostMessageW(window, WM_SYNC, 0, 0);
                        }
                    }
                }
            });
        }
        Effect::Export(action, image, name) => {
            let status = match action {
                Action::Save => match files::choose_save(hwnd, name.as_deref()) {
                    Ok(Some(path)) => files::save(&image, &path).map(|()| {
                        format!(
                            "Đã lưu {}",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        )
                    }),
                    Ok(None) => return,
                    Err(error) => Err(error),
                },
                Action::Copy => {
                    crate::capture::copy_image(&image).map(|()| "Đã sao chép ảnh".into())
                }
                Action::Pin => crate::capture::pin(image).map(|()| "Đã ghim ảnh".into()),
                _ => return,
            };
            match status {
                Ok(message) => cell.borrow_mut().feedback(message),
                Err(error) => crate::tray::message(
                    hwnd,
                    match action {
                        Action::Save => "Không lưu được ảnh",
                        Action::Pin => "Không ghim được ảnh",
                        _ => "Không sao chép được ảnh",
                    },
                    &error,
                ),
            }
        }
        Effect::Color(color, mut palette) => {
            let mut options = CHOOSECOLORW {
                lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
                hwndOwner: hwnd,
                rgbResult: colorref(color),
                lpCustColors: palette.as_mut_ptr(),
                Flags: CC_FULLOPEN | CC_RGBINIT,
                ..Default::default()
            };
            if unsafe { ChooseColorW(&mut options) } != 0 {
                let mut state = cell.borrow_mut();
                state.custom_colors = palette;
                state.change_color(chrome::rgb(options.rgbResult));
            }
        }
        Effect::Error(title, error) => crate::tray::message(hwnd, title, &error),
    }
}

fn read_color(value: &str) -> Option<u32> {
    let value = value.strip_prefix('#')?;
    if value.len() == 3 {
        let base = u32::from_str_radix(value, 16).ok()?;
        return Some(((base & 0xf00) * 0x1100) | ((base & 0xf0) * 0x110) | ((base & 0xf) * 0x11));
    }
    (value.len() == 6)
        .then(|| u32::from_str_radix(value, 16).ok())
        .flatten()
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
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(raw));
            WINDOWS.with(|windows| windows.borrow_mut().retain(|&window| window != hwnd));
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
                WINDOWS.with(|windows| windows.borrow_mut().push(hwnd));
                state.layout();
                state.refresh_controls();
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYNC => state.load_preferences(),
            WM_ACTIVATE if wparam & 0xffff != WA_INACTIVE as usize => {
                state.load_preferences();
                return None;
            }
            WM_GETMINMAXINFO => {
                if lparam != 0 {
                    let info = &mut *(lparam as *mut MINMAXINFO);
                    let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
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
            WM_SIZE if wparam != SIZE_MINIMIZED as usize => state.layout(),
            WM_ERASEBKGND => result = 1,
            WM_PAINT => state.paint(),
            WM_DRAWITEM => {
                if let Some(chrome) = &state.chrome {
                    let draw = &*(lparam as *const DRAWITEMSTRUCT);
                    chrome.draw_button(
                        draw,
                        state.theme,
                        state.tool,
                        state.color,
                        state.width,
                        state.current_background(),
                    );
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
            WM_MOUSEWHEEL => state.wheel(
                hwnd_at(hwnd, lparam),
                ((wparam >> 16) as i16 as i32 / 120).clamp(-8, 8),
            ),
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                state.drag = None;
                state.invalidate();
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
                state.scroll(lparam as HWND, wparam as u16 as i32)
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_EDITOR_KEY => {
                effect = state.key(wparam as u32, modifiers())?;
                result = 1;
            }
            WM_EDIT_FINISH => state.finish_text(wparam != 0),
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
                state.invalidate();
            }
            WM_CLOSE => return None,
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
                let direction = ((wparam >> 16) as i16).signum() as i32;
                let raw = GetWindowLongPtrW(parent, GWLP_USERDATA) as *const RefCell<State>;
                if let Some(cell) = raw.as_ref()
                    && let Ok(mut state) = cell.try_borrow_mut()
                {
                    let previous = SWATCHES
                        .iter()
                        .position(|&color| color == state.color)
                        .unwrap_or(0);
                    let next =
                        (previous as i32 + direction).rem_euclid(SWATCHES.len() as i32) as usize;
                    state.change_color(SWATCHES[next]);
                }
                return 0;
            }
            _ => {}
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
