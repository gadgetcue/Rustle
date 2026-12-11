//! The floating top toolbar: Liquid Glass pills for the sidebar button, going back and
//! forth, the main pages, search and the tools. Each pill can be dragged to a place of its
//! own, in the start, middle or end group, and the order is kept.

use egui::{Align2, Rect, Sense, Ui, pos2, vec2};

use super::shell::{PILL_H, glass_capsule, nav_buttons, side_pill};
use super::widgets::{self, icon_button, named};
use super::{Action, App, Page};
use crate::theme::{self, icon};

const HEIGHT: f32 = PILL_H;
const BUTTON: f32 = 36.0;
const GAP: f32 = 10.0;
/// Kept free before the end group for the loading spinner.
const LOADER: f32 = 28.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Side,
    Nav,
    Pages,
    Search,
    Tools,
}

impl Item {
    const ALL: [Self; 5] = [Self::Side, Self::Nav, Self::Pages, Self::Search, Self::Tools];

    fn name(self) -> &'static str {
        match self {
            Self::Side => "side",
            Self::Nav => "nav",
            Self::Pages => "pages",
            Self::Search => "search",
            Self::Tools => "tools",
        }
    }
}

/// Which pills stand at the start, in the middle and at the end, in order.
#[derive(Clone, PartialEq, Debug)]
pub struct Order {
    zones: [Vec<Item>; 3],
}

impl Default for Order {
    fn default() -> Self {
        Self { zones: [vec![Item::Side, Item::Nav], vec![Item::Pages, Item::Search], vec![Item::Tools]] }
    }
}

impl Order {
    /// From the kept text; the usual order unless it names every pill exactly once.
    pub fn parse(text: &str) -> Self {
        let mut zones: [Vec<Item>; 3] = Default::default();
        let mut seen = Vec::new();
        let parts: Vec<&str> = text.split('|').collect();
        if parts.len() != 3 {
            return Self::default();
        }
        for (zone, part) in zones.iter_mut().zip(parts) {
            for word in part.split(',').filter(|w| !w.is_empty()) {
                let Some(item) = Item::ALL.into_iter().find(|i| i.name() == word) else { return Self::default() };
                if seen.contains(&item) {
                    return Self::default();
                }
                seen.push(item);
                zone.push(item);
            }
        }
        if seen.len() == Item::ALL.len() { Self { zones } } else { Self::default() }
    }

    pub fn text(&self) -> String {
        self.zones.iter().map(|z| z.iter().map(|i| i.name()).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("|")
    }

    fn without(&self, item: Item) -> Self {
        let mut next = self.clone();
        for zone in &mut next.zones {
            zone.retain(|i| *i != item);
        }
        next
    }

    fn moved(&self, item: Item, zone: usize, at: usize) -> Self {
        let mut next = self.without(item);
        let at = at.min(next.zones[zone].len());
        next.zones[zone].insert(at, item);
        next
    }
}

/// The room the row has: where it starts, ends and has its middle.
#[derive(Clone, Copy)]
struct Room {
    left: f32,
    right: f32,
    middle: f32,
    pages: f32,
}

impl Room {
    fn width(&self, item: Item) -> f32 {
        match item {
            Item::Side | Item::Search => HEIGHT,
            Item::Nav => 3.0 * BUTTON + 8.0,
            Item::Tools => 2.0 * BUTTON + 8.0,
            Item::Pages => self.pages,
        }
    }

    fn group(&self, items: &[Item]) -> f32 {
        items.iter().map(|i| self.width(*i)).sum::<f32>() + GAP * items.len().saturating_sub(1) as f32
    }

