use super::tests::{paper, plain, prose, source_of};
use super::*;

/// The pieces of a piece that the route needs: one section and one chapter for each stop of the document.
fn knowledge_of(source: &Value) -> Value {
    let stops = source["metadata"][FIELD]["stops"].as_array().unwrap();
    let sections: Vec<Value> = stops.iter().enumerate().map(|(at, stop)| json!({"id": format!("sec{at}"), "snippet_ids": [stop["from"]]})).collect();
    let chapters: Vec<Value> = stops.iter().enumerate().map(|(at, stop)| json!({"id": format!("chapter_{at}"), "title": title_of(stop, false), "section_ids": [format!("sec{at}")], "unit_ids": [format!("u{at}")]})).collect();
    json!({"sections": sections, "chapters": chapters, "units": [{"id": "above", "child_ids": ["u0", "u1", "u2"]}, {"id": "u0", "child_ids": ["u0b"]}, {"id": "u0b", "child_ids": ["u0a"]}]})
}

fn data(source: &Value, vi: bool) -> Value {
    page_data(source, source, &knowledge_of(source), &[], vi).unwrap()
}

fn names(data: &Value) -> Vec<String> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    data["stops"].as_array().unwrap().iter().map(|stop| format!("{} {}", text(&stop["number"]), text(&stop["name"])).trim().to_string()).collect()
}

/// 4b.3: the number and the heading of the document; a common heading is translated by the table, in a Vietnamese piece only.
#[test]
fn the_labels_are_the_headings_of_the_document() {
    let label = |title: &str, vi: bool| {
        let (number, name) = label(title, vi);
        (number.unwrap_or_default(), name)
    };
    let said = |number: &str, name: &str| (number.to_string(), name.to_string());
    assert_eq!(label("2. Materials and Methods", true), said("2", "Vật liệu và phương pháp"));
    assert_eq!(label("2. Materials and Methods", false), said("2", "Materials and Methods"));
    assert_eq!(label("RESULTS", true), said("", "Kết quả"));
    assert_eq!(label("4 Conclusions:", true), said("4", "Kết luận"));
    assert_eq!(label("IV. Discussion", true), said("IV", "Thảo luận"));
    assert_eq!(label("3.2. Thermogravimetric Analysis", true), said("3.2", "Thermogravimetric Analysis"));
    assert_eq!(label("Chương 2: Rang", true), said("Chương 2", "Rang"));
    assert_eq!(label("Chapter 2", true), said("", "Chapter 2"));
    assert_eq!(label("2021 was a dry year", true), said("", "2021 was a dry year"));
}

/// Each stop has its chapter, its page and its sections; the heading above a divided section stands over its first stop.
#[test]
fn the_route_has_every_section_with_its_page() {
    let mut text = paper(&[("Abstract", 300), ("1. Introduction", 700), ("2. Methods", 400), ("2.1. Beans", 300)]);
    text.push(plain("3. Results", 4));
    text.extend(paper(&[("3.1. Water", 1500), ("3.2. Colour", 1500), ("4. Conclusions", 300), ("References", 60)]).into_iter().map(|mut paragraph| {
        paragraph.pages = vec![paragraph.pages[0] + 4];
        paragraph
    }));
    let source = source_of(&text, &[]);
    let data = data(&source, true);
    assert_eq!(names(&data), ["Tổng quan", "1 Mở đầu", "2 Phương pháp", "3.1 Water", "3.2 Colour", "4 Kết luận"]);
    let stops = data["stops"].as_array().unwrap();
    assert_eq!(stops.iter().map(|stop| stop["page"].as_u64().unwrap()).collect::<Vec<_>>(), [1, 2, 3, 5, 6, 7]);
    assert_eq!(stops[2]["chapter"], "chapter_2");
    assert_eq!(stops[2]["title"], "2. Methods");
    assert_eq!(stops[0]["title"], Value::Null, "the name of the overview is no heading of the document");
    let groups = data["groups"].as_array().unwrap();
    let above = stops[3]["above"].clone();
    assert_eq!((&above["number"], &above["name"]), (&json!("3"), &json!("Kết quả")));
    assert_eq!(groups[above["group"].as_u64().unwrap() as usize]["title"], "3. Results");
    assert_eq!(stops[4]["above"]["name"], "Kết quả");
    assert_eq!(stops[2]["above"], Value::Null);
    assert_eq!((&groups[2]["name"], &groups[2]["words"], &groups[2]["heading"]), (&json!("Phương pháp"), &json!("Methods"), &json!(true)));
    let seen: Vec<(&str, Option<u64>, bool, Option<u64>)> = groups.iter().map(|group| (group["title"].as_str().unwrap(), group["stop"].as_u64(), group["own"].as_bool().unwrap(), group["page"].as_u64())).collect();
    assert_eq!(
        seen,
        [("Abstract", Some(0), false, Some(1)), ("1. Introduction", Some(1), true, Some(2)), ("2. Methods", Some(2), true, Some(3)), ("2.1. Beans", Some(2), false, Some(4)), ("3. Results", Some(3), false, Some(5)), ("3.1. Water", Some(3), true, Some(5)), ("3.2. Colour", Some(4), true, Some(6)), ("4. Conclusions", Some(5), true, Some(7)), ("Tài liệu tham khảo", None, false, Some(8))]
    );
}

