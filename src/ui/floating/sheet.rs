//! An album, playlist or artist opened inside the floating player: a sheet that slides up
//! over it, as iOS presents one, so the window never has to grow.

use egui::{Color32, Rect, Sense, Ui, Vec2, pos2, vec2};

use super::{Action, App, RADIUS, disc, shape, song_row, white};
use crate::backend::{MiniPage, Req};
use crate::model::Target;
use crate::theme::{self, icon};
use crate::ui::widgets::{self, icon_at, text_at};

struct Sheet {
    target: Target,
    asked: bool,
    /// Not answered yet; or answered, with nothing if it failed.
    page: Option<Option<Box<MiniPage>>>,
}

#[derive(Default)]
pub struct Sheets {
    /// The one on top is shown; Back returns to the one under it.
    stack: Vec<Sheet>,
    closing: bool,
}

impl Sheets {
    pub fn open(&mut self, target: Target) {
        if self.closing {
            self.stack.clear();
            self.closing = false;
        }
        if self.stack.last().is_none_or(|s| s.target != target) {
            self.stack.push(Sheet { target, asked: false, page: None });
        }
    }

    fn is_open(&self) -> bool {
        !self.stack.is_empty() && !self.closing
    }

    /// Whether it covers what's under it completely, so that needn't be drawn.
    pub fn covers(&self, shown: f32) -> bool {
        self.is_open() && shown > 0.995
    }

    /// Back a step, or away from the first.
    fn back(&mut self) {
        if self.stack.len() > 1 {
            self.stack.pop();
        } else {
            self.closing = true;
        }
    }

    pub fn take(&mut self, target: &Target, page: Option<Box<MiniPage>>) {
        if let Some(sheet) = self.stack.iter_mut().find(|s| &s.target == target) {
            sheet.page = Some(page);
        }
    }
}

/// How far up it is, 0 to 1.
pub fn shown(app: &mut App, ctx: &egui::Context) -> f32 {
    let p = crate::ui::mini::spring(ctx, egui::Id::unique("float-sheet-up"), f32::from(app.floating.sheet.is_open()), 0.42).clamp(0.0, 1.0);
    if p <= 0.001 && app.floating.sheet.closing {
        app.floating.sheet = Sheets::default();
    }
    p
}