    /// Where each pill starts. The pages are left out where the row has no room for them.
    fn place(&self, order: &Order) -> Vec<(Item, f32)> {
        let all: f32 = order.zones.iter().filter(|z| !z.is_empty()).map(|z| self.group(z) + GAP).sum::<f32>() - GAP + LOADER;
        let order = if all > self.right - self.left { order.without(Item::Pages) } else { order.clone() };
        let [start, middle, end] = &order.zones;
        let mut placed = Vec::new();
        let mut lay = |items: &[Item], mut x: f32| {
            for item in items {
                placed.push((*item, x));
                x += self.width(*item) + GAP;
            }
        };
        let (start_w, end_w) = (self.group(start), self.group(end));
        lay(start, self.left);
        lay(end, self.right - end_w);
        if !middle.is_empty() {
            let w = self.group(middle);
            // The pages sit in the very middle, with what shares their group beside them.
            let x = match middle.iter().position(|i| *i == Item::Pages) {
                Some(n) => {
                    let before: f32 = middle[..n].iter().map(|i| self.width(*i) + GAP).sum();
                    self.middle - self.pages / 2.0 - before
                }
                None => self.middle - w / 2.0,
            };
            let lo = if start.is_empty() { self.left } else { self.left + start_w + GAP };
            let hi = if end.is_empty() { self.right } else { self.right - end_w - GAP - LOADER } - w;
            lay(middle, x.min(hi).max(lo));
        }
        placed
    }

    /// The order with `item` where it comes closest to `centre`.
    fn dropped(&self, order: &Order, item: Item, centre: f32) -> Order {
        let rest = order.without(item);
        let mut best = (f32::MAX, order.clone());
        for zone in 0..3 {
            for at in 0..=rest.zones[zone].len() {
                let next = rest.moved(item, zone, at);
                let Some((_, x)) = self.place(&next).into_iter().find(|(i, _)| *i == item) else { continue };
                let off = (x + self.width(item) / 2.0 - centre).abs();
                if off < best.0 {
                    best = (off, next);
                }
            }
        }
        best.1
    }
}

/// A pill being dragged: which, where it was taken hold of, and the pointer's last place.
#[derive(Clone, Copy)]
struct Drag {
    item: Item,
    grab: f32,
    x: f32,
}

/// Lets the pill be picked up. Its own buttons, drawn after this, still take clicks.
fn handle(ui: &Ui, rect: Rect, item: Item) {
    let resp = ui.interact(rect, ui.scope_id().with(("pill-handle", item.name())), Sense::click_and_drag());
    if resp.drag_started_by(egui::PointerButton::Primary)
        && let Some(at) = ui.input(|i| i.pointer.press_origin())
    {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("pill-drag"), Drag { item, grab: at.x - rect.left(), x: at.x }));
    }
}

fn pages(app: &App) -> [(&'static str, Page, bool); 4] {
    [
        (crate::tr!("nav-listen-now"), Page::Home, app.page == Page::Home),
        (crate::tr!("nav-browse"), Page::Explore, matches!(app.page, Page::Explore | Page::Mood(_))),
        (crate::tr!("nav-radio"), Page::Radio, app.page == Page::Radio),
        (crate::tr!("nav-library"), Page::Library(super::LibTab::Playlists), matches!(app.page, Page::Library(_))),
    ]
}

fn page_widths(app: &App, ui: &Ui) -> Vec<f32> {
    pages(app).iter().map(|(label, _, _)| ui.painter().layout_no_wrap((*label).to_owned(), theme::semibold(13.0), theme::text()).size().x + 28.0).collect()
}

/// The main pages, in one pill with a highlight that glides to the one on show.
fn pages_pill(app: &mut App, ui: &mut Ui, seg: Rect, glass: [f32; 3], widths: &[f32]) {
    let pages = pages(app);
    glass_capsule(app.look(), ui, seg, glass);
    let mut cells = Vec::new();
    let mut at = seg.left() + 4.0;
    for w in widths {
        cells.push(Rect::from_min_size(pos2(at, seg.top() + 4.0), vec2(*w, HEIGHT - 8.0)));
        at += w;
    }
    let on = pages.iter().position(|p| p.2);
    let shown = theme::anim_bool(ui.ctx(), "page-pill-on", on.is_some(), 0.18).clamp(0.0, 1.0);
    let kept = egui::Id::unique("page-pill-last");
    if let Some(i) = on {
        ui.ctx().data_mut(|d| d.insert_temp(kept, i));
    }
    let i = on.or_else(|| ui.ctx().data(|d| d.get_temp::<usize>(kept))).unwrap_or(0).min(cells.len() - 1);
    let glide = 0.22 * theme::motion();
    let hx = ui.ctx().animate_value_with_time(egui::Id::unique("page-pill-x"), cells[i].left() - seg.left(), glide);
    let hw = ui.ctx().animate_value_with_time(egui::Id::unique("page-pill-w"), cells[i].width(), glide);
    if shown > 0.0 {
        let h = Rect::from_min_size(pos2(seg.left() + hx, cells[i].top()), vec2(hw, cells[i].height()));
        ui.painter().rect_filled(h, h.height() / 2.0, theme::glass(0.15 * shown));
        ui.painter().rect_stroke(h, h.height() / 2.0, egui::Stroke::new(1.0, theme::glass(0.16 * shown)), egui::StrokeKind::Inside);
    }
    for (k, ((label, page, selected), cell)) in pages.iter().zip(&cells).enumerate() {
        let resp = named(ui.interact(*cell, ui.scope_id().with(("page-pill", k)), Sense::click()), label).on_hover_cursor(egui::CursorIcon::PointingHand);
        let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered() || *selected, 0.12).clamp(0.0, 1.0);
        let over = theme::anim_bool(ui.ctx(), resp.id.with("over"), resp.hovered() && !*selected, 0.15).clamp(0.0, 1.0);
        if over > 0.0 {
            ui.painter().rect_filled(*cell, cell.height() / 2.0, theme::glass(0.08 * over));
        }
        ui.painter().text(cell.center(), Align2::CENTER_CENTER, label, theme::semibold(13.0), theme::lerp_color(theme::text_dim(), theme::text(), h));
        widgets::focus_ring(ui, &resp, *cell, cell.height() / 2.0);
        if resp.clicked() {
            app.actions.push(Action::Go(page.clone()));
        }
    }
}

