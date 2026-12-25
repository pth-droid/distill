//! AC-P14 and the signs that could not be read. The sentences are invented.

use super::*;

fn alarms_in(text: &str, passage: &str, whole: &str, language: &str) -> Vec<(String, Fault)> {
    let whole = Whole::new(&format!("{whole} {passage}"), "en");
    Passages::new(passage, &whole, "en").alarms(text, language).into_iter().map(|alarm| (alarm.printed, alarm.fault)).collect()
}

fn faults(text: &str, passage: &str) -> Vec<Fault> {
    alarms_in(text, passage, "", "vi").into_iter().map(|(_, fault)| fault).collect()
}

fn passes(text: &str, passage: &str) {
    assert_eq!(alarms_in(text, passage, "", "vi"), [], "{text} | {passage}");
}

#[test]
fn a_wrong_number_is_refused() {
    assert_eq!(faults("Lát xoài giữ 92,4% màu.", "The slices kept 91.4% of their colour."), [Fault::Missing]);
    assert_eq!(faults("Có bốn mẻ xoài.", "Three batches of mango were dried."), [Fault::Missing]);
    assert_eq!(faults("Tỷ lệ là 28:1.", "The ratio was about 27:1."), [Fault::Missing]);
}

#[test]
fn a_lost_minus_sign_is_refused() {
    for passage in ["The midpoint was −12.6 °C.", "The midpoint was –12.6 °C.", "The midpoint was -12.6 °C.", "The midpoint was − 12.6 °C.", "45 | −12.6 ± 0.3 a | 0.52"] {
        assert_eq!(faults("Điểm giữa là 12,6 °C.", passage), [Fault::Sign], "{passage}");
        passes("Điểm giữa là −12,6 °C.", passage);
        passes("Điểm giữa là -12.6 °C.", passage);
    }
    assert_eq!(faults("Điểm giữa là −12,6 °C.", "The midpoint was 12.6 °C."), [Fault::Sign]);
}

#[test]
fn another_unit_is_refused() {
    assert_eq!(faults("Áp suất là 1400 bar.", "a pressure of 1400 kPa"), [Fault::Unit]);
    assert_eq!(faults("Gió thổi 1,2 m mỗi phút.", "an air speed of 1.2 m s⁻¹"), [Fault::Unit]);
    assert_eq!(faults("Năng lượng là 94 kJ.", "an energy of 94 kJ mol⁻¹"), [Fault::Unit]);
    assert_eq!(faults("Mức tăng là 5 điểm phần trăm.", "a rise of 5%"), [Fault::Unit]);
    for (text, passage) in [
        ("Gió thổi 1,2 m/s.", "an air speed of 1.2 m s⁻¹"),
        ("Gió thổi 1.2 m/giây.", "an air speed of 1.2 m s-1"),
        ("Dòng khí 100 mL/phút", "a flow of 100 mL min⁻¹"),
        ("Dòng khí 100 ml mỗi phút", "a flow of 100 mL min⁻¹"),
        ("tăng 10 °C mỗi phút", "warmed at 10 °C per min"),
        ("94 đến 105 kJ/mol", "from 94 to 105 kJ mol⁻¹"),
        ("12 g/100 g", "12 g per 100 g"),
        ("91,4 phần trăm", "91.4%"),
        ("sấy trong 18,5 giờ", "45 | 18.5 | 91.4"),
        ("nóng đến 65 độ C", "heated to 65°C"),
    ] {
        passes(text, passage);
    }
}

#[test]
fn a_flattened_power_of_ten_is_refused() {
    let passage = "a rate factor of 3.2·10⁻³ at 45 °C and 5.63 × 10¹⁰ at 65 °C";
    assert!(faults("Hệ số là 3,2·103.", passage).contains(&Fault::Power));
    assert_eq!(faults("Hệ số là 3,2.", passage), [Fault::Power]);
    assert_eq!(faults("Hệ số là 3,2·10³.", passage), [Fault::Power]);
    assert_eq!(faults("Hệ số là 5,63·10¹.", passage), [Fault::Power]);
    for text in ["Hệ số là 3,2·10⁻³.", "Hệ số là 3.2 × 10^-3.", "Hệ số là 3,2×10^{-3}.", "Hệ số là 5,63·10¹⁰.", "Hệ số là 5.63e10."] {
        passes(text, passage);
    }
    passes("khoảng 10⁻³", "about 10⁻³");
    assert_eq!(faults("10³", "10⁻³"), [Fault::Power]);
}

