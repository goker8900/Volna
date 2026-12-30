use super::*;
use std::collections::{HashSet, VecDeque};
use std::sync::Mutex;
use std::time::Instant;
type Hits = Vec<V>;
static CACHE: Mutex<VecDeque<(String, Instant, Hits)>> = Mutex::new(VecDeque::new());

fn number(v: &V) -> Option<String> {
    let id = match v {
        V::Number(n) => n.to_string(),
        V::String(s) => s.clone(),
        _ => return None,
    };
    (!id.is_empty() && id.bytes().all(|c| c.is_ascii_digit())).then_some(id)
}
fn parse(result: &V) -> Result<Hits, String> {
    decode(result, "tracks")
}
fn decode(result: &V, kind: &str) -> Result<Hits, String> {
    let err = "Не удалось прочитать ответ Яндекса";
    let items: Vec<&V> = match kind {
        "album" => result["volumes"]
            .as_array()
            .ok_or(err)?
            .iter()
            .filter_map(V::as_array)
            .flatten()
            .collect(),
        "artist" => result["tracks"].as_array().ok_or(err)?.iter().collect(),
        "playlist" => result["tracks"]
            .as_array()
            .ok_or(err)?
            .iter()
            .map(|x| x.get("track").unwrap_or(x))
            .collect(),
        _ if result.is_object() && result[kind].is_null() => return Ok(vec![]),
        _ => result[kind]["results"]
            .as_array()
            .ok_or(err)?
            .iter()
            .collect(),
    };
    let mut ids = HashSet::new();
    let mut rows = vec![];
    for t in items {
        let Some(title) = t[if kind == "artists" { "name" } else { "title" }].as_str() else {
            continue;
        };
        let id = if kind == "playlists" {
            let Some(uid) = number(&t["uid"]).or_else(|| number(&t["owner"]["uid"])) else {
                continue;
            };
            let Some(k) = number(&t["kind"]) else {
                continue;
            };
            format!("{uid}:{k}")
        } else {
            let Some(id) = number(&t["id"]) else { continue };
            id
        };
        if t["available"] == false || !ids.insert(id.clone()) {
            continue;
        }
        let artists = t["artists"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a["name"].as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let cover = [
            &t["coverUri"],
            &t["ogImage"],
            &t["albums"][0]["coverUri"],
            &t["cover"]["uri"],
            &t["cover"]["itemsUri"][0],
            &t["cover"]["items"][0]["uri"],
        ]
        .into_iter()
        .filter_map(V::as_str)
        .find(|s| !s.is_empty())
        .unwrap_or("");
        let name = match t["version"].as_str().filter(|s| !s.is_empty()) {
            Some(v) => format!("{title} ({v})"),
            None => title.to_owned(),
        };
        let subtitle = match kind {
            "artists" => Some(
                t["genres"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(V::as_str)
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" · "),
            ),
            "albums" => Some(
                [Some(artists.clone()), number(&t["year"])]
                    .into_iter()
                    .flatten()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · "),
            ),
            "playlists" => Some(
                [
                    t["owner"]["name"].as_str().map(str::to_owned),
                    number(&t["trackCount"]).map(|n| format!("Треков — {n}")),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · "),
            ),
            _ => None,
        };
        if let Some(sub) = subtitle {
            rows.push(json!([name, sub, id, 0, cover, sub]))
        } else {
            rows.push(json!([name, artists, id, t["durationMs"], cover, artists]));
        }
    }
    Ok(rows)
}

#[cfg(test)]
pub fn find(token: &str, profile: &str, query: &str) -> Result<Hits, String> {
    browse(token, profile, "tracks", query)
}
fn path(kind: &str, q: &str) -> Result<String, String> {
    let valid = |id: &str| !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit());
    let err = "Неверный раздел или идентификатор";
    Ok(match kind {
        "artists" | "albums" | "tracks" | "playlists" => format!(
            "search?type={}&page=0&nocorrect=false&text={}",
            kind.trim_end_matches('s'),
            encode(q)
        ),
        "artist" if valid(q) => format!("artists/{q}/tracks?page=0&page-size=100"),
        "album" if valid(q) => format!("albums/{q}/with-tracks"),
        "playlist" => {
            let (uid, id) = q
                .split_once(':')
                .filter(|(u, k)| valid(u) && valid(k))
                .ok_or(err)?;
            format!("users/{uid}/playlists/{id}")
        }
        _ => return Err(err.into()),
    })
}
pub fn browse(token: &str, profile: &str, kind: &str, query: &str) -> Result<Hits, String> {
    let q = query.split_whitespace().collect::<Vec<_>>().join(" ");
    if q.is_empty() {
        return Ok(vec![]);
    }
    if token.is_empty() {
        return Err("Войди в Яндекс для поиска".into());
    }
    let key = format!("{profile}:{kind}:{}", q.to_lowercase());
    if let Some(hit) = CACHE
        .lock()
        .unwrap()
        .iter()
        .find(|(k, at, _)| k == &key && at.elapsed().as_secs() < 600)
        .map(|r| r.2.clone())
    {
        return Ok(hit);
    }
    let url = format!("https://api.music.yandex.net/{}", path(kind, &q)?);
    let response = call(&url, "GET", &format!("OAuth {token}"))?;
    let rows = if kind == "tracks" {
        parse(&response["result"])?
    } else {
        decode(&response["result"], kind)?
    };
    let mut cache = CACHE.lock().unwrap();
    cache.push_front((key, Instant::now(), rows.clone()));
    cache.truncate(24);
    Ok(rows)
}
#[test]
fn results_preserve_versions_and_ids() {
    let r = json!({"tracks":{"results":[{"title":"Ёж","version":"Live","artists":[{"name":"А"},{"name":"Б"}],"albums":[{"coverUri":"cover"}],"id":12},{"id":"12","title":"Дубль"},{"title":"Нет","id":"21","available":false}]}});
    assert_eq!(
        parse(&r).unwrap(),
        vec![json!(["Ёж (Live)", "А, Б", "12", null, "cover", "А, Б"])]
    );
    assert!(parse(&json!({})).unwrap().is_empty());
    assert!(parse(&V::Null).is_err());
}

#[test]
fn catalog_cards_and_details() {
    let cards = json!({"playlists":{"results":[{"owner":{"uid":17,"name":"A"},"kind":"5","title":"B","cover":{"itemsUri":["C"]}}]}});
    let hits = decode(&cards, "playlists").unwrap();
    assert_eq!(hits[0], json!(["B", "A", "17:5", 0, "C", "A"]));
    assert_eq!(
        path("playlist", hits[0][2].as_str().unwrap()).unwrap(),
        "users/17/playlists/5"
    );
    assert!(path("playlist", "17:../x").is_err());
    let album = json!({"volumes":[[{"title":"A","id":"42"}],[{"title":"B","id":13}]]});
    let items = decode(&album, "album").unwrap();
    assert_eq!((&items[0][2], &items[1][2]), (&json!("42"), &json!("13")));
    let playlist = json!({"tracks":[{"track":{"title":"A","id":"42"}},{"track":null}]});
    assert_eq!(decode(&playlist, "playlist").unwrap(), &items[..1]);
}
