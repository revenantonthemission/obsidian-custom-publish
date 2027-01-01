//! Notations of Obsidian that the site does not draw the way Obsidian does,
//! counted.
//!
//! The syntax contract (`site/scripts/syntax/contract.mjs`,
//! `docs/authoring/obsidian-syntax.md`) marks such a notation as a gap: what
//! Obsidian shows is known, and the site shows something else. Which gap is
//! worth closing first depends on what the notes really use, and the notes
//! are read on one machine only. So every run counts, for each gap it can
//! recognise, in how many notes and in how many places the notation stands
//! (`Census`). `main` prints the counts and writes them into the run report
//! (`output::write_run_report`).
//!
//! A count is not a warning. Nothing is wrong with a note that uses a tag;
//! the site is what falls short. So nothing here goes through `warnings`,
//! no line names a note, and the counts do not reach the publish record.
//!
//! The counts carry no note name, path or text: a row of the contract, a
//! fixed name, two numbers.
//!
//! What is counted is what is published. Hidden text is gone before the
//! count (`scanner::read_note`), and code is no notation but an example of
//! one. The one exception is a Mermaid diagram, which is a code block and
//! is what its row is about.
//!
//! Each gap is recognised by the shape Obsidian's help gives it (read
//! 2026-12-26 and 2027-01-01, not tried in the app). The recognition is a
//! count for ordering work, not a parser: where a rule of Obsidian is not
//! known, the comment at the rule says which way it was settled.
//!
//! Two gaps of the contract are not counted here. An embed of a note with
//! several lines inside a table cell (e45) is a warning of the run already
//! (`warnings::Kind::Embed`). An amount of money in the caption of a figure
//! (n29) cannot be told from math by its shape.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::LazyLock;

use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag};
use regex::Regex;
use serde::Serialize;

use crate::code::{fence_tabs_as_spaces, parser_options};
use crate::syntax::{MARKDOWN_IMAGE_RE, wikilinks};

/// A notation the site draws differently. In the order of the rows of the
/// contract, which is the order the counts are printed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Gap {
    AttachmentLink,
    ObsidianAddress,
    SoundEmbed,
    VideoEmbed,
    PdfEmbed,
    PdfEmbedPlace,
    YoutubeEmbed,
    TweetEmbed,
    InvertedImage,
    UnknownCallout,
    EquationLabel,
    DiagramNoteLink,
    SyntaxInHtml,
    Tag,
    NestedTag,
    DefinitionList,
    Abbreviation,
}

impl Gap {
    /// Every gap that is counted, in the order of their rows.
    pub const ALL: [Gap; 17] = [
        Gap::AttachmentLink,
        Gap::ObsidianAddress,
        Gap::SoundEmbed,
        Gap::VideoEmbed,
        Gap::PdfEmbed,
        Gap::PdfEmbedPlace,
        Gap::YoutubeEmbed,
        Gap::TweetEmbed,
        Gap::InvertedImage,
        Gap::UnknownCallout,
        Gap::EquationLabel,
        Gap::DiagramNoteLink,
        Gap::SyntaxInHtml,
        Gap::Tag,
        Gap::NestedTag,
        Gap::DefinitionList,
        Gap::Abbreviation,
    ];