fn search_pill(app: &mut App, ui: &mut Ui, find: Rect, glass: [f32; 3]) {
    let name = crate::tr!("nav-search");
    let resp = named(ui.interact(find, ui.scope_id().with("search-pill"), Sense::click()), name).on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.15).clamp(0.0, 1.0);
    glass_capsule(app.look(), ui, find, glass);
    ui.painter().circle_filled(find.center(), HEIGHT / 2.0 - 4.0, theme::glass(0.1 * h));
    widgets::icon_at(ui, find.center(), icon::SEARCH, 18.0, theme::lerp_color(theme::text_dim(), theme::text(), h));
    widgets::focus_ring(ui, &resp, find, HEIGHT / 2.0);
    if resp.clicked() {
        app.search_refocus = true;
    }
}

fn row_of_buttons(ui: &mut Ui, rect: Rect, salt: &str) -> Ui {
    let centred = egui::Layout::left_to_right(egui::Align::Center);
    let mut inner = ui.new_child(egui::UiBuilder::new().id_salt(salt).max_rect(rect.shrink2(vec2(4.0, 0.0))).layout(centred));
    inner.spacing_mut().item_spacing.x = 0.0;
    inner
}

fn draw(app: &mut App, ui: &mut Ui, item: Item, rect: Rect, glass: [f32; 3], widths: &[f32], sidebar_hidden: bool) {
    match item {
        Item::Side => side_pill(app, ui, rect, glass, sidebar_hidden),
        Item::Nav => {
            glass_capsule(app.look(), ui, rect, glass);
            nav_buttons(app, &mut row_of_buttons(ui, rect, "nav-pill"));
        }
        Item::Pages => pages_pill(app, ui, rect, glass, widths),
        Item::Search => search_pill(app, ui, rect, glass),
        // Mini player and settings.
        Item::Tools => {
            glass_capsule(app.look(), ui, rect, glass);
            let mut inner = row_of_buttons(ui, rect, "tool-pill");
            if icon_button(&mut inner, icon::PICTURE_IN_PICTURE, 18.0, crate::tr!("settings-mini-player"), false).clicked() {
                app.actions.push(Action::Mini(true));
            }
            if icon_button(&mut inner, icon::SETTINGS, 18.0, crate::tr!("settings-title"), app.page == Page::Settings).clicked() {
                app.actions.push(Action::Go(Page::Settings));
            }
        }
    }
}

