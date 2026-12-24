//! The sections of a PDF through the whole path (change `paper-profile`, T2): the real engine, its route, the child process
//! and PDFium. One test document for each step by which sections are found; each has only what its step needs. The rules
//! themselves are tested in `src/sections/tests.rs`.

#[path = "support/engine_process.rs"]
mod engine_process;
#[path = "support/pdf_maker.rs"]
mod pdf_maker;
#[path = "support/pdfium_for_tests.rs"]
mod pdfium_for_tests;

use engine_process::{Engine, Scratch};
use pdf_maker::{styled, PageSpec, Styled};
use serde_json::{json, Value};

const BODY: &str = "Times-Roman";
const BOLD: &str = "Times-Bold";

/// A page: headings (size and font) and paragraphs of full lines, from the top.
struct Sheet {
    runs: Vec<Styled>,
    y: f32,
}

impl Sheet {
    fn new() -> Self {
        Sheet { runs: Vec::new(), y: 760.0 }
    }

    fn line(mut self, size: f32, font: &'static str, text: &str) -> Self {
        self.runs.push(styled(60.0, self.y, size, font, text));
        self.y -= 30.0;
        self
    }

    /// A paragraph of `lines` full lines and a short last one, which ends with `last`.
    fn text(mut self, word: &str, lines: usize, last: &str) -> Self {
        for _ in 0..lines {
            self.runs.push(styled(60.0, self.y, 10.0, BODY, &format!("The {word} was dried for two days in a dark room and then it was put into a closed glass vessel with")));
            self.y -= 12.0;
        }
        self.runs.push(styled(60.0, self.y, 10.0, BODY, last));
        self.y -= 30.0;
        self
    }

    fn page(self) -> PageSpec {
        PageSpec::styled(self.runs)
    }
}

/// The source that the engine makes of a PDF, and the record of its sections.
async fn read(name: &str, bytes: Vec<u8>) -> (Value, Value) {
    let scratch = Scratch::new(name);
    let engine = Engine::start(&scratch, false, Some(&pdfium_for_tests::dll())).await;
    let (status, job) = engine.upload("paper.pdf", bytes, &[]).await;
    assert_eq!(status, 201, "{job}");
    let source = engine.source_of(&job);
    let record = source["metadata"]["document_sections"].clone();
    (source, record)
}

/// Title, level, page and the words of the passage where each section begins.
fn sections(source: &Value, record: &Value) -> Vec<(String, u64, u64)> {
    let list = record["sections"].as_array().unwrap();
    for section in list {
        let first = source["snippets"].as_array().unwrap().iter().find(|snippet| snippet["id"] == section["from"]).unwrap();
        assert_eq!(first["text"], section["title"], "a heading stands alone in its passage");
    }
    list.iter().map(|section| (section["title"].as_str().unwrap().to_string(), section["level"].as_u64().unwrap(), section["page"].as_u64().unwrap())).collect()
}

fn stops(record: &Value) -> Vec<Value> {
    record["stops"].as_array().unwrap().iter().map(|stop| if stop["kind"] == "section" { stop["title"].clone() } else { stop["kind"].clone() }).collect()
}

fn owned(list: &[(&str, u64, u64)]) -> Vec<(String, u64, u64)> {
    list.iter().map(|(title, level, page)| (title.to_string(), *level, *page)).collect()
}

/// Three pages whose headings have the style of the body, with a reference list at the end.
fn paper(headings: [&str; 4], size: f32, font: &'static str) -> Vec<PageSpec> {
    let [one, two, three, four] = headings;
    vec![
        Sheet::new().line(size, font, one).text("amber sample", 8, "salt.").line(size, font, two).text("brown sample", 8, "salt.").page(),
        Sheet::new().line(size, font, three).text("green sample", 8, "salt.").text("dark sample", 8, "salt.").page(),
        Sheet::new().line(size, font, four).text("last sample", 8, "salt.").line(size, font, "References").line(10.0, BODY, "1. Smith, A. Heat and beans. J. Food 2014, 11, 2.").line(10.0, BODY, "2. Results of a dry year. J. Food 2015, 12, 9.").page(),
    ]
}

/// Step 1: the outline. Its entry "References" points to the first page; the text puts it on the third (AC-P2, AC-P6).
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_outline_entry_is_put_where_its_words_stand() {
    let pages = paper(["Why it dried", "What we did", "What we saw", "What it means"], 10.0, BODY);
    let bytes = pdf_maker::with_outline(&pages, &[("Why it dried", 0, 0), ("What we did", 0, 0), ("What we saw", 0, 1), ("What it means", 0, 2), ("References", 0, 0)]);
    let (source, record) = read("sections-outline", bytes).await;
    assert_eq!(record["step"], "outline");
    assert_eq!(sections(&source, &record), owned(&[("Why it dried", 1, 1), ("What we did", 1, 1), ("What we saw", 1, 2), ("What it means", 1, 3), ("References", 1, 3)]));
    let aside = record["aside"].as_object().unwrap();
    assert_eq!(aside.values().collect::<Vec<_>>(), [&json!("references"); 3], "the heading of the list and its two entries");
}

