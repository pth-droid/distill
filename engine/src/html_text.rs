//! The main text of a saved web page (`.html`, `.htm`), change `local-sources-r2`, task T2.
//!
//! The page is parsed by an HTML parser (`scraper`, which is `html5ever`) and walked once. Nothing that the page points
//! at is fetched: the parser reads the text it is given and has no way to open a link. Scripts, styles, menus, forms,
//! frames, sidebars, hidden parts and (outside the main part) the header and footer of the site are left out. If the
//! page has a `<main>`, only that is read; otherwise the `<body>`. Block elements end a paragraph, a table row is one
//! paragraph with its cells apart by " | ", a `<br>` is a line break inside a paragraph.

use scraper::{Html, Node};

/// Elements whose whole content is not text of the page.
const SKIPPED: [&str; 24] = [
    "script", "style", "noscript", "template", "head", "nav", "form", "iframe", "object", "embed", "svg", "canvas", "button", "select",
    "textarea", "input", "dialog", "audio", "video", "map", "datalist", "option", "aside", "math",
];
/// The role of an element that is not the main text.
const SKIPPED_ROLES: [&str; 5] = ["navigation", "search", "banner", "contentinfo", "complementary"];
/// Elements that end a paragraph before and after them.
const BLOCKS: [&str; 33] = [
    "p", "div", "section", "article", "main", "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "li", "dl", "dt", "dd", "blockquote", "pre",
    "figure", "figcaption", "hr", "address", "details", "summary", "fieldset", "caption", "table", "thead", "tbody", "tfoot", "header", "footer",
];

/// A table row being read.
struct Row {
    /// The finished cells.
    cells: Vec<String>,
    /// A cell of this row is being read.
    open: bool,
    /// The paragraph that was being read where the row started (the cell that holds a table inside a table).
    saved: String,
}

#[derive(Default)]
struct Reader {
    /// The finished paragraphs, each with its level when it is a heading (`h1` is 1).
    blocks: Vec<(String, Option<usize>)>,
    /// Inside a heading: its level.
    heading: Option<usize>,
    /// The paragraph being read; "\n" in it is a line break.
    current: String,
    /// The rows of the tables being read, the innermost last.
    rows: Vec<Row>,
    /// Inside `<pre>`: spaces and line ends of the source are kept.
    in_pre: usize,
    /// Inside `<main>` or `<article>`: the header and footer there belong to the text.
    in_article: usize,
}

/// The level of the element `h1` to `h6`.
fn level_of(name: &str) -> Option<usize> {
    name.strip_prefix('h')?.parse().ok().filter(|level| (1..=6).contains(level))
}

