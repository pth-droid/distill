//! Notes that speak to a writer (change `paper-profile`, F32). The reviews of the ideas write "state the age of the sample and
//! cite the caption", and a reader of the page can do nothing with that. Here the order goes and the fact beside it stays:
//! "the table gives them in %, so the unit must be stated" becomes "the table gives them in %".

use super::absence::sentences;

/// Words that ask for a text and not for a deed. "Cần thêm nghiên cứu", "cần pha loãng mẫu" and "không nên suy rộng" are for
/// a reader, so only the words of writing are here.
const WRITING: &[&str] = &[
    "nêu", "ghi rõ", "ghi đơn vị", "ghi là", "ghi thêm", "ghi kèm", "ghi tuổi", "nói rõ", "nói thêm", "nói đến", "viết", "trích dẫn", "dẫn", "diễn đạt", "thêm lưu ý", "thêm trích", "thêm chú thích", "nhắc lại", "nhắc đến",
    "bổ sung trích", "bổ sung lưu ý", "bổ sung chi tiết",
];
/// What may be asked for a text only when the sentence names the text: "the sentence “…” must be limited".
const OF_A_TEXT: &[&str] = &["giữ mức", "giới hạn", "thu hẹp", "kèm một", "kèm lưu ý", "kèm theo lưu ý", "sửa"];
/// A sentence that begins so is about the text of the idea.
const THE_TEXT: &[&str] = &[
    "câu “", "câu \"", "câu '", "ý này", "ý “", "hai điểm này", "các điểm này", "điểm này", "điểm không", "điểm mâu thuẫn", "điều này", "điều kiện này", "chi tiết này", "kết luận rằng", "nhận định rằng", "nhận định “", "lưu ý ", "mục này",
];
/// Sentences about the idea and its reader, which say nothing of the document.
const REMARKS: &[&str] = &[
    "mục này nêu", "mục này nói", "mục này không nêu", "mục này trình bày", "mục này chỉ", "ý này đã nêu", "lưu ý hiện có", "lưu ý hiện tại", "người đọc dễ", "người đọc có thể hiểu", "người đọc có thể tưởng", "có nói điều đó", "có nói điều này", "có nêu điều đó", "nội dung giải thích",
    "thiếu trích dẫn", "thiếu dẫn", "bằng chứng được dẫn", "nhãn suy luận", "ghi nhãn", "khớp với nguồn", "nằm ở đoạn", "không nằm trong các trích dẫn", "có các số liệu này", "là đúng với đoạn", "lời nhắc tương tự",
    "the reader may think", "readers may think", "a reader could take", "does say so", "does say this", "the existing note", "this item states",
];
/// The fact stands behind the order: "it should say that the table has no trend".
const LEADS: &[&str] = &[
    "nên nói rằng ", "cần nói rằng ", "nên nêu rằng ", "cần nêu rằng ", "nên ghi rằng ", "cần ghi rằng ", "nên nói rõ rằng ", "cần nói rõ rằng ", "cần nêu rõ rằng ", "cần ghi rõ rằng ",
    "it should say that ", "it should be stated that ", "the text should say that ", "it should state that ",
];
/// Where the order begins behind a fact in one sentence.
const TAILS: &[&str] = &[
    ", nên cần ", ", nên cũng cần ", ", nên phải ", ", nên chỉ cần ", ", vì vậy cần ", ", vì thế cần ", ", do đó cần ", ", cần ", ", cũng cần ", "; cần ", "; nên ", ", và cần ",
    ", so it should ", ", so this should ", ", so the text should ", ", and it should ", "; it should ",
];
/// The other half of the sentence is about the text of the idea.
const BUT_THE_TEXT: &[&str] = &[
    ", nhưng mục này ", ", nhưng ý này ", ", nhưng tóm tắt và phần giải thích ", ", nhưng phần giải thích ", ", nhưng phần tóm tắt và phần giải thích ", ", trong khi mục này ", ", but this item ", ", but the explanation ", ", but the summary and the explanation ",
];
const ENGLISH: &[&str] = &[
    "should be stated", "should be mentioned", "should be cited", "should be added", "should be qualified", "should state", "should mention", "should cite", "needs to state", "needs to mention", "must be stated", "must be mentioned",
    "should be named here", "should say", "state ", "mention ", "cite ", "add ", "say ", "specify ",
];