/// Step 2: no outline; the headings are bold and larger, and their words are not common ones.
#[tokio::test(flavor = "multi_thread")]
async fn without_an_outline_the_type_style_finds_the_headings() {
    let (source, record) = read("sections-style", pdf_maker::pdf(&paper(["Why it dried", "What we did", "What we saw", "What it means"], 12.0, BOLD))).await;
    assert_eq!(record["step"], "style");
    assert_eq!(sections(&source, &record), owned(&[("Why it dried", 1, 1), ("What we did", 1, 1), ("What we saw", 1, 2), ("What it means", 1, 3), ("References", 1, 3)]));
}

/// Step 3: no outline and no style; the words and the numbers find the headings. "2. Results of a dry year" of the reference
/// list is none.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_style_words_and_numbers_find_the_headings() {
    let (source, record) = read("sections-words", pdf_maker::pdf(&paper(["1. Introduction", "2. The way we dried it", "3. Results", "4. Conclusions"], 10.0, BODY))).await;
    assert_eq!(record["step"], "words");
    assert_eq!(sections(&source, &record), owned(&[("1. Introduction", 1, 1), ("2. The way we dried it", 1, 1), ("3. Results", 1, 2), ("4. Conclusions", 1, 3), ("References", 1, 3)]));
}

/// Step 4: only a printed table of contents names the sections. Its pages are the printed ones: one less than in the file.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_printed_table_of_contents_gives_its_sections() {
    let mut pages = paper(["Why it dried", "What we did", "What we saw", "What it means"], 10.0, BODY);
    let contents = [("Why it dried", 1), ("What we did", 1), ("What we saw", 2), ("What it means", 3)]
        .iter()
        .fold(Sheet::new().line(10.0, BODY, "The beans of the dry year").line(10.0, BODY, "Contents"), |sheet, (title, page)| sheet.line(10.0, BODY, &format!("{title} {} {page}", ".".repeat(120))));
    pages.insert(0, contents.page());
    let (source, record) = read("sections-contents", pdf_maker::pdf(&pages)).await;
    assert_eq!(record["step"], "contents", "{record:#}");
    assert_eq!(sections(&source, &record), owned(&[("Why it dried", 1, 2), ("What we did", 1, 2), ("What we saw", 1, 3), ("What it means", 1, 4)]));
}

/// Step 5: no heading; the first mention of each figure divides the text, and the record says so.
#[tokio::test(flavor = "multi_thread")]
async fn without_headings_the_figures_divide_the_text() {
    let pages = [
        Sheet::new().text("amber sample", 8, "salt.").text("brown sample", 6, "salt, as Fig. 1 shows.").page(),
        Sheet::new().text("green sample", 8, "salt, as in Supplementary Fig. 2.").text("dark sample", 6, "salt, as Fig. 2 shows, and not as Fig. 1.").page(),
    ];
    let (_, record) = read("sections-figures", pdf_maker::pdf(&pages)).await;
    assert_eq!((&record["step"], &record["sections"]), (&json!("figures"), &json!([])));
    let found: Vec<(&Value, &Value, &Value)> = record["stops"].as_array().unwrap().iter().map(|stop| (&stop["kind"], &stop["figures"], &stop["page"])).collect();
    assert_eq!(found, [(&json!("overview"), &Value::Null, &json!(1)), (&json!("figures"), &json!([1]), &json!(1)), (&json!("figures"), &json!([2]), &json!(2))]);
}

/// Step 6: nothing to go by; even parts, cut between paragraphs, with their pages.
#[tokio::test(flavor = "multi_thread")]
async fn with_nothing_the_text_is_cut_into_even_parts() {
    let pages: Vec<PageSpec> = (0..4).map(|_| Sheet::new().text("amber sample", 18, "salt.").text("brown sample", 18, "salt.").page()).collect();
    let (_, record) = read("sections-parts", pdf_maker::pdf(&pages)).await;
    assert_eq!(record["step"], "parts");
    assert_eq!(stops(&record), ["part", "part"]);
    let found: Vec<(&Value, &Value, &Value)> = record["stops"].as_array().unwrap().iter().map(|stop| (&stop["number"], &stop["page"], &stop["last_page"])).collect();
    assert_eq!(found, [(&json!(1), &json!(1), &json!(2)), (&json!(2), &json!(3), &json!(4))]);
}