/// The tablet layout's top row: separate pills, with the page running under them. While
/// searching, the box takes the place of everything but the sidebar's button and the way
/// back and forth. Returns the room those take from the start of the row.
pub(super) fn floating_pills(app: &mut App, ui: &mut Ui, glass: [f32; 3], searching: bool, sidebar_hidden: bool) -> f32 {
    let r = ui.max_rect();
    let screen = ui.ctx().content_rect();
    let top = r.top() - 2.0;
    let buttons = super::titlebar::classic_buttons_rect(ui.ctx());
    let right = buttons.map_or(r.right() - 10.0, |b| (b.left() - 10.0).min(r.right() - 10.0));
    // Clear of the traffic lights while the sidebar is hidden.
    let past = super::titlebar::left_gap(ui.ctx(), r, 0.0);
    let left = r.left() - 12.0 + past + if past > 0.0 { 20.0 } else { 0.0 };

    // The window moves by the row, and what's scrolled under it takes no clicks.
    let strip = Rect::from_min_max(pos2(r.left() - 28.0, screen.top()), pos2(right, top + HEIGHT));
    ui.interact(strip, ui.scope_id().with("top-strip"), Sense::click());
    super::titlebar::drag_area(ui, strip, "top-strip");
    // No band across the row: the pills' own soft shadows are all the depth it has.
    if let Some(b) = buttons {
        glass_capsule(app.look(), ui, Rect::from_min_max(pos2(b.left() - 2.0, b.center().y - HEIGHT / 2.0), pos2(screen.right() - 3.0, b.center().y + HEIGHT / 2.0)), glass);
    }

    let widths = page_widths(app, ui);
    let room = Room { left, right, middle: r.center().x, pages: widths.iter().sum::<f32>() + 8.0 };
    let pill = |x: f32, item: Item| Rect::from_min_size(pos2(x, top), vec2(room.width(item), HEIGHT));

    if searching {
        let mut x = left;
        for item in app.toolbar.zones.concat().into_iter().filter(|i| matches!(i, Item::Side | Item::Nav)) {
            draw(app, ui, item, pill(x, item), glass, &widths, sidebar_hidden);
            x += room.width(item) + GAP;
        }
        return (x - r.left()).max(0.0);
    }

    // The pill in hand follows the pointer while the others make way for it.
    let key = egui::Id::unique("pill-drag");
    let settled = egui::Id::unique("pill-settled");
    let now = ui.input(|i| i.time);
    let mut drag = ui.ctx().data(|d| d.get_temp::<Drag>(key));
    let mut order = app.toolbar.clone();
    if let Some(d) = drag.as_mut() {
        if let Some(p) = ui.input(|i| i.pointer.latest_pos()) {
            d.x = p.x;
        }
        order = room.dropped(&app.toolbar, d.item, d.x - d.grab + room.width(d.item) / 2.0);
        ui.ctx().data_mut(|m| m.insert_temp(settled, now + 0.4));
        if ui.input(|i| i.pointer.primary_down()) {
            ui.ctx().data_mut(|m| m.insert_temp(key, *d));
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else {
            app.toolbar = order.clone();
            ui.ctx().data_mut(|m| m.remove::<Drag>(key));
        }
    }
    // Pills slide only while being rearranged, not as the window changes size.
    let settling = ui.ctx().data(|m| m.get_temp::<f64>(settled)).is_some_and(|until| now < until);
    let glide = if settling { 0.2 * theme::motion() } else { 0.0 };
    let held = drag.filter(|_| ui.input(|i| i.pointer.primary_down()));

    let mut placed = room.place(&order);
    // The one in hand goes on top.
    placed.sort_by_key(|(item, _)| held.is_some_and(|d| d.item == *item));
    let mut shown_at = Vec::new();
    for (item, x) in placed {
        let id = egui::Id::unique(("pill-x", item.name()));
        let x = match held.filter(|d| d.item == item) {
            Some(d) => {
                let x = (d.x - d.grab).clamp(left, (right - room.width(item)).max(left));
                ui.ctx().animate_value_with_time(id, x - r.left(), 0.0);
                x
            }
            None => r.left() + ui.ctx().animate_value_with_time(id, x - r.left(), glide),
        };
        let rect = pill(x, item);
        shown_at.push((item, rect));
        handle(ui, rect, item);
        draw(app, ui, item, rect, glass, &widths, sidebar_hidden);
    }

    // What's left free after the start group, for the page's title.
    let start_end = shown_at.iter().filter(|(i, _)| order.zones[0].contains(i)).map(|(_, p)| p.right()).fold(left - GAP, f32::max);
    let from = start_end + GAP;
    let free_to = shown_at.iter().map(|(_, p)| p.left()).filter(|x| *x >= from).fold(right, f32::min) - GAP;
    if app.loading {
        let before = shown_at.iter().filter(|(i, _)| order.zones[2].contains(i)).map(|(_, p)| p.left()).fold(right, f32::min);
        let spot = Rect::from_min_size(pos2(before - 34.0, top), vec2(24.0, HEIGHT));
        let centred = egui::Layout::left_to_right(egui::Align::Center);
        widgets::loader(&mut ui.new_child(egui::UiBuilder::new().id_salt("top-loader").max_rect(spot).layout(centred)));
    }

    // The page's title joins the row as the big one scrolls under it.
    let shown = ((app.page_scrolled - 48.0) / 40.0).clamp(0.0, 1.0);
    let title = ui.ctx().data(|d| d.get_temp::<(String, u64)>(egui::Id::unique("page-title"))).filter(|(_, pass)| pass + 1 >= ui.ctx().cumulative_pass_nr());
    if let Some((title, _)) = title.filter(|_| shown > 0.0 && free_to - from > 90.0) {
        // In a capsule of its own, so what scrolls behind doesn't show through the words.
        let g = widgets::galley(ui, &title, theme::bold(15.0), theme::with_alpha(theme::text(), shown), free_to - from - 32.0);
        let rise = 6.0 * (1.0 - shown);
        let back = Rect::from_min_size(pos2(from, top + rise), vec2(g.size().x + 32.0, HEIGHT));
        let at = pos2(back.left() + 16.0, back.center().y - g.size().y / 2.0);
        let look = app.look();
        ui.scope(|ui| {
            ui.multiply_opacity(shown);
            glass_capsule(look, ui, back, glass);
        });
        ui.painter().galley(at, g, theme::with_alpha(theme::text(), shown));
    }
    // Where the row's own widgets (the search box) would start.
    (from - r.left()).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Room = Room { left: 0.0, right: 1000.0, middle: 500.0, pages: 320.0 };

    fn at(placed: &[(Item, f32)], item: Item) -> f32 {
        placed.iter().find(|(i, _)| *i == item).unwrap().1
    }

    #[test]
    fn the_usual_order_keeps_the_pages_in_the_middle() {
        let placed = ROOM.place(&Order::default());
        assert_eq!(at(&placed, Item::Side), 0.0);
        assert_eq!(at(&placed, Item::Nav), HEIGHT + GAP);
        assert_eq!(at(&placed, Item::Pages), 340.0);
        assert_eq!(at(&placed, Item::Search), 340.0 + 320.0 + GAP);
        assert_eq!(at(&placed, Item::Tools), 1000.0 - 2.0 * BUTTON - 8.0);
    }

    #[test]
    fn a_narrow_row_leaves_out_the_pages() {
        let room = Room { right: 500.0, middle: 250.0, ..ROOM };
        assert!(room.place(&Order::default()).iter().all(|(i, _)| *i != Item::Pages));
    }

    #[test]
    fn a_dragged_pill_drops_where_it_is_let_go() {
        let order = Order::default();
        assert_eq!(ROOM.dropped(&order, Item::Search, 990.0).text(), "side,nav|pages|tools,search");
        assert_eq!(ROOM.dropped(&order, Item::Search, 300.0).text(), "side,nav|search,pages|tools");
        assert_eq!(ROOM.dropped(&order, Item::Tools, 20.0).text(), "tools,side,nav|pages,search|");
    }

    #[test]
    fn the_kept_order_reads_back_and_bad_text_is_ignored() {
        let order = Order::parse("tools|search,pages|nav,side");
        assert_eq!(order.text(), "tools|search,pages|nav,side");
        for bad in ["", "side|nav", "side,side,nav|pages,search|tools", "side|pages,search|tools", "side,nav,x|pages,search|tools"] {
            assert_eq!(Order::parse(bad), Order::default(), "{bad}");
        }
    }
}