#[test]
fn a_rounded_or_a_calculated_number_is_refused() {
    let passage = "The colour was 28.9 and later 31.4.";
    assert_eq!(faults("Màu khoảng 30.", passage), [Fault::Missing]);
    assert_eq!(faults("Màu là 29.", passage), [Fault::Missing]);
    assert_eq!(faults("Màu tăng 2,5.", passage), [Fault::Missing]);
}

#[test]
fn a_decimal_comma_is_a_decimal_point() {
    passes("Từ 30,9 đến 31,2% và 0,486.", "between 30.9 and 31.2%, with 0.486 for the first");
    passes("Mức 4 %", "a level of 4.0%");
    passes("1.400 kPa hoặc 1400 kPa", "1,400 kPa");
    passes("12 500 mẫu", "12,500 samples");
    assert_eq!(faults("1.4 kPa", "1,400 kPa"), [Fault::Missing]);
    // A document in English writes no thousand with a point.
    assert_eq!(faults("1400 kPa", "1.400 kPa"), [Fault::Missing]);
}

/// F36: "60.4 ± 5.1, 45.7%" gives the 60.4 no unit of its own, and "400 samples" of a passage has no unit that could differ.
#[test]
fn a_unit_that_is_not_there_is_no_other_unit() {
    assert_eq!(faults("Bề dày trung bình 6,4 ± 0,2, 45,7% là xoài.", "a mean thickness of 6.4 ± 0.2 mm, and 45.7% were mangoes"), [Fault::NoUnit, Fault::NoUnit]);
    assert_eq!(faults("Có 400 kg.", "400 samples were cut"), [Fault::NoUnit]);
    assert_eq!(faults("Bề dày 6,4 cm.", "a mean thickness of 6.4 ± 0.2 mm"), [Fault::Unit]);
}

#[test]
fn ranges_lists_and_every_dash_are_read() {
    let range = "The shares were 41.6 to 41.9% and 30.9 to 31.2%, respectively.";
    for text in ["30,9–31,2%", "30,9 – 31,2%", "từ 30,9% đến 31,2%", "30.9-31.2 %", "41,6–41,9% và 30,9–31,2%"] {
        passes(text, range);
    }
    let cold = "The midpoint varied from –11.2 to –11.9 °C.";
    passes("từ −11,2 đến −11,9 °C", cold);
    passes("−11,2–−11,9 °C", cold);
    assert_eq!(faults("từ 11,2 đến 11,9 °C", cold), [Fault::Sign, Fault::Sign]);
    let list = "heated at rates of 2.5, 4.0, 5.0 and 12.5 °C per min";
    passes("2,5; 4; 5 và 12,5 °C/phút", list);
    passes("Tốc độ 2,5 °C/phút", list);
    assert_eq!(faults("Tốc độ 4 °C", list), [Fault::Unit]);
}

#[test]
fn a_formula_is_a_word() {
    passes("Dùng O2, N₂, CO2 và C18:2; xem u7 và mẫu A3.", "The gas was changed.");
    passes("ở độ sâu 3D", "in space");
    assert_eq!(faults("Có 18 axit.", "The acid C18:2 was found."), [Fault::Missing]);
}

#[test]
fn number_words_count() {
    passes("Đường cong có bốn giai đoạn.", "The curve has four stages.");
    passes("Có 4 giai đoạn.", "The curve has four stages.");
    passes("Có ba mẻ.", "3 batches were dried.");
    passes("Mất hơn hai lần thời gian.", "It needs more than twice the time.");
    // Words with another meaning claim nothing.
    passes("Xoài chín được sấy một năm trước.", "Ripe mango was dried last year.");
    passes("Hai loại quả được so sánh.", "Ripe and green fruit were compared.");
}