fn asks_to_write(words: &str) -> bool {
    let words = ["được ", "phải ", "cũng ", "nên "].iter().fold(words, |words, small| words.strip_prefix(small).unwrap_or(words));
    // "Dẫn đến" is "leads to".
    let whole = |word: &str| words.strip_prefix(word).is_some_and(|rest| !rest.starts_with(char::is_alphanumeric));
    WRITING.iter().any(|word| whole(word)) && !words.starts_with("dẫn đến") && !words.starts_with("dẫn tới") || ENGLISH.iter().any(|word| word.ends_with(' ') && words.starts_with(word))
}

/// The whole sentence is an order.
fn is_an_order(small: &str) -> bool {
    let from_the_start = ["cần ", "nên ", "chỉ cần ", "cũng cần ", "hãy ", "phải ", "vì vậy cần ", "do đó cần ", "vì vậy nên "].iter().any(|word| small.strip_prefix(word).is_some_and(asks_to_write));
    let the_text = THE_TEXT.iter().any(|start| small.starts_with(start));
    let of_the_text = the_text && [" cần được ", " nên được ", " cần ", " nên "].iter().any(|word| small.split(word).skip(1).any(|rest| asks_to_write(rest) || OF_A_TEXT.iter().any(|asked| rest.starts_with(asked))));
    let english = ENGLISH.iter().any(|words| !words.ends_with(' ') && small.contains(words));
    let imperative = ["state ", "mention ", "cite ", "add ", "specify "].iter().any(|word| small.strip_prefix(word).is_some_and(|rest| ["the ", "that ", "a ", "whether ", "which "].iter().any(|next| rest.starts_with(next))));
    from_the_start || of_the_text || english || imperative
}

fn is_a_remark(small: &str) -> bool {
    REMARKS.iter().any(|words| small.contains(words))
}

/// What a reader gets of a sentence: `None` when it stays as it is, else its fact, which can be empty.
fn fact(sentence: &str) -> Option<String> {
    let small = sentence.to_lowercase();
    // Small letters can have another length ("İ"); then no place of one is a place of the other.
    if small.len() != sentence.len() {
        return None;
    }
    let behind = |lead: &str| small.strip_prefix(lead).map(|_| capital(&sentence[lead.len()..]));
    if let Some(rest) = LEADS.iter().find_map(|lead| behind(lead)) {
        return Some(rest);
    }
    let tail = TAILS.iter().filter_map(|tail| small.match_indices(tail).find(|(at, _)| asks_to_write(&small[at + tail.len()..])).map(|(at, _)| at));
    let but = BUT_THE_TEXT.iter().filter_map(|words| small.find(words));
    if let Some(at) = tail.chain(but).min() {
        let head = &sentence[..at];
        return Some(if is_an_order(&small[..at]) || is_a_remark(&small[..at]) { String::new() } else { format!("{}.", head.trim_end()) });
    }
    if is_a_remark(&small) {
        return Some(String::new());
    }
    if !is_an_order(&small) {
        return None;
    }
    // "The conclusion needs a note from the results: sample B lost more colour."
    let told = sentence.split_once(": ").map(|(_, told)| told).filter(|told| told.split_whitespace().count() > 5);
    Some(told.map(capital).unwrap_or_default())
}

fn capital(text: &str) -> String {
    let mut characters = text.trim().chars();
    characters.next().map(|first| first.to_uppercase().chain(characters).collect()).unwrap_or_default()
}

/// "However, in the results …" behind a sentence that went begins with "In the results …".
fn without_joining(sentence: &str) -> Option<String> {
    let small = sentence.to_lowercase();
    let joining = ["tuy nhiên, ", "tuy nhiên ", "tuy vậy, ", "tuy vậy ", "ngoài ra, ", "however, "].into_iter().find(|word| small.starts_with(word))?;
    (small.len() == sentence.len()).then(|| capital(&sentence[joining.len()..]))
}

