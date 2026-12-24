//! Builds the browser-test library from `tests_app/fixtures/browser-library.json`
//! (task R3, decision R-D2 of `docs/changes/remove-python.md`).
//!
//! The retired Python server wrote this library; the engine now writes it with its own
//! store and renderer. Like `test_hooks`, this module exists only in builds with the
//! `test-fixtures` feature, and it acts only when `DISTILL_TEST_FIXTURES=1`.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use sqlx::{Row, SqlitePool};

/// The engine option that names the JSON description of the library.
pub const OPTION: &str = "--seed-test-library";

/// The value after the option, if the option is there.
pub fn option_value(mut args: impl Iterator<Item = String>) -> Option<PathBuf> {
    args.find(|arg| arg == OPTION)?;
    args.next().map(PathBuf::from)
}

/// Seeds the library when the option is given. A seeding error ends the engine: a
/// browser run on a half-built library would only fail later with a harder message.
pub async fn run_if_requested(pool: Option<&SqlitePool>, storage: &Path) {
    let Some(path) = option_value(std::env::args().skip(1)) else {
        return;
    };
    // A stray flag must never change a real library.
    if !crate::test_hooks::enabled() {
        eprintln!("{OPTION} ignored: {} is not 1", crate::test_hooks::SWITCH);
        return;
    }
    let Some(pool) = pool else {
        eprintln!("{OPTION}: the library database is unavailable");
        std::process::exit(2);
    };
    match seed_from_file(pool, storage, &path).await {
        Ok(count) => eprintln!("test library: {count} pages seeded in {}", storage.display()),
        Err(message) => {
            eprintln!("test library: {message}");
            std::process::exit(2);
        }
    }
}

pub async fn seed_from_file(pool: &SqlitePool, storage: &Path, path: &Path) -> Result<usize, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let spec: Value =
        serde_json::from_str(&text).map_err(|error| format!("{} is not valid JSON: {error}", path.display()))?;
    seed_library(pool, storage, &spec).await
}

/// All or nothing: when one page fails, the pages made before it are removed again.
pub async fn seed_library(pool: &SqlitePool, storage: &Path, spec: &Value) -> Result<usize, String> {
    let pages = spec
        .get("pages")
        .and_then(Value::as_array)
        .filter(|pages| !pages.is_empty())
        .ok_or("the description has no pages")?;
    let existing = generation_count(pool).await?;
    if existing > 0 {
        return Err(format!(
            "the library already has {existing} generations; seeding needs an empty library"
        ));
    }
    let mut created = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        if let Err(message) = seed_page(pool, storage, page, &mut created).await {
            undo(pool, storage, &created).await;
            return Err(format!("page {}: {message}", index + 1));
        }
    }
    Ok(pages.len())
}

async fn generation_count(pool: &SqlitePool) -> Result<i64, String> {
    let row = sqlx::query("SELECT COUNT(*) AS n FROM generations")
        .fetch_one(pool)
        .await
        .map_err(|error| error.to_string())?;
    Ok(row.get("n"))
}

/// The same steps the Python fixture took: create the job, keep the source, render
/// the page, publish the generation.
async fn seed_page(pool: &SqlitePool, storage: &Path, page: &Value, created: &mut Vec<String>) -> Result<(), String> {
    let input = part(page, "job_input")?;
    let source = part(page, "source")?;
    let knowledge = part(page, "knowledge")?;
    let presentation = part(page, "presentation")?;
    let publish = part(page, "publish")?;
    let figures = page.get("figures").filter(|plan| !plan.is_null());
    let job_id = crate::create_job_row(pool, input, "queued")
        .await
        .map_err(|error| error.to_string())?;
    created.push(job_id.clone());
    if page.get("checkpoint_source") == Some(&Value::Bool(true)) {
        save_checkpoint(pool, &job_id, "source", source).await?;
        crate::write_job_json(storage, &job_id, "source.json", source);
    }
    let folder = crate::artifact_dir(storage, &job_id).ok_or("the job id is not valid")?;
    // A real piece has its records beside the page; a summary video is made from them. Only a page that asks for them
    // gets them here (`"records": true`).
    if page.get("records") == Some(&Value::Bool(true)) {
        crate::write_job_json(storage, &job_id, "source.json", source);
        crate::write_job_json(storage, &job_id, "knowledge.json", knowledge);
    }
    let output = folder.join("page.html");
    crate::renderer::render_page(source, knowledge, presentation, &output, figures)?;
    publish_generation(pool, &job_id, input, publish).await
}

