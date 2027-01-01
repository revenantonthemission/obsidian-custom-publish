//! What stops a publishing run in the text of a note.
//!
//! The owner decided two things on 2026-12-26
//! (`docs/authoring/obsidian-syntax.md`, "소유자가 정한 것"):
//!
//! - a link to a note that is not there is an error of the publishing build.
//!   Until then such a link was published as its words alone, and nothing
//!   said so;
//! - what a static site cannot show the way Obsidian does (the results of a
//!   search, a base, a canvas) stops the build, until notes use one of them
//!   and the site learns to show what the build found.
//!
//! This module finds both in one note. The catalog raises what is found
//! with its other findings, before anything is stamped or written
//! (`catalog.rs`, `PUB010` and `PUB011`).
//!
//! ## A note that is not there
//!
//! "Not there" is what a run can tell: no published note has the name
//! (`VaultIndex::resolve_name`), and no note that waits in `Drafts` has it
//! (`VaultIndex::names_draft`). A run reads the posts folder and the pages
//! folder and nothing else, so a note in a dot folder or in another folder
//! of the vault is not there.
//!
//! ## A note that waits in `Drafts`
//!
//! A link to a draft does not stop the run (the owner, 2026-12-27: the real
//! vault held 99 such lines in 29 notes, the habit of linking to a note
//! before it is published). The site shows the link as its words, as it
//! always did, and the run warns: once for each way a note writes the link
//! (`DraftLink::warning`, counted as `draft-link`). When the draft is
//! published the link leads to it without a change to the note.
//!
//! A draft is known by its name alone. The run lists the directory entries
//! of `Drafts` and opens no file there (`walker::draft_notes`).
//!
//! An embed of a draft stops the run, as an embed of a note that was never
//! written does: an embed stands for the text of the note, and that text is
//! not published.
//!
//! What is read is what the transform would turn into a link or an embed:
//! the body with its hidden text and its code taken out
//! (`transform::masked_body`), line by line outside fences.
//!
//! - `[[Name]]`, with or without a heading, a block or other words to show.
//! - `![[Name]]`, with or without a heading or a block.
//! - `[words](Name.md)`. A destination without `.md` is not read: it names a
//!   note only when a note has that name, and otherwise it may be an address
//!   of the site that this run cannot judge.
//!
//! A name that ends like a file Obsidian opens without it being a note
//! (`File::of`) is the name of a file, not of a note. An image that is not
//! there is a warning of the writer, as before.
//!
//! A heading or a block that an existing note does not have stays a
//! warning: the link still leads to the note. A link in the frontmatter is
//! not read: the page does not show it.
//!
//! ## What the site cannot show
//!
//! - A code block with the language `query`: Obsidian shows the results of
//!   the search there.
//! - A code block with the language `base`: Obsidian shows the base there.
//! - `![[Name.canvas]]` and `![[Name.base]]`: Obsidian shows the canvas or
//!   the base there.
//!
//! The language is the first word after the fence, read without regard to
//! the case of ASCII letters. Whether Obsidian tells `Query` from `query`
//! was not checked; a block that might show results stops the run rather
//! than be published as its text. A link to such a file, `[[Name.canvas]]`,
//! is a link to a file like any other and is not read here.

use std::path::Path;

use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag};

use crate::code::{fence_tabs_as_spaces, parser_options};
use crate::links::{Local, inline_links, local};
use crate::syntax::{IMAGE_EMBED_RE, wikilinks};
use crate::transform::{lines_outside_fences, masked_body, note_embeds, visible_body};
use crate::types::VaultIndex;

/// A reason to stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// `[[Name]]` or `[words](Name.md)`, and neither a published note nor a
    /// draft has the name.
    MissingLink,
    /// `![[Name]]`, and no published note has the name. A draft may have it:
    /// its text is not published, so there is nothing to bring.
    MissingEmbed,
    /// A code block with the language `query`.
    QueryBlock,
    /// A code block with the language `base`.
    BaseBlock,
    /// `![[Name.canvas]]`.
    CanvasEmbed,
    /// `![[Name.base]]`.
    BaseEmbed,
}

/// One reason in one note: how it is written there, and in how many places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub stop: Stop,
    /// The link or the embed as the note writes it. Empty for a code block,
    /// which the language names.
    pub written: String,
    pub places: usize,
}

