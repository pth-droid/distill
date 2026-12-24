//! R1 and AC-P21: what the document has cannot be denied, and no text speaks of the passages that the AI was given.

use serde_json::json;

use super::*;

/// The six facts of the sample that one run denied while the paper gives them, in invented sentences with the same values.
const FACTS: [&str; 7] = [
    "The oxidation test of the fat ran at a temperature of 120 °C and an oxygen pressure of approximately 1400 kPa (PDSC).",
    "Samples were heated at the rates of 2.5, 4.0, 5.0, 7.5, 10.0 and 12.5 °C per min.",
    "The activation energy (Ea) was calculated by the Ozawa–Flynn–Wall method.",
    "The midpoint of the glass transition (Tg) varied from –11.2 to –11.9 °C.",
    "The omega-6:omega-3 ratio was about 27:1.",
    "The shares of linoleic and palmitic acid were 41.6 to 41.9% and 30.9 to 31.2%, respectively.",
    "Figure 2. Induction time of the fat.",
];

fn document(output: &str) -> Document {
    let snippets: Vec<Value> = FACTS.iter().enumerate().map(|(at, text)| json!({"id": format!("s{at}"), "text": text})).collect();
    let idea = |title: &str, summary: &str| json!({"title": title, "summary": summary, "explanation": "", "evidence": [{"snippet_ids": ["s0"], "quote": "x"}]});
    let ideas = json!([
        idea("Sáu tốc độ gia nhiệt", "Mẫu được đun nóng với sáu tốc độ gia nhiệt."),
        idea("Điều kiện thử", "Phép thử oxy hóa dùng 120 °C và áp suất oxy khoảng 1400 kPa."),
        idea("Thời gian cảm ứng", "Chất béo hạt rang có thời gian cảm ứng dài hơn."),
    ]);
    Document::new(&json!({"language": "en", "snippets": snippets}), &json!({"language": output, "units": ideas}))
}

fn denied(sentences: &[&str]) {
    let (vi, en) = (document("vi"), document("en"));
    for sentence in sentences {
        let document = if sentence.is_ascii() { &en } else { &vi };
        assert!(document.refusal(sentence).is_some(), "{sentence}");
    }
}

#[test]
fn the_test_conditions_cannot_be_denied() {
    denied(&[
        "Tài liệu không nêu điều kiện thử 120 °C và 1400 kPa.",
        "Nhiệt độ 120 °C và áp suất 1400 kPa không có trong tài liệu.",
        "Bài báo không cho biết áp suất oxy của phép thử.",
        "Điều kiện của phép đo PDSC không được nêu.",
        "Tác giả không nêu điều kiện đo.",
        "The document does not state the oxygen pressure of the test.",
        "The conditions of the PDSC test are not given.",
    ]);
}

#[test]
fn the_heating_rates_cannot_be_denied() {
    denied(&["Tài liệu không ghi tốc độ gia nhiệt.", "Các tốc độ gia nhiệt không được nêu trong bài.", "Không có số liệu ở 7,5 và 12,5 °C/phút.", "The heating rates are not reported.", "The paper does not report the rates at which samples were heated."]);
}

#[test]
fn the_method_for_the_activation_energy_cannot_be_denied() {
    denied(&["Tài liệu không cho biết phương pháp tính năng lượng hoạt hóa.", "Cách tính Ea không được trình bày.", "The method for the activation energy is not described."]);
}

#[test]
fn the_midpoint_of_the_glass_transition_cannot_be_denied() {
    denied(&["Tài liệu không có giá trị điểm giữa của Tg.", "Giá trị −11,2 °C không được nêu.", "Không có số liệu về điểm giữa của quá trình chuyển thủy tinh.", "The midpoint of the glass transition is not given."]);
}

#[test]
fn the_ratio_cannot_be_denied() {
    denied(&["Không có con số 27:1 trong tài liệu.", "Bài không nêu tỷ lệ omega-6:omega-3 của mẫu.", "The omega-6:omega-3 ratio is not stated."]);
}

#[test]
fn the_shares_of_the_acids_cannot_be_denied() {
    denied(&["Tài liệu không nêu tỷ lệ linoleic và palmitic acid.", "Không có số liệu thành phần acid béo.", "The document does not give the shares of linoleic and palmitic acid."]);
}

/// Only what can be looked up and is not there may be called missing; and what is only drawn, with the number of its figure.
#[test]
fn a_true_absence_may_be_said() {
    let (vi, en) = (document("vi"), document("en"));
    for sentence in ["Tài liệu không nêu giá trị HPLC.", "Giá trị thời gian cảm ứng chỉ có trong Hình 2, không được nêu bằng số.", "Văn bản không nêu giá trị thời gian cảm ứng, cần xem Hình 2."] {
        assert_eq!(vi.refusal(sentence), None, "{sentence}");
    }
    for sentence in ["The paper does not state the roasting temperature.", "The curves are only in Figure 2 and are not described."] {
        assert_eq!(en.refusal(sentence), None, "{sentence}");
    }
    assert!(vi.refusal("Giá trị này chỉ có trong Hình 7, không được nêu bằng số.").is_some(), "the document has no figure 7");
}

#[test]
fn a_finding_is_no_denial() {
    let vi = document("vi");
    for sentence in [
        "Điểm giữa Tg không khác biệt có ý nghĩa giữa các mức rang.",
        "Nghiên cứu này không đo các hợp chất đó.",
        "Kết quả chỉ áp dụng cho một loại cà phê; không nên suy rộng.",
        "Cơ chế được giải thích dựa trên tài liệu được trích dẫn.",
        "Tóm tắt nói tính chất không đổi, nhưng bảng cho thấy có khác biệt.",
    ] {
        assert_eq!(vi.refusal(sentence), None, "{sentence}");
    }
}

/// Sentences of the saved runs, and the same thought in other words.
#[test]
fn no_text_speaks_of_the_passages_provided() {
    let (vi, en) = (document("vi"), document("en"));
    for sentence in [
        "Hình đường cong TG/DTG không có trong phần văn bản được cung cấp.",
        "Các đoạn được cung cấp không nêu chi tiết quy trình đó.",
        "Chỉ có một số đoạn trích của bài báo.",
        "Hình 1 không có trong dữ liệu, nên không kiểm tra được hình dạng đường TG/DTG.",
        "Đường cong DSC trong hình không có trong phần nguồn được cung cấp.",
        "không có con số 27:1 trong đoạn gốc.",
        "Bảng Ton trong các đoạn này chỉ có ba tốc độ gia nhiệt đầu.",
    ] {
        assert_eq!(vi.refusal(sentence), Some(Refusal::Input), "{sentence}");
    }
    for sentence in ["The passages provided do not name the pressure.", "Based on the supplied text, the rate is unknown.", "The excerpt has no figure."] {
        assert_eq!(en.refusal(sentence), Some(Refusal::Input), "{sentence}");
    }
}

#[test]
fn a_text_is_cut_into_its_sentences() {
    let text = "Tg là −11,2 °C. Theo Holm et al. [3], giá trị 4.5 khác; xem Fig. 2 để rõ hơn.\nHết.";
    let parts = sentences(text);
    assert_eq!(parts.concat(), text);
    assert_eq!(parts.len(), 4, "{parts:?}");
    assert_eq!(sentences("Có sáu tốc độ (2,5; 4,0 và 5,0 °C). Có 1,5; 2 và 3 giờ; hết.").len(), 3);
}
