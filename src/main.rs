#![cfg_attr(windows, windows_subsystem = "windows")]
mod audio;
use serde_json::{json, Value as V};
use std::{
    io::Write,
    process::{Command, Stdio},
};

use urlencoding::encode;
type R = Result<V, String>;

fn call(url: &str, method: &str, auth: &str) -> R {
    if auth.contains(['"', '\u{5c}', '\r', '\n']) {
        return Err("Проверь токен".into());
    }
    let mut c = crate::command("curl");
    c.args([
        "-q",
        "-sS",
        "--connect-timeout",
        "4",
        "--retry",
        "3",
        "--retry-delay",
        "1",
        "--retry-max-time",
        "22",
        "--max-time",
        "18",
        "-X",
        method,
        "-w",
        "\n%{http_code}",
        "-K",
        "-",
        url,
    ]);
    // Send credentials through stdin only
    let config = format!("header = \"Authorization: {auth}\"\n");
    let mut p = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    p.stdin
        .take()
        .unwrap()
        .write_all(config.as_bytes())
        .map_err(|e| e.to_string())?;
    let o = p.wait_with_output().map_err(|e| e.to_string())?;
    let out = String::from_utf8_lossy(&o.stdout);
    let (body, status) = out.rsplit_once('\n').ok_or("Ошибка сети")?;
    let v: V = serde_json::from_str(body).unwrap_or(V::Null);
    if !status.starts_with('2') {
        return Err(format!(
            "HTTP {status} · {}",
            v["error"]["message"]
                .as_str()
                .or(v["error_description"].as_str())
                .unwrap_or(match status {
                    "401" => "Проверь авторизацию",
                    "404" => "Проверь ссылку на плейлист",
                    "429" => "Лимит запросов, подожди",
                    _ => "Проверь соединение и доступ",
                })
        ));
    }
    Ok(v)
}

