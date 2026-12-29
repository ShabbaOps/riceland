use chrono::Local;
use riceland_core::{ColorRgba, Config, WidgetId};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1RenderTarget, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{IDWriteTextFormat, DWRITE_MEASURING_MODE_NATURAL};

use crate::control_center::tile_is_active;
use crate::glyphs::draw_glyph;
use crate::media::MediaAction;
use crate::renderer::{
    draw_next_icon, draw_pause_icon, draw_play_icon, draw_prev_icon, draw_rounded_bitmap_cover,
    D2DContext,
};
use crate::unified_ui::{SliderRects, UnifiedLayout, UnifiedRenderInput};

const CARD_RADIUS: f32 = 8.5;
const TILE_RADIUS: f32 = 7.0;
const CHIP_RADIUS: f32 = 6.0;

pub struct MediaTileParts {
    pub cover: Option<D2D_RECT_F>,
    pub text: Option<D2D_RECT_F>,
    pub buttons: D2D_RECT_F,
    pub seek: Option<D2D_RECT_F>,
}

pub fn media_tile_parts(r: D2D_RECT_F) -> MediaTileParts {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let tall = h > 110.0;
    let art = 44.0f32.min(h - 20.0);
    let top = r.top + 10.0;
    let cover = (w >= 186.0).then_some(D2D_RECT_F {
        left: r.left + 12.0,
        top,
        right: r.left + 12.0 + art,
        bottom: top + art,
    });
    let after_cover = cover.map_or(r.left + 12.0, |c| c.right + 10.0);
    let buttons_w = 108.0;
    if tall {
        let left = (r.left + r.right - buttons_w) * 0.5;
        return MediaTileParts {
            cover,
            text: Some(D2D_RECT_F {
                left: after_cover,
                top: top + 4.0,
                right: r.right - 12.0,
                bottom: top + art - 4.0,
            }),
            buttons: D2D_RECT_F {
                left,
                top: r.bottom - 36.0,
                right: left + buttons_w,
                bottom: r.bottom - 10.0,
            },
            seek: Some(D2D_RECT_F {
                left: r.left + 12.0,
                top: r.bottom - 50.0,
                right: r.right - 12.0,
                bottom: r.bottom - 40.0,
            }),
        };
    }
    let room = r.right - after_cover - buttons_w - 12.0;
    let left = if room > 56.0 {
        r.right - buttons_w - 12.0
    } else {
        (cover.map_or(r.left, |c| c.right) + r.right - buttons_w) * 0.5
    };
    let cy = (r.top + r.bottom) * 0.5;
    MediaTileParts {
        cover,
        text: (room > 56.0).then_some(D2D_RECT_F {
            left: after_cover,
            top: cy - 18.0,
            right: left - 8.0,
            bottom: cy + 18.0,
        }),
        buttons: D2D_RECT_F {
            left,
            top: cy - 13.0,
            right: left + buttons_w,
            bottom: cy + 13.0,
        },
        seek: None,
    }
}

pub fn tray_has_header(r: &D2D_RECT_F) -> bool {
    r.bottom - r.top > 90.0
}

pub fn usage_has_room(r: &D2D_RECT_F) -> bool {
    r.right - r.left > 190.0 && r.bottom - r.top > 120.0
}

fn fade(c: ColorRgba, a: f32) -> ColorRgba {
    ColorRgba { a, ..c }
}

fn middle(r: &D2D_RECT_F) -> (f32, f32) {
    ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5)
}

fn around(cx: f32, cy: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: cx - w * 0.5,
        top: cy - h * 0.5,
        right: cx + w * 0.5,
        bottom: cy + h * 0.5,
    }
}

fn round(rect: D2D_RECT_F, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    }
}

struct Look {
    surface: ColorRgba,
    border: ColorRgba,
    accent: ColorRgba,
    hover: ColorRgba,
    text: ColorRgba,
    muted: ColorRgba,
}

