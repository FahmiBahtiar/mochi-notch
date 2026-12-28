use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::features::companion::render::draw_companion_sprite;
use crate::features::companion::state::CompanionAnimator;
use crate::features::widgets::render::{draw_circle_button, draw_icon_button, draw_undo_toast};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    EDGE_STROKE, HAIRLINE, RECESSED_BG, SIGNAL_AMBER, SIGNAL_INK, SURFACE_HI, SURFACE_STEP,
    TEXT_HINT, TEXT_PLACEHOLDER, TEXT_PRIMARY, TEXT_SECONDARY,
};

pub(crate) fn draw_tasks_page(app: &mut NotchApp, ctx: &mut RenderCtx<'_>, rect: RectF) {
    let tx = rect.x + 20.0;
    let ty = rect.y + 2.0;
    let tw = rect.w - 40.0;
    let th = rect.h - 8.0;
    let s = app.lang.strings();

    // Top: Command-First Capture Pill
    let cap_h = 34.0_f32;
    let cap_bg = if app.task_input_focused {
        RECESSED_BG
    } else {
        SURFACE_STEP
    };
    let cap_border = if app.task_input_focused {
        SIGNAL_AMBER
    } else {
        EDGE_STROKE
    };
    let cap_rect = RectF::new(tx, ty, tw, cap_h);
    ctx.surf.fill_rounded_rect(cap_rect, 17.0, cap_bg);
    ctx.surf
        .draw_rounded_rect(cap_rect, 17.0, cap_border, 1.0, None);

    let open_count = app.store.data.tasks.iter().filter(|t| !t.done).count();
    let done_count = app.store.data.tasks.len().saturating_sub(open_count);
    let count_str = format!("{done_count} / {}", app.store.data.tasks.len());
    let count_w = (ctx
        .factories
        .measure_text(
            &count_str,
            80.0,
            TextStyle::measure(FontKind::Num, 11.0).semibold().tabular(),
        )
        .0
        + 16.0)
        .max(48.0);
    let add_x = tx + tw - 29.0;
    let count_x = add_x - 8.0 - count_w;
    let input_w = (count_x - tx - 16.0).max(120.0);

    if ctx.interactive {
        ctx.hits.push(
            RectF::new(tx, ty, count_x - tx, cap_h),
            HoverTarget::TaskInput,
        );
    }
    let input_rect = RectF::new(tx + 14.0, ty, input_w, cap_h);
    if app.task_input.is_empty() {
        ctx.surf.draw_text(
            ctx.factories,
            s.tasks_new_placeholder,
            input_rect,
            TextStyle::new(FontKind::Ui, 12.5, TEXT_PLACEHOLDER)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
    } else {
        ctx.surf.draw_text(
            ctx.factories,
            &app.task_input,
            input_rect,
            TextStyle::new(FontKind::Ui, 12.5, TEXT_PRIMARY)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
    }
    if app.task_input_focused {
        let caret_x = tx
            + 14.0
            + ctx
                .factories
                .measure_text(
                    &app.task_input,
                    input_w,
                    TextStyle::measure(FontKind::Ui, 12.5),
                )
                .0
                .min(input_w - 2.0);
        ctx.surf
            .fill_rect(caret_x, ty + 9.0, 1.5, 16.0, SIGNAL_AMBER);
    }

    let count_rect = RectF::new(count_x, ty + 6.0, count_w, 22.0);
    ctx.surf.fill_rounded_rect(count_rect, 11.0, SURFACE_HI);
    ctx.surf.draw_text(
        ctx.factories,
        &count_str,
        count_rect,
        TextStyle::new(FontKind::Num, 11.0, SIGNAL_AMBER)
            .semibold()
            .align(HAlign::Center, VAlign::Center)
            .tabular(),
    );

    let add_rect = RectF::square(add_x, ty + 5.0, 24.0);
    draw_circle_button(
        ctx.factories,
        ctx.surf,
        add_rect,
        "lucide:plus",
        11.0,
        (SIGNAL_AMBER, SIGNAL_INK),
        (
            app.hover == HoverTarget::TaskAddBtn,
            app.pressed == HoverTarget::TaskAddBtn,
        ),
    );
    if ctx.interactive {
        ctx.hits.push(add_rect, HoverTarget::TaskAddBtn);
    }

    // Body: 2-Column Checklist Stream (Open left, Done right)
    let body_y = ty + cap_h + 10.0;
    let body_h = (th - cap_h - 10.0).max(40.0);

    if app.store.data.tasks.is_empty() {
        let cy = body_y + (body_h - 64.0) / 2.0;
        let mut sleep_anim = CompanionAnimator::default();
        sleep_anim.sleep();
        draw_companion_sprite(
            ctx.factories,
            ctx.surf,
            &sleep_anim,
            tx + (tw - 44.0) / 2.0,
            cy,
            44.0,
        );
        ctx.surf.draw_text(
            ctx.factories,
            s.tasks_empty,
            RectF::new(tx, cy + 46.0, tw, 20.0),
            TextStyle::new(FontKind::Ui, 13.0, TEXT_SECONDARY)
                .align(HAlign::Center, VAlign::Top)
                .ellipsis(),
        );
        return;
    }

    let left_w = (tw * 0.54).max(240.0);
    let div_x = tx + left_w + 12.0;
    let right_x = div_x + 14.0;
    let right_w = (tx + tw - right_x).max(160.0);
    ctx.surf
        .fill_rect(div_x, body_y + 4.0, 1.0, (body_h - 8.0).max(20.0), HAIRLINE);

    let open_indices: Vec<usize> = app
        .store
        .data
        .tasks
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.done)
        .map(|(i, _)| i)
        .collect();
    let done_indices: Vec<usize> = app
        .store
        .data
        .tasks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.done)
        .map(|(i, _)| i)
        .collect();

    if ctx.interactive {
        ctx.hits.scroll_rect = Some(RectF::new(tx, body_y, tw, body_h));
    }
    let row_h = 30.0_f32;
    let max_rows = open_indices.len().max(done_indices.len());
    let total_h = (max_rows as f32) * row_h;
    let max_scroll = (total_h - body_h).max(0.0) as f64;
    app.tasks_scroll = app.tasks_scroll.clamp(0.0, max_scroll);
    let scroll = app.tasks_scroll as f32;

    ctx.surf.push_clip(tx, body_y, tw, body_h);
    for (pos, &i) in open_indices.iter().enumerate() {
        let task = &app.store.data.tasks[i];
        let ry = body_y - scroll + (pos as f32) * row_h;
        if ry + row_h < body_y || ry > body_y + body_h {
            continue;
        }
        let toggle_rect = RectF::square(tx, ry + 2.0, 26.0);
        draw_icon_button(
            ctx.factories,
            ctx.surf,
            toggle_rect,
            "lucide:circle",
            13.0,
            if app.hover == HoverTarget::TaskToggle(i) {
                SIGNAL_AMBER
            } else {
                TEXT_HINT
            },
            (
                app.hover == HoverTarget::TaskToggle(i),
                app.pressed == HoverTarget::TaskToggle(i),
            ),
        );
        if ctx.interactive {
            ctx.hits.push(toggle_rect, HoverTarget::TaskToggle(i));
        }
        let rem_x = tx + left_w - 24.0;
        let rem_rect = RectF::square(rem_x, ry + 3.0, 24.0);
        draw_icon_button(
            ctx.factories,
            ctx.surf,
            rem_rect,
            "lucide:x",
            9.5,
            TEXT_HINT,
            (
                app.hover == HoverTarget::TaskRemove(i),
                app.pressed == HoverTarget::TaskRemove(i),
            ),
        );
        if ctx.interactive {
            ctx.hits.push(rem_rect, HoverTarget::TaskRemove(i));
        }
        let mut chip_w = 0.0;
        if task.due.is_some() {
            let due_txt = app.format_task_due(task);
            if !due_txt.is_empty() {
                let dw = ctx
                    .factories
                    .measure_text(
                        &due_txt,
                        110.0,
                        TextStyle::measure(FontKind::Num, 10.5).tabular(),
                    )
                    .0;
                let cw = dw + 14.0;
                let cx = rem_x - 4.0 - cw;
                let cy = ry + 6.0;
                let chip_rect = RectF::new(cx, cy, cw, 18.0);
                ctx.surf.fill_rounded_rect(chip_rect, 9.0, SURFACE_STEP);
                ctx.surf.draw_text(
                    ctx.factories,
                    &due_txt,
                    chip_rect,
                    TextStyle::new(FontKind::Num, 10.5, SIGNAL_AMBER)
                        .align(HAlign::Center, VAlign::Center)
                        .tabular(),
                );
                chip_w = cw + 6.0;
            }
        }
        let lbl_w = (rem_x - chip_w - (tx + 32.0) - 6.0).max(20.0);
        ctx.surf.draw_text(
            ctx.factories,
            &task.text,
            RectF::new(tx + 32.0, ry, lbl_w, row_h),
            TextStyle::new(FontKind::Ui, 12.5, TEXT_PRIMARY)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
    }

    for (pos, &i) in done_indices.iter().enumerate() {
        let task = &app.store.data.tasks[i];
        let ry = body_y - scroll + (pos as f32) * row_h;
        if ry + row_h < body_y || ry > body_y + body_h {
            continue;
        }
        let toggle_rect = RectF::square(right_x, ry + 2.0, 26.0);
        draw_icon_button(
            ctx.factories,
            ctx.surf,
            toggle_rect,
            "lucide:circle-check",
            13.0,
            SIGNAL_AMBER,
            (
                app.hover == HoverTarget::TaskToggle(i),
                app.pressed == HoverTarget::TaskToggle(i),
            ),
        );
        if ctx.interactive {
            ctx.hits.push(toggle_rect, HoverTarget::TaskToggle(i));
        }
        let rem_x = right_x + right_w - 24.0;
        let rem_rect = RectF::square(rem_x, ry + 3.0, 24.0);
        draw_icon_button(
            ctx.factories,
            ctx.surf,
            rem_rect,
            "lucide:x",
            9.5,
            TEXT_HINT,
            (
                app.hover == HoverTarget::TaskRemove(i),
                app.pressed == HoverTarget::TaskRemove(i),
            ),
        );
        if ctx.interactive {
            ctx.hits.push(rem_rect, HoverTarget::TaskRemove(i));
        }
        let lbl_w = (rem_x - (right_x + 32.0) - 6.0).max(20.0);
        ctx.surf.draw_text(
            ctx.factories,
            &task.text,
            RectF::new(right_x + 32.0, ry, lbl_w, row_h),
            TextStyle::new(FontKind::Ui, 12.0, TEXT_HINT)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis()
                .strikethrough(),
        );
    }
    ctx.surf.pop_clip();

    if let Some(ref undo) = app.undo {
        draw_undo_toast(
            app,
            ctx,
            RectF::new(tx, body_y + body_h - 34.0, tw, 32.0),
            &undo.message,
        );
    }
}