#[test]
fn citations_and_labels_are_the_ones_of_the_document() {
    let passage = "Holm et al. [3] and others [5–7] reported −15.0 °C.";
    passes("Holm và cộng sự [3] ghi −15,0 °C; xem thêm [6].", passage);
    assert_eq!(faults("Theo [4], giá trị là −15,0 °C.", passage), [Fault::Citation]);
    assert_eq!(faults("Có 3 nhóm.", passage), [Fault::Missing]);
    assert_eq!(alarms_in("Bảng 1 và Hình 2 cho thấy điều này.", passage, "Table 1 has it. See Figures 2 and 3.", "vi"), []);
    assert_eq!(alarms_in("Hình 4 cho thấy điều này.", passage, "Table 4 has it.", "vi"), [("4".to_string(), Fault::Label)]);
    passes("Có hai cách: (1) sấy, (2) phơi.", passage);
}

/// A direction is a part of the number: the passage has it, or the text may not say it.
#[test]
fn a_direction_that_the_passage_lacks_is_refused() {
    for (text, passage) in [
        ("ít nhất 4 tách mỗi ngày", "4 cups per day"),
        ("≥4 tách mỗi ngày", "4 cups/day"),
        ("4 tách mỗi ngày trở lên", "4 cups/day"),
        ("tối đa 4 tách", "4 cups"),
        ("dưới 15%", "a content of 15%"),
        ("khoảng 30%", "a content of 30%"),
        ("hơn 30%", "a content of 30%"),
        ("trên 30%", "a content of 30%"),
        ("~30%", "a content of 30%"),
        ("tối đa 4 tách", "at least 4 cups"),
        ("<4 tách", "≤4 cups"),
        ("± 1,2", "a value of 1.2"),
    ] {
        assert_eq!(faults(text, passage), [Fault::Direction], "{text} | {passage}");
    }
    for text in ["at least 4 cups", "4 cups or more", "over 4 cups", "up to 4 cups", "about 4 cups"] {
        assert_eq!(alarms_in(text, "4 cups per day", "", "en").iter().map(|(_, fault)| *fault).collect::<Vec<_>>(), [Fault::Direction], "{text}");
    }
    for (text, passage) in [
        ("ít nhất 4 tách mỗi ngày", "≥4 cups/day"),
        ("từ 4 tách trở lên", "at least 4 cups"),
        ("≥ 4 tách", "4 or more cups"),
        ("dưới 15%", "fell below 15%"),
        ("khoảng 4–6%", "about 4–6%"),
        ("khoảng 27:1", "a ratio of about 27:1"),
        ("27:1", "a ratio of about 27:1"),
        ("hơn 30%", "over 30%"),
        ("p < 0,05", "p < 0.05"),
        // These words compare or name a place.
        ("thấp hơn 62,8% của mẻ kia", "against 62.8% of the other batch"),
        ("đo trên 45 mẫu", "45 samples were measured"),
        ("over 3 months", "for 3 months"),
    ] {
        passes(text, passage);
    }
}

/// Texts of real runs that the check once refused: each one is right.
#[test]
fn right_texts_of_real_runs_pass() {
    for (text, passage) in [
        ("sáu tốc độ gia nhiệt", "heated at the rates of 2.5, 4.0, 5.0, 7.5, 10.0 and 12.5 °C per min"),
        ("ba tốc độ (7,5, 10,0 và 12,5 °C/phút)", "7.5, 10.0 and 12.5 °C per min were compared, and 2.5 was not"),
        ("phân tích làm ba lần", "All analyses were completed in triplicate."),
        ("nằm trong khoảng −11,2 đến −11,9 °C", "varied from –11.2 to –11.9 °C"),
        ("khoảng 94–105 kJ/mol", "ranged from 94 to 105 kJ mol⁻¹"),
        ("Ea theo Ton/Tmax là 94,11/30,72 kJ/mol", "a | 94.11 | 5.63·10¹⁰\nb | 30.72 | 5.36·10²"),
        ("ở 120 °C", "at a temperature of 120 ◦C and"),
        ("29–33 kJ/mol", "29 to 33 kJ mol−1for both"),
        ("hai đỉnh ở khoảng 200 và 425 °C", "a peak at 200 °C and the second at about 425 °C"),
        ("theo mục 3.2", "3.2. Results of the heat test"),
    ] {
        passes(text, passage);
    }
    assert_eq!(faults("Có bảy tốc độ gia nhiệt.", "at the rates of 2.5, 4.0, 5.0, 7.5, 10.0 and 12.5 °C per min"), [Fault::Missing]);
    assert_eq!(faults("khoảng 94 kJ/mol", "a value of 94 kJ mol⁻¹"), [Fault::Direction]);
}

