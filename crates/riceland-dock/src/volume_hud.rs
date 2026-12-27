use riceland_core::{ColorRgba, Config};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_ROUNDED_RECT, D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

use crate::renderer::D2DContext;
use crate::visualizer::CachedLayeredDib;

pub struct VolumeHudSurface {
    rt: ID2D1DCRenderTarget,
    dib: CachedLayeredDib,
    brush: ID2D1SolidColorBrush,
}

impl VolumeHudSurface {
    pub const W_DIP: f32 = 228.0;
    pub const H_DIP: f32 = 38.0;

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
                .map_err(|e| format!("VolumeHud CreateDCRenderTarget failed: {e}"))?;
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
                .map_err(|e| format!("VolumeHud CreateSolidColorBrush failed: {e}"))?;
            Ok(Self {
                rt,
                dib: CachedLayeredDib::default(),
                brush,
            })
        }
    }

    pub fn speaker_hit_rect() -> D2D_RECT_F {
        D2D_RECT_F {
            left: 6.0,
            top: 4.0,
            right: 36.0,
            bottom: Self::H_DIP - 4.0,
        }
    }

    pub fn bar_track_rect() -> D2D_RECT_F {
        D2D_RECT_F {
            left: 40.0,
            top: Self::H_DIP * 0.5 - 3.5,
            right: Self::W_DIP - 48.0,
            bottom: Self::H_DIP * 0.5 + 3.5,
        }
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
        opacity: f32,
        level: f32,
        muted: bool,
        d2d: &D2DContext,
        config: &Config,
    ) -> bool {
        if !self.dib.ensure(w_px, h_px) {
            return false;
        }
        let w = Self::W_DIP;
        let h = Self::H_DIP;
        let lv = level.clamp(0.0, 1.0);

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
            let text_col = ColorRgba::from_hex(&config.appearance.text_color);
            let muted_col = ColorRgba::from_hex(&config.appearance.muted_text_color);

            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.5,
                    top: 0.5,
                    right: w - 0.5,
                    bottom: h - 0.5,
                },
                radiusX: h * 0.5,
                radiusY: h * 0.5,
            };
            self.brush.SetColor(&D2D1_COLOR_F {
                r: bg_col.r,
                g: bg_col.g,
                b: bg_col.b,
                a: bg_col.a.max(0.95),
            });
            self.rt.FillRoundedRectangle(&rr, &self.brush);

            self.brush.SetColor(&D2D1_COLOR_F {
                r: border_col.r,
                g: border_col.g,
                b: border_col.b,
                a: border_col.a,
            });
            self.rt.DrawRoundedRectangle(&rr, &self.brush, 1.0, None);

            let icon_col = if muted || lv <= 0.005 {
                muted_col
            } else {
                text_col
            };
            self.brush.SetColor(&D2D1_COLOR_F {
                r: icon_col.r,
                g: icon_col.g,
                b: icon_col.b,
                a: icon_col.a,
            });
            let rt_base: &ID2D1RenderTarget = &self.rt;
            draw_speaker_glyph(
                rt_base,
                &d2d.factory,
                &d2d.round_stroke,
                21.0,
                h * 0.5,
                lv,
                muted,
                &self.brush,
            );

            let track = Self::bar_track_rect();
            let track_rr = D2D1_ROUNDED_RECT {
                rect: track,
                radiusX: 3.5,
                radiusY: 3.5,
            };
            self.brush.SetColor(&D2D1_COLOR_F {
                r: surf_col.r,
                g: surf_col.g,
                b: surf_col.b,
                a: 1.0,
            });
            self.rt.FillRoundedRectangle(&track_rr, &self.brush);

            let fill_w = ((track.right - track.left) * if muted { 0.0 } else { lv }).max(0.0);
            if fill_w > 1.0 {
                let fill_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: track.left,
                        top: track.top,
                        right: (track.left + fill_w).min(track.right),
                        bottom: track.bottom,
                    },
                    radiusX: 3.5,
                    radiusY: 3.5,
                };
                self.brush.SetColor(&D2D1_COLOR_F {
                    r: accent_col.r,
                    g: accent_col.g,
                    b: accent_col.b,
                    a: 1.0,
                });
                self.rt.FillRoundedRectangle(&fill_rr, &self.brush);
            }

            let pct_str = if muted {
                "Muted".to_string()
            } else {
                format!("{}%", (lv * 100.0).round() as u32)
            };
            let wide: Vec<u16> = pct_str.encode_utf16().collect();
            let txt_col = if muted { muted_col } else { text_col };
            self.brush.SetColor(&D2D1_COLOR_F {
                r: txt_col.r,
                g: txt_col.g,
                b: txt_col.b,
                a: txt_col.a,
            });
            self.rt.DrawText(
                &wide,
                &d2d.popover_value_format,
                &D2D_RECT_F {
                    left: track.right + 4.0,
                    top: 0.0,
                    right: w - 12.0,
                    bottom: h,
                },
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );

            if self.rt.EndDraw(None, None).is_err() {
                return false;
            }
        }

        let alpha_u8 = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        self.dib.present_alpha(hwnd, x_px, y_px, alpha_u8);
        true
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_speaker_glyph(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    stroke: &windows::Win32::Graphics::Direct2D::ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    level: f32,
    muted: bool,
    brush: &ID2D1SolidColorBrush,
) {
    if let Ok(geom) = factory.CreatePathGeometry() {
        if let Ok(sink) = geom.Open() {
            sink.BeginFigure(
                D2D_POINT_2F {
                    x: cx - 6.5,
                    y: cy - 2.4,
                },
                D2D1_FIGURE_BEGIN_FILLED,
            );
            sink.AddLine(D2D_POINT_2F {
                x: cx - 3.4,
                y: cy - 2.4,
            });
            sink.AddLine(D2D_POINT_2F {
                x: cx + 0.4,
                y: cy - 5.6,
            });
            sink.AddLine(D2D_POINT_2F {
                x: cx + 0.4,
                y: cy + 5.6,
            });
            sink.AddLine(D2D_POINT_2F {
                x: cx - 3.4,
                y: cy + 2.4,
            });
            sink.AddLine(D2D_POINT_2F {
                x: cx - 6.5,
                y: cy + 2.4,
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            let _ = sink.Close();
            rt.FillGeometry(&geom, brush, None);
        }
    }

    if muted || level <= 0.005 {
        rt.DrawLine(
            D2D_POINT_2F {
                x: cx + 3.0,
                y: cy - 2.8,
            },
            D2D_POINT_2F {
                x: cx + 7.4,
                y: cy + 2.8,
            },
            brush,
            1.6,
            stroke,
        );
        rt.DrawLine(
            D2D_POINT_2F {
                x: cx + 7.4,
                y: cy - 2.8,
            },
            D2D_POINT_2F {
                x: cx + 3.0,
                y: cy + 2.8,
            },
            brush,
            1.6,
            stroke,
        );
        return;
    }

    let draw_arc = |r: f32| {
        if let Ok(geom) = factory.CreatePathGeometry() {
            if let Ok(sink) = geom.Open() {
                let dx = r * 0.52;
                let dy = r * 0.72;
                sink.BeginFigure(
                    D2D_POINT_2F {
                        x: cx + dx,
                        y: cy - dy,
                    },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: D2D_POINT_2F {
                        x: cx + dx,
                        y: cy + dy,
                    },
                    size: D2D_SIZE_F {
                        width: r,
                        height: r,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
                sink.EndFigure(windows::Win32::Graphics::Direct2D::Common::D2D1_FIGURE_END_OPEN);
                let _ = sink.Close();
                rt.DrawGeometry(&geom, brush, 1.5, stroke);
            }
        }
    };

    draw_arc(4.2);
    if level > 0.45 {
        draw_arc(7.0);
    }
}