#[derive(Default)]
struct Player {
    ya: String,
}
impl Player {
    fn run(&mut self, _path: &str, v: V) -> R {
        let arg = v["arg"].as_str().unwrap_or("");
        match arg {
            "search" | "catalog" => {
                let t = &v["track"];
                let q = format!(
                    "{} {}",
                    t[1].as_str().unwrap_or(""),
                    t[0].as_str().unwrap_or("")
                );

                type SearchCache = std::collections::VecDeque<(String, std::time::Instant, Vec<V>)>;
                static CACHE: std::sync::Mutex<SearchCache> =
                    std::sync::Mutex::new(SearchCache::new());
                let key = q.trim().to_lowercase();
                let cached = CACHE.lock().ok().and_then(|c| {
                    c.iter()
                        .find(|(k, at, _)| *k == key && at.elapsed().as_secs() < 600)
                        .map(|r| r.2.clone())
                });
                let rows = if let Some(hit) = cached {
                    hit
                } else {
                    let o = crate::command("node")
                        .arg("search.cjs")
                        .arg(q.trim())
                        .output()
                        .map_err(|e| e.to_string())?;
                    let rows: Vec<V> = serde_json::from_slice(&o.stdout)
                        .map_err(|_| "Поиск Spotify временно недоступен")?;
                    if !rows.is_empty() {
                        if let Ok(mut cache) = CACHE.lock() {
                            cache.push_front((key, std::time::Instant::now(), rows.clone()));
                            cache.truncate(20);
                        }
                    }
                    rows
                };
                if arg == "catalog" {
                    return Ok(json!(rows));
                }
                return best(t, &rows);
            }
            "sync" | "wave" => {
                if let Some(t) = v["token"].as_str().filter(|s| !s.is_empty()) {
                    self.ya = t.trim().into()
                }
                if self.ya.is_empty() {
                    return Err("Нажми «Войти в Яндекс»".into());
                }
                let ya = |p: &str| {
                    call(
                        &format!("https://api.music.yandex.net/{p}"),
                        "GET",
                        &format!("OAuth {}", self.ya),
                    )
                };
                let src = v["src"]
                    .as_str()
                    .unwrap_or("")
                    .split('?')
                    .next()
                    .unwrap()
                    .trim_end_matches('/');
                let p = if arg == "wave" {
                    format!(
                        "rotor/station/user:onyourwave/tracks?settings2=true{}",
                        v["last"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(|s| format!("&queue={}", encode(s)))
                            .unwrap_or_default()
                    )
                } else if src.is_empty() {
                    let a = ya("account/status")?;
                    format!("users/{}/playlists/3", a["result"]["account"]["uid"])
                } else if let Some((u, k)) = src
                    .split_once("/users/")
                    .and_then(|(_, s)| s.split_once("/playlists/"))
                {
                    format!("users/{}/playlists/{}", encode(u), encode(k))
                } else {
                    format!("playlist/{}", encode(src.split('/').next_back().unwrap()))
                };
                let a = ya(&p)?;
                let r = &a["result"];
                let rows = r[if arg == "wave" { "sequence" } else { "tracks" }]
                    .as_array()
                    .ok_or("Не удалось прочитать список Яндекса")?;
                let tracks: Vec<_> = rows
                    .iter()
                    .filter_map(|x| {
                        let t = &x["track"];
                        Some(json!([
                            t["title"].as_str()?,
                            t["artists"][0]["name"].as_str()?,
                            t["id"],
                            t["durationMs"],
                            (["coverUri","ogImage"].iter().filter_map(|k| t[*k].as_str())
                                .chain(t["albums"][0]["coverUri"].as_str())
                                .find(|s| !s.is_empty()).unwrap_or("")),
                            t["artists"]
                                .as_array()?
                                .iter()
                                .filter_map(|a| a["name"].as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ]))
                    })
                    .collect();
                if tracks.is_empty() {
                    return Err("Нет доступных треков".into());
                }
                return Ok(json!(tracks));
            }
            _ => (),
        }

        Err("Неизвестная команда".into())
    }
}

fn norm(s: &V) -> String {
    s.as_str()
        .unwrap_or("")
        .to_lowercase()
        .replace('ё', "е")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}
fn best(t: &V, rows: &[V]) -> R {
    let mut hits = vec![];
    for r in rows {
        if norm(&r[0]) != norm(&t[0])
            || !r[1]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| latin(x) == latin(&t[1])))
        {
            continue;
        }
        let delta = match (r[3].as_u64(), t[3].as_u64()) {
            (Some(a), Some(b)) => a.abs_diff(b),
            _ => 0,
        };
        if delta <= 8500 {
            hits.push((delta, r[2].clone()))
        }
    }
    hits.into_iter()
        .min_by_key(|x| x.0)
        .map(|x| x.1)
        .ok_or("Нет точного совпадения".into())
}
#[test]
fn matching() {
    let t = json!(["Полет", "Кино", 1, 90000]);
    assert_eq!(
        best(
            &t,
            &[
                json!(["Полёт", ["Кино"], "ok", 91000]),
                json!(["Полет", ["Другой"], "bad", 90000])
            ]
        )
        .unwrap(),
        "ok"
    );
    assert!(best(&t, &[json!(["Полет", ["Кино"], "bad", 130000])]).is_err())
}
fn latin(v: &V) -> String {
    let mut s = String::new();
    let letters = [
        "a", "b", "v", "g", "d", "e", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p", "r", "s",
        "t", "u", "f", "kh", "ts", "ch", "sh", "shch", "", "y", "", "e", "yu", "ya",
    ];
    for c in norm(v).chars() {
        if ('а'..='я').contains(&c) {
            s += letters[c as usize - 'а' as usize]
        } else {
            s.push(c)
        }
    }
    s
}
mod ui;
fn main() {
    #[cfg(windows)]
    std::env::set_current_dir(std::env::current_exe().unwrap().parent().unwrap()).unwrap();
    ui::launch()
}

const PYTHON: &str = if cfg!(windows) {
    ".venv/Scripts/python.exe"
} else {
    ".venv/bin/python"
};
fn command(program: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(program);
        cmd.creation_flags(0x08000000).env("PYTHONUTF8", "1");
        cmd
    }
    #[cfg(not(windows))]
    Command::new(program)
}
