use super::*;
use gtk::{
    glib,
    prelude::*,
    Orientation::{Horizontal as H, Vertical as D},
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, BufReader},
    path::PathBuf,
    sync::mpsc::{channel, Sender},
    thread,
    time::{Duration, Instant},
};
#[path = "deck.rs"]
mod deck;
#[path = "catalog.rs"]
mod catalog;
#[path = "extras.rs"]
mod extras;
#[path = "fade.rs"]
mod fade;
#[cfg(not(windows))]
#[path = "mpris.rs"]
mod mpris;
#[path = "queue.rs"]
mod queue;
#[path = "studio.rs"]
mod studio;
type Tx = Sender<Event>;
enum Event {
    Category(usize), SearchBack,
    Query(String,bool), SearchResult(u64,Result<Vec<V>,String>),
    OptionSet(&'static str, bool),
    TimedText(u64,R),
    Import,
    Imported(String, bool),
    Replay(V),
    Tune(u32, u32),
    Tuned(String, u32, u32, bool),
    Duck(u64, bool),
    Updates,
    Notice(String),
    Thumb(String, Option<(glib::Bytes, bool, i32)>),
    Water(bool),
    IslandVote(String, i64),
    RemoteVolume(f64),
    RemoteStop,
    Vote(i64),
    Votes(u64, String, i64, R),
    Sleep(u64),
    Seek(f64),
    Volume(f64),
    Setting(&'static str, f64),
    Load(&'static str, String),
    BrowseLikes,
    ShowWave,
    Likes(u64, R),
    Rows(u64, R),
    Play(usize, bool),
    Found(u64, usize, R),
    Prepared(u64, usize, R),
    More(u64, R),

    Next,
    Prev,
    Toggle,
    Login,
    Code(String),
    Auth(Option<String>),
    Select(String),
    VoiceOn(bool),
    Heard(u64, String),
    SwitchWater,
    SwitchVoice,
    Art(String, Vec<u8>),
}
use Event::*;
fn strv(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
fn artwork_url(raw: &str, size: &str) -> Option<String> {
    let raw = raw.trim();
    let bare = raw.strip_prefix("https://").or_else(||raw.strip_prefix("http://"))
        .or_else(||raw.strip_prefix("//")).unwrap_or(raw);
    let (host,path) = bare.split_once('/')?;
    if !matches!(host, "avatars.yandex.net" | "music-avatars.music.yandex.net")
        || path.is_empty() || path.contains(['{','}', ' ']) { return None; }
    Some(format!("https://{host}/{}", path.replace("%%",size)))
}

#[test]
fn cover_hosts_and_sizes() {
    for host in ["avatars.yandex.net", "music-avatars.music.yandex.net"] {
        for prefix in ["", "//", "http://", "https://"] {
            let raw = format!("{prefix}{host}/get-music-content/175191/b5446ac8.a.8705586-1/%%");
            for size in ["100x100","400x400"] {
                let url = artwork_url(&raw,size).unwrap();
                assert_eq!(url,format!("https://{host}/get-music-content/175191/b5446ac8.a.8705586-1/{size}"));
            }
        }
    }
    for raw in ["https://", "avatars.yandex.net.invalid/%%", "https://avatars.yandex.net@invalid/%%"] {
        assert!(artwork_url(raw,"400x400").is_none());
    }
}

fn key(t: &V) -> String {
    t[2].as_str()
        .map(String::from)
        .unwrap_or_else(|| t[2].to_string())
}
fn sig(t: &V) -> String {
    let title = strv(&t[0]).to_lowercase();
    let title = title
        .split(" - remaster")
        .next()
        .unwrap()
        .split(" (remaster")
        .next()
        .unwrap();
    format!(
        "{:x}",
        Sha256::digest(format!("{}|{}", norm(&json!(title)), norm(&t[1])))
    )
}
const HISTORY_LIMIT: usize = 300;
const WAVE_AHEAD: usize = 24;
const PREPARE_AHEAD: usize = 6;

fn needs_wave_rows(len: usize, current: Option<usize>, preview: bool) -> bool {
    if len == 0 { return false; }
    match current {
        Some(i) => len.saturating_sub(i + 1) < WAVE_AHEAD,
        None => preview && len < WAVE_AHEAD,
    }
}

#[test]
fn wave_lookahead() {
    assert!(!needs_wave_rows(0, None, true));
    assert!(needs_wave_rows(4, None, true));
    assert!(!needs_wave_rows(24, None, true));
    assert!(!needs_wave_rows(4, None, false));
    assert!(needs_wave_rows(1, Some(0), false));
    assert!(!needs_wave_rows(30, Some(5), false));
    assert!(needs_wave_rows(30, Some(6), false));
}

fn identities(title: &str, artist: &str, id: &str) -> Vec<String> {
    let mut ids = Vec::new();
    if !id.is_empty() && id != "null" {
        ids.push(format!("ya:{}", id.split(':').next().unwrap()));
    }
    if title.is_empty() || artist.is_empty() {
        return ids;
    }
    ids.push(sig(&json!([title, artist])));
    let mut base = title.to_lowercase().replace(['–', '—'], "-");
    for marker in [
        " (feat.",
        " [feat.",
        " feat. ",
        " ft. ",
        " (remaster",
        " [remaster",
        " - remaster",
        " (radio edit)",
        " (album version)",
        " (single version)",
        " (original mix)",
    ] {
        if let Some(i) = base.find(marker) {
            base.truncate(i);
        }
    }
    let artists = artist
        .split(", ")
        .chain(artist.split_once(" feat. ").map(|(a, _)| a));
    for name in artists {
        if !name.is_empty() {
            let hash = sig(&json!([base, name]));
            if !ids.contains(&hash) {
                ids.push(hash);
            }
        }
    }
    ids
}
fn keys(t: &V, id: &str) -> Vec<String> {
    let mut k = identities(strv(&t[0]), strv(&t[1]), &key(t));
    if !strv(&t[5]).is_empty() {
        k.extend(identities(strv(&t[0]), strv(&t[5]), ""));
    }
    if !id.is_empty() {
        k.push(id.into());
    }
    k.sort_unstable();
    k.dedup();
    k
}
fn remember(history: &mut V, live: &V) {
    let h = history.as_array_mut().unwrap();
    let mut seen = std::collections::HashSet::new();
    // Older builds stored the same placeholder hash for every resumed song.
    let placeholder = sig(&json!(["На паузе", ""]));
    for entry in h.iter_mut().filter_map(V::as_array_mut) {
        entry.retain(|v| strv(v) != placeholder);
    }
    h.push(live.clone());
    h.reverse();
    h.retain(|entry| {
        let Some(keys) = entry.as_array() else {
            return false;
        };
        if keys.iter().any(|k| seen.contains(strv(k))) {
            return false;
        }
        seen.extend(
            keys.iter()
                .filter_map(V::as_str)
                .filter(|k| !k.is_empty())
                .map(String::from),
        );
        true
    });
    h.truncate(HISTORY_LIMIT);
    h.reverse();
}
fn fresh(rows: &[V], history: &V, cache: &V) -> Vec<V> {
    let mut seen: std::collections::HashSet<String> = history
        .as_array()
        .unwrap()
        .iter()
        .filter_map(V::as_array)
        .flatten()
        .filter_map(V::as_str)
        .map(String::from)
        .collect();
    rows.iter()
        .filter(|t| {
            let k = keys(t, strv(&cache[key(t)]));
            if k.iter().any(|s| seen.contains(s)) {
                false
            } else {
                seen.extend(k);
                true
            }
        })
        .cloned()
        .collect()
}
fn run(v: V) -> R {
    Player::default().run("", v)
}
#[cfg(test)]
fn wallet() -> String {
    extras::lookup(strv(&extras::accounts()["active"]))
}
fn btn(label: &str, tx: &Tx, f: impl Fn() -> Event + 'static) -> gtk::Button {
    let b = gtk::Button::with_label(label);
    let t = tx.clone();
    b.connect_clicked(move |_| {
        let _ = t.send(f());
    });
    b
}
fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class(class);
    l.set_xalign(0.);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l
}
fn transport_icon(button: &gtk::Button, paused: bool) {
    let icon = gtk::DrawingArea::new();
    icon.set_content_width(26);
    icon.set_content_height(26);
    icon.set_draw_func(move |_, c, width, height| {
        c.translate(width as f64 / 2., height as f64 / 2.);
        c.set_source_rgb(0.08, 0.086, 0.16);
        if paused {
            // Centre the triangle optically, allowing for the heavier left edge.
            c.move_to(-6., -9.);
            c.line_to(10., 0.);
            c.line_to(-6., 9.);
            c.close_path();
            c.set_line_join(gtk::cairo::LineJoin::Round);
            c.set_line_width(2.);
            let _ = c.stroke_preserve();
        } else {
            c.rectangle(-7., -9., 5., 18.);
            c.rectangle(2., -9., 5., 18.);
        }
        let _ = c.fill();
    });
    button.set_child(Some(&icon));
    button.update_property(&[gtk::accessible::Property::Label(if paused {
        "Воспроизвести"
    } else {
        "Пауза"
    })]);
}
fn vote_action(old: i64, choice: i64) -> (&'static str, i64) {
    match (old, choice) {
        (1, 1) => ("unlike", 0),
        (-1, -1) => ("undislike", 0),
        (_, 1) => ("like", 1),
        _ => ("dislike", -1),
    }
}
fn feedback(token: &str, track: &str, action: &str) -> R {
    let mut p = crate::command(crate::PYTHON)
        .arg("reactions.py")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let input = json!({"token":token,"track":track,"action":action});
    p.stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .map_err(|e| e.to_string())?;
    let result = p.wait_with_output().map_err(|e| e.to_string())?;
    serde_json::from_slice(&result.stdout)
        .map_err(|_| "Яндекс не подтвердил реакцию. Нажми ещё раз для обновления.".into())
}
struct App {
    studio: studio::Studio,
    votes: V,
    vote_job: u64,
    busy: bool,
    track: String,
    like: gtk::Button,
    dislike: gtk::Button,
    sleeping: bool,
    restore: Option<f64>,
    deadline: Option<Instant>,
    timer: gtk::MenuButton,
    volume_slider: gtk::Scale,
    tx: Tx,
    cfg: V,
    path: PathBuf,
    token: String,
    mode: &'static str,
    preview: bool,
    likes_view: Option<Vec<V>>,
    browse_id: u64,
    search_rows: Option<Vec<V>>,
    search_id:u64,
    catalog: catalog::Catalog,
    query: gtk::Entry,
    rows: Vec<V>,
    idx: Option<usize>,
    generation: u64,
    job: u64,
    last: String,
    glass: gtk::CssProvider,
    fade: fade::Fade,
    audio: audio::Audio,
    active: bool,
    paused: bool,
    badge: gtk::Label,
    pending: V,
    queue: std::collections::VecDeque<(usize, V)>,
    preparing: bool,
    refilling: bool,
    retry_at: Instant,
    refill_at: Instant,
    waiting: bool,
    live: V,

    art: String,
    tries: usize,
    list: gtk::ListView,
    title: gtk::Label,
    artist: gtk::Label,
    status: gtk::Label,
    heading: gtk::Label,
    progress: gtk::ProgressBar,
    timing: gtk::Label,
    cover: deck::Deck,
    scroll: gtk::ScrolledWindow,
    thumbs: queue::Thumbs,
    count: gtk::Label,
    end: gtk::Label,
    toggle: gtk::Button,
    login: gtk::MenuButton,
    profile: String,
    source: gtk::Entry,
    water: gtk::ToggleButton,
    mic: gtk::ToggleButton,
    voice: extras::Voice,
    code: gtk::Button,
}
impl App {
    fn buttons(&self) {
        let enabled = !self.track.is_empty() && !self.busy && !self.token.is_empty();
        let rating = self.votes[&self.track].as_i64().unwrap_or(0);
        for (button, value) in [(&self.like, 1), (&self.dislike, -1)] {
            button.set_sensitive(enabled);
            studio::reaction(button, value == 1, rating == value);
            if rating == value {
                button.add_css_class("rated")
            } else {
                button.remove_css_class("rated")
            }
        }
    }
    fn vote(&mut self, choice: i64) {
        if self.token.is_empty() || self.busy || choice != 0 && self.track.is_empty() {
            return;
        }
        self.busy = true;
        if choice != 0 {
            self.status.set_text("Синхронизация с Яндекс Музыкой…");
        }
        self.buttons();
        self.vote_job += 1;
        let (tx, seq, token) = (self.tx.clone(), self.vote_job, self.token.clone());
        let (id, action, new) = if choice == 0 || self.votes.is_null() {
            (String::new(), "read", 0)
        } else {
            let (action, new) = vote_action(self.votes[&self.track].as_i64().unwrap_or(0), choice);
            (self.track.clone(), action, new)
        };
        thread::spawn(move || {
            let r = feedback(&token, &id, action);
            let _ = tx.send(Votes(seq, id, new, r));
        });
    }
    fn save(&self) {
        let tmp = self.path.with_extension("tmp");
        if fs::write(&tmp, self.cfg.to_string()).is_ok() {
            let _ = fs::rename(tmp, &self.path);
        }
    }
    fn load(&mut self, mode: &'static str, q: String) {
        if self.token.is_empty() {
            self.status.set_text("Для этого войди в Яндекс");
            return;
        }

        let silent = mode == "refresh";
        self.preview = mode == "preview";
        let mode = if self.preview { "wave" } else { mode };
        let mode = if silent { "sync" } else { mode };
        if !silent {
            if mode!="wave" || self.search_rows.is_none(){self.studio.pages.set_visible_child_name("list");}
            if mode != "wave" {
                self.likes_view = None;
            }
            self.reset_queue();

            self.status.set_text("Загружаю музыку…");
            self.mode = mode;
            self.idx = None;
            self.rows.clear();
            self.draw();
        }
        if mode == "sync" {
            self.source.set_text(&q);
            self.cfg["source"] = json!(q);
            self.save()
        }
        self.generation += 1;
        let (tx, seq, token, mut cursor, mut hist, cache) = (
            self.tx.clone(),
            self.generation,
            self.token.clone(),
            self.last.clone(),
            self.cfg["history"].clone(),
            self.cfg["cache"].clone(),
        );
        hist.as_array_mut().unwrap().push(self.live.clone());
        thread::spawn(move || {
            let work = || -> R {
                for _ in 0..5 {
                    let r = run(
                        json!({"arg":mode,"token":token,"src":q,"last":cursor,"track":[q,""]}),
                    )?;
                    let a = r.as_array().ok_or("Нет результатов")?;
                    if mode != "wave" {
                        return Ok(r);
                    }
                    let clean = fresh(a, &hist, &cache);
                    if !clean.is_empty() {
                        return Ok(V::Array(clean));
                    }
                    cursor = key(a.last().ok_or("Пустая подборка")?);
                }
                Err("Яндекс вернул только недавние треки. Попробуй позже.".into())
            };
            let mut work = work;
            let _ = tx.send(Rows(seq, work()));
        });
    }
    fn play(&mut self, i: usize, manual: bool) {
        if self.queue.front().is_some_and(|(next, _)| *next == i) {
            self.request_mix();
            return;
        }
        self.reset_queue();
        if manual {
            self.tries = 0
        }
        if self.tries >= 6 {
            self.status
                .set_text("Не удалось подобрать треки. Выбери другую запись.");
            return;
        }
        let Some(t) = self.rows.get(i).cloned() else {
            if self.mode == "wave" {
                self.load("wave", String::new())
            } else {
                self.status.set_text("Конец очереди")
            }
            return;
        };
        self.idx = Some(i);
        self.fade.resolving = true;
        if self.restore.is_none() {
            self.refill();
        }
        self.focus_song(i);
        self.status.set_text("Подключаю Яндекс Музыку…");
        let (tx, job, token) = (
            self.tx.clone(),
            self.job,
            self.token.clone(),

        );
        thread::spawn(move || {
            let r = resolve(&t, &token, false);
            let _ = tx.send(Found(job, i, r));
        });
    }
    fn reset_queue(&mut self) {
        self.cancel_switch();
        self.job += 1;
        self.refilling = false;
        self.retry_at = Instant::now();
        self.refill_at = Instant::now();
        self.preparing = false;
        self.waiting = false;
        self.queue.clear();
        self.audio.cmd(&["playlist-clear"]);
    }
    fn refill(&mut self) {
        if self.mode != "wave"
            || self.refilling
            || !needs_wave_rows(self.rows.len(), self.idx, self.preview)
            || Instant::now() < self.refill_at
        {
            return;
        }
        let mut hist = self.cfg["history"].clone();
        for t in self.rows.iter().rev().take(HISTORY_LIMIT + WAVE_AHEAD) {
            hist.as_array_mut().unwrap().push(json!(keys(t, "")))
        }
        let (token, tx, job) = (self.token.clone(), self.tx.clone(), self.job);
        let mut cursor = self.rows.last().map(key).unwrap_or_default();
        self.refilling = true;
        thread::spawn(move || {
            let mut work = || -> R {
                for _ in 0..4 {
                    let data = run(json!({"arg":"wave","token":token,"last":cursor}))?;
                    let batch = data.as_array().ok_or("Пустая подборка")?;
                    let extra = fresh(batch, &hist, &V::Null);
                    if !extra.is_empty() {
                        return Ok(V::Array(extra));
                    }
                    cursor = key(batch.last().ok_or("Нет треков")?);
                }
                Err("Нет новых треков".into())
            };
            let _ = tx.send(More(job, work()));
        });
    }
    fn next_index(&self, start: usize) -> usize {
        if self.mode != "wave" {
            return start;
        }
        if start >= self.rows.len() {
            return start;
        }
        let recent = &self.cfg["history"];
        let seen: std::collections::HashSet<&str> = recent
            .as_array()
            .unwrap()
            .iter()
            .filter_map(V::as_array)
            .flatten()
            .filter_map(V::as_str)
            .collect();
        (start..self.rows.len())
            .find(|&i| {
                !keys(&self.rows[i], "")
                    .iter()
                    .any(|s| seen.contains(s.as_str()))
            })
            .unwrap_or(self.rows.len())
    }
    fn prepare(&mut self) {
        if !self.active || self.idx.is_none() || self.fade.busy() {
            return;
        }
        self.refill();
        if self.preparing || self.queue.len() >= PREPARE_AHEAD || Instant::now() < self.retry_at {
            return;
        }
        let i = self.next_index(self.queue.back().map(|x| x.0).or(self.idx).unwrap() + 1);
        let Some(next) = self.rows.get(i).cloned() else {
            return;
        };
        let (token, tx, job) = (
            self.token.clone(),
            self.tx.clone(),
            self.job,

        );
        self.preparing = true;
        thread::spawn(move || {
            let _ = tx.send(Prepared(job, i, resolve(&next, &token, false)));
        });
    }
    fn decorate(&self, i: usize, p: &mut V) {
        let t = &self.rows[i];
        p["origin"] = json!(match self.mode {
            "wave" => "МОЯ ВОЛНА",
            "catalog" => "ЯНДЕКС МУЗЫКА",
            "recent" => "ИСТОРИЯ",
            "sync" if strv(&self.cfg["source"]).is_empty() => "МНЕ НРАВИТСЯ",
            _ => "ПЛЕЙЛИСТ",
        });
        let mut ids = identities(strv(&p["name"]), strv(&p["artist"]), strv(&p["id"]));
        if t[0] != "На паузе" {
            ids.extend(keys(t, ""));
        }
        ids.sort_unstable();
        ids.dedup();
        p["keys"] = json!(ids);
    }
    fn tick(&mut self) {
        self.studio_tick();
        self.thumbnails();
        if self.preview && self.idx.is_none() {
            self.refill();
        }
        self.cover
            .play(self.active && !self.paused && self.cfg["motion"] != false);
        if let Some(end) = self.deadline {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.deadline = None;
                self.sleeping = true;
                self.timer.set_label("Таймер");
                if self.active && !self.paused {
                    self.event(Toggle);
                    self.sleeping = true;
                }
                self.status.set_text("Таймер сна завершён");
            } else {
                let label = format!("Сон · {}", clock(left.as_secs() + 1));
                if self.timer.label().as_deref() != Some(&label) {
                    self.timer.set_label(&label)
                }
            }
        }
        while let Some(ev) = if std::mem::take(&mut self.fade.started) {
            Some(1)
        } else {
            self.audio.event()
        } {
            if ev == 1 && self.pending.is_null() {
                if let Some((i, p)) = self.queue.pop_front() {
                    self.idx = Some(i);
                    self.pending = p;
                    if self.mode == "wave" {
                        self.last = key(&self.rows[i]);
                    }
                    self.focus_song(i);
                }
            }
            match ev {
                1 if !self.pending.is_null() => {
                    let p = self.pending.take();
                    self.active = true;
                    if let Some(position) = self.restore.take() {
                        self.audio.cmd(&["seek", &position.to_string(), "absolute"]);
                        self.sleeping = true;
                    }
                    self.paused = self.sleeping;
                    if self.sleeping {
                        self.audio.cmd(&["set", "pause", "yes"]);
                    }
                    transport_icon(&self.toggle, self.paused);
                    self.tries = 0;
                    if self.restore.is_none()
                        && self.rows.first().is_some_and(|t| t[0] == "На паузе")
                    {
                        self.rows[0][0] = p["name"].clone();
                        self.rows[0][1] = p["artist"].clone();
                        self.rows[0][3] = json!((self.audio.number("duration") * 1000.) as u64);
                        if let Some(row) = self.rows[0].as_array_mut() {
                            row.push(p["art"].clone());
                            row.push(p["artist"].clone());
                        }
                        self.draw();
                    }
                    self.title.set_text(strv(&p["name"]));
                    self.title.set_tooltip_text(Some(strv(&p["name"])));
                    self.artist.set_tooltip_text(Some(strv(&p["artist"])));
                    self.artist.set_text(strv(&p["artist"]));
                    self.badge.set_text(&format!(
                        "●   {}  ·  {} кбит/с",
                        strv(&p["origin"]),
                        p["quality"]
                    ));
                    self.status.set_text("Воспроизведение через Яндекс Музыку");
                    self.track = strv(&p["id"]).to_string();
                    self.buttons();
                    self.live = p["keys"].clone();
                    remember(&mut self.cfg["history"], &self.live);
                    self.played(&p);
                    self.save();
                    self.artwork(&p);
                    self.prepare();
                }

                2 if self.active => {
                    self.active = false;
                    transport_icon(&self.toggle, true);
                    if self.idx.is_some() && !self.fade.resolving {
                        self.advance()
                    }
                }
                -1 if !self.queue.is_empty() => {
                    self.active = false;
                    self.advance()
                }
                -1 => {
                    self.pending = V::Null;
                    self.active = false;
                    transport_icon(&self.toggle, true);
                    self.status.set_text(
                        "Не удалось воспроизвести запись. Проверь доступ к Яндекс Музыке.",
                    )
                }
                _ => (),
            }
        }
        if self.active {
            self.prepare();
            let pos = self.audio.number("time-pos");
            let len = self.audio.number("duration");
            self.progress
                .set_fraction((pos / len.max(1.)).clamp(0., 1.));
            self.timing.set_text(&clock(pos as u64));
            self.end.set_text(&clock(len as u64));
        }
    }
    fn artwork(&mut self, p: &V) {
        let art = artwork_url(strv(&p["art"]), "400x400").unwrap_or_default();
        if self.art != art {
            self.art = art.clone();
            self.cover.set(None);
            if !art.is_empty() {
                let (tx, url) = (self.tx.clone(), self.art.clone());
                thread::spawn(move || {
                    if let Ok(o) = crate::command("curl")
                        .args([
                            "-q",
                            "-fsS",
                            "--max-time",
                            "8",
                            "--max-filesize",
                            "5000000",
                            &url,
                        ])
                        .output()
                    {
                        let _ = tx.send(Art(url, o.stdout));
                    }
                });
            }
        }
    }
    fn advance(&mut self) {
        if (self.preparing || self.refilling && self.idx == self.rows.len().checked_sub(1))
            && self.queue.is_empty()
        {
            self.waiting = true;
            self.status.set_text("Загружаю следующую запись…");
            return;
        }
        self.play(self.next_index(self.idx.map_or(0, |i| i + 1)), false)
    }
    fn event(&mut self, e: Event) {
        if matches!(&e, Toggle | Next | Prev | Play(_, true) | Load("wave", _)) {
            self.sleeping = false
        }
        if matches!(&e,BrowseLikes|ShowWave|Replay(_)|Load("sync",_)|Load("wave",_)|Select(_)){
            self.query.set_text("");
            if self.search_rows.take().is_some(){self.search_id+=1;self.render_list();}
        }
        match e {
            Category(i) => {
                let q=self.query.text().trim().to_owned();
                if !q.is_empty(){
                    self.catalog.category=i;
                    self.lookup(q,None);
                }
            }
            SearchBack => self.lookup(self.query.text().trim().to_owned(),None),
            Query(q,force)=>{
                if q!=self.query.text().trim(){return}
                if q.is_empty()||(!force&&q.chars().count()<2){
                    self.search_id+=1;
                    if q.is_empty(){self.catalog.category=0;}
                    if self.search_rows.take().is_some(){self.render_list();if let Some(i)=self.idx{self.focus_song(i);}}
                    return
                }
                self.lookup(q,None);
            }
            SearchResult(id,r)=>{
                if self.search_rows.is_none()||self.search_id!=id||self.catalog.query!=self.query.text().trim(){return}
                match r{
                    Ok(rows) if rows.is_empty()=>self.heading.set_text("Ничего не найдено"),
                    Ok(rows)=>{self.search_rows=Some(rows);self.render_list();}
                    Err(m)=>{self.heading.set_text("Поиск недоступен");self.status.set_text(&m);}
                }
            }
            TimedText(id,result) => self.show_text(id,result),
            Import => self.import(),
            Imported(id, ok) => {
                if ok && id == self.track {
                    self.lyrics();
                }
                self.status.set_text(if ok {
                    "Текст сохранён"
                } else {
                    "Не удалось прочитать LRC"
                });
            }
            OptionSet(k, on) => {
                self.cfg[k] = json!(on);
                self.save();
                if k == "discord" {
                    self.watch_discord();
                }
                if k == "updates" && on {
                    self.event(Updates);
                }
            }
            Replay(t) => {
                self.reset_queue();
                self.generation += 1;
                self.likes_view = None;
                self.mode = "recent";
                self.studio.pages.set_visible_child_name("list");
                self.rows = vec![t];
                self.idx = None;
                self.draw();
                self.play(0, true);
            }
            Tune(m, d) => {
                if self.token.is_empty() {
                    self.status.set_text("Войди в Яндекс");
                    return;
                }
                let (tx, id, token) = (self.tx.clone(), self.profile.clone(), self.token.clone());
                self.status.set_text("Настраиваю волну…");
                thread::spawn(move || {
                    let ok = feedback(&token, &format!("{m},{d}"), "tune").is_ok();
                    let _ = tx.send(Tuned(id, m, d, ok));
                });
            }
            Tuned(id, m, d, ok) => {
                if id == self.profile {
                    if ok {
                        self.cfg["mood"] = json!(m);
                        self.cfg["pick"] = json!(d);
                        self.save();
                        self.status
                            .set_text("Настройки применятся к следующим подборкам");
                    } else {
                        self.status.set_text("Яндекс не подтвердил настройки");
                    }
                }
            }
            Duck(rev, on) => {
                if rev == self.studio.revision && self.studio.duck != on {
                    self.studio.duck = on;
                    if !self.water.is_active() {
                        self.audio.underwater(on);
                        self.fade.other.underwater(on);
                    }
                    if on {
                        self.status.set_text("Discord · приглушено");
                    } else {
                        self.status.set_text("Discord · громкость восстановлена");
                    }
                }
            }
            Updates => {
                let tx = self.tx.clone();
                self.status.set_text("Проверяю обновления…");
                thread::spawn(move || {
                    let msg = crate::command(crate::PYTHON)
                        .arg("updates.py")
                        .arg(env!("CARGO_PKG_VERSION"))
                        .output()
                        .ok()
                        .filter(|o| o.status.success())
                        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                        .unwrap_or("Не удалось проверить обновления".into());
                    let _ = tx.send(Notice(msg));
                });
            }
            Notice(s) => self.status.set_text(&s),
            Select(id) => self.switch(id),
            SwitchWater => self.water.set_active(!self.water.is_active()),
            SwitchVoice => self.mic.set_active(!self.mic.is_active()),
            VoiceOn(on) => self.listen(on),
            Heard(seq, line) if seq == self.voice.serial => self.heard(&line),
            Water(on) => {
                if self.studio.duck || self.audio.underwater(on) {
                    if !self.studio.duck {
                        self.fade.other.underwater(on);
                    }
                    self.cfg["water"] = json!(on);
                    self.save();
                    self.status.set_text(if on {
                        "Под водой · музыка приглушена"
                    } else {
                        "Обычное звучание"
                    })
                } else {
                    self.status.set_text("Не удалось переключить фильтр")
                }
            }
            RemoteVolume(n) => self.volume_slider.set_value(n),
            RemoteStop => {
                self.reset_queue();
                self.audio.cmd(&["stop"]);
                self.pending = V::Null;
                self.active = false;
                self.paused = false;
                transport_icon(&self.toggle, true);
                self.status.set_text("Остановлено");
                self.progress.set_fraction(0.);
                self.timing.set_text("0:00");
                self.end.set_text("0:00");
            }
            IslandVote(id, n) if self.active && self.track == id => self.vote(n),
            Vote(n) => self.vote(n),
            Votes(seq, id, value, r) if seq == self.vote_job => {
                self.busy = false;
                match r {
                    Ok(v) if id.is_empty() => {
                        self.votes = v;
                        if !self.track.is_empty() {
                            self.status.set_text("Оценки обновлены")
                        }
                    }
                    Ok(_) => {
                        self.votes[&id] = json!(value);
                        self.status.set_text(match value {
                            1 => "Добавлено в «Мне нравится» в Яндекс Музыке",
                            -1 => "Яндекс Музыка · Не рекомендовать",
                            _ => "Оценка снята в Яндекс Музыке",
                        });
                    }
                    Err(m) => {
                        self.votes = V::Null;
                        self.status.set_text(&m)
                    }
                }
                self.buttons();
            }
            Sleep(n) => {
                self.sleeping = false;
                self.deadline = if n > 0 {
                    Some(Instant::now() + Duration::from_secs(n * 60))
                } else {
                    None
                };
                if n == 0 {
                    self.timer.set_label("Таймер")
                }
                self.timer.popdown();
            }
            Seek(n) => {
                let n=n.clamp(0.,100.);
                self.fade.end_overlap();
                if self.active {
                    self.audio
                        .cmd(&["seek", &n.to_string(), "absolute-percent"]);
                }
            }
            Setting(key, value) => {
                self.cfg[key] = json!(value);
                if key == "glass" {
                    self.apply_glass();
                }
                self.save();
            }
            Volume(n) => {
                self.cfg["volume"] = json!(n);
                self.save();
            }
            BrowseLikes
                if (self.likes_view.is_some() || self.mode == "sync" && !self.rows.is_empty())
                    && self.heading.text() == "Мне нравится" =>
            {
                self.studio.pages.set_visible_child_name("list")
            }
            BrowseLikes if self.mode == "wave" && !self.token.is_empty() => {
                self.browse_id += 1;
                self.studio.pages.set_visible_child_name("list");
                self.likes_view = Some(Vec::new());

                self.render_list();
                self.heading.set_text("Загружаю треки…");
                let (tx, token, id) = (self.tx.clone(), self.token.clone(), self.browse_id);
                thread::spawn(move || {
                    let result = run(json!({"arg":"sync","token":token,"src":""}));
                    let _ = tx.send(Likes(id, result));
                });
            }
            BrowseLikes => self.event(Load("sync", String::new())),
            Likes(id, result) if self.likes_view.is_some() && self.browse_id == id => {
                match result {
                    Ok(V::Array(rows)) => {
                        self.likes_view = Some(rows);
                        if self.search_rows.is_none(){self.render_list();}
                    }
                    Err(message) => self.heading.set_text(&message),
                    _ => self.heading.set_text("Не удалось загрузить «Мне нравится»"),
                }
            }
            ShowWave if self.likes_view.is_some() => {
                self.studio.pages.set_visible_child_name("list");
                self.likes_view = None;
                self.draw();
                if let Some(i) = self.idx {
                    self.focus_song(i);
                }
            }
            ShowWave if self.mode == "wave" && !self.rows.is_empty() => {
                self.studio.pages.set_visible_child_name("list");
                if self.idx.is_none() {
                    self.preview = false;
                    self.play(0, true);
                } else if let Some(i) = self.idx {
                    self.focus_song(i);
                }
            }
            ShowWave => self.event(Load("wave", String::new())),
            Load(m, q) => {
                if m != "refresh" {
                    self.tries = 0
                }
                self.load(m, q)
            }
            Rows(s, r) if s == self.generation => match r {
                Ok(v) => {
                    let old = self.idx.and_then(|i| self.rows.get(i)).map(key);
                    if self.active && self.mode == "sync" && old.is_some() {
                        if self.rows == *v.as_array().unwrap() {
                            return;
                        }
                        self.reset_queue();
                    }
                    self.rows = v.as_array().unwrap().clone();
                    self.idx = self.rows.iter().position(|t| Some(key(t)) == old);
                    self.draw();
                    self.prepare();
                    self.status
                        .set_text(&format!("Треков в очереди · {}", self.rows.len()));
                    if self.mode == "wave" && !self.preview {
                        self.play(self.next_index(0), false)
                    }
                }
                Err(m) => self.status.set_text(&m),
            },
            Play(i, m) => {
                if let Some(view)=self.search_rows.as_ref().or(self.likes_view.as_ref()){
                    if i>=view.len(){return;}
                    if self.search_rows.is_some(){
                        if self.catalog.query!=self.query.text().trim(){return}
                        if self.catalog.cards(){
                            let item=&view[i];
                            self.lookup(self.catalog.query.clone(),Some((strv(&item[0]).into(),strv(&item[2]).into())));
                            return
                        }
                        self.catalog.queue_name=self.catalog.heading().to_owned();
                    }
                    self.reset_queue();
                    self.generation+=1;
                    self.preview=false;
                    self.browse_id+=1;
                    if let Some(rows)=self.search_rows.take(){
                        self.search_id+=1;
                        self.likes_view=None;
                        self.mode="catalog";
                        self.rows=rows;
                        self.query.set_text("");
                    }else{
                        self.mode="sync";
                        self.source.set_text("");
                        self.cfg["source"]=json!("");
                        self.save();
                        self.rows=self.likes_view.take().unwrap();
                    }
                    self.idx=None;
                    self.render_list();
                }
                self.play(i, m)
            }
            More(s, result) if s == self.job => {
                self.refilling = false;
                match result {
                    Ok(V::Array(batch)) => {
                        // Playback can advance while the network request is in flight.
                        let mut hist = self.cfg["history"].clone();
                        hist.as_array_mut().unwrap().extend(
                            self.rows
                                .iter()
                                .skip(self.idx.unwrap_or(0))
                                .map(|t| json!(keys(t, ""))),
                        );
                        let extra = fresh(&batch, &hist, &self.cfg["cache"]);
                        let old_len = self.rows.len();
                        let delay = if extra.is_empty() {
                            Duration::from_secs(15)
                        } else {
                            self.rows.extend(extra);
                            self.append_wave_rows(old_len);
                            Duration::from_millis(650)
                        };
                        self.refill_at = Instant::now() + delay;
                        self.prepare();
                    }
                    _ => self.refill_at = Instant::now() + Duration::from_secs(15),
                }
                if self.waiting && !self.preparing {
                    self.waiting = false;
                    self.advance()
                }
            }
            Prepared(s, i, r) if s == self.job => {
                self.preparing = false;
                if r.is_err() {
                    self.retry_at = Instant::now() + Duration::from_secs(20)
                }
                let waiting = std::mem::take(&mut self.waiting);
                if waiting && !self.active {
                    if i < self.rows.len() {
                        self.idx = Some(i);
                        self.focus_song(i);
                        self.event(Found(s, i, r));
                    } else {
                        self.advance()
                    }
                    return;
                }
                if let Ok(mut p) = r {
                    if i >= self.rows.len() {
                        return;
                    }
                    self.decorate(i, &mut p);
                    if self.active {
                        self.queue.push_back((i, p));
                        self.cue();
                        self.status.set_text(&format!(
                            "В очереди подготовлено треков: {}",
                            self.queue.len()
                        ));
                        self.prepare();
                    }
                }
                if waiting {
                    self.advance()
                }
            }
            Found(s, i, r) if s == self.job && self.idx == Some(i) && i < self.rows.len() => {
                self.fade.resolving = false;
                match r {
                    Ok(mut p) => {
                        let t = &self.rows[i];
                        if self.mode == "wave" {
                            self.last = key(t)
                        }
                        self.decorate(i, &mut p);
                        if self.active && !self.paused {
                            self.reset_queue();
                            self.queue.push_back((i, p));
                            self.request_mix();
                            return;
                        }
                        let url = p["url"].take();
                        if self.audio.cmd(&["loadfile", strv(&url), "replace"]) {
                            self.audio.cmd(&[
                                "set",
                                "pause",
                                if self.restore.is_some() { "yes" } else { "no" },
                            ]);
                            self.pending = p;
                            self.active = false;
                            self.status.set_text("Буферизация…");
                        } else {
                            self.cancel_switch();
                            self.status.set_text("Ошибка открытия аудио")
                        }
                    }
                    Err(m) if m == "Нет точного совпадения" => {
                        self.tries += 1;
                        self.advance()
                    }
                    Err(m) => self.status.set_text(&m),
                }
            }
            Next => {
                self.tries = 0;
                self.advance()
            }
            Prev => self.play(self.idx.unwrap_or(0).saturating_sub(1), true),
            Toggle => {
                if self.active {
                    self.paused = !self.paused;
                    self.fade.pause(self.paused);
                    self.audio
                        .cmd(&["set", "pause", if self.paused { "yes" } else { "no" }]);
                    transport_icon(&self.toggle, self.paused);
                } else if self.search_rows.is_some() || self.likes_view.is_some() {
                    self.event(Play(self.thumbs.selected(), true))
                } else if !self.rows.is_empty() {
                    self.play(self.thumbs.selected(), true)
                }
            }
            Thumb(url, bytes) => self.got_thumb(url, bytes),
            Art(url, bytes) if url == self.art => {
                if let Ok(p) = gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(bytes)) {
                    if let Some(small) =
                        p.scale_simple(400, 400, gtk::gdk_pixbuf::InterpType::Bilinear)
                    {
                        self.cover.set(Some(small))
                    }
                }
            }
            Login => {
                self.login.popdown();
                self.login.set_sensitive(false);
                self.status.set_text("Запрашиваю код…");
                let tx = self.tx.clone();
                thread::spawn(move || {
                    let ok = (|| -> Option<String> {
                        let mut c = crate::command(crate::PYTHON)
                            .arg("login.py")
                            .stdout(Stdio::piped())
                            .stderr(Stdio::null())
                            .spawn()
                            .ok()?;
                        let mut lines = BufReader::new(c.stdout.take()?).lines();
                        let line = lines.next()?.ok()?;
                        tx.send(Code(line)).ok()?;
                        let result = lines.next();
                        if c.wait().ok()?.success() {
                            result?.ok()
                        } else {
                            None
                        }
                    })();
                    let _ = tx.send(Auth(ok));
                });
            }
            Code(c) => {
                self.code.set_label(&c);
                self.code.set_visible(true);
                self.status.set_text(
                    "Нажми на код, чтобы скопировать и открыть Яндекс. Код действует 5 минут.",
                )
            }
            Auth(ok) => {
                self.login.set_sensitive(true);
                self.code.set_visible(false);
                if let Some(id) = ok {
                    self.switch(id);
                } else {
                    self.status
                        .set_text("Вход не завершён. Запроси код ещё раз.")
                }
            }
            _ => (),
        }
    }
}
fn clock(s: u64) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}
pub fn launch() {
    let app = gtk::Application::builder()
        .application_id("local.volna.Player")
        .build();
    app.connect_activate(|app| {
        #[cfg(windows)]
        unsafe {
            // GTK sets the user locale. libmpv requires LC_NUMERIC=C (UCRT category 4).
            extern "C" { fn setlocale(category: i32, locale: *const i8) -> *mut i8; }
            setlocale(4, c"C".as_ptr());
        }
        if let Some(w) = app.active_window() {
            w.present();
            return;
        }
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("style.css"));
        gtk::style_context_add_provider_for_display(
            &gtk::gdk::Display::default().unwrap(),
            &css,
            800,
        );
        let glass=gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(&gtk::gdk::Display::default().unwrap(),&glass,801);
        let w = gtk::ApplicationWindow::builder()
            .application(app)
            .title("Volna")
            .default_width(1060)
            .default_height(754)
            .build();
        let root = gtk::Box::new(D, 18);
        root.add_css_class("root");
        w.add_css_class("volna");
        let overlay=gtk::Overlay::new();
        let cover=deck::Deck::new();
        overlay.set_child(Some(&cover.background));
        overlay.add_overlay(&root);
        overlay.set_measure_overlay(&root,true);
        let pages=gtk::Stack::new();
        pages.set_hhomogeneous(false);
        pages.set_vhomogeneous(false);
        pages.add_named(&overlay,Some("full"));
        w.set_child(Some(&pages));
        let (tx, rx) = channel();
        let profile = strv(&extras::accounts()["active"]).to_string();
        let path=extras::settings(&profile);
        let _=fs::create_dir_all(path.parent().unwrap());
        let cfg=extras::config(&path);
        let top = gtk::Box::new(H, 10);
        root.append(&top);
        w.set_icon_name(Some("local.volna.Player"));
        let mark = gtk::Image::from_file("local.volna.Player.svg");
        mark.set_pixel_size(38);
        top.append(&mark);
        let logo = label("VOLNA", "logo");
        logo.set_ellipsize(gtk::pango::EllipsizeMode::None);
        top.append(&logo);
        let query = gtk::Entry::new();
        query.set_hexpand(true);
        query.set_placeholder_text(Some("Треки, исполнители, альбомы и плейлисты"));
        query.set_max_length(160);
        query.set_icon_from_icon_name(gtk::EntryIconPosition::Primary,Some("system-search-symbolic"));
        query.set_margin_start(18);top.append(&query);
        let pending=std::rc::Rc::new(std::cell::RefCell::new(None::<glib::SourceId>));
        let delay=pending.clone();let send=tx.clone();
        query.connect_changed(move|entry|{
            if let Some(id)=delay.borrow_mut().take(){id.remove();}
            let q=entry.text().trim().to_owned();
            entry.set_icon_from_icon_name(gtk::EntryIconPosition::Secondary,if entry.text().is_empty(){None}else{Some("edit-clear-symbolic")});
            if q.chars().count()<2{let _=send.send(Query(q,false));return}
            let (send,slot)=(send.clone(),delay.clone());
            *delay.borrow_mut()=Some(glib::timeout_add_local_once(Duration::from_millis(330),move||{slot.borrow_mut().take();let _=send.send(Query(q,false));}));
        });
        query.connect_icon_release(|e,pos|if pos==gtk::EntryIconPosition::Secondary{e.set_text("")});
        let q=query.clone();
        let go=btn("Найти",&tx,move||{if let Some(id)=pending.borrow_mut().take(){id.remove();}Query(q.text().trim().into(),true)});
        let g=go.clone();query.connect_activate(move |_|g.emit_clicked());
        go.set_icon_name("go-next-symbolic");go.set_tooltip_text(Some("Найти в Яндекс Музыке · Enter"));top.append(&go);
        let timer = gtk::MenuButton::new();
        timer.set_label("Таймер");
        timer.set_tooltip_text(Some("Таймер сна — поставить музыку на паузу"));
        let pop = gtk::Popover::new();
        let times = gtk::Box::new(D, 4);
        times.append(&label("Таймер сна", "heading"));
        for n in [15, 30, 45, 60, 90, 0] {
            let name = if n == 0 {
                "Отключить".into()
            } else {
                format!("{n} мин")
            };
            times.append(&btn(&name, &tx, move || Sleep(n)));
        }
        pop.set_child(Some(&times));
        timer.set_popover(Some(&pop));
        top.append(&timer);
        let login=gtk::MenuButton::new();
        top.append(&login);
        let code = gtk::Button::new();
        code.set_visible(false);
        code.add_css_class("logo");
        code.connect_clicked(|b| {
            b.clipboard().set_text(&b.label().unwrap());
            let _ = gtk::gio::AppInfo::launch_default_for_uri("https://ya.ru/device", None::<&gtk::gio::AppLaunchContext>);
        });
        root.append(&code);
        let body=gtk::Box::new(H,22);body.set_homogeneous(true);body.set_vexpand(true);root.append(&body);
        let deck=gtk::Box::new(D,0);deck.add_css_class("deck");deck.set_overflow(gtk::Overflow::Hidden);body.append(&deck);
        let badge=label("ЯНДЕКС МУЗЫКА","badge");badge.set_xalign(0.5);deck.append(&badge);
        deck.append(&cover.area);
        let meta=gtk::Box::new(D,5);meta.add_css_class("meta");deck.append(&meta);
        let title=label("Что послушаем?","title");title.set_xalign(0.5);title.set_max_width_chars(19);meta.append(&title);
        let artist=label("Выбери трек из очереди","artist");artist.set_xalign(0.5);artist.set_max_width_chars(32);meta.append(&artist);
        let timing=label("0:00","time");let end=label("0:00","time");
        let controls=gtk::Box::new(H,14);controls.set_halign(gtk::Align::Center);controls.add_css_class("controls");
        let like=btn("♡",&tx,||Vote(1));let dislike=btn("⊘",&tx,||Vote(-1));
        like.set_tooltip_text(Some("Нравится · Ctrl+L"));dislike.set_tooltip_text(Some("Не рекомендовать · Ctrl+D"));
        like.add_css_class("reaction");dislike.add_css_class("reaction");dislike.add_css_class("negative");
        let prev=btn("",&tx,||Prev);prev.set_icon_name("media-skip-backward-symbolic");prev.set_tooltip_text(Some("Предыдущий трек"));
        let next=btn("",&tx,||Next);next.set_icon_name("media-skip-forward-symbolic");next.set_tooltip_text(Some("Следующий трек"));
        let toggle=btn("",&tx,||Toggle);transport_icon(&toggle,true);toggle.add_css_class("play");
        for b in [&dislike,&prev,&toggle,&next,&like]{b.set_valign(gtk::Align::Center);controls.append(b)}
        let progress = gtk::ProgressBar::new();
        let click = gtk::GestureClick::new();
        let send = tx.clone();
        let bar = progress.downgrade();
        click.connect_pressed(move |_, _, x, _| {
            if let Some(bar)=bar.upgrade(){let _ = send.send(Seek((100. * x / bar.width().max(1) as f64).clamp(0.,100.)));}
        });
        progress.add_controller(click);
        let timebar=gtk::Box::new(H,12);timebar.add_css_class("timebar");timebar.append(&timing);timebar.append(&progress);timebar.append(&end);deck.append(&timebar);deck.append(&controls);
        let bottom=gtk::Box::new(H,12);bottom.add_css_class("bottom");
        progress.set_hexpand(true);
        progress.set_valign(gtk::Align::Center);
        let water = gtk::ToggleButton::with_label("≈  Под водой");
        water.set_tooltip_text(Some(
            "Приглушить музыку для разговора · −9 дБ, срез 1050 Гц",
        ));
        water.add_css_class("water");
        water.set_active(cfg["water"] == true);
        let send = tx.clone();
        water.connect_toggled(move |b| {
            let _ = send.send(Water(b.is_active()));
        });
        bottom.append(&water);
        let mic=gtk::ToggleButton::with_label("Микрофон выкл.");mic.add_css_class("mic");
        mic.set_tooltip_text(Some("Локально, пока открыта Volna. Стоп · продолжай · дальше · назад · лайк · дизлайк · громче · тише · под водой · обычный звук · моя волна"));
        let send=tx.clone();mic.connect_toggled(move|b|{let _=send.send(VoiceOn(b.is_active()));});bottom.append(&mic);
        let spacer=gtk::Box::new(H,0);spacer.set_hexpand(true);bottom.append(&spacer);
        bottom.append(&label("Звук", "muted"));
        let volume = gtk::Scale::with_range(H, 0., 100., 1.);
        volume.set_width_request(112);
        let level = cfg["volume"].as_f64().unwrap_or(65.);
        volume.set_value(level);
        let send = tx.clone();
        volume.connect_value_changed(move |v| {
            let _ = send.send(Volume(v.value()));
        });
        bottom.append(&volume);
        let right=gtk::Box::new(D,12);right.add_css_class("queue");body.append(&right);
        let head=gtk::Box::new(H,10);let heading=label("Очередь","heading");heading.set_max_width_chars(24);head.append(&heading);
        let count=label("0","count");count.set_valign(gtk::Align::Center);head.append(&count);right.append(&head);
        let tools = gtk::Box::new(H, 10);
        right.append(&tools);
        let wave = btn("∿   Моя волна", &tx, || {
            ShowWave
        });
        wave.add_css_class("wave");
        wave.set_hexpand(true);tools.append(&wave);
        let favorites=btn("♡  Мне нравится",&tx,||BrowseLikes);tools.append(&favorites);
        let links=gtk::MenuButton::new();links.set_label("Плейлист");tools.append(&links);
        let linkpop=gtk::Popover::new();let boxlink=gtk::Box::new(D,10);boxlink.set_width_request(330);
        boxlink.append(&label("Плейлист Яндекс Музыки","heading"));linkpop.set_child(Some(&boxlink));links.set_popover(Some(&linkpop));
        let source = gtk::Entry::new();
        source.set_text(strv(&cfg["source"]));
        source.set_placeholder_text(Some("Ссылка Яндекса или пусто для «Мне нравится»"));
        source.set_hexpand(true);
        boxlink.append(&source);
        let src = source.clone();
        let sync = btn("Синхронизировать", &tx, move || {
            linkpop.popdown();Load("sync", src.text().trim().into())
        });
        boxlink.append(&sync);
        let (list,thumbs) = queue::create();
        list.set_single_click_activate(false);
        let t = tx.clone();
        list.connect_activate(move |_, r| {
            let _ = t.send(Play(r as usize, true));
        });
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_vexpand(true);
        scroll.set_child(Some(&list));
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);scroll.set_overlay_scrolling(true);right.append(&scroll);
        let status = label("Двойной щелчок по треку для запуска", "muted");
        status.set_hexpand(true);status.set_max_width_chars(46);status.set_xalign(0.5);
        let reveal=status.clone();status.connect_label_notify(move|l|reveal.set_tooltip_text(Some(&l.text())));
        bottom.remove(&spacer);bottom.insert_child_after(&status,Some(&mic));root.append(&bottom);
        let token = extras::lookup(&profile);
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let send = tx.clone();
        let window = w.downgrade();
        let field=query.clone();
        keys.connect_key_pressed(move |_, k, _, mods| {
            use gtk::gdk::{Key, ModifierType};
            if mods==ModifierType::CONTROL_MASK && matches!(k.to_unicode(),Some('f'|'а')){field.grab_focus();field.select_region(0,-1);return glib::Propagation::Stop;}
            if k==Key::Escape&&!field.text().is_empty(){field.set_text("");return glib::Propagation::Stop;}
            if let Some(win) = window.upgrade() {
                if let Some(f) = gtk::prelude::GtkWindowExt::focus(&win) {
                    if f.is::<gtk::Text>() || f.is::<gtk::Entry>() {
                        return glib::Propagation::Proceed;
                    }
                }
            }
            let ctrl = mods == ModifierType::CONTROL_MASK;
            let e = match k {
                Key::space if mods.is_empty() => Toggle,
                Key::Right if ctrl => Next,
                Key::Left if ctrl => Prev,
                _ if ctrl => match k.to_unicode().map(|x| x.to_ascii_lowercase()) {
                    Some('l' | 'д') => Vote(1),
                    Some('d' | 'в') => Vote(-1),
                    _ => return glib::Propagation::Proceed,
                },
                _ => return glib::Propagation::Proceed,
            };
            let _ = send.send(e);
            glib::Propagation::Stop
        });
        w.add_controller(keys);
        toggle.set_tooltip_text(Some("Пробел — пауза · Ctrl + ← / → — сменить трек"));
        let catalog=catalog::Catalog::new(&tx,&head,&right);
        let studio=studio::Studio::new(&wave,&favorites,&links,&right,&scroll,&top,&tx);
 let mini=gtk::ToggleButton::new();mini.set_icon_name("view-restore-symbolic");top.append(&mini);
        let card=gtk::Box::new(D,0);
        card.add_css_class("nowplaying");
        pages.add_named(&card,Some("mini"));
        let art=gtk::Overlay::new();
        art.set_vexpand(true);
        art.set_height_request(108);
        art.set_overflow(gtk::Overflow::Hidden);
        art.add_css_class("sleeve");
        art.add_overlay(&cover.picture);
        let back=gtk::Button::from_icon_name("view-fullscreen-symbolic");
        back.set_tooltip_text(Some("Вернуться к очереди · Esc"));
        back.set_halign(gtk::Align::End);
        back.set_valign(gtk::Align::Start);
        back.add_css_class("back");
        art.add_overlay(&back);
        card.append(&art);
        let info=gtk::Box::new(H,8);
        info.add_css_class("details");
        let text=gtk::Box::new(D,2);
        text.set_hexpand(true);
        for (src,class) in [(&title,"trackname"),(&artist,"byline")] {
            let line=label("",class);
            line.set_max_width_chars(22);
            src.bind_property("label",&line,"label").sync_create().build();
            src.bind_property("label",&line,"tooltip-text").sync_create().build();
            text.append(&line);
        }
        let handle=gtk::WindowHandle::new();
        handle.set_child(Some(&text));
        handle.set_hexpand(true);
        info.append(&handle);
        let sound=gtk::MenuButton::new();
        sound.set_icon_name("audio-volume-high-symbolic");
        sound.set_tooltip_text(Some("Громкость"));
        let pop=gtk::Popover::new();
        let gain=gtk::Scale::new(H,Some(&volume.adjustment()));
        gain.set_width_request(148);
        pop.set_child(Some(&gain));
        sound.set_popover(Some(&pop));
        info.append(&sound);
        card.append(&info);
        let seek=gtk::Scale::with_range(H,0.,1.,0.001);
        seek.set_hexpand(true);
        seek.set_draw_value(false);
        seek.set_tooltip_text(Some("Перемотка"));
        progress.bind_property("fraction",&seek.adjustment(),"value").sync_create().build();
        let send=tx.clone();
        // AT-SPI writes the adjustment directly, bypassing change-value.
        // Ignore updates reflected from the playback clock.
        let clock_bar=progress.downgrade();
        seek.connect_value_changed(move |slider|{
            let value=slider.value();
            if let Some(bar)=clock_bar.upgrade() {
                if (bar.fraction()-value).abs()>1e-8 {
                    let _=send.send(Seek(value.clamp(0.,1.)*100.));
                }
            }
        });
        let rail=gtk::Box::new(H,8);
        rail.add_css_class("rail");
        for (src,first) in [(&timing,true),(&end,false)] {
            let stamp=label("","time");
            src.bind_property("label",&stamp,"label").sync_create().build();
            rail.append(&stamp);
            if first {rail.append(&seek);}
        }
        card.append(&rail);
        let compact=mini.downgrade();
        back.connect_clicked(move |_|if let Some(b)=compact.upgrade(){b.set_active(false)});
        let shortcut=gtk::EventControllerKey::new();
        let compact=mini.downgrade();
        shortcut.set_propagation_phase(gtk::PropagationPhase::Capture);
        shortcut.connect_key_pressed(move|_,key,_,mods|{
            if mods==gtk::gdk::ModifierType::CONTROL_MASK && matches!(key.to_unicode(),Some('m'|'ь')){
                if let Some(b)=compact.upgrade(){
                    b.set_active(!b.is_active());
                    return glib::Propagation::Stop;
                }
            }
            if key==gtk::gdk::Key::Escape {
                if let Some(b)=compact.upgrade().filter(|b|b.is_active()){
                    b.set_active(false);return glib::Propagation::Stop;
                }
            }
            glib::Propagation::Proceed
        });
        w.add_controller(shortcut);
        let restore_size=std::cell::Cell::new((1060,754,false));
        let win=w.downgrade();
        let stack=pages.downgrade();
        let deck_ref=deck.downgrade();
        let focus=toggle.downgrade();
        mini.set_tooltip_text(Some("Открыть мини-плеер · Ctrl+M"));
        mini.connect_toggled(move|b|{
            let (Some(win),Some(stack),Some(deck))=(win.upgrade(),stack.upgrade(),deck_ref.upgrade()) else{return};
            let small=b.is_active();
            if small {
                let (width,height)=if win.width()>0 && win.height()>0 {
                    (win.width(),win.height())
                } else {win.default_size()};
                restore_size.set((width,height,win.is_maximized()));
                win.unmaximize();
                deck.remove(&controls);
                controls.set_spacing(12);
                card.append(&controls);
                stack.set_visible_child_name("mini");
                win.set_default_size(344,478);
            } else {
                card.remove(&controls);
                controls.set_spacing(14);
                deck.append(&controls);
                stack.set_visible_child_name("full");
                let (width,height,max)=restore_size.get();
                win.set_default_size(width,height);
                if max{win.maximize();}
            }
            studio::pin(&win,small);
            if let Some(btn)=focus.upgrade(){btn.grab_focus();}
        });
        if std::env::var_os("VOLNA_MINI").is_some(){
            let button=mini.clone();
            let first=std::cell::Cell::new(true);
            w.connect_map(move |_|{
                if first.replace(false){button.set_active(true);}
            });
        }
 let mut state = App { studio,
            votes: V::Null,
            busy: false,
            vote_job: 0,
            track: String::new(),
            like,
            dislike,
            sleeping: false,
            restore: None,
            deadline: None,
            timer,
            volume_slider: volume,
            tx: tx.clone(),
            path,
            cfg,
            token,
            mode: "sync",
            preview: false,
            likes_view: None,
            browse_id: 0,search_rows:None,search_id:0,catalog,query,
            rows: vec![],
            idx: None,
            generation: 0,
            job: 0,
            last: String::new(),
            glass,
            fade: fade::Fade::new(audio::Audio::new(false)),
            audio: audio::Audio::new(false),
            badge,
            active: false,
            paused: false,
            pending: V::Null,
            queue: Default::default(),
            preparing: false,
            refilling: false,
            retry_at: Instant::now(),
            refill_at: Instant::now(),
            waiting: false,
            live: json!([]),

            art: String::new(),
            tries: 0,
            list,
            title,
            artist,
            status,
            heading,
            progress,
            timing,
            cover,scroll,thumbs,count,end,
            toggle,
            login,profile,source,water,mic,voice:extras::Voice{input:None,serial:0,ready:false},
            code,
        };
        state.menu();
        state.buttons();state.studio_menu();state.lyrics();
 if state.cfg["updates"]==true{state.event(Updates);}
 state.mic.set_active(fs::read_to_string(extras::registry().with_file_name("voice.enabled")).unwrap_or_default()=="1");
        state.buttons();
        if state.cfg["water"] == true {
            state.audio.underwater(true);
            state.fade.other.underwater(true);
        }
        w.present();
        state.vote(0);
        if let Some((id, pos)) = std::env::var("VOLNA_RESUME_PAUSED")
            .ok()
            .and_then(|v| {
                let (id, t) = v.split_once(':')?;
                Some((id.parse::<u64>().ok()?, t.parse::<u64>().ok()?))
            })
            .filter(|_| !state.token.is_empty())
        {
            state.restore = Some(pos as f64 / 1e6);
            state.mode = "wave";
            state.rows.push(json!(["На паузе", "", id, 0]));
            state.draw();
            state.play(0, false);
        } else if !state.token.is_empty() {
            state.load(
                if std::env::var_os("VOLNA_CONTINUE_WAVE").is_some() {
                    "wave"
                } else {
                    "preview"
                },
                String::new(),
            )
        }
        state.fade_tick();
        w.set_focus_visible(false);
        state.toggle.grab_focus();
        #[cfg(not(windows))]
let media = mpris::Media::new(tx, &w)
            .map_err(|e| eprintln!("MPRIS: {e}"))
            .ok();
        #[cfg(not(windows))]
if let Some(m) = &media {
            m.update(&state)
        }
        let mut sync = Instant::now();
        let mut last_ui = Instant::now()-Duration::from_secs(1);
        glib::timeout_add_local(Duration::from_millis(16), move || {
            state.fade_tick();
            if last_ui.elapsed() < Duration::from_millis(60) { return glib::ControlFlow::Continue; }
            last_ui=Instant::now();
            state.tick();
            while let Ok(ev) = rx.try_recv() {
                state.event(ev)
            }
            #[cfg(not(windows))]
if let Some(m) = &media {
                m.update(&state)
            }
            if sync.elapsed().as_secs() >= 600 {
                sync = Instant::now();
                if state.mode == "sync" && !state.token.is_empty() {
                    state.load("refresh", strv(&state.cfg["source"]).into())
                }
            }
            glib::ControlFlow::Continue
        });
    });
    app.run();
}
#[test]
fn duplicates() {
    let a = json!(["Song", "Band", 1]);
    let b = json!(["Song (Remastered)", "Band", 2]);
    let c = json!(["Other", "Band", 3]);
    assert_eq!(
        fresh(&[a.clone(), b, c.clone()], &json!([[sig(&a)]]), &json!({})),
        vec![c]
    );
}

