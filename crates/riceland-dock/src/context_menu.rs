use riceland_core::{ColorRgba, Config};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT, D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

use crate::renderer::D2DContext;
use crate::visualizer::CachedLayeredDib;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMenuIcon {
    Activity,
    Sliders,
    Music,
    Waves,
    Pin,
    Open,
    NewWindow,
    Taskbar,
    Refresh,
    Power,
    Lock,
    Sleep,
    Trash,
    Close,
    Tray,
}

#[derive(Debug, Clone)]
pub struct ContextMenuItem {
    pub id: u32,
    pub label: String,
    pub icon: ContextMenuIcon,
    pub checked: Option<bool>,
    pub danger: bool,
    pub shortcut: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ContextMenuEntry {
    Separator,
    Action(ContextMenuItem),
}

pub struct ContextMenuSurface {
    rt: ID2D1DCRenderTarget,
    dib: CachedLayeredDib,
    brush: ID2D1SolidColorBrush,
}

impl ContextMenuSurface {
    pub const W_DIP: f32 = 264.0;
    const PAD_Y: f32 = 6.0;
    const PAD_X: f32 = 6.0;
    const ROW_H: f32 = 30.0;
    const SEP_H: f32 = 9.0;

    pub fn new(d2d: &D2DContext, dpi: u32) -> Result<Self, String> {
        unsafe {
            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi as f32,
                dpiY: dpi as f32,
                ..Default::default()
            };
            let rt = d2d
                .factory
                .CreateDCRenderTarget(&rt_props)
                .map_err(|e| format!("ContextMenu CreateDCRenderTarget failed: {e}"))?;
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let brush = rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    },
                    None,
                )
                .map_err(|e| format!("ContextMenu CreateSolidColorBrush failed: {e}"))?;
            Ok(Self {
                rt,
                dib: CachedLayeredDib::default(),
                brush,
            })
        }
    }

    pub fn compute_size_dip(entries: &[ContextMenuEntry]) -> (f32, f32) {
        let mut h = Self::PAD_Y * 2.0;
        for e in entries {
            h += match e {
                ContextMenuEntry::Separator => Self::SEP_H,
                ContextMenuEntry::Action(_) => Self::ROW_H,
            };
        }
        (Self::W_DIP, h.max(36.0))
    }

    pub fn hit_test(entries: &[ContextMenuEntry], x_dip: f32, y_dip: f32) -> Option<usize> {
        if x_dip < Self::PAD_X || x_dip > Self::W_DIP - Self::PAD_X {
            return None;
        }
        let mut y = Self::PAD_Y;
        for (i, e) in entries.iter().enumerate() {
            match e {
                ContextMenuEntry::Separator => {
                    y += Self::SEP_H;
                }
                ContextMenuEntry::Action(_) => {
                    if y_dip >= y && y_dip < y + Self::ROW_H {
                        return Some(i);
                    }
                    y += Self::ROW_H;
                }
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_layered(
        &mut self,
        hwnd: HWND,
        x_px: i32,
        y_px: i32,
        w_px: i32,
        h_px: i32,
        dpi: u32,
        entries: &[ContextMenuEntry],
        hover_idx: Option<usize>,
        d2d: &D2DContext,
        config: &Config,
    ) -> bool {
        if !self.dib.ensure(w_px, h_px) {
            return false;
        }
        let (w, h) = Self::compute_size_dip(entries);

        unsafe {
            self.rt.SetDpi(dpi as f32, dpi as f32);
            let bind = RECT {
                left: 0,
                top: 0,
                right: w_px,
                bottom: h_px,
            };
            if self.rt.BindDC(self.dib.dc(), &bind).is_err() {
                return false;
            }
            self.rt.BeginDraw();
            self.rt.SetTransform(&Matrix3x2::identity());
            self.rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let bg_col = ColorRgba::from_hex(&config.appearance.background_color);
            let surf_col = ColorRgba::from_hex(&config.appearance.surface_color);
            let border_col = ColorRgba::from_hex(&config.appearance.border_color);
            let accent_col = ColorRgba::from_hex(&config.appearance.accent_color);
            let hover_col = ColorRgba::from_hex(&config.appearance.hover_pill_color);
            let text_col = ColorRgba::from_hex(&config.appearance.text_color);
            let muted_col = ColorRgba::from_hex(&config.appearance.muted_text_color);

            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.5,
                    top: 0.5,
                    right: w - 0.5,
                    bottom: h - 0.5,
                },
                radiusX: 10.0,
                radiusY: 10.0,
            };
            self.brush.SetColor(&D2D1_COLOR_F {
                r: bg_col.r,
                g: bg_col.g,
                b: bg_col.b,
                a: bg_col.a.max(0.97),
            });
            self.rt.FillRoundedRectangle(&rr, &self.brush);

            self.brush.SetColor(&D2D1_COLOR_F {
                r: border_col.r,
                g: border_col.g,
                b: border_col.b,
                a: border_col.a,
            });
            self.rt.DrawRoundedRectangle(&rr, &self.brush, 1.0, None);

            let rt_base: &ID2D1RenderTarget = &self.rt;
            let mut y = Self::PAD_Y;

            for (idx, entry) in entries.iter().enumerate() {
                match entry {
                    ContextMenuEntry::Separator => {
                        let sy = y + Self::SEP_H * 0.5;
                        self.brush.SetColor(&D2D1_COLOR_F {
                            r: border_col.r,
                            g: border_col.g,
                            b: border_col.b,
                            a: border_col.a * 0.8,
                        });
                        self.rt.DrawLine(
                            D2D_POINT_2F { x: 12.0, y: sy },
                            D2D_POINT_2F { x: w - 12.0, y: sy },
                            &self.brush,
                            1.0,
                            None,
                        );
                        y += Self::SEP_H;
                    }
                    ContextMenuEntry::Action(item) => {
                        let is_hover = hover_idx == Some(idx);
                        let row_rect = D2D_RECT_F {
                            left: Self::PAD_X,
                            top: y + 1.0,
                            right: w - Self::PAD_X,
                            bottom: y + Self::ROW_H - 1.0,
                        };
                        if is_hover {
                            let hcol = if item.danger {
                                D2D1_COLOR_F {
                                    r: 0.90,
                                    g: 0.28,
                                    b: 0.34,
                                    a: 0.22,
                                }
                            } else {
                                D2D1_COLOR_F {
                                    r: hover_col.r,
                                    g: hover_col.g,
                                    b: hover_col.b,
                                    a: hover_col.a.max(0.85),
                                }
                            };
                            self.brush.SetColor(&hcol);
                            self.rt.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: row_rect,
                                    radiusX: 6.5,
                                    radiusY: 6.5,
                                },
                                &self.brush,
                            );
                        }

                        let icon_col = if item.danger {
                            D2D1_COLOR_F {
                                r: 0.96,
                                g: 0.44,
                                b: 0.48,
                                a: if is_hover { 1.0 } else { 0.88 },
                            }
                        } else if item.checked == Some(true) || is_hover {
                            D2D1_COLOR_F {
                                r: accent_col.r,
                                g: accent_col.g,
                                b: accent_col.b,
                                a: 1.0,
                            }
                        } else {
                            D2D1_COLOR_F {
                                r: muted_col.r,
                                g: muted_col.g,
                                b: muted_col.b,
                                a: 1.0,
                            }
                        };
                        self.brush.SetColor(&icon_col);
                        draw_menu_icon(
                            rt_base,
                            &d2d.factory,
                            &d2d.round_stroke,
                            item.icon,
                            row_rect.left + 15.0,
                            (row_rect.top + row_rect.bottom) * 0.5,
                            &self.brush,
                        );

                        let right_reserve = if item.checked.is_some() {
                            38.0
                        } else if item.shortcut.is_some() {
                            100.0
                        } else {
                            12.0
                        };

                        let label_col = if item.danger && is_hover {
                            D2D1_COLOR_F {
                                r: 0.98,
                                g: 0.56,
                                b: 0.58,
                                a: 1.0,
                            }
                        } else {
                            D2D1_COLOR_F {
                                r: text_col.r,
                                g: text_col.g,
                                b: text_col.b,
                                a: text_col.a,
                            }
                        };
                        self.brush.SetColor(&label_col);
                        let wide: Vec<u16> = item.label.encode_utf16().collect();
                        self.rt.DrawText(
                            &wide,
                            &d2d.popover_label_format,
                            &D2D_RECT_F {
                                left: row_rect.left + 30.0,
                                top: row_rect.top,
                                right: row_rect.right - right_reserve,
                                bottom: row_rect.bottom,
                            },
                            &self.brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );

                        if let Some(is_on) = item.checked {
                            let pill_w = 24.0;
                            let pill_h = 13.0;
                            let px = row_rect.right - pill_w - 8.0;
                            let py = (row_rect.top + row_rect.bottom - pill_h) * 0.5;
                            let track_col = if is_on {
                                D2D1_COLOR_F {
                                    r: accent_col.r,
                                    g: accent_col.g,
                                    b: accent_col.b,
                                    a: 0.95,
                                }
                            } else {
                                D2D1_COLOR_F {
                                    r: surf_col.r,
                                    g: surf_col.g,
                                    b: surf_col.b,
                                    a: 1.0,
                                }
                            };
                            self.brush.SetColor(&track_col);
                            self.rt.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F {
                                        left: px,
                                        top: py,
                                        right: px + pill_w,
                                        bottom: py + pill_h,
                                    },
                                    radiusX: pill_h * 0.5,
                                    radiusY: pill_h * 0.5,
                                },
                                &self.brush,
                            );
                            if !is_on {
                                self.brush.SetColor(&D2D1_COLOR_F {
                                    r: border_col.r,
                                    g: border_col.g,
                                    b: border_col.b,
                                    a: 1.0,
                                });
                                self.rt.DrawRoundedRectangle(
                                    &D2D1_ROUNDED_RECT {
                                        rect: D2D_RECT_F {
                                            left: px + 0.5,
                                            top: py + 0.5,
                                            right: px + pill_w - 0.5,
                                            bottom: py + pill_h - 0.5,
                                        },
                                        radiusX: pill_h * 0.5,
                                        radiusY: pill_h * 0.5,
                                    },
                                    &self.brush,
                                    1.0,
                                    None,
                                );
                            }
                            let knob_r = 4.3;
                            let knob_cx = if is_on { px + pill_w - 6.5 } else { px + 6.5 };
                            self.brush.SetColor(&D2D1_COLOR_F {
                                r: if is_on { bg_col.r } else { muted_col.r },
                                g: if is_on { bg_col.g } else { muted_col.g },
                                b: if is_on { bg_col.b } else { muted_col.b },
                                a: 1.0,
                            });
                            self.rt.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: D2D_POINT_2F {
                                        x: knob_cx,
                                        y: py + pill_h * 0.5,
                                    },
                                    radiusX: knob_r,
                                    radiusY: knob_r,
                                },
                                &self.brush,
                            );
                        } else if let Some(ref sc) = item.shortcut {
                            self.brush.SetColor(&D2D1_COLOR_F {
                                r: muted_col.r,
                                g: muted_col.g,
                                b: muted_col.b,
                                a: 0.8,
                            });
                            let sc_w: Vec<u16> = sc.encode_utf16().collect();
                            self.rt.DrawText(
                                &sc_w,
                                &d2d.popover_value_format,
                                &D2D_RECT_F {
                                    left: row_rect.right - 102.0,
                                    top: row_rect.top,
                                    right: row_rect.right - 8.0,
                                    bottom: row_rect.bottom,
                                },
                                &self.brush,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }

                        y += Self::ROW_H;
                    }
                }
            }

            if self.rt.EndDraw(None, None).is_err() {
                return false;
            }
        }

        self.dib.present(hwnd, x_px, y_px);
        true
    }
}

