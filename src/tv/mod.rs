//! The TV screens. Every screen is a column of rows of things to choose, so one set of
//! rules moves the focus everywhere: up and down between rows, left and right along one,
//! OK to choose, Back to leave.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, unbounded};
use egui::{Align2, Color32, FontId, Key, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::audio::{self, AudioCmd, AudioEvent, AudioHandle};
use crate::backend::{Backend, Req, Resp};
use crate::lyrics::LyricsSet;
use crate::model::{self, Card, ShelfKind, Target, Track};
use crate::{theme, ytm};

const BG: Color32 = Color32::from_rgb(18, 18, 20);
const PILL: Color32 = Color32::from_rgb(44, 44, 48);
const INK: Color32 = Color32::from_rgb(245, 245, 247);
const SUB: Color32 = Color32::from_rgb(160, 160, 168);
const ACCENT: Color32 = Color32::from_rgb(250, 45, 72);
/// TVs may cut off the edges of the picture.
const SIDE: f32 = 40.0;
const TOP: f32 = 22.0;
const CARD: f32 = 132.0;

#[derive(Clone)]
enum Do {
    Tab(Tab),
    Open(Target),
    /// Play this list from this song.
    Play(Arc<Vec<Track>>, usize),
    Type(char),
    Erase,
    Search,
    Previous,
    Toggle,
    Next,
}

struct Item {
    title: String,
    sub: String,
    art: Option<String>,
    round: bool,
    act: Do,
}

enum Kind {
    Pills,
    Cards,
    Songs,
}

struct Row {
    heading: Option<String>,
    kind: Kind,
    items: Vec<Item>,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Home,
    Search,
    Playing,
}

enum Screen {
    Home,
    Search,
    Playing,
    /// An album, playlist or artist: its name and its rows.
    Page { title: String, rows: Vec<Row>, loading: bool },
}

pub fn run(options: eframe::NativeOptions, data: PathBuf) -> eframe::Result {
    eframe::run_native(
        "Rustle",
        options,
        Box::new(move |cc| {
            crate::i18n::init(None);
            let ctx = cc.egui_ctx.clone();
            theme::install_style(&ctx);
            theme::install_fonts(&ctx, "inter", &[]);

            static CTX: OnceLock<egui::Context> = OnceLock::new();
            let _ = CTX.set(ctx.clone());
            let wake = || {
                if let Some(c) = CTX.get() {
                    c.request_repaint();
                }
            };
            let (audio_tx, audio_rx) = unbounded();
            let audio = audio::spawn(if std::env::var_os("YTM_MUTE").is_some() { 0.0 } else { 1.0 }, true, None, audio_tx, wake);
            let (tx, rx) = unbounded();
            let backend = Backend::new(data, tx, audio.clone(), Arc::new(wake))?;
            egui_extras::install_image_loaders(&ctx);
            ctx.add_bytes_loader(Arc::new(crate::images::HttpImages::new(backend.clone())));
            backend.request(Req::Home(None));
            Ok(Box::new(App::new(backend, audio, rx, audio_rx)))
        }),
    )
}

struct App {
    backend: Backend,
    audio: AudioHandle,
    rx: Receiver<Resp>,
    audio_rx: Receiver<AudioEvent>,

    stack: Vec<Screen>,
    home: Vec<Row>,
    home_failed: Option<String>,
    query: String,
    results: Vec<Row>,
    searching: bool,

    /// Focused row, and the focused thing in each row (kept when leaving the row).
    row: usize,
    cols: HashMap<usize, usize>,
    scroll: f32,

    queue: Vec<Track>,
    at: usize,
    generation: u64,
    loading_song: bool,
    lyrics: Option<(String, LyricsSet)>,
    load: u64,
    message: Option<(String, Instant)>,
    script: Script,
}

impl App {
    fn new(backend: Backend, audio: AudioHandle, rx: Receiver<Resp>, audio_rx: Receiver<AudioEvent>) -> Self {
        Self {
            backend,
            audio,
            rx,
            audio_rx,
            stack: vec![Screen::Home],
            home: Vec::new(),
            home_failed: None,
            query: String::new(),
            results: Vec::new(),
            searching: false,
            row: 1,
            cols: HashMap::new(),
            scroll: 0.0,
            queue: Vec::new(),
            at: 0,
            generation: 0,
            loading_song: false,
            lyrics: None,
            load: 0,
            message: None,
            script: Script::from_env(),
        }
    }

    fn go(&mut self, screen: Screen) {
        self.stack.push(screen);
        self.row = 1;
        self.cols.clear();
        self.scroll = 0.0;
    }

    fn back(&mut self) -> bool {
        if self.stack.len() < 2 {
            return false;
        }
        self.stack.pop();
        self.row = 1;
        self.cols.clear();
        self.scroll = 0.0;
        true
    }

    fn play(&mut self, queue: Vec<Track>, at: usize) {
        self.queue = queue;
        self.start(at);
    }

    fn start(&mut self, at: usize) {
        let Some(track) = self.queue.get(at).cloned() else { return };
        self.at = at;
        self.generation += 1;
        self.loading_song = true;
        self.audio.status.wanted_gen.store(self.generation, Ordering::Relaxed);
        self.audio.send(AudioCmd::Stop);
        self.backend.request(Req::Play { video_id: track.id.clone(), generation: self.generation, at: Duration::ZERO, report: false, song_of: None, song: None });
        self.backend.request(Req::Lyrics(track.clone()));
        // Nearly at the end of the list: more like this one.
        if at + 2 >= self.queue.len() {
            self.backend.request(Req::Radio { seed: track.id, song_of: None, smart: false });
        }
    }

    fn next(&mut self) {
        if self.at + 1 < self.queue.len() {
            self.start(self.at + 1);
        }
    }

    fn previous(&mut self) {
        if self.audio.status.position_smooth() > Duration::from_secs(4) || self.at == 0 {
            self.audio.send(AudioCmd::Seek(Duration::ZERO));
        } else {
            self.start(self.at - 1);
        }
    }

    fn toggle(&mut self) {
        if self.audio.status.playing.load(Ordering::Relaxed) {
            self.audio.send(AudioCmd::Pause);
        } else {
            self.audio.send(AudioCmd::Resume);
        }
    }

    fn choose(&mut self, act: Do) {
        match act {
            Do::Tab(tab) => {
                let screen = match tab {
                    Tab::Home => Screen::Home,
                    Tab::Search => Screen::Search,
                    Tab::Playing => Screen::Playing,
                };
                self.stack = vec![Screen::Home];
                if tab != Tab::Home {
                    self.stack.push(screen);
                }
                self.row = 1;
                self.cols.clear();
                self.scroll = 0.0;
            }
            Do::Play(tracks, at) => {
                self.play(tracks.to_vec(), at);
                self.go(Screen::Playing);
            }
            Do::Open(Target::Song(track)) => {
                self.play(vec![track], 0);
                self.go(Screen::Playing);
            }
            Do::Open(target) => {
                self.load += 1;
                match target {
                    Target::Album(id) => self.backend.request(Req::Album { id, load: self.load }),
                    Target::Playlist(id) => self.backend.request(Req::Playlist { id, load: self.load, stream: false }),
                    Target::Artist(id) => self.backend.request(Req::Artist(id)),
                    Target::Song(_) => {}
                }
                self.go(Screen::Page { title: String::new(), rows: Vec::new(), loading: true });
            }
            Do::Type(c) => self.query.push(c),
            Do::Erase => {
                self.query.pop();
            }
            Do::Search => {
                if !self.query.trim().is_empty() {
                    self.searching = true;
                    self.results.clear();
                    self.backend.request(Req::Search(self.query.trim().to_owned()));
                }
            }
            Do::Previous => self.previous(),
            Do::Toggle => self.toggle(),
            Do::Next => self.next(),
        }
    }

    fn receive(&mut self) {
        while let Ok(resp) = self.rx.try_recv() {
            match resp {
                Resp::Home(page) => {
                    // The focus starts on the first thing to play, not on the tabs.
                    if self.home.is_empty() && self.stack.len() == 1 {
                        self.row = 1;
                    }
                    self.home = home_rows(&page);
                    self.home_failed = None;
                }
                Resp::Search(found) => {
                    self.searching = false;
                    self.results = [
                        (!found.tracks.is_empty()).then(|| songs_row("Songs", found.tracks)),
                        cards_row("Albums", &found.albums),
                        cards_row("Artists", &found.artists),
                        cards_row("Playlists", &found.playlists),
                    ]
                    .into_iter()
                    .flatten()
                    .collect();
                }
                Resp::Collection { load, c, .. } if load == self.load => {
                    if let Some(Screen::Page { title, rows, loading }) = self.stack.last_mut() {
                        *title = c.title;
                        *rows = song_list(c.tracks);
                        *loading = false;
                        self.row = 1;
                    }
                }
                Resp::Artist(page) => {
                    if let Some(Screen::Page { title, rows, loading }) = self.stack.last_mut()
                        && *loading
                    {
                        *title = page.name;
                        *rows = song_list(page.top);
                        *loading = false;
                        self.row = 1;
                    }
                }
                Resp::Radio { seed, tracks, .. } => {
                    if self.queue.iter().any(|t| t.id == seed) {
                        for t in tracks {
                            if !self.queue.iter().any(|q| q.id == t.id) {
                                self.queue.push(t);
                            }
                        }
                    }
                }
                Resp::Lyrics { video_id, lyrics } => {
                    if self.queue.get(self.at).is_some_and(|t| t.id == video_id) {
                        self.lyrics = Some((video_id, lyrics));
                    }
                }
                Resp::PlayError { generation, msg, .. } if generation == self.generation => {
                    self.loading_song = false;
                    self.message = Some((msg, Instant::now()));
                }
                Resp::Error(msg) => {
                    if self.home.is_empty() {
                        self.home_failed = Some(msg.clone());
                    }
                    self.searching = false;
                    self.message = Some((msg, Instant::now()));
                }
                Resp::Offline => {
                    self.home_failed = Some("Can't reach YouTube Music. Check the connection.".to_owned());
                    self.searching = false;
                    self.message = self.home_failed.clone().map(|m| (m, Instant::now()));
                }
                _ => {}
            }
        }
        while let Ok(event) = self.audio_rx.try_recv() {
            match event {
                AudioEvent::Finished { generation } if generation == self.generation => self.next(),
                AudioEvent::Error(msg) => self.message = Some((msg, Instant::now())),
                _ => {}
            }
        }
        if self.audio.status.playing.load(Ordering::Relaxed) {
            self.loading_song = false;
        }
    }

    /// The rows of the screen being shown. The first is always the tabs.
    fn rows(&self) -> Vec<Row> {
        let pill = |title: &str, act: Do| Item { title: title.to_owned(), sub: String::new(), art: None, round: false, act };
        let mut tabs = vec![pill("Listen Now", Do::Tab(Tab::Home)), pill("Search", Do::Tab(Tab::Search))];
        if !self.queue.is_empty() {
            tabs.push(pill("Now Playing", Do::Tab(Tab::Playing)));
        }
        let mut rows = vec![Row { heading: None, kind: Kind::Pills, items: tabs }];
        match self.stack.last().unwrap_or(&Screen::Home) {
            Screen::Home => rows.extend(self.home.iter().map(Row::copy)),
            Screen::Search => {
                for line in ["abcdefghijklm", "nopqrstuvwxyz", "0123456789"] {
                    rows.push(Row { heading: None, kind: Kind::Pills, items: line.chars().map(|c| pill(&c.to_string(), Do::Type(c))).collect() });
                }
                rows.push(Row { heading: None, kind: Kind::Pills, items: vec![pill("Space", Do::Type(' ')), pill("Delete", Do::Erase), pill("Search", Do::Search)] });
                rows.extend(self.results.iter().map(Row::copy));
            }
            Screen::Playing => {
                let playing = self.audio.status.playing.load(Ordering::Relaxed);
                rows.push(Row { heading: None, kind: Kind::Pills, items: vec![pill("Previous", Do::Previous), pill(if playing { "Pause" } else { "Play" }, Do::Toggle), pill("Next", Do::Next)] });
            }
            Screen::Page { rows: page, .. } => rows.extend(page.iter().map(Row::copy)),
        }
        rows
    }

    fn keys(&mut self, ui: &Ui, rows: &[Row]) {
        let mut pressed: Vec<Key> = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, pressed: true, .. } => Some(*key),
                    _ => None,
                })
                .collect()
        });
        pressed.extend(self.script.keys(ui.ctx()));
        for key in pressed {
            self.row = self.row.min(rows.len().saturating_sub(1));
            let col = *self.cols.get(&self.row).unwrap_or(&0);
            let len = rows.get(self.row).map_or(0, |r| r.items.len());
            match key {
                Key::ArrowUp => self.row = self.row.saturating_sub(1),
                Key::ArrowDown if self.row + 1 < rows.len() => self.row += 1,
                Key::ArrowLeft => {
                    self.cols.insert(self.row, col.saturating_sub(1));
                }
                Key::ArrowRight if col + 1 < len => {
                    self.cols.insert(self.row, col + 1);
                }
                Key::Enter | Key::Space => {
                    if let Some(item) = rows.get(self.row).and_then(|r| r.items.get(col.min(len.saturating_sub(1)))) {
                        self.choose(item.act.clone());
                        // The screen may be another one now: the keys left are for it.
                        return;
                    }
                }
                Key::MediaPlayPause => self.toggle(),
                Key::Escape | Key::Backspace | Key::BrowserBack => {
                    if !self.back() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    return;
                }
                _ => {}
            }
        }
    }

    fn draw_rows(&mut self, ui: &mut Ui, rows: &[Row], area: Rect) {
        // Where each row starts, and how tall it is.
        let mut tops = Vec::with_capacity(rows.len());
        let mut y = 0.0;
        for row in rows {
            let head = if row.heading.is_some() { 30.0 } else { 0.0 };
            let height = head + row.height();
            tops.push((y, height));
            y += height + 10.0;
        }
        // Keep the focused row in view, gliding there.
        if let Some(&(top, height)) = tops.get(self.row) {
            let want = if self.row <= 1 { 0.0 } else { (top + height / 2.0 - area.height() / 2.0).max(0.0) };
            let t = (ui.input(|i| i.stable_dt).min(0.05) * 12.0).min(1.0);
            self.scroll += (want - self.scroll) * t;
            if (want - self.scroll).abs() > 0.5 {
                ui.ctx().request_repaint();
            }
        }
        let painter = ui.painter().with_clip_rect(area);
        for (n, row) in rows.iter().enumerate() {
            let (top, height) = tops[n];
            let mut y = area.top() + top - self.scroll;
            if y > area.bottom() || y + height < area.top() {
                continue;
            }
            if let Some(h) = &row.heading {
                painter.text(pos2(area.left(), y + 12.0), Align2::LEFT_CENTER, h, theme::bold(18.0), INK);
                y += 30.0;
            }
            let col = (*self.cols.get(&n).unwrap_or(&0)).min(row.items.len().saturating_sub(1));
            let focused_row = n == self.row;
            match row.kind {
                Kind::Pills => {
                    let mut x = area.left();
                    for (i, item) in row.items.iter().enumerate() {
                        let width = (painter.layout_no_wrap(item.title.clone(), theme::semibold(14.0), INK).size().x + 28.0).max(36.0);
                        let r = Rect::from_min_size(pos2(x, y + 2.0), vec2(width, 32.0));
                        let on = focused_row && i == col;
                        painter.rect_filled(r, 16.0, if on { INK } else { PILL });
                        painter.text(r.center(), Align2::CENTER_CENTER, &item.title, theme::semibold(14.0), if on { BG } else { INK });
                        x += width + 8.0;
                    }
                }
                Kind::Songs => {
                    for item in &row.items {
                        let r = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), 46.0));
                        if focused_row {
                            painter.rect_filled(r, 10.0, PILL);
                            painter.rect_stroke(r, 10.0, Stroke::new(2.0, INK), StrokeKind::Inside);
                        }
                        let art = Rect::from_min_size(r.min + vec2(8.0, 5.0), vec2(36.0, 36.0));
                        picture(ui, &painter, art, item, 6.0);
                        let width = r.width() - 70.0;
                        line(&painter, pos2(art.right() + 12.0, r.top() + 15.0), &item.title, theme::semibold(14.0), INK, width);
                        line(&painter, pos2(art.right() + 12.0, r.top() + 33.0), &item.sub, theme::regular(12.0), SUB, width);
                    }
                }
                Kind::Cards => {
                    let step = CARD + 14.0;
                    // Keep the focused card on screen.
                    let first = (col as f32 * step + CARD - area.width()).max(0.0);
                    for (i, item) in row.items.iter().enumerate() {
                        let x = area.left() + i as f32 * step - first;
                        if x + CARD < area.left() - step || x > area.right() {
                            continue;
                        }
                        let r = Rect::from_min_size(pos2(x, y + 4.0), vec2(CARD, CARD));
                        let on = focused_row && i == col;
                        let round = if item.round { CARD / 2.0 } else { 10.0 };
                        picture(ui, &painter, r, item, round);
                        if on {
                            painter.rect_stroke(r.expand(3.0), round + 3.0, Stroke::new(3.0, INK), StrokeKind::Outside);
                        }
                        line(&painter, pos2(x, r.bottom() + 16.0), &item.title, theme::semibold(13.0), if on { INK } else { INK.gamma_multiply(0.85) }, CARD);
                        line(&painter, pos2(x, r.bottom() + 34.0), &item.sub, theme::regular(11.0), SUB, CARD);
                    }
                }
            }
        }
    }

    fn draw_playing(&mut self, ui: &mut Ui, rows: &[Row], screen: Rect) {
        let Some(track) = self.queue.get(self.at).cloned() else { return };
        let art_side = 250.0;
        let art = Rect::from_min_size(pos2(SIDE + 20.0, 76.0), vec2(art_side, art_side));
        let url = model::pick(&track.thumbs, 256).map(|u| model::sized(u, 544));
        let item = Item { title: String::new(), sub: String::new(), art: url, round: false, act: Do::Toggle };
        let painter = ui.painter().clone();
        picture(ui, &painter, art, &item, 14.0);
        line(&painter, pos2(art.left(), art.bottom() + 22.0), &track.title, theme::bold(20.0), INK, art_side);
        line(&painter, pos2(art.left(), art.bottom() + 46.0), &track.artist_line(), theme::regular(14.0), SUB, art_side);

        let at = self.audio.status.position_smooth();
        let total = self.audio.status.duration_ms.load(Ordering::Relaxed) as f32 / 1000.0;
        let total = if total > 0.0 { total } else { track.duration.unwrap_or(0) as f32 };
        let bar = Rect::from_min_size(pos2(art.left(), art.bottom() + 66.0), vec2(art_side, 6.0));
        painter.rect_filled(bar, 3.0, PILL);
        if total > 0.0 {
            let part = (at.as_secs_f32() / total).clamp(0.0, 1.0);
            painter.rect_filled(Rect::from_min_size(bar.min, vec2(art_side * part, 6.0)), 3.0, INK);
        }
        painter.text(bar.left_bottom() + vec2(0.0, 12.0), Align2::LEFT_CENTER, clock(at.as_secs()), theme::regular(11.0), SUB);
        painter.text(bar.right_bottom() + vec2(0.0, 12.0), Align2::RIGHT_CENTER, clock(total as u64), theme::regular(11.0), SUB);

        // Previous, Play or Pause, Next.
        if let Some(buttons) = rows.get(1) {
            let col = *self.cols.get(&1).unwrap_or(&1);
            self.cols.entry(1).or_insert(1);
            let y = bar.bottom() + 28.0;
            let width = (art_side - 16.0) / 3.0;
            for (i, button) in buttons.items.iter().enumerate() {
                let r = Rect::from_min_size(pos2(art.left() + i as f32 * (width + 8.0), y), vec2(width, 34.0));
                let on = self.row == 1 && i == col;
                painter.rect_filled(r, 17.0, if on { INK } else { PILL });
                painter.text(r.center(), Align2::CENTER_CENTER, &button.title, theme::semibold(13.0), if on { BG } else { INK });
            }
        }

        // The words, the sung line brightest.
        let words = Rect::from_min_max(pos2(art.right() + 50.0, 70.0), pos2(screen.right() - SIDE, screen.bottom() - 20.0));
        let lyrics = self.lyrics.as_ref().filter(|(id, _)| *id == track.id).and_then(|(_, set)| set.sources.first());
        let clip = painter.with_clip_rect(words);
        match lyrics {
            Some(lyrics) if !lyrics.lines.is_empty() => {
                let ms = at.as_millis() as i32;
                let synced = lyrics.lines.iter().any(|l| l.start > 0);
                let now = if synced { lyrics.lines.iter().rposition(|l| l.start <= ms).unwrap_or(0) } else { 0 };
                let mut y = words.top() + words.height() * 0.3;
                for (i, l) in lyrics.lines.iter().enumerate().skip(now) {
                    let colour = if i == now && synced { INK } else { INK.gamma_multiply(0.35) };
                    let galley = clip.layout(l.text.clone(), theme::bold(24.0), colour, words.width());
                    let height = galley.size().y;
                    clip.galley(pos2(words.left(), y), galley, colour);
                    y += height + 18.0;
                    if y > words.bottom() {
                        break;
                    }
                }
            }
            _ => {
                let text = if self.loading_song { "Loading\u{2026}" } else { "No lyrics for this song" };
                clip.text(words.center(), Align2::CENTER_CENTER, text, theme::semibold(16.0), SUB);
            }
        }
        if self.audio.status.playing.load(Ordering::Relaxed) {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.receive();
        let rows = self.rows();
        self.keys(ui, &rows);
        let rows = self.rows();
        self.row = self.row.min(rows.len().saturating_sub(1));

        let screen = ui.max_rect();
        ui.painter().rect_filled(screen, 0.0, BG);
        let painter = ui.painter().clone();
        painter.text(pos2(screen.right() - SIDE, TOP + 18.0), Align2::RIGHT_CENTER, "Rustle", theme::bold(18.0), ACCENT);

        // The tabs stay put.
        let tabs = Rect::from_min_size(pos2(SIDE, TOP), vec2(screen.width() - 2.0 * SIDE, 36.0));
        let focus = self.row;
        let scroll = self.scroll;
        {
            self.row = if focus == 0 { 0 } else { usize::MAX };
            self.scroll = 0.0;
            self.draw_rows(ui, &rows[..1], tabs);
            self.row = focus;
            self.scroll = scroll;
        }

        if matches!(self.stack.last(), Some(Screen::Playing)) {
            self.draw_playing(ui, &rows, screen);
        } else {
            let mut top = TOP + 50.0;
            let heading = match self.stack.last() {
                Some(Screen::Search) if self.query.is_empty() => Some(("Type a song or artist".to_owned(), SUB)),
                Some(Screen::Search) => Some((self.query.clone(), INK)),
                Some(Screen::Page { title, .. }) => Some((title.clone(), INK)),
                _ => None,
            };
            if let Some((text, colour)) = heading {
                line(&painter, pos2(SIDE, top + 12.0), &text, theme::bold(22.0), colour, screen.width() - 2.0 * SIDE);
                top += 34.0;
            }
            let area = Rect::from_min_max(pos2(SIDE, top), pos2(screen.right() - SIDE, screen.bottom()));
            // Row 0 is drawn above; the rest scroll under it.
            let shift = self.row.checked_sub(1);
            let cols = std::mem::take(&mut self.cols);
            self.cols = cols.iter().filter_map(|(&r, &c)| r.checked_sub(1).map(|r| (r, c))).collect();
            self.row = shift.unwrap_or(usize::MAX);
            self.draw_rows(ui, &rows[1..], area);
            self.cols = cols;
            self.row = focus;

            let waiting = match self.stack.last() {
                Some(Screen::Home) if self.home.is_empty() => Some(self.home_failed.clone().unwrap_or_else(|| "Loading\u{2026}".to_owned())),
                Some(Screen::Page { loading: true, .. }) => Some("Loading\u{2026}".to_owned()),
                Some(Screen::Search) if self.searching => Some("Searching\u{2026}".to_owned()),
                _ => None,
            };
            if let Some(text) = waiting {
                painter.text(pos2(screen.center().x, screen.bottom() - 120.0), Align2::CENTER_CENTER, text, theme::semibold(16.0), SUB);
            }
        }

        if let Some((text, since)) = &self.message
            && since.elapsed() < Duration::from_secs(5)
        {
            let galley = painter.layout(text.clone(), theme::semibold(13.0), INK, screen.width() * 0.7);
            let r = Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 40.0), galley.size() + vec2(32.0, 16.0));
            painter.rect_filled(r, 12.0, PILL);
            painter.galley(r.min + vec2(16.0, 8.0), galley, INK);
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
    }
}

