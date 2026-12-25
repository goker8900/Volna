use super::*;
use gtk::{
    gio,
    glib::{variant::ObjectPath, Variant},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
const PATH: &str = "/org/mpris/MediaPlayer2";
const REACTIONS: &str = "local.volna.Reactions";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
type Map = HashMap<String, Variant>;
#[derive(Default)]
struct Snapshot {
    props: Map,
    feedback: Map,
    pos: i64,
    length: i64,
    track: String,
}
pub(super) struct Media {
    connection: gio::DBusConnection,
    state: Rc<RefCell<Snapshot>>,
}
impl Media {
    pub(super) fn new(tx: Tx, window: &gtk::ApplicationWindow) -> Result<Self, glib::Error> {
        let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
        let xml = gio::DBusNodeInfo::for_xml(include_str!("mpris.xml"))?;
        let state = Rc::new(RefCell::new(Snapshot::default()));
        for name in ["org.mpris.MediaPlayer2", PLAYER, REACTIONS] {
            let win = window.downgrade();
            let (read, cmd, sender, set) = (state.clone(), state.clone(), tx.clone(), tx.clone());
            conn.register_object(PATH, &xml.lookup_interface(name).unwrap())
                .property(move |_, _, _, _, prop| {
                    let s = read.borrow();
                    if name == REACTIONS {
                        return s.feedback[prop].clone();
                    }
                    match prop {
                        "CanQuit" | "CanRaise" | "CanControl" => true.to_variant(),
                        "Identity" => "Volna".to_variant(),
                        "DesktopEntry" => "local.volna.Player".to_variant(),
                        "SupportedUriSchemes" | "SupportedMimeTypes" => {
                            Vec::<String>::new().to_variant()
                        }
                        "Position" => s.pos.to_variant(),
                        "Rate" | "MinimumRate" | "MaximumRate" => 1f64.to_variant(),
                        _ => s
                            .props
                            .get(prop)
                            .cloned()
                            .unwrap_or_else(|| false.to_variant()),
                    }
                })
                .set_property(move |_, _, _, _, k, v| {
                    let Some(n) = v.get::<f64>().filter(|v| v.is_finite()) else {
                        return false;
                    };
                    match k {
                        "Volume" => set.send(RemoteVolume(100. * n.clamp(0., 1.))).is_ok(),
                        "Rate" => n == 1.,
                        _ => false,
                    }
                })
                .method_call(move |_, _, _, _, method, args, reply| {
                    let s = cmd.borrow();
                    let status = s
                        .props
                        .get("PlaybackStatus")
                        .and_then(Variant::str)
                        .unwrap_or("Stopped");
                    let action = match method {
                        "ToggleWater" => Some(SwitchWater),
                        "ToggleVoice" => Some(SwitchVoice),
                        "Like" | "Dislike" => {
                            let id = args.child_get::<String>(0);
                            if id.is_empty()
                                || s.feedback["Track"].str() != Some(id.as_str())
                                || s.feedback["Busy"].get::<bool>() != Some(false)
                            {
                                reply.return_dbus_error(
                                    "local.volna.NotReady",
                                    "Track changed or busy",
                                );
                                return;
                            }
                            Some(IslandVote(id, if method == "Like" { 1 } else { -1 }))
                        }
                        "Raise" => {
                            if let Some(w) = win.upgrade() {
                                w.present()
                            }
                            None
                        }
                        "Quit" => {
                            if let Some(w) = win.upgrade() {
                                w.close()
                            }
                            None
                        }
                        "PlayPause" => Some(Toggle),
                        "Next" => Some(Next),
                        "Previous" => Some(Prev),
                        "Play" if status != "Playing" => Some(Toggle),
                        "Pause" if status == "Playing" => Some(Toggle),
                        "Stop" => Some(RemoteStop),
                        "Seek" if s.length > 0 => {
                            let pos = s.pos.saturating_add(args.child_get::<i64>(0));
                            if pos > s.length {
                                Some(Next)
                            } else {
                                Some(Seek(100. * pos.max(0) as f64 / s.length as f64))
                            }
                        }
                        "SetPosition"
                            if s.length > 0
                                && args.child_value(0).str() == Some(s.track.as_str()) =>
                        {
                            let pos = args.child_get::<i64>(1);
                            (0..=s.length)
                                .contains(&pos)
                                .then(|| Seek(100. * pos as f64 / s.length as f64))
                        }
                        _ => None,
                    };
                    if let Some(event) = action {
                        let _ = sender.send(event);
                    }
                    reply.return_value(None);
                })
                .build()?;
        }
        let _ = gio::bus_own_name_on_connection(
            &conn,
            "org.mpris.MediaPlayer2.volna",
            gio::BusNameOwnerFlags::NONE,
            |_, _| {},
            |_, _| eprintln!("MPRIS name unavailable"),
        );
        Ok(Self {
            connection: conn,
            state,
        })
    }
    pub(super) fn update(&self, a: &App) {
        let mut s = self.state.borrow_mut();
        let feedback = Map::from([
            ("Water".into(), a.water.is_active().to_variant()),
            ("Listening".into(), a.voice.ready.to_variant()),
            (
                "Track".into(),
                if a.active { a.track.as_str() } else { "" }.to_variant(),
            ),
            ("Title".into(), a.title.text().as_str().to_variant()),
            (
                "Rating".into(),
                (a.votes[&a.track].as_i64().unwrap_or(0) as i32).to_variant(),
            ),
            (
                "Busy".into(),
                (a.busy || !a.active || a.token.is_empty()).to_variant(),
            ),
        ]);
        if feedback != s.feedback {
            s.feedback = feedback.clone();
            let _ = self.connection.emit_signal(
                None,
                PATH,
                "org.freedesktop.DBus.Properties",
                "PropertiesChanged",
                Some(&(REACTIONS, feedback, Vec::<String>::new()).to_variant()),
            );
        }
        let mut changes = Map::new();
        let mut set = |k: &str, v: Variant| {
            if s.props.get(k) != Some(&v) {
                changes.insert(k.into(), v);
            }
        };
        set(
            "PlaybackStatus",
            if !a.active {
                "Stopped"
            } else if a.paused {
                "Paused"
            } else {
                "Playing"
            }
            .to_variant(),
        );
        set(
            "Volume",
            (a.cfg["volume"].as_f64().unwrap_or(65.) / 100.).to_variant(),
        );
        let len = if a.active {
            (a.audio.number("duration") * 1e6) as i64
        } else {
            0
        };
        let pos = if a.active {
            (a.audio.number("time-pos") * 1e6) as i64
        } else {
            0
        };
        set("CanSeek", (len > 0).to_variant());
        set("CanPlay", (a.active || !a.rows.is_empty()).to_variant());
        set("CanPause", a.active.to_variant());
        set("CanGoNext", (!a.rows.is_empty()).to_variant());
        set("CanGoPrevious", a.idx.is_some().to_variant());
        let track = if a.active {
            format!(
                "/local/volna/track/t{}",
                a.track.replace(|c: char| !c.is_ascii_alphanumeric(), "_")
            )
        } else {
            String::new()
        };
        if track != s.track || len != s.length || !s.props.contains_key("Metadata") {
            let mut meta = Map::new();
            if a.active {
                meta.insert(
                    "mpris:trackid".into(),
                    ObjectPath::try_from(track.clone()).unwrap().to_variant(),
                );
                meta.insert("mpris:length".into(), len.to_variant());
                meta.insert("xesam:title".into(), a.title.text().as_str().to_variant());
                meta.insert(
                    "xesam:artist".into(),
                    vec![a.artist.text().to_string()].to_variant(),
                );
                if a.art.starts_with("https://avatars.yandex.net/") {
                    meta.insert("mpris:artUrl".into(), a.art.to_variant());
                }
            }
            set("Metadata", meta.to_variant());
        }
        let seeked = track == s.track && len > 0 && s.pos.abs_diff(pos) > 500_000;
        s.track = track;
        s.pos = pos;
        s.length = len;
        if !changes.is_empty() {
            s.props.extend(changes.clone());
            let _ = self.connection.emit_signal(
                None,
                PATH,
                "org.freedesktop.DBus.Properties",
                "PropertiesChanged",
                Some(&(PLAYER, changes, Vec::<String>::new()).to_variant()),
            );
        }
        if seeked {
            let _ = self.connection.emit_signal(
                None,
                PATH,
                PLAYER,
                "Seeked",
                Some(&(pos,).to_variant()),
            );
        }
    }
}
