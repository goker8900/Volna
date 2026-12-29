use super::*;
use std::collections::{HashSet, VecDeque};
use std::sync::Mutex;
use std::time::Instant;
type Hits = Vec<V>;
static CACHE: Mutex<VecDeque<(String, Instant, Hits)>> = Mutex::new(VecDeque::new());

fn parse(result: &V) -> Result<Hits, String> {
    let mut ids = HashSet::new();
    let mut rows = vec![];
    let Some(items) = result["tracks"]["results"].as_array() else {
        if result.is_object() && result["tracks"].is_null() {
            return Ok(rows);
        }
        return Err("Не удалось прочитать ответ Яндекса".into());
    };
    for t in items {
        let Some(title) = t["title"].as_str() else {
            continue;
        };
        let id = match &t["id"] {
            V::Number(n) => n.to_string(),
            V::String(s) => s.clone(),
            _ => continue,
        };
        if t["available"] == false
            || id.is_empty()
            || !id.bytes().all(|c| c.is_ascii_digit())
            || !ids.insert(id.clone())
        {
            continue;
        }
        let artists = t["artists"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a["name"].as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let cover = [&t["coverUri"], &t["ogImage"], &t["albums"][0]["coverUri"]]
            .into_iter()
            .filter_map(V::as_str)
            .find(|s| !s.is_empty())
            .unwrap_or("");
        let name = match t["version"].as_str().filter(|s| !s.is_empty()) {
            Some(v) => format!("{title} ({v})"),
            None => title.to_owned(),
        };
        rows.push(json!([name, artists, id, t["durationMs"], cover, artists]));
    }
    Ok(rows)
}

pub fn find(token: &str, profile: &str, query: &str) -> Result<Hits, String> {
    let q = query.split_whitespace().collect::<Vec<_>>().join(" ");
    if q.is_empty() {
        return Ok(vec![]);
    }
    if token.is_empty() {
        return Err("Войди в Яндекс для поиска".into());
    }
    let key = format!("{profile}:{}", q.to_lowercase());
    if let Some(hit) = CACHE
        .lock()
        .unwrap()
        .iter()
        .find(|(k, at, _)| k == &key && at.elapsed().as_secs() < 600)
        .map(|r| r.2.clone())
    {
        return Ok(hit);
    }
    let url = format!(
        "https://api.music.yandex.net/search?type=track&page=0&nocorrect=false&text={}",
        encode(&q)
    );
    let response = call(&url, "GET", &format!("OAuth {token}"))?;
    let rows = parse(&response["result"])?;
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
