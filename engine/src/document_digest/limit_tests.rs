//! AC-P24, R1 for the notes of an idea, and an idea with a number that is not in the document.

use super::super::tests::piece;
use super::*;

const LAST: &str = "Nội dung đã được đối chiếu với chính tài liệu; những điều tác giả nêu chưa được kiểm chứng bằng nguồn bên ngoài.";

fn shown(lines: Vec<String>) -> (Vec<String>, Value) {
    let (source, mut knowledge, _) = piece();
    knowledge["limitations"] = json!(lines.into_iter().chain([LAST.to_string()]).collect::<Vec<_>>());
    let document = Document::new(&source, &knowledge);
    let record = choose(&document, &mut knowledge, &[LAST.to_string()]);
    (list(&knowledge, "limitations").iter().filter_map(Value::as_str).map(str::to_string).collect(), record)
}

/// AC-P24: many lines of every step become at most eight, the most important ones, and the rest is in the record.
#[test]
fn a_reader_sees_at_most_eight_limits() {
    let mut lines: Vec<String> = ["Vai trò của đường chỉ là phỏng đoán.", "Nhóm khác gợi ý rằng enzyme gây nâu.", "Cơ chế mất nước do tác giả đề xuất.", "Độ dày lát ảnh hưởng thế nào là giả thuyết.", "Suy luận về hương vị cần nếm thử.", "Gió mạnh có khả năng làm khô bề mặt.", "Màu sắc phụ thuộc mùa vụ.", "Nhiệt kế đặt ở cửa tủ.", "Giá điện cao vào ban ngày."].map(String::from).to_vec();
    lines.extend(["Tóm tắt mâu thuẫn với bảng kết quả về màu.".into(), "Chỉ một giống xoài được sấy.".into(), "Các đoạn được cung cấp không có Bảng 1.".into(), "extraction_0000_u2: Cần trích thêm dòng tiêu đề của bảng.".into()]);
    let written = lines.len();
    let (shown, record) = shown(lines);
    assert_eq!(shown.len(), MOST_LIMITS, "{shown:#?}");
    assert_eq!(shown[0], "Tóm tắt mâu thuẫn với bảng kết quả về màu.");
    assert_eq!(shown[1], "Chỉ một giống xoài được sấy.");
    assert_eq!(shown.last().unwrap(), LAST);
    assert!(shown[MOST_LIMITS - 2].contains("Hình 1"), "the figure that nobody read: {shown:?}");
    assert_eq!(list(&record, "left_out").len() + MOST_LIMITS - 2, written, "every other line is in the record");
}

#[test]
fn a_limit_that_several_steps_found_is_shown_once_and_first() {
    let (shown, _) = shown(vec![
        "Chỉ thử ở một quy mô nhỏ trong tủ sấy.".into(),
        "Chỉ một giống xoài được sấy, không nên suy rộng cho giống khác.".into(),
        "Vì chỉ một giống xoài được sấy nên không suy rộng cho giống khác.".into(),
    ]);
    assert!(shown[0].contains("giống xoài") && shown.iter().filter(|line| line.contains("giống xoài")).count() == 1, "{shown:?}");
}

#[test]
fn the_notes_and_the_text_of_an_idea_do_not_speak_of_the_input() {
    let (source, mut knowledge, _) = piece();
    let unit = &mut knowledge["units"][2];
    unit["summary"] = json!("Lát dày 5 mm được sấy trong tủ (nhiệt độ 45 °C không có trong đoạn được cung cấp).");
    unit["explanation"] = json!("Các đoạn được cung cấp không nêu tốc độ gió; Tg được đo từ −40 đến 60 °C. Tài liệu không ghi tốc độ 1,2 m/s.");
    unit["caveats"] = json!(["Hình 1 không có trong phần văn bản được cung cấp.", "Chỉ một giống xoài được sấy.", "Source review: Cần trích dẫn thêm s000009. Thực tế bảng có đủ ba mức.", "Tỷ lệ này vào khoảng 25:1."]);
    let document = Document::new(&source, &knowledge);
    let record = clean_ideas(&document, &mut knowledge);
    let unit = &knowledge["units"][2];
    assert_eq!(unit["summary"], "Lát dày 5 mm được sấy trong tủ.");
    assert_eq!(unit["explanation"], "Tg được đo từ −40 đến 60 °C.");
    assert_eq!(unit["caveats"], json!(["Chỉ một giống xoài được sấy."]));
    assert_eq!(unit["status"], "source");
    assert_eq!(list(&record, "sentences_taken_out").len(), 7, "{record}");
}

/// A wrong number is never shown as checked, and a right idea is never deleted: the idea stays, uncertain, and names the number.
#[test]
fn an_idea_with_a_number_that_the_document_does_not_have_says_so() {
    let (source, mut knowledge, _) = piece();
    knowledge["units"][3]["summary"] = json!("Ở 45 °C, lát xoài giữ khoảng 91% màu.");
    knowledge["main_conclusion"] = json!("Sấy ở 45 °C giữ 92% màu.");
    // Right, but it stands in another passage than the cited one: it is recorded and the idea stays as it is.
    knowledge["units"][1]["summary"] = json!("Táo sấy hóa nâu nhanh hơn; xoài sấy 18,5 giờ.");
    let before = knowledge.clone();
    let document = Document::new(&source, &knowledge);
    let record = clean_ideas(&document, &mut knowledge);
    let unit = &knowledge["units"][3];
    assert_eq!((&unit["summary"], &unit["status"]), (&before["units"][3]["summary"], &json!("uncertain")));
    assert!(unit["caveats"][0].as_str().unwrap().contains("91%"), "{unit}");
    assert_eq!(knowledge["main_conclusion_status"], "uncertain");
    assert!(knowledge["main_conclusion_caveats"][0].as_str().unwrap().contains("92%"));
    assert_eq!(knowledge["units"][1], before["units"][1]);
    assert_eq!(record["numbers_of_another_passage"], json!([{"id": "u_apple", "numbers": ["18,5 giờ"]}]));
    crate::models::normalize_knowledge(&mut knowledge).unwrap();
}

/// The ideas of the fixture piece are right: nothing in them changes.
#[test]
fn right_ideas_stay_as_they_are() {
    let (source, mut knowledge, _) = piece();
    let before = knowledge.clone();
    let document = Document::new(&source, &knowledge);
    clean_ideas(&document, &mut knowledge);
    assert_eq!(knowledge, before);
}

#[test]
fn a_later_line_of_the_app_takes_the_place_of_a_line_of_the_ai() {
    let mut lines: Vec<Value> = (0..MOST_LIMITS).map(|at| json!(format!("line {at}"))).collect();
    let mut own = 2;
    add_line(&mut lines, "a chart was left out", &mut own);
    add_line(&mut lines, "a chart was left out", &mut own);
    assert_eq!((lines.len(), own), (MOST_LIMITS, 3));
    assert_eq!(lines[MOST_LIMITS - 3..], [json!("line 6"), json!("a chart was left out"), json!("line 7")]);
}