/// "≥4 cups" is not "4 cups": this fault was found in a real paper.
#[test]
fn a_printed_direction_may_not_be_lost() {
    assert_eq!(faults("Nhóm uống 4 tách mỗi ngày.", "The group drank ≥4 cups/day."), [Fault::LostDirection]);
    assert_eq!(faults("p là 0,05", "p < 0.05"), [Fault::LostDirection]);
    passes("Nhóm uống 4 tách mỗi ngày.", "One group drank ≥4 cups/day, another 4 cups/day.");
    passes("Trung bình −19,99", "−19.99 ± 1.17");
}

#[test]
fn a_sign_that_could_not_be_read_is_neither_guessed_nor_left_out() {
    let passage = "The group drank \u{FFFD}4 cups/day and slept 7 h.";
    for text in ["Nhóm uống ít nhất 4 tách mỗi ngày.", "Nhóm uống ≥4 tách mỗi ngày.", "Nhóm uống 4 tách mỗi ngày.", "Nhóm uống khoảng 4 tách, dấu trước số không đọc được."] {
        assert_eq!(faults(text, passage), [Fault::Unread], "{text}");
    }
    assert_eq!(faults("Nhóm uống 4 tách.", "The group drank \u{FFFD} 4 cups/day."), [Fault::Unread]);
    passes("Nhóm uống 4 tách mỗi ngày; dấu in trước số 4 không đọc được.", passage);
    passes("Nhóm uống \u{FFFD}4 tách mỗi ngày.", passage);
    assert_eq!(alarms_in("4 cups a day (the sign before 4 could not be read)", passage, "", "en"), []);
    passes("Nhóm ngủ 7 giờ.", passage);
}

/// F16 of the live runs: right numbers that the check called wrong. The sentences are invented and have the same form.
#[test]
fn right_numbers_of_the_next_runs_pass() {
    for (text, passage) in [
        // A direction in the words of ages, lengths and sizes.
        ("thêm người dưới 40 tuổi", "adding people younger than 40 years old"),
        ("người dưới 40 tuổi", "those under the age of 40 years"),
        ("từ 40 tuổi trở lên", "adults aged 40 years or older"),
        ("từ 40 tuổi trở lên", "adults aged 40 and over"),
        ("ít nhất 40 tuổi", "aged 40 years and older"),
        ("theo dõi ít nhất 12 tháng", "followed for 12 months or longer"),
        ("hơn 12 tháng", "for longer than 12 months"),
        ("dưới 5 mm", "shorter than 5 mm"),
        // The unit behind a semicolon belongs to another statement.
        ("Tuổi trung bình 40,4 ± 3,1; 45,7% là nữ.", "The mean age was 40.4 ± 3.1 years, and 45.7% were female."),
        ("(tỷ số 0,70; 95% CI 0,58–0,86)", "a ratio of 0.70 (95% CI, 0.58 to 0.86) at 5%"),
        // The two parts of a mixture.
        ("trong nước/cồn 80:20", "in water/ethanol 80/20 (v/v)"),
        ("trong nước/cồn 80/20", "in water/ethanol 80:20 (v/v)"),
        // A count of repetitions.
        ("pha năm lần", "each sample was brewed in quintuplicate"),
        ("bù số liệu 5 lần lặp", "imputation based on 5 replications"),
        ("8 phút mỗi lần đo", "a run time of 8 min per injection"),
        ("đo cách 30 phút", "measured at 30-min intervals"),
        ("ở 14, 28 và 91 ngày", "Depth at 14 d, 28 d, 91 d"),
    ] {
        passes(text, passage);
    }
    assert_eq!(alarms_in("Hình 1 và Hình 2, 3 cho thấy điều này.", "The models are shown.", "Fig 1. Curves. Fig 2. Bars. Figs 2 and 3 show it.", "vi"), []);
    // The same words still refuse a wrong number.
    assert_eq!(faults("người dưới 40 tuổi", "adults aged 40 years or older"), [Fault::Direction]);
    assert_eq!(faults("tỷ lệ 1:3", "a third (1/3) of the fruit"), [Fault::Missing]);
    assert_eq!(faults("tăng 5 lần", "5 replications"), [Fault::NoUnit]);
    // F40: "lần lượt" says "in turn", it is no unit. The numbers only lack the unit, which gives no note.
    assert!(!faults("Các mẫu 5, 10, 15 lần lượt đạt thấp hơn.", "substituted with 5, 10, and 15% of the cement").contains(&Fault::Unit));
    assert_eq!(faults("Tốc độ 2,5; 4 và 5 °C/phút.", "at 2.5, 4.0 and 5.0 kPa"), [Fault::NoUnit, Fault::NoUnit, Fault::Unit]);
    assert_eq!(alarms_in("Hình 2 và 7 cho thấy điều này.", "The models are shown.", "Fig 2. Bars.", "vi"), [("7".to_string(), Fault::Label)]);
}

