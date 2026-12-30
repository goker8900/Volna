use super::*;
use gtk::{gdk::Texture, gdk_pixbuf::Pixbuf};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
};

struct Track {
    name: String,
    artist: String,
    duration: String,
    url: String,
}
impl Track {
    fn new(t: &V) -> Self {
        let raw = strv(&t[4]);
        let url = if let Some(url) = artwork_url(raw, "100x100") {
            url
        } else if raw.starts_with("https://i.scdn.co/image/") {
            raw.into()
        } else {
            String::new()
        };
        Self {
            name: strv(&t[0]).into(),
            artist: strv(&t[1]).into(),
            duration: clock(t[3].as_u64().unwrap_or(0) / 1000),
            url,
        }
    }
}
struct Row {
    line: gtk::Box,
    index: gtk::Label,
    pic: gtk::Image,
    name: gtk::Label,
    artist: gtk::Label,
    len: gtk::Label,
    pos: Option<usize>,
}
impl Row {
    fn new() -> Self {
        let line = gtk::Box::new(H, 12);
        line.add_css_class("song");
        let index = label("", "index");
        index.set_width_chars(2);
        line.append(&index);
        let art = gtk::Box::new(D, 0);
        art.add_css_class("mini");
        art.set_overflow(gtk::Overflow::Hidden);
        art.set_size_request(44, 44);
        art.set_valign(gtk::Align::Center);
        let pic = gtk::Image::new();
        pic.set_vexpand(true);
        pic.set_valign(gtk::Align::Center);
        art.append(&pic);
        line.append(&art);
        let names = gtk::Box::new(D, 2);
        names.set_valign(gtk::Align::Center);
        names.set_hexpand(true);
        let name = label("", "name");
        name.set_max_width_chars(28);
        names.append(&name);
        let artist = label("", "sub");
        artist.set_max_width_chars(32);
        names.append(&artist);
        line.append(&names);
        let len = label("", "duration");
        len.set_width_chars(5);
        len.set_xalign(1.);
        line.append(&len);
        Self {
            line,
            index,
            pic,
            name,
            artist,
            len,
            pos: None,
        }
    }
    fn image(&self, img: Option<&Texture>) {
        if let Some(img) = img {
            self.pic.set_pixel_size(44);
            self.pic.set_paintable(Some(img));
        } else {
            self.pic.set_pixel_size(21);
            self.pic.set_icon_name(Some("audio-x-generic-symbolic"));
        }
    }
    fn mark(&self, current: Option<usize>) {
        if current.is_some() && self.pos == current {
            self.line.add_css_class("current")
        } else {
            self.line.remove_css_class("current")
        }
    }
}
#[derive(Default)]
struct Visible {
    tracks: Vec<Track>,
    widgets: HashMap<usize, Row>,
    cache: HashMap<String, Option<Texture>>,
    current: Option<usize>,
}
pub(super) struct Thumbs {
    shared: Rc<RefCell<Visible>>,
    store: gtk::StringList,
    selection: gtk::SingleSelection,
    pending: HashSet<String>,
    order: VecDeque<String>,
    next: Option<Instant>,
}
impl Thumbs {
    pub fn selected(&self) -> usize {
        let i = self.selection.selected();
        if i == gtk::INVALID_LIST_POSITION {
            0
        } else {
            i as usize
        }
    }
}
pub(super) fn create() -> (gtk::ListView, Thumbs) {
    let shared = Rc::new(RefCell::new(Visible::default()));
    let store = gtk::StringList::new(&[]);
    let selection = gtk::SingleSelection::new(Some(store.clone()));
    selection.set_autoselect(false);
    selection.set_can_unselect(true);
    let factory = gtk::SignalListItemFactory::new();
    let data = shared.clone();
    factory.connect_setup(move |_, obj| {
        let item = obj.downcast_ref::<gtk::ListItem>().unwrap();
        let row = Row::new();
        item.set_child(Some(&row.line));
        data.borrow_mut().widgets.insert(obj.as_ptr() as usize, row);
    });
    let data = shared.clone();
    factory.connect_bind(move |_, obj| {
        let i = obj.downcast_ref::<gtk::ListItem>().unwrap().position() as usize;
        let mut state = data.borrow_mut();
        let Visible {
            tracks,
            widgets,
            cache,
            current,
        } = &mut *state;
        let Some(t) = tracks.get(i) else { return };
        let row = widgets.get_mut(&(obj.as_ptr() as usize)).unwrap();
        row.pos = Some(i);
        row.index.set_text(&format!("{:02}", i + 1));
        row.name.set_text(&t.name);
        row.name.set_tooltip_text(Some(&t.name));
        row.artist.set_text(&t.artist);
        row.len.set_text(&t.duration);
        row.mark(*current);
        row.image(cache.get(&t.url).and_then(Option::as_ref));
    });
    let data = shared.clone();
    factory.connect_unbind(move |_, obj| {
        if let Some(row) = data.borrow_mut().widgets.get_mut(&(obj.as_ptr() as usize)) {
            row.pos = None;
        }
    });
    let data = shared.clone();
    factory.connect_teardown(move |_, obj| {
        data.borrow_mut().widgets.remove(&(obj.as_ptr() as usize));
    });
    let list = gtk::ListView::new(Some(selection.clone()), Some(factory));
    (
        list,
        Thumbs {
            shared,
            store,
            selection,
            pending: Default::default(),
            order: Default::default(),
            next: None,
        },
    )
}
impl App {
    pub(super) fn focus_song(&mut self, i: usize) {
        if self.search_rows.is_some() || self.likes_view.is_some() || i >= self.thumbs.store.n_items() as usize {
            return;
        }
        {
            let mut s = self.thumbs.shared.borrow_mut();
            s.current = Some(i);
            for row in s.widgets.values() {
                row.mark(Some(i));
            }
        }
        let adj = self.scroll.vadjustment();
        let height = adj.upper() / self.thumbs.store.n_items() as f64;
        let y = i as f64 * height;
        let visible = y >= adj.value() && y + height <= adj.value() + adj.page_size();
        let previous = self.thumbs.selection.selected();
        let browsing_elsewhere = self.mode == "sync"
            && previous.checked_add(1) == Some(i as u32)
            && (y < adj.value() || y - height > adj.value() + adj.page_size());
        self.thumbs.selection.set_selected(i as u32);
        if !visible && !browsing_elsewhere {
            self.list
                .scroll_to(i as u32, gtk::ListScrollFlags::empty(), None);
        }
    }
    pub(super) fn thumbnails(&mut self) {
        if self.thumbs.next.is_some_and(|t| t > Instant::now()) || !self.list.is_mapped() {
            return;
        }
        self.thumbs.next = Some(Instant::now() + Duration::from_millis(100));
        let adj = self.scroll.vadjustment();
        let s = self.thumbs.shared.borrow();
        let count = s.tracks.len();
        if count == 0 {
            return;
        }
        let height = (adj.upper() / count as f64).max(48.);
        let start = (adj.value() / height) as usize;
        let end = (start + (adj.page_size() / height).ceil() as usize + 4).min(count);
        for i in (start..end).chain(start.saturating_sub(3)..start.min(count)) {
            if self.thumbs.pending.len() >= 4 {
                break;
            }
            let url = &s.tracks[i].url;
            if url.is_empty()
                || s.cache.contains_key(url)
                || !self.thumbs.pending.insert(url.clone())
            {
                continue;
            }
            let (tx, url) = (self.tx.clone(), url.clone());
            thread::spawn(move || {
                let image = crate::command("curl")
                    .args([
                        "-q",
                        "-fsS",
                        "--max-time",
                        "7",
                        "--max-filesize",
                        "800000",
                        &url,
                    ])
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .and_then(|o| Pixbuf::from_read(std::io::Cursor::new(o.stdout)).ok())
                    .and_then(|b| b.scale_simple(44, 44, gtk::gdk_pixbuf::InterpType::Bilinear))
                    .map(|p| (p.read_pixel_bytes(), p.has_alpha(), p.rowstride()));
                let _ = tx.send(Thumb(url, image));
            });
        }
    }
    pub(super) fn got_thumb(&mut self, url: String, pixels: Option<(glib::Bytes, bool, i32)>) {
        self.thumbs.pending.remove(&url);
        let image = pixels.map(|(bytes, alpha, stride)| {
            Texture::for_pixbuf(&Pixbuf::from_bytes(
                &bytes,
                gtk::gdk_pixbuf::Colorspace::Rgb,
                alpha,
                8,
                44,
                44,
                stride,
            ))
        });
        let mut s = self.thumbs.shared.borrow_mut();
        if let Some(img) = &image {
            for row in s.widgets.values() {
                if row
                    .pos
                    .and_then(|i| s.tracks.get(i))
                    .is_some_and(|t| t.url == url)
                {
                    row.image(Some(img));
                }
            }
        }
        if self.thumbs.order.len() >= 384 {
            if let Some(old) = self.thumbs.order.pop_front() {
                s.cache.remove(&old);
            }
        }
        self.thumbs.order.push_back(url.clone());
        s.cache.insert(url, image);
    }
    pub(super) fn append_wave_rows(&mut self, start: usize) {
        if self.search_rows.is_some() || self.likes_view.is_some() { return; }
        if self.thumbs.store.n_items() as usize != start {
            self.draw();
            return;
        }
        let added = &self.rows[start..];
        self.thumbs.shared.borrow_mut().tracks.extend(added.iter().map(Track::new));
        self.thumbs.store.splice(start as u32, 0, &vec![""; added.len()]);
        self.count.set_text(&self.rows.len().to_string());
    }
    pub(super) fn draw(&mut self) {
        if self.search_rows.is_none() && self.likes_view.is_none() {
            self.render_list();
        }
    }
    pub(super) fn render_list(&mut self) {
        self.catalog.render(self.search_rows.is_some());
        self.studio.nav.set_visible(self.search_rows.is_none());
        self.list.set_single_click_activate(self.search_rows.is_some() && self.catalog.cards());
        let browsing = self.search_rows.is_some() || self.likes_view.is_some();
        let rows = self.search_rows.as_ref().or(self.likes_view.as_ref()).unwrap_or(&self.rows);
        let wave = !browsing && self.mode == "wave";
        let likes = self.search_rows.is_none() && (browsing || self.mode == "sync" && strv(&self.cfg["source"]).is_empty());
        for (widget, on) in [
            (self.studio.wave.upcast_ref::<gtk::Widget>(), wave),
            (self.studio.likes.upcast_ref(), likes),
            (
                self.studio.playlist.upcast_ref(),
                !browsing && !likes && self.mode == "sync",
            ),
        ] {
            if on {
                widget.add_css_class("wave")
            } else {
                widget.remove_css_class("wave")
            }
        }
        self.heading.set_text(match self.mode {
            _ if self.search_rows.is_some() => self.catalog.heading(),
            "catalog" if !browsing => &self.catalog.queue_name,
            "recent" if !browsing => "Из истории",
            _ if browsing => "Мне нравится",
            "wave" => "Моя волна",
            "sync" if strv(&self.cfg["source"]).is_empty() => "Мне нравится",
            "sync" => "Плейлист",
            _ => "Яндекс Музыка",
        });
        self.count.set_text(&rows.len().to_string());
        let current = if browsing { None } else { self.idx };
        {
            let mut s = self.thumbs.shared.borrow_mut();
            s.current = current;
            s.tracks = rows.iter().map(Track::new).collect();
            if self.search_rows.is_some() && self.catalog.cards(){
                for row in &mut s.tracks {row.duration="›".into();}
            }
        }
        self.thumbs
            .store
            .splice(0, self.thumbs.store.n_items(), &vec![""; rows.len()]);
        self.thumbs
            .selection
            .set_selected(current.map_or(gtk::INVALID_LIST_POSITION, |i| i as u32));
        if current.is_none() {
            self.scroll.vadjustment().set_value(0.);
        }
    }
}