/// A note without its orders and remarks, or `None` when it has none. A `skipped` sentence is left for another check, unless
/// its fact alone is not; `points_back` says that a sentence speaks of the one before it, so it goes with it. What goes is added to `taken`.
pub fn for_a_reader(note: &str, taken: &mut Vec<String>, skipped: impl Fn(&str) -> bool, points_back: impl Fn(&str) -> bool) -> Option<String> {
    let mark = ["Source review: ", "Kiểm tra nguồn: "].into_iter().find(|mark| note.starts_with(mark)).unwrap_or_default();
    let (mut left, mut changed, mut gone) = (String::new(), false, false);
    for (at, part) in sentences(&note[mark.len()..]).into_iter().enumerate() {
        let said = if gone && points_back(part) { Some(String::new()) } else { fact(part).filter(|fact| !skipped(part) || !fact.is_empty() && !skipped(fact)) };
        let said = said.or_else(|| without_joining(part).filter(|_| gone && !skipped(part)));
        gone = said.as_ref().is_some_and(String::is_empty);
        match said {
            None => {
                if at == 0 {
                    left.push_str(mark);
                }
                left.push_str(part);
            }
            Some(fact) => {
                changed = true;
                taken.push(part.trim().to_string());
                if !fact.is_empty() {
                    if at == 0 {
                        left.push_str(mark);
                    }
                    left.push_str(&fact);
                    left.push(' ');
                }
            }
        }
    }
    changed.then(|| left.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(note: &str) -> String {
        for_a_reader(note, &mut Vec::new(), |_| false, |part| part.starts_with("Nó ")).unwrap_or_else(|| note.to_string())
    }

    /// F32: the fact stays and the order goes. All notes are invented.
    #[test]
    fn an_order_to_a_writer_goes_and_the_fact_stays() {
        for (note, left) in [
            ("Source review: Lát xoài ở 65 °C mất nhiều màu hơn lát ở 45 °C. Hai điểm này cần được nêu cùng, kèm trích dẫn tương ứng.", "Source review: Lát xoài ở 65 °C mất nhiều màu hơn lát ở 45 °C."),
            ("Màu được đo vào ngày 7. Cần nêu ngày đo và dẫn chú thích này, để người xem không hiểu nhầm.", "Màu được đo vào ngày 7."),
            ("Source review: Nên nói rằng bảng không cho thấy xu hướng nào.", "Source review: Bảng không cho thấy xu hướng nào."),
            ("Bảng 1 cho các giá trị này theo % khối lượng, nên cần ghi đơn vị và dẫn cả dòng tiêu đề.", "Bảng 1 cho các giá trị này theo % khối lượng."),
            ("Source review: Câu “Lát mỏng khô nhanh” cần được giới hạn. Chỉ lát 3 mm khô nhanh hơn.", "Chỉ lát 3 mm khô nhanh hơn."),
            ("Kết luận rằng 45 °C là tốt nhất cần kèm một lưu ý từ phần kết quả: lát ở 45 °C cần gấp đôi thời gian sấy.", "Lát ở 45 °C cần gấp đôi thời gian sấy."),
            ("Màu đo trên một giống xoài, nhưng mục này không nêu phạm vi đó.", "Màu đo trên một giống xoài."),
            ("Mục này nói màu không đổi. Tuy nhiên ở phần kết quả, màu giảm ở 65 °C.", "Ở phần kết quả, màu giảm ở 65 °C."),
            ("Màu giảm ở 65 °C. Điểm không thống nhất này với tóm tắt cần được nêu, kèm trích dẫn.", "Màu giảm ở 65 °C."),
            ("Tài liệu có nói điều đó, ở câu ngay sau công thức sấy.", ""),
            ("Cần nêu rõ điểm không nhất quán này thay vì để người đọc hiểu rằng màu không đổi. Nó nằm ở Bảng 2.", ""),
            ("The colour was read on day 7, so it should state the day.", "The colour was read on day 7."),
            ("State the day of the reading. Only slices of 3 mm dried faster.", "Only slices of 3 mm dried faster."),
        ] {
            assert_eq!(read(note), left, "{note}");
        }
    }

    #[test]
    fn a_warning_to_a_reader_stays() {
        for note in [
            "Cần thêm nghiên cứu để xác định cơ chế.", "Kết luận này cần đọc cùng số liệu về độ ẩm.", "Không nên suy rộng cho giống khác.", "Tách riêng ảnh hưởng của nhiệt cần pha loãng mẫu.",
            "Độ ẩm cao có thể dẫn đến nấm mốc, nên cần sấy ngay.", "Nhiệt độ sấy không thống nhất: tóm tắt ghi 45 °C, phần phương pháp ghi 50 °C.", "Cần giới hạn lượng đường ở trẻ nhỏ.",
            "Điều này cần được làm rõ trong các nghiên cứu sau.", "Cần phân biệt màu bề mặt với màu bên trong.", "Các tác giả nêu cơ chế ở mức giả thuyết.", "More work is needed to state a cause.", "The authors state that sugar may be the reason.",
        ] {
            assert_eq!(read(note), note);
        }
    }
}