    /// The row of the syntax contract the gap is. The judge of the contract
    /// holds the two lists together (`site/tests/unit/syntax-contract.test.ts`):
    /// a row named here must be a gap there.
    pub const fn row(self) -> &'static str {
        match self {
            Gap::AttachmentLink => "d18",
            Gap::ObsidianAddress => "d23",
            Gap::SoundEmbed => "e10",
            Gap::VideoEmbed => "e11",
            Gap::PdfEmbed => "e12",
            Gap::PdfEmbedPlace => "e13",
            Gap::YoutubeEmbed => "e19",
            Gap::TweetEmbed => "e20",
            Gap::InvertedImage => "e34",
            Gap::UnknownCallout => "g17",
            Gap::EquationLabel => "n04",
            Gap::DiagramNoteLink => "o02",
            Gap::SyntaxInHtml => "p07",
            Gap::Tag => "r01",
            Gap::NestedTag => "r02",
            Gap::DefinitionList => "t01",
            Gap::Abbreviation => "t02",
        }
    }

    /// How a line of the run names the gap.
    pub const fn name(self) -> &'static str {
        match self {
            Gap::AttachmentLink => "link to an attachment ([[file.pdf]])",
            Gap::ObsidianAddress => "obsidian:// address",
            Gap::SoundEmbed => "sound embed (![[file.mp3]])",
            Gap::VideoEmbed => "video embed (![[file.mp4]])",
            Gap::PdfEmbed => "PDF embed (![[file.pdf]])",
            Gap::PdfEmbedPlace => "PDF embed with a page or a height (![[file.pdf#page=3]])",
            Gap::YoutubeEmbed => "YouTube embed (![](address))",
            Gap::TweetEmbed => "tweet embed (![](address))",
            Gap::InvertedImage => "image inverted in dark mode (![[image.png#invert]])",
            Gap::UnknownCallout => "callout of an unknown type (> [!type])",
            Gap::EquationLabel => "equation label or reference (\\label, \\eqref, \\ref)",
            Gap::DiagramNoteLink => "Mermaid node linked to a note (internal-link)",
            Gap::SyntaxInHtml => "wikilink, highlight or embed inside an HTML block",
            Gap::Tag => "tag in the text (#tag)",
            Gap::NestedTag => "nested tag in the text (#tag/child)",
            Gap::DefinitionList => "definition list the site adds (term, then `: meaning`)",
            Gap::Abbreviation => "abbreviation the site adds (*[word]: meaning)",
        }
    }
}

/// One gap in one note, and in how many places it stands there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub gap: Gap,
    pub places: usize,
}

/// In how many notes a gap stands, and in how many places in all.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Count {
    pub notes: usize,
    pub places: usize,
}

/// The counts of one run.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Census {
    counts: BTreeMap<Gap, Count>,
}

impl Census {
    /// Add what one note holds (`find`).
    pub fn add(&mut self, found: &[Found]) {
        for found in found.iter().filter(|found| found.places > 0) {
            let count = self.counts.entry(found.gap).or_default();
            count.notes += 1;
            count.places += found.places;
        }
    }

    /// The count of every gap by its row. A gap that no note uses is listed
    /// with 0, so a reader can tell "none" from "not counted".
    pub fn by_row(&self) -> BTreeMap<&'static str, Count> {
        Gap::ALL
            .iter()
            .map(|gap| (gap.row(), self.of(*gap)))
            .collect()
    }

    /// The count of one gap.
    pub fn of(&self, gap: Gap) -> Count {
        self.counts.get(&gap).copied().unwrap_or_default()
    }

    /// The lines the run prints: one that says how many of the counted
    /// notations are in use, then one for each that is.
    pub fn lines(&self) -> Vec<String> {
        let used: Vec<Gap> = Gap::ALL
            .into_iter()
            .filter(|gap| self.of(*gap).places > 0)
            .collect();
        let mut lines = vec![format!(
            "Obsidian syntax the site draws differently: {} of {} counted notations in use",
            used.len(),
            Gap::ALL.len()
        )];
        for gap in used {
            let Count { notes, places } = self.of(gap);
            lines.push(format!(
                "  {} {}: {}, {}",
                gap.row(),
                gap.name(),
                counted(notes, "note"),
                counted(places, "place"),
            ));
        }
        lines
    }
}

fn counted(count: usize, what: &str) -> String {
    match count {
        1 => format!("1 {what}"),
        n => format!("{n} {what}s"),
    }
}

/// What a file is that is neither a note nor something that stops the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Media {
    Image,
    Sound,
    Video,
    Pdf,
}

