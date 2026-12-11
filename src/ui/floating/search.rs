//! Search inside the floating player, the way iOS does it: the search button opens into a
//! field with Cancel beside it, and the songs found rise in under it.

use egui::{Color32, Rect, Sense, Ui, Vec2, pos2, vec2};

use super::{Action, App, shape, song_row, white};
use crate::backend::Req;
use crate::model::Track;
use crate::theme::{self, icon};
use crate::ui::widgets::{icon_at, named};

/// Typing pauses this long before it is searched for, seconds.
const PAUSE: f64 = 0.35;

#[derive(Default)]
pub struct Search {
    open: bool,
    text: String,
    /// The field is to be given the keyboard, once the pointer has let go.
    focus: bool,
    /// When the text last changed.
    edited: f64,
    /// What was last searched for.
    asked: String,
    /// What was found for a query; `None` for a search that failed.
    found: Option<(String, Option<Vec<Track>>)>,
}

impl Search {
    pub fn open(&mut self) {
        self.open = true;
        self.focus = true;
    }

    /// Whether it covers what's under it completely, so that needn't be drawn.
    pub fn covers(&self, shown: f32) -> bool {
        self.open && shown > 0.995
    }

    /// An answer; one for words since typed over is dropped.
    pub fn take(&mut self, query: String, tracks: Option<Vec<Track>>) {
        if query == self.asked {
            self.found = Some((query, tracks));
        }
    }

    /// The words to search for now, if any: after a pause in typing, or at once with `now_`.
    fn due(&mut self, time: f64, now_: bool) -> Option<String> {
        let words = self.text.trim();
        let failed = self.found.as_ref().is_some_and(|(q, t)| q == words && t.is_none());
        if words.is_empty() || (words == self.asked && !(now_ && failed)) || (!now_ && time - self.edited < PAUSE) {
            return None;
        }
        self.asked = words.to_owned();
        if failed {
            self.found = None;
        }
        Some(self.asked.clone())
    }
}

/// How far open it is, 0 to 1.
pub fn shown(app: &App, ctx: &egui::Context) -> f32 {
    crate::ui::mini::spring(ctx, egui::Id::unique("float-search-open"), f32::from(app.floating.search.open), 0.34).clamp(0.0, 1.0)
}