pub(crate) fn part<'a>(page: &'a Value, name: &str) -> Result<&'a Value, String> {
    page.get(name).ok_or_else(|| format!("no {name}"))
}

fn text<'a>(object: &'a Value, name: &str) -> Result<&'a str, String> {
    object
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("publish has no {name}"))
}

async fn save_checkpoint(pool: &SqlitePool, job_id: &str, name: &str, value: &Value) -> Result<(), String> {
    let raw = serde_json::to_string(value).map_err(|error| error.to_string())?;
    sqlx::query("INSERT INTO checkpoints VALUES(?,?,?,?)")
        .bind(job_id)
        .bind(name)
        .bind(raw)
        .bind(crate::utcnow())
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// Writes the generation row and completes the job in one transaction. The worker does
/// the same after a real run, but it needs a lease and a full pipeline result; a seeded
/// job has neither, and its metadata is the small set the Python fixture kept.
pub(crate) async fn publish_generation(pool: &SqlitePool, job_id: &str, input: &Value, publish: &Value) -> Result<(), String> {
    let preferences = input.get("preferences").cloned().unwrap_or_else(|| json!({}));
    let setting = |key: &str, default: &'static str| {
        preferences.get(key).and_then(Value::as_str).unwrap_or(default).to_string()
    };
    let provider = setting("provider", "codex");
    let metadata = json!({
        "source_id": text(publish, "source_id")?,
        "title": text(publish, "title")?,
        "summary": text(publish, "summary")?,
        "provider_name": crate::provider_config::provider_label(&preferences, &provider),
    });
    let page_path = Path::new("jobs").join(job_id).join("page.html");
    let progress = json!({"stage": "complete", "message": "Your learning page is ready."});
    let generation_id = crate::random_hex(16);
    let mut transaction = pool.begin().await.map_err(|error| error.to_string())?;
    sqlx::query("INSERT INTO generations VALUES(?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&generation_id)
        .bind(job_id)
        .bind(text(publish, "source_id")?)
        .bind(text(publish, "title")?)
        .bind(text(publish, "summary")?)
        .bind(setting("language", "vi"))
        .bind(&provider)
        .bind(setting("model", ""))
        .bind(page_path.to_string_lossy().to_string())
        .bind(crate::pyjson::dumps_compact(&metadata))
        .bind(crate::utcnow())
        .execute(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query(
        "UPDATE jobs SET state='complete',generation_id=?,progress=?,error=NULL,lease_owner=NULL,lease_until=NULL,updated_at=? WHERE id=?",
    )
    .bind(&generation_id)
    .bind(crate::pyjson::dumps_compact(&progress))
    .bind(crate::utcnow())
    .bind(job_id)
    .execute(&mut *transaction)
    .await
    .map_err(|error| error.to_string())?;
    transaction.commit().await.map_err(|error| error.to_string())
}

/// Removes what a failed run made: rows (checkpoints go with their job) and folders.
async fn undo(pool: &SqlitePool, storage: &Path, job_ids: &[String]) {
    for job_id in job_ids {
        let _ = sqlx::query("DELETE FROM generations WHERE job_id=?").bind(job_id).execute(pool).await;
        let _ = sqlx::query("DELETE FROM jobs WHERE id=?").bind(job_id).execute(pool).await;
        if let Some(folder) = crate::artifact_dir(storage, job_id) {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use sqlx::Row;

    const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests_app/fixtures/browser-library.json");

    /// A temporary library that the test removes itself; tests never touch a real one.
    struct Library {
        root: PathBuf,
        pool: SqlitePool,
    }

    impl Library {
        async fn new() -> Self {
            let root = std::env::temp_dir().join(format!("distill-seed-{}", crate::random_hex(6)));
            let pool = crate::create_library(&root).await.expect("library");
            Library { root, pool }
        }

        async fn remove(self) {
            self.pool.close().await;
            let _ = std::fs::remove_dir_all(&self.root);
        }

        async fn count(&self, table: &str) -> i64 {
            let sql = format!("SELECT COUNT(*) AS n FROM {table}");
            let row = sqlx::query(&sql).fetch_one(&self.pool).await.unwrap();
            row.get("n")
        }

        /// Generations in the order the JSON lists them (oldest first).
        async fn generations(&self) -> Vec<sqlx::sqlite::SqliteRow> {
            sqlx::query("SELECT * FROM generations ORDER BY created_at")
                .fetch_all(&self.pool)
                .await
                .unwrap()
        }
    }

    fn description() -> Value {
        serde_json::from_str(&std::fs::read_to_string(FIXTURE).unwrap()).unwrap()
    }

    #[test]
    fn finds_the_option_value() {
        let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>().into_iter();
        assert_eq!(
            option_value(args(&["--port", "1", OPTION, "library.json"])),
            Some(PathBuf::from("library.json"))
        );
        assert_eq!(option_value(args(&["--port", "1"])), None);
        assert_eq!(option_value(args(&[OPTION])), None);
    }

    /// Change summary-video: a page that asks for its records can have a video.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_page_that_asks_for_its_records_gets_them() {
        let library = Library::new().await;
        let mut described = description();
        described["pages"][0]["records"] = json!(true);
        seed_library(&library.pool, &library.root, &described).await.unwrap();
        let mut found = Vec::new();
        for row in library.generations().await {
            let folder = library.root.join("jobs").join(row.get::<String, _>("job_id"));
            found.push(crate::video::job::records(&folder).is_ok());
        }
        assert!(found[0] && !found[1..].contains(&true), "{found:?}");
        library.remove().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn seeds_every_page_with_its_title_summary_and_source_id() {
        let library = Library::new().await;
        let described = description();
        let count = seed_from_file(&library.pool, &library.root, Path::new(FIXTURE)).await.unwrap();
        let pages = described["pages"].as_array().unwrap();
        assert_eq!(count, pages.len());
        let rows = library.generations().await;
        assert_eq!(rows.len(), pages.len());
        for (row, page) in rows.iter().zip(pages) {
            for column in ["source_id", "title", "summary"] {
                assert_eq!(row.get::<String, _>(column), page["publish"][column].as_str().unwrap());
            }
            assert_eq!(row.get::<String, _>("language"), "vi");
            assert_eq!(row.get::<String, _>("provider"), "codex");
            let metadata: Value = serde_json::from_str(&row.get::<String, _>("metadata")).unwrap();
            assert_eq!(metadata["title"], page["publish"]["title"]);
            assert_eq!(metadata["provider_name"], "Codex");
        }
        library.remove().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn renders_each_page_file_with_the_rust_renderer() {
        let library = Library::new().await;
        seed_library(&library.pool, &library.root, &description()).await.unwrap();
        let rows = library.generations().await;
        let mut html = Vec::new();
        for row in &rows {
            let relative: String = row.get("page_path");
            let page = library.root.join(&relative);
            assert!(page.is_file(), "missing {relative}");
            let job: String = row.get("job_id");
            assert_eq!(page, library.root.join("jobs").join(&job).join("page.html"));
            html.push(std::fs::read_to_string(page).unwrap());
        }
        assert!(html.iter().all(|page| page.contains("<html")));
        // Only the second page has a figure plan.
        assert!(!html[0].contains("id=\"process-figures\""));
        assert!(html[1].contains("id=\"process-figures\""));
        library.remove().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn keeps_the_source_checkpoint_and_file_for_the_first_page_only() {
        let library = Library::new().await;
        let described = description();
        seed_library(&library.pool, &library.root, &described).await.unwrap();
        let rows = library.generations().await;
        let ids: Vec<String> = rows.iter().map(|row| row.get("job_id")).collect();
        assert_eq!(library.count("checkpoints").await, 1);
        let saved = sqlx::query("SELECT name, value FROM checkpoints WHERE job_id=?")
            .bind(&ids[0])
            .fetch_one(&library.pool)
            .await
            .unwrap();
        assert_eq!(saved.get::<String, _>("name"), "source");
        let checkpoint: Value = serde_json::from_str(&saved.get::<String, _>("value")).unwrap();
        assert_eq!(checkpoint, described["pages"][0]["source"]);
        let file = library.root.join("jobs").join(&ids[0]).join("source.json");
        let written: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        assert_eq!(written, described["pages"][0]["source"]);
        assert!(!library.root.join("jobs").join(&ids[1]).join("source.json").exists());
        library.remove().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn completes_each_job_and_links_its_generation() {
        let library = Library::new().await;
        let described = description();
        seed_library(&library.pool, &library.root, &described).await.unwrap();
        assert_eq!(library.count("jobs").await, 2);
        for (row, page) in library.generations().await.iter().zip(described["pages"].as_array().unwrap()) {
            let job = sqlx::query("SELECT state, input, generation_id, lease_owner, error FROM jobs WHERE id=?")
                .bind(row.get::<String, _>("job_id"))
                .fetch_one(&library.pool)
                .await
                .unwrap();
            assert_eq!(job.get::<String, _>("state"), "complete");
            assert_eq!(job.get::<Option<String>, _>("generation_id"), Some(row.get::<String, _>("id")));
            assert_eq!(job.get::<Option<String>, _>("lease_owner"), None);
            assert_eq!(job.get::<Option<String>, _>("error"), None);
            let input: Value = serde_json::from_str(&job.get::<String, _>("input")).unwrap();
            assert_eq!(input, page["job_input"]);
        }
        library.remove().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn lists_the_pages_in_the_order_the_json_gives_them() {
        let library = Library::new().await;
        seed_library(&library.pool, &library.root, &description()).await.unwrap();
        let titles: Vec<String> = library.generations().await.iter().map(|row| row.get("title")).collect();
        assert_eq!(titles, ["Reader interaction fixture — not a real video summary", "Coffee process figures"]);
        library.remove().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn refuses_a_library_that_already_has_generations() {
        let library = Library::new().await;
        seed_library(&library.pool, &library.root, &description()).await.unwrap();
        let error = seed_library(&library.pool, &library.root, &description()).await.unwrap_err();
        assert!(error.contains("already has 2 generations"), "{error}");
        assert_eq!(library.count("generations").await, 2);
        assert_eq!(library.count("jobs").await, 2);
        library.remove().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_page_that_cannot_be_rendered_leaves_the_library_empty() {
        let library = Library::new().await;
        let mut broken = description();
        broken["pages"][1]["source"] = json!({});
        let error = seed_library(&library.pool, &library.root, &broken).await.unwrap_err();
        assert!(error.starts_with("page 2: "), "{error}");
        assert_eq!(library.count("jobs").await, 0);
        assert_eq!(library.count("generations").await, 0);
        assert_eq!(library.count("checkpoints").await, 0);
        let leftovers = std::fs::read_dir(library.root.join("jobs")).unwrap().count();
        assert_eq!(leftovers, 0, "job folders stayed behind");
        library.remove().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn rejects_a_description_without_pages_or_with_a_missing_part() {
        let library = Library::new().await;
        assert!(seed_library(&library.pool, &library.root, &json!({})).await.is_err());
        assert!(seed_library(&library.pool, &library.root, &json!({"pages": []})).await.is_err());
        let mut missing = description();
        missing["pages"][0].as_object_mut().unwrap().remove("knowledge");
        let error = seed_library(&library.pool, &library.root, &missing).await.unwrap_err();
        assert!(error.contains("knowledge"), "{error}");
        assert_eq!(library.count("jobs").await, 0);
        library.remove().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reports_a_file_that_is_missing_or_not_json() {
        let library = Library::new().await;
        let folder = &library.root;
        let missing = seed_from_file(&library.pool, folder, &folder.join("nothing.json")).await;
        assert!(missing.unwrap_err().contains("nothing.json"));
        let broken = folder.join("broken.json");
        std::fs::write(&broken, "{ not json").unwrap();
        let error = seed_from_file(&library.pool, folder, &broken).await.unwrap_err();
        assert!(error.contains("broken.json"), "{error}");
        library.remove().await;
    }
}