fn resolve(t: &V, token: &str, metadata_only: bool) -> R {
    if token.is_empty() {
        return Err("Войди в Яндекс".into());
    }
    stream_request(json!({"track":t,"token":token,"metadata_only":metadata_only}))
}
fn stream_request(request:V)->R {
    let mut proc = crate::command(crate::PYTHON)
        .arg("stream.py")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;

    proc.stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .map_err(|e| e.to_string())?;
    let out = proc.wait_with_output().map_err(|e| e.to_string())?;
    let result: V =
        serde_json::from_slice(&out.stdout).map_err(|_| "Ошибка подключения к Яндексу")?;
    if let Some(e) = result["error"].as_str() {
        return Err(e.into());
    }
    Ok(result)
}
#[test]
#[ignore = "reads Yandex account metadata"]
fn live_wave() {
    let token = wallet();
    let rows = run(json!({"arg":"wave","token":token})).unwrap();
    let p = resolve(&rows[0], &token, true).unwrap();
    assert_eq!(key(&rows[0]), strv(&p["id"]));
    println!(
        "{} tracks, {} kbps",
        rows.as_array().unwrap().len(),
        p["quality"]
    );
}

#[test]
fn reactions_toggle() {
    assert_eq!(vote_action(1, 1), ("unlike", 0));
    assert_eq!(vote_action(-1, -1), ("undislike", 0));
    assert_eq!(vote_action(1, -1), ("dislike", -1));
    assert_eq!(vote_action(-1, 1), ("like", 1));
}

