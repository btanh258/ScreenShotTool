use std::mem::size_of;

use windows_sys::Win32::Graphics::Gdi::*;

use super::chrome::{Theme, box_rect, outline};
use super::color_model::{Hsv, hue_bitmap, sv_bitmap};
use super::document::{Area, point};

const SV: Area = Area {
    x: 22.0,
    y: 18.0,
    width: 290.0,
    height: 186.0,
};
const HUE: Area = Area {
    x: SV.x,
    y: 220.0,
    width: SV.width,
    height: 16.0,
};

#[derive(Default)]
pub(super) struct Spectrum {
    sv_pixels: Vec<u32>,
    sv_key: Option<(i32, i32, f32)>,
    hue_pixels: Vec<u32>,
}

impl Spectrum {
    pub(super) fn paint(&mut self, dc: HDC, theme: Theme, hsv: Hsv, scale: f32) {
        let sv_area = scaled(SV, scale);
        let hue_area = scaled(HUE, scale);
        let sv_rect = box_rect(sv_area);
        let width = sv_rect.right - sv_rect.left;
        let height = sv_rect.bottom - sv_rect.top;
        if width <= 0 || height <= 0 {
            return;
        }
        let sv_key = (width, height, hsv.h);
        if self.sv_key != Some(sv_key) {
            self.sv_pixels = sv_bitmap(hsv.h, width as usize, height as usize);
            self.sv_key = Some(sv_key);
        }
        if self.hue_pixels.len() != width as usize {
            self.hue_pixels = hue_bitmap(width as usize);
        }

        let sv_corner = (12.0 * scale).round() as i32;
        let hue_corner = (HUE.height * scale).round() as i32;
        paint_bitmap(dc, sv_area, &self.sv_pixels, height, sv_corner, theme.line);
        paint_bitmap(dc, hue_area, &self.hue_pixels, 1, hue_corner, theme.line);

        let sv_x = SV.x + hsv.s * SV.width;
        let sv_y = SV.y + (1.0 - hsv.v) * SV.height;
        paint_thumb(dc, Area::new(sv_x - 7.0, sv_y - 7.0, 14.0, 14.0), scale);

        let hue_x = HUE.x + hsv.h / 360.0 * HUE.width;
        paint_thumb(dc, Area::new(hue_x - 5.0, HUE.y - 3.0, 10.0, 22.0), scale);
    }
}

#[derive(Clone, Copy)]
pub(super) enum Drag {
    Sv,
    Hue,
}

impl Drag {
    fn area(self) -> Area {
        match self {
            Self::Sv => SV,
            Self::Hue => HUE,
        }
    }

    pub(super) fn hit(x: f32, y: f32) -> Option<Self> {
        [Self::Sv, Self::Hue]
            .into_iter()
            .find(|drag| drag.area().contains(point(x, y)))
    }

    pub(super) fn update(self, x: f32, y: f32, prev: Hsv) -> Hsv {
        let area = self.area();
        let horizontal = ((x - area.x) / area.width).clamp(0.0, 1.0);
        match self {
            Self::Sv => Hsv {
                s: horizontal,
                v: (1.0 - (y - area.y) / area.height).clamp(0.0, 1.0),
                ..prev
            },
            Self::Hue => Hsv {
                h: horizontal * 360.0,
                ..prev
            },
        }
    }
}

fn scaled(area: Area, scale: f32) -> Area {
    Area::new(
        area.x * scale,
        area.y * scale,
        area.width * scale,
        area.height * scale,
    )
}

fn paint_bitmap(dc: HDC, area: Area, pixels: &[u32], rows: i32, corner: i32, edge: u32) {
    let bounds = box_rect(area);
    let width = bounds.right - bounds.left;
    let height = bounds.bottom - bounds.top;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -rows,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let saved = SaveDC(dc);
        if saved != 0 {
            let region = CreateRoundRectRgn(
                bounds.left,
                bounds.top,
                bounds.right,
                bounds.bottom,
                corner,
                corner,
            );
            if !region.is_null() {
                // Regions use device coordinates, unlike the body drawn below the title.
                let mut origin = windows_sys::Win32::Foundation::POINT::default();
                GetViewportOrgEx(dc, &mut origin);
                OffsetRgn(region, origin.x, origin.y);
                ExtSelectClipRgn(dc, region, RGN_AND);
                DeleteObject(region);
            }
            SetStretchBltMode(dc, COLORONCOLOR);
        }
        StretchDIBits(
            dc,
            bounds.left,
            bounds.top,
            width,
            height,
            0,
            0,
            width,
            rows,
            pixels.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        if saved != 0 {
            RestoreDC(dc, saved);
        }
    }
    outline(dc, area, edge, corner);
}

fn paint_thumb(dc: HDC, area: Area, scale: f32) {
    for (inset, color) in [(0.0, 0x201a18), (1.0, 0xffffff)] {
        let ring = scaled(area.inflate(-inset), scale);
        outline(dc, ring, color, ring.width.round() as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_gradient_bounds_can_start_a_drag() {
        assert!(matches!(Drag::hit(22.0, 18.0), Some(Drag::Sv)));
        assert!(matches!(Drag::hit(312.0, 236.0), Some(Drag::Hue)));
        assert!(Drag::hit(22.0, 212.0).is_none());
        assert!(Drag::hit(21.0, 180.0).is_none());
        assert!(Drag::hit(313.0, 230.0).is_none());
    }

    #[test]
    fn sv_tracks_both_axes_and_clamps_outside_the_field() {
        let hsv = Hsv {
            h: 100.0,
            s: 0.0,
            v: 0.0,
        };
        let center = Drag::Sv.update(167.0, 111.0, hsv);
        assert_eq!([center.h, center.s, center.v], [100.0, 0.5, 0.5]);
        let above_left = Drag::Sv.update(-200.0, -200.0, hsv);
        assert_eq!([above_left.s, above_left.v], [0.0, 1.0]);
        let below_right = Drag::Sv.update(500.0, 500.0, hsv);
        assert_eq!([below_right.s, below_right.v], [1.0, 0.0]);
    }

    #[test]
    fn hue_tracks_only_the_horizontal_axis() {
        let hsv = Hsv {
            h: 100.0,
            s: 0.25,
            v: 0.75,
        };
        let center = Drag::Hue.update(167.0, 500.0, hsv);
        assert_eq!([center.h, center.s, center.v], [180.0, 0.25, 0.75]);
        assert_eq!(Drag::Hue.update(-10.0, 0.0, hsv).h, 0.0);
        assert_eq!(Drag::Hue.update(500.0, 0.0, hsv).h, 360.0);
    }
}