/// The paragraph as lines: each trimmed, runs of spaces folded, empty lines dropped.
fn tidy(text: &str) -> String {
    text.split('\n')
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

impl Reader {
    /// Ends the paragraph. Inside a table cell nothing ends: the content of the cell is one text.
    fn flush(&mut self) {
        if !self.rows.is_empty() {
            if !self.current.ends_with(' ') && !self.current.is_empty() {
                self.current.push(' ');
            }
            return;
        }
        let text = tidy(&std::mem::take(&mut self.current));
        if !text.is_empty() {
            self.blocks.push((text, self.heading));
        }
    }

    /// Ends the cell of the innermost row, if one is open.
    fn finish_cell(&mut self) {
        if self.rows.last().is_some_and(|row| row.open) {
            let cell = tidy(&std::mem::take(&mut self.current)).replace('\n', " ");
            if let Some(row) = self.rows.last_mut() {
                row.cells.push(cell);
                row.open = false;
            }
        }
    }

    fn text(&mut self, text: &str) {
        if self.in_pre > 0 {
            self.current.push_str(text);
            return;
        }
        let starts = text.starts_with(char::is_whitespace);
        let ends = text.ends_with(char::is_whitespace);
        let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if words.is_empty() {
            if starts && !self.current.is_empty() && !self.current.ends_with([' ', '\n']) {
                self.current.push(' ');
            }
            return;
        }
        if starts && !self.current.is_empty() && !self.current.ends_with([' ', '\n']) {
            self.current.push(' ');
        }
        self.current.push_str(&words);
        if ends {
            self.current.push(' ');
        }
    }

    /// Starts an element. `false`: the element and what is in it are not read.
    fn open(&mut self, name: &str, element: &scraper::node::Element) -> bool {
        let hidden = element.attr("hidden").is_some() || element.attr("aria-hidden") == Some("true");
        let role = element.attr("role").map(str::to_ascii_lowercase);
        let site_part = matches!(name, "header" | "footer") && self.in_article == 0;
        if hidden || SKIPPED.contains(&name) || site_part || role.as_deref().is_some_and(|role| SKIPPED_ROLES.contains(&role)) {
            self.flush();
            return false;
        }
        match name {
            "br" => self.current.push('\n'),
            "tr" => {
                self.flush();
                let saved = std::mem::take(&mut self.current);
                self.rows.push(Row { cells: Vec::new(), open: false, saved });
            }
            "td" | "th" => {
                if !self.rows.is_empty() {
                    self.finish_cell();
                    // What lies between the cells (spaces of the source) is not part of the next cell.
                    self.current.clear();
                    if let Some(row) = self.rows.last_mut() {
                        row.open = true;
                    }
                }
            }
            "pre" => {
                self.flush();
                self.in_pre += 1;
            }
            "main" | "article" => {
                self.flush();
                self.in_article += 1;
            }
            _ if BLOCKS.contains(&name) => {
                self.flush();
                self.heading = level_of(name).or(self.heading);
            }
            _ => {}
        }
        true
    }

    fn close(&mut self, name: &str) {
        match name {
            "tr" => {
                self.finish_cell();
                let Some(row) = self.rows.pop() else { return };
                self.current = row.saved;
                if row.cells.iter().any(|cell| !cell.is_empty()) {
                    let text = row.cells.join(" | ");
                    if self.rows.is_empty() {
                        self.blocks.push((text, None));
                    } else {
                        // A table inside a cell: its row is part of that cell.
                        self.current.push_str(&text);
                        self.current.push(' ');
                    }
                }
            }
            "td" | "th" => self.finish_cell(),
            "pre" => {
                self.flush();
                self.in_pre = self.in_pre.saturating_sub(1);
            }
            "main" | "article" => {
                self.flush();
                self.in_article = self.in_article.saturating_sub(1);
            }
            _ if BLOCKS.contains(&name) => {
                self.flush();
                if level_of(name).is_some() {
                    self.heading = None;
                }
            }
            _ => {}
        }
    }
}

/// The page nests its elements so deeply that the parser would take minutes (its time grows with the square of the
/// depth). No real page does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooDeep;

/// The deepest nesting that is read. No real page comes near it.
const MAX_DEPTH: usize = 3000;

/// Elements that do not nest: they have no end tag, or may leave it out (a list of `<li>` without `</li>` is flat).
const FLAT: [&str; 31] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr", "p", "li", "dt", "dd",
    "tr", "td", "th", "tbody", "thead", "tfoot", "option", "optgroup", "colgroup", "caption", "rp", "rt", "html",
];

/// The name of the tag that starts at `bytes[at]` (after `<` or `</`), and the position after its `>` (quotes in the
/// attributes are honoured).
fn tag_at(bytes: &[u8], at: usize) -> (&[u8], usize) {
    let mut end = at;
    while end < bytes.len() && !bytes[end].is_ascii_whitespace() && !matches!(bytes[end], b'/' | b'>') {
        end += 1;
    }
    let name = &bytes[at..end];
    let mut quote = 0u8;
    let mut after = end;
    while after < bytes.len() {
        let byte = bytes[after];
        after += 1;
        match (quote, byte) {
            (0, b'"' | b'\'') => quote = byte,
            (0, b'>') => break,
            (q, b) if q != 0 && q == b => quote = 0,
            _ => {}
        }
    }
    (name, after)
}

