use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{COLORREF, RECT};
use windows_sys::Win32::Graphics::{Gdi::HDC, GdiPlus::*};

#[derive(Clone, Copy)]
pub(crate) enum Icon {
    Open,
    Save,
    Copy,
    Pin,
    PinFilled,
    Sun,
    Moon,
    Inspector,
    Info,
    Shortcuts,
    Close,
    Undo,
    Redo,
    Maximize,
    Minus,
    Plus,
    Random,
    Eyedropper,
    TextBackground,
    ZoomOut,
    ZoomIn,
    Fit,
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
    Beautify,
    FlipHorizontal,
    FlipVertical,
    RotateLeft,
    RotateRight,
    Capture,
    Clock,
    Bell,
    ToastCorner { right: bool, bottom: bool },
    Move,
    Power,
    Season(usize),
    History,
    Refresh,
    Exit,
    Image,
    Edit,
    Document,
    Code,
    Delete,
}

/// Convert the BGR order used by Win32 COLORREF values to RGB.
pub(crate) fn rgb(color: COLORREF) -> u32 {
    color.swap_bytes() >> 8
}

/// Use the same antialiasing and pixel centers for chrome, keycaps and menu items.
pub(crate) fn frame(dc: HDC, r: RECT, radius: i32, fill: Option<u32>, edge: Option<u32>) -> bool {
    let w = (r.right - r.left) as f32;
    let h = (r.bottom - r.top) as f32;
    if w <= 1. || h <= 1. || radius < 1 {
        return false;
    }
    let Some(p) = Painter::new(
        dc,
        RECT {
            left: r.left,
            top: r.top,
            right: r.left + 20,
            bottom: r.top + 20,
        },
        20,
        edge.unwrap_or_default(),
        fill.unwrap_or_default(),
    ) else {
        return false;
    };
    let inset = if edge.is_some() { 0.5 } else { 0. };
    let d = (radius as f32 * 2.).min(w - 2. * inset).min(h - 2. * inset);
    let x = w - inset - d;
    let y = h - inset - d;
    unsafe {
        GdipSetPenWidth(p.pen, 1.);
        let mut path = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path) != Ok {
            return false;
        }
        for (l, t, angle) in [
            (inset, inset, 180.),
            (x, inset, 270.),
            (x, y, 0.),
            (inset, y, 90.),
        ] {
            GdipAddPathArc(path, l, t, d, d, angle, 90.);
        }
        GdipClosePathFigure(path);
        if fill.is_some() {
            GdipFillPath(p.graphics, p.detail.cast(), path);
        }
        if edge.is_some() {
            GdipDrawPath(p.graphics, p.pen, path);
        }
        GdipDeletePath(path);
    }
    true
}

/// Draw a square icon of the requested physical pixel size, centered in the supplied bounds.
pub(crate) fn draw(dc: HDC, icon: Icon, bounds: RECT, size: i32, ink: u32, detail: u32) {
    if size <= 0 || bounds.right <= bounds.left || bounds.bottom <= bounds.top {
        return;
    }
    if let Some(canvas) = Painter::new(dc, bounds, size, ink, detail) {
        paint(&canvas, icon);
    }
}

// The track is 40 × 22 logical pixels, centered on the same grid as the menu icons.
pub(crate) fn draw_switch(dc: HDC, bounds: RECT, size: i32, on: bool, track: u32, thumb: u32) {
    let Some(p) = Painter::new(dc, bounds, size, track, track) else {
        return;
    };
    if on {
        p.dot((1., 10.), 11.);
        p.dot((19., 10.), 11.);
        p.detail_rect([1., -1., 18., 22.]);
    } else {
        p.rounded([-9.2, -0.2, 38.4, 20.4], 10.2);
    }
    unsafe { GdipSetSolidFillColor(p.detail, 0xff00_0000 | thumb) };
    p.dot((if on { 19. } else { 1. }, 10.), 7.);
}

type Coord = (f32, f32);

enum Segment {
    Line(Coord),
    Curve(Coord, Coord, Coord),
}

use Segment::{Curve, Line};

