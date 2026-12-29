use super::*;
use std::process::ChildStdin;

fn valid(id: &str) -> bool {
    id == "music"
        || id
            .strip_prefix("ya-")
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
}
pub(super) fn registry() -> PathBuf {
    PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap())
        .join(".config/VolnaLocal/accounts.json")
}
pub(super) fn accounts() -> V {
    fs::read(registry())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(json!({"active":"music","profiles":{}}))
}
pub(super) fn settings(id: &str) -> PathBuf {
    registry().with_file_name(if id == "music" || !valid(id) {
        "native.json".to_string()
    } else {
        format!("{id}.json")
    })
}
pub(super) fn config(p: &PathBuf) -> V {
    let mut cfg: V = fs::read(p)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .filter(V::is_object)
        .unwrap_or(json!({}));
    if !cfg["history"].is_array() {
        cfg["history"] = json!([]);
    }
    if !cfg["cache"].is_object() {
        cfg["cache"] = json!({});
    }
    if !cfg["source"].is_string() {
        cfg["source"] = json!("");
    }
    cfg
}
pub(super) fn lookup(id: &str) -> String {
    if !valid(id) {
        return String::new();
    }
    #[cfg(windows)]
    let result = crate::command(crate::PYTHON)
        .args([
            "-c",
            "import profiles,sys; print(profiles.secret(sys.argv[1]))",
            id,
        ])
        .output();
    #[cfg(not(windows))]
    let result = crate::command("secret-tool")
        .args(["lookup", "application", "volna-local", "account", id])
        .output();
    result
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}
pub(super) struct Voice {
    pub input: Option<ChildStdin>,
    pub serial: u64,
    pub ready: bool,
}
impl App {
    pub(super) fn apply_glass(&self) {
        let opacity = 1. - self.cfg["glass"].as_f64().unwrap_or(22.).clamp(0., 50.) / 100.;
        self.glass.load_from_string(&format!(
            "window.volna {{background-color:rgba(9,10,21,{opacity:.2});}}"
        ));
    }
    pub(super) fn menu(&self) {
        self.apply_glass();
        let accounts = accounts();
        let items = gtk::Box::new(D, 6);
        items.append(&label("Яндекс Музыка", "heading"));
        if let Some(list) = accounts["profiles"].as_object() {
            for (id, account) in list {
                let current = *id == self.profile;
                let name = format!(
                    "{}{}  ·  {}",
                    if current { "●  " } else { "" },
                    strv(&account["name"]),
                    strv(&account["uid"])
                );
                let key = id.clone();
                let b = btn(&name, &self.tx, move || Select(key.clone()));
                b.set_sensitive(!current || self.token.is_empty());
                items.append(&b);
            }
        }
        let add = btn("＋  Добавить аккаунт", &self.tx, || Login);
        items.append(&add);
        for (key, name, max, default) in [
            ("glass", "Прозрачность окна, %", 50., 22.),
            ("overlap", "Кроссфейд, с", 8., 3.),
        ] {
            items.append(&label(name, "muted"));
            let control = gtk::Scale::with_range(H, 0., max, 1.);
            control.set_value(self.cfg[key].as_f64().unwrap_or(default));
            control.set_draw_value(true);
            control.set_digits(0);
            control.set_value_pos(gtk::PositionType::Right);
            let tx = self.tx.clone();
            control.connect_value_changed(move |v| {
                let _ = tx.send(Setting(key, v.value()));
            });
            items.append(&control);
        }
        let pop = gtk::Popover::new();
        pop.set_child(Some(&items));
        self.login.set_popover(Some(&pop));
        self.login.set_label(if self.token.is_empty() {
            "Войти в Яндекс"
        } else {
            "Профили"
        });
    }
    pub(super) fn switch(&mut self, id: String) {
        self.login.popdown();
        let mut list = accounts();
        if !valid(&id) || !list["profiles"][&id].is_object() {
            return;
        }
        let t = lookup(&id);
        if t.is_empty() {
            self.status
                .set_text("Не удалось открыть ключ. Войди в нужный аккаунт ещё раз.");
            return;
        }
        list["active"] = json!(id);
        let tmp = registry().with_extension("new");
        #[cfg(unix)]
        use std::os::unix::fs::PermissionsExt;
        let saved = fs::write(&tmp, list.to_string());
        #[cfg(unix)]
        let saved =
            saved.and_then(|_| fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600)));
        if saved.and_then(|_| fs::rename(tmp, registry())).is_err() {
            self.status.set_text("Не удалось сохранить выбор аккаунта");
            return;
        }
        self.event(RemoteStop);
        self.generation += 1;
        self.vote_job += 1;
        self.save();
        self.profile = id;
        self.path = settings(&self.profile);
        self.cfg = config(&self.path);
        self.token = t;
        self.votes = V::Null;
        self.busy = false;
        self.track.clear();
        self.lyrics();
        self.studio_menu();
        self.last.clear();
        self.live = json!([]);
        self.idx = None;
        self.rows.clear();
        self.likes_view = None;
        self.search_rows=None;self.search_id+=1;self.browse_id+=1;self.query.set_text("");
        self.art.clear();
        self.cover.set(None);
        self.title.set_text("Выбери трек");
        self.artist.set_text("");
        self.timing.set_text("");
        self.badge.set_text("●   ЯНДЕКС МУЗЫКА");
        self.restore = None;
        self.sleeping = false;
        self.event(Sleep(0));
        self.source.set_text(strv(&self.cfg["source"]));
        self.volume_slider
            .set_value(self.cfg["volume"].as_f64().unwrap_or(65.));
        self.water.set_active(self.cfg["water"] == true);
        self.menu();
        self.vote(0);
        self.load("preview", String::new());
    }
    pub(super) fn listen(&mut self, on: bool) {
        self.voice.serial += 1;
        self.voice.input.take();
        self.voice.ready = false;
        let _ = fs::write(
            registry().with_file_name("voice.enabled"),
            if on { "1" } else { "0" },
        );
        if !on {
            self.mic.set_label("Микрофон выкл.");
            return;
        }
        self.mic.set_label("Запуск микрофона…");
        let Ok(mut child) = crate::command(crate::PYTHON)
            .arg("voice.py")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            self.mic.set_active(false);
            return;
        };
        self.voice.input = child.stdin.take();
        let (tx, seq) = (self.tx.clone(), self.voice.serial);
        thread::spawn(move || {
            for line in BufReader::new(child.stdout.take().unwrap())
                .lines()
                .map_while(Result::ok)
            {
                if tx.send(Heard(seq, line)).is_err() {
                    break;
                }
            }
            let _ = child.wait();
            let _ = tx.send(Heard(seq, "failed".into()));
        });
    }
    pub(super) fn heard(&mut self, line: &str) {
        match line {
            "ready" => {
                self.voice.ready = true;
                self.mic.set_label("●  Слушаю")
            }
            "failed" => {
                self.mic.set_active(false);
                self.status
                    .set_text("Микрофон недоступен. Проверь источник звука и включи его снова.")
            }
            "pause" if self.active && !self.paused => self.event(Toggle),
            "play" if !self.active || self.paused => self.event(Toggle),
            "next" => self.event(Next),
            "prev" => self.event(Prev),
            "up" | "down" => self
                .volume_slider
                .set_value(self.volume_slider.value() + if line == "up" { 10. } else { -10. }),
            "water" | "dry" => self.water.set_active(line == "water"),
            "like" | "dislike"
                if self.active && !self.track.is_empty() && !self.busy && !self.votes.is_null() =>
            {
                let choice = if line == "like" { 1 } else { -1 };
                if self.votes[&self.track] != choice {
                    self.vote(choice)
                }
            }
            "wave" => self.event(Load("wave", String::new())),
            _ => (),
        }
    }
}
#[test]
fn separate_settings() {
    assert!(valid("ya-232"));
    assert!(!valid("ya-../secret"));
    assert_ne!(settings("music"), settings("ya-232"));
    assert_ne!(settings("ya-232"), settings("ya-233"))
}
