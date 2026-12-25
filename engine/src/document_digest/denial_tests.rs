//! F15 of the live runs: a result, a condition of the study and a claim of a cited work are no denials. The sentences are
//! invented; they have the form of the ones that the check once took out.

use super::*;

fn denial(sentence: &str) -> bool {
    missing_part(sentence).is_some()
}

#[test]
fn a_result_that_finds_nothing_is_no_denial() {
    for sentence in [
        "Không thấy liên quan với độ ngọt.",
        "Xoài xanh sấy riêng không thấy liên quan ở nhóm này.",
        "Trên phổ không thấy đường mới ngoài glucose.",
        "Trong nước cất không thấy đỉnh này, gợi ý đỉnh đến từ quả.",
        "Quét từ 20 đến 60 °C mà không ngâm trước thì không thấy tích tụ.",
        "với độ giòn thì không thấy như vậy (P = 0,2).",
        "Giả định phân bố chuẩn được kiểm bằng biểu đồ, không thấy vi phạm.",
        "Không ghi nhận mốc trên lát xoài sau 30 ngày.",
        "Không có kết quả nào vượt ngưỡng cho phép.",
        "Không có giá trị nào vượt 5%.",
        "Kết quả này chưa cho biết phương pháp phân biệt tốt đến đâu với các giống xoài khác.",
        "Thử mù chỉ gồm bốn mẻ, nên chưa cho biết phương pháp hoạt động ra sao với lỗi khác.",
        "Hai nhận định này không nói về cùng một đại lượng.",
        "Mô hình không giải thích được sự khác biệt giữa hai mẻ.",
        "No link with sweetness was found.",
        "No new sugar was found in the slices.",
        "Sugar was not found in the washed slices.",
        "The first model does not describe the end of the curve.",
        "There was no result above the limit.",
        "The loss is not explained by the sugar alone.",
        "Dried slices lack the smell of fresh fruit.",
        "Đường không có trong nước rửa.",
    ] {
        assert!(!denial(sentence), "{sentence}: {:?}", missing_part(sentence));
    }
}

#[test]
fn a_condition_of_the_study_is_no_denial() {
    for sentence in [
        "Từ 5.025 người, loại 1.321 người dưới 50 tuổi, 207 người thiếu thông tin về xoài và 25 người đã bị dị ứng.",
        "Khi thiếu dữ liệu đồng biến (<20%), dùng năm lần bù số liệu.",
        "45 người không có số liệu về giấc ngủ.",
        "Sau khi loại 45 người, không có số liệu về giấc ngủ.",
        "Không có số liệu về giấc ngủ của 45 người.",
        "Người tham gia không báo cáo tác dụng phụ.",
        "Tác dụng phụ không được báo cáo ở nhóm nào.",
        "Nhóm chứng không được cung cấp xoài.",
        "Participants were not given mango.",
        "The study did not include people under 50.",
        "The authors did not give the control group any mango.",
        "There were no data on sleep for 45 participants.",
        "People with missing data were left out.",
    ] {
        assert!(!denial(sentence), "{sentence}: {:?}", missing_part(sentence));
    }
}

#[test]
fn what_a_cited_work_does_not_say_or_find_is_no_denial() {
    for sentence in [
        "Holm và cộng sự không thấy xoài và đu đủ khác nhau về Tg, trái với nghiên cứu này.",
        "Holm và cộng sự [3] không báo cáo độ ẩm.",
        "Holm et al. [3] did not report the moisture.",
        "The moisture was not reported by Holm et al. [3].",
        "Các nghiên cứu trước không mô tả giai đoạn cuối.",
        "Bài báo của Holm [3] không nêu độ ẩm.",
        "The paper by Holm [3] does not state the moisture.",
    ] {
        assert!(!denial(sentence), "{sentence}: {:?}", missing_part(sentence));
    }
}

/// The real kind: the document or its authors do not tell something. With no subject the words of telling are enough.
#[test]
fn a_document_that_does_not_tell_is_denied() {
    for sentence in [
        "Tài liệu không nêu nhiệt độ sấy.", "Văn bản không cho biết tốc độ gió.", "Bài báo không báo cáo độ ẩm.", "Tác giả không giải thích cách tính tỷ lệ.", "Bài thiếu số liệu về độ ẩm.",
        "Nguồn không đưa số liệu riêng về đường.", "Nguồn không đề cập thời hạn bảo quản.", "không bàn đến gió.", "không thấy nêu thử nghiệm bảo quản.", "Không có số liệu về độ ẩm.", "Không có dữ liệu DSC.",
        "Tốc độ gió không được nêu.", "Độ ẩm không được ghi trong bài.", "Đường cong không có trong văn bản.", "hình và dữ liệu Tg chi tiết không có trong đó.", "Bảng 4 và cách tính Tg không được cung cấp.",
        "Phần này mô tả vật liệu và phương pháp, không có kết quả đo.", "Phần này chỉ mô tả cách sấy, chưa nêu kết quả.", "Trong bài không nêu độ dày của lát.", "Tác giả mô tả tủ sấy và không nêu tốc độ gió.",
        "The paper does not report the air speed.", "The authors do not explain the ratio.", "The air speed is not stated.", "The moisture is not given.", "The document has no value for the moisture.", "The article lacks data on the air speed.",
        "The air speed is missing from the paper.", "The air speed is stated nowhere.", "No data on the air speed.", "This study does not describe the dryer.",
        "Tỷ lệ này là về khẩu phần, không phải số đo; không có con số 27:1 trong bài.", "Văn bản không chứa giá trị giữa của Tg.", "The samples are not described.",
    ] {
        assert!(denial(sentence), "{sentence}");
    }
}

#[test]
fn the_missing_part_is_what_the_document_lacks() {
    assert_eq!(missing_part("Tài liệu không nêu điều kiện thử 45 °C, nhưng có bảng.").unwrap().trim(), "điều kiện thử 45 °c");
    assert_eq!(missing_part("The air speed of the dryer is not stated.").unwrap(), "the air speed of the dryer is");
}

#[test]
fn a_passage_can_say_itself_that_something_is_not_known() {
    assert!(said_by("The variety of 12 fruits was not recorded."));
    assert!(!said_by("Twelve fruits of one variety were dried."));
}
