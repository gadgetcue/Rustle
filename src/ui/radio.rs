//! Radio and Stats: two pages built from what the app really has. Radio is tall station
//! cards: YouTube Music's radio from a song (the one playing, or one you listened to lately),
//! and a list from each genre. Stats counts the history YouTube Music keeps for your
//! account, as far as it has loaded.

use std::collections::{HashMap, HashSet};

use egui::{Ui, vec2};

use super::pages::{Tall, browse_label, page_title, pick_row, section_label, setting_row, settings_card};
use super::widgets::{pill, shelf_header};
use super::{Action, App, LibTab, Page};
use crate::model::{Card, Target, Track};

fn column(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let avail = ui.available_width();
    let w = avail.min(760.0);
    ui.horizontal(|ui| {
        ui.add_space(((avail - w) / 2.0).max(0.0));
        ui.vertical(|ui| {
            ui.set_width(w);
            add(ui);
        });
    });
}

fn note(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(text).font(crate::theme::regular(13.5)).color(crate::theme::text_dim()));
}

/// The listener's recent songs, one of each, newest first.
fn recent(app: &App) -> Vec<Track> {
    let mut seen = std::collections::HashSet::new();
    app.history.iter().flatten().filter(|t| !t.video && seen.insert(t.id.clone())).cloned().collect()
}

/// Stations of the artists listened to lately: each starts from their newest song there.
fn artist_stations(songs: &[Track], skip: Option<&str>) -> Vec<Card> {
    let mut seen = HashSet::new();
    songs
        .iter()
        .filter(|t| Some(t.id.as_str()) != skip)
        .filter_map(|t| {
            let artist = t.artists.first()?;
            seen.insert(artist.name.as_str()).then(|| Card {
                title: artist.name.clone(),
                subtitle: crate::tr!("radio-starts-from", song = t.title.as_str()),
                thumbs: t.thumbs.clone(),
                target: Target::Song(t.clone()),
                round: false,
                links: Vec::new(),
            })
        })
        .take(8)
        .collect()
}

fn song_card(t: &Track) -> Card {
    Card { title: t.title.clone(), subtitle: t.artist_line(), thumbs: t.thumbs.clone(), target: Target::Song(t.clone()), round: false, links: Vec::new() }
}

/// Genres shown as stations.
const GENRES: usize = 12;

fn row(app: &mut App, ui: &mut Ui, id: &str, title: &str, badge: &str, cards: &[Card]) {
    let cards: Vec<(&Card, Option<&str>)> = cards.iter().map(|c| (c, None)).collect();
    pick_row(ui, Tall { id, title, strap: None, thumb: None, lead: false, badge: Some(badge) }, &cards, &app.liked, &mut app.actions);
}

pub fn radio(app: &mut App, ui: &mut Ui) {
    page_title(ui, crate::tr!("nav-radio"));
    note(ui, crate::tr!("radio-intro"));
    // The genres come with Browse's page: asked for once if it hasn't been opened.
    let asked = egui::Id::unique("radio-asked-genres");
    if app.explore.is_none() && ui.ctx().data(|d| d.get_temp::<bool>(asked)).is_none() {
        ui.ctx().data_mut(|d| d.insert_temp(asked, true));
        let ids = app.preferred_artist_ids();
        app.backend.request(crate::backend::Req::Explore(ids));
    }
    let songs = recent(app);
    let current = app.current().cloned();
    let mut stations: Vec<Card> = current.iter().map(|t| Card { title: crate::tr!("radio-station", name = t.title.split(" (").next().unwrap_or(&t.title)), ..song_card(t) }).collect();
    stations.extend(artist_stations(&songs, current.as_ref().map(|t| t.id.as_str())));
    row(app, ui, "radio-stations", crate::tr!("radio-stations"), crate::tr!("radio-start"), &stations);

    // A genre's station is the first list on its page; it shows once that's known.
    let mut genres = Vec::new();
    if let Some(e) = &app.explore {
        // The group of genres is the last one, whatever language its name comes in.
        for m in e.moods.last().into_iter().flat_map(|g| &g.moods).take(GENRES) {
            if let Some(c) = app.mood_art.get(&m.params) {
                genres.push(Card { title: browse_label(&m.title).to_owned(), subtitle: c.title.clone(), ..c.clone() });
            }
        }
        app.mood_art.pump(&app.backend);
    }
    row(app, ui, "radio-genres", crate::tr!("radio-genres"), crate::tr!("radio-play"), &genres);

    if songs.is_empty() {
        shelf_header(ui, crate::tr!("radio-recent"), None, None, false);
        note(ui, crate::tr!("radio-no-history"));
        if app.logged_in && pill(ui, crate::tr!("radio-load-history"), None, false).clicked() {
            app.actions.push(Action::Go(Page::Library(LibTab::History)));
        }
    } else {
        let cards: Vec<Card> = songs.iter().take(14).map(song_card).collect();
        row(app, ui, "radio-recent", crate::tr!("radio-recent"), crate::tr!("radio-start"), &cards);
    }
}

