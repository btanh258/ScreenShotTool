use std::ptr::{null, null_mut};

use serde_json::Value;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_GRAYED, ODS_SELECTED, ODT_MENU,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::startup::State;
use super::theme::{self, Theme, scale};
use super::wide;
use crate::capture::placement;
use crate::icons::{self, Icon};

pub(super) const CAPTURE: u32 = 101;
pub(super) const DELAY_3: u32 = 103;
pub(super) const DELAY_5: u32 = 105;
pub(super) const DELAY_10: u32 = 110;
pub(super) const STARTUP: u32 = 201;
pub(super) const OPEN: u32 = 202;
pub(super) const CLEAR: u32 = 203;
pub(super) const UPDATE: u32 = 204;
pub(super) const ABOUT: u32 = 205;
pub(super) const EXIT: u32 = 206;
pub(super) const TOAST_POSITION: u32 = 210;
pub(super) const TOAST_CUSTOM: u32 = TOAST_POSITION + placement::CORNERS.len() as u32;
pub(super) const RECENT: u32 = 300;

#[derive(Clone, Copy)]
struct Fonts {
    label: HFONT,
    primary: HFONT,
    key: HFONT,
}

impl Fonts {
    fn new(dpi: u32) -> Self {
        Self {
            label: theme::font(13, FW_NORMAL as i32, dpi),
            primary: theme::font(13, FW_SEMIBOLD as i32, dpi),
            key: theme::font(12, FW_NORMAL as i32, dpi),
        }
    }
}

struct Row {
    label: String,
    key: String,
    icon: Option<Icon>,
    fonts: Fonts,
    theme: Theme,
    dpi: u32,
    submenu: bool,
    separator: bool,
}

impl Row {
    fn primary(&self) -> bool {
        !self.key.is_empty()
    }

    fn label_font(&self) -> HFONT {
        if self.primary() {
            self.fonts.primary
        } else {
            self.fonts.label
        }
    }

    fn key_width(&self, dc: HDC) -> i32 {
        if self.key.is_empty() {
            return 0;
        }
        let old = unsafe { SelectObject(dc, self.fonts.key) };
        let width = theme::text_width(dc, &self.key) + scale(14, self.dpi);
        unsafe { SelectObject(dc, old) };
        width.min(scale(140, self.dpi))
    }
}

struct Menu {
    handle: HMENU,
    theme: Theme,
    background: HBRUSH,
    dpi: u32,
    fonts: Fonts,
    // Windows stores each row's address for drawing while TrackPopupMenu pumps messages.
    #[expect(clippy::vec_box)]
    rows: Vec<Box<Row>>,
}

impl Menu {
    fn new(theme: Theme, dpi: u32) -> Self {
        let background = unsafe { CreateSolidBrush(theme.window) };
        let mut menu = Self {
            handle: null_mut(),
            theme,
            background,
            dpi,
            fonts: Fonts::new(dpi),
            rows: Vec::new(),
        };
        menu.handle = menu.popup();
        menu
    }

    fn popup(&self) -> HMENU {
        let handle = unsafe { CreatePopupMenu() };
        let info = MENUINFO {
            cbSize: std::mem::size_of::<MENUINFO>() as u32,
            fMask: MIM_BACKGROUND | MIM_STYLE,
            dwStyle: MNS_NOCHECK,
            hbrBack: self.background,
            ..Default::default()
        };
        unsafe { SetMenuInfo(handle, &info) };
        handle
    }

    fn item(&mut self, handle: HMENU, id: u32, label: &str, icon: Option<Icon>) {
        self.insert(handle, id, label, "", icon, null_mut());
    }

    fn insert(
        &mut self,
        handle: HMENU,
        id: u32,
        label: &str,
        key: &str,
        icon: Option<Icon>,
        submenu: HMENU,
    ) {
        let mut text = wide(label);
        let separator = label.is_empty();
        self.rows.push(Box::new(Row {
            label: label.to_owned(),
            key: key.to_owned(),
            icon,
            fonts: self.fonts,
            theme: self.theme,
            dpi: self.dpi,
            submenu: !submenu.is_null(),
            separator,
        }));
        let row = &**self.rows.last().unwrap();
        let item = MENUITEMINFOW {
            cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE
                | MIIM_ID
                | MIIM_DATA
                | MIIM_STRING
                | MIIM_STATE
                | if submenu.is_null() { 0 } else { MIIM_SUBMENU },
            fType: MFT_OWNERDRAW,
            fState: if id == 0 && submenu.is_null() {
                MFS_DISABLED
            } else {
                MFS_ENABLED
            },
            wID: id,
            hSubMenu: submenu,
            dwItemData: row as *const Row as usize,
            dwTypeData: text.as_mut_ptr(),
            ..Default::default()
        };
        if unsafe { InsertMenuItemW(handle, u32::MAX, 1, &item) } == 0 && !submenu.is_null() {
            unsafe { DestroyMenu(submenu) };
        }
    }