/// The sheet over the whole player `r`, `p` of the way up.
pub fn show(app: &mut App, ui: &mut Ui, r: Rect, p: f32) {
    if p <= 0.001 || app.floating.sheet.stack.is_empty() {
        return;
    }
    let ctx = ui.ctx().clone();
    // Nothing under it is clicked through it; it moves the window like the rest.
    crate::ui::titlebar::drag_strip(ui, r, "float-sheet");
    let depth = app.floating.sheet.stack.len();
    if let Some(top) = app.floating.sheet.stack.last_mut()
        && !top.asked
    {
        top.asked = true;
        app.backend.request(Req::MiniPage(top.target.clone()));
    }

    // The player dims behind as it rises.
    shape(ui, r, [RADIUS; 4], &[], None, |_| Color32::from_black_alpha((150.0 * p) as u8));
    let card = r.translate(vec2(0.0, (1.0 - p) * r.height()));
    let mut ui = ui.new_child(egui::UiBuilder::new().scope_id(egui::Id::unique(("float-sheet", depth))).max_rect(card));
    ui.set_clip_rect(r);
    let ui = &mut ui;
    shape(ui, card, [RADIUS; 4], &[], None, |_| Color32::from_rgb(20, 21, 27));

    let c = pos2(card.left() + 28.0, card.top() + 28.0);
    let (resp, k) = disc(ui, c, 30.0, "sheet-back", crate::tr!("ui-close"));
    if depth > 1 {
        icon_at(ui, c, icon::CHEVRON_LEFT, 16.0 * k, Color32::WHITE);
    } else {
        icon_at(ui, c, icon::CHEVRON_DOWN, 16.0 * k, Color32::WHITE);
    }
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape)) && !egui::Popup::is_any_open(&ctx);
    if resp.clicked() || escape {
        app.floating.sheet.back();
        return;
    }

    let sheet = &app.floating.sheet;
    let Some(top) = sheet.stack.last() else { return };
    let page = match &top.page {
        Some(Some(page)) => page,
        other => {
            let text = if other.is_none() { crate::tr!("floating-loading") } else { crate::tr!("nav-no-results") };
            ui.painter().text(card.center(), egui::Align2::CENTER_CENTER, text, theme::semibold(14.0), white(0.65));
            return;
        }
    };

    let list = Rect::from_min_max(pos2(card.left() + 8.0, card.top() + 52.0), pos2(card.right() - 8.0, card.bottom() - 14.0));
    let playing = app.playing_track().map(|t| t.id.clone());
    let (mut play, mut open) = (None, None);
    let mut child = ui.new_child(egui::UiBuilder::new().scope_id(egui::Id::unique(("float-sheet-list", depth))).max_rect(list));
    child.set_clip_rect(list.intersect(r));
    child.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical().id_salt(("float-sheet", depth)).auto_shrink(false).show(&mut child, |ui| {
        let w = ui.available_width();
        // Its picture, name and a Play button.
        let side = (w * 0.5).min(180.0);
        let (head, _) = ui.allocate_exact_size(vec2(w, side + 112.0), Sense::hover());
        let art = Rect::from_center_size(pos2(head.center().x, head.top() + side / 2.0), Vec2::splat(side));
        // One size, asked for large: an artist's picture is wide, and its square small.
        widgets::paint_cover_px(ui, art, &page.thumbs, 14.0, 1.0, 544);
        let line = |ui: &Ui, y: f32, text: &str, font: egui::FontId, color: Color32| {
            let tw = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), color).size().x.min(w - 24.0);
            text_at(ui, pos2(head.center().x - tw / 2.0, y), text, font, color, w - 24.0);
        };
        line(ui, art.bottom() + 10.0, &page.title, theme::bold(19.0), Color32::WHITE);
        line(ui, art.bottom() + 35.0, &page.subtitle, theme::regular(12.5), white(0.6));
        if !page.tracks.is_empty() {
            let button = Rect::from_center_size(pos2(head.center().x, art.bottom() + 76.0), vec2(120.0, 36.0));
            let resp = ui.interact(button, egui::Id::unique(("float-sheet-play", depth)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let down = crate::ui::mini::spring(ui.ctx(), resp.id.with("p"), f32::from(resp.is_pointer_button_down_on()), 0.16).clamp(0.0, 1.0);
            ui.painter().rect_filled(button.shrink(2.0 * down), 18.0, white(if resp.hovered() { 1.0 } else { 0.92 }));
            ui.painter().text(button.center(), egui::Align2::CENTER_CENTER, crate::tr!("ui-play"), theme::semibold(14.0), Color32::from_rgb(18, 24, 40));
            if resp.clicked() {
                play = Some(0);
            }
        }
        for (i, t) in page.tracks.iter().enumerate() {
            if song_row(ui, egui::Id::unique(("float-sheet-song", depth, i)), &t.thumbs, &t.title, &t.artist_line(), white(0.6), playing.as_deref() == Some(t.id.as_str())) {
                play = Some(i);
            }
        }
        if !page.albums.is_empty() {
            ui.add_space(10.0);
            for (i, card) in page.albums.iter().enumerate() {
                if song_row(ui, egui::Id::unique(("float-sheet-album", depth, i)), &card.thumbs, &card.title, &card.subtitle, white(0.6), false) {
                    open = Some(card.target.clone());
                }
            }
        }
    });
    if let Some(i) = play {
        app.actions.push(Action::Play(page.tracks.clone(), i));
    }
    if let Some(target) = open {
        app.floating.sheet.open(target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_goes_a_step_and_then_closes() {
        let mut s = Sheets::default();
        s.open(Target::Artist("a".into()));
        s.open(Target::Album("b".into()));
        s.open(Target::Album("b".into()));
        assert_eq!(s.stack.len(), 2);
        s.back();
        assert!(s.is_open());
        s.back();
        assert!(!s.is_open());
        // Opening again while it slides away starts afresh.
        s.open(Target::Album("c".into()));
        assert_eq!(s.stack.len(), 1);
        assert!(s.is_open());
    }
}
