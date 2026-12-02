use axum::{
    extract::{Path as RoutePath, Query},
    http::{header, StatusCode},
    response::{Html, IntoResponse},
    routing::get,
    Router,
};
use rusqlite::{Connection, OpenFlags};
use std::{
    io::{BufRead, Write},
    path::{Path, PathBuf},
};
use tower_http::services::ServeDir;
#[allow(dead_code)]
mod ingest;
#[allow(dead_code)]
mod queue;

// The Rust prototype only inspects the Python library. It never creates or changes it.
fn library_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("DISTILL_DATA_DIR") {
        return Ok(PathBuf::from(path));
    }
    let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    let config = std::env::var_os("DISTILL_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&local).join("VisualLearningConfig"));
    let selection = config.join("library-location.json");
    if selection.is_file() {
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&selection).map_err(|e| e.to_string())?)
                .map_err(|e| format!("Cannot read saved library location: {e}"))?;
        let folder = value
            .get("library_folder")
            .and_then(|v| v.as_str())
            .ok_or("Invalid saved library location")?;
        let path = PathBuf::from(folder);
        if !path.is_absolute() || !path.join("library.sqlite3").is_file() {
            return Err("Saved library is unavailable".into());
        }
        return Ok(path);
    }
    Ok(PathBuf::from(local).join("VisualLearning"))
}

fn open_library(root: &Path) -> Result<Connection, String> {
    let db = root.join("library.sqlite3");
    let con = Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("Cannot open library read-only: {e}"))?;
    let moved: bool = con.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='library_location')", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if moved {
        let count: i64 = con
            .query_row("SELECT count(*) FROM library_location", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if count > 0 {
            return Err("Library was moved; select its current location".into());
        }
    }
    Ok(con)
}

fn inspect_library(root: &Path) -> Result<i64, String> {
    open_library(root)?
        .query_row("SELECT count(*) FROM generations", [], |r| r.get(0))
        .map_err(|e| format!("Cannot inspect library: {e}"))
}

fn read_preferences(root: &Path) -> Result<serde_json::Value, String> {
    let con = open_library(root)?;
    let mut defaults: serde_json::Value =
        serde_json::from_str(include_str!("../default-settings.json"))
            .map_err(|e| e.to_string())?;
    let settings = defaults.as_object_mut().ok_or("invalid defaults")?;
    let mut stmt = con
        .prepare("SELECT key,value FROM settings")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    for row in rows {
        let (key, value) = row.map_err(|e| e.to_string())?;
        settings.insert(
            key,
            serde_json::from_str(&value).map_err(|e| format!("invalid preference: {e}"))?,
        );
    }
    if let Some(connections) = settings
        .get_mut("api_connections")
        .and_then(|v| v.as_object_mut())
    {
        for (name, connection) in connections {
            if let Some(connection) = connection.as_object_mut() {
                if !connection.contains_key("requires_key") {
                    connection.insert("requires_key".into(), (name != "selfhost").into());
                }
            }
        }
    }
    Ok(defaults)
}

fn list_jobs(root: &Path, id: Option<&str>) -> Result<Vec<serde_json::Value>, String> {
    let con = open_library(root)?;
    let mut stmt = con.prepare("SELECT id,state,input,progress,error,approval,created_at,updated_at,cancel_requested,attempts,next_run_at,generation_id FROM jobs WHERE (?1 IS NULL OR id=?1) ORDER BY created_at DESC LIMIT 100").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([id], |row| {
        let parse = |index| -> rusqlite::Result<serde_json::Value> {
            let value: Option<String> = row.get(index)?;
            match value {
                Some(text) if !text.is_empty() => serde_json::from_str(&text).map_err(|e| rusqlite::Error::FromSqlConversionFailure(index, rusqlite::types::Type::Text, Box::new(e))),
                Some(text) => Ok(text.into()),
                None => Ok(serde_json::Value::Null),
            }
        };
        Ok(serde_json::json!({"id":row.get::<_,String>(0)?,"state":row.get::<_,String>(1)?,"input":parse(2)?,"progress":parse(3)?,"error":parse(4)?,"approval":parse(5)?,"created_at":row.get::<_,String>(6)?,"updated_at":row.get::<_,String>(7)?,"cancel_requested":row.get::<_,i64>(8)? != 0,"attempts":row.get::<_,i64>(9)?,"next_run_at":row.get::<_,f64>(10)?,"generation_id":row.get::<_,Option<String>>(11)?}))
    }).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[derive(serde::Deserialize, Default)]
struct LibraryQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    language: String,
}