impl Item {
    fn copy(&self) -> Self {
        Self { title: self.title.clone(), sub: self.sub.clone(), art: self.art.clone(), round: self.round, act: self.act.clone() }
    }
}

impl Row {
    fn copy(&self) -> Self {
        let kind = match self.kind {
            Kind::Pills => Kind::Pills,
            Kind::Cards => Kind::Cards,
            Kind::Songs => Kind::Songs,
        };
        Self { heading: self.heading.clone(), kind, items: self.items.iter().map(Item::copy).collect() }
    }

    /// Without its heading.
    fn height(&self) -> f32 {
        match self.kind {
            Kind::Pills => 36.0,
            Kind::Cards => CARD + 46.0,
            Kind::Songs => 46.0,
        }
    }
}

fn card_item(card: &Card) -> Item {
    Item {
        title: card.title.clone(),
        sub: card.subtitle.clone(),
        art: model::pick(&card.thumbs, 200).map(|u| model::sized(u, 300)),
        round: card.round,
        act: Do::Open(card.target.clone()),
    }
}

fn track_item(tracks: &Arc<Vec<Track>>, i: usize) -> Item {
    let t = &tracks[i];
    Item {
        title: t.title.clone(),
        sub: t.artist_line(),
        art: model::pick(&t.thumbs, 100).map(|u| model::sized(u, 300)),
        round: false,
        act: Do::Play(tracks.clone(), i),
    }
}