#[test]
fn restored_track_does_not_consume_history_slots() {
    let mut history = json!([["hash", "ya:123"], ["another", "ya:456"]]);
    let live = json!(identities("Song", "Band", "123"));
    remember(&mut history, &live);
    remember(&mut history, &live);
    assert_eq!(history.as_array().unwrap().len(), 2);
    assert!(fresh(&[json!(["Song", "Band", 999])], &history, &V::Null).is_empty());
}
#[test]
fn wave_reissues_and_reordered_credits() {
    let h = json!([identities("Песня (feat. Б)", "А, Б", "123")]);
    let new = json!(["Песня", "Другой", 300]);
    let rows = [
        json!(["Песня", "Б", 44, 10, "", "Б, А"]),
        json!(["Песня [Remastered]", "А", 999]),
        json!(["Другое", "В", "123:22"]),
        new.clone(),
    ];
    assert_eq!(fresh(&rows, &h, &V::Null), vec![new]);
}
#[test]
fn history_beyond_sixty() {
    let mut h = json!([]);
    for n in 0..=HISTORY_LIMIT {
        remember(&mut h, &json!([format!("ya:{n}")]));
    }
    assert_eq!(h.as_array().unwrap().len(), HISTORY_LIMIT);
    assert!(fresh(&[json!(["test", "artist", 1])], &h, &V::Null).is_empty());
    assert_eq!(
        fresh(&[json!(["test", "artist", 0])], &h, &V::Null).len(),
        1
    );
}

#[test]
#[ignore = "Requires a signed-in Yandex Music account, only requests metadata"]
fn live_catalog_metadata(){
    let token=wallet();
    assert!(!token.is_empty());
    let rows=crate::search::find(&token,"test","Кино").unwrap();
    for kind in ["albums","artists","playlists"] {let cards=crate::search::browse(&token,"test",kind,"Кино").unwrap();assert!(!cards.is_empty(),"{kind}");let tracks=crate::search::browse(&token,"test",kind.trim_end_matches('s'),cards[0][2].as_str().unwrap()).unwrap();assert!(!tracks.is_empty(),"{kind}");}
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|t|t[2].as_str().is_some()&&t[5].as_str().is_some()));
}
