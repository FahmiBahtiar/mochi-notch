use chrono::{Local, Timelike};
use windows_numerics::{Matrix3x2, Vector2};

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::features::companion::render::draw_companion_sprite;
use crate::features::widgets::render::{
    draw_circle_button, draw_icon_button, rounded_rect_geom, weather_lucide_name,
};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    EDGE_STROKE, GROUND, HAIRLINE, LYRIC_DIM, OVERLAY_BUTTON_FILL, RECESSED_BG, SIGNAL_AMBER,
    SIGNAL_INK, SURFACE_HI, SURFACE_STEP, TEXT_HINT, TEXT_PRIMARY, TEXT_SECONDARY,
};

const WAVE_HEIGHTS: [f32; 22] = [
    0.35, 0.65, 0.90, 0.50, 0.80, 1.00, 0.60, 0.45, 0.85, 0.70, 0.55, 0.95, 0.75, 0.40, 0.85, 0.65,
    0.50, 0.90, 0.70, 0.45, 0.60, 0.35,
];

pub(crate) fn draw_media_page(app: &mut NotchApp, ctx: &mut RenderCtx<'_>, rect: RectF) {
    let RectF {
        x: px,
        y: py,
        w: pw,
        h: ph,
    } = rect;
    if let Some(ref media) = app.media_state {
        let has_lyrics = app.lyrics.is_some();
        let mx = px + 20.0;
        let mw = if has_lyrics {
            446.0_f32.min(pw - 40.0)
        } else {
            pw - 40.0
        };

        // Left: Circular Vinyl Disc (124x124)
        let disc_sz = 124.0_f32;
        let art_x = mx;
        let art_y = py + (ph - disc_sz) * 0.5;
        let disc_cx = art_x + disc_sz * 0.5;
        let disc_cy = art_y + disc_sz * 0.5;
        ctx.surf
            .fill_ellipse(disc_cx, disc_cy, disc_sz * 0.5, disc_sz * 0.5, RECESSED_BG);
        ctx.surf.draw_ellipse(
            disc_cx,
            disc_cy,
            disc_sz * 0.5 - 0.5,
            disc_sz * 0.5 - 0.5,
            EDGE_STROKE,
            1.0,
        );
        ctx.surf
            .draw_ellipse(disc_cx, disc_cy, 48.0, 48.0, HAIRLINE, 1.0);
        ctx.surf
            .draw_ellipse(disc_cx, disc_cy, 34.0, 34.0, HAIRLINE, 1.0);

        if let Some(ref frame) = app.artwork_frame
            && let Some(bmp) = ctx.surf.get_or_upload_image(app.artwork_id, frame)
            && let Some(rgeom) = rounded_rect_geom(
                ctx.factories,
                disc_cx - 28.0,
                disc_cy - 28.0,
                56.0,
                56.0,
                28.0,
            )
        {
            ctx.surf.push_layer(
                RectF::square(disc_cx - 28.0, disc_cy - 28.0, 56.0),
                1.0,
                Some(&rgeom),
                None,
            );
            ctx.surf
                .draw_bitmap(&bmp, disc_cx - 28.0, disc_cy - 28.0, 56.0, 56.0, 1.0);
            ctx.surf.pop_layer();
            ctx.surf
                .draw_ellipse(disc_cx, disc_cy, 28.0, 28.0, SIGNAL_AMBER, 1.5);
            ctx.surf.fill_ellipse(disc_cx, disc_cy, 5.0, 5.0, GROUND);
        } else {
            ctx.surf
                .fill_ellipse(disc_cx, disc_cy, 17.0, 17.0, SURFACE_HI);
            ctx.surf
                .draw_ellipse(disc_cx, disc_cy, 17.0, 17.0, SIGNAL_AMBER, 2.0);
            ctx.surf.draw_svg_icon(
                ctx.factories,
                "lucide:disc-3",
                (disc_cx - 8.0, disc_cy - 8.0),
                16.0,
                SIGNAL_AMBER,
                1.6,
            );
        }

        let over_art = RectF::square(art_x, art_y, disc_sz)
            .contains(app.cursor_dip.0 as f32, app.cursor_dip.1 as f32);
        if over_art && ctx.interactive {
            let mut bx = art_x + disc_sz - 26.0;
            let by = art_y + 2.0;
            if !media.source_app.is_empty() {
                let rem_rect = RectF::square(bx, by, 24.0);
                draw_circle_button(
                    ctx.factories,
                    ctx.surf,
                    rem_rect,
                    "lucide:x",
                    10.0,
                    (OVERLAY_BUTTON_FILL, TEXT_PRIMARY),
                    (
                        app.hover == HoverTarget::RemovePlayerBtn,
                        app.pressed == HoverTarget::RemovePlayerBtn,
                    ),
                );
                ctx.hits.push(rem_rect, HoverTarget::RemovePlayerBtn);
                bx -= 28.0;
            }
            if app.next_source.is_some() {
                let sw_rect = RectF::square(bx, by, 24.0);
                draw_circle_button(
                    ctx.factories,
                    ctx.surf,
                    sw_rect,
                    "lucide:arrow-left-right",
                    10.5,
                    (OVERLAY_BUTTON_FILL, TEXT_PRIMARY),
                    (
                        app.hover == HoverTarget::SwitchPlayerBtn,
                        app.pressed == HoverTarget::SwitchPlayerBtn,
                    ),
                );
                ctx.hits.push(sw_rect, HoverTarget::SwitchPlayerBtn);
            }
        }

        // Middle: Title + Source Pill + Waveform Scrub + Pill Transport Capsule
        let rx = art_x + disc_sz + 18.0;
        let rw = (mw - disc_sz - 18.0).max(140.0);
        let ry = py + (ph - 132.0) * 0.5;

        let src_w = if !media.source_app.is_empty() {
            let sw = ctx
                .factories
                .measure_text(
                    &media.source_app,
                    84.0,
                    TextStyle::measure(FontKind::Ui, 10.5),
                )
                .0
                .min(84.0);
            (22.0 + sw + 10.0).min(116.0)
        } else {
            0.0
        };
        let title_w = if src_w > 0.0 {
            (rw - src_w - 8.0).max(60.0)
        } else {
            rw
        };
        ctx.surf.push_clip(rx, ry, title_w, 24.0);
        ctx.surf.draw_text(
            ctx.factories,
            &media.title,
            RectF::new(rx - app.title_marquee_offset as f32, ry, title_w, 24.0),
            TextStyle::new(FontKind::Display, 17.0, TEXT_PRIMARY)
                .semibold()
                .align(HAlign::Left, VAlign::Top)
                .ellipsis(),
        );
        ctx.surf.pop_clip();
        if src_w > 0.0 {
            let sx = rx + rw - src_w;
            ctx.surf
                .fill_rounded_rect(RectF::new(sx, ry + 1.0, src_w, 22.0), 11.0, SURFACE_HI);
            ctx.surf.draw_svg_icon(
                ctx.factories,
                "lucide:headphones",
                (sx + 7.0, ry + 6.0),
                11.0,
                SIGNAL_AMBER,
                1.6,
            );
            ctx.surf.draw_text(
                ctx.factories,
                &media.source_app,
                RectF::new(sx + 21.0, ry + 1.0, (src_w - 28.0).max(10.0), 22.0),
                TextStyle::new(FontKind::Ui, 10.5, TEXT_SECONDARY)
                    .align(HAlign::Left, VAlign::Center)
                    .ellipsis(),
            );
        }
        if !media.artist.is_empty() {
            ctx.surf.draw_text(
                ctx.factories,
                &media.artist,
                RectF::new(rx, ry + 23.0, rw, 18.0),
                TextStyle::new(FontKind::Ui, 12.5, TEXT_SECONDARY)
                    .align(HAlign::Left, VAlign::Top)
                    .ellipsis(),
            );
        }

        // Waveform Scrub Bars
        let wave_y = ry + 48.0;
        let wave_h = 24.0_f32;
        if media.duration_secs > 0.0 {
            let pos = if app.seeking {
                app.seek_fraction * media.duration_secs
            } else {
                media.current_position_secs()
            };
            let frac = (pos / media.duration_secs).clamp(0.0, 1.0) as f32;
            let track_rect = RectF::new(rx, wave_y, rw, wave_h);
            let n_bars = WAVE_HEIGHTS.len();
            let gap = 3.0_f32;
            let bar_w = ((rw - gap * ((n_bars - 1) as f32)) / (n_bars as f32)).max(2.0);
            let active_track = app.seeking || app.hover == HoverTarget::ProgressTrack;
            for (i, &amp) in WAVE_HEIGHTS.iter().enumerate() {
                let bx = rx + (i as f32) * (bar_w + gap);
                let bar_frac = (i as f32 + 0.5) / (n_bars as f32);
                let played = bar_frac <= frac;
                let bh = (wave_h * amp).max(4.0);
                let by = wave_y + (wave_h - bh) * 0.5;
                let col = if played {
                    SIGNAL_AMBER
                } else if active_track {
                    TEXT_HINT
                } else {
                    SURFACE_HI
                };
                ctx.surf
                    .fill_rounded_rect(RectF::new(bx, by, bar_w, bh), bar_w * 0.5, col);
            }
            if ctx.interactive {
                ctx.hits.progress_rect = Some(track_rect);
                ctx.hits.push(track_rect, HoverTarget::ProgressTrack);
            }
            let time_y = wave_y + wave_h + 3.0;
            ctx.surf.draw_text(
                ctx.factories,
                &format_media_time(pos),
                RectF::new(rx, time_y, 48.0, 14.0),
                TextStyle::new(FontKind::Num, 11.0, TEXT_HINT)
                    .align(HAlign::Left, VAlign::Center)
                    .tabular(),
            );
            ctx.surf.draw_text(
                ctx.factories,
                &format_media_time(media.duration_secs),
                RectF::new(rx + rw - 48.0, time_y, 48.0, 14.0),
                TextStyle::new(FontKind::Num, 11.0, TEXT_HINT)
                    .align(HAlign::Right, VAlign::Center)
                    .tabular(),
            );
        }

        // Pill Transport Capsule
        let ctrl_y = ry + 94.0;
        let cap_w = 108.0_f32;
        let cap_h = 38.0_f32;
        let cap_rect = RectF::new(rx, ctrl_y, cap_w, cap_h);
        ctx.surf.fill_rounded_rect(cap_rect, 19.0, SURFACE_STEP);
        ctx.surf
            .draw_rounded_rect(cap_rect, 19.0, HAIRLINE, 1.0, None);
        let prev_rect = RectF::square(rx + 5.0, ctrl_y + 5.0, 28.0);
        let play_rect = RectF::square(rx + 38.0, ctrl_y + 3.0, 32.0);
        let next_rect = RectF::square(rx + 75.0, ctrl_y + 5.0, 28.0);
        draw_icon_button(
            ctx.factories,
            ctx.surf,
            prev_rect,
            "lucide:skip-back",
            13.0,
            TEXT_PRIMARY,
            (
                app.hover == HoverTarget::PrevBtn,
                app.pressed == HoverTarget::PrevBtn,
            ),
        );
        let play_icon = if media.is_playing {
            "lucide:pause"
        } else {
            "lucide:play"
        };
        let play_bg = if app.pressed == HoverTarget::PlayPauseBtn {
            SIGNAL_AMBER.with_alpha(0.82)
        } else {
            SIGNAL_AMBER
        };
        draw_circle_button(
            ctx.factories,
            ctx.surf,
            play_rect,
            play_icon,
            13.0,
            (play_bg, SIGNAL_INK),
            (app.hover == HoverTarget::PlayPauseBtn, false),
        );
        draw_icon_button(
            ctx.factories,
            ctx.surf,
            next_rect,
            "lucide:skip-forward",
            13.0,
            TEXT_PRIMARY,
            (
                app.hover == HoverTarget::NextBtn,
                app.pressed == HoverTarget::NextBtn,
            ),
        );
        if ctx.interactive {
            ctx.hits.push(prev_rect, HoverTarget::PrevBtn);
            ctx.hits.push(play_rect, HoverTarget::PlayPauseBtn);
            ctx.hits.push(next_rect, HoverTarget::NextBtn);
        }

        if has_lyrics {
            ctx.surf.draw_text(
                ctx.factories,
                "Synced lyrics",
                RectF::new(
                    rx + cap_w + 12.0,
                    ctrl_y,
                    (rw - cap_w - 12.0).max(40.0),
                    cap_h,
                ),
                TextStyle::new(FontKind::Ui, 11.5, TEXT_HINT)
                    .align(HAlign::Right, VAlign::Center)
                    .ellipsis(),
            );
        }

        if let Some(ref lyrics) = app.lyrics {
            let div_x = mx + mw + 16.0;
            let div_y = py + 8.0;
            let div_h = (ph - 16.0).max(20.0);
            ctx.surf.fill_rect(div_x, div_y, 1.0, div_h, HAIRLINE);
            let lx = div_x + 17.0;
            let ly = div_y;
            let lw = (px + pw - 20.0 - lx).max(80.0);
            let lh = div_h;

            let hkey = (app.lyrics_track.clone(), lw.to_bits());
            if app.lyric_heights_key != hkey || app.lyric_line_heights.len() != lyrics.lines.len() {
                app.lyric_line_heights.clear();
                app.lyric_line_heights.reserve(lyrics.lines.len());
                let mut y_acc = 0.0_f32;
                let lyric_measure = TextStyle::measure(FontKind::Ui, 13.5).semibold().wrap();
                for line in &lyrics.lines {
                    let txt = if line.text.trim().is_empty() {
                        "♪"
                    } else {
                        &line.text
                    };
                    let (_, th) = ctx.factories.measure_text(txt, lw - 10.0, lyric_measure);
                    let row_h = th + 6.0;
                    app.lyric_line_heights.push((y_acc, row_h));
                    y_acc += row_h;
                }
                app.lyric_heights_key = hkey;
            }
            let active_idx = app.lyric_index.max(0) as usize;
            let target_center = app
                .lyric_line_heights
                .get(active_idx)
                .map_or(0.0, |&(oy, rh)| oy + rh / 2.0);
            let desired_scroll = f64::from(lh / 2.0 - target_center);
            if (desired_scroll - app.lyric_scroll_to).abs() > 0.5 {
                app.lyric_scroll_from = app.lyric_scroll_y;
                app.lyric_scroll_to = desired_scroll;
                if app.reduce_motion || app.shots_dir.is_some() {
                    app.lyric_scroll_y = desired_scroll;
                    app.lyric_scroll_t = 1.0;
                } else {
                    app.lyric_scroll_t = 0.0;
                }
            }

            let mask = ctx.surf.create_linear_mask(
                lx,
                ly,
                lx,
                ly + lh,
                &[(0.0, 0.0), (0.28, 1.0), (0.72, 1.0), (1.0, 0.0)],
            );
            ctx.surf.push_clip(lx, ly, lw, lh);
            ctx.surf
                .push_layer(RectF::new(lx, ly, lw, lh), 1.0, None, mask.as_ref());
            let scroll_y = app.lyric_scroll_y as f32;
            for (i, line) in lyrics.lines.iter().enumerate() {
                let (oy, row_h) = app.lyric_line_heights[i];
                let draw_y = ly + scroll_y + oy;
                if draw_y + row_h < ly || draw_y > ly + lh {
                    continue;
                }
                let (bright, scale) = app.lyric_line_anim.get(i).copied().unwrap_or((0.0, 1.0));
                let col = LYRIC_DIM.lerp(TEXT_PRIMARY, bright as f32);
                let txt = if line.text.trim().is_empty() {
                    "♪"
                } else {
                    &line.text
                };
                if (scale - 1.0).abs() > 0.001 {
                    ctx.surf.set_transform(Matrix3x2::scale_around(
                        scale as f32,
                        scale as f32,
                        Vector2::new(lx, draw_y + row_h / 2.0),
                    ));
                }
                ctx.surf.draw_text(
                    ctx.factories,
                    txt,
                    RectF::new(lx, draw_y + 3.0, lw - 10.0, row_h - 6.0),
                    TextStyle::new(FontKind::Ui, 13.5, col)
                        .semibold()
                        .align(HAlign::Left, VAlign::Top)
                        .wrap(),
                );
                ctx.surf.set_transform(Matrix3x2::identity());
                if ctx.interactive && draw_y >= ly && draw_y + row_h <= ly + lh {
                    ctx.hits
                        .push(RectF::new(lx, draw_y, lw, row_h), HoverTarget::LyricLine(i));
                }
            }
            ctx.surf.pop_layer();
            ctx.surf.pop_clip();
        }
    } else {
        let now = Local::now();
        let time_s = format!("{:02}:{:02}", now.hour(), now.minute());
        let tw = ctx
            .factories
            .measure_text(
                &time_s,
                200.0,
                TextStyle::measure(FontKind::Num, 38.0).semibold().tabular(),
            )
            .0;
        let companion_s = 56.0;
        let row_w = tw + 16.0 + companion_s;
        let has_weather = app.weather_report.is_some();
        let block_h = if has_weather { 98.0 } else { 72.0 };
        let by = py + (ph - block_h) / 2.0;
        let rx = px + (pw - row_w) / 2.0;
        ctx.surf.draw_text(
            ctx.factories,
            &time_s,
            RectF::new(rx, by, tw + 4.0, 48.0),
            TextStyle::new(FontKind::Num, 38.0, TEXT_PRIMARY)
                .semibold()
                .align(HAlign::Left, VAlign::Center)
                .tabular(),
        );
        draw_companion_sprite(
            ctx.factories,
            ctx.surf,
            &app.idle_companion,
            rx + tw + 16.0,
            by + (48.0 - companion_s) * 0.5,
            companion_s,
        );
        ctx.surf.draw_text(
            ctx.factories,
            app.lang.strings().media_nothing_playing,
            RectF::new(px + 24.0, by + 50.0, pw - 48.0, 20.0),
            TextStyle::new(FontKind::Ui, 13.0, TEXT_SECONDARY)
                .align(HAlign::Center, VAlign::Top)
                .ellipsis(),
        );
        if let Some(ref rep) = app.weather_report {
            let mut line = format!("{} · {}", rep.temperature_text, rep.description);
            if let (Some(hi), Some(lo)) = (rep.high, rep.low) {
                line.push_str(&format!(" · {:.0}° / {:.0}°", hi.round(), lo.round()));
            }
            let lw = ctx
                .factories
                .measure_text(&line, pw - 80.0, TextStyle::measure(FontKind::Ui, 12.0))
                .0;
            let wx = px + (pw - (14.0 + 8.0 + lw)) / 2.0;
            let wy = by + 76.0;
            let w_icon = weather_lucide_name(&rep.icon, rep.is_day);
            ctx.surf.draw_svg_icon(
                ctx.factories,
                w_icon,
                (wx, wy + 2.0),
                14.0,
                SIGNAL_AMBER,
                1.6,
            );
            ctx.surf.draw_text(
                ctx.factories,
                &line,
                RectF::new(wx + 22.0, wy, lw + 4.0, 18.0),
                TextStyle::new(FontKind::Ui, 12.0, TEXT_SECONDARY)
                    .align(HAlign::Left, VAlign::Center)
                    .ellipsis(),
            );
        }
    }
}

fn format_media_time(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}