/// The page nests its elements more deeply than `MAX_DEPTH`. A quick scan of the tags, without building anything.
fn too_deep(html: &str) -> bool {
    let bytes = html.as_bytes();
    let is_flat = |name: &[u8]| FLAT.iter().any(|flat| flat.as_bytes().eq_ignore_ascii_case(name));
    let (mut at, mut depth) = (0usize, 0usize);
    while at < bytes.len() {
        if bytes[at] != b'<' {
            at += 1;
            continue;
        }
        match bytes.get(at + 1) {
            Some(b'!') => {
                let rest = &bytes[at..];
                let close: &[u8] = if rest.starts_with(b"<!--") { b"-->" } else { b">" };
                at += rest.windows(close.len()).position(|window| window == close).map_or(rest.len(), |found| found + close.len());
            }
            Some(b'/') => {
                let (name, after) = tag_at(bytes, at + 2);
                if !is_flat(name) {
                    depth = depth.saturating_sub(1);
                }
                at = after;
            }
            Some(next) if next.is_ascii_alphabetic() => {
                let (name, after) = tag_at(bytes, at + 1);
                at = after;
                if !is_flat(name) {
                    depth += 1;
                    if depth > MAX_DEPTH {
                        return true;
                    }
                }
                // The content of a script or a style is not markup: go on at its end tag.
                if name.eq_ignore_ascii_case(b"script") || name.eq_ignore_ascii_case(b"style") {
                    let end = [b"</".as_slice(), name].concat();
                    let rest = &bytes[at..];
                    at += rest.windows(end.len()).position(|window| window.eq_ignore_ascii_case(&end)).unwrap_or(rest.len());
                }
            }
            _ => at += 1,
        }
    }
    false
}

/// The text of a page, paragraphs separated by an empty line.
#[cfg(test)]
pub fn read(html: &str) -> Result<String, TooDeep> {
    Ok(paragraphs(html)?.into_iter().map(|(text, _)| text).collect::<Vec<_>>().join("\n\n"))
}

/// The title in the head of a page. Only the start of the file is read for it.
pub fn title(html: &str) -> Option<String> {
    let mut end = html.len().min(64 * 1024);
    while !html.is_char_boundary(end) {
        end -= 1;
    }
    let end = html[..end].to_ascii_lowercase().find("</title")?;
    let head = Html::parse_document(&html[..end]);
    let title = head.tree.nodes().find(|node| matches!(node.value(), Node::Element(element) if element.name() == "title"))?;
    let text: String = title.children().filter_map(|child| child.value().as_text().map(|text| text.to_string())).collect();
    Some(text).filter(|text| !text.trim().is_empty())
}

