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
    let quick=url.contains("/search?");
    let mut c = crate::command("curl");
    c.args([
        "-q",
        "-sS",
        "--connect-timeout",
        "4",
        "--retry",
        if quick {"0"}else{"3"},
        "--retry-delay",
        "1",
        "--retry-max-time",
        "22",
        "--max-time",
        if quick {"7"}else{"18"},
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
mod search;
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