fn cards_row(heading: &str, cards: &[Card]) -> Option<Row> {
    (!cards.is_empty()).then(|| Row { heading: Some(heading.to_owned()), kind: Kind::Cards, items: cards.iter().map(card_item).collect() })
}

/// Songs side by side, as cards.
fn songs_row(heading: &str, tracks: Vec<Track>) -> Row {
    let tracks = Arc::new(tracks);
    Row { heading: Some(heading.to_owned()), kind: Kind::Cards, items: (0..tracks.len()).map(|i| track_item(&tracks, i)).collect() }
}

/// Songs one under another.
fn song_list(tracks: Vec<Track>) -> Vec<Row> {
    let tracks = Arc::new(tracks);
    (0..tracks.len()).map(|i| Row { heading: None, kind: Kind::Songs, items: vec![track_item(&tracks, i)] }).collect()
}

fn home_rows(page: &ytm::HomePage) -> Vec<Row> {
    page.shelves
        .iter()
        .filter_map(|s| match &s.kind {
            ShelfKind::Cards(cards) => cards_row(&s.title, cards),
            ShelfKind::Songs { tracks, .. } => (!tracks.is_empty()).then(|| songs_row(&s.title, tracks.clone())),
        })
        .collect()
}

fn picture(ui: &mut Ui, painter: &egui::Painter, rect: Rect, item: &Item, round: f32) {
    painter.rect_filled(rect, round, PILL);
    if let Some(url) = &item.art
        && painter.clip_rect().intersects(rect)
    {
        let clip = painter.clip_rect().intersect(ui.clip_rect());
        let was = ui.clip_rect();
        ui.set_clip_rect(clip);
        egui::Image::new(url.as_str()).corner_radius(round).show_loading_spinner(false).paint_at(ui, rect);
        ui.set_clip_rect(was);
    }
}