pub fn stats(app: &mut App, ui: &mut Ui) {
    column(ui, |ui| {
        page_title(ui, crate::tr!("nav-stats"));
        let Some(history) = app.history.as_ref().filter(|h| !h.is_empty()) else {
            note(ui, crate::tr!("stats-none"));
            if app.logged_in && pill(ui, crate::tr!("radio-load-history"), None, false).clicked() {
                app.actions.push(Action::Go(Page::Library(LibTab::History)));
            }
            return;
        };
        note(ui, crate::tr!("stats-intro"));
        let mut songs: HashMap<&str, (usize, &Track)> = HashMap::new();
        let mut artists: HashMap<&str, usize> = HashMap::new();
        for t in history.iter().filter(|t| !t.video) {
            songs.entry(t.id.as_str()).or_insert((0, t)).0 += 1;
            if let Some(a) = t.artists.first() {
                *artists.entry(a.name.as_str()).or_default() += 1;
            }
        }
        let minutes: u64 = history.iter().filter(|t| !t.video).map(|t| u64::from(t.duration.unwrap_or(0))).sum::<u64>() / 60;
        section_label(ui, crate::tr!("stats-totals"), None);
        settings_card(ui, |ui| {
            setting_row(ui, crate::tr!("stats-plays"), None, |ui| {
                ui.label(history.iter().filter(|t| !t.video).count().to_string());
            });
            super::pages::divider(ui);
            setting_row(ui, crate::tr!("stats-songs"), None, |ui| {
                ui.label(songs.len().to_string());
            });
            super::pages::divider(ui);
            setting_row(ui, crate::tr!("stats-artists"), None, |ui| {
                ui.label(artists.len().to_string());
            });
            super::pages::divider(ui);
            setting_row(ui, crate::tr!("stats-time"), None, |ui| {
                ui.label(crate::tr!("stats-hours", hours = format!("{:.1}", minutes as f64 / 60.0)));
            });
        });
        let mut top_artists: Vec<(&str, usize)> = artists.into_iter().collect();
        top_artists.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        section_label(ui, crate::tr!("stats-top-artists"), None);
        settings_card(ui, |ui| {
            for (i, (name, n)) in top_artists.iter().take(5).enumerate() {
                if i > 0 {
                    super::pages::divider(ui);
                }
                setting_row(ui, name, None, |ui| {
                    ui.label(crate::tr!("stats-times", count = *n));
                });
            }
        });
        let mut top_songs: Vec<(usize, &Track)> = songs.into_values().collect();
        top_songs.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.title.cmp(&b.1.title)));
        section_label(ui, crate::tr!("stats-top-songs"), None);
        settings_card(ui, |ui| {
            for (i, (n, t)) in top_songs.iter().take(5).enumerate() {
                if i > 0 {
                    super::pages::divider(ui);
                }
                setting_row(ui, &t.title, Some(&t.artist_line()), |ui| {
                    ui.label(crate::tr!("stats-times", count = *n));
                });
            }
        });
        ui.add_space(vec2(0.0, 0.0).y);
    });
}
