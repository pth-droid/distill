//! The last stop of a document stands with its piece in the library (change `paper-profile`, T4).

use super::*;
use page_edit_tests::{piece, saved};

async fn keep(library: &Library, id: &str, body: Value) -> (StatusCode, Value) {
    body_of(last_stop::set(State(library.state.clone()), RoutePath(id.into()), Json(body)).await).await
}

async fn kept(library: &Library, id: &str) -> (StatusCode, Value) {
    body_of(last_stop::get(State(library.state.clone()), RoutePath(id.into())).await).await
}

/// Every column of the library's row but the metadata, and the metadata without the stop.
async fn rest(library: &Library, id: &str) -> (Value, Value) {
    let pool = library.state.pool().unwrap();
    let row = sqlx::query("SELECT * FROM generations WHERE id=?").bind(id).fetch_one(&pool).await.unwrap();
    let mut row = row_value(&row, &["metadata"], &[], &[]);
    let mut metadata = row["metadata"].take();
    metadata.as_object_mut().unwrap().shift_remove("last_stop");
    (row, metadata)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_last_stop_stays_with_the_piece_and_changes_nothing_else() {
    let library = library().await;
    let (id, folder) = saved(&library, &piece()).await;
    let (other, _) = saved(&library, &piece()).await;
    let (status, _) = body_of(reviewed::set(State(library.state.clone()), RoutePath(id.clone()), Json(json!({"reviewed": true}))).await).await;
    assert_eq!(status, StatusCode::OK);
    let files = || {
        let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(&folder).unwrap().map(|file| file.unwrap()).filter(|file| file.path().is_file()).map(|file| (file.file_name().to_string_lossy().into_owned(), std::fs::read(file.path()).unwrap())).collect();
        files.sort();
        files
    };
    let (row, bytes) = (rest(&library, &id).await, files());
    assert!(row.1["reviewed"]["at"].is_string());
    assert_eq!(kept(&library, &id).await, (StatusCode::OK, json!({"stop": null})));
    for stop in [3, 5, 5, 0] {
        assert_eq!(keep(&library, &id, json!({"stop": stop})).await, (StatusCode::OK, json!({"stop": stop})));
        assert_eq!(kept(&library, &id).await.1, json!({"stop": stop}));
    }
    assert_eq!(rest(&library, &id).await, row, "the review, the title and the date stay");
    assert_eq!(files(), bytes, "no file is written");
    assert_eq!(kept(&library, &other).await.1, json!({"stop": null}), "another piece has its own");
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_number_of_a_stop_is_kept() {
    let library = library().await;
    let (id, _) = saved(&library, &piece()).await;
    keep(&library, &id, json!({"stop": 2})).await;
    for body in [json!({}), json!({"stop": null}), json!({"stop": -1}), json!({"stop": 1.5}), json!({"stop": "2"}), json!({"stop": 100}), json!({"stop": 1, "at": "x"}), json!([1])] {
        assert_eq!(keep(&library, &id, body.clone()).await.0, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    assert_eq!(kept(&library, &id).await.1, json!({"stop": 2}));
    let gone = "0".repeat(32);
    assert_eq!(keep(&library, &gone, json!({"stop": 1})).await.0, StatusCode::NOT_FOUND);
    assert_eq!(kept(&library, &gone).await.0, StatusCode::NOT_FOUND);
}

/// T8: the reading level of a paper stands beside the last stop; one is written without the other.
#[tokio::test(flavor = "multi_thread")]
async fn the_reading_level_is_kept_beside_the_stop() {
    let library = library().await;
    let (id, _) = saved(&library, &piece()).await;
    assert_eq!(keep(&library, &id, json!({"level": "detail"})).await, (StatusCode::OK, json!({"level": "detail"})));
    assert_eq!(kept(&library, &id).await.1, json!({"stop": null, "level": "detail"}));
    keep(&library, &id, json!({"stop": 4})).await;
    assert_eq!(kept(&library, &id).await.1, json!({"stop": 4, "level": "detail"}));
    keep(&library, &id, json!({"level": "essence"})).await;
    assert_eq!(kept(&library, &id).await.1, json!({"stop": 4, "level": "essence"}));
    for body in [json!({"level": "all"}), json!({"level": null}), json!({"level": 2}), json!({"stop": 100, "level": "main"}), json!({"stop": 1, "level": "Main"})] {
        assert_eq!(keep(&library, &id, body.clone()).await.0, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    assert_eq!(kept(&library, &id).await.1, json!({"stop": 4, "level": "essence"}));
}