// Each mark is authored in a 20 × 20 square. Callers pick the on-screen size and colors.
fn paint(p: &Painter, icon: Icon) {
    match icon {
        Icon::Open => {
            p.path(
                (2.1, 15.7),
                &[
                    Line((2.1, 5.3)),
                    Curve((2.1, 4.4), (2.6, 4.), (3.5, 4.)),
                    Line((7.2, 4.)),
                    Line((9.3, 6.1)),
                    Line((15.6, 6.1)),
                    Curve((16.4, 6.1), (16.7, 6.6), (16.7, 7.4)),
                    Line((16.7, 8.6)),
                ],
                false,
            );
            p.outline([(2.1, 15.7), (5.1, 8.6), (18.2, 8.6), (15.8, 15.7)]);
        }
        Icon::Save => {
            p.outline([(3., 2.6), (14.1, 2.6), (17., 5.5), (17., 17.4), (3., 17.4)]);
            p.line([(6.3, 3.), (6.3, 7.3), (13.5, 7.3), (13.5, 3.)]);
            p.line([(6.3, 17.1), (6.3, 11.6), (13.7, 11.6), (13.7, 17.1)]);
            p.detail_rect([10.3, 4.1, 1.4, 2.3]);
        }
        Icon::Copy => {
            p.path(
                (4.4, 14.4),
                &[
                    Line((3.9, 14.4)),
                    Curve((2.9, 14.4), (2.3, 13.8), (2.3, 12.8)),
                    Line((2.3, 4.)),
                    Curve((2.3, 2.9), (2.9, 2.3), (3.9, 2.3)),
                    Line((11.7, 2.3)),
                    Curve((12.7, 2.3), (13.3, 2.9), (13.3, 3.7)),
                    Line((13.3, 4.1)),
                ],
                false,
            );
            p.rounded([6.3, 5.9, 11.3, 11.8], 1.8);
            p.detail_rect([9.3, 9.3, 5.3, 1.5]);
        }
        Icon::Pin | Icon::PinFilled => {
            let body = [
                (11.1, 2.4),
                (17.6, 8.9),
                (14.9, 9.1),
                (12.4, 11.6),
                (11.9, 15.2),
                (4.8, 8.1),
                (8.4, 7.6),
                (10.9, 5.1),
            ];
            if matches!(icon, Icon::PinFilled) {
                p.detail_polygon(body);
            }
            p.outline(body);
            p.line([(8.1, 11.9), (2.6, 17.4)]);
        }
        Icon::Sun => {
            p.ellipse([6.3, 6.3, 7.4, 7.4]);
            p.dot((10., 10.), 1.3);
            for ray in [
                [(10., 2.), (10., 3.4)],
                [(10., 16.6), (10., 18.)],
                [(2., 10.), (3.4, 10.)],
                [(16.6, 10.), (18., 10.)],
                [(4.3, 4.3), (5.3, 5.3)],
                [(14.7, 14.7), (15.7, 15.7)],
                [(4.3, 15.7), (5.3, 14.7)],
                [(14.7, 5.3), (15.7, 4.3)],
            ] {
                p.line(ray);
            }
        }
        Icon::Moon => {
            p.path(
                (9.5, 2.6),
                &[
                    Curve((5.5, 3.1), (2.7, 6.1), (2.7, 10.2)),
                    Curve((2.7, 14.3), (6., 17.5), (10.1, 17.5)),
                    Curve((13.4, 17.5), (16.2, 15.4), (17.2, 12.3)),
                    Curve((13.8, 13.4), (9.9, 11.7), (8.7, 8.4)),
                    Curve((8., 6.5), (8.2, 4.3), (9.5, 2.6)),
                ],
                true,
            );
            p.dot((15.2, 5.5), 1.45);
        }
        Icon::Inspector => {
            p.rounded([2.1, 3.2, 15.8, 13.6], 2.);
            p.line([(11.6, 3.2), (11.6, 16.8)]);
            p.detail_rect([13.7, 6.8, 2.4, 1.35]);
            p.detail_rect([13.7, 10.1, 2.4, 1.35]);
        }
        Icon::Info => {
            p.ellipse([2.25, 2.25, 15.5, 15.5]);
            p.dot((10., 6.1), 1.2);
            p.line([(10., 9.), (10., 13.8)]);
        }
        Icon::Shortcuts => {
            p.rounded([1.8, 4.5, 16.4, 11.0], 2.);
            for x in [5.4, 8.45, 11.55, 14.6] {
                p.dot((x, 8.3), 0.85);
            }
            p.line([(6.2, 11.8), (13.8, 11.8)]);
        }
        Icon::Close => {
            p.line([(4.9, 4.9), (15.1, 15.1)]);
            p.line([(15.1, 4.9), (4.9, 15.1)]);
        }
        Icon::Undo | Icon::Redo => {
            let x = |value| {
                if matches!(icon, Icon::Undo) {
                    value
                } else {
                    20. - value
                }
            };
            p.path(
                (x(3.), 8.5),
                &[
                    Line((x(11.4), 8.5)),
                    Curve((x(15.2), 8.5), (x(17.3), 10.7), (x(17.3), 14.8)),
                    Line((x(17.3), 16.1)),
                ],
                false,
            );
            p.line([(x(7.4), 4.1), (x(3.), 8.5), (x(7.4), 12.9)]);
        }
        Icon::Minus | Icon::Plus => {
            p.line([(4.4, 10.), (15.6, 10.)]);
            if matches!(icon, Icon::Plus) {
                p.line([(10., 4.4), (10., 15.6)]);
            }
        }
        Icon::Random => {
            p.path(
                (2.8, 5.2),
                &[
                    Line((5.0, 5.2)),
                    Curve((7.9, 5.2), (9.5, 9.1), (11.5, 12.1)),
                    Curve((12.7, 14.), (13.4, 14.8), (15.4, 14.8)),
                    Line((17.2, 14.8)),
                ],
                false,
            );
            p.path(
                (2.8, 14.8),
                &[
                    Line((5., 14.8)),
                    Curve((6.1, 14.8), (7.2, 13.8), (8., 12.7)),
                ],
                false,
            );
            p.path(
                (11.7, 7.1),
                &[
                    Curve((12.8, 5.6), (13.7, 5.2), (15.4, 5.2)),
                    Line((17.2, 5.2)),
                ],
                false,
            );
            p.line([(14.9, 2.9), (17.2, 5.2), (14.9, 7.5)]);
            p.line([(14.9, 12.5), (17.2, 14.8), (14.9, 17.1)]);
        }
        Icon::Eyedropper => {
            p.outline([(17.5, 5.1), (13.6, 9.1), (10.9, 6.4), (14.8, 2.5)]);
            p.line([(9.5, 6.7), (13.3, 10.5)]);
            p.outline([
                (10.3, 7.5),
                (12.5, 9.7),
                (6.6, 15.6),
                (4.2, 15.8),
                (4.4, 13.4),
            ]);
            p.dot((3.3, 17.2), 1.25);
        }
        Icon::TextBackground => {
            p.rounded([2.3, 2.7, 15.4, 14.6], 2.);
            p.line([(6.8, 12.), (10., 5.9), (13.2, 12.)]);
            p.line([(8.25, 9.8), (11.75, 9.8)]);
            p.detail_rect([6.4, 13.9, 7.2, 1.6]);
        }
        Icon::ZoomOut | Icon::ZoomIn => {
            p.ellipse([2.25, 2.25, 11.5, 11.5]);
            p.line([(12.2, 12.2), (17.5, 17.5)]);
            p.line([(5.7, 8.), (10.3, 8.)]);
            if matches!(icon, Icon::ZoomIn) {
                p.line([(8., 5.7), (8., 10.3)]);
            }
        }
        Icon::Fit | Icon::Capture => {
            p.line([(2.25, 7.25), (2.25, 3.15), (6.7, 3.15)]);
            p.line([(13.3, 3.15), (17.75, 3.15), (17.75, 7.25)]);
            p.line([(2.25, 12.75), (2.25, 16.85), (6.7, 16.85)]);
            p.line([(13.3, 16.85), (17.75, 16.85), (17.75, 12.75)]);
            if matches!(icon, Icon::Capture) {
                p.ellipse([6.7, 6.7, 6.6, 6.6]);
                p.dot((10., 10.), 1.3);
            } else {
                p.rounded([5.6, 7., 8.8, 6.], 1.1);
            }
        }
        Icon::Select => p.outline([
            (5., 2.2),
            (15.8, 10.7),
            (11.3, 11.4),
            (13.3, 16.1),
            (10.5, 17.3),
            (8.5, 12.6),
            (5., 15.5),
        ]),
        Icon::Crop => {
            p.line([(5.4, 1.9), (5.4, 14.6), (18.1, 14.6)]);
            p.line([(1.9, 5.4), (14.6, 5.4), (14.6, 18.1)]);
        }
        Icon::Erase => {
            p.outline([
                (2.5, 11.8),
                (11.6, 2.6),
                (17.5, 8.5),
                (9.5, 16.5),
                (7.2, 16.5),
            ]);
            p.line([(6.2, 8.1), (12.1, 14.)]);
            p.line([(9.5, 16.5), (17.5, 16.5)]);
        }
        Icon::Pen => {
            p.path(
                (2.9, 17.1),
                &[
                    Line((4., 12.2)),
                    Line((13.1, 3.1)),
                    Curve((14., 2.2), (15.3, 2.3), (16.3, 3.3)),
                    Line((16.7, 3.7)),
                    Curve((17.7, 4.7), (17.8, 6.), (16.9, 6.9)),
                    Line((7.8, 16.)),
                ],
                true,
            );
            p.line([(11.5, 4.7), (15.3, 8.5)]);
        }
        Icon::Highlight => {
            p.outline([
                (3.2, 13.8),
                (4.7, 10.3),
                (12.5, 2.5),
                (17.5, 7.5),
                (9.7, 15.3),
                (6.1, 16.7),
            ]);
            p.line([(4.7, 10.3), (9.7, 15.3)]);
            p.detail_rect([2.8, 17.5, 14.4, 1.7]);
        }
        Icon::Maximize => p.rounded([3.6, 3.6, 12.8, 12.8], 1.9),
        Icon::Rectangle => p.rounded([2.35, 4.3, 15.3, 11.4], 1.3),
        Icon::Oval => p.ellipse([2.25, 4.2, 15.5, 11.6]),
        Icon::Arrow => {
            p.line([(3.6, 16.4), (16.4, 3.6)]);
            p.line([(8.8, 3.6), (16.4, 3.6), (16.4, 11.2)]);
        }
        Icon::Text => {
            p.line([(3.5, 5.7), (3.5, 3.3), (16.5, 3.3), (16.5, 5.7)]);
            p.line([(10., 3.3), (10., 16.7)]);
            p.line([(6.4, 16.7), (13.6, 16.7)]);
        }
        Icon::Number => {
            p.ellipse([2., 2., 16., 16.]);
            p.line([(7.5, 8.), (10.4, 6.), (10.4, 14.)]);
            p.line([(8., 14.), (12.8, 14.)]);
        }
        Icon::Beautify => {
            p.line([(2.5, 15.5), (11., 7.), (13., 9.), (4.5, 17.5), (2.5, 15.5)]);
            p.line([(8.5, 9.5), (10.5, 11.5)]);
            for (x, y, r) in [(15.5, 4.5, 2.5), (5., 5., 1.7), (15.5, 14.5, 1.7)] {
                p.line([(x - r, y), (x + r, y)]);
                p.line([(x, y - r), (x, y + r)]);
            }
        }
        Icon::Blur => {
            p.path(
                (10., 2.5),
                &[
                    Curve((8.15, 5.7), (3.9, 8.7), (3.9, 12.1)),
                    Curve((3.9, 15.45), (6.65, 17.7), (10., 17.7)),
                    Curve((13.35, 17.7), (16.1, 15.45), (16.1, 12.1)),
                    Curve((16.1, 8.7), (11.85, 5.7), (10., 2.5)),
                ],
                true,
            );
            p.dot((7.1, 11.6), 0.9);
            p.dot((10.2, 13.9), 0.9);
            p.dot((12.7, 10.7), 0.9);
        }
        Icon::FlipHorizontal | Icon::FlipVertical => {
            let pos = |x, y| {
                if matches!(icon, Icon::FlipHorizontal) {
                    (x, y)
                } else {
                    (y, x)
                }
            };
            p.line([pos(10., 2.2), pos(10., 17.8)]);
            p.outline([pos(6.5, 4.2), pos(6.5, 15.8), pos(2.15, 15.8)]);
            p.outline([pos(13.5, 4.2), pos(17.85, 15.8), pos(13.5, 15.8)]);
        }
        Icon::RotateLeft | Icon::RotateRight => {
            if matches!(icon, Icon::RotateLeft) {
                p.arc([3.1, 2.7, 14.6, 14.6], 218., 266.);
                p.line([(4.6, 2.5), (4.6, 5.6), (7.8, 5.6)]);
            } else {
                p.arc([2.3, 2.7, 14.6, 14.6], 322., -266.);
                p.line([(15.4, 2.5), (15.4, 5.6), (12.2, 5.6)]);
            }
            p.detail_rect([8.5, 8.2, 3., 3.]);
        }
        Icon::Clock => {
            p.ellipse([2.25, 2.25, 15.5, 15.5]);
            p.line([(10., 5.5), (10., 10.), (13.35, 11.75)]);
            p.dot((10., 10.), 1.05);
        }
        Icon::Bell => {
            p.path(
                (3.3, 14.9),
                &[
                    Line((5., 12.2)),
                    Line((5., 8.4)),
                    Curve((5., 1.8), (15., 1.8), (15., 8.4)),
                    Line((15., 12.2)),
                    Line((16.7, 14.9)),
                ],
                true,
            );
            p.line([(10., 1.6), (10., 3.3)]);
            p.arc([8., 14.5, 4., 3.8], 36., 108.);
        }
        Icon::ToastCorner { right, bottom } => {
            p.rounded([1.7, 3.3, 16.6, 13.4], 2.5);
            let x = if right { 10.2 } else { 4.1 };
            let y = if bottom { 10.3 } else { 5.7 };
            p.detail_rect([x, y, 5.7, 4.]);
        }
        Icon::Move => {
            p.line([(1.8, 10.), (18.2, 10.)]);
            p.line([(10., 1.8), (10., 18.2)]);
            p.line([(7.4, 4.4), (10., 1.8), (12.6, 4.4)]);
            p.line([(7.4, 15.6), (10., 18.2), (12.6, 15.6)]);
            p.line([(4.4, 7.4), (1.8, 10.), (4.4, 12.6)]);
            p.line([(15.6, 7.4), (18.2, 10.), (15.6, 12.6)]);
        }
        Icon::Power => {
            p.arc([2.7, 3.5, 14.6, 14.6], -48., 276.);
            p.line([(10., 2.2), (10., 9.6)]);
        }
        Icon::Season(n) => match n {
            0 | 1 => {
                for j in 0..5 {
                    let a = j as f32 * std::f32::consts::TAU / 5.;
                    let (x, y) = (10. + 5.4 * a.sin(), 10. - 5.4 * a.cos());
                    if n == 0 {
                        p.dot((x, y), 2.55)
                    } else {
                        p.ellipse([x - 2.3, y - 2.3, 4.6, 4.6]);
                    }
                }
                p.dot((10., 10.), 1.9);
            }
            2 => {
                p.detail_polygon([(9., 2.), (9., 12.), (2.5, 12.)]);
                p.detail_polygon([(11., 5.), (17., 12.), (11., 12.)]);
                p.detail_polygon([(1.5, 14.), (18.5, 14.), (15., 17.5), (5., 17.5)]);
            }
            3 => {
                p.detail_polygon([
                    (10., 1.),
                    (12., 6.),
                    (15., 4.),
                    (14., 9.),
                    (18.5, 8.),
                    (17., 12.),
                    (18., 13.),
                    (12., 15.),
                    (7., 15.),
                    (2., 13.),
                    (3., 12.),
                    (1.5, 8.),
                    (6., 9.),
                    (5., 4.),
                    (8., 6.),
                ]);
                p.line([(10., 14.), (10., 18.)]);
            }
            4 => {
                p.rounded([3.5, 4., 13., 10.], 4.5);
                p.ellipse([7.5, 4., 5., 10.]);
                p.line([(8., 2.), (12., 2.)]);
                p.line([(10., 14.), (10., 18.)]);
            }
            _ => {
                for j in 0..6 {
                    let a = j as f32 * std::f32::consts::TAU / 6.;
                    let pt = |x: f32, y: f32| {
                        (
                            10. + a.sin() * x + a.cos() * y,
                            10. + a.cos() * x - a.sin() * y,
                        )
                    };
                    p.line([pt(0., 0.), pt(8., 0.)]);
                    p.line([pt(6.8, -2.), pt(4.75, 0.), pt(6.8, 2.)]);
                }
            }
        },
        Icon::History => {
            p.arc([2.6, 2.6, 14.8, 14.8], 211., 287.);
            p.line([(3.65, 3.), (3.65, 6.2), (7., 6.2)]);
            p.line([(10., 6.35), (10., 10.), (12.75, 11.5)]);
        }
        Icon::Refresh => {
            p.arc([2.6, 2.6, 14.8, 14.8], 37., 294.);
            p.line([(16.5, 3.35), (16.5, 6.4), (13.45, 6.4)]);
        }
        Icon::Exit => {
            p.line([(9.85, 2.6), (3.15, 2.6), (3.15, 17.4), (9.85, 17.4)]);
            p.line([(7.7, 10.), (17.1, 10.)]);
            p.line([(13.55, 6.45), (17.1, 10.), (13.55, 13.55)]);
        }
        Icon::Image => {
            p.rounded([2.25, 3.1, 15.5, 13.8], 2.);
            p.line([
                (2.5, 13.9),
                (7.8, 9.),
                (11.35, 12.2),
                (13.9, 10.2),
                (17.5, 13.55),
            ]);
            p.dot((13.4, 6.6), 1.4);
        }
        Icon::Edit => {
            p.path(
                (9., 3.8),
                &[
                    Line((5.15, 3.8)),
                    Curve((3.75, 3.8), (3., 4.55), (3., 5.95)),
                    Line((3., 14.85)),
                    Curve((3., 16.25), (3.75, 17.), (5.15, 17.)),
                    Line((14.05, 17.)),
                    Curve((15.45, 17.), (16.2, 16.25), (16.2, 14.85)),
                    Line((16.2, 11.)),
                ],
                false,
            );
            p.outline([
                (7.15, 12.85),
                (7.9, 9.3),
                (14.7, 2.5),
                (17.5, 5.3),
                (10.7, 12.1),
            ]);
            p.line([(13.05, 4.15), (15.85, 6.95)]);
        }
        Icon::Document => {
            p.path(
                (5.7, 2.25),
                &[
                    Line((11.7, 2.25)),
                    Line((15.9, 6.45)),
                    Line((15.9, 15.9)),
                    Curve((15.9, 17.05), (15.25, 17.75), (14.1, 17.75)),
                    Line((5.7, 17.75)),
                    Curve((4.55, 17.75), (3.9, 17.05), (3.9, 15.9)),
                    Line((3.9, 4.1)),
                    Curve((3.9, 2.95), (4.55, 2.25), (5.7, 2.25)),
                ],
                true,
            );
            p.line([(11.7, 2.6), (11.7, 6.5), (15.55, 6.5)]);
            p.line([(7.15, 10.15), (12.75, 10.15)]);
            p.detail_rect([6.4, 12.55, 5.1, 1.55]);
        }
        Icon::Code => {
            p.line([(5.75, 6.5), (2.15, 10.), (5.75, 13.5)]);
            p.line([(14.25, 6.5), (17.85, 10.), (14.25, 13.5)]);
            p.line([(11.6, 4.35), (8.4, 15.65)]);
        }
        Icon::Delete => {
            p.line([(3.5, 5.4), (16.5, 5.4)]);
            p.line([(7.2, 5.4), (7.2, 2.9), (12.8, 2.9), (12.8, 5.4)]);
            p.path(
                (5.1, 5.4),
                &[
                    Line((5.9, 15.7)),
                    Curve((5.95, 16.55), (6.5, 17.1), (7.4, 17.1)),
                    Line((12.6, 17.1)),
                    Curve((13.5, 17.1), (14.05, 16.55), (14.1, 15.7)),
                    Line((14.9, 5.4)),
                ],
                false,
            );
            p.line([(8.5, 8.6), (8.7, 13.8)]);
            p.line([(11.5, 8.6), (11.3, 13.8)]);
        }
    }
}

