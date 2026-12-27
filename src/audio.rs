use std::ffi::{c_char, c_void, CString};
type Handle = *mut c_void;
#[repr(C)]
struct Event {
    kind: i32,
    error: i32,
    userdata: u64,
    data: Handle,
}
#[link(name = "mpv")]
extern "C" {
    fn mpv_get_property_string(h: Handle, key: *const c_char) -> *mut c_char;
    fn mpv_free(p: *mut c_void);
    fn mpv_create() -> Handle;
    fn mpv_initialize(h: Handle) -> i32;
    fn mpv_terminate_destroy(h: Handle);
    fn mpv_set_option_string(h: Handle, k: *const c_char, v: *const c_char) -> i32;
    fn mpv_command(h: Handle, args: *const *const c_char) -> i32;
    fn mpv_get_property(h: Handle, k: *const c_char, fmt: i32, out: Handle) -> i32;
    fn mpv_wait_event(h: Handle, timeout: f64) -> *const Event;
}
pub struct Audio(Handle);
impl Drop for Audio {
    fn drop(&mut self) {
        unsafe { mpv_terminate_destroy(self.0) }
    }
}
impl Audio {
    pub fn new(silent: bool) -> Self {
        unsafe {
            let h = mpv_create();
            assert!(!h.is_null());
            for (k, v) in [
                ("vid", "no"),
                ("audio-display", "no"),
                ("config", "no"),
                ("terminal", "no"),
                ("ytdl", "no"),
                ("network-timeout", "12"),
                ("idle", "yes"),
                ("prefetch-playlist", "yes"),
                ("gapless-audio", "yes"),
                ("demuxer-readahead-secs", "15"),
                ("audio-samplerate", "48000"),
                ("cache-on-disk", "no"),
                ("audio-client-name", "Volna"),
            ] {
                mpv_set_option_string(
                    h,
                    CString::new(k).unwrap().as_ptr(),
                    CString::new(v).unwrap().as_ptr(),
                );
            }
            if silent {
                mpv_set_option_string(h, c"ao".as_ptr(), c"null".as_ptr());
            }
            assert!(mpv_initialize(h) >= 0);
            let audio = Self(h);
            audio.cmd(&["af","add","@meter:lavfi=[astats=metadata=1:reset=1:measure_perchannel=none:measure_overall=RMS_level]"]);
            audio
        }
    }
    pub fn cmd(&self, a: &[&str]) -> bool {
        let Ok(args) = a
            .iter()
            .map(|s| CString::new(*s))
            .collect::<Result<Vec<_>, _>>()
        else {
            return false;
        };
        let mut ptrs: Vec<_> = args.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        unsafe { mpv_command(self.0, ptrs.as_ptr()) >= 0 }
    }
    pub fn number(&self, k: &str) -> f64 {
        let mut value = 0f64;
        unsafe {
            mpv_get_property(
                self.0,
                CString::new(k).unwrap().as_ptr(),
                5,
                (&mut value as *mut f64).cast(),
            );
        }
        value
    }
    pub fn event(&self) -> Option<i32> {
        unsafe {
            loop {
                let e = &*mpv_wait_event(self.0, 0.0);
                match e.kind {
                    0 => return None,
                    8 => return Some(1),
                    7 if !e.data.is_null() => match *(e.data as *const i32) {
                        0 => return Some(2),
                        4 => return Some(-1),
                        _ => (),
                    },
                    _ => (),
                }
            }
        }
    }
}
#[test]
fn silent_playback() {
    let a = Audio::new(true);
    for _ in 0..2 {
        assert!(a.cmd(&["loadfile", "av://lavfi:anullsrc=d=0.4", "replace"]));
        let mut started = false;
        let mut ended = false;
        for _ in 0..200 {
            match a.event() {
                Some(1) => {
                    started = true;
                    assert!(a.cmd(&["set", "pause", "yes"]));
                    assert!(a.cmd(&["set", "pause", "no"]));
                }
                Some(2) => {
                    ended = true;
                    break;
                }
                Some(-1) => panic!("playback failed"),
                _ => (),
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(started && ended);
    }
}
#[test]
fn queued_transitions() {
    use std::time::{Duration, Instant};
    for manual in [false, true] {
        let a = Audio::new(true);
        let file = "av://lavfi:anullsrc=d=1.5";
        assert!(a.cmd(&["loadfile", file, "replace"]));
        let mut start = None;
        let mut boundary = None;
        let mut passed = false;
        for _ in 0..4000 {
            match a.event() {
                Some(1) if start.is_none() => {
                    start = Some(Instant::now());
                    assert!(a.cmd(&["loadfile", file, "append"]));
                }
                Some(1) => {
                    let gap = Instant::now().duration_since(boundary.unwrap());
                    println!("manual={manual}, transition={gap:?}");
                    assert!(gap < Duration::from_millis(300));
                    passed = true;
                    break;
                }
                Some(2) => boundary = Some(Instant::now()),
                Some(-1) => panic!("error"),
                _ => (),
            }
            if manual
                && start.is_some_and(|t| t.elapsed() > Duration::from_millis(550))
                && boundary.is_none()
            {
                boundary = Some(Instant::now());
                assert!(a.cmd(&["playlist-next", "force"]));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(passed);
    }
}
#[test]
fn network_prefetch() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/silence.wav", server.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let (mut socket, _) = server.accept().unwrap();
        let mut buf = [0; 4096];
        let _ = socket.read(&mut buf);
        let _ = tx.send(Instant::now());
        thread::sleep(Duration::from_millis(350));
        let mut wav = b"RIFF".to_vec();
        wav.extend(16036u32.to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]);
        wav.extend(8000u32.to_le_bytes());
        wav.extend(16000u32.to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend(16000u32.to_le_bytes());
        wav.resize(16044, 0);
        let _=write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",wav.len());
        let _ = socket.write_all(&wav);
    });
    let a = Audio::new(true);
    assert!(a.cmd(&["loadfile", "av://lavfi:anullsrc=d=2.5", "replace"]));
    let mut first = true;
    let mut boundary = None;
    for _ in 0..5000 {
        match a.event() {
            Some(1) if first => {
                first = false;
                assert!(a.cmd(&["loadfile", &url, "append"]));
            }
            Some(2) => boundary = Some(Instant::now()),
            Some(1) => {
                let end = boundary.unwrap();
                let request = rx.try_recv().unwrap();
                println!(
                    "head start {:?}, transition {:?}",
                    end.duration_since(request),
                    end.elapsed()
                );
                assert!(end.duration_since(request) > Duration::from_millis(350));
                assert!(end.elapsed() < Duration::from_millis(300));
                return;
            }
            Some(-1) => panic!("error"),
            _ => (),
        }
        thread::sleep(Duration::from_millis(1));
    }
    panic!("timeout");
}
impl Audio {
    pub fn rms(&self) -> f64 {
        unsafe {
            let p = mpv_get_property_string(
                self.0,
                c"af-metadata/meter/lavfi.astats.Overall.RMS_level".as_ptr(),
            );
            if p.is_null() {
                return 0.35;
            }
            let n = std::ffi::CStr::from_ptr(p)
                .to_string_lossy()
                .parse::<f64>()
                .unwrap_or(-60.);
            mpv_free(p.cast());
            ((n + 48.) / 42.).clamp(0., 1.)
        }
    }
    pub fn underwater(&self, on: bool) -> bool {
        if on {
            self.cmd(&["af", "add", "@water:lavfi=[lowpass=f=1050:p=2,volume=-9dB]"])
        } else {
            self.cmd(&["af", "remove", "@water"])
        }
    }
}
#[test]
fn filter_toggle() {
    let a = Audio::new(true);
    assert!(a.underwater(true));
    assert!(a.cmd(&["loadfile", "av://lavfi:anullsrc=d=2", "replace"]));
    for _ in 0..100 {
        if a.event() == Some(1) {
            assert!(a.underwater(false));
            assert!(a.underwater(true));
            assert!(a.underwater(false));
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("audio not started")
}
#[test]
fn meter_reads_silence() {
    let a = Audio::new(true);
    assert!(a.cmd(&["loadfile", "av://lavfi:anullsrc=d=2", "replace"]));
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(12));
        if a.rms() < 0.08 {
            return;
        }
    }
    panic!("meter {}", a.rms())
}
