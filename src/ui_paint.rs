use crate::overlay::{Canvas, rgb};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{COLORREF, RECT};
use windows_sys::Win32::Graphics::Gdi::HDC;
use windows_sys::Win32::Graphics::GdiPlus::*;

// One curved blade in units of the outer radius, starting nearest the hub.
const FAN_BLADE: [(f32, f32); 19] = [
    (0.203, -0.065),
    (0.362, -0.018),
    (0.465, -0.204),
    (0.611, -0.142),
    (0.768, -0.097),
    (0.799, 0.069),
    (0.724, 0.197),
    (0.558, 0.444),
    (0.347, 0.355),
    (0.167, 0.225),
    (0.103, 0.271),
    (0.019, 0.289),
    (-0.042, 0.276),
    (-0.029, 0.252),
    (-0.004, 0.230),
    (0.015, 0.222),
    (0.143, 0.221),
    (0.276, 0.097),
    (0.203, -0.065),
];

pub(crate) fn mix(base: COLORREF, tint: COLORREF, percent: u32) -> COLORREF {
    let channel = |shift| {
        let from = (base >> shift) & 255u32;
        let to = (tint >> shift) & 255u32;
        ((from * (100 - percent) + to * percent + 50u32) / 100u32) as u8
    };
    rgb(channel(0), channel(8), channel(16))
}

pub(crate) struct GdiPlus(usize);

impl GdiPlus {
    pub(crate) fn start() -> Option<Self> {
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        let mut token = 0;
        (unsafe { GdiplusStartup(&mut token, &input, null_mut()) } == Ok).then(|| Self(token))
    }
}

impl Drop for GdiPlus {
    fn drop(&mut self) {
        unsafe { GdiplusShutdown(self.0) };
    }
}

pub(crate) struct Paint {
    dc: HDC,
    graphics: *mut GpGraphics,
}

