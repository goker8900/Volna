use super::*;

enum State {
    Idle,
    Loading,
    Ready,
    Mixing(f64),
}
pub(super) struct Fade {
    pub other: audio::Audio,
    state: State,
    pub started: bool,
    last: Option<f64>,
    requested: bool,
    pub resolving: bool,
}
impl Fade {
    pub fn busy(&self) -> bool {
        self.requested || self.resolving
    }
    pub fn new(other: audio::Audio) -> Self {
        Self {
            other,
            state: State::Idle,
            started: false,
            last: None,
            requested: false,
            resolving: false,
        }
    }
    pub fn end_overlap(&mut self) {
        if matches!(self.state, State::Mixing(_)) {
            self.clear();
            self.last = None;
        }
    }
    pub fn pause(&self, paused: bool) {
        if matches!(self.state, State::Mixing(_)) {
            self.other
                .cmd(&["set", "pause", if paused { "yes" } else { "no" }]);
        }
    }
    fn clear(&mut self) {
        self.other.cmd(&["stop"]);
        while self.other.event().is_some() {}
        self.state = State::Idle;
        self.requested = false;
        self.resolving = false;
    }
}
// mpv applies a cubic volume curve. Smooth complementary gains avoid summing
// correlated signals above the listener's chosen peak.
fn levels(x: f64) -> (f64, f64) {
    let x = x.clamp(0., 1.);
    let a = x * x * (3. - 2. * x);
    (a.cbrt(), (1. - a).cbrt())
}
fn volume(a: &audio::Audio, v: f64) {
    a.cmd(&["set", "volume", &v.to_string()]);
}
impl App {
    pub(super) fn cancel_switch(&mut self) {
        self.fade.clear();
        self.fade.started = false;
        self.fade.last = None;
    }
    pub(super) fn cue(&mut self) {
        if !matches!(self.fade.state, State::Idle) {
            return;
        }
        if let Some((_, p)) = self.queue.front() {
            let a = &self.fade.other;
            volume(a, 0.);
            a.cmd(&["set", "pause", "yes"]);
            if a.cmd(&["loadfile", strv(&p["url"]), "replace"]) {
                self.fade.state = State::Loading;
            }
        }
    }
    pub(super) fn request_mix(&mut self) {
        if matches!(self.fade.state, State::Mixing(_)) {
            self.fade.clear();
            self.fade.last = None;
        }
        self.fade.requested = true;
        self.cue();
    }
    pub(super) fn fade_tick(&mut self) {
        let sleep = if self.cfg["night"] != false {
            self.deadline
                .map(|d| {
                    (d.saturating_duration_since(Instant::now()).as_secs_f64() / 60.)
                        .min(1.)
                        .cbrt()
                })
                .unwrap_or(1.)
        } else {
            1.
        };
        let level = self.cfg["volume"].as_f64().unwrap_or(65.) * sleep;
        if self.fade.started {
            return;
        }
        if let State::Mixing(duration) = self.fade.state {
            let pos = self.audio.number("time-pos");
            let (new, old) = levels(pos / duration);
            volume(&self.audio, level * new);
            volume(&self.fade.other, level * old);
            if pos >= duration || !self.active {
                self.fade.clear();
                self.fade.last = None;
                self.cue();
            }
            return;
        }
        if self.fade.last != Some(level) {
            volume(&self.audio, level);
            self.fade.last = Some(level);
        }
        self.cue();
        while let Some(ev) = self.fade.other.event() {
            match ev {
                1 => self.fade.state = State::Ready,
                -1 | 2 => {
                    let wanted = self.fade.requested;
                    self.fade.clear();
                    self.queue.clear();
                    self.retry_at = Instant::now() + Duration::from_secs(8);
                    if wanted {
                        self.advance();
                    }
                    return;
                }
                _ => (),
            }
        }
        if !matches!(self.fade.state, State::Ready) || self.queue.is_empty() {
            return;
        }
        let overlap = self.cfg["overlap"].as_f64().unwrap_or(3.).clamp(0., 8.);
        let duration = self.audio.number("duration");
        let left = duration - self.audio.number("time-pos");
        let overlap = if self.cfg["smart"] != false && overlap > 0. {
            let factor = if self.studio.quiet >= 5 {
                1.5
            } else if self.studio.meter > 0.72 {
                0.7
            } else {
                1.
            };
            (overlap * factor).min(8.).min(duration / 4.)
        } else {
            overlap
        };
        if !self.fade.requested
            && (!self.active
                || self.paused
                || duration < overlap * 2.
                || left > overlap
                || overlap == 0.)
        {
            return;
        }
        let seconds = if overlap == 0. || !self.active || self.paused {
            0.15
        } else if self.fade.requested {
            0.85
        } else {
            left.clamp(0.15, overlap.max(0.15))
        };
        if overlap == 0. {
            self.audio.cmd(&["stop"]);
        }
        std::mem::swap(&mut self.audio, &mut self.fade.other);
        self.fade.state = State::Mixing(seconds);
        self.fade.requested = false;
        self.fade.last = None;
        self.fade.started = true;
        self.audio
            .cmd(&["set", "pause", if self.sleeping { "yes" } else { "no" }]);
    }
}
#[test]
fn transition_levels() {
    assert_eq!(levels(0.), (0., 1.));
    assert_eq!(levels(1.), (1., 0.));
    for n in 1..100 {
        let (a, b) = levels(n as f64 / 100.);
        assert!(a > 0. && b > 0.);
        assert!((a.powi(3) + b.powi(3) - 1.).abs() < 1e-8);
    }
}

#[test]
fn two_streams_pause_and_resume() {
    let first = audio::Audio::new(true);
    let mut second = Fade::new(audio::Audio::new(true));
    for a in [&first, &second.other] {
        assert!(a.cmd(&["loadfile", "av://lavfi:anullsrc=d=8", "replace"]));
        let end = Instant::now() + Duration::from_secs(3);
        while a.number("time-pos") < 0.08 {
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(10));
        }
    }
    second.state = State::Mixing(3.);
    let (a, b) = levels(0.5);
    volume(&first, 65. * a);
    volume(&second.other, 65. * b);
    assert!(first.number("volume") > 0. && second.other.number("volume") > 0.);
    for paused in [true, false] {
        assert!(first.cmd(&["set", "pause", if paused { "yes" } else { "no" }]));
        second.pause(paused);
        thread::sleep(Duration::from_millis(60));
        let positions = || [first.number("time-pos"), second.other.number("time-pos")];
        let before = positions();
        thread::sleep(Duration::from_millis(240));
        for (start, end) in before.into_iter().zip(positions()) {
            if paused {
                assert!((start - end).abs() < 0.03);
            } else {
                assert!(end - start > 0.09);
            }
        }
    }
}
