use windows::Win32::Graphics::Direct2D::Common::{D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ELLIPSE, D2D1_ROUNDED_RECT,
};

unsafe fn draw_chevron_up_icon(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    stroke: &ID2D1StrokeStyle,
    brush: &ID2D1SolidColorBrush,
) {
    let (dy_edge, dy_tip) = (2.0, -2.2);
    let left = D2D_POINT_2F {
        x: cx - 4.2,
        y: cy + dy_edge,
    };
    let tip = D2D_POINT_2F {
        x: cx,
        y: cy + dy_tip,
    };
    let right = D2D_POINT_2F {
        x: cx + 4.2,
        y: cy + dy_edge,
    };
    rt.DrawLine(left, tip, brush, 1.2, stroke);
    rt.DrawLine(tip, right, brush, 1.2, stroke);
}

unsafe fn draw_start_icon(rt: &ID2D1RenderTarget, cx: f32, cy: f32, brush: &ID2D1SolidColorBrush) {
    let sz = 4.6;
    let gap = 1.8;
    let coords = [
        (cx - sz - gap * 0.5, cy - sz - gap * 0.5),
        (cx + gap * 0.5, cy - sz - gap * 0.5),
        (cx - sz - gap * 0.5, cy + gap * 0.5),
        (cx + gap * 0.5, cy + gap * 0.5),
    ];
    for (x, y) in coords {
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + sz,
                bottom: y + sz,
            },
            radiusX: 1.2,
            radiusY: 1.2,
        };
        rt.FillRoundedRectangle(&rr, brush);
    }
}

unsafe fn draw_usage_icon(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    brush: &ID2D1SolidColorBrush,
    accent: &ID2D1SolidColorBrush,
) {
    let base_y = cy + 5.0;
    let bars = [
        (cx - 5.2, 5.5, brush),
        (cx - 1.2, 10.0, accent),
        (cx + 2.8, 7.5, brush),
    ];
    for (x, bh, b) in bars {
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: base_y - bh,
                right: x + 2.4,
                bottom: base_y,
            },
            radiusX: 1.0,
            radiusY: 1.0,
        };
        rt.FillRoundedRectangle(&rr, b);
    }
}

pub unsafe fn draw_dock_icon(
    rt: &ID2D1RenderTarget,
    name: &str,
    cx: f32,
    cy: f32,
    stroke: &ID2D1StrokeStyle,
    brush: &ID2D1SolidColorBrush,
    accent: &ID2D1SolidColorBrush,
) -> bool {
    match name {
        "grid" => draw_start_icon(rt, cx, cy, brush),
        "activity" => draw_usage_icon(rt, cx, cy, brush, accent),
        "tray" => draw_chevron_up_icon(rt, cx, cy, stroke, brush),
        "sparkles" => {
            rt.DrawLine(
                D2D_POINT_2F { x: cx, y: cy - 5.8 },
                D2D_POINT_2F { x: cx, y: cy + 5.8 },
                brush,
                1.05,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F { x: cx - 5.8, y: cy },
                D2D_POINT_2F { x: cx + 5.8, y: cy },
                brush,
                1.05,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 3.6,
                    y: cy - 3.6,
                },
                D2D_POINT_2F {
                    x: cx + 3.6,
                    y: cy + 3.6,
                },
                accent,
                0.91,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx + 3.6,
                    y: cy - 3.6,
                },
                D2D_POINT_2F {
                    x: cx - 3.6,
                    y: cy + 3.6,
                },
                accent,
                0.91,
                stroke,
            );
        }
        "sliders" => {
            for (dy, kx) in [(-3.6, cx - 2.2), (0.0, cx + 2.4), (3.6, cx - 0.8)] {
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
                    0.91,
                    stroke,
                );
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: kx, y: cy + dy },
                        radiusX: 1.8,
                        radiusY: 1.8,
                    },
                    accent,
                );
            }
        }
        "bell" => {
            let body = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - 4.0,
                    top: cy - 4.5,
                    right: cx + 4.0,
                    bottom: cy + 2.5,
                },
                radiusX: 3.5,
                radiusY: 3.5,
            };
            rt.DrawRoundedRectangle(&body, brush, 0.98, None);
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 5.2,
                    y: cy + 2.5,
                },
                D2D_POINT_2F {
                    x: cx + 5.2,
                    y: cy + 2.5,
                },
                brush,
                1.05,
                stroke,
            );
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy + 4.7 },
                    radiusX: 1.4,
                    radiusY: 1.4,
                },
                brush,
            );
        }
        "calendar" => {
            let box_r = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - 5.2,
                    top: cy - 4.2,
                    right: cx + 5.2,
                    bottom: cy + 5.2,
                },
                radiusX: 2.0,
                radiusY: 2.0,
            };
            rt.DrawRoundedRectangle(&box_r, brush, 0.94, None);
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 5.0,
                    y: cy - 1.2,
                },
                D2D_POINT_2F {
                    x: cx + 5.0,
                    y: cy - 1.2,
                },
                brush,
                0.84,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 2.4,
                    y: cy - 5.8,
                },
                D2D_POINT_2F {
                    x: cx - 2.4,
                    y: cy - 3.4,
                },
                brush,
                0.94,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx + 2.4,
                    y: cy - 5.8,
                },
                D2D_POINT_2F {
                    x: cx + 2.4,
                    y: cy - 3.4,
                },
                brush,
                0.94,
                stroke,
            );
        }
        "layers" => {
            for dy in [-3.4f32, 0.2, 3.8] {
                rt.DrawLine(
                    D2D_POINT_2F {
                        x: cx - 5.4,
                        y: cy + dy,
                    },
                    D2D_POINT_2F {
                        x: cx,
                        y: cy + dy + 1.8,
                    },
                    brush,
                    0.94,
                    stroke,
                );
                rt.DrawLine(
                    D2D_POINT_2F {
                        x: cx,
                        y: cy + dy + 1.8,
                    },
                    D2D_POINT_2F {
                        x: cx + 5.4,
                        y: cy + dy,
                    },
                    brush,
                    0.94,
                    stroke,
                );
            }
        }
        _ => return false,
    }
    true
}