struct Painter {
    graphics: *mut GpGraphics,
    pen: *mut GpPen,
    detail: *mut GpSolidFill,
}

impl Painter {
    fn new(dc: HDC, bounds: RECT, size: i32, ink: u32, detail: u32) -> Option<Self> {
        if dc.is_null() || !crate::editor::initialize_gdiplus() {
            return None;
        }
        let mut painter = Self {
            graphics: null_mut(),
            pen: null_mut(),
            detail: null_mut(),
        };
        let argb = |rgb| 0xff00_0000 | (rgb & 0xff_ffff);
        let size = size as f32;
        let scale = size / 20.;
        let x = (bounds.left as f32 + bounds.right as f32 - size) / 2.;
        let y = (bounds.top as f32 + bounds.bottom as f32 - size) / 2.;

        unsafe {
            if GdipCreateFromHDC(dc, &mut painter.graphics) != Ok
                || GdipCreatePen1(argb(ink), 1.65, UnitPixel, &mut painter.pen) != Ok
                || GdipCreateSolidFill(argb(detail), &mut painter.detail) != Ok
            {
                return None;
            }
            GdipSetPageUnit(painter.graphics, UnitPixel);
            GdipSetSmoothingMode(painter.graphics, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(painter.graphics, PixelOffsetModeHalf);
            GdipSetPenStartCap(painter.pen, LineCapRound);
            GdipSetPenEndCap(painter.pen, LineCapRound);
            GdipSetPenLineJoin(painter.pen, LineJoinRound);

            let mut matrix = null_mut();
            if GdipCreateMatrix2(scale, 0., 0., scale, x, y, &mut matrix) != Ok {
                return None;
            }
            let status = GdipSetWorldTransform(painter.graphics, matrix);
            GdipDeleteMatrix(matrix);
            (status == Ok).then_some(painter)
        }
    }

    fn line<const N: usize>(&self, coords: [Coord; N]) {
        let points = coords.map(|(x, y)| PointF { X: x, Y: y });
        unsafe { GdipDrawLines(self.graphics, self.pen, points.as_ptr(), N as i32) };
    }

    fn outline<const N: usize>(&self, coords: [Coord; N]) {
        let points = coords.map(|(x, y)| PointF { X: x, Y: y });
        unsafe { GdipDrawPolygon(self.graphics, self.pen, points.as_ptr(), N as i32) };
    }

    fn detail_polygon<const N: usize>(&self, coords: [Coord; N]) {
        let points = coords.map(|(x, y)| PointF { X: x, Y: y });
        unsafe {
            GdipFillPolygon(
                self.graphics,
                self.detail.cast(),
                points.as_ptr(),
                N as i32,
                FillModeAlternate,
            )
        };
    }

    fn ellipse(&self, [x, y, width, height]: [f32; 4]) {
        unsafe { GdipDrawEllipse(self.graphics, self.pen, x, y, width, height) };
    }

    fn dot(&self, (x, y): Coord, radius: f32) {
        unsafe {
            GdipFillEllipse(
                self.graphics,
                self.detail.cast(),
                x - radius,
                y - radius,
                radius * 2.,
                radius * 2.,
            )
        };
    }

    fn detail_rect(&self, [x, y, width, height]: [f32; 4]) {
        unsafe { GdipFillRectangle(self.graphics, self.detail.cast(), x, y, width, height) };
    }

    fn arc(&self, [x, y, width, height]: [f32; 4], start: f32, sweep: f32) {
        unsafe { GdipDrawArc(self.graphics, self.pen, x, y, width, height, start, sweep) };
    }

    fn rounded(&self, [x, y, width, height]: [f32; 4], radius: f32) {
        let diameter = radius * 2.;
        let right = x + width - diameter;
        let bottom = y + height - diameter;
        self.stroke_path(true, |path| unsafe {
            GdipAddPathArc(path, right, y, diameter, diameter, 270., 90.);
            GdipAddPathArc(path, right, bottom, diameter, diameter, 0., 90.);
            GdipAddPathArc(path, x, bottom, diameter, diameter, 90., 90.);
            GdipAddPathArc(path, x, y, diameter, diameter, 180., 90.);
        });
    }

    fn path(&self, start: Coord, segments: &[Segment], closed: bool) {
        self.stroke_path(closed, |path| {
            let (mut x, mut y) = start;
            for segment in segments {
                (x, y) = match *segment {
                    Line((end_x, end_y)) => {
                        unsafe { GdipAddPathLine(path, x, y, end_x, end_y) };
                        (end_x, end_y)
                    }
                    Curve((first_x, first_y), (second_x, second_y), (end_x, end_y)) => {
                        unsafe {
                            GdipAddPathBezier(
                                path, x, y, first_x, first_y, second_x, second_y, end_x, end_y,
                            )
                        };
                        (end_x, end_y)
                    }
                };
            }
        });
    }

    fn stroke_path(&self, closed: bool, build: impl FnOnce(*mut GpPath)) {
        let mut path = null_mut();
        unsafe {
            if GdipCreatePath(FillModeAlternate, &mut path) != Ok {
                return;
            }
            build(path);
            if closed {
                GdipClosePathFigure(path);
            }
            GdipDrawPath(self.graphics, self.pen, path);
            GdipDeletePath(path);
        }
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        unsafe {
            if !self.detail.is_null() {
                GdipDeleteBrush(self.detail.cast());
            }
            if !self.pen.is_null() {
                GdipDeletePen(self.pen);
            }
            if !self.graphics.is_null() {
                GdipDeleteGraphics(self.graphics);
            }
        }
    }
}