fn list_library(root: &Path, query: &LibraryQuery) -> Result<Vec<serde_json::Value>, String> {
    let con = open_library(root)?;
    let mut statement = con.prepare("SELECT id,job_id,source_id,title,summary,language,provider,model,page_path,metadata,created_at FROM generations WHERE (?1='' OR language=?1) AND (?2='' OR title LIKE ?3 OR summary LIKE ?3) ORDER BY created_at DESC").map_err(|e| e.to_string())?;
    let q: String = query.q.chars().take(2000).collect();
    let rows = statement.query_map(rusqlite::params![query.language, q, format!("%{q}%")], |row| {
        let metadata: String = row.get(9)?;
        let metadata: serde_json::Value = serde_json::from_str(&metadata).map_err(|e| rusqlite::Error::FromSqlConversionFailure(9, rusqlite::types::Type::Text, Box::new(e)))?;
        Ok(serde_json::json!({"id":row.get::<_,String>(0)?,"job_id":row.get::<_,String>(1)?,"source_id":row.get::<_,String>(2)?,"title":row.get::<_,String>(3)?,"summary":row.get::<_,String>(4)?,"language":row.get::<_,String>(5)?,"provider":row.get::<_,String>(6)?,"model":row.get::<_,String>(7)?,"page_path":row.get::<_,String>(8)?,"metadata":metadata,"created_at":row.get::<_,String>(10)?}))
    }).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

fn read_page(root: &Path, id: &str) -> Result<(String, bool), StatusCode> {
    use rusqlite::OptionalExtension;
    let con = open_library(root).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let record: Option<(String, String)> = con
        .query_row(
            "SELECT page_path,metadata FROM generations WHERE id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let (relative, metadata) = record.ok_or(StatusCode::NOT_FOUND)?;
    let metadata: serde_json::Value =
        serde_json::from_str(&metadata).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let lecture = metadata.get("output_format").and_then(|v| v.as_str()) == Some("lecture");
    let root = root
        .canonicalize()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let candidate = root
        .join(relative)
        .canonicalize()
        .map_err(|_| StatusCode::GONE)?;
    if !candidate.starts_with(&root) {
        return Err(StatusCode::FORBIDDEN);
    }
    let page = std::fs::read_to_string(candidate).map_err(|_| StatusCode::GONE)?;
    apply_look(&con, page)
        .map(|page| (page, lecture))
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
}

fn apply_look(con: &Connection, page: String) -> Result<String, String> {
    use rusqlite::OptionalExtension;
    let pattern = regex::Regex::new(r#"<html\b[^>]*\bdata-look="([\w-]+)""#).unwrap();
    let Some(captures) = pattern.captures(&page) else {
        return Ok(page);
    };
    let name = &captures[1];
    let assets: serde_json::Value =
        serde_json::from_str(include_str!("../look-assets.json")).map_err(|e| e.to_string())?;
    let Some(block) = assets["blocks"][name].as_str() else {
        return Ok(page);
    };
    let changes: Option<String> = con
        .query_row("SELECT changes FROM looks WHERE id=?", [name], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    let changes: serde_json::Value =
        serde_json::from_str(changes.as_deref().unwrap_or("{}")).map_err(|e| e.to_string())?;
    let mut light = changes
        .get("light")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    let dark = changes
        .get("dark")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    let mut selected = Vec::new();
    for kind in ["display", "sans"] {
        let default = assets["designed"][name][kind]
            .as_str()
            .ok_or("missing font")?;
        let stack = if let Some(font) = changes.get(kind).and_then(|v| v.as_str()) {
            let stack = assets["fonts"][kind][font].as_str().ok_or("unknown font")?;
            light.insert(kind.into(), stack.into());
            stack
        } else {
            default
        };
        selected.push(stack);
    }
    let declarations =
        |tokens: &serde_json::Map<String, serde_json::Value>| -> Result<String, String> {
            let mut parts = Vec::new();
            for (key, value) in tokens {
                let value = value.as_str().ok_or("invalid look value")?;
                if key != "display" && key != "sans" {
                    let valid_key = assets["designed"][name]["light"].get(key).is_some();
                    let valid_color = value.len() == 7
                        && value.starts_with('#')
                        && value[1..].bytes().all(|b| b.is_ascii_hexdigit());
                    if !valid_key || !valid_color {
                        return Err("invalid look token".into());
                    }
                }
                parts.push(format!("--{key}:{value}"));
            }
            Ok(parts.join(";"))
        };
    let mut css = String::new();
    let family = "Bricolage Grotesque";
    if selected
        .iter()
        .any(|stack| stack.contains(&format!("\"{family}\"")))
        && !page.contains(&format!("font-family:\"{family}\";src:"))
    {
        css.push_str(
            assets["embedded"][family]
                .as_str()
                .ok_or("missing font asset")?,
        );
    }
    css.push_str(block);
    if !light.is_empty() {
        css.push_str(&format!(
            ":root[data-look={name}]{{{}}}",
            declarations(&light)?
        ));
    }
    if !dark.is_empty() {
        css.push_str(&format!(
            "@media screen{{:root[data-look={name}][data-theme=dark]{{{}}}}}",
            declarations(&dark)?
        ));
    }
    css.push_str("@media print{:root[data-look]{--paper:var(--surface)}}");
    Ok(page.replacen(
        "</head>",
        &format!("<style id=\"look\">{css}</style></head>"),
        1,
    ))
}

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let mut ui_dir = PathBuf::from("rust/ui");
    while let Some(arg) = args.next() {
        if arg == "--ui" {
            if let Some(value) = args.next() {
                ui_dir = value.into();
            }
        }
    }
    let library = library_path();
    let index = ui_dir.join("prototype.html");
    let library_for_list = library.clone();
    let library_for_page = library.clone();
    let library_for_export = library.clone();
    let library_for_settings = library.clone();
    let library_for_jobs = library.clone();
    let library_for_job = library.clone();
    let app = Router::new().route("/api/health", get(move || {
        let library = library.clone();
        async move {
            let (storage, state, pages) = match library {
                Ok(path) => match inspect_library(&path) {
                    Ok(count) => (Some(path.display().to_string()), "read-only", Some(count)),
                    Err(_) => (Some(path.display().to_string()), "unavailable", None),
                },
                Err(_) => (None, "unavailable", None),
            };
            axum::Json(serde_json::json!({"status":"ok", "worker":"stopped", "storage":storage, "library":state, "pages":pages}))
        }
    })).route("/api/rust/preferences", get(move || {
        let library = library_for_settings.clone();
        async move { match library.and_then(|root| read_preferences(&root)) {
            Ok(preferences) => (StatusCode::OK, axum::Json(serde_json::json!({"preferences": preferences}))),
            Err(_) => (StatusCode::SERVICE_UNAVAILABLE, axum::Json(serde_json::json!({"detail":"Library unavailable"}))),
        }}
    })).route("/api/jobs", get(move || {
        let library = library_for_jobs.clone();
        async move { match library.and_then(|root| list_jobs(&root, None)) {
            Ok(jobs) => (StatusCode::OK, axum::Json(serde_json::json!({"jobs": jobs}))),
            Err(_) => (StatusCode::SERVICE_UNAVAILABLE, axum::Json(serde_json::json!({"detail":"Library unavailable"}))),
        }}
    })).route("/api/jobs/{id}", get(move |RoutePath(id): RoutePath<String>| {
        let library = library_for_job.clone();
        async move { match library.and_then(|root| list_jobs(&root, Some(&id))) {
            Ok(mut jobs) if !jobs.is_empty() => (StatusCode::OK, axum::Json(jobs.remove(0))),
            Ok(_) => (StatusCode::NOT_FOUND, axum::Json(serde_json::json!({"detail":"Job not found"}))),
            Err(_) => (StatusCode::SERVICE_UNAVAILABLE, axum::Json(serde_json::json!({"detail":"Library unavailable"}))),
        }}
    })).route("/api/library", get(move |Query(query): Query<LibraryQuery>| {
        let library = library_for_list.clone();
        async move { match library.and_then(|root| list_library(&root, &query)) {
            Ok(generations) => (StatusCode::OK, axum::Json(serde_json::json!({"generations": generations}))),
            Err(_) => (StatusCode::SERVICE_UNAVAILABLE, axum::Json(serde_json::json!({"detail":"Library unavailable"}))),
        }}
    })).route("/api/generations/{id}/page", get(move |RoutePath(id): RoutePath<String>| {
        let library = library_for_page.clone();
        async move { match library.map_err(|_| StatusCode::SERVICE_UNAVAILABLE).and_then(|root| read_page(&root, &id)) {
            Ok((page, _)) => ([(header::CONTENT_SECURITY_POLICY, "sandbox allow-scripts allow-popups allow-popups-to-escape-sandbox; default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; font-src data:; object-src 'none'; base-uri 'none'")], Html(page)).into_response(),
            Err(status) => status.into_response(),
        }}
    })).route("/api/generations/{id}/export", get(move |RoutePath(id): RoutePath<String>| {
        let library = library_for_export.clone();
        async move { match library.map_err(|_| StatusCode::SERVICE_UNAVAILABLE).and_then(|root| read_page(&root, &id)) {
            Ok((page, lecture)) => {
                let safe: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
                let prefix = if lecture { "lecture-slides" } else { "learning-page" };
                let name = format!("attachment; filename=\"{prefix}-{safe}.html\"");
                ([(header::CONTENT_DISPOSITION, name)], Html(page)).into_response()
            },
            Err(status) => status.into_response(),
        }}
    })).route("/", get(move || {
        let index = index.clone();
        async move { match std::fs::read_to_string(index) {
            Ok(html) => Html(html).into_response(),
            Err(error) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, error.to_string()).into_response(),
        }}
    })).nest_service("/static", ServeDir::new(ui_dir));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    println!("READY {}", listener.local_addr().unwrap().port());
    std::io::stdout().flush().ok();
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = std::io::stdin().lock().lines().next();
        let _ = tx.send(());
    });
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = rx.await;
        })
        .await
        .expect("serve");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspects_existing_library_without_creating_one() {
        let root = std::env::temp_dir().join(format!("distill-rust-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        assert!(inspect_library(&root).is_err());
        assert!(!root.join("library.sqlite3").exists());
        let db = Connection::open(root.join("library.sqlite3")).unwrap();
        db.execute_batch("CREATE TABLE generations(id TEXT); INSERT INTO generations VALUES('one'); CREATE TABLE library_location(destination TEXT);").unwrap();
        drop(db);
        assert_eq!(inspect_library(&root).unwrap(), 1);
        let db = Connection::open(root.join("library.sqlite3")).unwrap();
        db.execute("INSERT INTO library_location VALUES('elsewhere')", [])
            .unwrap();
        drop(db);
        assert!(inspect_library(&root).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
