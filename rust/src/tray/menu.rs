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
pub(super) const TOGGLE_TOAST: u32 = 207;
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
            label: theme::font(15, FW_NORMAL as i32, dpi),
            primary: theme::font(15, FW_SEMIBOLD as i32, dpi),
            key: theme::font(13, FW_NORMAL as i32, dpi),
        }
    }
}

enum Trailing {
    None,
    Shortcut(String),
    Switch(bool),
    Position { checked: bool, enabled: bool },
}

impl Trailing {
    fn checked(&self) -> bool {
        matches!(
            self,
            Self::Switch(true) | Self::Position { checked: true, .. }
        )
    }

    fn disabled(&self) -> bool {
        matches!(self, Self::Position { enabled: false, .. })
    }
}

struct Row {
    label: String,
    trailing: Trailing,
    icon: Option<Icon>,
    fonts: Fonts,
    theme: Theme,
    dpi: u32,
    submenu: bool,
    separator: bool,
}

impl Row {
    fn label_font(&self) -> HFONT {
        if matches!(self.trailing, Trailing::Shortcut(_) | Trailing::Switch(_))
            || self.trailing.checked()
        {
            self.fonts.primary
        } else {
            self.fonts.label
        }
    }

    fn key_width(&self, dc: HDC) -> i32 {
        let Trailing::Shortcut(key) = &self.trailing else {
            return 0;
        };
        let old = unsafe { SelectObject(dc, self.fonts.key) };
        let width = theme::text_width(dc, key) + scale(14, self.dpi);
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
        self.insert(handle, id, label, Trailing::None, icon, null_mut());
    }