impl Paint {
    pub(crate) fn new(dc: HDC) -> Self {
        let mut graphics = null_mut();
        unsafe {
            if GdipCreateFromHDC(dc, &mut graphics) == Ok {
                GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias8x8);
                GdipSetPixelOffsetMode(graphics, PixelOffsetModeHalf);
            } else {
                graphics = null_mut();
            }
        }
        Self { dc, graphics }
    }

    pub(crate) fn rounded(
        &self,
        rect: RECT,
        radius: i32,
        fill: COLORREF,
        border: Option<(COLORREF, i32)>,
    ) {
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width <= 0 || height <= 0 {
            return;
        }
        if !self.graphics.is_null() && self.fill_rounded(rect, radius, fill, border) {
            return;
        }
        let canvas = Canvas {
            dc: self.dc,
            dpi: 96,
            fonts: None,
        };
        let mut inset = 0;
        if let Some((color, thickness)) = border {
            canvas.round((rect.left, rect.top, width, height), radius * 2, color);
            inset = thickness;
        }
        canvas.round(
            (
                rect.left + inset,
                rect.top + inset,
                width - 2 * inset,
                height - 2 * inset,
            ),
            (radius - inset).max(1) * 2,
            fill,
        );
    }

    pub(crate) fn fan(&self, rect: RECT, phase: f64, color: COLORREF) {
        let radius = (rect.right - rect.left).min(rect.bottom - rect.top) as f32 / 2.0;
        if self.graphics.is_null() || radius <= 0.0 {
            return;
        }
        let x = (rect.left + rect.right) as f32 / 2.0;
        let y = (rect.top + rect.bottom) as f32 / 2.0;
        unsafe {
            let mut path = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) != Ok {
                return;
            }
            // Alternate fill leaves the space between the blades and rim transparent.
            for factor in [1.0, 0.88, 0.13] {
                let r = radius * factor;
                GdipAddPathEllipse(path, x - r, y - r, 2.0 * r, 2.0 * r);
            }
            for blade in 0..3 {
                let angle = phase + f64::from(blade) * std::f64::consts::TAU / 3.0;
                let (sin, cos) = (angle as f32).sin_cos();
                let points = FAN_BLADE.map(|(dx, dy)| PointF {
                    X: x + radius * (dx * cos - dy * sin),
                    Y: y + radius * (dx * sin + dy * cos),
                });
                GdipStartPathFigure(path);
                GdipAddPathBeziers(path, points.as_ptr(), points.len() as i32);
                GdipClosePathFigure(path);
            }
            let mut brush = null_mut();
            if GdipCreateSolidFill(argb(color), &mut brush) == Ok {
                GdipFillPath(self.graphics, brush.cast(), path);
                GdipDeleteBrush(brush.cast());
            }
            GdipDeletePath(path);
        }
    }

    fn fill_rounded(
        &self,
        rect: RECT,
        radius: i32,
        fill: COLORREF,
        border: Option<(COLORREF, i32)>,
    ) -> bool {
        let inset = border.map_or(0.0, |(_, thickness)| thickness as f32 / 2.0);
        let left = rect.left as f32 + inset;
        let top = rect.top as f32 + inset;
        let right = rect.right as f32 - inset;
        let bottom = rect.bottom as f32 - inset;
        let diameter = (2.0 * (radius as f32 - inset))
            .min(right - left)
            .min(bottom - top);
        if diameter <= 0.0 {
            return false;
        }
        unsafe {
            let mut path = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) != Ok {
                return false;
            }
            for (x, y, angle) in [
                (left, top, 180.0),
                (right - diameter, top, 270.0),
                (right - diameter, bottom - diameter, 0.0),
                (left, bottom - diameter, 90.0),
            ] {
                GdipAddPathArc(path, x, y, diameter, diameter, angle, 90.0);
            }
            GdipClosePathFigure(path);

            let mut brush = null_mut();
            let filled = if GdipCreateSolidFill(argb(fill), &mut brush) == Ok {
                let filled = GdipFillPath(self.graphics, brush.cast(), path) == Ok;
                GdipDeleteBrush(brush.cast());
                filled
            } else {
                false
            };
            let outlined = if let Some((color, thickness)) = border {
                let mut pen = null_mut();
                if GdipCreatePen1(argb(color), thickness as f32, UnitPixel, &mut pen) == Ok {
                    let outlined = GdipDrawPath(self.graphics, pen, path) == Ok;
                    GdipDeletePen(pen);
                    outlined
                } else {
                    false
                }
            } else {
                true
            };
            GdipDeletePath(path);
            filled && outlined
        }
    }
}

impl Drop for Paint {
    fn drop(&mut self) {
        if !self.graphics.is_null() {
            unsafe { GdipDeleteGraphics(self.graphics) };
        }
    }
}

fn argb(color: COLORREF) -> u32 {
    let red = color & 0xff;
    let green = (color >> 8) & 0xff;
    let blue = (color >> 16) & 0xff;
    0xff00_0000 | (red << 16) | (green << 8) | blue
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Graphics::Gdi::*;

    #[test]
    fn rounded_buttons_blend_edge_pixels_without_painting_the_corners() {
        let _graphics = GdiPlus::start().expect("Windows antialiased rendering");
        let size = 40;
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size,
                    biHeight: -size,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            assert!(!bitmap.is_null());
            let previous = SelectObject(dc, bitmap);

            let canvas = Canvas {
                dc,
                dpi: 96,
                fonts: None,
            };
            let background = COLORREF::MIN;
            let fill = 0x00ff_ffff;
            canvas.fill(0, 0, size, size, background);
            Paint::new(dc).rounded(
                RECT {
                    left: 0,
                    top: 0,
                    right: size,
                    bottom: size,
                },
                9,
                fill,
                None,
            );

            let corner = GetPixel(dc, 0, 0);
            let center = GetPixel(dc, 20, 20);
            let has_smooth_edge = (0..9).any(|y| {
                (0..9).any(|x| {
                    let pixel = GetPixel(dc, x, y);
                    pixel > background && pixel < fill
                })
            });

            SelectObject(dc, previous);
            DeleteObject(bitmap);
            DeleteDC(dc);
            assert_eq!(corner, background);
            assert_eq!(center, fill);
            assert!(has_smooth_edge);
        }
    }
}