unsafe fn draw_menu_icon(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    stroke: &ID2D1StrokeStyle,
    icon: ContextMenuIcon,
    cx: f32,
    cy: f32,
    brush: &ID2D1SolidColorBrush,
) {
    match icon {
        ContextMenuIcon::Activity => {
            let pts = [
                (cx - 6.0, cy),
                (cx - 3.2, cy),
                (cx - 1.4, cy - 4.8),
                (cx + 1.4, cy + 4.8),
                (cx + 3.2, cy),
                (cx + 6.0, cy),
            ];
            for w in pts.windows(2) {
                rt.DrawLine(
                    D2D_POINT_2F {
                        x: w[0].0,
                        y: w[0].1,
                    },
                    D2D_POINT_2F {
                        x: w[1].0,
                        y: w[1].1,
                    },
                    brush,
                    1.45,
                    stroke,
                );
            }
        }
        ContextMenuIcon::Sliders => {
            for (dy, kx) in [(-3.6, cx - 2.0), (0.0, cx + 2.4), (3.6, cx - 0.8)] {
                rt.DrawLine(
                    D2D_POINT_2F {
                        x: cx - 5.5,
                        y: cy + dy,
                    },
                    D2D_POINT_2F {
                        x: cx + 5.5,
                        y: cy + dy,
                    },
                    brush,
                    1.2,
                    stroke,
                );
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: kx, y: cy + dy },
                        radiusX: 1.7,
                        radiusY: 1.7,
                    },
                    brush,
                );
            }
        }
        ContextMenuIcon::Music => {
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 1.5,
                    y: cy + 3.2,
                },
                D2D_POINT_2F {
                    x: cx - 1.5,
                    y: cy - 4.4,
                },
                brush,
                1.4,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx + 4.0,
                    y: cy + 2.0,
                },
                D2D_POINT_2F {
                    x: cx + 4.0,
                    y: cy - 5.4,
                },
                brush,
                1.4,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 1.5,
                    y: cy - 4.4,
                },
                D2D_POINT_2F {
                    x: cx + 4.0,
                    y: cy - 5.4,
                },
                brush,
                1.5,
                stroke,
            );
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: cx - 3.2,
                        y: cy + 3.4,
                    },
                    radiusX: 2.0,
                    radiusY: 1.6,
                },
                brush,
            );
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: cx + 2.3,
                        y: cy + 2.2,
                    },
                    radiusX: 2.0,
                    radiusY: 1.6,
                },
                brush,
            );
        }
        ContextMenuIcon::Waves => {
            for (dx, hh) in [(-4.5, 2.2), (-1.5, 5.0), (1.5, 3.6), (4.5, 2.4)] {
                rt.DrawLine(
                    D2D_POINT_2F {
                        x: cx + dx,
                        y: cy - hh,
                    },
                    D2D_POINT_2F {
                        x: cx + dx,
                        y: cy + hh,
                    },
                    brush,
                    1.6,
                    stroke,
                );
            }
        }
        ContextMenuIcon::Pin => {
            if let Ok(geom) = factory.CreatePathGeometry() {
                if let Ok(sink) = geom.Open() {
                    sink.BeginFigure(
                        D2D_POINT_2F {
                            x: cx - 3.0,
                            y: cy - 4.8,
                        },
                        D2D1_FIGURE_BEGIN_FILLED,
                    );
                    sink.AddLine(D2D_POINT_2F {
                        x: cx + 3.0,
                        y: cy - 4.8,
                    });
                    sink.AddLine(D2D_POINT_2F {
                        x: cx + 2.2,
                        y: cy - 0.5,
                    });
                    sink.AddLine(D2D_POINT_2F {
                        x: cx + 4.4,
                        y: cy + 1.4,
                    });
                    sink.AddLine(D2D_POINT_2F {
                        x: cx - 4.4,
                        y: cy + 1.4,
                    });
                    sink.AddLine(D2D_POINT_2F {
                        x: cx - 2.2,
                        y: cy - 0.5,
                    });
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    let _ = sink.Close();
                    rt.FillGeometry(&geom, brush, None);
                }
            }
            rt.DrawLine(
                D2D_POINT_2F { x: cx, y: cy + 1.4 },
                D2D_POINT_2F { x: cx, y: cy + 5.6 },
                brush,
                1.5,
                stroke,
            );
        }
        ContextMenuIcon::Open => {
            rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 5.2,
                        top: cy - 4.2,
                        right: cx + 5.2,
                        bottom: cy + 4.8,
                    },
                    radiusX: 1.8,
                    radiusY: 1.8,
                },
                brush,
                1.3,
                None,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 5.0,
                    y: cy - 1.5,
                },
                D2D_POINT_2F {
                    x: cx + 5.0,
                    y: cy - 1.5,
                },
                brush,
                1.1,
                None,
            );
        }
        ContextMenuIcon::NewWindow => {
            rt.DrawLine(
                D2D_POINT_2F { x: cx - 4.5, y: cy },
                D2D_POINT_2F { x: cx + 4.5, y: cy },
                brush,
                1.6,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F { x: cx, y: cy - 4.5 },
                D2D_POINT_2F { x: cx, y: cy + 4.5 },
                brush,
                1.6,
                stroke,
            );
        }
        ContextMenuIcon::Taskbar => {
            rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 5.5,
                        top: cy - 4.5,
                        right: cx + 5.5,
                        bottom: cy + 4.5,
                    },
                    radiusX: 1.8,
                    radiusY: 1.8,
                },
                brush,
                1.3,
                None,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 3.5,
                    y: cy + 2.2,
                },
                D2D_POINT_2F {
                    x: cx + 3.5,
                    y: cy + 2.2,
                },
                brush,
                1.8,
                stroke,
            );
        }
        ContextMenuIcon::Refresh => {
            if let Ok(geom) = factory.CreatePathGeometry() {
                if let Ok(sink) = geom.Open() {
                    let r = 4.6;
                    sink.BeginFigure(
                        D2D_POINT_2F {
                            x: cx + r * 0.72,
                            y: cy - r * 0.68,
                        },
                        D2D1_FIGURE_BEGIN_HOLLOW,
                    );
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: D2D_POINT_2F {
                            x: cx - r * 0.15,
                            y: cy - r * 0.98,
                        },
                        size: D2D_SIZE_F {
                            width: r,
                            height: r,
                        },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_LARGE,
                    });
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    let _ = sink.Close();
                    rt.DrawGeometry(&geom, brush, 1.45, stroke);
                }
            }
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx + 3.6,
                    y: cy - 5.2,
                },
                D2D_POINT_2F {
                    x: cx + 3.6,
                    y: cy - 2.2,
                },
                brush,
                1.45,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx + 0.8,
                    y: cy - 2.2,
                },
                D2D_POINT_2F {
                    x: cx + 3.6,
                    y: cy - 2.2,
                },
                brush,
                1.45,
                stroke,
            );
        }
        ContextMenuIcon::Power => {
            if let Ok(geom) = factory.CreatePathGeometry() {
                if let Ok(sink) = geom.Open() {
                    let r = 4.6;
                    sink.BeginFigure(
                        D2D_POINT_2F {
                            x: cx + 2.8,
                            y: cy - 3.6,
                        },
                        D2D1_FIGURE_BEGIN_HOLLOW,
                    );
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: D2D_POINT_2F {
                            x: cx - 2.8,
                            y: cy - 3.6,
                        },
                        size: D2D_SIZE_F {
                            width: r,
                            height: r,
                        },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_LARGE,
                    });
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    let _ = sink.Close();
                    rt.DrawGeometry(&geom, brush, 1.5, stroke);
                }
            }
            rt.DrawLine(
                D2D_POINT_2F { x: cx, y: cy - 5.5 },
                D2D_POINT_2F { x: cx, y: cy - 0.5 },
                brush,
                1.6,
                stroke,
            );
        }
        ContextMenuIcon::Lock => {
            rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 4.4,
                        top: cy - 0.8,
                        right: cx + 4.4,
                        bottom: cy + 5.2,
                    },
                    radiusX: 1.5,
                    radiusY: 1.5,
                },
                brush,
                1.45,
                None,
            );
            if let Ok(geom) = factory.CreatePathGeometry() {
                if let Ok(sink) = geom.Open() {
                    sink.BeginFigure(
                        D2D_POINT_2F {
                            x: cx - 2.6,
                            y: cy - 0.8,
                        },
                        D2D1_FIGURE_BEGIN_HOLLOW,
                    );
                    sink.AddLine(D2D_POINT_2F {
                        x: cx - 2.6,
                        y: cy - 3.0,
                    });
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: D2D_POINT_2F {
                            x: cx + 2.6,
                            y: cy - 3.0,
                        },
                        size: D2D_SIZE_F {
                            width: 2.6,
                            height: 2.4,
                        },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: windows::Win32::Graphics::Direct2D::D2D1_ARC_SIZE_SMALL,
                    });
                    sink.AddLine(D2D_POINT_2F {
                        x: cx + 2.6,
                        y: cy - 0.8,
                    });
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    let _ = sink.Close();
                    rt.DrawGeometry(&geom, brush, 1.45, stroke);
                }
            }
        }
        ContextMenuIcon::Sleep => {
            if let Ok(geom) = factory.CreatePathGeometry() {
                if let Ok(sink) = geom.Open() {
                    sink.BeginFigure(
                        D2D_POINT_2F {
                            x: cx + 3.6,
                            y: cy + 1.8,
                        },
                        D2D1_FIGURE_BEGIN_HOLLOW,
                    );
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: D2D_POINT_2F {
                            x: cx - 0.6,
                            y: cy - 4.8,
                        },
                        size: D2D_SIZE_F {
                            width: 4.8,
                            height: 4.8,
                        },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_LARGE,
                    });
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    let _ = sink.Close();
                    rt.DrawGeometry(&geom, brush, 1.5, stroke);
                }
            }
        }
        ContextMenuIcon::Trash => {
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 5.2,
                    y: cy - 3.4,
                },
                D2D_POINT_2F {
                    x: cx + 5.2,
                    y: cy - 3.4,
                },
                brush,
                1.4,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 2.0,
                    y: cy - 5.2,
                },
                D2D_POINT_2F {
                    x: cx + 2.0,
                    y: cy - 5.2,
                },
                brush,
                1.4,
                stroke,
            );
            rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 3.8,
                        top: cy - 3.0,
                        right: cx + 3.8,
                        bottom: cy + 5.0,
                    },
                    radiusX: 1.2,
                    radiusY: 1.2,
                },
                brush,
                1.35,
                None,
            );
            for dx in [-1.4f32, 1.4] {
                rt.DrawLine(
                    D2D_POINT_2F {
                        x: cx + dx,
                        y: cy - 1.0,
                    },
                    D2D_POINT_2F {
                        x: cx + dx,
                        y: cy + 3.0,
                    },
                    brush,
                    1.2,
                    stroke,
                );
            }
        }
        ContextMenuIcon::Close => {
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 3.8,
                    y: cy - 3.8,
                },
                D2D_POINT_2F {
                    x: cx + 3.8,
                    y: cy + 3.8,
                },
                brush,
                1.6,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx + 3.8,
                    y: cy - 3.8,
                },
                D2D_POINT_2F {
                    x: cx - 3.8,
                    y: cy + 3.8,
                },
                brush,
                1.6,
                stroke,
            );
        }
        ContextMenuIcon::Tray => {
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 4.2,
                    y: cy + 1.8,
                },
                D2D_POINT_2F { x: cx, y: cy - 2.4 },
                brush,
                1.6,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F { x: cx, y: cy - 2.4 },
                D2D_POINT_2F {
                    x: cx + 4.2,
                    y: cy + 1.8,
                },
                brush,
                1.6,
                stroke,
            );
        }
    }
}