    fn insert(
        &mut self,
        handle: HMENU,
        id: u32,
        label: &str,
        trailing: Trailing,
        icon: Option<Icon>,
        submenu: HMENU,
    ) {
        let mut text = wide(label);
        let separator = label.is_empty();
        self.rows.push(Box::new(Row {
            label: label.to_owned(),
            trailing,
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
            fState: (if (id == 0 && submenu.is_null()) || row.trailing.disabled() {
                MFS_DISABLED
            } else {
                MFS_ENABLED
            }) | if row.trailing.checked() {
                MFS_CHECKED
            } else {
                0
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

    fn add_toast_positions(&mut self, config: &Value) {
        let menu = self.popup();
        let enabled = crate::capture::toast_enabled(config);
        let selected = placement::selected(config);
        self.insert(
            menu,
            TOGGLE_TOAST,
            "Hiện thông báo sau khi chụp",
            Trailing::Switch(enabled),
            Some(Icon::Bell),
            null_mut(),
        );
        self.separator(menu);
        for (index, (key, label)) in placement::CORNERS.into_iter().enumerate() {
            self.insert(
                menu,
                TOAST_POSITION + index as u32,
                label,
                Trailing::Position {
                    checked: selected == key,
                    enabled,
                },
                Some(Icon::ToastCorner {
                    right: key.ends_with("_right"),
                    bottom: key.starts_with("bottom_"),
                }),
                null_mut(),
            );
        }
        self.separator(menu);
        self.insert(
            menu,
            TOAST_CUSTOM,
            "Vị trí tùy chỉnh",
            Trailing::Position {
                checked: selected == "custom",
                enabled: enabled && placement::has_custom(config),
            },
            Some(Icon::Move),
            null_mut(),
        );
        self.insert(
            self.handle,
            0,
            "Vị trí thông báo",
            Trailing::None,
            Some(Icon::Bell),
            menu,
        );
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
        Trailing::Shortcut(shortcut.to_owned()),
        Some(Icon::Capture),
        null_mut(),
    );
    let delay = menu.popup();
    menu.item(delay, CAPTURE, "Ngay lập tức", Some(Icon::Capture));
    menu.item(delay, DELAY_3, "3 giây", None);
    menu.item(delay, DELAY_5, "5 giây", None);
    menu.item(delay, DELAY_10, "10 giây", None);
    menu.insert(
        root,
        0,
        "Chụp sau",
        Trailing::None,
        Some(Icon::Clock),
        delay,
    );
    menu.add_toast_positions(config);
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
    menu.insert(
        root,
        0,
        "Ảnh gần đây",
        Trailing::None,
        Some(Icon::History),
        recent,
    );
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
        item.itemHeight = px(11) as u32;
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
    let trailing = match row.trailing {
        Trailing::Shortcut(_) => px(33) + shortcut_width,
        Trailing::Switch(_) => px(68),
        Trailing::Position { .. } => px(46),
        Trailing::None if row.submenu => px(32),
        Trailing::None => px(16),
    };
    let (minimum, height) = match row.trailing {
        Trailing::Shortcut(_) => (268, 42),
        Trailing::Switch(_) => (292, 42),
        _ => (145, 39),
    };
    item.itemWidth = (px(48) + label_width + trailing).clamp(px(minimum), px(470)) as u32;
    item.itemHeight = px(height) as u32;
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

    let disabled = item.itemState & (ODS_DISABLED | ODS_GRAYED) != 0 || row.trailing.disabled();
    let active = !disabled && item.itemState & ODS_SELECTED != 0;
    if active {
        theme::round_rect(
            dc,
            RECT {
                left: bounds.left + px(4),
                top: bounds.top + px(1),
                right: bounds.right - px(4),
                bottom: bounds.bottom - px(1),
            },
            px(7),
            palette.selection,
            None,
        );
    }
    let fade = |color: u32| {
        if palette.high_contrast {
            return palette.muted;
        }
        // Average each COLORREF channel independently.
        ((color & 0xfefefe) >> 1) + ((palette.window & 0xfefefe) >> 1)
    };
    let ink = if disabled {
        fade(palette.text)
    } else if active
        || (!palette.high_contrast
            && matches!(row.trailing, Trailing::Position { checked: true, .. }))
    {
        palette.selection_text
    } else {
        palette.text
    };
    let glyph = if disabled {
        fade(palette.accent)
    } else if active {
        ink
    } else {
        palette.accent
    };
    let glyph = icons::rgb(glyph);
    if let Some(icon) = row.icon {
        let slot = RECT {
            left: bounds.left + px(14),
            right: bounds.left + px(36),
            ..bounds
        };
        icons::draw(dc, icon, slot, px(20), glyph, glyph);
    }

    let mut caption = RECT {
        left: bounds.left + px(48),
        right: bounds.right - px(if row.submenu { 28 } else { 15 }),
        ..bounds
    };
    let old = unsafe { SelectObject(dc, row.label_font()) };
    let flags = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX;
    if let Trailing::Shortcut(shortcut) = &row.trailing {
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
            shortcut,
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
    } else if let Trailing::Switch(on) = row.trailing {
        let track = RECT {
            left: caption.right - px(40),
            right: caption.right,
            ..bounds
        };
        let (color, thumb) = match (palette.high_contrast, on) {
            (true, false) => (ink, ink),
            (true, true) => (
                ink,
                if active {
                    palette.selection
                } else {
                    palette.window
                },
            ),
            (false, false) => (palette.muted, palette.muted),
            (false, true) => (
                palette.accent,
                if palette.dark {
                    palette.window
                } else {
                    palette.input
                },
            ),
        };
        icons::draw_switch(dc, track, px(20), on, icons::rgb(color), icons::rgb(thumb));
        caption.right = track.left - px(10);
    } else if let Trailing::Position { checked: true, .. } = row.trailing {
        let mark = RECT {
            left: caption.right - px(20),
            right: caption.right,
            ..bounds
        };
        icons::draw(dc, Icon::Check, mark, px(18), glyph, glyph);
        caption.right = mark.left - px(10);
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn toast_submenu_keeps_selection_when_disabled() {
        for (enabled, custom) in [(true, false), (true, true), (false, true)] {
            let mut config = json!({
                "theme": "light", "capture_toast_enabled": enabled,
                "toast_position": "custom"
            });
            if custom {
                config["toast_custom_position"] = json!({"monitor":"DISPLAY1", "x":0.4, "y":0.7});
            }
            let mut menu = Menu::new(Theme::from_config(&config), 96);
            menu.add_toast_positions(&config);
            let positions = unsafe { GetSubMenu(menu.handle, 0) };
            assert!(!positions.is_null());
            let state = |id| unsafe { GetMenuState(positions, id, MF_BYCOMMAND) };
            assert_eq!(unsafe { GetMenuItemID(positions, 0) }, TOGGLE_TOAST);
            assert_eq!(state(TOGGLE_TOAST) & MFS_DISABLED, 0);
            assert_eq!(state(TOGGLE_TOAST) & MFS_CHECKED != 0, enabled);
            let selected = if custom {
                TOAST_CUSTOM
            } else {
                TOAST_POSITION + 3
            };
            for id in TOAST_POSITION..=TOAST_CUSTOM {
                assert_eq!(
                    state(id) & MFS_DISABLED != 0,
                    !enabled || (id == TOAST_CUSTOM && !custom)
                );
                assert_eq!(state(id) & MFS_CHECKED != 0, id == selected);
            }
        }
    }
}