impl Found {
    /// What a diagnostic says after the path of the note.
    pub fn detail(&self) -> String {
        let places = match self.places {
            1 => String::new(),
            n => format!(" (in {n} places)"),
        };
        let written = &self.written;
        match self.stop {
            Stop::MissingLink => format!("link names no published note{places}: {written}"),
            Stop::MissingEmbed => format!("embed names no published note{places}: {written}"),
            Stop::QueryBlock => {
                format!("search query block (```query), which the site cannot show{places}")
            }
            Stop::BaseBlock => {
                format!("Bases block (```base), which the site cannot show{places}")
            }
            Stop::CanvasEmbed => {
                format!("embed of a canvas, which the site cannot show{places}: {written}")
            }
            Stop::BaseEmbed => {
                format!("embed of a base, which the site cannot show{places}: {written}")
            }
        }
    }
}

/// A link to a note that waits in `Drafts`: how the note writes it, and in
/// how many places. It does not stop the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftLink {
    pub written: String,
    pub places: usize,
}

impl DraftLink {
    /// The exact warning line for the note at `path`.
    pub fn warning(&self, path: &Path) -> String {
        let places = match self.places {
            1 => "1 place".to_string(),
            n => format!("{n} places"),
        };
        format!(
            "warning: {}: link to a draft: {} in {places}; the site shows it as its words",
            path.display(),
            self.written,
        )
    }
}

/// What `read` finds in the text of one note.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Text {
    /// What stops the run, each once, in the order first seen.
    pub stops: Vec<Found>,
    /// The links to drafts, each once, in the order first seen.
    pub draft_links: Vec<DraftLink>,
}

impl Text {
    fn draft_link(&mut self, written: String) {
        match self
            .draft_links
            .iter_mut()
            .find(|link| link.written == written)
        {
            Some(link) => link.places += 1,
            None => self.draft_links.push(DraftLink { written, places: 1 }),
        }
    }
}

/// The findings of one note, each once, in the order they were first seen.
#[derive(Default)]
struct Findings(Vec<Found>);

impl Findings {
    fn add(&mut self, stop: Stop, written: String) {
        match self
            .0
            .iter_mut()
            .find(|found| found.stop == stop && found.written == written)
        {
            Some(found) => found.places += 1,
            None => self.0.push(Found {
                stop,
                written,
                places: 1,
            }),
        }
    }
}

/// A file that a link or an embed names and that is not a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum File {
    Canvas,
    Base,
    /// An image, a sound, a video or a PDF.
    Other,
}

impl File {
    /// The kind of file that `name` names, or `None` when it names a note.
    ///
    /// A name is the name of a file when it ends with an extension of the
    /// formats Obsidian opens other than Markdown (its help, "Accepted file
    /// formats", read 2026-12-26). Every other name is the name of a note,
    /// a dot in it or not: `Node.js` and `버전 1.2` are notes. With
    /// Obsidian's setting "Detect all file extensions" a vault can link to a
    /// file of another format; such a link reads here as a link to a note.
    pub(crate) fn of(name: &str) -> Option<File> {
        let file = name.rsplit('/').next().unwrap_or(name);
        let (stem, extension) = file.rsplit_once('.')?;
        if stem.trim().is_empty() {
            return None;
        }
        match extension.trim().to_ascii_lowercase().as_str() {
            "canvas" => Some(File::Canvas),
            "base" => Some(File::Base),
            // Images, then sound, then video, then PDF.
            "avif" | "bmp" | "gif" | "jpeg" | "jpg" | "png" | "svg" | "webp" => Some(File::Other),
            "flac" | "m4a" | "mp3" | "ogg" | "wav" | "webm" | "3gp" => Some(File::Other),
            "mkv" | "mov" | "mp4" | "ogv" => Some(File::Other),
            "pdf" => Some(File::Other),
            _ => None,
        }
    }
}

/// The name in front of a bar. An embed may carry a bar and a value after
/// its name, as an image carries its size, and in a table the bar is written
/// with a backslash.
fn before_bar(name: &str) -> &str {
    let name = name.split('|').next().unwrap_or(name);
    name.strip_suffix('\\').unwrap_or(name).trim()
}

