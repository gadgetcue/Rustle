//! The first-run welcome: a few calm steps in front of the app, each drifting in.

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

use super::{App, widgets};
use crate::theme::{self, Appearance, icon};

const STEPS: usize = 4;
/// How long one piece takes to arrive, and how far apart the pieces of a step start.
const ARRIVE: f64 = 0.55;
const STAGGER: f64 = 0.09;

pub struct Onboarding {
    step: usize,
    /// When the step came up (egui time); below zero until its first frame.
    since: f64,
}

impl Onboarding {
    /// Shown until finished once. Dev hook: `YTM_ONBOARD=<step>` opens it there,
    /// `YTM_ONBOARD=off` never does.
    pub fn at_launch(done: bool) -> Option<Self> {
        match std::env::var("YTM_ONBOARD").ok().as_deref() {
            Some("off") => None,
            Some(n) => Some(Self { step: n.parse().unwrap_or(0).min(STEPS - 1), since: -1.0 }),
            None => (!done).then_some(Self { step: 0, since: -1.0 }),
        }
    }
}

/// How far along piece `i` of the step is, eased, 0 to 1.
fn arrive(ui: &Ui, since: f64, i: usize) -> f32 {
    let t = ((ui.input(|n| n.time) - since - i as f64 * STAGGER) / ARRIVE).clamp(0.0, 1.0) as f32;
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
    1.0 - (1.0 - t).powi(4)
}

/// A centred line that fades in while rising.
fn line(ui: &Ui, at: Pos2, t: f32, text: &str, font: egui::FontId, color: Color32, width: f32) -> f32 {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color.gamma_multiply(t), width);
    job.halign = egui::Align::Center;
    let galley = ui.painter().layout_job(job);
    let height = galley.size().y;
    ui.painter().galley(at + vec2(0.0, 18.0 * (1.0 - t)), galley, color);
    height
}

/// The wide accent button at the foot of a step.
fn primary(ui: &mut Ui, rect: Rect, label: &str, accent: Color32) -> bool {
    let resp = widgets::named(ui.interact(rect, ui.scope_id().with("onboard-primary"), Sense::click()), label).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.15);
    let r = rect.shrink(if resp.is_pointer_button_down_on() { 1.5 } else { 0.0 });
    ui.painter().rect_filled(r, r.height() / 2.0, theme::lerp_color(accent, Color32::WHITE, 0.12 * h));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, theme::semibold(15.0), theme::on_fill(accent));
    widgets::focus_ring(ui, &resp, r, r.height() / 2.0);
    resp.clicked()
}

/// A plain text button in the accent colour.
fn link(ui: &mut Ui, center: Pos2, label: &str, accent: Color32) -> bool {
    let rect = Rect::from_center_size(center, vec2(220.0, 28.0));
    let resp = widgets::named(ui.interact(rect, ui.scope_id().with(("onboard-link", label)), Sense::click()), label).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.15);
    ui.painter().text(center, Align2::CENTER_CENTER, label, theme::semibold(13.5), theme::ink(accent).gamma_multiply(0.85 + 0.15 * h));
    resp.clicked()
}

/// One appearance choice: a small drawing of the window in that mode.
fn mode_card(ui: &mut Ui, rect: Rect, mode: Appearance, selected: bool, accent: Color32, t: f32) -> bool {
    let resp = widgets::named(ui.interact(rect, ui.scope_id().with(("onboard-mode", mode.key())), Sense::click()), mode.label()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.15);
    let s = theme::anim_bool(ui.ctx(), resp.id.with("s"), selected, 0.25);
    let r = rect.translate(vec2(0.0, 18.0 * (1.0 - t) - 3.0 * h));
    let mut painter = ui.painter().clone();
    painter.multiply_opacity(t);
    let window = |p: &egui::Painter, r: Rect, dark: bool| {
        let (page, side, bar) = if dark { (Color32::from_gray(28), Color32::from_gray(44), Color32::from_gray(66)) } else { (Color32::from_gray(250), Color32::from_gray(232), Color32::from_gray(205)) };
        p.rect_filled(r, 12.0, page);
        p.rect_filled(Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(r.width() * 0.24, r.height() - 16.0)), 6.0, side);
        for i in 0..3 {
            let x = r.left() + r.width() * 0.34 + i as f32 * r.width() * 0.21;
            p.rect_filled(Rect::from_min_size(pos2(x, r.top() + 16.0), Vec2::splat(r.width() * 0.17)), 5.0, if i == 0 { accent } else { bar });
        }
        p.rect_filled(Rect::from_min_size(pos2(r.left() + r.width() * 0.34, r.bottom() - 22.0), vec2(r.width() * 0.59, 12.0)), 6.0, bar);
    };
    match mode {
        Appearance::Light => window(&painter, r, false),
        Appearance::Dark => window(&painter, r, true),
        Appearance::System => {
            window(&painter, r, false);
            let right = Rect::from_min_max(pos2(r.center().x, r.top()), r.max);
            window(&painter.with_clip_rect(right.intersect(painter.clip_rect())), r, true);
        }
    }
    let ring = theme::lerp_color(theme::glass(0.14 + 0.1 * h), accent, s);
    painter.rect_stroke(r.expand(3.0 * s), 12.0 + 3.0 * s, Stroke::new(1.0 + 1.5 * s, ring), StrokeKind::Outside);
    painter.text(pos2(r.center().x, r.bottom() + 24.0), Align2::CENTER_CENTER, mode.label(), theme::semibold(13.5), theme::text());
    resp.clicked()
}

