//! Do the map and the template files belong together? The build script (`build.rs`) and the tests of the kit share
//! this file, so it uses nothing but `serde_json`.

use serde_json::Value;

/// Pairs each kind of the map with its template file, in the order of the map. An error names every kind without
/// a file and every file without a kind.
pub fn pair(map: &Value, files: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut faults = Vec::new();
    for (kind, entry) in map["kinds"].as_object().into_iter().flatten() {
        let file = entry["template"].as_str().unwrap_or("");
        if file.is_empty() {
            faults.push(format!("the kind \"{kind}\" names no template"));
        } else if !files.iter().any(|name| name == file) {
            faults.push(format!("the kind \"{kind}\" has no template file \"{file}\""));
        } else if let Some((other, _)) = pairs.iter().find(|(_, name)| name == file) {
            faults.push(format!("the kind \"{kind}\" names the template of the kind \"{other}\""));
        } else {
            pairs.push((kind.clone(), file.to_string()));
        }
    }
    for file in files {
        if !pairs.iter().any(|(_, name)| name == file) {
            faults.push(format!("the template file \"{file}\" has no kind in the map"));
        }
    }
    if faults.is_empty() {
        Ok(pairs)
    } else {
        Err(faults.join("; "))
    }
}