impl Media {
    /// The kind of file `name` names, by the formats Obsidian opens (its
    /// help, "Accepted file formats"). `webm` is in its list of sound and in
    /// its list of video; it is counted as video.
    fn of(name: &str) -> Option<Media> {
        let file = name.rsplit('/').next().unwrap_or(name);
        let (stem, extension) = file.rsplit_once('.')?;
        if stem.trim().is_empty() {
            return None;
        }
        match extension.trim().to_ascii_lowercase().as_str() {
            "avif" | "bmp" | "gif" | "jpeg" | "jpg" | "png" | "svg" | "webp" => Some(Media::Image),
            "flac" | "m4a" | "mp3" | "ogg" | "wav" | "3gp" => Some(Media::Sound),
            "mkv" | "mov" | "mp4" | "ogv" | "webm" => Some(Media::Video),
            "pdf" => Some(Media::Pdf),
            _ => None,
        }
    }
}

/// The types of callout Obsidian knows, with their other names (its help,
/// "Callouts"). Any other type is drawn as a note there.
const CALLOUT_TYPES: [&str; 27] = [
    "note",
    "abstract",
    "summary",
    "tldr",
    "info",
    "todo",
    "tip",
    "hint",
    "important",
    "success",
    "check",
    "done",
    "question",
    "help",
    "faq",
    "warning",
    "caution",
    "attention",
    "failure",
    "fail",
    "missing",
    "danger",
    "error",
    "bug",
    "example",
    "quote",
    "cite",
];

/// The line that opens a callout: quote marks, then `[!type]`.
static CALLOUT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^[ \t]*(?:>[ \t]*)+\[!([^\]\n]*)\]").unwrap());

/// A tag: `#` at the start of a line or behind white space, then letters,
/// digits, `_`, `-` and `/`. Obsidian's help names those characters; a tag
/// of emoji is not recognised here. Whether Obsidian takes a tag right
/// behind an opening bracket was not checked; here it is none.
static TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)(?:^|[ \t])#([\p{L}\p{N}_/-]+)").unwrap());

/// `\label{`, `\eqref{` and `\ref{`.
static EQUATION_LABEL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\(?:label|eqref|ref)[ \t]*\{").unwrap());

/// Highlighted words on one line.
static HIGHLIGHT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"==[^=\n]+==").unwrap());

/// A line of a definition list as the site's renderer reads it: a colon at
/// the start of the line, white space, the meaning.
static DEFINITION_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ {0,3}:[ \t]+\S").unwrap());

/// The line that gives an abbreviation its meaning.
static ABBREVIATION_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\*\[[^\]\n]+\]:").unwrap());

/// A YouTube address that Obsidian embeds.
static YOUTUBE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^https?://(?:(?:www\.|m\.)?youtube\.com/|youtu\.be/)").unwrap()
});

/// The address of a tweet.
static TWEET_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^https?://(?:www\.|mobile\.)?(?:twitter|x)\.com/[^/\s]+/status/").unwrap()
});