struct Painter<'a> {
    rt: &'a ID2D1RenderTarget,
    d2d: &'a D2DContext,
    brush: ID2D1SolidColorBrush,
    look: Look,
}

struct Slider<'a> {
    glyph: &'a str,
    level: Option<f32>,
    label: String,
    track: D2D_RECT_F,
    outputs: bool,
    flat: bool,
}

impl Painter<'_> {
    unsafe fn ink(&self, c: ColorRgba) -> &ID2D1SolidColorBrush {
        self.brush.SetColor(&D2D1_COLOR_F {
            r: c.r,
            g: c.g,
            b: c.b,
            a: c.a,
        });
        &self.brush
    }

    unsafe fn fill(&self, rect: D2D_RECT_F, radius: f32, c: ColorRgba) {
        self.rt
            .FillRoundedRectangle(&round(rect, radius), self.ink(c));
    }

    unsafe fn outline(&self, rect: D2D_RECT_F, radius: f32, c: ColorRgba, width: f32) {
        self.rt
            .DrawRoundedRectangle(&round(rect, radius), self.ink(c), width, None);
    }

    unsafe fn dot(&self, x: f32, y: f32, radius: f32, c: ColorRgba) {
        self.fill(around(x, y, radius * 2.0, radius * 2.0), radius, c);
    }

    unsafe fn line(&self, from: (f32, f32), to: (f32, f32), width: f32, c: ColorRgba) {
        self.rt.DrawLine(
            D2D_POINT_2F {
                x: from.0,
                y: from.1,
            },
            D2D_POINT_2F { x: to.0, y: to.1 },
            self.ink(c),
            width,
            &self.d2d.round_stroke,
        );
    }

    unsafe fn chevron(&self, cx: f32, cy: f32, size: f32, c: ColorRgba) {
        self.line(
            (cx - size * 0.55, cy - size),
            (cx + size * 0.55, cy),
            1.6,
            c,
        );
        self.line(
            (cx + size * 0.55, cy),
            (cx - size * 0.55, cy + size),
            1.6,
            c,
        );
    }

    unsafe fn card(&self, rect: D2D_RECT_F) {
        self.fill(rect, CARD_RADIUS, fade(self.look.surface, 0.34));
        self.outline(rect, CARD_RADIUS, self.look.border, 0.8);
    }

    unsafe fn bar(&self, x0: f32, x1: f32, cy: f32, half: f32, level: f32) {
        let whole = D2D_RECT_F {
            left: x0,
            top: cy - half,
            right: x1,
            bottom: cy + half,
        };
        self.fill(whole, half, self.look.surface);
        if level > 0.01 {
            let right = x0 + ((x1 - x0) * level.min(1.0)).max(half * 2.0);
            self.fill(D2D_RECT_F { right, ..whole }, half, self.look.accent);
        }
    }

    unsafe fn glyph(&self, name: &str, cx: f32, cy: f32, size: f32, c: ColorRgba) {
        draw_glyph(
            self.rt,
            &self.d2d.factory,
            &self.d2d.round_stroke,
            name,
            cx,
            cy,
            size,
            self.ink(c),
        );
    }

    unsafe fn text(&self, s: &str, format: &IDWriteTextFormat, rect: D2D_RECT_F, c: ColorRgba) {
        let wide: Vec<u16> = s.encode_utf16().collect();
        self.rt.DrawText(
            &wide,
            format,
            &rect,
            self.ink(c),
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }

    unsafe fn stacked(&self, r: D2D_RECT_F, glyph: &str, label: &str, ink: ColorRgba) {
        let (cx, cy) = middle(&r);
        self.glyph(glyph, cx, cy - 8.0, 19.0, ink);
        self.text(
            label,
            &self.d2d.app_label_format,
            D2D_RECT_F {
                left: r.left + 2.0,
                top: cy + 7.0,
                right: r.right - 2.0,
                bottom: cy + 25.0,
            },
            ink,
        );
    }

    unsafe fn two_lines(&self, r: D2D_RECT_F, title: &str, sub: &str, sub_ink: ColorRgba) {
        let mid = (r.top + r.bottom) * 0.5;
        self.text(
            title,
            &self.d2d.tile_label_format,
            D2D_RECT_F {
                top: mid - 17.0,
                bottom: mid,
                ..r
            },
            self.look.text,
        );
        self.text(
            sub,
            &self.d2d.tile_text_format,
            D2D_RECT_F {
                top: mid,
                bottom: mid + 17.0,
                ..r
            },
            sub_ink,
        );
    }

    unsafe fn slider(&self, r: D2D_RECT_F, s: Slider<'_>) {
        let (cx, cy) = middle(&r);
        let look = &self.look;
        let level = s.level.unwrap_or(0.0).clamp(0.0, 1.0);
        if r.right - r.left <= 100.0 {
            self.fill(r, TILE_RADIUS, look.surface);
            self.glyph(s.glyph, cx, cy - 11.0, 18.0, look.text);
            self.text(
                &s.label,
                &self.d2d.app_label_format,
                D2D_RECT_F {
                    top: cy + 1.0,
                    bottom: cy + 17.0,
                    ..r
                },
                look.muted,
            );
            let (x0, x1, y) = (r.left + 10.0, r.right - 10.0, r.bottom - 9.0);
            self.fill(around(cx, y, x1 - x0, 4.0), 2.0, look.border);
            if level > 0.01 {
                self.fill(
                    D2D_RECT_F {
                        left: x0,
                        top: y - 2.0,
                        right: x0 + ((x1 - x0) * level).max(4.0),
                        bottom: y + 2.0,
                    },
                    2.0,
                    look.accent,
                );
            }
            return;
        }
        if !s.flat {
            self.card(r);
        }
        let icon = r.left + 25.0;
        self.fill(around(icon, cy, 26.0, 26.0), CHIP_RADIUS, look.surface);
        self.glyph(s.glyph, icon, cy, 15.0, look.text);
        self.bar(s.track.left, s.track.right, cy, 2.6, level);
        if s.level.is_some() {
            let x = s.track.left + (s.track.right - s.track.left) * level;
            self.dot(x, cy, 5.0, look.accent);
        }
        if r.right - r.left > 180.0 {
            self.text(
                &s.label,
                &self.d2d.popover_value_format,
                D2D_RECT_F {
                    left: s.track.right + 2.0,
                    top: cy - 12.0,
                    right: r.right - 44.0,
                    bottom: cy + 12.0,
                },
                if s.level.is_some() {
                    look.text
                } else {
                    look.muted
                },
            );
        }
        let more = r.right - 26.0;
        self.fill(around(more, cy, 28.0, 26.0), CHIP_RADIUS, look.surface);
        if s.outputs {
            for (dy, len) in [(-3.0f32, 4.5f32), (0.0, 6.0), (3.0, 4.0)] {
                self.line(
                    (more - 5.5, cy + dy),
                    (more - 5.5 + len, cy + dy),
                    1.4,
                    look.text,
                );
            }
            self.chevron(more + 4.3, cy, 3.0, look.text);
        } else {
            self.chevron(more, cy, 3.6, look.text);
        }
    }
}