/// The paragraphs of a page, each with its level when it is a heading.
pub fn paragraphs(html: &str) -> Result<Vec<(String, Option<usize>)>, TooDeep> {
    if too_deep(html) {
        return Err(TooDeep);
    }
    let document = Html::parse_document(html);
    // The root: the first `<main>` (or an element with `role="main"`), else the `<body>`, else the whole document.
    let mut root = document.tree.root();
    let mut found_main = false;
    let mut body = None;
    for node in document.tree.nodes() {
        if let Node::Element(element) = node.value() {
            if element.name() == "main" || element.attr("role").is_some_and(|role| role.eq_ignore_ascii_case("main")) {
                root = node;
                found_main = true;
                break;
            }
            if element.name() == "body" && body.is_none() {
                body = Some(node);
            }
        }
    }
    if !found_main {
        if let Some(body) = body {
            root = body;
        }
    }
    let mut reader = Reader::default();
    // A walk without recursion (a page can be nested deeply): into the first child, then the next sibling, then back
    // up. A skipped element is not entered.
    let mut node = root;
    let mut entering = true;
    loop {
        if entering {
            let descend = match node.value() {
                Node::Element(element) => reader.open(element.name(), element),
                Node::Text(text) => {
                    reader.text(text);
                    true
                }
                _ => true,
            };
            if descend {
                if let Some(child) = node.first_child() {
                    node = child;
                    continue;
                }
            }
            // A skipped element is left without being closed: it was not opened for its content.
            if descend {
                if let Node::Element(element) = node.value() {
                    reader.close(element.name());
                }
            }
        } else if let Node::Element(element) = node.value() {
            reader.close(element.name());
        }
        // Leave `node`: the next sibling, or the parent (unless `node` is the root).
        if node.id() == root.id() {
            break;
        }
        if let Some(next) = node.next_sibling() {
            node = next;
            entering = true;
        } else if let Some(parent) = node.parent() {
            node = parent;
            entering = false;
        } else {
            break;
        }
    }
    reader.finish_cell();
    reader.flush();
    Ok(reader.blocks)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text is joined as a browser shows it: inline tags add no space, a space of the source stays one space, and the
    /// entities are text.
    #[test]
    fn inline_text_is_joined_as_a_browser_shows_it_and_entities_are_text() {
        let page = "<body><p>a<b>b</b> c &amp; d&nbsp;e &eacute;&#8212;<i> f</i>\n  g</p><p>   </p><p>Một<span> hai</span></p></body>";
        assert_eq!(read(page).unwrap(), "ab c & d e é— f g\n\nMột hai");
    }

    /// A role names what a tag does not: a menu by `role`, the main part by `role`.
    #[test]
    fn a_role_can_mark_the_menu_and_the_main_part() {
        let page = "<body><div role=\"navigation\">Menu</div><div>Ngoài</div><div role=\"main\"><p>Chính</p><div role=\"search\">Tìm</div></div></body>";
        assert_eq!(read(page).unwrap(), "Chính");
        let without = "<body><div role=\"navigation\">Menu</div><div>Ngoài</div></body>";
        assert_eq!(read(without).unwrap(), "Ngoài");
    }

    /// A table inside a table cell is part of that cell; a header and a footer inside an article belong to the text.
    #[test]
    fn a_nested_table_stays_in_its_cell_and_a_header_in_an_article_is_text() {
        let page = "<body><header>Site</header><article><header><h1>Tựa</h1></header>\
            <table><tr><td>A<table><tr><td>x</td><td>y</td></tr></table></td><td>B</td></tr></table>\
            <footer>Thẻ: cà phê</footer></article></body>";
        assert_eq!(read(page).unwrap(), "Tựa\n\nA x | y | B\n\nThẻ: cà phê");
    }

    /// A page nested a few thousand levels deep is read (the walk has no recursion, so the stack is not used up); one
    /// nested twenty thousand levels deep, which the parser would take many seconds for, is refused at once.
    #[test]
    fn a_deeply_nested_page_is_read_and_an_absurd_one_is_refused_at_once() {
        let page = format!("<body>{}Sâu nhất{}</body>", "<div>".repeat(2500), "</div>".repeat(2500));
        assert_eq!(read(&page).unwrap(), "Sâu nhất");
        let absurd = format!("<body>{}Sâu nhất{}</body>", "<div>".repeat(20_000), "</div>".repeat(20_000));
        let started = std::time::Instant::now();
        assert_eq!(read(&absurd), Err(TooDeep));
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "{:?}", started.elapsed());
        // Elements whose end tag may be left out do not nest: a long list of items without `</li>` is fine.
        let list = format!("<body><ul>{}</ul></body>", "<li>mục ".repeat(10_000));
        assert!(read(&list).unwrap().starts_with("mục"));
    }

    /// A page that is not HTML at all still gives its text; one with nothing readable gives an empty text.
    #[test]
    fn plain_text_and_an_empty_page_are_handled() {
        assert_eq!(read("Chỉ là chữ.").unwrap(), "Chỉ là chữ.");
        assert_eq!(read("<html><head><title>x</title></head><body><script>a()</script></body></html>").unwrap(), "");
    }
}