/// The gaps in `body`, a note body without its frontmatter and with its
/// hidden text removed. Each gap that stands in the note is given once, with
/// the number of its places, in the order of `Gap`.
pub fn find(body: &str) -> Vec<Found> {
    let mut places: BTreeMap<Gap, usize> = BTreeMap::new();
    let mut add = |gap: Gap, count: usize| {
        if count > 0 {
            *places.entry(gap).or_default() += count;
        }
    };

    let mut code: Vec<Range<usize>> = Vec::new();
    let mut html_blocks: Vec<Range<usize>> = Vec::new();
    let mut tags: Vec<Range<usize>> = Vec::new();

    // Same length as `body`: every range below is a range of `body`.
    let parsed = fence_tabs_as_spaces(body);
    for (event, range) in Parser::new_ext(&parsed, parser_options()).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                if let CodeBlockKind::Fenced(info) = &kind
                    && info.split_whitespace().next() == Some("mermaid")
                    && let Some(diagram) = body.get(range.clone())
                {
                    add(
                        Gap::DiagramNoteLink,
                        diagram.matches("internal-link").count(),
                    );
                }
                code.push(range);
            }
            Event::Code(_) => code.push(range),
            Event::Start(Tag::HtmlBlock) => html_blocks.push(range),
            Event::InlineHtml(_) => tags.push(range),
            _ => {}
        }
    }

    // What an HTML block holds is not Markdown to Obsidian. The passes of
    // the preprocessor change it all the same.
    for block in &html_blocks {
        if let Some(html) = body.get(block.clone()) {
            add(
                Gap::SyntaxInHtml,
                wikilinks(html).count() + HIGHLIGHT_RE.find_iter(html).count(),
            );
        }
    }

    // The note without its code, and without its code and its HTML.
    let prose = without(body, code.clone());
    let text = without(
        body,
        code.into_iter().chain(html_blocks).chain(tags).collect(),
    );

    for caps in wikilinks(&text) {
        let Some(whole) = caps.get(0) else { continue };
        let Some(media) = caps.get(1).and_then(|name| Media::of(name.as_str())) else {
            continue;
        };
        let part = caps.get(2).map_or("", |part| part.as_str());
        let embedded = text[..whole.start()].ends_with('!');
        match (embedded, media) {
            (false, _) => add(Gap::AttachmentLink, 1),
            (true, Media::Sound) => add(Gap::SoundEmbed, 1),
            (true, Media::Video) => add(Gap::VideoEmbed, 1),
            (true, Media::Pdf) if part.contains("page=") || part.contains("height=") => {
                add(Gap::PdfEmbedPlace, 1);
            }
            (true, Media::Pdf) => add(Gap::PdfEmbed, 1),
            (true, Media::Image) if part.split('&').any(|word| word.trim() == "invert") => {
                add(Gap::InvertedImage, 1);
            }
            (true, Media::Image) => {}
        }
    }

    for caps in MARKDOWN_IMAGE_RE.captures_iter(&text) {
        let address = caps.get(2).map_or("", |address| address.as_str());
        if YOUTUBE_RE.is_match(address) {
            add(Gap::YoutubeEmbed, 1);
        } else if TWEET_RE.is_match(address) {
            add(Gap::TweetEmbed, 1);
        }
    }

    // An address in the attribute of a tag is published too.
    add(Gap::ObsidianAddress, prose.matches("obsidian://").count());
    add(
        Gap::EquationLabel,
        EQUATION_LABEL_RE.find_iter(&prose).count(),
    );

    for caps in CALLOUT_RE.captures_iter(&text) {
        let written = caps.get(1).map_or("", |written| written.as_str());
        // Obsidian reads the type without regard to case. A bar starts
        // what a theme may read (`[!note|wide]`).
        let kind = written
            .split('|')
            .next()
            .unwrap_or("")
            .trim()
            .to_lowercase();
        if !kind.is_empty() && !CALLOUT_TYPES.contains(&kind.as_str()) {
            add(Gap::UnknownCallout, 1);
        }
    }

    for caps in TAG_RE.captures_iter(&text) {
        let tag = caps.get(1).map_or("", |tag| tag.as_str());
        // A tag holds at least one character that is no digit: `#1` is a
        // number.
        if tag.chars().all(char::is_numeric) {
            continue;
        }
        if tag.contains('/') {
            add(Gap::NestedTag, 1);
        } else {
            add(Gap::Tag, 1);
        }
    }

    // A meaning belongs to the term above it, with at most one blank line
    // between the two. A line that starts with a colon and has nothing
    // above it is a line of text.
    let lines: Vec<&str> = text.lines().collect();
    let written = |at: usize| !lines[at].trim().is_empty();
    for at in 0..lines.len() {
        if !DEFINITION_RE.is_match(lines[at]) {
            continue;
        }
        if (at >= 1 && written(at - 1)) || (at >= 2 && written(at - 2)) {
            add(Gap::DefinitionList, 1);
        }
    }

    add(Gap::Abbreviation, ABBREVIATION_RE.find_iter(&text).count());

    places
        .into_iter()
        .map(|(gap, places)| Found { gap, places })
        .collect()
}

/// What stands where a piece of the note was taken out: a character that
/// is no letter, no white space and no punctuation of Markdown, so the text
/// on its two sides neither joins into something new nor comes to stand at
/// the start of a line.
const TAKEN_OUT: char = '\u{FFFC}';