fn track_in(sliders: &[SliderRects], row: D2D_RECT_F) -> D2D_RECT_F {
    sliders
        .iter()
        .find(|s| s.row == row)
        .map_or(row, |s| s.track)
}

fn toggle_state(id: &str, on: bool, input: &UnifiedRenderInput) -> String {
    let named = match id {
        "wifi" if on => input
            .wifi
            .networks
            .iter()
            .find(|n| n.connected)
            .map(|n| n.ssid.clone()),
        "bluetooth" if on => input
            .bt
            .devices
            .iter()
            .find(|d| d.connected)
            .map(|d| d.name.clone()),
        "focus" if on => Some("Do Not Disturb".into()),
        "snip" => Some("Capture".into()),
        "project" => Some("Displays".into()),
        _ => None,
    };
    named.unwrap_or_else(|| if on { "On" } else { "Off" }.into())
}

pub unsafe fn draw_tiles(
    rt: &ID2D1RenderTarget,
    d2d: &D2DContext,
    config: &Config,
    layout: &UnifiedLayout,
    input: &UnifiedRenderInput,
    cover: Option<&ID2D1Bitmap>,
) {
    let hex = |c: &str| ColorRgba::from_hex(c);
    let colors = &config.appearance;
    let look = Look {
        surface: hex(&colors.surface_color),
        border: hex(&colors.border_color),
        accent: hex(&colors.accent_color),
        hover: hex(&colors.hover_pill_color),
        text: hex(&colors.text_color),
        muted: hex(&colors.muted_text_color),
    };
    let Ok(brush) = rt.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None) else {
        return;
    };
    let p = Painter {
        rt,
        d2d,
        brush,
        look,
    };
    let look = &p.look;

    if let Some(r) = layout.controls_rect {
        p.card(r);
    }

    let panel = layout
        .cells
        .iter()
        .find(|(id, _)| *id == WidgetId::Controls)
        .map(|(_, r)| *r);
    let in_panel = |r: &D2D_RECT_F| {
        panel.is_some_and(|p| {
            r.left >= p.left && r.right <= p.right && r.top >= p.top && r.bottom <= p.bottom
        })
    };

    for &(widget, r) in &layout.cells {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let (_, cy) = middle(&r);
        match widget {
            WidgetId::Controls => {
                p.card(r);
                let first = layout
                    .cells
                    .iter()
                    .filter(|(id, part)| *id != widget && in_panel(part))
                    .map(|(_, part)| part.top)
                    .fold(f32::MAX, f32::min);
                if first < r.bottom && first - r.top > 30.0 {
                    p.text(
                        "Control Panel",
                        &d2d.tile_label_format,
                        D2D_RECT_F {
                            left: r.left + 12.0,
                            top: r.top + 8.0,
                            right: r.right - 12.0,
                            bottom: r.top + 28.0,
                        },
                        look.text,
                    );
                }
            }
            WidgetId::Volume => {
                let muted = input.audio.muted;
                let level = if muted { 0.0 } else { input.audio.volume };
                p.slider(
                    r,
                    Slider {
                        glyph: if muted { "muted" } else { "volume" },
                        level: Some(level),
                        label: if muted {
                            "Mute".into()
                        } else {
                            format!("{}%", (level * 100.0).round() as u32)
                        },
                        track: track_in(&layout.volumes, r),
                        flat: in_panel(&r),
                        outputs: true,
                    },
                );
            }
            WidgetId::Brightness => {
                let percent = input.brightness.average_percent();
                let known = !input.brightness.monitors.is_empty();
                p.slider(
                    r,
                    Slider {
                        glyph: "brightness",
                        level: known.then_some(percent as f32 / 100.0),
                        label: if known {
                            format!("{percent}%")
                        } else if input.brightness.loading {
                            "…".into()
                        } else {
                            "—".into()
                        },
                        track: track_in(&layout.brights, r),
                        flat: in_panel(&r),
                        outputs: false,
                    },
                );
            }
            WidgetId::Wifi
            | WidgetId::Bluetooth
            | WidgetId::Focus
            | WidgetId::NightLight
            | WidgetId::Snip
            | WidgetId::Project => {
                let id = widget.toggle_id().unwrap_or_default();
                let pending = input.pending_tiles.get(id).copied();
                let on = tile_is_active(id, input.status);
                let lit = on || pending.is_some();
                let pressed = input
                    .pressed_tile
                    .filter(|(tile, _)| *tile == id)
                    .map(|(_, t)| (1.0 - t / 0.16).clamp(0.0, 1.0));
                let inset = pressed.unwrap_or(0.0) * 1.4;
                let chevron = layout
                    .tiles
                    .iter()
                    .find(|t| t.id == id && t.rect == r)
                    .and_then(|t| t.chevron_rect);
                let r = D2D_RECT_F {
                    left: r.left + inset,
                    top: r.top + inset,
                    right: r.right - inset,
                    bottom: r.bottom - inset,
                };
                let back = if pressed.is_some() {
                    fade(look.accent, 0.36)
                } else if lit {
                    fade(look.accent, 0.22)
                } else if input.hover_tile == Some(id) {
                    look.hover
                } else {
                    look.surface
                };
                p.fill(r, TILE_RADIUS, back);
                if lit {
                    p.outline(r, TILE_RADIUS, look.accent, 1.0);
                }
                let ink = if lit { look.accent } else { look.text };
                let name = crate::control_center::built_in_tile_label(id);
                let wide = w > 100.0;
                if wide {
                    let words = D2D_RECT_F {
                        left: r.left + 12.0,
                        right: chevron.map_or(r.right - 20.0, |c| c.left - 3.0),
                        ..r
                    };
                    let state = if pending.is_some() {
                        "Switching…".to_string()
                    } else {
                        toggle_state(id, on, input)
                    };
                    let words = if h > 100.0 {
                        p.glyph(id, r.left + 27.0, r.top + 28.0, 26.0, ink);
                        D2D_RECT_F {
                            top: r.bottom - 50.0,
                            ..words
                        }
                    } else {
                        words
                    };
                    p.two_lines(
                        words,
                        name,
                        &state,
                        if lit { look.accent } else { look.muted },
                    );
                } else {
                    p.stacked(r, id, if id == "snip" { "Snip" } else { name }, ink);
                }
                let badge = (
                    r.right - 11.0,
                    if wide && h < 100.0 { cy } else { r.top + 11.0 },
                );
                if let Some(c) = chevron {
                    let (mx, my) = middle(&c);
                    if wide {
                        p.line(
                            (c.left, r.top + 12.0),
                            (c.left, r.bottom - 12.0),
                            0.9,
                            look.border,
                        );
                        p.chevron(mx, my, 3.6, ink);
                    } else {
                        p.chevron(mx + 1.0, my, 2.8, ink);
                    }
                } else if let Some(elapsed) = pending {
                    for k in 0..3 {
                        let k = k as f32;
                        let a = elapsed * 7.5 + k * 0.75;
                        p.dot(
                            badge.0 - 2.0 + a.cos() * 4.4,
                            badge.1 + a.sin() * 4.4,
                            1.35 - k * 0.25,
                            look.accent,
                        );
                    }
                } else if on {
                    p.dot(badge.0, badge.1, 3.0, look.accent);
                }
            }
            WidgetId::Clock => {
                p.card(r);
                let now = Local::now();
                let time = now.format("%I:%M").to_string();
                let (tall, wide) = (h > 100.0, w >= 160.0);
                let lift = match (tall, wide) {
                    (true, _) => 30.0,
                    (false, true) => 18.0,
                    _ => 0.0,
                };
                p.text(
                    time.trim_start_matches('0'),
                    &d2d.tile_time_format,
                    D2D_RECT_F {
                        bottom: r.bottom - lift,
                        ..r
                    },
                    look.text,
                );
                if lift > 0.0 {
                    let date = if wide { "%A %-d %B" } else { "%a %-d %b" };
                    p.text(
                        &now.format(date).to_string(),
                        &d2d.app_label_format,
                        D2D_RECT_F {
                            top: cy + 6.0,
                            bottom: cy + 26.0,
                            ..r
                        },
                        look.muted,
                    );
                }
            }
            WidgetId::Media => {
                p.card(r);
                let parts = media_tile_parts(r);
                if let Some(c) = parts.cover {
                    if let Some(bmp) = cover {
                        draw_rounded_bitmap_cover(rt, &d2d.factory, bmp, c, CHIP_RADIUS);
                    } else {
                        p.fill(c, CHIP_RADIUS, look.surface);
                        let (mx, my) = middle(&c);
                        p.glyph("music", mx, my, 18.0, look.muted);
                    }
                }
                if let Some(t) = parts.text {
                    let title = if input.media.title.is_empty() {
                        "Not Playing"
                    } else {
                        input.media.title.as_str()
                    };
                    let artist = if input.media.artist.is_empty() {
                        &input.media.source_app
                    } else {
                        &input.media.artist
                    };
                    p.two_lines(t, title, artist, look.muted);
                }
                if let Some(s) = parts.seek {
                    let level = input.media.progress_fraction().clamp(0.0, 1.0);
                    p.bar(s.left, s.right, middle(&s).1, 2.0, level);
                }
                for (rect, action) in [
                    (layout.media_prev_rect, MediaAction::Prev),
                    (layout.media_play_rect, MediaAction::PlayPause),
                    (layout.media_next_rect, MediaAction::Next),
                ] {
                    let Some(b) = rect else {
                        continue;
                    };
                    let playing = action == MediaAction::PlayPause && input.media.is_playing;
                    let back = if playing {
                        fade(look.accent, 0.22)
                    } else if input.hover_media_btn == Some(action) {
                        look.hover
                    } else {
                        look.surface
                    };
                    p.fill(b, CHIP_RADIUS, back);
                    if playing {
                        p.outline(b, CHIP_RADIUS, look.accent, 1.0);
                    }
                    let (bx, by) = middle(&b);
                    let ink = p.ink(if playing { look.accent } else { look.text });
                    match action {
                        MediaAction::Prev => draw_prev_icon(rt, &d2d.factory, bx, by, ink),
                        MediaAction::Next => draw_next_icon(rt, &d2d.factory, bx, by, ink),
                        _ if playing => draw_pause_icon(rt, bx, by, ink),
                        _ => draw_play_icon(rt, &d2d.factory, bx, by, ink),
                    }
                }
            }
            WidgetId::Usage if !usage_has_room(&r) => {
                p.card(r);
                let count = input.usage.len().clamp(1, 3);
                let step = (h - 16.0) / count as f32;
                for (i, tool) in input.usage.iter().take(count).enumerate() {
                    let y = r.top + 8.0 + step * (i as f32 + 0.5);
                    p.text(
                        &tool.label,
                        &d2d.popover_sub_format,
                        D2D_RECT_F {
                            left: r.left + 12.0,
                            top: y - 8.0,
                            right: r.left + 60.0,
                            bottom: y + 8.0,
                        },
                        look.text,
                    );
                    let level = tool.pct_5h as f32 / 100.0;
                    p.bar(r.left + 64.0, r.right - 12.0, y, 2.6, level);
                }
            }
            WidgetId::Apps
            | WidgetId::Calendar
            | WidgetId::Notifications
            | WidgetId::Usage
            | WidgetId::Tray => p.card(r),
            WidgetId::Search | WidgetId::Power => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_buttons_sit_in_the_middle_of_their_space() {
        for w in 120..600 {
            for h in [56.0, 63.0, 100.0, 136.0, 220.0] {
                let r = D2D_RECT_F {
                    left: 7.0,
                    top: 3.0,
                    right: 7.0 + w as f32,
                    bottom: 3.0 + h,
                };
                let p = media_tile_parts(r);
                assert!(p.buttons.left >= r.left && p.buttons.right <= r.right);
                if let Some(c) = p.cover.filter(|c| c.bottom > p.buttons.top) {
                    assert!(p.buttons.left >= c.right, "{w}x{h}");
                }
                if p.text.is_none() || h > 110.0 {
                    let start = p.cover.filter(|_| h <= 110.0).map_or(r.left, |c| c.right);
                    let gap = (p.buttons.left - start) - (r.right - p.buttons.right);
                    assert!(gap.abs() < 0.01, "{w}x{h} off by {gap}");
                }
            }
        }
    }
}