/// What stops a run in the note whose text is `raw`. See `read`.
pub fn find(index: &VaultIndex, raw: &str) -> Vec<Found> {
    read(index, raw).stops
}

/// What stops a run in the note whose text is `raw`, and the links to
/// drafts that it holds. `raw` is frontmatter and body, as the scan keeps
/// it (`PostMeta::raw_content`). `index` holds every note of the run and
/// the names of the drafts.
pub fn read(index: &VaultIndex, raw: &str) -> Text {
    let mut findings = Findings::default();
    let mut text = Text::default();
    let missing = |name: &str| index.resolve_name(name).is_none();

    let (mask, body) = masked_body(raw);
    for line in lines_outside_fences(&body) {
        if !line.contains("[[") {
            continue;
        }
        // The transform takes image embeds first: the pattern for an embed
        // of a note matches them too.
        let line = IMAGE_EMBED_RE.replace_all(line, " ");
        // What is left of the line once its embeds are read. The transform
        // writes text in their place before it looks for links.
        let mut rest = String::with_capacity(line.len());
        let mut at = 0;
        for embed in note_embeds(&line) {
            rest.push_str(&line[at..embed.range.start]);
            rest.push(' ');
            at = embed.range.end;
            // Without a name the embed brings a part of the note itself.
            let Some(name) = embed.name else { continue };
            let name = mask.restore(name);
            let name = before_bar(&name);
            let written = || mask.restore(&line[embed.range.clone()]);
            match File::of(name) {
                Some(File::Canvas) => findings.add(Stop::CanvasEmbed, written()),
                Some(File::Base) => findings.add(Stop::BaseEmbed, written()),
                Some(File::Other) => {}
                None if missing(name) => findings.add(Stop::MissingEmbed, written()),
                None => {}
            }
        }
        rest.push_str(&line[at..]);

        // A link that a backslash turned into text names no note.
        for caps in wikilinks(&rest) {
            let name = mask.restore(caps[1].trim());
            // No name: a place in the note itself, or no link at all.
            if name.is_empty() || File::of(&name).is_some() {
                continue;
            }
            if missing(&name) {
                let written = mask.restore(&caps[0]);
                if index.names_draft(&name) {
                    text.draft_link(written);
                } else {
                    findings.add(Stop::MissingLink, written);
                }
            }
        }
    }

    for link in inline_links(&body) {
        let destination = mask.restore(&link.dest);
        if let Some(Local::File { path, .. }) = local(&destination)
            && path.to_lowercase().ends_with(".md")
            && missing(&path)
        {
            let written = format!("[…]({destination})");
            if index.names_draft(&path) {
                text.draft_link(written);
            } else {
                findings.add(Stop::MissingLink, written);
            }
        }
    }

    // Code blocks are read from the body with its code in place.
    let body = visible_body(raw);
    let parsed = fence_tabs_as_spaces(&body);
    for event in Parser::new_ext(&parsed, parser_options()) {
        let Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) = event else {
            continue;
        };
        let language = info.split_whitespace().next().map(str::to_ascii_lowercase);
        match language.as_deref() {
            Some("query") => findings.add(Stop::QueryBlock, String::new()),
            Some("base") => findings.add(Stop::BaseBlock, String::new()),
            _ => {}
        }
    }

    text.stops = findings.0;
    text
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use super::*;
    use crate::types::{DraftNote, NoteSource, PostMeta};

    /// An index that holds the notes `Target Note` (in `Sub/`) and `Node.js`,
    /// and the draft `Waiting`.
    fn index() -> VaultIndex {
        let note = |title: &str, path: &str| PostMeta {
            slug: title.to_lowercase().replace(' ', "-"),
            title: title.to_string(),
            file_path: PathBuf::from(path),
            tags: Vec::new(),
            created: None,
            published: None,
            updated: None,
            is_hub: false,
            hub_parent: None,
            description: None,
            visibility: None,
            source: NoteSource::Notes,
            source_root: PathBuf::from("/vault/Notes"),
            raw_content: String::new(),
        };
        let posts = vec![
            note("Target Note", "/vault/Notes/Sub/Target Note.md"),
            note("Node.js", "/vault/Notes/Node.js.md"),
        ];
        let name_map = posts
            .iter()
            .enumerate()
            .map(|(i, post)| (post.title.clone(), i))
            .collect();
        VaultIndex {
            posts,
            slug_map: HashMap::new(),
            name_map,
            heading_map: HashMap::new(),
            block_map: HashMap::new(),
            drafts: vec![DraftNote {
                name: "Waiting".to_string(),
                file_path: PathBuf::from("/vault/Notes/Drafts/Waiting.md"),
            }],
        }
    }

    /// `(written, places)` of the links to drafts in `body`.
    fn draft_links(body: &str) -> Vec<(String, usize)> {
        read(&index(), body)
            .draft_links
            .into_iter()
            .map(|link| (link.written, link.places))
            .collect()
    }

    /// `(stop, written, places)` of everything found in `body`.
    fn found(body: &str) -> Vec<(Stop, String, usize)> {
        find(&index(), body)
            .into_iter()
            .map(|found| (found.stop, found.written, found.places))
            .collect()
    }

    fn link(written: &str) -> (Stop, String, usize) {
        (Stop::MissingLink, written.to_string(), 1)
    }

    fn embed(written: &str) -> (Stop, String, usize) {
        (Stop::MissingEmbed, written.to_string(), 1)
    }

    #[test]
    fn links_and_embeds_of_published_notes_stop_nothing() {
        let body = "\
[[Target Note]] [[target note]] [[Target Note.md]] [[Sub/Target Note]]
[[Target Note#제목]] [[Target Note#^block]] [[Target Note|이름]] [[Node.js]]
![[Target Note]] ![[Target Note#제목]] ![[Target Note#^block]]
[글](Target%20Note.md) [글](<Target Note.md>) [글](Sub/Target%20Note.md#제목)
";
        assert_eq!(found(body), []);
    }

    #[test]
    fn a_link_to_a_note_that_is_not_published_is_found_as_it_is_written() {
        assert_eq!(found("앞 [[없는 노트]] 뒤"), [link("[[없는 노트]]")]);
        assert_eq!(
            found("[[없는 노트#제목]] [[없는 노트#^block]] [[없는 노트|이름]]"),
            [
                link("[[없는 노트#제목]]"),
                link("[[없는 노트#^block]]"),
                link("[[없는 노트|이름]]"),
            ]
        );
        // In a table the bar carries a backslash.
        assert_eq!(
            found("| [[없는 노트\\|이름]] |"),
            [link("[[없는 노트\\|이름]]")]
        );
        // The folders of a name must be the folders the note is in.
        assert_eq!(
            found("[[Other/Target Note]]"),
            [link("[[Other/Target Note]]")]
        );
    }

    #[test]
    fn an_embed_of_a_note_that_is_not_published_is_found() {
        assert_eq!(found("![[없는 노트]]"), [embed("![[없는 노트]]")]);
        assert_eq!(
            found("![[없는 노트#제목]] 그리고 ![[없는 노트#^block]]"),
            [embed("![[없는 노트#제목]]"), embed("![[없는 노트#^block]]")]
        );
        // The embed is not read a second time as a link.
        assert_eq!(found("![[없는 노트]] [[없는 노트]]").len(), 2);
    }

    #[test]
    fn an_embed_with_a_bar_is_judged_by_the_name_in_front_of_it() {
        assert_eq!(found("![[Target Note|이름]] ![[Target Note\\|이름]]"), []);
        assert_eq!(found("![[없는 노트|이름]]"), [embed("![[없는 노트|이름]]")]);
    }

    #[test]
    fn a_markdown_link_counts_when_its_destination_ends_in_md() {
        assert_eq!(found("[글](없는%20노트.md)"), [link("[…](없는%20노트.md)")]);
        assert_eq!(
            found("[글](missing.MD#제목)"),
            [link("[…](missing.MD#제목)")]
        );
        assert_eq!(found("[글](<없는 노트.md>)"), [link("[…](없는 노트.md)")]);
        // Not a note for sure: no `.md`, another site, a path of this site,
        // a place in the note itself.
        let body = "[글](없는-노트) [글](https://example.com/a.md) [글](/posts/a.md) [글](#제목)";
        assert_eq!(found(body), []);
    }

    #[test]
    fn the_same_link_is_found_once_with_its_places() {
        let body = "[[없는 노트]] 그리고 [[없는 노트]]\n\n다시 [[없는 노트]], [[없는 노트|이름]]";
        assert_eq!(
            found(body),
            [
                (Stop::MissingLink, "[[없는 노트]]".to_string(), 3),
                link("[[없는 노트|이름]]"),
            ]
        );
    }

    #[test]
    fn a_name_of_a_file_is_not_the_name_of_a_note() {
        // Links and embeds of files that are not notes: images, sound,
        // video, PDF. A missing image is the writer's warning.
        let body = "\
[[그림.png]] [[문서.pdf]] [[소리.mp3]] [[영상.MP4]] [[보드.canvas]] [[표.base]]
![[그림.png]] ![[그림.png|300]] ![[문서.pdf#page=3]] ![[소리.mp3]] ![[영상.webm]]
";
        assert_eq!(found(body), []);
        // A dot alone does not make a file.
        assert_eq!(found("[[버전 1.2]]"), [link("[[버전 1.2]]")]);
        assert_eq!(found("[[자료.zip]]"), [link("[[자료.zip]]")]);
    }

    #[test]
    fn file_kinds_follow_the_formats_obsidian_opens() {
        for name in [
            "a.avif", "a.bmp", "a.gif", "a.jpeg", "a.jpg", "a.png", "a.svg", "a.webp",
        ] {
            assert_eq!(File::of(name), Some(File::Other), "{name}");
        }
        for name in [
            "a.flac", "a.m4a", "a.mp3", "a.ogg", "a.wav", "a.webm", "a.3gp",
        ] {
            assert_eq!(File::of(name), Some(File::Other), "{name}");
        }
        for name in ["a.mkv", "a.mov", "a.mp4", "a.ogv", "a.pdf", "폴더/a.PDF"] {
            assert_eq!(File::of(name), Some(File::Other), "{name}");
        }
        assert_eq!(File::of("보드.canvas"), Some(File::Canvas));
        assert_eq!(File::of("폴더/표.Base"), Some(File::Base));
        for name in [
            "Note",
            "Note.md",
            "Node.js",
            "버전 1.2",
            "a.png/Note",
            ".png",
            "a.",
        ] {
            assert_eq!(File::of(name), None, "{name}");
        }
    }

    #[test]
    fn what_is_written_in_code_or_hidden_stops_nothing() {
        let body = "\
`[[없는 노트]]` 와 `![[보드.canvas]]`

```md
[[없는 노트]] ![[없는 노트]] [글](없는.md)
```

    [[들여 쓴 코드의 없는 노트]]

%%[[숨긴 없는 노트]]%% <!-- [[주석의 없는 노트]] -->

````md
```query
tag:#example
```
````
";
        assert_eq!(found(body), []);
    }

    #[test]
    fn a_link_in_the_frontmatter_is_not_read() {
        let raw = "---\nrelated: \"[[없는 노트]]\"\n---\n\n본문 [[Target Note]]\n";
        assert_eq!(found(raw), []);
    }

    #[test]
    fn a_place_in_the_note_itself_stops_nothing() {
        assert_eq!(
            found("[[#제목]] [[#^block]] ![[#제목]] ![[#^block]] [[]] [[|이름]]"),
            []
        );
    }

    #[test]
    fn a_search_block_and_a_base_block_are_found() {
        let body = "```query\ntag:#example\n```\n\n```base\nviews: []\n```\n";
        assert_eq!(
            found(body),
            [
                (Stop::QueryBlock, String::new(), 1),
                (Stop::BaseBlock, String::new(), 1),
            ]
        );
    }

    #[test]
    fn a_block_is_told_by_the_first_word_after_its_fence() {
        // In a quote, behind a tilde fence, with other case, with more words.
        let body =
            "> ```query\n> tag:#a\n> ```\n\n~~~Query\ntag:#b\n~~~\n\n``` query 제목\ntag:#c\n```\n";
        assert_eq!(found(body), [(Stop::QueryBlock, String::new(), 3)]);
        // Other languages, and a word that only starts the same way.
        let body = "```sql\nselect 1\n```\n\n```querying\nx\n```\n\n```\nquery\n```\n";
        assert_eq!(found(body), []);
    }

    #[test]
    fn an_embed_of_a_canvas_or_a_base_is_found() {
        assert_eq!(
            found("![[보드.canvas]] ![[표.base]] ![[표.base#보기]] ![[보드.canvas|300]]"),
            [
                (Stop::CanvasEmbed, "![[보드.canvas]]".to_string(), 1),
                (Stop::BaseEmbed, "![[표.base]]".to_string(), 1),
                (Stop::BaseEmbed, "![[표.base#보기]]".to_string(), 1),
                (Stop::CanvasEmbed, "![[보드.canvas|300]]".to_string(), 1),
            ]
        );
    }

    #[test]
    fn code_in_a_name_is_read_as_it_is_written() {
        // The name is looked up with its code put back.
        assert_eq!(
            found("[[없는 `코드` 노트]]"),
            [link("[[없는 `코드` 노트]]")]
        );
    }

    #[test]
    fn a_link_to_a_draft_is_no_stop() {
        let body =
            "[[Waiting]] [[waiting#제목|곧]] [[Waiting]] [글](Waiting.md) [[Drafts/Waiting]]";
        assert_eq!(found(body), []);
        assert_eq!(
            draft_links(body),
            [
                ("[[Waiting]]".to_string(), 2),
                ("[[waiting#제목|곧]]".to_string(), 1),
                ("[[Drafts/Waiting]]".to_string(), 1),
                ("[…](Waiting.md)".to_string(), 1),
            ]
        );
    }

    #[test]
    fn an_embed_of_a_draft_is_a_stop() {
        assert_eq!(
            found("![[Waiting]]\n\n![[Waiting#제목]]"),
            [
                (Stop::MissingEmbed, "![[Waiting]]".to_string(), 1),
                (Stop::MissingEmbed, "![[Waiting#제목]]".to_string(), 1),
            ]
        );
        assert_eq!(draft_links("![[Waiting]]"), []);
    }

    #[test]
    fn a_name_that_is_no_draft_either_is_a_stop() {
        let body = "[[Waiting]] [[Waiting 2]] [[Other/Waiting]]";
        assert_eq!(
            found(body),
            [link("[[Waiting 2]]"), link("[[Other/Waiting]]")]
        );
        assert_eq!(draft_links(body), [("[[Waiting]]".to_string(), 1)]);
    }

    #[test]
    fn a_link_to_a_draft_in_code_or_hidden_is_not_read() {
        assert_eq!(draft_links("`[[Waiting]]`\n\n%%[[Waiting]]%%\n"), []);
    }

    #[test]
    fn the_warning_says_where_how_and_how_often() {
        let line = |places| {
            DraftLink {
                written: "[[초안 글|곧]]".to_string(),
                places,
            }
            .warning(Path::new("/vault/Notes/A.md"))
        };
        assert_eq!(
            line(1),
            "warning: /vault/Notes/A.md: link to a draft: [[초안 글|곧]] in 1 place; the site shows it as its words"
        );
        assert_eq!(
            line(3),
            "warning: /vault/Notes/A.md: link to a draft: [[초안 글|곧]] in 3 places; the site shows it as its words"
        );
    }

    #[test]
    fn details_say_what_was_found() {
        let detail = |stop, written: &str, places| {
            Found {
                stop,
                written: written.to_string(),
                places,
            }
            .detail()
        };
        assert_eq!(
            detail(Stop::MissingLink, "[[없는 노트]]", 1),
            "link names no published note: [[없는 노트]]"
        );
        assert_eq!(
            detail(Stop::MissingLink, "[[없는 노트]]", 3),
            "link names no published note (in 3 places): [[없는 노트]]"
        );
        assert_eq!(
            detail(Stop::MissingEmbed, "![[없는 노트]]", 1),
            "embed names no published note: ![[없는 노트]]"
        );
        assert_eq!(
            detail(Stop::QueryBlock, "", 2),
            "search query block (```query), which the site cannot show (in 2 places)"
        );
        assert_eq!(
            detail(Stop::BaseBlock, "", 1),
            "Bases block (```base), which the site cannot show"
        );
        assert_eq!(
            detail(Stop::CanvasEmbed, "![[보드.canvas]]", 1),
            "embed of a canvas, which the site cannot show: ![[보드.canvas]]"
        );
        assert_eq!(
            detail(Stop::BaseEmbed, "![[표.base]]", 1),
            "embed of a base, which the site cannot show: ![[표.base]]"
        );
    }
}