/// `body` without the ranges in `out`. Each character of a range gives way
/// to `TAKEN_OUT`; a line break stays, so every line keeps its number.
fn without(body: &str, mut out: Vec<Range<usize>>) -> String {
    out.sort_by_key(|range| range.start);
    let mut text = String::with_capacity(body.len());
    let mut at = 0;
    for range in out {
        // A range inside the one before it is gone already.
        if range.start < at {
            continue;
        }
        let (Some(kept), Some(taken)) = (body.get(at..range.start), body.get(range.clone())) else {
            continue;
        };
        text.push_str(kept);
        text.extend(
            taken
                .chars()
                .map(|c| if c == '\n' { '\n' } else { TAKEN_OUT }),
        );
        at = range.end;
    }
    text.push_str(body.get(at..).unwrap_or(""));
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The places of `gap` in `body`.
    fn places(body: &str, gap: Gap) -> usize {
        find(body)
            .into_iter()
            .find(|found| found.gap == gap)
            .map_or(0, |found| found.places)
    }

    /// The gaps `body` holds.
    fn gaps(body: &str) -> Vec<Gap> {
        find(body).into_iter().map(|found| found.gap).collect()
    }

    #[test]
    fn every_gap_has_a_row_of_its_own() {
        let rows: std::collections::BTreeSet<&str> = Gap::ALL.iter().map(|gap| gap.row()).collect();
        assert_eq!(rows.len(), Gap::ALL.len());
        for gap in Gap::ALL {
            let row = gap.row();
            assert!(
                row.len() == 3
                    && row.starts_with(|c: char| c.is_ascii_lowercase())
                    && row[1..].chars().all(|c| c.is_ascii_digit()),
                "{row} is not a row of the contract"
            );
            assert!(!gap.name().is_empty());
        }
    }

    #[test]
    fn the_gaps_are_listed_in_the_order_of_their_rows() {
        let mut sorted = Gap::ALL;
        sorted.sort_by_key(|gap| gap.row());
        assert_eq!(sorted, Gap::ALL);
        let mut by_value = Gap::ALL;
        by_value.sort();
        assert_eq!(by_value, Gap::ALL);
    }

    #[test]
    fn a_note_of_plain_markdown_holds_no_gap() {
        let body = "# 제목\n\n글 **굵게** [[노트]] ![[그림.png|300]] ==형광==\n\n\
                    > [!note] 제목\n> 내용\n\n- 목록 #1\n\n$$x^2$$\n\n| 가 | 나 |\n| - | - |\n| 1 | 2 |\n";
        assert_eq!(find(body), vec![]);
    }

    #[test]
    fn a_link_to_a_file_is_a_link_to_an_attachment() {
        assert_eq!(
            places("[[문서.pdf]] 와 [[소리.mp3|듣기]]", Gap::AttachmentLink),
            2
        );
        assert_eq!(places("[[폴더/그림.PNG]]", Gap::AttachmentLink), 1);
        // A note with a dot in its name is a note.
        assert_eq!(gaps("[[Node.js]] [[버전 1.2]]"), vec![]);
        // An embed is not a link.
        assert_eq!(places("![[문서.pdf]]", Gap::AttachmentLink), 0);
        // A link that a backslash turned into text is none.
        assert_eq!(gaps(r"\[[문서.pdf]]"), vec![]);
    }

    #[test]
    fn an_embed_is_counted_by_the_kind_of_its_file() {
        assert_eq!(gaps("![[소리.mp3]]"), vec![Gap::SoundEmbed]);
        assert_eq!(gaps("![[영상.mp4]]"), vec![Gap::VideoEmbed]);
        assert_eq!(gaps("![[영상.webm]]"), vec![Gap::VideoEmbed]);
        assert_eq!(gaps("![[문서.pdf]]"), vec![Gap::PdfEmbed]);
        assert_eq!(gaps("![[문서.pdf#page=3]]"), vec![Gap::PdfEmbedPlace]);
        assert_eq!(gaps("![[문서.pdf#height=400]]"), vec![Gap::PdfEmbedPlace]);
        assert_eq!(
            gaps("![[문서.pdf#page=3&height=400|글]]"),
            vec![Gap::PdfEmbedPlace]
        );
        // An image is drawn; only the one to invert is a gap.
        assert_eq!(gaps("![[그림.png]] ![[그림.png|300]]"), vec![]);
        assert_eq!(gaps("![[그림.png#invert]]"), vec![Gap::InvertedImage]);
        assert_eq!(gaps("![[그림.png#invert|300]]"), vec![Gap::InvertedImage]);
        // A note is no file.
        assert_eq!(gaps("![[노트]] ![[노트#제목]]"), vec![]);
    }

    #[test]
    fn an_image_of_a_video_site_is_an_embed_of_it() {
        assert_eq!(
            gaps("![](https://www.youtube.com/watch?v=abc)"),
            vec![Gap::YoutubeEmbed]
        );
        assert_eq!(
            gaps("![영상](https://youtu.be/abc)"),
            vec![Gap::YoutubeEmbed]
        );
        assert_eq!(
            gaps("![](https://twitter.com/obsdmd/status/1580548874246443010)"),
            vec![Gap::TweetEmbed]
        );
        assert_eq!(
            gaps("![](https://x.com/obsdmd/status/1580548874246443010)"),
            vec![Gap::TweetEmbed]
        );
        // A link to the same address is a link.
        assert_eq!(gaps("[영상](https://youtu.be/abc)"), vec![]);
        // An image of another site is an image.
        assert_eq!(gaps("![그림](https://example.com/a.png)"), vec![]);
        assert_eq!(gaps("![그림](https://x.com/obsdmd/photo.png)"), vec![]);
    }

    #[test]
    fn an_obsidian_address_is_counted_where_it_is_published() {
        assert_eq!(
            places(
                "[열기](obsidian://open?vault=v&file=f)",
                Gap::ObsidianAddress
            ),
            1
        );
        assert_eq!(
            places(
                "<a href=\"obsidian://open?vault=v\">열기</a>",
                Gap::ObsidianAddress
            ),
            1
        );
        assert_eq!(gaps("`obsidian://open`"), vec![]);
        assert_eq!(gaps("```\nobsidian://open\n```"), vec![]);
    }

    #[test]
    fn a_callout_of_a_type_obsidian_does_not_know_is_counted() {
        assert_eq!(
            gaps("> [!my-custom] 제목\n> 내용"),
            vec![Gap::UnknownCallout]
        );
        assert_eq!(gaps("> > [!둘째]\n> > 내용"), vec![Gap::UnknownCallout]);
        for known in CALLOUT_TYPES {
            assert_eq!(
                gaps(&format!("> [!{known}] 제목\n> 내용")),
                vec![],
                "{known}"
            );
        }
        // The case of the type does not matter, and a fold mark is no part
        // of it.
        assert_eq!(gaps("> [!NOTE]- 접힘\n> 내용"), vec![]);
        assert_eq!(gaps("> [!Tip|wide] 제목"), vec![]);
        // A quote is no callout.
        assert_eq!(gaps("> 인용 [!x]"), vec![]);
    }

    #[test]
    fn a_label_of_an_equation_is_counted() {
        assert_eq!(
            places(
                "$$\nE = mc^2 \\label{eq:e}\n$$\n\n식 $\\eqref{eq:e}$",
                Gap::EquationLabel
            ),
            2
        );
        assert_eq!(places("$\\ref {a}$", Gap::EquationLabel), 1);
        assert_eq!(gaps("`\\label{a}`"), vec![]);
        assert_eq!(gaps("$\\tag{1}$ \\reference"), vec![]);
    }

    #[test]
    fn a_mermaid_node_linked_to_a_note_is_counted() {
        let body = "```mermaid\ngraph TD\nA --> B\nclass A,B internal-link;\n```\n";
        assert_eq!(gaps(body), vec![Gap::DiagramNoteLink]);
        assert_eq!(gaps("```mermaid\ngraph TD\nA --> B\n```\n"), vec![]);
        // The same words in another code block are an example.
        assert_eq!(gaps("```\nclass A internal-link;\n```\n"), vec![]);
        assert_eq!(gaps("class A internal-link;"), vec![]);
    }

    #[test]
    fn markdown_inside_an_html_block_is_counted() {
        let body = "<div>\n[[노트]] 와 ==형광== 과 ![[그림.png]]\n</div>\n";
        assert_eq!(
            find(body),
            vec![Found {
                gap: Gap::SyntaxInHtml,
                places: 3
            }]
        );
        // After a blank line the block is over, and the words are Markdown.
        assert_eq!(gaps("<div>\n\n[[노트]] ==형광==\n\n</div>\n"), vec![]);
        // A tag inside a paragraph opens no block.
        assert_eq!(gaps("글 <span>[[노트]]</span> 글"), vec![]);
        // An HTML block without Markdown in it.
        assert_eq!(gaps("<div class=\"a\">\n글\n</div>\n"), vec![]);
    }

    #[test]
    fn what_stands_inside_an_html_block_is_counted_as_that_only() {
        // The file, the tag and the callout are not counted a second time.
        let body = "<div>\n![[소리.mp3]] #태그\n</div>\n";
        assert_eq!(
            find(body),
            vec![Found {
                gap: Gap::SyntaxInHtml,
                places: 1
            }]
        );
    }

    #[test]
    fn a_tag_is_counted_by_the_rules_of_obsidian() {
        assert_eq!(places("글 #태그 와 #tag_1 과 #a-b", Gap::Tag), 3);
        assert_eq!(places("#첫줄태그\n\n글", Gap::Tag), 1);
        assert_eq!(gaps("#상위/하위"), vec![Gap::NestedTag]);
        assert_eq!(
            find("#a #b/c #d/e/f"),
            vec![
                Found {
                    gap: Gap::Tag,
                    places: 1
                },
                Found {
                    gap: Gap::NestedTag,
                    places: 2
                },
            ]
        );
        // A number is no tag, a year with a letter is.
        assert_eq!(gaps("이슈 #123"), vec![]);
        assert_eq!(gaps("#2027년"), vec![Gap::Tag]);
    }

    #[test]
    fn what_only_looks_like_a_tag_is_not_counted() {
        for body in [
            "# 제목",
            "## 제목 둘",
            "글자#태그아님",
            "[[노트#제목]] 과 [[#제목]]",
            "[글](#자리) 와 [글](https://example.com/#자리)",
            "https://example.com/a#b",
            "`#코드`",
            "```\n#include <stdio.h>\n```",
            "<span style=\"color: #ff0000\">빨강</span>",
            "<div style=\"color: #ff0000\">\n빨강\n</div>\n",
            "C# 과 F#",
            "\\#태그아님",
            "# ",
            "#",
        ] {
            assert_eq!(gaps(body), vec![], "{body}");
        }
    }

    #[test]
    fn a_tag_right_behind_code_is_no_tag() {
        // The code is taken out; what stood behind it does not come to
        // stand at the start of a line or behind a space.
        assert_eq!(gaps("`코드`#태그아님"), vec![]);
        assert_eq!(gaps("`코드` #태그"), vec![Gap::Tag]);
    }

    #[test]
    fn a_meaning_under_its_term_is_a_definition_list() {
        assert_eq!(places("용어\n: 뜻", Gap::DefinitionList), 1);
        assert_eq!(places("용어\n\n: 뜻", Gap::DefinitionList), 1);
        assert_eq!(places("용어\n: 뜻 하나\n: 뜻 둘", Gap::DefinitionList), 2);
        // Nothing above it, or too far above it: a line of text.
        assert_eq!(gaps(": 뜻"), vec![]);
        assert_eq!(gaps("용어\n\n\n: 뜻"), vec![]);
        // A colon with nothing behind it, or with no space.
        assert_eq!(gaps("용어\n:\n"), vec![]);
        assert_eq!(gaps("용어\n:뜻"), vec![]);
        assert_eq!(gaps("```\n용어\n: 뜻\n```"), vec![]);
    }

    #[test]
    fn a_line_that_gives_an_abbreviation_its_meaning_is_counted() {
        assert_eq!(
            places(
                "HTML 은 언어\n\n*[HTML]: HyperText Markup Language",
                Gap::Abbreviation
            ),
            1
        );
        assert_eq!(gaps("*[강조]* 글"), vec![]);
        assert_eq!(gaps("글 *[HTML]: 줄 가운데"), vec![]);
        assert_eq!(gaps("`*[HTML]: x`"), vec![]);
    }

    #[test]
    fn code_is_an_example_and_not_a_notation() {
        let body = "```md\n[[문서.pdf]] ![[소리.mp3]] #태그 > [!x]\n용어\n: 뜻\n```\n\n\
                    `![[영상.mp4]]` 와 `#태그`\n\n    ![[문서.pdf]] 들여쓴 코드\n";
        assert_eq!(find(body), vec![]);
    }

    #[test]
    fn the_census_counts_notes_and_places() {
        let mut census = Census::default();
        census.add(&find("#a #b"));
        census.add(&find("#c ![[소리.mp3]]"));
        census.add(&find("글"));
        assert_eq!(
            census.of(Gap::Tag),
            Count {
                notes: 2,
                places: 3
            }
        );
        assert_eq!(
            census.of(Gap::SoundEmbed),
            Count {
                notes: 1,
                places: 1
            }
        );
        assert_eq!(census.of(Gap::PdfEmbed), Count::default());

        let by_row = census.by_row();
        assert_eq!(by_row.len(), Gap::ALL.len());
        assert_eq!(
            by_row["r01"],
            Count {
                notes: 2,
                places: 3
            }
        );
        assert_eq!(by_row["e12"], Count::default());
    }

    #[test]
    fn the_lines_name_rows_and_numbers_only() {
        let mut census = Census::default();
        assert_eq!(
            census.lines(),
            vec!["Obsidian syntax the site draws differently: 0 of 17 counted notations in use"]
        );

        census.add(&find("#비밀스러운태그 ![[비밀 녹음.mp3]]"));
        census.add(&find("#다른태그 #또다른태그"));
        let lines = census.lines();
        assert_eq!(
            lines,
            vec![
                "Obsidian syntax the site draws differently: 2 of 17 counted notations in use",
                "  e10 sound embed (![[file.mp3]]): 1 note, 1 place",
                "  r01 tag in the text (#tag): 2 notes, 3 places",
            ]
        );
        // Nothing of the notes themselves.
        for line in &lines {
            assert!(!line.contains("비밀") && !line.contains("다른"), "{line}");
        }
    }

    proptest! {
        /// Whatever the text, the count ends and gives each gap once.
        #[test]
        fn any_text_is_counted(body in "\\PC{0,200}") {
            let found = find(&body);
            let mut seen = std::collections::BTreeSet::new();
            for one in &found {
                prop_assert!(one.places > 0);
                prop_assert!(seen.insert(one.gap));
            }
        }

        /// The same for text made of the pieces the count looks at.
        #[test]
        fn any_mix_of_notations_is_counted(
            pieces in proptest::collection::vec(
                prop_oneof![
                    Just("[[a.pdf]]"), Just("![[b.mp3]]"), Just("#태그"), Just("`"), Just("```"),
                    Just("\n"), Just("<div>"), Just("</div>"), Just("> [!x]"), Just(": 뜻"),
                    Just("$"), Just("\\label{"), Just("=="), Just("한글"), Just(" "), Just("!"),
                    Just("\\"), Just("*[A]: b"), Just("obsidian://"), Just("```mermaid"),
                    Just("internal-link"), Just("\t"), Just("|"), Just("<!--"), Just("%%"),
                ],
                0..40,
            )
        ) {
            let body: String = pieces.concat();
            let found = find(&body);
            let mut census = Census::default();
            census.add(&found);
            prop_assert_eq!(census.by_row().len(), Gap::ALL.len());
            for line in census.lines() {
                prop_assert!(!line.contains("한글") && !line.contains("태그"));
            }
        }
    }
}