/// F42: a date is one number, in every usual form. Nobody judges whether the day exists.
#[test]
fn a_date_is_found_in_any_form() {
    let printed = ["on June 31, 2020, the last tray", "on 31 June 2020", "on the 31st of June, 2020", "on Jun. 31 2020", "(2020-06-31)", "on 31/06/2020", "on 6/31/2020", "on 31.6.2020", "ngày 31 tháng 6 năm 2020"];
    for passage in printed {
        for text in ["Sấy đến 31/6/2020.", "Sấy đến 31/06/2020.", "Sấy đến ngày 31 tháng 6 năm 2020.", "Sấy đến 31 tháng 6, 2020.", "Sấy đến 2020-06-31.", "Sấy đến 31-6-2020."] {
            passes(text, passage);
        }
        assert_eq!(alarms_in("Dried until June 31, 2020.", passage, "", "en"), [], "{passage}");
        for wrong in ["Sấy đến 30/6/2020.", "Sấy đến 31/7/2020.", "Sấy đến 31/6/2021.", "Sấy đến ngày 31 tháng 7 năm 2020.", "Sấy đến ngày 30 tháng 6 năm 2020."] {
            assert_eq!(faults(wrong, passage), [Fault::Missing], "{wrong} | {passage}");
        }
        assert_eq!(alarms_in("Dried until July 31, 2020.", passage, "", "en"), [("July 31, 2020".to_string(), Fault::Missing)], "{passage}");
    }
    assert_eq!(alarms_in("Sấy đến ngày 30 tháng 6 năm 2020.", printed[0], "", "vi"), [("30 tháng 6 năm 2020".to_string(), Fault::Missing)]);
}

/// F42: a Vietnamese text gives the day first; an English passage can mean either.
#[test]
fn the_day_and_the_month_are_not_changed_over() {
    assert_eq!(faults("Sấy ngày 12/3/2020.", "dried on December 3, 2020"), [Fault::Missing]);
    passes("Sấy ngày 3/12/2020.", "dried on December 3, 2020");
    passes("Sấy ngày 3/12/2020.", "dried on 12/3/2020");
    // No month 13: only one reading is left.
    passes("Sấy ngày 5/13/2020.", "dried on May 13, 2020");
}

