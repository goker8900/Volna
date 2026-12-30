use super::*;

const KINDS: [(&str, &str); 4] = [
    ("tracks", "Треки"),
    ("artists", "Исполнители"),
    ("albums", "Альбомы"),
    ("playlists", "Плейлисты"),
];

pub(super) struct Catalog {
    bar: gtk::Box,
    tabs: Vec<gtk::Button>,
    back: gtk::Button,
    pub category: usize,
    pub query: String,
    detail: Option<String>,
    pub queue_name: String,
}
impl Catalog {
    pub fn new(tx: &Tx, head: &gtk::Box, right: &gtk::Box) -> Self {
        let back = btn("←", tx, || SearchBack);
        back.set_tooltip_text(Some("Вернуться к результатам"));
        head.prepend(&back);
        back.set_visible(false);
        let bar = gtk::Box::new(H, 4);
        bar.add_css_class("catalog");
        let mut tabs = vec![];
        for (i, (_, name)) in KINDS.iter().enumerate() {
            let b = btn(name, tx, move || Category(i));
            b.set_hexpand(true);
            bar.append(&b);
            tabs.push(b);
        }
        right.append(&bar);
        bar.set_visible(false);
        Self {
            bar,
            tabs,
            back,
            category: 0,
            query: String::new(),
            detail: None,
            queue_name: String::new(),
        }
    }
    pub fn render(&self, active: bool) {
        self.bar.set_visible(active);
        self.back.set_visible(active && self.detail.is_some());
        for (i, b) in self.tabs.iter().enumerate() {
            if i == self.category {
                b.add_css_class("wave")
            } else {
                b.remove_css_class("wave")
            }
        }
    }
    pub fn cards(&self) -> bool {
        self.category != 0 && self.detail.is_none()
    }
    pub fn heading(&self) -> &str {
        self.detail.as_deref().unwrap_or(KINDS[self.category].1)
    }
}
impl App {
    pub(super) fn lookup(&mut self, query: String, card: Option<(String, String)>) {
        let kind = KINDS[self.catalog.category].0;
        let (kind, key) = match card {
            Some((name, id)) => {
                self.catalog.detail = Some(name);
                (kind.trim_end_matches('s'), id)
            }
            None => {
                self.catalog.detail = None;
                (kind, query.clone())
            }
        };
        self.catalog.query = query.clone();
        self.search_id += 1;
        let id = self.search_id;
        self.search_rows = Some(Vec::new());
        self.studio.pages.set_visible_child_name("list");
        self.render_list();
        self.heading.set_text("Ищу в Яндексе…");
        let (tx, token, profile) = (self.tx.clone(), self.token.clone(), self.profile.clone());
        thread::spawn(move || {
            let result = crate::search::browse(&token, &profile, kind, &key);
            let _ = tx.send(SearchResult(id, result));
        });
    }
}