    fn separator(&mut self, handle: HMENU) {
        self.item(handle, 0, "", None);
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.handle);
            DeleteObject(self.background);
            DeleteObject(self.fonts.label);
            DeleteObject(self.fonts.primary);
            DeleteObject(self.fonts.key);
        }
    }
}

pub(super) fn select(
    owner: HWND,
    point: POINT,
    config: &Value,
    shortcut: &str,
    startup: State,
    files: &[std::path::PathBuf],
) -> u32 {
    let mut dpi = 96;
    let mut vertical_dpi = 96;
    unsafe {
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical_dpi);
    }
    let mut menu = Menu::new(Theme::from_config(config), dpi.max(96));
    let root = menu.handle;
    menu.insert(
        root,
        CAPTURE,
        "Chụp màn hình",
        shortcut,
        Some(Icon::Capture),
        null_mut(),
    );
    let delay = menu.popup();
    menu.item(delay, CAPTURE, "Ngay lập tức", Some(Icon::Capture));
    menu.item(delay, DELAY_3, "3 giây", None);
    menu.item(delay, DELAY_5, "5 giây", None);
    menu.item(delay, DELAY_10, "10 giây", None);
    menu.insert(root, 0, "Chụp sau", "", Some(Icon::Clock), delay);
    let position = menu.popup();
    let selected = placement::selected(config);
    for (index, (key, label)) in placement::CORNERS.into_iter().enumerate() {
        menu.item(
            position,
            TOAST_POSITION + index as u32,
            label,
            (selected == key).then_some(Icon::Check),
        );
    }
    menu.separator(position);
    if placement::has_custom(config) {
        menu.item(
            position,
            TOAST_CUSTOM,
            "Vị trí tùy chỉnh",
            (selected == "custom").then_some(Icon::Check),
        );
    } else {
        menu.item(position, 0, "Kéo thông báo để đổi vị trí", None);
    }
    menu.insert(root, 0, "Vị trí thông báo", "", Some(Icon::Fit), position);
    let startup_title = if startup == State::DisabledByWindows {
        "Khởi động cùng Windows (đã tắt trong Cài đặt)"
    } else {
        "Khởi động cùng Windows"
    };
    let startup_icon = match startup {
        State::Enabled => Icon::Check,
        State::DisabledByWindows => Icon::Minus,
        State::Unregistered => Icon::Power,
    };
    menu.item(root, STARTUP, startup_title, Some(startup_icon));
    menu.separator(root);
    menu.item(root, OPEN, "Mở ảnh…", Some(Icon::Open));
    let recent = menu.popup();
    if files.is_empty() {
        menu.item(recent, 0, "(chưa có ảnh nào)", None);
    } else {
        for (index, path) in files.iter().enumerate() {
            let label = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy();
            menu.item(recent, RECENT + index as u32, &label, Some(Icon::Image));
        }
        menu.separator(recent);
        menu.item(recent, CLEAR, "Xóa lịch sử ảnh", Some(Icon::Delete));
    }
    menu.insert(root, 0, "Ảnh gần đây", "", Some(Icon::History), recent);
    menu.separator(root);
    menu.item(root, UPDATE, "Kiểm tra cập nhật", Some(Icon::Refresh));
    menu.item(
        root,
        ABOUT,
        &format!("Giới thiệu (v{})", env!("CARGO_PKG_VERSION")),
        Some(Icon::Info),
    );
    menu.separator(root);
    menu.item(root, EXIT, "Thoát", Some(Icon::Exit));

    unsafe {
        SetForegroundWindow(owner);
        let command = TrackPopupMenu(
            root,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_WORKAREA,
            point.x,
            point.y,
            0,
            owner,
            null(),
        );
        PostMessageW(owner, WM_NULL, 0, 0);
        command as u32
    }
}