pub(super) fn show(app: &mut App, ctx: &egui::Context) {
    let Some(state) = app.onboarding.as_mut() else { return };
    let now = ctx.input(|i| i.time);
    if state.since < 0.0 {
        state.since = now;
    }
    let (step, since) = (state.step, state.since);
    let accent = app.accent_color();
    let area = ctx.content_rect();
    let mut next = None;
    let mut sign_in = false;
    egui::Area::new(egui::Id::unique("onboarding")).order(egui::Order::Middle).fixed_pos(area.min).show(ctx, |ui| {
        ui.set_clip_rect(area);
        // It covers the title bar too, so it drags the window and has its own buttons,
        // where macOS puts them.
        if ui.allocate_rect(area, Sense::click_and_drag()).drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        ui.painter().rect_filled(area, 0.0, theme::bg());
        let width = (area.width() - 64.0).min(520.0);
        let top = area.top() + ((area.height() - 520.0) / 2.0).max(8.0);
        let mid = area.center().x;
        // A soft glow in the accent behind the top of the step.
        let glow = arrive(ui, since, 0);
        for i in 0..10 {
            ui.painter().circle_filled(pos2(mid, top + 70.0), 70.0 + i as f32 * 16.0, accent.gamma_multiply(0.012 * glow));
        }
        // Soft colour for the glass to bend, and the step on a pane of it.
        if super::shell::glass_on() {
            for (dx, dy, colour) in [(-320.0, 120.0, accent), (330.0, 360.0, Color32::from_rgb(90, 80, 220)), (-200.0, 480.0, Color32::from_rgb(30, 150, 200))] {
                for i in 0..10 {
                    ui.painter().circle_filled(pos2(mid + dx, top + dy), 60.0 + i as f32 * 18.0, colour.gamma_multiply(0.03 * glow));
                }
            }
            let card = Rect::from_center_size(pos2(mid, top + 260.0), vec2((width + 96.0).min(area.width() - 16.0), 560.0));
            super::shell::glass_card(ui, card, 32.0, glow);
        }
        match step {
            0 => {
                let t = arrive(ui, since, 0);
                let mark = crate::appicon::get(app.app_icon);
                let side = 128.0 * (0.86 + 0.14 * t);
                let png = mark.png((128.0 * ui.ctx().pixels_per_point()).ceil() as u32);
                egui::Image::from_bytes(format!("bytes://app-icon/{}-{}.png", mark.id, png.len()), png)
                    .tint(Color32::WHITE.gamma_multiply(t))
                    .paint_at(ui, Rect::from_center_size(pos2(mid, top + 70.0), Vec2::splat(side)));
                line(ui, pos2(mid, top + 160.0), arrive(ui, since, 1), crate::tr!("onboard-welcome"), theme::bold(40.0), theme::text(), width);
                line(ui, pos2(mid, top + 218.0), arrive(ui, since, 2), crate::tr!("onboard-welcome-sub"), theme::regular(15.0), theme::text_dim(), width);
                let rows = [
                    (icon::MUSIC, crate::tr!("onboard-feature-library")),
                    (icon::MIC_VOCAL, crate::tr!("onboard-feature-lyrics")),
                    (icon::HEADPHONES, crate::tr!("onboard-feature-native")),
                ];
                for (i, (glyph, text)) in rows.into_iter().enumerate() {
                    let t = arrive(ui, since, 3 + i);
                    let y = top + 280.0 + i as f32 * 40.0 + 18.0 * (1.0 - t);
                    widgets::icon_at(ui, pos2(mid - 150.0, y), glyph, 22.0, accent.gamma_multiply(t));
                    ui.painter().text(pos2(mid - 120.0, y), Align2::LEFT_CENTER, text, theme::regular(14.5), theme::text().gamma_multiply(t));
                }
            }
            1 => {
                line(ui, pos2(mid, top + 70.0), arrive(ui, since, 0), crate::tr!("onboard-look"), theme::bold(34.0), theme::text(), width);
                line(ui, pos2(mid, top + 122.0), arrive(ui, since, 1), crate::tr!("onboard-look-sub"), theme::regular(15.0), theme::text_dim(), width);
                let (w, gap) = ((width - 40.0) / 3.0, 20.0);
                for (i, mode) in [Appearance::Light, Appearance::Dark, Appearance::System].into_iter().enumerate() {
                    let r = Rect::from_min_size(pos2(mid - width / 2.0 + i as f32 * (w + gap), top + 190.0), vec2(w, w * 0.72));
                    let t = arrive(ui, since, 2 + i);
                    if mode_card(ui, r, mode, app.appearance == mode, accent, t) {
                        app.appearance = mode;
                    }
                }
            }
            2 => {
                let t = arrive(ui, since, 0);
                widgets::icon_at(ui, pos2(mid, top + 70.0 + 18.0 * (1.0 - t)), if app.logged_in { icon::CHECK } else { icon::CIRCLE_USER }, 72.0, accent.gamma_multiply(t));
                let title = if app.logged_in { crate::tr!("onboard-signed-in") } else { crate::tr!("onboard-library") };
                line(ui, pos2(mid, top + 150.0), arrive(ui, since, 1), title, theme::bold(34.0), theme::text(), width);
                line(ui, pos2(mid, top + 206.0), arrive(ui, since, 2), crate::tr!("onboard-library-sub"), theme::regular(15.0), theme::text_dim(), width.min(420.0));
                if !app.logged_in && arrive(ui, since, 3) > 0.5 {
                    sign_in = link(ui, pos2(mid, top + 400.0), crate::tr!("onboard-sign-in"), accent);
                }
            }
            _ => {
                let t = arrive(ui, since, 0);
                ui.painter().circle_filled(pos2(mid, top + 100.0), 52.0 * (0.8 + 0.2 * t), accent.gamma_multiply(t));
                widgets::icon_at(ui, pos2(mid, top + 100.0), icon::CHECK, 56.0, Color32::WHITE.gamma_multiply(t));
                line(ui, pos2(mid, top + 188.0), arrive(ui, since, 1), crate::tr!("onboard-ready"), theme::bold(40.0), theme::text(), width);
                line(ui, pos2(mid, top + 248.0), arrive(ui, since, 2), crate::tr!("onboard-ready-sub"), theme::regular(15.0), theme::text_dim(), width.min(420.0));
            }
        }
        let label = match step {
            0 | 1 => crate::tr!("onboard-continue"),
            2 if app.logged_in => crate::tr!("onboard-continue"),
            2 => crate::tr!("onboard-later"),
            _ => crate::tr!("onboard-start"),
        };
        if primary(ui, Rect::from_center_size(pos2(mid, top + 450.0), vec2(280.0, 44.0)), label, accent) {
            next = Some(step + 1);
        }
        for i in 0..STEPS {
            let on = theme::anim_bool(ui.ctx(), egui::Id::unique(("onboard-dot", i)), i == step, 0.25);
            let x = mid + (i as f32 - (STEPS - 1) as f32 / 2.0) * 16.0;
            ui.painter().circle_filled(pos2(x, top + 496.0), 3.5, theme::lerp_color(theme::glass(0.2), accent, on));
        }
        if step > 0 && link(ui, pos2(mid - width / 2.0 + 30.0, top + 450.0), crate::tr!("nav-back"), accent) {
            next = Some(step - 1);
        }
    });
    if sign_in {
        app.start_sign_in(ctx);
    }
    match next {
        Some(STEPS) => app.onboarding = None,
        Some(step) => app.onboarding = Some(Onboarding { step, since: now }),
        None => {}
    }
}
