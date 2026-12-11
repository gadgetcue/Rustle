//! How a page feels to scroll, as on a Mac: past either end it gives a little and springs
//! back, and the scrollbar shows while the page moves and then fades away.

use egui::{Ui, vec2};

/// The furthest a page gives past its end, points.
const REACH: f32 = 96.0;
/// The spring back's time constant, seconds.
const SPRING: f32 = 0.09;
/// How much of a push past the end the page takes up while barely stretched.
const GIVE: f32 = 0.42;
/// The scrollbar stays this long after the page last moved, then fades over `FADE`, seconds.
const HOLD: f64 = 0.7;
const FADE: f64 = 0.35;

/// The stretch after a frame of `dt` seconds with `push` points of scrolling the page had
/// no room for. The further it is stretched, the harder it pulls back.
pub(super) fn stretched(stretch: f32, push: f32, dt: f32) -> f32 {
    let eased = stretch * (-dt / SPRING).exp();
    let room = (1.0 - eased.abs() / REACH).max(0.0);
    let next = (eased + push * GIVE * room).clamp(-REACH, REACH);
    if push == 0.0 && next.abs() < 0.4 { 0.0 } else { next }
}

/// The scrollbar's strength `since` seconds after the page last moved.
fn shown(since: f64) -> f32 {
    (1.0 - ((since - HOLD) / FADE)).clamp(0.0, 1.0) as f32
}

/// Show `area` with the give at its ends and the fading scrollbar. `key` is the page's.
pub(super) fn show<R>(ui: &mut Ui, key: egui::Id, area: egui::ScrollArea, bar_hidden: bool, contents: impl FnOnce(&mut Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
    let ctx = ui.ctx().clone();
    let (now, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.05)));
    let stretch_id = key.with("stretch");
    let moved_id = key.with("moved");
    let stretch = ctx.data(|d| d.get_temp::<f32>(stretch_id)).unwrap_or(0.0);
    let (last_offset, moved_at) = ctx.data(|d| d.get_temp::<(f32, f64)>(moved_id)).unwrap_or((0.0, f64::NEG_INFINITY));

    let here = ui.available_rect_before_wrap();
    let mut page = ui.new_child(egui::UiBuilder::new().max_rect(here.translate(vec2(0.0, stretch))));
    page.set_clip_rect(ui.clip_rect());
    if !bar_hidden {
        let flash = shown(now - moved_at);
        let bar = &mut page.spacing_mut().scroll;
        (bar.dormant_handle_opacity, bar.active_handle_opacity) = (0.45 * flash, 0.45 * flash);
        (bar.dormant_background_opacity, bar.active_background_opacity) = (0.0, 0.0);
        if flash > 0.0 {
            super::pace::smooth(&ctx, 33);
        }
    }
    let out = area.show(&mut page, contents);
    ui.advance_cursor_after_rect(here);

    let offset = out.state.clamped_offset().y;
    let moved_at = if (offset - last_offset).abs() > 0.5 { now } else { moved_at };
    // A page too short to scroll gives here; a longer one bounces by itself, and a second
    // give on top of that one shook.
    let short = out.content_size.y <= out.inner_rect.height();
    let push = if short && ui.rect_contains_pointer(here) && crate::theme::motion() > 0.0 { ctx.input(|i| i.smooth_scroll_delta.y) } else { 0.0 };
    let next = stretched(stretch, push, dt);
    if next != 0.0 || stretch != 0.0 {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| {
        d.insert_temp(stretch_id, next);
        d.insert_temp(moved_id, (offset, moved_at));
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_push_past_the_end_gives_less_and_less_and_comes_back() {
        let mut s = 0.0;
        for _ in 0..200 {
            s = stretched(s, 40.0, 1.0 / 60.0);
        }
        assert!(s > 20.0 && s <= REACH, "{s}");
        for _ in 0..90 {
            s = stretched(s, 0.0, 1.0 / 60.0);
        }
        assert_eq!(s, 0.0);
    }

    #[test]
    fn the_scrollbar_holds_then_fades() {
        assert_eq!(shown(0.0), 1.0);
        assert_eq!(shown(HOLD), 1.0);
        assert!(shown(HOLD + FADE / 2.0) > 0.4 && shown(HOLD + FADE / 2.0) < 0.6);
        assert_eq!(shown(HOLD + FADE + 0.01), 0.0);
        assert_eq!(shown(f64::INFINITY), 0.0);
    }
}