/// One line of text, cut with an ellipsis where it runs out of room.
fn line(painter: &egui::Painter, left_center: egui::Pos2, text: &str, font: FontId, colour: Color32, width: f32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, colour);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let galley = painter.layout_job(job);
    painter.galley(left_center - vec2(0.0, galley.size().y / 2.0), galley, colour);
}

fn clock(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Test runs: `YTM_TV_SCRIPT="4:down;5:ok;9:shot:home;10:quit"` (seconds, then a remote
/// button, a picture saved in `YTM_SCRIPT_DIR`, or quit).
struct Script {
    steps: Vec<(f32, String)>,
    started: Instant,
}

impl Script {
    fn from_env() -> Self {
        let text = std::env::var("YTM_TV_SCRIPT").unwrap_or_default();
        let mut steps: Vec<(f32, String)> = text.split(';').filter_map(|s| s.split_once(':').and_then(|(t, what)| Some((t.trim().parse().ok()?, what.trim().to_owned())))).collect();
        steps.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self { steps, started: Instant::now() }
    }

    /// The buttons due now.
    fn keys(&mut self, ctx: &egui::Context) -> Vec<Key> {
        let mut keys = Vec::new();
        if self.steps.is_empty() {
            return keys;
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        // One step a frame, so each is seen drawn.
        if self.steps.first().is_some_and(|s| s.0 <= self.started.elapsed().as_secs_f32()) {
            let (_, what) = self.steps.remove(0);
            match what.as_str() {
                "up" => keys.push(Key::ArrowUp),
                "down" => keys.push(Key::ArrowDown),
                "left" => keys.push(Key::ArrowLeft),
                "right" => keys.push(Key::ArrowRight),
                "ok" => keys.push(Key::Enter),
                "back" => keys.push(Key::Escape),
                "quit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                other => {
                    if let Some(name) = other.strip_prefix("shot:") {
                        let dir = std::env::var_os("YTM_SCRIPT_DIR").map(PathBuf::from).unwrap_or_default();
                        let path = dir.join(format!("{name}.png"));
                        ctx.request_screenshot(move |image| {
                            let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                            if let Err(e) = image::save_buffer(&path, &bytes, image.width() as u32, image.height() as u32, image::ColorType::Rgba8) {
                                log::warn!("screenshot: {e}");
                            }
                        });
                    }
                }
            }
        }
        keys
    }
}
