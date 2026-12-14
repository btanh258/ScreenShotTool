use super::native::{Bounds, dpi_for_monitor, scale, work_area};
use crate::settings;
use serde_json::{Value, json};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW,
    MonitorFromRect,
};

const POSITION: &str = "toast_position";
const CUSTOM_POSITION: &str = "toast_custom_position";
const CUSTOM: &str = "custom";
const DEFAULT: &str = "bottom_right";

pub(crate) const CORNERS: [(&str, &str); 4] = [
    ("top_left", "Góc trên bên trái"),
    ("top_right", "Góc trên bên phải"),
    ("bottom_left", "Góc dưới bên trái"),
    (DEFAULT, "Góc dưới bên phải"),
];

struct CustomPosition<'a> {
    monitor: &'a str,
    x: f64,
    y: f64,
}

fn custom_position(config: &Value) -> Option<CustomPosition<'_>> {
    let custom = &config[CUSTOM_POSITION];
    let monitor = custom["monitor"].as_str()?;
    let x = custom["x"].as_f64()?;
    let y = custom["y"].as_f64()?;
    if monitor.trim().is_empty()
        || monitor.contains('\0')
        || !(0.0..=1.0).contains(&x)
        || !(0.0..=1.0).contains(&y)
    {
        return None;
    }
    Some(CustomPosition { monitor, x, y })
}

fn corner(key: &str) -> Option<&'static str> {
    CORNERS
        .iter()
        .find_map(|(position, _)| (*position == key).then_some(*position))
}

pub(crate) fn selected(config: &Value) -> &'static str {
    match config[POSITION].as_str() {
        Some(CUSTOM) if has_custom(config) => CUSTOM,
        Some(key) => corner(key).unwrap_or(DEFAULT),
        None => DEFAULT,
    }
}

pub(crate) fn has_custom(config: &Value) -> bool {
    custom_position(config).is_some()
}

pub(crate) fn select(key: &str) -> Result<(), String> {
    if key == CUSTOM {
        if !has_custom(&settings::load()) {
            return Err("Chưa lưu vị trí tùy chỉnh cho thông báo.".to_owned());
        }
    } else if corner(key).is_none() {
        return Err("Vị trí thông báo không hợp lệ.".to_owned());
    }
    settings::set(POSITION, json!(key))
}

pub(super) fn restore(config: &Value, pointer: POINT) -> (Bounds, u32) {
    let position = config[POSITION].as_str();
    if position == Some(CUSTOM)
        && let Some(saved) = custom_position(config)
    {
        let (work, dpi) = find_monitor(saved.monitor).unwrap_or_else(|| work_area(pointer));
        return (
            ToastArea::new(work, dpi).proportional(saved.x, saved.y),
            dpi,
        );
    }
    let (work, dpi) = work_area(pointer);
    let position = position.and_then(corner).unwrap_or(DEFAULT);
    (ToastArea::new(work, dpi).corner(position), dpi)
}

pub(super) fn dragged(pointer: POINT, offset: POINT, start_dpi: u32) -> (Bounds, u32) {
    let (work, dpi) = work_area(pointer);
    (
        ToastArea::new(work, dpi).drag(pointer, offset, start_dpi),
        dpi,
    )
}

pub(super) fn save(bounds: Bounds) -> Result<(), String> {
    let monitor = unsafe { MonitorFromRect(&bounds.native(), MONITOR_DEFAULTTONEAREST) };
    let info = monitor_info(monitor)
        .ok_or_else(|| "Không thể xác định màn hình của thông báo.".to_owned())?;
    let monitor = device_name(&info);
    if monitor.is_empty() {
        return Err("Không thể xác định tên màn hình của thông báo.".to_owned());
    }
    let work = Bounds::from(info.monitorInfo.rcWork);
    let x = proportion(bounds.left - work.left, work.width() - bounds.width());
    let y = proportion(bounds.top - work.top, work.height() - bounds.height());
    settings::set_values(&[
        (POSITION, json!(CUSTOM)),
        (
            CUSTOM_POSITION,
            json!({ "monitor": monitor, "x": x, "y": y }),
        ),
    ])
}

struct ToastArea {
    width: i32,
    height: i32,
    dpi: u32,
    // Inclusive limits for the window's top-left corner.
    limits: Bounds,
}

impl ToastArea {
    fn new(work: Bounds, dpi: u32) -> Self {
        let width = scale(384, dpi).min(work.width());
        let height = scale(131, dpi).min(work.height());
        Self {
            width,
            height,
            dpi,
            limits: Bounds::xywh(
                work.left,
                work.top,
                work.width() - width,
                work.height() - height,
            ),
        }
    }

    fn at(&self, x: i32, y: i32) -> Bounds {
        Bounds::xywh(
            x.clamp(self.limits.left, self.limits.right),
            y.clamp(self.limits.top, self.limits.bottom),
            self.width,
            self.height,
        )
    }

    fn corner(&self, position: &str) -> Bounds {
        let margin = scale(16, self.dpi);
        let x = if matches!(position, "top_left" | "bottom_left") {
            self.limits.left + margin
        } else {
            self.limits.right - margin
        };
        let y = if matches!(position, "top_left" | "top_right") {
            self.limits.top + margin
        } else {
            self.limits.bottom - margin
        };
        self.at(x, y)
    }