/// AC-P10: 40 sections in three levels give at most 12 stops, and each section stands in the stop that holds its text.
#[test]
fn above_twelve_stops_every_section_is_still_on_the_route() {
    let mut names_of = Vec::new();
    for chapter in 1..=20 {
        names_of.push(format!("{chapter}. Bean number {chapter}"));
        if chapter % 2 == 0 {
            names_of.push(format!("{chapter}.1. Heat of bean {chapter}"));
            names_of.push(format!("{chapter}.1.1. Drum of bean {chapter}"));
        }
    }
    names_of[0] = "1. Introduction".into();
    assert_eq!(names_of.len(), 40);
    let blocks: Vec<(&str, usize)> = names_of.iter().map(|name| (name.as_str(), 400)).collect();
    let source = source_of(&paper(&blocks), &[]);
    let data = data(&source, false);
    let stops = data["stops"].as_array().unwrap();
    assert_eq!(stops.len(), MAXIMUM_STOPS);
    let groups = data["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 40);
    assert_eq!(groups.iter().map(|group| group["level"].as_u64().unwrap()).max(), Some(3));
    assert!(groups.iter().enumerate().all(|(at, group)| group["stop"].is_u64() && group["page"] == json!(at + 1)));
    assert!(groups.windows(2).all(|pair| pair[0]["stop"].as_u64() <= pair[1]["stop"].as_u64()));
    let joined = stops.iter().position(|stop| stop["name"].as_str().unwrap().contains(" – ")).unwrap();
    assert!(groups.iter().filter(|group| group["stop"] == joined).count() > 1);
    assert!(groups.iter().filter(|group| group["stop"] == joined).all(|group| group["own"] == false), "a stop of neighbours lists all of them");
    assert_eq!(stops[joined]["title"], Value::Null, "two headings together are no heading of the document");
}

/// A document without any division still has its route: the chapters that Distill made, or the whole document.
#[test]
fn a_document_without_stops_has_a_route() {
    let source = source_of(&[plain(&prose("Beans", 300), 0), plain(&prose("Heat", 300), 1)], &[]);
    assert_eq!(source["metadata"][FIELD]["stops"], json!([]));
    let knowledge = json!({"sections": [{"id": "a", "snippet_ids": ["s000001"]}, {"id": "b", "snippet_ids": ["s000002"]}], "chapters": [{"id": "one", "title": "Beans", "section_ids": ["a"], "unit_ids": []}, {"id": "two", "title": "Heat", "section_ids": ["b"], "unit_ids": []}]});
    let data = page_data(&source, &source, &knowledge, &[], false).unwrap();
    assert_eq!(names(&data), ["Beans", "Heat"]);
    assert_eq!((&data["stops"][1]["chapter"], &data["stops"][1]["page"], &data["stops"][1]["title"]), (&json!("two"), &json!(2), &Value::Null));
    assert_eq!(names(&page_data(&source, &source, &json!({}), &[], true).unwrap()), ["Toàn bài"]);
}

/// The part of a section that Distill divided by its figures is named by the figures, under the heading of the document.
#[test]
fn a_stop_of_figures_stands_under_its_section() {
    let mut text = paper(&[("Introduction", 500), ("Results", 900)]);
    text.extend([plain("The first loss is in Fig. 1, and it is small.", 1), plain(&prose("Loss", 2500), 1), plain("The colour is in Fig. 2, and it is dark.", 2), plain(&prose("Colour", 2500), 2)]);
    text.extend(paper(&[("Conclusions", 500)]));
    let data = data(&source_of(&text, &[]), true);
    assert_eq!(names(&data), ["Mở đầu", "Hình 1", "Hình 2", "Kết luận"]);
    assert_eq!((&data["stops"][1]["above"]["name"], &data["stops"][2]["above"]["name"]), (&json!("Kết quả"), &json!("Kết quả")));
    assert_eq!((&data["stops"][1]["by_figures"], &data["stops"][1]["title"]), (&json!(true), &Value::Null));
}

/// A figure whose ideas belong to one chapter stands in the stop of that chapter; any other stays with the views. An idea above
/// the chapters, which joins several of them, does not count.
#[test]
fn a_figure_belongs_to_a_stop_when_all_its_ideas_do() {
    let source = source_of(&paper(&[("1. Introduction", 400), ("2. Methods", 400), ("3. Conclusions", 400)]), &[]);
    let needs = [vec!["u0".to_string(), "u0a".to_string()], vec!["u0".to_string(), "u1".to_string()], vec!["u2".to_string(), "above".to_string()], vec!["above".to_string()], vec![]];
    let data = page_data(&source, &source, &knowledge_of(&source), &needs, false).unwrap();
    assert_eq!(data["figures"], json!([0, null, 2, null, null]));
}