pub(super) unsafe fn measure(item: &mut MEASUREITEMSTRUCT) -> bool {
    if item.CtlType != ODT_MENU || item.itemData == 0 {
        return false;
    }
    let row = unsafe { &*(item.itemData as *const Row) };
    let px = |value| scale(value, row.dpi);
    if row.separator {
        item.itemWidth = 0;
        item.itemHeight = px(9) as u32;
        return true;
    }

    let dc = unsafe { GetDC(null_mut()) };
    let old = unsafe { SelectObject(dc, row.label_font()) };
    let label_width = theme::text_width(dc, &row.label);
    let shortcut_width = row.key_width(dc);
    unsafe {
        SelectObject(dc, old);
        ReleaseDC(null_mut(), dc);
    }
    let trailing = if row.primary() {
        px(28) + shortcut_width
    } else if row.submenu {
        px(24)
    } else {
        px(12)
    };
    item.itemWidth = (px(43) + label_width + trailing).clamp(px(145), px(415)) as u32;
    item.itemHeight = px(if row.primary() { 37 } else { 32 }) as u32;
    true
}

pub(super) unsafe fn draw(item: &DRAWITEMSTRUCT) -> bool {
    if item.CtlType != ODT_MENU || item.itemData == 0 {
        return false;
    }
    let row = unsafe { &*(item.itemData as *const Row) };
    let dc = item.hDC;
    let bounds = item.rcItem;
    let px = |value| scale(value, row.dpi);
    let palette = row.theme;
    theme::fill(dc, &bounds, palette.window);
    if row.separator {
        let y = (bounds.top + bounds.bottom) / 2;
        theme::fill(
            dc,
            &RECT {
                left: bounds.left + px(12),
                top: y,
                right: bounds.right - px(12),
                bottom: y + 1,
            },
            palette.line,
        );
        return true;
    }

    let active = item.itemState & ODS_SELECTED != 0;
    if active {
        theme::round_rect(
            dc,
            RECT {
                left: bounds.left + px(4),
                top: bounds.top + px(1),
                right: bounds.right - px(4),
                bottom: bounds.bottom - px(1),
            },
            px(6),
            palette.selection,
            None,
        );
    }
    let disabled = item.itemState & (ODS_DISABLED | ODS_GRAYED) != 0;
    let ink = if disabled {
        palette.muted
    } else if active {
        palette.selection_text
    } else {
        palette.text
    };
    if let Some(icon) = row.icon {
        let slot = RECT {
            left: bounds.left + px(9),
            right: bounds.left + px(35),
            ..bounds
        };
        if row.primary() && !palette.high_contrast && !active && !disabled {
            let middle = (bounds.top + bounds.bottom) / 2;
            theme::round_rect(
                dc,
                RECT {
                    top: middle - px(13),
                    bottom: middle + px(13),
                    ..slot
                },
                px(6),
                palette.selection,
                None,
            );
        }
        let glyph = if active || disabled {
            ink
        } else {
            palette.accent
        };
        icons::draw(dc, icon, slot, px(19), icons::rgb(glyph), icons::rgb(glyph));
    }

    let mut caption = RECT {
        left: bounds.left + px(43),
        right: bounds.right - px(if row.submenu { 24 } else { 12 }),
        ..bounds
    };
    let old = unsafe { SelectObject(dc, row.label_font()) };
    let flags = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX;
    if row.primary() {
        let shortcut_width = row.key_width(dc);
        let middle = (bounds.top + bounds.bottom) / 2;
        let key = RECT {
            left: caption.right - shortcut_width,
            top: middle - px(11),
            right: caption.right,
            bottom: middle + px(11),
        };
        if !palette.high_contrast {
            theme::round_rect(
                dc,
                key,
                px(5),
                if active { palette.hover } else { palette.panel },
                Some(palette.line),
            );
        }
        unsafe { SelectObject(dc, row.fonts.key) };
        theme::draw_text(
            dc,
            RECT {
                left: key.left + px(5),
                right: key.right - px(5),
                ..key
            },
            &row.key,
            if active && !palette.high_contrast {
                palette.text
            } else if active {
                ink
            } else {
                palette.muted
            },
            flags | DT_CENTER,
        );
        unsafe { SelectObject(dc, row.label_font()) };
        caption.right = key.left - px(16);
    }
    theme::draw_text(dc, caption, &row.label, ink, flags);
    if row.submenu && palette.dark {
        // Windows draws the submenu arrow over the owner-drawn row.
        let x = bounds.right - px(11);
        let y = (bounds.top + bounds.bottom) / 2 - px(1);
        theme::round_rect(
            dc,
            RECT {
                left: x - px(7),
                right: x + px(7),
                top: y - px(7),
                bottom: y + px(7),
            },
            px(4),
            palette.line,
            None,
        );
    }
    unsafe { SelectObject(dc, old) };
    true
}