/// F42: a range says the month or the year once. The parts of a date still count alone, and what is no date is read as before.
#[test]
fn the_parts_and_the_ranges_of_a_date_count() {
    for passage in ["from June 1 to June 30, 2020", "June 1–30, 2020", "from 1 to 30 June 2020", "1 June and 30 June 2020"] {
        passes("Từ 1/6/2020 đến 30/6/2020.", passage);
        passes("Từ ngày 1 đến ngày 30 tháng 6 năm 2020.", passage);
        assert_eq!(alarms_in("From June 1, 2020 to June 30, 2020", passage, "", "en"), [], "{passage}");
        assert_eq!(faults("Từ 2/6/2020 đến 30/6/2020.", passage), [Fault::Missing], "{passage}");
    }
    passes("Năm 2020 có 31 khay.", "On June 31, 2020");
    assert_eq!(faults("Từ 1/6/2020.", "On June 1 we dried 30 trays; in 2020 none."), [Fault::Missing]);
    assert_eq!(faults("tỷ lệ 45/13/2020", "a ratio of 45/14/2020"), [Fault::Missing]);
    passes("tỷ lệ 45/13/2020", "a ratio of 45/13/2020");
    passes("Có 31 khay may mắn, 2020 lát.", "31 trays may have 2020 slices");
}

/// F45: "5/10/15%" is three levels that share a unit, not one ratio. Each level is still checked alone.
#[test]
fn percents_joined_by_slashes_are_each_a_value() {
    passes("Ba mức tro 5/10/15%.", "with 5%, 10%, and 15% SCG ash");
    assert_eq!(faults("Ba mức tro 5/10/25%.", "with 5%, 10%, and 15% SCG ash"), [Fault::Missing]);
}

/// F46: a number that a text names as a reference is the mark of a cited work, in brackets or as a raised number.
#[test]
fn a_named_reference_is_a_citation() {
    let raised = "sweet (as the panel said)⁶² but not sour⁶³, dry (rough⁶⁴, bitter⁶⁵)";
    let brackets = "sweet [62], sour [63] and dry [64,65]";
    for passage in [raised, brackets, "sweet⁶²⁻⁶⁵", "sweet [62–65]", "as in refs. 62–65"] {
        for text in [
            "dẫn từ tài liệu tham khảo 62–65.", "Theo tài liệu tham khảo số 62, 63 và 65, vị này mạnh.", "(tài liệu tham khảo 62,63)", "Tài liệu tham khảo 62 và 63 cho thấy điều này.",
            "see reference 62.", "refs. 62, 63 and 65", "Ref. 62 and refs 64 to 65 report it.", "References 62 and 63 show it.", "Theo [62] và [65].",
        ] {
            passes(text, passage);
        }
        for (text, wrong) in [("tài liệu tham khảo 62–66", "66"), ("tài liệu tham khảo 61", "61"), ("refs. 62, 63 and 68", "68"), ("tài liệu tham khảo 62,69", "69")] {
            assert_eq!(alarms_in(text, passage, "", "vi"), [(wrong.to_string(), Fault::Citation)], "{text} | {passage}");
        }
    }
    // A measured number is no mark.
    assert_eq!(faults("tài liệu tham khảo 62", "We dried 62 slices for 62 min."), [Fault::Citation]);
}

/// F46: a raised number proves a citation and nothing else, and a power is no citation.
#[test]
fn a_raised_mark_never_proves_a_measured_number() {
    let passage = "sweet⁶² and sour⁶³ slices of 5 cm² at 3·10⁵ and 7 kg m⁻³, in m² and mol²";
    for text in ["Có 62 lát xoài.", "Sấy 63 phút.", "Giữ 62% màu.", "62 tài liệu", "Theo tài liệu tham khảo 62, 63 lát xoài đã khô.", "The reference 62 slices were dry.", "tài liệu tham khảo 62 °C"] {
        assert_eq!(faults(text, passage), [Fault::Missing], "{text}");
    }
    for text in ["tài liệu tham khảo 2", "tài liệu tham khảo 3", "reference 5"] {
        assert_eq!(faults(text, passage), [Fault::Citation], "{text}");
    }
    passes("Lát 5 cm² ở 3·10⁵ và 7 kg m⁻³.", passage);
    assert_eq!(faults("Lát ở 3·10⁶.", passage), [Fault::Power]);
    // A number of a passage behind such a word still counts alone, as before.
    passes("Quy trình của công bố 38.", "aligned with ref. 38");
    passes("so với mẫu đối chứng 0.45OPC và 28 ngày", "Compared to the reference 0.45OPC at the reference 28 days");
}