    fn proportional(&self, x: f64, y: f64) -> Bounds {
        self.at(
            self.limits.left + (x * f64::from(self.limits.width())).round() as i32,
            self.limits.top + (y * f64::from(self.limits.height())).round() as i32,
        )
    }

    fn drag(&self, pointer: POINT, offset: POINT, start_dpi: u32) -> Bounds {
        let ratio = f64::from(self.dpi) / f64::from(start_dpi.max(1));
        self.at(
            pointer.x - (f64::from(offset.x) * ratio).round() as i32,
            pointer.y - (f64::from(offset.y) * ratio).round() as i32,
        )
    }
}

fn proportion(offset: i32, travel: i32) -> f64 {
    if travel <= 0 {
        0.0
    } else {
        f64::from(offset.clamp(0, travel)) / f64::from(travel)
    }
}

fn monitor_info(monitor: HMONITOR) -> Option<MONITORINFOEXW> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    (unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast()) } != 0).then_some(info)
}

fn device_name(info: &MONITORINFOEXW) -> String {
    let device = &info.szDevice;
    let end = device
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(device.len());
    String::from_utf16_lossy(&device[..end])
}

struct MonitorSearch<'a> {
    name: &'a str,
    result: Option<(Bounds, u32)>,
}

fn find_monitor(name: &str) -> Option<(Bounds, u32)> {
    let mut search = MonitorSearch { name, result: None };
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(find_device),
            (&mut search as *mut MonitorSearch<'_>) as LPARAM,
        );
    }
    search.result
}

unsafe extern "system" fn find_device(
    monitor: HMONITOR,
    _: HDC,
    _: *mut RECT,
    context: LPARAM,
) -> i32 {
    let search = unsafe { &mut *(context as *mut MonitorSearch<'_>) };
    if let Some(info) = monitor_info(monitor)
        && device_name(&info).eq_ignore_ascii_case(search.name)
    {
        search.result = Some((info.monitorInfo.rcWork.into(), dpi_for_monitor(monitor)));
        return 0;
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_default_corner_when_saved_settings_are_missing_or_invalid() {
        assert_eq!(selected(&Value::Null), DEFAULT);
        assert_eq!(selected(&json!({ POSITION: "invalid" })), DEFAULT);
        assert_eq!(selected(&json!({ POSITION: "top_left" })), "top_left");
        for custom in [
            json!({ "monitor": "", "x": 0.25, "y": 0.75 }),
            json!({ "monitor": "DISPLAY2", "x": 1.01, "y": 0.75 }),
            json!({ "monitor": "DISPLAY2", "x": 1.0, "y": -0.01 }),
            json!({ "monitor": "DISPLAY2", "x": 0.25 }),
        ] {
            let config = json!({ POSITION: CUSTOM, CUSTOM_POSITION: custom });
            assert_eq!(selected(&config), DEFAULT);
            assert!(!has_custom(&config));
        }
        let mut config = json!({
            POSITION: CUSTOM,
            CUSTOM_POSITION: { "monitor": "DISPLAY2", "x": 0.0, "y": 1.0 }
        });
        assert_eq!(selected(&config), CUSTOM);
        config[POSITION] = json!(DEFAULT);
        assert_eq!(selected(&config), DEFAULT);
        assert!(has_custom(&config));
    }

    #[test]
    fn scales_default_bounds_and_handles_small_work_areas() {
        let area = ToastArea::new(Bounds::xywh(-1920, 0, 1920, 1040), 144);
        assert_eq!(area.corner(DEFAULT), Bounds::xywh(-600, 819, 576, 197));
        assert_eq!(area.corner("top_left"), Bounds::xywh(-1896, 24, 576, 197));
        let work = Bounds::xywh(-200, -120, 200, 100);
        assert_eq!(ToastArea::new(work, 96).corner(DEFAULT), work);
    }

    #[test]
    fn preserves_relative_position_across_work_areas_and_dpi() {
        let work = Bounds::xywh(0, 0, 1584, 931);
        let saved = ToastArea::new(work, 96).proportional(0.25, 0.75);
        assert_eq!(saved, Bounds::xywh(300, 600, 384, 131));
        let x = proportion(saved.left - work.left, work.width() - saved.width());
        let y = proportion(saved.top - work.top, work.height() - saved.height());
        let new_area = ToastArea::new(Bounds::xywh(-2176, -100, 2176, 1197), 144);
        assert_eq!(
            new_area.proportional(x, y),
            Bounds::xywh(-1776, 650, 576, 197)
        );
        assert_eq!(proportion(4, 0), 0.0);
    }

    #[test]
    fn scales_drag_grab_offset_and_clamps_the_toast_to_the_work_area() {
        let area = ToastArea::new(Bounds::xywh(-1920, 0, 1920, 1040), 144);
        let offset = POINT { x: 40, y: 20 };
        assert_eq!(
            area.drag(POINT { x: -800, y: 300 }, offset, 96),
            Bounds::xywh(-860, 270, 576, 197)
        );
        assert_eq!(
            area.drag(POINT { x: -1920, y: 1039 }, offset, 96),
            Bounds::xywh(-1920, 843, 576, 197)
        );
    }
}
