//! `GET /api/generations/{id}/video/{format}`: the player and the download.

use axum::extract::RawQuery;
use axum::http::HeaderMap;

use super::super::local_sources::Http;
use super::*;

/// Asks for a video as the player does: `format`, or `format?query`.
async fn get(studio: &Studio, path: &str, range: Option<&str>) -> (StatusCode, HeaderMap, Vec<u8>) {
    let (format, query) = path.split_once('?').map_or((path, None), |(format, query)| (format, Some(query.to_string())));
    let mut headers = HeaderMap::new();
    if let Some(range) = range {
        headers.insert("range", range.parse().unwrap());
    }
    let answer = video::routes::file(State(studio.library.state.clone()), RoutePath((studio.id.clone(), format.to_string())), RawQuery(query), headers).await;
    let (status, headers) = (answer.status(), answer.headers().clone());
    (status, headers, axum::body::to_bytes(answer.into_body(), usize::MAX).await.unwrap().to_vec())
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers.get(name).map_or("", |value| value.to_str().unwrap())
}

/// The whole file, a part, an open end, the last bytes, and a part that is not there.
#[tokio::test(flavor = "multi_thread")]
async fn the_player_gets_the_video_and_any_part_of_it() {
    let studio = Studio::new().await;
    studio.steps.set_file(Some((0..=99).collect()));
    studio.made(silent("upright")).await;
    let whole: Vec<u8> = (0..=99).collect();
    let (status, headers, bytes) = get(&studio, "upright", None).await;
    assert_eq!((status, bytes), (StatusCode::OK, whole.clone()));
    assert_eq!((header(&headers, "content-type"), header(&headers, "accept-ranges")), ("video/mp4", "bytes"));
    assert_eq!(header(&headers, "content-disposition"), "");
    for (range, said, part) in [("bytes=10-19", "bytes 10-19/100", 10..20), ("bytes=90-", "bytes 90-99/100", 90..100), ("bytes=-5", "bytes 95-99/100", 95..100)] {
        let (status, headers, bytes) = get(&studio, "upright", Some(range)).await;
        assert_eq!((status, header(&headers, "content-range")), (StatusCode::PARTIAL_CONTENT, said), "{range}");
        assert_eq!(bytes, whole[part], "{range}");
    }
    let (status, headers, _) = get(&studio, "upright", Some("bytes=100-")).await;
    assert_eq!((status, header(&headers, "content-range")), (StatusCode::RANGE_NOT_SATISFIABLE, "bytes */100"));
}

/// Only the two videos of the piece can be read, and only when the list has them; no path comes from the request.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_else_can_be_read() {
    let studio = Studio::new().await;
    studio.made(silent("upright")).await;
    std::fs::write(studio.video("wide.mp4"), "not in the list").unwrap();
    for format in ["wide", "script.json", "upright.mp4", "../source.json", "..\\..\\library.sqlite3", "square"] {
        assert_eq!(get(&studio, format, None).await.0, StatusCode::NOT_FOUND, "{format}");
    }
    let http = Http::start(&studio.library);
    let of = |path: &str| format!("/api/generations/{}/video/{path}", studio.id);
    let (status, text) = http.send("GET", &of("upright?v=20261223"), &[], b"").await;
    assert!(status == 200 && text.as_str().unwrap().starts_with("stand-in video upright"), "{status} {text}");
    for path in ["..%2Fsource.json", "..%5C..%5C..%5Clibrary.sqlite3", "upright%00", "wide"] {
        assert_eq!(http.send("GET", &of(path), &[], b"").await.0, 404, "{path}");
    }
    let mut other = Studio::new().await;
    other.id = "no-such-piece".into();
    assert_eq!(get(&other, "upright", None).await.0, StatusCode::NOT_FOUND);
}

/// The download has the title as its name, with nothing that a file system or a header cannot take.
#[tokio::test(flavor = "multi_thread")]
async fn a_download_has_the_title_as_its_name() {
    let studio = Studio::new().await;
    studio.made(silent("wide")).await;
    let named = |headers: &HeaderMap| header(headers, "content-disposition").to_string();
    let (status, headers, _) = get(&studio, "wide?download=1", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(named(&headers), "attachment; filename=\"video-wide.mp4\"; filename*=UTF-8''Rang%20c%C3%A0%20ph%C3%AA-wide.mp4");
    for (title, name) in [
        ("..\\..\\a/b:\"c\"\r\nX: 1", "filename*=UTF-8''a%20b%20c%20X%201-wide.mp4"),
        ("???", "filename*=UTF-8''video-wide.mp4"),
        ("CON", "filename*=UTF-8''CON-wide.mp4"),
    ] {
        sqlx::query("UPDATE generations SET title=?").bind(title).execute(&studio.pool()).await.unwrap();
        let (status, headers, _) = get(&studio, "wide?download=1", None).await;
        assert_eq!(status, StatusCode::OK, "{title}");
        assert!(named(&headers).ends_with(name), "{title}: {}", named(&headers));
    }
}