/// Every passage has its page and its rectangle there; the passages themselves keep their closed list of fields.
#[tokio::test(flavor = "multi_thread")]
async fn every_passage_has_its_place_beside_it() {
    let (source, record) = read("sections-places", pdf_maker::pdf(&paper(["1. Introduction", "2. Methods", "3. Results", "4. Conclusions"], 12.0, BOLD))).await;
    let snippets = source["snippets"].as_array().unwrap();
    let places = record["places"].as_object().unwrap();
    assert_eq!(places.len(), snippets.len());
    let first = places[snippets[0]["id"].as_str().unwrap()][0].as_array().unwrap();
    assert_eq!(first[0], 1);
    assert!((first[1].as_f64().unwrap() - 60.0).abs() < 3.0 && first[2].as_f64().unwrap() > 740.0, "{first:?}");
    assert_eq!(snippets[0].as_object().unwrap().keys().collect::<Vec<_>>(), ["id", "text", "start", "end", "duration", "timing_basis", "speaker"]);
}

/// AC-P23, through the route: a typed title wins; then the title in the data of the file when it is a real one; then the
/// largest text of page 1; the name of the file when there is neither.
#[tokio::test(flavor = "multi_thread")]
async fn the_title_of_a_piece_is_the_title_of_the_paper() {
    let titled = |size: f32| {
        let mut pages = paper(["Why it dried", "What we did", "What we saw", "What it means"], 12.0, BOLD);
        pages[0] = Sheet::new().line(size, BODY, "The dry beans of the south").text("amber sample", 8, "salt.").page();
        pages
    };
    let scratch = Scratch::new("sections-title");
    let engine = Engine::start(&scratch, false, Some(&pdfium_for_tests::dll())).await;
    let mut titles = Vec::new();
    for (bytes, fields) in [
        (pdf_maker::with_title(&titled(18.0), "The Dry Beans of the South"), &[("title", "My own title")][..]),
        (pdf_maker::with_title(&titled(18.0), "The Dry Beans of the South"), &[("title", "  ")]),
        (pdf_maker::with_title(&titled(18.0), "Microsoft Word - beans_v2.doc"), &[]),
        (pdf_maker::pdf(&titled(18.0)), &[]),
        (pdf_maker::pdf(&titled(10.0)), &[]),
    ] {
        let (status, job) = engine.upload("beans-2014.pdf", bytes, fields).await;
        assert_eq!(status, 201, "{job}");
        titles.push(engine.source_of(&job)["title"].as_str().unwrap().to_string());
    }
    assert_eq!(titles, ["My own title", "The Dry Beans of the South", "The dry beans of the south", "The dry beans of the south", "beans-2014"]);
}

/// A real paper (not in the repository): `DISTILL_TEST_PAPER` names it and `DISTILL_TEST_STOPS` the number of its stops. The
/// sections, the stops and the passages that are set aside go to `<DISTILL_TEST_OUT>\<DISTILL_TEST_NAME>-sections.txt`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a paper: DISTILL_TEST_PAPER"]
async fn a_real_paper_has_its_sections_and_stops() {
    let paper = std::env::var_os("DISTILL_TEST_PAPER").expect("DISTILL_TEST_PAPER names a PDF");
    let (source, record) = read("sections-paper", std::fs::read(paper).unwrap()).await;
    let snippets = source["snippets"].as_array().unwrap();
    let mut out = format!("title: {}\nstep: {}\n\nSECTIONS\n", source["title"], record["step"]);
    for section in record["sections"].as_array().unwrap() {
        out += &format!("{}{} (page {})\n", "  ".repeat(section["level"].as_u64().unwrap() as usize), section["title"].as_str().unwrap(), section["page"]);
    }
    let list = record["stops"].as_array().unwrap();
    out += &format!("\n{} STOPS\n", list.len());
    for stop in list {
        out += &format!("  {} {} {} (pages {} to {})\n", stop["kind"], stop["title"], stop["figures"], stop["page"], stop["last_page"]);
    }
    out += "\nSET ASIDE\n";
    for snippet in snippets {
        if let Some(group) = record["aside"][snippet["id"].as_str().unwrap()].as_str() {
            out += &format!("  {group}: {}\n", snippet["text"].as_str().unwrap().chars().take(70).collect::<String>());
        }
    }
    println!("{} sections, {} stops, step {}", record["sections"].as_array().unwrap().len(), list.len(), record["step"]);
    if let (Some(folder), Ok(name)) = (std::env::var_os("DISTILL_TEST_OUT"), std::env::var("DISTILL_TEST_NAME")) {
        std::fs::write(std::path::Path::new(&folder).join(format!("{name}-sections.txt")), out).unwrap();
    }
    if let Ok(stops) = std::env::var("DISTILL_TEST_STOPS") {
        assert_eq!(list.len().to_string(), stops);
    }
}
