use super::*;
pub(super) struct Studio {
    pub wave: gtk::Button,
    pub likes: gtk::Button,
    pub playlist: gtk::MenuButton,
    pub panel: gtk::Box,
    pub pages: gtk::Stack,
    pub history: gtk::Box,
    pub lines: Vec<(u64, String)>,
    pub words: [gtk::Label; 3],
    pub meter: f64,
    pub duck: bool,
    pub watcher: Option<std::process::Child>,
    pub last: Instant,
    pub quiet: u8,
    pub settings: gtk::Box,
    pub revision: u64,
}
impl Drop for Studio {
    fn drop(&mut self) {
        self.stop();
    }
}
impl Studio {
    pub fn stop(&mut self) {
        if let Some(mut p) = self.watcher.take() {
            let _ = p.kill();
            let _ = p.wait();
        }
    }
    pub fn new(
        wave: &gtk::Button,
        likes: &gtk::Button,
        playlist: &gtk::MenuButton,
        right: &gtk::Box,
        scroll: &gtk::ScrolledWindow,
        top: &gtk::Box,
        tx: &Tx,
    ) -> Self {
        let pages = gtk::Stack::new();
        pages.set_transition_type(gtk::StackTransitionType::Crossfade);
        pages.set_vexpand(true);
        let nav = gtk::StackSwitcher::new();
        nav.set_stack(Some(&pages));
        nav.set_halign(gtk::Align::Center);
        nav.add_css_class("tabs");
        right.remove(scroll);
        right.append(&nav);
        right.append(&pages);
        pages.add_titled(scroll, Some("list"), "Треки");
        let history = gtk::Box::new(D, 4);
        let h = gtk::ScrolledWindow::new();
        h.set_hscrollbar_policy(gtk::PolicyType::Never);
        h.set_child(Some(&history));
        pages.add_titled(&h, Some("past"), "История");
        let panel = gtk::Box::new(D, 20);
        panel.set_valign(gtk::Align::Center);
        let words = [
            label("", "verse"),
            label("Открой текст в формате LRC", "lyric"),
            label("", "verse"),
        ];
        for l in &words {
            l.set_max_width_chars(28);
            l.set_lines(3);
            l.set_wrap(true);
            l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            l.set_justify(gtk::Justification::Center);
            l.set_xalign(0.5);
            panel.append(l);
        }
        panel.append(&btn("Открыть LRC", tx, || Import));
        pages.add_titled(&panel, Some("lyrics"), "Текст");
        let settings = gtk::Box::new(D, 10);
        settings.set_width_request(288);
        let pop = gtk::Popover::new();
        pop.set_child(Some(&settings));
        let menu = gtk::MenuButton::new();
        menu.set_icon_name("emblem-system-symbolic");
        menu.set_tooltip_text(Some("Звук, оформление и настройки волны"));
        menu.set_popover(Some(&pop));
        top.append(&menu);
        Self {
            wave: wave.clone(),
            likes: likes.clone(),
            playlist: playlist.clone(),
            panel,
            pages,
            history,
            words,
            lines: vec![],
            meter: 0.,
            duck: false,
            watcher: None,
            last: Instant::now(),
            quiet: 0,
            settings,
            revision: 0,
        }
    }
}
fn parse(s: &str) -> Vec<(u64, String)> {
    let mut out = vec![];
    for line in s.trim_start_matches('\u{feff}').lines() {
        let mut rest = line.trim();
        let mut times = vec![];
        while let Some((stamp, tail)) = rest.strip_prefix('[').and_then(|s| s.split_once(']')) {
            rest = tail;
            if let Some((m, s)) = stamp.split_once(':') {
                if let (Ok(m), Ok(s)) = (m.parse::<u32>(), s.parse::<f64>()) {
                    if (0.0..60.).contains(&s) {
                        times.push(m as u64 * 60000 + (s * 1000.).round() as u64);
                    }
                }
            }
        }
        for t in times {
            out.push((t, rest.trim().to_owned()));
        }
    }
    out.sort_by_key(|r| r.0);
    out
}
impl App {
    pub(super) fn studio_menu(&mut self) {
        let b = &self.studio.settings;
        while let Some(x) = b.first_child() {
            b.remove(&x);
        }
        b.append(&label("Моя волна", "heading"));
        let mood = gtk::DropDown::from_strings(&[
            "Любое настроение",
            "Бодрое",
            "Спокойное",
            "Весёлое",
            "Грустное",
        ]);
        let pick = gtk::DropDown::from_strings(&[
            "Разные треки",
            "Больше знакомого",
            "Новые открытия",
            "Популярное",
        ]);
        mood.set_selected(self.cfg["mood"].as_u64().unwrap_or(0) as u32);
        pick.set_selected(self.cfg["pick"].as_u64().unwrap_or(0) as u32);
        b.append(&mood);
        b.append(&pick);
        b.append(&btn(
            "Применить в Яндексе",
            &self.tx,
            move || Tune(mood.selected(), pick.selected()),
        ));
        for (key, name, default) in [
            ("motion", "Плавное свечение и вращение пластинки", true),
            ("smart", "Адаптивный кроссфейд", true),
            ("night", "Затухание за минуту до сна", true),
            ("discord", "Под водой при звуке Discord", false),
            ("updates", "Проверять обновления при запуске", false),
        ] {
            let c = gtk::CheckButton::with_label(name);
            c.set_active(self.cfg[key].as_bool().unwrap_or(default));
            let tx = self.tx.clone();
            c.connect_toggled(move |c| {
                let _ = tx.send(OptionSet(key, c.is_active()));
            });
            b.append(&c);
        }
        b.append(&btn("Проверить обновления", &self.tx, || Updates));
        self.recent();
        self.watch_discord();
    }
    pub(super) fn recent(&self) {
        let b = &self.studio.history;
        while let Some(x) = b.first_child() {
            b.remove(&x);
        }
        if let Some(rows) = self.cfg["recent"].as_array() {
            for t in rows.iter().take(50) {
                let row = t.clone();
                let bt = btn("", &self.tx, move || Replay(row.clone()));
                let l = label(&format!("{}   ·   {}", strv(&t[0]), strv(&t[1])), "name");
                l.set_max_width_chars(36);
                bt.set_child(Some(&l));
                b.append(&bt);
            }
        }
        if b.first_child().is_none() {
            b.append(&label("Здесь появятся прослушанные треки", "muted"));
        }
    }
    pub(super) fn played(&mut self, p: &V) {
        let mut rows = self.cfg["recent"]
            .take()
            .as_array()
            .cloned()
            .unwrap_or_default();
        rows.retain(|t| t[2] != p["id"]);
        rows.insert(
            0,
            json!([
                p["name"],
                p["artist"],
                p["id"],
                (self.audio.number("duration") * 1000.) as u64
            ]),
        );
        rows.truncate(50);
        self.cfg["recent"] = V::Array(rows);
        self.recent();
        self.lyrics();
    }
    fn lrc(&self) -> PathBuf {
        self.path
            .with_file_name(format!("{}-{}.lrc", self.profile, self.track))
    }
    pub(super) fn lyrics(&mut self) {
        self.studio.lines =
            if !self.track.is_empty() && self.track.bytes().all(|b| b.is_ascii_digit()) {
                fs::read_to_string(self.lrc())
                    .map(|s| parse(&s))
                    .unwrap_or_default()
            } else {
                vec![]
            };
        for l in &self.studio.words {
            l.set_text("");
        }
        self.studio.words[1].set_text("Открой текст в формате LRC");
    }
    pub(super) fn import(&self) {
        if self.track.is_empty() {
            self.status.set_text("Сначала включи трек");
            return;
        }
        let path = self.lrc();
        let tx = self.tx.clone();
        let id = self.track.clone();
        let filter = gtk::FileFilter::new();
        filter.add_suffix("lrc");
        let dialog = gtk::FileDialog::builder()
            .title("Текст с временными метками")
            .default_filter(&filter)
            .build();
        dialog.open(
            self.studio
                .panel
                .root()
                .and_downcast::<gtk::Window>()
                .as_ref(),
            None::<&gtk::gio::Cancellable>,
            move |r| {
                if let Ok(f) = r {
                    let ok = f
                        .path()
                        .and_then(|p| fs::read_to_string(p).ok())
                        .filter(|s| s.len() < 1000000 && !parse(s).is_empty())
                        .is_some_and(|s| fs::write(path, s).is_ok());
                    let _ = tx.send(Imported(id, ok));
                }
            },
        );
    }
    pub(super) fn studio_tick(&mut self) {
        let s = &mut self.studio;
        if !s.lines.is_empty() && s.panel.is_mapped() {
            let i = s
                .lines
                .partition_point(|(ms, _)| *ms <= (self.audio.number("time-pos") * 1000.) as u64);
            for (j, l) in s.words.iter().enumerate() {
                let v = s
                    .lines
                    .get((i + j).wrapping_sub(2))
                    .map(|r| r.1.as_str())
                    .unwrap_or("");
                if l.text() != v {
                    l.set_text(v);
                }
            }
        }
        if self.active && !self.paused {
            let v = self.audio.rms();
            s.meter = s.meter * 0.68 + v * 0.32;
            s.quiet = if v < 0.08 {
                s.quiet.saturating_add(1)
            } else {
                0
            };
        }
        self.cover.level.set(s.meter);
        if s.last.elapsed().as_secs() >= 2 {
            s.last = Instant::now();
            if s.watcher
                .as_mut()
                .is_some_and(|p| matches!(p.try_wait(), Ok(Some(_))))
            {
                s.watcher = None;
                self.status.set_text("Монитор Discord остановлен");
                let revision = s.revision;
                self.event(Duck(revision, false));
            }
        }
    }
    pub(super) fn watch_discord(&mut self) {
        self.studio.stop();
        self.studio.revision += 1;
        let rev = self.studio.revision;
        self.event(Duck(rev, false));
        if self.cfg["discord"] != true {
            return;
        }
        let Ok(mut p) = crate::command(crate::PYTHON)
            .arg("discord_audio.py")
            .arg(std::process::id().to_string())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            self.status.set_text("Монитор Discord недоступен");
            return;
        };
        let out = p.stdout.take().unwrap();
        let tx = self.tx.clone();
        self.studio.watcher = Some(p);
        thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(Duck(rev, line == "1")).is_err() {
                    break;
                }
            }
        });
    }
}
#[test]
fn lrc_times() {
    assert_eq!(
        parse("[00:05][00:01.20]abc\n[ar:test]"),
        vec![(1200, "abc".into()), (5000, "abc".into())]
    );
}
pub(super) fn pin(w: &gtk::ApplicationWindow, on: bool) {
    w.set_title(Some(if on { "Volna Mini" } else { "Volna" }));
    #[cfg(windows)]
    if let Some(s) = w.surface() {
        #[link(name = "gtk-4")]
        extern "C" {
            fn gdk_win32_surface_get_handle(s: *mut std::ffi::c_void) -> isize;
        }
        #[link(name = "user32")]
        extern "system" {
            fn SetWindowPos(
                hwnd: isize,
                after: isize,
                x: i32,
                y: i32,
                w: i32,
                h: i32,
                flags: u32,
            ) -> i32;
        }
        unsafe {
            SetWindowPos(
                gdk_win32_surface_get_handle(s.as_ptr().cast()),
                if on { -1 } else { -2 },
                0,
                0,
                0,
                0,
                19,
            );
        }
    }
}
pub(super) fn reaction(b: &gtk::Button, heart: bool, on: bool) {
    let icon = gtk::DrawingArea::new();
    icon.set_content_width(24);
    icon.set_content_height(24);
    icon.set_draw_func(move |_, c, w, h| {
        c.translate((w - 24) as f64 / 2., (h - 24) as f64 / 2.);
        if on {
            c.set_source_rgb(1., 0.51, 0.68)
        } else {
            c.set_source_rgb(0.91, 0.9, 1.)
        }
        c.set_line_width(1.8);
        c.set_line_cap(gtk::cairo::LineCap::Round);
        if heart {
            c.move_to(12., 21.);
            c.curve_to(9., 18., 2., 13., 2., 8.5);
            c.curve_to(2., 2., 9., 1.5, 12., 6.);
            c.curve_to(15., 1.5, 22., 2., 22., 8.5);
            c.curve_to(22., 13., 15., 18., 12., 21.);
            c.close_path();
            if on {
                let _ = c.fill_preserve();
            }
        } else {
            c.arc(12., 12., 8.5, 0., std::f64::consts::TAU);
            c.move_to(6., 18.);
            c.line_to(18., 6.);
        }
        let _ = c.stroke();
    });
    b.set_child(Some(&icon));
}