/// The search, over `area`, `p` of the way open. The field grows from the search button.
pub fn show(app: &mut App, ui: &mut Ui, area: Rect, radii: [f32; 4], p: f32, now: f64) {
    if p <= 0.001 {
        return;
    }
    let ctx = ui.ctx().clone();
    let open = app.floating.search.open;
    shape(ui, area, radii, &[], None, |_| Color32::from_rgb(16, 17, 22).gamma_multiply(p));

    // The field grows out of the search button; Cancel slides in beside it.
    let cancel = crate::tr!("ui-cancel");
    let cancel_w = ui.painter().layout_no_wrap(cancel.to_owned(), theme::semibold(14.0), Color32::WHITE).size().x;
    let top = area.top() + 28.0;
    let left = area.left() + 13.0;
    let right = egui::lerp(left + 30.0..=area.right() - 13.0 - cancel_w - 12.0, p);
    let height = egui::lerp(30.0..=36.0, p);
    let field = Rect::from_min_max(pos2(left, top - height / 2.0), pos2(right, top + height / 2.0));
    ui.painter().rect_filled(field, height / 2.0, white(0.14));
    icon_at(ui, pos2(field.left() + 17.0, top), icon::SEARCH, 15.0, white(0.6 + 0.4 * (1.0 - p)));

    let slide = (1.0 - p) * (cancel_w + 20.0);
    let cr = Rect::from_min_size(pos2(area.right() - 13.0 - cancel_w + slide, top - 14.0), vec2(cancel_w, 28.0));
    let resp = ui.interact(cr, egui::Id::unique("float-search-cancel"), Sense::click());
    let resp = named(resp, cancel).on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().text(cr.center(), egui::Align2::CENTER_CENTER, cancel, theme::semibold(14.0), white(if resp.hovered() { 1.0 } else { 0.82 } * p));
    let escape = open && ui.input(|i| i.key_pressed(egui::Key::Escape));
    if resp.clicked() || escape {
        app.floating.search = Search::default();
        return;
    }

    let s = &mut app.floating.search;
    let mut enter = false;
    let inner = Rect::from_min_max(pos2(field.left() + 32.0, field.top()), pos2((field.right() - 32.0).max(field.left() + 33.0), field.bottom()));
    if open && p > 0.3 {
        let edit = egui::TextEdit::singleline(&mut s.text)
            .id(egui::Id::unique("float-search-text"))
            .frame(egui::Frame::NONE)
            .font(theme::regular(14.0))
            .text_color(Color32::WHITE)
            .hint_text(egui::RichText::new(crate::tr!("floating-search")).color(white(0.45)))
            .vertical_align(egui::Align::Center)
            .desired_width(inner.width());
        let resp = ui.put(inner, edit);
        if resp.changed() {
            s.edited = now;
        }
        enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if s.focus {
            if ui.input(|i| i.pointer.any_released()) {
                ctx.request_repaint();
            } else {
                s.focus = false;
                resp.request_focus();
            }
        }
    }
    if !s.text.is_empty() {
        let c = pos2(field.right() - 17.0, top);
        let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(24.0)), egui::Id::unique("float-search-clear"), Sense::click());
        ui.painter().circle_filled(c, 8.0, white(if resp.hovered() { 0.55 } else { 0.35 }));
        icon_at(ui, c, icon::X, 10.0, Color32::from_rgb(30, 31, 36));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            s.text.clear();
            s.focus = true;
        }
    }
    if let Some(words) = s.due(now, enter) {
        app.backend.request(Req::MiniSearch(words));
    } else if !s.text.trim().is_empty() && s.text.trim() != s.asked {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((s.edited + PAUSE - now).clamp(0.0, PAUSE) + 0.01));
    }

    // The songs, rising into place.
    let rise = (1.0 - p) * 28.0;
    let list = Rect::from_min_max(pos2(area.left() + 8.0, top + 28.0), pos2(area.right() - 8.0, area.bottom() - 14.0));
    let words = app.floating.search.text.trim().to_owned();
    let found = app.floating.search.found.as_ref().filter(|_| !words.is_empty());
    let message = match found {
        _ if words.is_empty() => None,
        None => Some(crate::tr!("floating-loading")),
        Some((q, Some(t))) if t.is_empty() && *q == words => Some(crate::tr!("nav-no-results")),
        Some((_, None)) => Some(crate::tr!("nav-no-results")),
        Some(_) => None,
    };
    if let Some(text) = message {
        ui.painter().text(pos2(list.center().x, list.top() + 40.0 + rise), egui::Align2::CENTER_CENTER, text, theme::semibold(13.5), white(0.6 * p));
        return;
    }
    let Some(tracks) = found.and_then(|(_, t)| t.as_ref()) else { return };
    let playing = app.playing_track().map(|t| t.id.clone());
    let mut play = None;
    let mut child = ui.new_child(egui::UiBuilder::new().scope_id(egui::Id::unique("float-search-list")).max_rect(list.translate(vec2(0.0, rise))));
    child.set_clip_rect(list);
    child.multiply_opacity(p);
    child.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical().id_salt("float-search").auto_shrink(false).show_rows(&mut child, 52.0, tracks.len(), |ui, rows| {
        for i in rows {
            let Some(t) = tracks.get(i) else { continue };
            if song_row(ui, egui::Id::unique(("float-found", i)), &t.thumbs, &t.title, &t.artist_line(), white(0.6), playing.as_deref() == Some(t.id.as_str())) {
                play = Some(i);
            }
        }
    });
    if let Some(i) = play {
        app.actions.push(Action::Play(tracks.clone(), i));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_is_searched_for_after_a_pause_and_only_once() {
        let mut s = Search { text: " daft ".into(), edited: 1.0, ..Default::default() };
        assert_eq!(s.due(1.1, false), None);
        assert_eq!(s.due(1.4, false).as_deref(), Some("daft"));
        assert_eq!(s.due(2.0, false), None);
        s.take("dat".into(), Some(Vec::new()));
        assert!(s.found.is_none());
        // One that failed is tried again on Enter.
        s.take("daft".into(), None);
        assert_eq!(s.due(3.0, false), None);
        assert_eq!(s.due(3.0, true).as_deref(), Some("daft"));
    }
}
