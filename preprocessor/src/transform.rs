use std::borrow::Cow;
use std::cell::OnceCell;
use std::path::Path;
use std::sync::LazyLock;
use std::sync::Mutex;

use regex::Regex;

use crate::catalog::EntryKind;
use crate::code::CodeMask;
use crate::comments::strip_comments;
use crate::layout::{
    Layout, Spot, starts_with_a_paragraph, starts_with_a_rule, starts_with_indented_code,
};
use crate::syntax::{
    BLOCK_ID_RE, IMAGE_EMBED_RE, IMAGE_SIZE_RE, MARKDOWN_IMAGE_RE, OWN_EMBED_RE, TRANSCLUSION_RE,
    frontmatter_range, is_escaped, replace_wikilinks,
};
use crate::types::VaultIndex;
use crate::warnings::{self, Kind};

/// Escape HTML special characters to prevent XSS.
fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A line that opens a diagram fence: what stands in front of the fence, the
/// language, and the rest of the line (the info string). In front of a fence
/// stand the quote markers and the indentation of the block it sits in: a
/// quote, a callout, a list item.
static DIAGRAM_FENCE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([ \t>]*)```(d2|typst|mermaid)(.*)$").unwrap());

/// Matches the `caption="…"` parameter of a diagram fence's info string.
/// The caption may be single-quoted, so a caption that carries double quotes
/// still fits.
static FENCE_CAPTION_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?:\s|^)caption=(?:"([^"]*)"|'([^']*)')(\s|$)"#).unwrap());

/// The parameters of a diagram fence's info string.
struct FenceInfo {
    /// The format word (`svg`, `png`, …) when the fence names one.
    format: Option<String>,
    /// The caption text when the fence carries `caption="…"`.
    caption: Option<String>,
}

/// Read a diagram fence's info string.
///
/// The format word and the caption are the preprocessor's own parameters. An
/// info string with anything else (`title="…"` and friends) belongs to
/// another tool, so the fence is left as the code block it was.
fn parse_fence_info(info: &str) -> Option<FenceInfo> {
    let mut rest = info.to_string();
    let mut caption = None;
    if let Some(caps) = FENCE_CAPTION_RE.captures(info) {
        caption = Some(
            caps.get(1)
                .or_else(|| caps.get(2))
                .map(|m| m.as_str().to_string())
                .unwrap_or_default(),
        );
        rest = FENCE_CAPTION_RE.replace(info, "").to_string();
    }
    let rest = rest.trim();
    let format = if rest.is_empty() {
        None
    } else if rest.chars().all(|c| c.is_alphanumeric() || c == '_') {
        Some(rest.to_string())
    } else {
        return None;
    };
    Some(FenceInfo { format, caption })
}

/// One of the six exact marker scalars the transform recognizes.
///
/// Look-alikes and text/emoji presentation variants are not members
/// (BR1.1, C1 sequence boundary).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HighlightMarker {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
}

impl HighlightMarker {
    /// The marker's character. Matches the sequence boundary: bare scalar only.
    const MARKERS: [char; 6] = ['🔴', '🟠', '🟡', '🟢', '🔵', '🟣'];

    /// Recognize a marker at the start of a scalar sequence.
    ///
    /// Returns the marker and the index of the next scalar to examine
    /// (peeks one scalar for the variation-selector boundary). Returns `None`
    /// if the first scalar is not a bare marker or is followed by U+FE0E/U+FE0F
    /// (C1 sequence boundary, NFR5.2).
    fn recognize(scalars: &[char]) -> Option<(Self, usize)> {
        let first = scalars.get(0)?;
        let marker = match first {
            '🔴' => Self::Red,
            '🟠' => Self::Orange,
            '🟡' => Self::Yellow,
            '🟢' => Self::Green,
            '🔵' => Self::Blue,
            '🟣' => Self::Purple,
            _ => return None,
        };
        match scalars.get(1) {
            Some('\u{FE0E}') | Some('\u{FE0F}') => None,
            _ => Some((marker, 1)),
        }
    }

    /// The class literal for this marker. One-to-one with the variant (BR1.2).
    fn color_class(self) -> &'static str {
        match self {
            Self::Red => "hl-red",
            Self::Orange => "hl-orange",
            Self::Yellow => "hl-yellow",
            Self::Green => "hl-green",
            Self::Blue => "hl-blue",
            Self::Purple => "hl-purple",
        }
    }

    /// The CSS custom-property token name the styling layer gives the fill.
    /// U1 records the name; U2 defines the value (BR1.2 fillToken).
    fn fill_token(self) -> &'static str {
        match self {
            Self::Red => "--c-hl-red",
            Self::Orange => "--c-hl-orange",
            Self::Yellow => "--c-hl-yellow",
            Self::Green => "--c-hl-green",
            Self::Blue => "--c-hl-blue",
            Self::Purple => "--c-hl-purple",
        }
    }
}

/// The class emitted on a `<mark>` element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HighlightClass {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
}

impl HighlightClass {
    fn as_str(self) -> &'static str {
        match self {
            Self::Red => "hl-red",
            Self::Orange => "hl-orange",
            Self::Yellow => "hl-yellow",
            Self::Green => "hl-green",
            Self::Blue => "hl-blue",
            Self::Purple => "hl-purple",
        }
    }
}

/// Result of applying the marker rule to one highlight body.
///
/// Produced by the body-level entry point of the published marker surface.
#[derive(Debug)]
struct MarkerRecognition {
    body: String,
    stripped_body: String,
    color_class: Option<HighlightClass>,
    stripped_markers: Vec<HighlightMarker>,
}

/// Transform a post's raw content into clean markdown ready for Astro.
///
/// Handles: frontmatter stripping, image embed conversion, transclusion inlining,
/// wikilink conversion, and diagram rendering (D2, Typst, Mermaid).
/// Leaves callouts and footnotes with a label as written: the site's renderer
/// reads them. A footnote written in a sentence (`^[…]`) becomes one with a
/// label (`inline_notes.rs`).
pub fn transform_content(index: &VaultIndex, post_idx: usize) -> String {
    transform_content_with_assets(index, post_idx, None).0
}

/// Transform with an optional asset output directory for rendered diagrams.
///
/// Returns `(transformed_content, referenced_image_filenames)`.
pub fn transform_content_with_assets(
    index: &VaultIndex,
    post_idx: usize,
    asset_dir: Option<&Path>,
) -> (String, Vec<String>) {
    transform_content_publication(index, post_idx, None, asset_dir)
}

/// Publication-aware transform. `kinds` (parallel to `index.posts`, from the
/// catalog) decides how each wikilink renders (BR3.1–BR3.3). `None` treats
/// every target as a post, the legacy behaviour (FD-P-C08-03 oracle).
pub fn transform_content_publication(
    index: &VaultIndex,
    post_idx: usize,
    kinds: Option<&[EntryKind]>,
    asset_dir: Option<&Path>,
) -> (String, Vec<String>) {
    let assets = AssetTarget {
        dir: asset_dir,
        url: POST_ASSET_URL,
    };
    let (content, images) = transform_note(index, post_idx, kinds, &assets);
    // In the order of their names: one name written in two notes stands once.
    let mut names: Vec<String> = images.into_iter().map(|image| image.name).collect();
    names.dedup();
    (content, names)
}

/// URL prefix of post images and diagrams (`assets/` in OUTPUT).
pub const POST_ASSET_URL: &str = "/assets";
/// URL prefix of site-page images and diagrams (`assets/pages/` in OUTPUT),
/// so a page image never shadows a post image of the same name (NFR4.6).
pub const PAGE_ASSET_URL: &str = "/assets/pages";

/// Where a note's rendered diagrams are written and the URL prefix its image
/// and diagram references get. The two always name the same namespace.
#[derive(Debug, Clone, Copy)]
pub struct AssetTarget<'a> {
    /// Folder for rendered diagrams; `None` inlines them instead.
    pub dir: Option<&'a Path>,
    /// URL prefix without a trailing slash, such as `/assets`.
    pub url: &'a str,
}

/// An image file that a published note shows.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ShownImage {
    /// The name of the file: the final path component only.
    pub name: String,
    /// The note that the image is written in, as its place in
    /// `VaultIndex::posts`: the published note itself, or a post whose text
    /// an embed brings. The file lies beside that note, not beside the note
    /// that embeds it.
    pub written_in: usize,
}

/// Transform one note for publication: links by `kinds` (BR3.1–BR3.3) and
/// image and diagram URLs in the `assets` namespace. Returns the transformed
/// body and the image files it shows, in the order of their names.
pub fn transform_note(
    index: &VaultIndex,
    post_idx: usize,
    kinds: Option<&[EntryKind]>,
    assets: &AssetTarget<'_>,
) -> (String, Vec<ShownImage>) {
    let raw = &index.posts[post_idx].raw_content;
    let slug = &index.posts[post_idx].slug;
    let is_hub = index.posts[post_idx].is_hub;
    // The passes below find Obsidian syntax with patterns. They run over the
    // body with its code taken out, so what is written inside code stays as
    // written, and the code comes back at the end.
    let (mut mask, content) = masked_body(raw);
    // Images and embeds of notes, in the note and in what it embeds.
    let mut embeds = Embeds {
        index,
        kinds,
        url: assets.url,
        reading: vec![(post_idx, Part::Whole)],
        images: Vec::new(),
    };
    let content = embeds.resolve(&content, &mut mask);
    let mut images = embeds.images;
    images.sort();
    images.dedup();
    // A footnote written in a sentence (`^[…]`) becomes a reference with a
    // label and a definition behind the last line: the only form of a
    // footnote the site's Markdown reader knows. Over the note and what it
    // embeds, so one page counts its labels once. Before the links: the
    // brackets of `^[[[노트]] 를 보세요]` are the footnote's first, and the
    // passes below then read the definition like any other line.
    let content = crate::inline_notes::as_labelled(&content);
    let content = convert_wikilinks(&content, index, post_idx, kinds, &mut mask);
    let content = convert_markdown_links(&content, index, post_idx, kinds, &mask);
    let content = if is_hub {
        crate::hub_dates::augment_hub_child_links(&content, index)
    } else {
        content
    };
    let content = inject_block_anchors(&content);
    let content = convert_highlights(&content);
    // A callout stays the quote it is (`> [!note] …`): the site's renderer
    // makes the callout out of the quote its Markdown parser reads.
    //
    // A published body ends with its last line, without a line ending.
    let content = match content.strip_suffix('\n') {
        Some(body) => body.to_string(),
        None => content,
    };
    let content = render_diagram_blocks(&content, slug, assets, &mask);
    let content = mask.restore(&content);
    // Last, over the text as the site will get it: every formula is written
    // between `$$`, the only form the site's renderer takes for math.
    let content = crate::math::for_the_site(&content);
    (content, images)
}

/// A note's body as the passes read it: no frontmatter, no hidden text, and
/// its code taken out (`CodeMask`). Every pass that looks for Obsidian syntax
/// in a body starts here, the link graph and the embed check of the catalog
/// included, so all of them agree on what is code.
///
/// A pass no longer finds its syntax inside code. What it does with a match
/// is what it did before: text that it takes from a match to look up, to
/// escape or to write into a tag is restored first (`CodeMask::restore`) and
/// handled as written. So a mark never stands inside a tag that a pass
/// writes, where the code would come back as markup; it stands only where
/// the note's own text stood.
pub(crate) fn masked_body(raw: &str) -> (CodeMask, String) {
    let mut mask = CodeMask::default();
    let body = hidden(&mut mask, &visible_body(raw));
    (mask, body)
}

/// A note's body as it is published: no frontmatter and no hidden text. The
/// note itself and every note that embeds it read this same text.
pub(crate) fn visible_body(raw: &str) -> String {
    // The scan already removed comments (`scanner::read_note`). Callers that
    // build an index by hand, as tests do, still get them removed here.
    strip_comments(&strip_frontmatter(raw))
}

/// `body` as the passes read it, the note's own or one that it embeds: its
/// code and math taken out by `mask`. A block that a line of its own names
/// gets its anchor first (`blocks.rs`), while the text is still as written:
/// which lines such a block is cannot be read once code and math are out.
fn hidden(mask: &mut CodeMask, body: &str) -> String {
    mask.hide(&crate::blocks::with_anchors(body))
}

/// Remove YAML frontmatter delimited by `---`.
pub fn strip_frontmatter(content: &str) -> String {
    match frontmatter_range(content) {
        Some(range) => content[range.end + 4..].to_string(),
        None => content.to_string(),
    }
}

/// Recognize the maximal prefix of markers in one highlight body.
///
/// Returns `(stripped_body, optional_color_class)`. Never mutates the input
/// body (BR2.4). Recognition happens at the complete-sequence boundary: a
/// marker scalar followed by U+FE0E/U+FE0F is not recognized (C1, NFR5.2).
pub(crate) fn recognize_highlight_body(body: &str) -> (String, Option<HighlightClass>) {
    let scalars: Vec<char> = body.chars().collect();
    let mut i = 0;
    let mut first_class: Option<HighlightClass> = None;
    while i < scalars.len() {
        match HighlightMarker::recognize(&scalars[i..]) {
            Some((marker, next)) => {
                if first_class.is_none() {
                    first_class = Some(HighlightClass::from_marker(marker));
                }
                i += next;
            }
            None => break,
        }
    }
    let stripped: String = scalars[i..].iter().collect();
    (stripped, first_class)
}

impl HighlightClass {
    fn from_marker(marker: HighlightMarker) -> Self {
        match marker {
            HighlightMarker::Red => Self::Red,
            HighlightMarker::Orange => Self::Orange,
            HighlightMarker::Yellow => Self::Yellow,
            HighlightMarker::Green => Self::Green,
            HighlightMarker::Blue => Self::Blue,
            HighlightMarker::Purple => Self::Purple,
        }
    }
}

/// Find every `==…==` span in non-fenced text and call `f` with the captures.
///
/// Returns the transformed text. The scanner does not change — it still matches
/// `==([^=\n]+?)==` and leaves fenced code untouched (BR4.1, BR4.3).
/// Find every `==…==` span in non-fenced text using ADR-002's deterministic
/// rule: pairs match independently, the body is the shortest non-empty run
/// between `==` delimiters, an empty body never matches, and text outside
/// pairs stays literal. Calls `f` with each captured body. Returns the
/// transformed text.
///
/// A backslash makes the punctuation behind it text, as Markdown reads it:
/// the `=` of `\==` opens and closes nothing. The backslash stays in the
/// text; the site's Markdown reader takes it out.
pub(crate) fn scan_highlight_spans(content: &str, mut f: impl FnMut(&str) -> String) -> String {
    transform_outside_fences(content, |line| {
        let mut result = String::new();
        let mut inside = false;
        let mut body_start = 0;
        let mut i = 0;
        let chars: Vec<char> = line.chars().collect();
        while i < chars.len() {
            if chars[i] == '\\' && i + 1 < chars.len() && chars[i + 1].is_ascii_punctuation() {
                // Outside a pair the two characters stay where they are.
                // Inside one they are part of the body, which is cut out of
                // the line as a whole when the pair closes.
                if !inside {
                    result.push(chars[i]);
                    result.push(chars[i + 1]);
                }
                i += 2;
            } else if i + 1 < chars.len() && chars[i] == '=' && chars[i + 1] == '=' {
                if !inside {
                    inside = true;
                    body_start = i + 2;
                    i += 2;
                } else {
                    let body: String = chars[body_start..i].iter().collect();
                    result.push_str(&f(&body));
                    inside = false;
                    i += 2;
                }
            } else if !inside {
                result.push(chars[i]);
                i += 1;
            } else {
                i += 1;
            }
        }
        if inside {
            result.push_str("==");
            result.push_str(&chars[body_start..].iter().collect::<String>());
        }
        result
    })
}

/// Convert `==highlighted text==` to `<mark>` tags using ADR-002's
/// deterministic span-matching rule: the body is the shortest non-empty run
/// between `==` delimiters, pairs match independently, an empty body stays
/// literal, and the body may contain `=`. The recognized marker prefix is
/// stripped by `recognize_highlight_body`; a marker-only body emits its
/// original source text literal (BR3.5). The body is not escaped on this
/// path (C4, NFR5.3).
///
/// A `==` inside code or math is not a delimiter. Code and math inside a
/// highlight come back as they were written: the site reads what stands
/// between `<mark>` and `</mark>` as Markdown, so a `<` escaped inside code
/// would show as `&lt;`, and one escaped inside math would break the formula.
///
/// A link that the link passes made inside the body stays a link
/// (`highlight_body`).
fn convert_highlights(content: &str) -> String {
    scan_highlight_spans(content, |body: &str| {
        let (stripped, class) = recognize_highlight_body(body);
        if stripped.is_empty() {
            // Marker-only body: emit the original source text unchanged (BR3.5).
            return format!("=={}==", body);
        }
        let class_attr = class
            .map(|c| format!(r#" class="{}""#, c.as_str()))
            .unwrap_or_default();
        format!(r#"<mark{class_attr}>{}</mark>"#, highlight_body(&stripped))
    })
}

/// A link as the link passes write it into a line (`post_link`, `own_link`,
/// `convert_markdown_links`): the tag that opens it, to a post, to the first
/// page or to a place in the note itself, its text, and the tag that closes
/// it. The text holds no `<`: the passes escape it or keep it behind a mark.
static MADE_LINK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r##"<a href="(?:/posts/[^"<>]*|/|#[^"<>]*)">[^<]*</a>"##).unwrap());

/// The body of a highlight, escaped for HTML. The highlight pass runs after
/// the link passes, so a link in the body is a tag by now: it goes out as it
/// is, text included, which its pass has escaped already. Escaping it again
/// would show the tag as text. Any other tag in the body is escaped as
/// before.
fn highlight_body(body: &str) -> String {
    let mut written = String::with_capacity(body.len());
    let mut at = 0;
    for link in MADE_LINK_RE.find_iter(body) {
        written.push_str(&html_escape(&body[at..link.start()]));
        written.push_str(link.as_str());
        at = link.end();
    }
    written.push_str(&html_escape(&body[at..]));
    written
}

/// Remove the recognized marker prefix from every highlight body in a run of
/// text. Delegates to `recognize_highlight_body` for each body and reuses the
/// module's one span scanner. Leaves a marker-only body exactly as found
/// (BR2.5, BR3.5).
pub(crate) fn strip_marker_prefixes(text: &str) -> String {
    scan_highlight_spans(text, |body: &str| {
        let (stripped, _class) = recognize_highlight_body(body);
        if stripped.is_empty() {
            // Marker-only body: keep the original match so the `==` delimiters
            // remain; downstream markdown stripping leaves the markers literal
            // (BR3.5).
            return format!("=={}==", body);
        }
        stripped
    })
}

/// Split content into code-fenced and non-fenced segments, applying `f` only to non-fenced parts.
pub(crate) fn transform_outside_fences(content: &str, mut f: impl FnMut(&str) -> String) -> String {
    transform_lines_outside_fences(content, |_, line| f(line))
}

/// The lines that `transform_outside_fences` gives a pass, in order, for a
/// reader that writes nothing: the lines of `content` that stand outside
/// fences, without their line ends. A fence that is never closed is not
/// reported here. The passes that write the note report it.
pub(crate) fn lines_outside_fences(content: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut in_fence = false;
    for whole in content.split_inclusive('\n') {
        let line = match whole.strip_suffix('\n') {
            Some(line) => line.strip_suffix('\r').unwrap_or(line),
            None => whole,
        };
        if line.starts_with("```") {
            in_fence = !in_fence;
        } else if !in_fence {
            lines.push(line);
        }
    }
    lines
}

/// `transform_outside_fences` for a pass that has to know where its line
/// stands: `f` gets the place in `content` where the line starts, and the
/// line.
fn transform_lines_outside_fences(
    content: &str,
    mut f: impl FnMut(usize, &str) -> String,
) -> String {
    let mut result = String::with_capacity(content.len());
    let mut in_fence = false;
    let mut start = 0;

    // The lines as `str::lines` gives them, each with its place.
    for whole in content.split_inclusive('\n') {
        let line_start = start;
        start += whole.len();
        let line = match whole.strip_suffix('\n') {
            Some(line) => line.strip_suffix('\r').unwrap_or(line),
            None => whole,
        };
        if line.starts_with("```") {
            in_fence = !in_fence;
            if !in_fence {
                // Closing fence — pass through as-is
                result.push_str(line);
            } else {
                // Opening fence — lowercase the language identifier for Shiki.
                // The rest of the info string (a title, a caption) keeps its
                // case.
                let lang_part = line.trim_start_matches('`');
                if lang_part.is_empty() {
                    result.push_str(line);
                } else {
                    let backticks = &line[..line.len() - lang_part.len()];
                    let language_end = lang_part
                        .find(char::is_whitespace)
                        .unwrap_or(lang_part.len());
                    let (language, rest) = lang_part.split_at(language_end);
                    result.push_str(backticks);
                    result.push_str(&language.to_lowercase());
                    result.push_str(rest);
                }
            }
            result.push('\n');
        } else if in_fence {
            result.push_str(line);
            result.push('\n');
        } else {
            result.push_str(&f(line_start, line));
            result.push('\n');
        }
    }

    if in_fence {
        warnings::warn(
            Kind::Source,
            format_args!(
                "warning: unclosed code fence detected — transforms skipped after opening fence"
            ),
        );
    }

    // Remove trailing newline added by iteration
    if content.ends_with('\n') || result.ends_with('\n') {
        result.truncate(result.trim_end_matches('\n').len());
        if content.ends_with('\n') {
            result.push('\n');
        }
    }

    result
}

/// Replace `^block-id` annotations at the end of lines with invisible anchor spans.
fn inject_block_anchors(content: &str) -> String {
    transform_outside_fences(content, |line| {
        BLOCK_ID_RE
            .replace(line, |caps: &regex::Captures| {
                let block_id = &caps[1];
                format!(r#" <span id="^{block_id}"></span>"#)
            })
            .to_string()
    })
}

/// Convert `![[image.png]]`, `![[image.png|300]]`, `![[image.png|300x200]]`,
/// and `![[image.png|caption]]` embeds to Markdown images.
///
/// A Markdown image is text of its line like any other, so the line that
/// follows it is still read as Markdown. An `<img>` tag alone on its line
/// starts a block of HTML instead, which takes the next line with it: there
/// a code span is no code any more and what it holds goes out as markup.
///
/// A numeric pipe value is a width or `widthxheight`. It stands at the end of
/// the image's text behind a bar (`![\|300x200](…)`), where Obsidian reads
/// the size of a Markdown image, and the site's renderer reads it there
/// (`site/src/lib/image-size-syntax.ts`). Any other value is the image's alt
/// text, which the site renders as a caption. The text is written so that
/// Markdown reads it back letter for letter (`markdown_text`): a caption is
/// not Markdown of the note, and the bar splits no table cell.
///
/// What follows a `#` after the file name (`![[image.png#invert]]`) stays
/// behind the image's address as its fragment. The file is the same.
///
/// The embed is reduced to its final file-name component for both the copy
/// destination and the URL, so `![[../../x.png]]` can never point outside
/// OUTPUT (NFR-design R-major; security-design §4 step 1).
///
/// Returns `(transformed_content, list_of_referenced_image_filenames)`.
fn convert_image_embeds(content: &str, url: &str, mask: &CodeMask) -> (String, Vec<String>) {
    let mut images = Vec::new();
    let result = transform_outside_fences(content, |line| {
        IMAGE_EMBED_RE
            .replace_all(line, |caps: &regex::Captures| {
                // The file name and the caption are taken as written.
                let target = mask.restore(&caps["file"]);
                let Some(filename) = Path::new(&target).file_name().and_then(|n| n.to_str()) else {
                    return caps[0].to_string();
                };
                images.push(filename.to_string());
                let tail = caps.name("tail").map(|m| mask.restore(m.as_str()));
                let bar = caps.name("bar").map(|m| mask.restore(m.as_str()));
                let bar = bar.as_deref().map(str::trim).filter(|s| !s.is_empty());

                let text = match bar {
                    Some(size) if IMAGE_SIZE_RE.is_match(size) => format!(r"\|{size}"),
                    Some(caption) => markdown_text(caption),
                    None => String::new(),
                };
                let address = image_address(url, filename, tail.as_deref());
                format!("![{text}]({address})")
            })
            .to_string()
    });
    images.sort();
    images.dedup();
    (result, images)
}

/// `text` written so that Markdown reads it back letter for letter: every
/// ASCII punctuation character gets a backslash, which Markdown takes off
/// again and which keeps the character from starting anything.
fn markdown_text(text: &str) -> String {
    let mut written = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        if ch.is_ascii_punctuation() {
            written.push('\\');
        }
        written.push(ch);
    }
    written
}

/// The address of the image file `filename` under `url`, as the destination
/// of a Markdown image, with the `tail` of the embed (`#invert`) as its
/// fragment.
fn image_address(url: &str, filename: &str, tail: Option<&str>) -> String {
    let mut address = format!("{url}/{}", percent_encoded(filename));
    let fragment = tail.map(|tail| tail.trim_start_matches('#').trim());
    if let Some(fragment) = fragment.filter(|fragment| !fragment.is_empty()) {
        address.push('#');
        address.push_str(&percent_encoded(fragment));
    }
    address
}

/// `text` with every ASCII character percent-encoded that is not a letter, a
/// digit or one of `-._~`. Nothing in the result ends a Markdown link
/// destination, starts an escape or a character reference in it, or means
/// anything to a URL but a part of a path. Other characters stay as they are.
fn percent_encoded(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for ch in text.chars() {
        if !ch.is_ascii() || ch.is_ascii_alphanumeric() || matches!(ch, '-' | '.' | '_' | '~') {
            encoded.push(ch);
        } else {
            encoded.push_str(&format!("%{:02X}", u32::from(ch)));
        }
    }
    encoded
}

/// Rewrite local Markdown image sources (`![alt](file.png)`) to the note's
/// asset namespace (`url`) and report the filenames so the caller copies them
/// from the vault's attachment folder. External and root-relative sources are
/// left alone, the images that `convert_image_embeds` wrote among them.
///
/// Runs over each text as it is read (`Embeds::resolve`), the text that an
/// embed brings included, so the images of an embedded note are rewritten too
/// and each file is known by the note it is written in.
fn convert_markdown_images(content: &str, url: &str, mask: &CodeMask) -> (String, Vec<String>) {
    let mut images = Vec::new();
    let result = transform_outside_fences(content, |line| {
        MARKDOWN_IMAGE_RE
            .replace_all(line, |caps: &regex::Captures| {
                let alt = &caps[1];
                // The source names a file to copy.
                let src = &mask.restore(&caps[2]);
                if is_external_image_src(src) {
                    return caps[0].to_string();
                }
                let Some(filename) = Path::new(src).file_name().and_then(|name| name.to_str())
                else {
                    return caps[0].to_string();
                };
                if filename.is_empty() {
                    return caps[0].to_string();
                }
                images.push(filename.to_string());
                let title = caps.get(3).map(|m| m.as_str()).unwrap_or("");
                format!("![{alt}]({}{title})", markdown_asset_url(url, filename))
            })
            .to_string()
    });
    images.sort();
    images.dedup();
    (result, images)
}

/// Returns true when a Markdown image source is not a vault-local attachment.
fn is_external_image_src(src: &str) -> bool {
    src.starts_with('/') || src.starts_with('#') || src.starts_with("data:") || src.contains("://")
}

/// Percent-encode characters that would end a Markdown link destination.
fn markdown_asset_url(url: &str, filename: &str) -> String {
    let encoded = filename
        .replace(' ', "%20")
        .replace('(', "%28")
        .replace(')', "%29")
        .replace('#', "%23")
        .replace('?', "%3F");
    format!("{url}/{encoded}")
}

/// How many notes deep embeds are followed. The text that the published
/// note embeds is one deep, what that text embeds is two deep, and so on.
/// An embed written in text that is this deep is left as a link.
///
/// Obsidian's help names no limit. A post on its forum says that nested
/// embeds stop being drawn at a limit ("I think it is at 5") and that such
/// an embed then shows only the name of its file
/// (forum.obsidian.md/t/89866). Neither was checked in the app. A limit
/// also keeps notes that embed a lot of each other from growing a page
/// without end.
const EMBED_DEPTH: usize = 5;

/// The part of a note that an embed names.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Whole,
    /// A heading and what stands under it. A heading is found without
    /// regard to the case of ASCII letters, so the name is kept in lower
    /// case.
    Section(String),
    Block(String),
}

/// One embed of a note on a line: `![[Note]]`, `![[Note#Heading]]` or
/// `![[Note#^block-id]]`, or one of the last two without the name of a
/// note, for a part of the note it is written in. Each may carry a bar and
/// words behind it: `![[Note|words]]`.
pub(crate) struct NoteEmbed<'l> {
    /// Where it stands in its line.
    pub(crate) range: std::ops::Range<usize>,
    /// The name of the note as it stands in the line, without a bar and
    /// what follows it. `None` names the note the embed is written in.
    pub(crate) name: Option<&'l str>,
    pub(crate) block: Option<&'l str>,
    pub(crate) heading: Option<&'l str>,
    /// The bar and the words behind it, as they stand in the line: `|words`,
    /// or `\|words` as a table has it. Empty without a bar.
    ///
    /// Obsidian brings the note whatever the words are: they do not choose
    /// what is embedded. The site shows no title above an embedded note, so
    /// it has no place for them; they stay only where the embed is left as
    /// words or as a link.
    bar: &'l str,
}

/// The embeds of notes on `line`, in the order they stand in.
///
/// This is the one reading of an embed of a note: the transform brings what
/// it names, the catalog's check keeps site pages and the retired note out
/// by it (`catalog.rs`, `check_embeds`), and the check that stops a run
/// looks its names up (`stops.rs`). An embed with a name is a match of
/// `TRANSCLUSION_RE`. An embed without a name counts only where it shares
/// no character with one of those.
pub(crate) fn note_embeds(line: &str) -> Vec<NoteEmbed<'_>> {
    let mut embeds: Vec<NoteEmbed<'_>> = TRANSCLUSION_RE
        .captures_iter(line)
        .filter_map(|caps| {
            let range = caps.get(0)?.range();
            let barred = NoteEmbed::with_a_bar(line, range.clone());
            if let Some(embed) = barred.filter(|embed| embed.name.is_some()) {
                return Some(embed);
            }
            Some(NoteEmbed {
                range,
                name: Some(caps.get(1)?.as_str().trim()),
                block: caps.get(2).map(|id| id.as_str()),
                heading: caps.get(3).map(|heading| heading.as_str().trim()),
                bar: "",
            })
        })
        .collect();
    let named = embeds.len();
    for caps in OWN_EMBED_RE.captures_iter(line) {
        let Some(range) = caps.get(0).map(|whole| whole.range()) else {
            continue;
        };
        let apart = embeds[..named]
            .iter()
            .all(|embed| embed.range.end <= range.start || range.end <= embed.range.start);
        if apart {
            let barred = NoteEmbed::with_a_bar(line, range.clone());
            if let Some(embed) = barred.filter(|embed| embed.name.is_none()) {
                embeds.push(embed);
                continue;
            }
            embeds.push(NoteEmbed {
                range,
                name: None,
                block: caps.get(1).map(|id| id.as_str()),
                heading: caps.get(2).map(|heading| heading.as_str().trim()),
                bar: "",
            });
        }
    }
    embeds.sort_by_key(|embed| embed.range.start);
    embeds
}

impl<'l> NoteEmbed<'l> {
    /// The embed that stands at `range` in `line`, `![[…]]`, read with the
    /// bar between its brackets: `![[Note|words]]`,
    /// `![[Note#Heading|words]]`, `![[Note#^block-id|words]]`, or one of
    /// the last two without a name.
    ///
    /// The first bar ends what the embed names, as it ends the target of a
    /// link. A backslash right before it belongs to the bar: that is how a
    /// table writes one. The name and the part are then read as
    /// `TRANSCLUSION_RE` and `OWN_EMBED_RE` read them without a bar.
    ///
    /// `None` where there is no bar, and where what stands before it names
    /// nothing: no name and no part, or a `#` with nothing behind it. Such
    /// an embed is read as it was before bars were.
    fn with_a_bar(line: &'l str, range: std::ops::Range<usize>) -> Option<Self> {
        let inside = &line[range.start + "![[".len()..range.end - "]]".len()];
        let at = inside.find('|')?;
        let named = &inside[..at];
        let named = named.strip_suffix('\\').unwrap_or(named);
        let bar = &inside[named.len()..];

        let (name, part) = match named.split_once('#') {
            Some((name, part)) => (name, Some(part)),
            None => (named, None),
        };
        let name = Some(name.trim()).filter(|name| !name.is_empty());
        let (block, heading) = match part {
            None if name.is_none() => return None,
            None => (None, None),
            Some(part) => {
                let id = part.strip_prefix('^').filter(|id| {
                    !id.is_empty()
                        && id
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                });
                match id {
                    Some(id) => (Some(id), None),
                    None if part.trim().is_empty() => return None,
                    None => (None, Some(part.trim())),
                }
            }
        };
        Some(NoteEmbed {
            range,
            name,
            block,
            heading,
            bar,
        })
    }
}

/// What stands in the place of an embed.
enum Named {
    /// The text that the embed names, read like the text of a note.
    Text(String),
    /// Words for an embed that brings no text, as they are written into
    /// the line: the name of a note that does not exist, or a link.
    Words(String),
}

/// The embeds of one note that is being published.
///
/// The text that an embed brings is read like the text of a note
/// (`resolve`): its image embeds become images, and its own embeds bring
/// their text in turn. Two things end that:
///
/// - a part of a note that is still being read is not read again. Two notes
///   that embed each other, or a note that embeds itself, would never end;
///   the embed is left as a link to the note and a warning names it;
/// - text that is `EMBED_DEPTH` notes deep has its embeds left as links, with
///   a warning.
///
/// Only posts are brought. The catalog stops a run whose notes embed a site
/// page or the retired homepage note (PUB004–PUB006, PUB009), reading each
/// note as a whole. What an embed brings is a part of a note read on its
/// own, which can show an embed where the whole note shows code. So the
/// rule holds here too, whatever the catalog saw: an embed of a note that
/// is no post is left as a link, and the text of the retired note is never
/// published through an embed.
struct Embeds<'a> {
    index: &'a VaultIndex,
    kinds: Option<&'a [EntryKind]>,
    /// URL prefix of the note's images.
    url: &'a str,
    /// The notes whose text is being read, each with the part of it that is
    /// read: the published note first, then what it embeds, then what that
    /// embeds.
    reading: Vec<(usize, Part)>,
    /// The image files that the text read so far names, each with the note
    /// it is written in.
    images: Vec<ShownImage>,
}

impl Embeds<'_> {
    /// `content` with its image embeds written as Markdown images, its
    /// Markdown images pointed at the note's assets, and each embed of a
    /// note replaced by the text it names. `content` is text of the note
    /// that is read last (`reading`), its code taken out by `mask`.
    ///
    /// - A whole note brings its body.
    /// - `#^block-id` brings the block that the id names: the line that ends
    ///   with it, or the whole block before a line that holds only it.
    /// - `#Heading` brings everything from the heading to the next heading
    ///   of the same or a higher level.
    ///
    /// The text brought in has its code taken out by the same `mask`, so the
    /// later passes leave that code alone too. For a whole note and for a
    /// section the code is read from the embedded note as a whole, not from
    /// the piece brought in. A block is read on its own: it is one line, or
    /// one whole block of the embedded note's top level.
    ///
    /// Where the text stands: a block of one line stands in its sentence,
    /// in the place of its embed. Any other text stands on lines of its
    /// own, apart from the words around the embed, and every one of its
    /// lines stands in the quote, the callout, the list item or the footnote
    /// that the embed stands in (`layout.rs`, `stand_apart`). A table cell
    /// and a heading hold one line: an embed of more is left as a link there,
    /// with a warning.
    fn resolve(&mut self, content: &str, mask: &mut CodeMask) -> String {
        // Image embeds first: the pattern for an embed of a note matches
        // them too. Markdown images with them, while the note is known that
        // the text is of: the file of an image lies beside that note.
        let (content, embedded) = convert_image_embeds(content, self.url, mask);
        let (content, linked) = convert_markdown_images(&content, self.url, mask);
        if let Some(&(written_in, _)) = self.reading.last() {
            let names = embedded.into_iter().chain(linked);
            self.images
                .extend(names.map(|name| ShownImage { name, written_in }));
        }
        if !content.contains("![[") {
            return content;
        }
        // Read only when an embed needs to know where it stands.
        let layout: OnceCell<Layout> = OnceCell::new();
        transform_lines_outside_fences(&content, |start, line| {
            let embeds = note_embeds(line);
            if embeds.is_empty() {
                return line.to_string();
            }
            let mut written = String::with_capacity(line.len());
            let mut at = 0;
            for embed in embeds {
                written.push_str(&line[at..embed.range.start]);
                at = embed.range.end;
                let shown = &line[embed.range.clone()];
                let images_before = self.images.len();
                let text = match self.named_by(&embed, shown, mask) {
                    Named::Text(text) => text,
                    Named::Words(words) => {
                        written.push_str(&words);
                        continue;
                    }
                };
                let text = without_blank_ends(&text);
                let one_line = !text.contains('\n');
                if text.is_empty() || (one_line && embed.block.is_some()) {
                    written.push_str(text);
                    continue;
                }
                let mut spot = layout
                    .get_or_init(|| Layout::of(&content))
                    .spot(start + embed.range.start);
                if (spot.behind_a_box && !starts_with_a_paragraph(text))
                    || (spot.behind_a_label && starts_with_indented_code(text))
                {
                    // A block cannot start on the line of a task's box, nor
                    // indented code on the line of a footnote's label. The
                    // text starts below it.
                    spot.opens_its_block = false;
                }
                if !spot.one_line {
                    // What follows starts a line of its own, so the spaces
                    // in front of it mean nothing there. Four of them would
                    // make it code.
                    let rest = line[at..].trim_start_matches([' ', '\t']);
                    at = line.len() - rest.len();
                    let text = behind_a_bullet(&written, text, &spot);
                    stand_apart(&mut written, &text, &spot, rest.is_empty());
                } else if one_line {
                    written.push_str(text);
                } else {
                    warnings::warn(
                        Kind::Embed,
                        format_args!(
                            "warning: {} in '{}' brings more than one line into a table cell or a heading; left as a link",
                            mask.restore(shown),
                            self.published_title(),
                        ),
                    );
                    // The images of a text that is not shown are not copied.
                    self.images.truncate(images_before);
                    written.push_str(as_link(shown));
                }
            }
            written.push_str(&line[at..]);
            written
        })
    }

    /// What the embed `embed`, written as `shown` in its line, names.
    fn named_by(&mut self, embed: &NoteEmbed<'_>, shown: &str, mask: &mut CodeMask) -> Named {
        let index = self.index;
        let link = || Named::Words(as_link(shown).to_string());

        // The name and the heading that are looked up are the text as
        // written. Words that stay in the line stay as they stand in it.
        let target = match embed.name {
            Some(name) => index.resolve_name(&mask.restore(name)),
            None => self.reading.last().map(|(note, _)| *note),
        };
        let heading = embed.heading.map(|heading| mask.restore(heading));
        // The words of an embed that brings nothing: what it names, and the
        // bar with what follows it, as the line has them.
        let bar = embed.bar;
        let Some(target) = target else {
            let name = embed.name.unwrap_or("");
            return Named::Words(match (embed.block, embed.heading) {
                (Some(id), _) => format!("{name}#^{id}{bar}"),
                (None, Some(heading)) => format!("{name}#{heading}{bar}"),
                (None, None) => format!("{name}{bar}"),
            });
        };
        let part = match (embed.block, &heading) {
            (Some(id), _) => Part::Block(id.to_string()),
            (None, Some(heading)) => Part::Section(heading.to_ascii_lowercase()),
            (None, None) => Part::Whole,
        };

        // An embed without a name brings text of the note that is being
        // read, which is the published note or a post.
        let kind = self.kinds.map_or(EntryKind::Post, |kinds| kinds[target]);
        if embed.name.is_some() && kind != EntryKind::Post {
            warnings::warn(
                Kind::Embed,
                format_args!(
                    "warning: {} in '{}' names a note that is no post; left as a link",
                    mask.restore(shown),
                    self.published_title(),
                ),
            );
            return link();
        }
        if self.reading.contains(&(target, part.clone())) {
            warnings::warn(
                Kind::Embed,
                format_args!(
                    "warning: {} in '{}' embeds text that it stands in; left as a link",
                    mask.restore(shown),
                    self.published_title(),
                ),
            );
            return link();
        }
        if self.reading.len() > EMBED_DEPTH {
            warnings::warn(
                Kind::Embed,
                format_args!(
                    "warning: {} in '{}' is more than {EMBED_DEPTH} embeds deep; left as a link",
                    mask.restore(shown),
                    self.published_title(),
                ),
            );
            return link();
        }

        let title = &index.posts[target].title;
        let text = match &part {
            Part::Block(id) => index
                .block_map
                .get(title)
                .and_then(|blocks| blocks.get(id))
                .map(|text| mask.hide(text)),
            Part::Section(_) => {
                let heading = heading.as_deref().unwrap_or("");
                let body = hidden(mask, &visible_body(&index.posts[target].raw_content));
                let section = heading_section(&body, heading, mask);
                // Without a name a link to the heading stays, and the pass
                // for links says that the heading is not there.
                if section.is_none() && embed.name.is_some() {
                    warnings::warn(
                        Kind::Heading,
                        format_args!("warning: heading '{heading}' not found in '{title}'"),
                    );
                }
                section
            }
            Part::Whole => Some(hidden(
                mask,
                &visible_body(&index.posts[target].raw_content),
            )),
        };
        let Some(text) = text else {
            // The part is not there. With a name the words stay as before;
            // without one a link to the place stays.
            return match (embed.name, embed.block, embed.heading) {
                (None, _, _) => link(),
                (Some(name), Some(id), _) => Named::Words(format!("{name}#^{id}{bar}")),
                (Some(name), None, Some(heading)) => Named::Words(format!("{name}#{heading}{bar}")),
                (Some(name), None, None) => Named::Words(format!("{name}{bar}")),
            };
        };

        let text = links_from(&text, index, target);
        self.reading.push((target, part));
        let text = self.resolve(&text, mask);
        self.reading.pop();
        Named::Text(text)
    }

    /// The title of the note that is being published, for a warning.
    fn published_title(&self) -> &str {
        self.reading
            .first()
            .map_or("", |(note, _)| self.index.posts[*note].title.as_str())
    }
}

/// The embed `shown` as a link to what it names: the same words without the
/// `!` in front. The pass for links writes the link.
fn as_link(shown: &str) -> &str {
    shown.strip_prefix('!').unwrap_or(shown)
}

/// `text` as it is written where its first line stands behind what `written`
/// holds of the line so far.
///
/// A rule right behind a bullet of its own character is read with the bullet
/// as one rule: `- ---` is a rule and no list, and what the item was to hold
/// stands outside. Written with `_`, which is no bullet, it is the same rule
/// inside the item.
fn behind_a_bullet<'a>(written: &str, text: &'a str, spot: &Spot) -> Cow<'a, str> {
    // Where the embed opens its block, a `-` or a `*` right in front of it
    // is the bullet of the list item that it opens.
    let follows_a_bullet = spot.opens_its_block && written.trim_end().ends_with(['-', '*']);
    if !follows_a_bullet || !starts_with_a_rule(text) {
        return Cow::Borrowed(text);
    }
    let rule = text.find('\n').unwrap_or(text.len());
    Cow::Owned(format!("___{}", &text[rule..]))
}

/// `text` without the blank lines at its start and at its end, and without
/// the line end after its last line.
fn without_blank_ends(text: &str) -> &str {
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        if !line.trim().is_empty() {
            break;
        }
        start += line.len();
    }
    text[start..].trim_end()
}

/// Write `text`, which an embed brought, behind `written`, its line up to
/// the embed, so that it stands on lines of its own and in the blocks
/// around `spot`.
///
/// - Every line after the first starts with `spot.lead`: the `>` of the
///   quotes and the indentation of the list items around the embed. A line
///   that holds nothing gets the marks alone.
/// - A blank line stands between the words before the embed and the text,
///   unless the embed is the first thing in its paragraph. Without it the
///   first line of the text would go on the sentence before it. The words
///   end their paragraph there, so the spaces behind them are dropped. A
///   line that holds nothing before the embed becomes that blank line.
/// - A blank line stands after the text. Without it the line below could
///   become part of the text's last block: of its last quote, or of HTML
///   that ends only at a blank line.
///
/// `nothing_follows` says that the rest of the embed's line is empty.
/// Otherwise that rest starts a line of its own, and the caller writes it
/// without the spaces in front of it.
///
/// Where the embed is the first thing in its paragraph, the first line of
/// the text goes on the embed's line, behind a list marker for one. Up to
/// three spaces in front of that line mean nothing to the text itself, but
/// behind a list marker they would move the item's text to the right and
/// leave the lines after it short of it. They are dropped.
///
/// Inside a block, the tabs in front of a line are written as spaces
/// (`leading_tabs_as_spaces`).
fn stand_apart(written: &mut String, text: &str, spot: &Spot, nothing_follows: bool) {
    let lead = spot.lead.as_str();
    let blank = lead.trim_end();
    if !spot.opens_its_block {
        let only_its_start = written.chars().all(|ch| matches!(ch, ' ' | '\t' | '>'));
        if only_its_start {
            // The line holds only what starts it, and not even that where a
            // line of a quote's paragraph leaves the `>` out. It becomes
            // the blank line of its block: an empty line would end a quote.
            written.clear();
        } else {
            // The words before the embed end their paragraph here.
            written.truncate(written.trim_end_matches([' ', '\t']).len());
            written.push('\n');
        }
        written.push_str(blank);
        written.push('\n');
        written.push_str(lead);
    }
    for (number, line) in text.lines().enumerate() {
        let empty = line.trim().is_empty();
        if number > 0 {
            written.push('\n');
            written.push_str(if empty { blank } else { lead });
        }
        if empty {
            continue;
        }
        // At the top level a line stands at the column it was written at.
        let line = if lead.is_empty() {
            Cow::Borrowed(line)
        } else {
            leading_tabs_as_spaces(line)
        };
        let indent = line.len() - line.trim_start_matches(' ').len();
        if number == 0 && spot.opens_its_block && indent < 4 {
            written.push_str(&line[indent..]);
        } else {
            written.push_str(&line);
        }
    }
    written.push('\n');
    written.push_str(blank);
    if !nothing_follows {
        written.push('\n');
        written.push_str(lead);
    }
}

/// `line` with the tabs in front of its text written as the spaces they
/// stand for.
///
/// A tab stands for the columns up to the next multiple of four, counted
/// from the start of its line. Behind the marks of a quote or the
/// indentation of a list item it would stand for another number of them: an
/// item of a nested list would leave its list, and code that a tab makes
/// code would be read as text. Tabs behind the first character of the text
/// are left alone. The text of a code block is not here: `CodeMask` has
/// taken it out, and what stands in front of its mark is the indentation of
/// the block.
fn leading_tabs_as_spaces(line: &str) -> Cow<'_, str> {
    let front = line.len() - line.trim_start_matches([' ', '\t', '>']).len();
    if !line[..front].contains('\t') {
        return Cow::Borrowed(line);
    }
    let mut spaced = String::with_capacity(line.len() + 8);
    let mut column = 0;
    for ch in line[..front].chars() {
        if ch == '\t' {
            let width = 4 - column % 4;
            spaced.extend(std::iter::repeat_n(' ', width));
            column += width;
        } else {
            spaced.push(ch);
            column += 1;
        }
    }
    spaced.push_str(&line[front..]);
    Cow::Owned(spaced)
}

/// Text of the note `from`, about to stand in another note, with the links
/// that name a place "in this note" naming the note itself.
///
/// `[[#Heading]]` and `[text](#Heading)` mean a heading of the note they are
/// written in. Brought into another note they would mean a heading of that
/// note, so they are spelled out first: `[[Note#Heading]]` and
/// `[text](<Note.md#Heading>)`. `text` has its code taken out, so a link
/// written inside code is not touched.
fn links_from(text: &str, index: &VaultIndex, from: usize) -> String {
    let title = &index.posts[from].title;
    let mut result = String::with_capacity(text.len());
    let mut at = 0;
    // A name that cannot stand between `<` and `>` keeps its Markdown links
    // as they are. Obsidian allows no such name.
    let wrappable = !title.contains(['<', '>', '\n']);
    for link in crate::links::inline_links(text) {
        // The destination and nothing else stands between `](` and `)`: no
        // title, no `<` `>`, no escape. Any other spelling is left as it is.
        let written = link.text.end + 2..link.range.end - 1;
        let plain = text[written.clone()].trim() == link.dest;
        if !wrappable || !plain || link.dest.len() < 2 || !link.dest.starts_with('#') {
            continue;
        }
        result.push_str(&text[at..written.start]);
        result.push_str(&format!("<{title}.md{}>", link.dest));
        at = written.end;
    }
    result.push_str(&text[at..]);
    result.replace("[[#", &format!("[[{title}#"))
}

/// Extract the section under a heading: everything from the heading line (inclusive)
/// to the next heading of the same or higher level (exclusive).
///
/// A line of code that starts with `#`, a comment in a shell script for one,
/// is not a heading: it neither starts a section nor ends one.
pub fn extract_heading_section(content: &str, heading: &str) -> Option<String> {
    let mut mask = CodeMask::default();
    let content = mask.hide(content);
    heading_section(&content, heading, &mask).map(|section| mask.restore(&section))
}

/// `extract_heading_section` over a text whose code `mask` has taken out.
/// The section is returned as it stands in that text, its code still out.
fn heading_section(content: &str, heading: &str, mask: &CodeMask) -> Option<String> {
    let mut found = false;
    let mut level = 0;
    let mut section_lines = Vec::new();

    for line in content.lines() {
        if let Some(caps) = crate::syntax::HEADING_RE.captures(line) {
            let hashes = caps[1].len();
            let text = mask.restore(caps[2].trim());

            if !found {
                // Look for the matching heading (case-insensitive)
                if text.eq_ignore_ascii_case(heading) {
                    found = true;
                    level = hashes;
                    section_lines.push(line.to_string());
                }
            } else if hashes <= level {
                // Hit a same-or-higher-level heading — stop
                break;
            } else {
                section_lines.push(line.to_string());
            }
        } else if found {
            section_lines.push(line.to_string());
        }
    }

    if found {
        Some(section_lines.join("\n"))
    } else {
        None
    }
}

/// Convert `[[wikilinks]]` to HTML anchor tags or plain text (W3 link table):
/// - post → `/posts/<slug>` with heading or block fragment (BR3.1);
/// - retired homepage note → `/` with no fragment, since its headings no
///   longer exist on `/`; the alias, if any, is the link text (BR3.2);
/// - site page → plain text, alias or target name, with no anchor (BR3.3);
/// - unresolved → plain text, as before.
///
/// Which note a target names is `VaultIndex::resolve_name`. A link without a
/// target (`[[#Heading]]`, `[[#^block]]`) names a place in the note `own`.
///
/// The display name of a link that is made is written by `link_text`, which
/// keeps the name's code and formulas behind marks of `mask`.
fn convert_wikilinks(
    content: &str,
    index: &VaultIndex,
    own: usize,
    kinds: Option<&[EntryKind]>,
    mask: &mut CodeMask,
) -> String {
    let kind_of = |idx: usize| kinds.map_or(EntryKind::Post, |k| k[idx]);
    transform_outside_fences(content, |line| {
        // A link that a backslash turned into text (`\[[Note]]`) is not
        // among them and stays as written (`syntax::wikilinks`).
        replace_wikilinks(line, |caps: &regex::Captures| {
            // A link that is made is made from the text as written. A
            // link that is not made leaves its text as it stands in the
            // line (`shown`).
            let target_shown = caps[1].trim();
            let target_name = mask.restore(target_shown);
            let target_name = target_name.as_str();
            let heading_shown = caps.get(2).map(|m| m.as_str().trim());
            let heading_raw = heading_shown.map(|heading| mask.restore(heading));
            let heading_raw = heading_raw.as_deref();
            let alias_shown = caps.get(3).map(|m| m.as_str().trim());

            if target_name.is_empty() {
                // `[[#Heading]]`: a place in this note. `[[]]` and
                // `[[|alias]]` name nothing and stay as written.
                let (Some(heading_raw), Some(heading_shown)) = (heading_raw, heading_shown) else {
                    return caps[0].to_string();
                };
                return match own_link(index, own, heading_raw, alias_shown, mask) {
                    Some(link) => link,
                    None => left_as_text(alias_shown, heading_shown, mask),
                };
            }

            let Some(target_idx) = index.resolve_name(target_name) else {
                return left_as_text(alias_shown, target_shown, mask);
            };
            match kind_of(target_idx) {
                EntryKind::SitePage => left_as_text(alias_shown, target_shown, mask),
                EntryKind::RetiredHomepage => {
                    let text = match alias_shown {
                        Some(alias) => link_text(alias, mask),
                        None => html_escape(target_name),
                    };
                    format!(r#"<a href="/">{text}</a>"#)
                }
                EntryKind::Post => {
                    let text = alias_shown.map(|alias| link_text(alias, mask));
                    post_link(index, target_idx, target_name, heading_raw, text)
                }
            }
        })
    })
}

/// The place in a note that the part of a link after `#` names.
struct Place {
    /// `#slug` or `#^block`, ready to stand in `href`. `None` when the link
    /// names no place, or a heading that the note does not have.
    fragment: Option<String>,
    /// The headings the link names, outermost first, when the last of them is
    /// a heading of the note. Empty otherwise.
    headings: Vec<String>,
}

/// Find the place that `written`, the part of a link after `#`, names in the
/// note `note`.
///
/// `^id` names a block and is not checked against the note. Anything else
/// names a heading. Obsidian lets a link walk down the outline,
/// `Note#Chapter#Section`; the place is the last heading named. A heading
/// that the note does not have gives no fragment, and a warning when `warn`.
fn place_in(index: &VaultIndex, note: usize, written: Option<&str>, warn: bool) -> Place {
    let nowhere = Place {
        fragment: None,
        headings: Vec::new(),
    };
    let Some(written) = written else {
        return nowhere;
    };
    if written.starts_with('^') {
        // A block reference: no slugification needed. It goes into `href`,
        // so it is escaped like any other text written into a tag.
        return Place {
            fragment: Some(format!("#{}", html_escape(written))),
            headings: Vec::new(),
        };
    }
    let headings: Vec<String> = written
        .split('#')
        .map(str::trim)
        .filter(|heading| !heading.is_empty())
        .map(str::to_string)
        .collect();
    let Some(last) = headings.last() else {
        return nowhere;
    };
    let title = &index.posts[note].title;
    let slug = crate::scanner::slugify_heading(last);
    let valid = index
        .heading_map
        .get(title)
        .is_some_and(|known| known.contains(&slug));
    if !valid {
        if warn {
            warnings::warn(
                Kind::Heading,
                format_args!("warning: heading '{written}' not found in '{title}'"),
            );
        }
        return nowhere;
    }
    Place {
        fragment: Some(format!("#{slug}")),
        headings,
    }
}

/// What a link that is not made leaves in the line: its display name
/// (`name_left_as_text`), or without one the name of what it points to, as
/// it stands in the line.
fn left_as_text(alias_shown: Option<&str>, named_shown: &str, mask: &mut CodeMask) -> String {
    match alias_shown {
        Some(alias) => name_left_as_text(alias, mask),
        None => named_shown.to_string(),
    }
}

/// The display name of a link that is made, ready to stand inside the `<a>`
/// tag. `shown` is the name as it stands in the line, with the marks of
/// `mask` that it holds.
///
/// The site reads what stands inside the tag as Markdown, so the name is
/// written for that reader:
/// - Code in the name goes out as it is written, and the site sets it as
///   code. Escaping it for HTML, like the text around it, would show the
///   escapes: the site escapes code itself.
/// - A `$` in the name is a character (`display_name`).
/// - The rest is escaped for HTML, as before.
fn link_text(shown: &str, mask: &mut CodeMask) -> String {
    display_name(shown, mask, true)
}

/// The display name of a link that is not made and leaves its name in the
/// line as text: the name as it stands there, but for its `$`, which are
/// characters here too (`display_name`).
fn name_left_as_text(shown: &str, mask: &mut CodeMask) -> String {
    display_name(shown, mask, false)
}

/// The display name `shown` of a wikilink, written for the site. `made`
/// tells whether it goes inside the `<a>` tag of a link that is made
/// (`link_text`) or stays in the line as text (`name_left_as_text`).
///
/// A `$` in the name is a character. Obsidian sets no formula in the display
/// name of a wikilink, so a formula goes out as its characters, each one
/// that Markdown could read as something else behind a backslash, and any
/// other `$` of the running text gets a backslash.
///
/// Where the name is code and where a formula is what `math::reading` finds
/// in the name read alone. A formula goes behind a mark (`CodeMask::keep`),
/// and so does the code of a link that is made: the passes that follow read
/// nothing in them, and `math::for_the_site` finds no `$` there that is not
/// a character.
fn display_name(shown: &str, mask: &mut CodeMask, made: bool) -> String {
    let reading = crate::math::reading(shown);
    // The code and the formulas of the name, in order. `true` for code.
    let mut set_apart: Vec<(std::ops::Range<usize>, bool)> = reading
        .code
        .iter()
        .map(|code| (code.clone(), true))
        .chain(reading.spans.iter().map(|span| (span.range.clone(), false)))
        .collect();
    set_apart.sort_by_key(|(range, _)| range.start);

    // The running text from `from` to `to`.
    let running = |from: usize, to: usize, mask: &CodeMask| {
        let mut text = String::with_capacity(to - from);
        let mut at = from;
        let dollars = reading.plain_dollars.iter().copied();
        for dollar in dollars.filter(|dollar| (from..to).contains(dollar)) {
            if !is_escaped(shown, dollar) {
                text.push_str(&shown[at..dollar]);
                text.push('\\');
                at = dollar;
            }
        }
        text.push_str(&shown[at..to]);
        if made {
            html_escape(&mask.restore(&text))
        } else {
            text
        }
    };

    let mut text = String::with_capacity(shown.len());
    let mut at = 0;
    for (range, is_code) in set_apart {
        // Code and formulas do not overlap. One that starts inside the one
        // before it is part of it.
        if range.start < at {
            continue;
        }
        text.push_str(&running(at, range.start, mask));
        let written = &shown[range.clone()];
        if !is_code {
            let characters = as_characters(&mask.restore(written));
            text.push_str(&mask.keep(characters));
        } else if made {
            let code = mask.restore(written);
            text.push_str(&mask.keep(code));
        } else {
            text.push_str(written);
        }
        at = range.end;
    }
    text.push_str(&running(at, shown.len(), mask));
    text
}

/// `text` for the site to show character by character: what HTML reads is
/// escaped the HTML way, and the rest of the ASCII punctuation gets a
/// backslash, which Markdown takes away again.
fn as_characters(text: &str) -> String {
    let mut written = String::with_capacity(text.len() * 2);
    for character in text.chars() {
        match character {
            '&' => written.push_str("&amp;"),
            '<' => written.push_str("&lt;"),
            '>' => written.push_str("&gt;"),
            '"' => written.push_str("&quot;"),
            _ => {
                if character.is_ascii_punctuation() {
                    written.push('\\');
                }
                written.push(character);
            }
        }
    }
    written
}

/// Anchor to a post, with a validated heading fragment or a block fragment.
/// `text` is the display name, ready for the tag (`link_text`), when the
/// link has one.
fn post_link(
    index: &VaultIndex,
    target_idx: usize,
    target_name: &str,
    heading_raw: Option<&str>,
    text: Option<String>,
) -> String {
    let slug = &index.posts[target_idx].slug;
    let place = place_in(index, target_idx, heading_raw, true);
    let href = format!("/posts/{slug}{}", place.fragment.as_deref().unwrap_or(""));
    let display = match text {
        Some(text) => text,
        // Block ref or invalid heading: show the note name only.
        None => std::iter::once(target_name)
            .chain(place.headings.iter().map(String::as_str))
            .map(html_escape)
            .collect::<Vec<_>>()
            .join(" &gt; "),
    };
    format!(r#"<a href="{href}">{display}</a>"#)
}

/// Anchor to a place in the note itself, `[[#Heading]]` or `[[#^block]]`.
/// `None` when the note has no such heading: the caller leaves plain text,
/// as for a link to a note that is not there. `alias_shown` is the display
/// name as it stands in the line (`link_text`).
fn own_link(
    index: &VaultIndex,
    own: usize,
    written: &str,
    alias_shown: Option<&str>,
    mask: &mut CodeMask,
) -> Option<String> {
    let place = place_in(index, own, Some(written), true);
    let href = place.fragment?;
    let display = match alias_shown {
        Some(alias) => link_text(alias, mask),
        None if place.headings.is_empty() => html_escape(written),
        None => place
            .headings
            .iter()
            .map(|heading| html_escape(heading))
            .collect::<Vec<_>>()
            .join(" &gt; "),
    };
    Some(format!(r#"<a href="{href}">{display}</a>"#))
}

/// Rewrite the Markdown links that name a note, `[text](Note.md)`, the way
/// `convert_wikilinks` rewrites `[[Note]]`:
/// - post → `<a href="/posts/<slug>#fragment">text</a>`;
/// - retired homepage note → `<a href="/">text</a>`;
/// - site page → the text alone;
/// - a `.md` path that names no published note → the text alone. Such an
///   address can lead nowhere on the site, and it would show the file name
///   of a note that is not published.
///
/// A destination with no extension is a note only if a note has that name;
/// otherwise the link is left as written, and so is every destination that
/// leaves the vault (`links::local`). A link to a heading of the note itself,
/// `[text](#Heading)`, gets the address the site gives that heading.
///
/// The link text stays Markdown: it is copied between the tags as written,
/// and the site's renderer reads it there as it would inside the brackets.
/// The anchor is an HTML tag, like the one a wikilink becomes, so the passes
/// and the pages that look for links to posts find both kinds.
fn convert_markdown_links(
    content: &str,
    index: &VaultIndex,
    own: usize,
    kinds: Option<&[EntryKind]>,
    mask: &CodeMask,
) -> String {
    use crate::links::Local;

    let kind_of = |idx: usize| kinds.map_or(EntryKind::Post, |k| k[idx]);
    let mut result = String::with_capacity(content.len());
    let mut at = 0;
    for link in crate::links::inline_links(content) {
        if link.range.start < at {
            continue;
        }
        let text = &content[link.text.clone()];
        // The destination and the title are looked up and written into a
        // tag, so they are taken as written.
        let dest = mask.restore(&link.dest);
        let title = mask.restore(&link.title);
        let anchor = |href: &str| {
            let title = match title.as_str() {
                "" => String::new(),
                title => format!(r#" title="{}""#, html_escape(title)),
            };
            format!(r#"<a href="{href}"{title}>{text}</a>"#)
        };

        let replacement = match crate::links::local(&dest) {
            None => None,
            Some(Local::Here(fragment)) => {
                // A block (`#^id`) already has its address. A heading has
                // the address the site makes from it; anything else is left.
                let place = place_in(index, own, Some(&fragment), false);
                place
                    .fragment
                    .filter(|href| !fragment.starts_with('^') && *href != dest)
                    .map(|href| anchor(&href))
            }
            Some(Local::File { path, fragment }) => match index.resolve_name(&path) {
                Some(target) => Some(match kind_of(target) {
                    EntryKind::SitePage => text.to_string(),
                    EntryKind::RetiredHomepage => anchor("/"),
                    EntryKind::Post => {
                        let place = place_in(index, target, fragment.as_deref(), true);
                        let slug = &index.posts[target].slug;
                        anchor(&format!(
                            "/posts/{slug}{}",
                            place.fragment.as_deref().unwrap_or("")
                        ))
                    }
                }),
                None if path.to_lowercase().ends_with(".md") => Some(text.to_string()),
                None => None,
            },
        };
        let Some(replacement) = replacement else {
            continue;
        };
        result.push_str(&content[at..link.range.start]);
        result.push_str(&replacement);
        at = link.range.end;
    }
    result.push_str(&content[at..]);
    result
}

/// Theme pair for dual-rendering diagrams (light + dark variants).
struct ThemePair {
    light: &'static str,
    dark: &'static str,
}

const D2_THEMES: ThemePair = ThemePair {
    light: "0",
    dark: "200",
};
const MERMAID_THEMES: ThemePair = ThemePair {
    light: "default",
    dark: "dark",
};

/// Render D2, Typst, and Mermaid fenced code blocks to HTML.
///
/// D2 supports an optional format specifier in the info string (e.g. `` ```d2 png ``):
/// - `svg` (default) — dual-rendered light + dark, inline or asset file
/// - `png` / `gif`  — single render, always written to asset file, `<img>` tag
/// - `pdf` / `pptx` — single render, written to asset file, `<a download>` link
/// - `txt` / `ascii` — single render, wrapped in `<pre>` block
///
/// Every diagram language also accepts a `caption="…"` parameter, which
/// becomes the diagram's `<figcaption>` (e.g. `` ```d2 caption="그림 1. 흐름." ``).
///
/// Mermaid and Typst ignore the format specifier. Rendered files go to
/// `assets.dir` and their URLs use `assets.url`, so a site page's diagrams
/// live under `assets/pages/` like its images.
///
/// A diagram fence shown inside another code block, as an example of how to
/// write one, is code and is not rendered: `mask` has taken it out.
fn render_diagram_blocks(
    content: &str,
    slug: &str,
    assets: &AssetTarget<'_>,
    mask: &CodeMask,
) -> String {
    render_diagram_blocks_with(content, slug, assets, mask, render_diagram_fence)
}

/// Render diagram fences, with the renderer of one fence injected so the
/// fence handling can be tested without the D2, Mermaid, and Typst binaries.
///
/// A fence may sit in a quote, a callout or a list item. The quote markers
/// and the indentation in front of it are kept in front of every line of
/// what the diagram becomes, so the diagram stays in that block.
///
/// What a diagram becomes is HTML, and a Markdown reader takes the lines
/// that follow HTML, up to the next blank line, as more of that HTML. A line
/// of text that follows a fence directly is therefore set apart by a blank
/// line, the paragraph of its own that it was below the fence.
fn render_diagram_blocks_with<F>(
    content: &str,
    slug: &str,
    assets: &AssetTarget<'_>,
    mask: &CodeMask,
    mut render: F,
) -> String
where
    F: FnMut(&str, &str, Option<&str>, usize, &str, &AssetTarget<'_>) -> String,
{
    let lines: Vec<&str> = content.split('\n').collect();
    let mut result: Vec<String> = Vec::with_capacity(lines.len());
    let mut counter = 0;
    let mut at = 0;

    while at < lines.len() {
        let Some(fence) = diagram_fence(&lines, at, mask) else {
            result.push(lines[at].to_string());
            at += 1;
            continue;
        };
        counter += 1;

        let rendered = render(
            fence.lang,
            &fence.source,
            fence.info.format.as_deref(),
            counter,
            slug,
            assets,
        );
        let rendered = match fence.info.caption {
            Some(caption) if !is_render_fallback(&rendered) => {
                figure_with_caption(&rendered, &caption)
            }
            _ => rendered,
        };
        for line in rendered.split('\n') {
            result.push(format!("{}{line}", fence.prefix).trim_end().to_string());
        }
        at = fence.last + 1;
        if lines
            .get(at)
            .is_some_and(|next| goes_on_in_the_same_block(next, fence.prefix))
        {
            result.push(fence.prefix.trim_end().to_string());
        }
    }

    result.join("\n")
}

/// One diagram fence found in the lines of a note.
struct DiagramFence<'a> {
    /// The quote markers and the indentation in front of the opening fence.
    prefix: &'a str,
    lang: &'a str,
    info: FenceInfo,
    /// The diagram's source as written, one `\n` after every line.
    source: String,
    /// The line that holds the closing fence.
    last: usize,
}

/// The diagram fence that opens on line `at`, if one does and it is closed.
///
/// `lines` are the lines of a note whose code `mask` has taken out. The
/// lines of a code block stand there as marks, each behind the quote markers
/// and the indentation of its block, and only the fence lines are left to
/// read. So the lines of this fence are the marks that follow it, and a line
/// of plain text ends the search: the fence was not closed in its block. At
/// the top of a note any line counts, as it did when this pass looked for
/// the next line of backticks: a fence between the lines of an HTML block is
/// no code block to the parser, and its lines carry no marks.
fn diagram_fence<'a>(lines: &[&'a str], at: usize, mask: &CodeMask) -> Option<DiagramFence<'a>> {
    let caps = DIAGRAM_FENCE_RE.captures(lines[at])?;
    let prefix = caps.get(1)?.as_str();
    let lang = caps.get(2)?.as_str();
    // The caption goes into HTML and the source to the renderer, so both are
    // read as written. An info string the preprocessor does not own leaves
    // the fence the code block it was.
    let info = parse_fence_info(&mask.restore(caps.get(3)?.as_str()))?;

    let depth = quote_depth(prefix);
    let mut source = String::new();
    for (offset, line) in lines[at + 1..].iter().enumerate() {
        if closes_a_fence(line, depth) {
            return Some(DiagramFence {
                prefix,
                lang,
                info,
                source,
                last: at + 1 + offset,
            });
        }
        let code = match line.find(crate::code::MASK_OPEN) {
            _ if prefix.is_empty() => line,
            Some(mark) if is_a_line_of_code(line, mark, depth) => line[mark..].trim_end(),
            None if is_blank_in_a_quote(line, depth) => "",
            _ => return None,
        };
        source.push_str(&mask.restore(code));
        source.push('\n');
    }
    None
}

/// How many quote markers stand at the start of `line`.
fn quote_depth(line: &str) -> usize {
    line.chars()
        .take_while(|c| matches!(c, ' ' | '\t' | '>'))
        .filter(|c| *c == '>')
        .count()
}

/// A closing fence of a block opened `depth` quotes deep: backticks and
/// nothing else, as deep in quotes as the opening fence.
fn closes_a_fence(line: &str, depth: usize) -> bool {
    let fence = line.trim_start_matches([' ', '\t', '>']).trim_end();
    fence.len() >= 3 && fence.bytes().all(|b| b == b'`') && quote_depth(line) == depth
}

/// A line of a code block `depth` quotes deep, in a text whose code has been
/// taken out: one mark, behind nothing but the quote markers and the
/// indentation of the block. A line of a paragraph may hold a mark too, for
/// a code span, but there the mark stands among words.
fn is_a_line_of_code(line: &str, mark: usize, depth: usize) -> bool {
    let (front, code) = line.split_at(mark);
    let code = code.trim_end();
    front.chars().all(|c| matches!(c, ' ' | '\t' | '>'))
        && quote_depth(front) == depth
        && code.ends_with(crate::code::MASK_CLOSE)
        && code.matches(crate::code::MASK_OPEN).count() == 1
}

/// An empty line of code in a block `depth` quotes deep: nothing but the
/// quote markers. A line without them ends a quote, and its code with it.
fn is_blank_in_a_quote(line: &str, depth: usize) -> bool {
    line.trim_start_matches([' ', '\t', '>'])
        .trim_end()
        .is_empty()
        && quote_depth(line) == depth
}

/// Whether `next`, the line below a closing fence, is text of the block the
/// fence sits in: as deep in quotes, and behind the same indentation when
/// the block is a list item. A line that leaves the block, the next list
/// item for one, needs no blank line and gets none, which would loosen the
/// list.
fn goes_on_in_the_same_block(next: &str, prefix: &str) -> bool {
    let text = next.trim_start_matches([' ', '\t', '>']);
    if text.trim_end().is_empty() || quote_depth(next) != quote_depth(prefix) {
        return false;
    }
    quote_depth(prefix) > 0 || next.starts_with(prefix)
}

/// Render one diagram fence: the language, its source, the optional format
/// word, the diagram's number in the note, and the note's slug.
fn render_diagram_fence(
    lang: &str,
    source: &str,
    format: Option<&str>,
    counter: usize,
    slug: &str,
    assets: &AssetTarget<'_>,
) -> String {
    use crate::d2::D2Format;
    let fmt_str = format.unwrap_or("svg");

    match lang {
        "d2" => {
            let format = D2Format::parse_format(fmt_str);
            match format {
                D2Format::Svg => render_themed_diagram(
                    lang,
                    source,
                    slug,
                    counter,
                    assets,
                    &D2_THEMES,
                    |src, theme| crate::d2::render_d2(src, theme, None),
                ),
                _ if format.is_text_art() => render_d2_text(source, slug, counter, format),
                _ => {
                    // Binary or download formats (png, gif, pdf, pptx)
                    render_d2_binary(source, slug, counter, assets, format)
                }
            }
        }
        "mermaid" => render_themed_diagram(
            lang,
            source,
            slug,
            counter,
            assets,
            &MERMAID_THEMES,
            |src, theme| crate::mermaid::render_mermaid(src, theme),
        ),
        "typst" => render_single_diagram(lang, source, slug, counter, assets, |src| {
            crate::typst_render::render_typst(src)
        }),
        _ => format!("```{lang}\n{source}```"),
    }
}

/// Wrap a rendered diagram in a figure that carries the fence's caption.
///
/// The figure reuses the site's image-figure class, so one caption style
/// covers images and diagrams.
fn figure_with_caption(html: &str, caption: &str) -> String {
    format!(
        r#"<figure class="image-figure diagram-figure">{html}<figcaption>{}</figcaption></figure>"#,
        html_escape(caption)
    )
}

/// True when a diagram render fell back to the source code or an error
/// comment. A caption belongs to a rendered diagram, not to that fallback.
fn is_render_fallback(html: &str) -> bool {
    html.starts_with("```") || html.starts_with("<!--")
}

/// Render a D2 diagram to a binary format (png, gif, pdf, pptx).
/// Always writes to an asset file. PNG/GIF become `<img>` tags; PDF/PPTX become download links.
fn render_d2_binary(
    source: &str,
    slug: &str,
    counter: usize,
    assets: &AssetTarget<'_>,
    format: crate::d2::D2Format,
) -> String {
    let url = assets.url;
    match crate::d2::render_d2_bytes(source, format, None, None) {
        Ok(bytes) => {
            let ext = format.extension();
            let filename = format!("{slug}-d2-{counter}.{ext}");

            if let Some(dir) = assets.dir {
                let path = dir.join(&filename);
                if let Err(e) = std::fs::write(&path, &bytes) {
                    warnings::warn(
                        Kind::Diagram,
                        format_args!("warning: failed to write {}: {e}", path.display()),
                    );
                    return format!("<!-- d2 {ext} render failed: {e} -->");
                }
            }

            match format {
                crate::d2::D2Format::Pdf | crate::d2::D2Format::Pptx => {
                    let label = ext.to_uppercase();
                    format!(
                        r#"<a href="{url}/{filename}" download class="diagram-download">{label} 다운로드</a>"#
                    )
                }
                _ => {
                    format!(r#"<img src="{url}/{filename}" class="diagram diagram-d2" alt="" />"#)
                }
            }
        }
        Err(e) => {
            warnings::warn(
                Kind::Diagram,
                format_args!("warning: d2 {format:?} rendering failed for {slug}: {e}"),
            );
            format!("```d2\n{source}```")
        }
    }
}

/// Render a D2 diagram to ASCII/text art and wrap in a `<pre>` block.
fn render_d2_text(source: &str, slug: &str, counter: usize, format: crate::d2::D2Format) -> String {
    match crate::d2::render_d2_bytes(source, format, None, None) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => format!(
                r#"<pre class="diagram diagram-d2-ascii">{}</pre>"#,
                html_escape(&text)
            ),
            Err(e) => {
                warnings::warn(
                    Kind::Diagram,
                    format_args!("warning: d2 ascii output was not UTF-8 for {slug}: {e}"),
                );
                "<!-- d2 ascii render failed: not UTF-8 -->".to_string()
            }
        },
        Err(e) => {
            warnings::warn(
                Kind::Diagram,
                format_args!("warning: d2 text rendering failed for {slug}-{counter}: {e}"),
            );
            format!("```d2\n{source}```")
        }
    }
}

/// Render a diagram once (no theming). Used for Typst.
fn render_single_diagram(
    lang: &str,
    source: &str,
    slug: &str,
    counter: usize,
    assets: &AssetTarget<'_>,
    render_fn: impl Fn(&str) -> anyhow::Result<String>,
) -> String {
    let url = assets.url;
    match render_fn(source) {
        Ok(svg) => {
            if let Some(dir) = assets.dir {
                let filename = format!("{slug}-{lang}-{counter}.svg");
                let path = dir.join(&filename);
                if let Err(e) = std::fs::write(&path, &svg) {
                    warnings::warn(
                        Kind::Diagram,
                        format_args!("warning: failed to write {}: {e}", path.display()),
                    );
                    return format!("<!-- {lang} render failed: {e} -->");
                }
                format!(r#"<img src="{url}/{filename}" class="diagram diagram-{lang}" alt="" />"#)
            } else {
                format!(r#"<div class="diagram diagram-{lang}">{svg}</div>"#)
            }
        }
        Err(e) => {
            warnings::warn(
                Kind::Diagram,
                format_args!("warning: {lang} rendering failed for {slug}: {e}"),
            );
            format!("```{lang}\n{source}```")
        }
    }
}

/// Render a diagram twice (light + dark), wrap in theme-gated markup.
/// Count of diagrams that failed to render during this run.
///
/// A failed diagram is a content defect, not a cosmetic one: the page ships
/// without the picture it was written around. Rendering still falls back so the
/// operator can see what was produced, but the count makes the run
/// unmistakably unsuccessful — 65 failures once reached production behind a
/// green build because these were warnings and nothing else.
/// Each failure is kept with its language and post, so the run's final error
/// can name them: a bare count once sent a D2 syntax error to the Mermaid
/// browser hint, which the failure had nothing to do with.
static DIAGRAM_FAILURES: Mutex<Vec<DiagramFailure>> = Mutex::new(Vec::new());

/// One diagram that did not render: its fence language and its post's slug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramFailure {
    pub lang: String,
    pub slug: String,
}

fn failures_lock() -> std::sync::MutexGuard<'static, Vec<DiagramFailure>> {
    // A poisoned lock still holds a usable list; losing failures would let a
    // broken run report success.
    DIAGRAM_FAILURES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn record_diagram_failure(lang: &str, slug: &str) {
    failures_lock().push(DiagramFailure {
        lang: lang.to_string(),
        slug: slug.to_string(),
    });
}

/// Every diagram render that failed during this run, in the order they failed.
pub fn diagram_failures() -> Vec<DiagramFailure> {
    failures_lock().clone()
}

/// How many diagram renders failed. Zero means every diagram was produced.
pub fn diagram_failure_count() -> usize {
    failures_lock().len()
}

/// The run's final error: which diagrams failed, plus the browser hint only
/// when a Mermaid diagram is among them (mmdc renders through Chrome; D2 and
/// the other renderers do not, so their failures are source errors).
pub fn diagram_failure_message(failures: &[DiagramFailure]) -> String {
    let listed: Vec<String> = failures
        .iter()
        .map(|failure| format!("  - {} diagram in {}", failure.lang, failure.slug))
        .collect();
    let mut message = format!(
        "{} diagram render(s) failed; output is incomplete and must not be published. \
         The warnings above give each renderer's error.\n{}",
        failures.len(),
        listed.join("\n")
    );
    if failures.iter().any(|failure| failure.lang == "mermaid") {
        message.push_str(
            "\nmmdc needs a browser: set PUPPETEER_EXECUTABLE_PATH, or run \
             `npx puppeteer browsers install chrome-headless-shell`.",
        );
    }
    message
}

/// Resets the list. Test-only: the list is process-global, so tests that
/// assert on it must not inherit another test's failures.
#[cfg(test)]
pub fn reset_diagram_failures() {
    failures_lock().clear();
}

fn render_themed_diagram(
    lang: &str,
    source: &str,
    slug: &str,
    counter: usize,
    assets: &AssetTarget<'_>,
    themes: &ThemePair,
    render_fn: impl Fn(&str, &str) -> anyhow::Result<String>,
) -> String {
    let url = assets.url;
    let light_result = render_fn(source, themes.light);
    let dark_result = render_fn(source, themes.dark);

    // If both fail, fall back to source code
    if let (Err(e), Err(_)) = (&light_result, &dark_result) {
        warnings::warn(
            Kind::Diagram,
            format_args!("warning: {lang} rendering failed for {slug}: {e}"),
        );
        record_diagram_failure(lang, slug);
        return format!("```{lang}\n{source}```");
    }

    let mut parts = Vec::new();

    for (variant, result) in [("light", light_result), ("dark", dark_result)] {
        match result {
            Ok(svg) => {
                if let Some(dir) = assets.dir {
                    let filename = format!("{slug}-{lang}-{counter}-{variant}.svg");
                    let path = dir.join(&filename);
                    if let Err(e) = std::fs::write(&path, &svg) {
                        warnings::warn(
                            Kind::Diagram,
                            format_args!("warning: failed to write {}: {e}", path.display()),
                        );
                        continue;
                    }
                    parts.push(format!(
                        r#"<img src="{url}/{filename}" class="diagram diagram-{lang} diagram-{variant}" alt="" />"#
                    ));
                } else {
                    parts.push(format!(
                        r#"<div class="diagram diagram-{lang} diagram-{variant}">{svg}</div>"#
                    ));
                }
            }
            Err(e) => {
                warnings::warn(
                    Kind::Diagram,
                    format_args!(
                        "warning: {lang} {variant} theme rendering failed for {slug}: {e}"
                    ),
                );
                record_diagram_failure(lang, slug);
            }
        }
    }

    format!(
        r#"<div class="diagram-container">{}</div>"#,
        parts.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No asset folder: diagrams render inline.
    const INLINE: AssetTarget<'static> = AssetTarget {
        dir: None,
        url: POST_ASSET_URL,
    };

    /// A mask that holds one piece of code, and the mark that stands for it.
    /// The code closes an attribute and opens a tag, which is what it would
    /// do if it came back inside one.
    fn hidden_code() -> (CodeMask, String) {
        let mut mask = CodeMask::default();
        let mark = mask.hide("`\"><script>`");
        assert_eq!(mark.chars().count(), 3, "one mark: {mark:?}");
        (mask, mark)
    }

    const CODE_AS_TEXT: &str = "`&quot;&gt;&lt;script&gt;`";

    /// An index of one post titled `Target`, with the slug `target`.
    fn index_with_target() -> VaultIndex {
        let post = crate::types::PostMeta {
            slug: "target".to_string(),
            title: "Target".to_string(),
            file_path: std::path::PathBuf::from("vault/Target.md"),
            tags: vec![],
            created: None,
            published: None,
            updated: None,
            is_hub: false,
            hub_parent: None,
            description: None,
            visibility: None,
            source: crate::types::NoteSource::Notes,
            source_root: std::path::PathBuf::from("vault"),
            raw_content: String::new(),
        };
        VaultIndex {
            posts: vec![post],
            slug_map: [("target".to_string(), 0)].into(),
            name_map: [("Target".to_string(), 0)].into(),
            heading_map: [("Target".to_string(), Vec::new())].into(),
            block_map: [("Target".to_string(), Default::default())].into(),
            drafts: Vec::new(),
        }
    }

    // A pass may match text that holds code: a caption, an alias, a title.
    // What it writes into a tag is that text as written, escaped, never the
    // mark, so the code cannot come back as markup. An image is written as
    // Markdown: there its text gets a backslash before every punctuation
    // mark and its address a percent sign, so neither starts anything.

    #[test]
    fn test_code_in_an_image_caption_is_written_as_text_of_the_image() {
        let (mask, mark) = hidden_code();
        let (content, _) =
            convert_image_embeds(&format!("![[a.png|{mark}]]"), POST_ASSET_URL, &mask);
        assert_eq!(
            mask.restore(&content),
            r#"![\`\"\>\<script\>\`](/assets/a.png)"#
        );
    }

    #[test]
    fn test_code_in_an_image_name_is_written_into_the_address_with_percent_signs() {
        let (mask, mark) = hidden_code();
        let (content, images) =
            convert_image_embeds(&format!("![[a{mark}.png]]"), POST_ASSET_URL, &mask);
        assert_eq!(
            mask.restore(&content),
            "![](/assets/a%60%22%3E%3Cscript%3E%60.png)"
        );
        assert_eq!(images, ["a`\"><script>`.png"]);
    }

    #[test]
    fn test_code_in_a_link_is_escaped_into_the_anchor() {
        let (mut mask, mark) = hidden_code();
        let index = index_with_target();
        let content = convert_wikilinks(
            &format!("[[Target|{mark}]] and [[Target#^{mark}]]"),
            &index,
            0,
            None,
            &mut mask,
        );
        assert_eq!(
            mask.restore(&content),
            format!(
                r#"<a href="/posts/target">{CODE_AS_TEXT}</a> and <a href="/posts/target#^{CODE_AS_TEXT}">Target</a>"#
            )
        );
    }

    #[test]
    fn test_a_link_that_is_not_made_leaves_its_text_where_it_stood() {
        let (mut mask, mark) = hidden_code();
        let index = index_with_target();
        let content = convert_wikilinks(
            &format!("[[Missing|see {mark}]]"),
            &index,
            0,
            None,
            &mut mask,
        );
        assert_eq!(content, format!("see {mark}"));
    }

    // Which note a link names, and which place in it.

    /// Two posts. `Target Note` (index 0) lies in the folder `Sub` and has
    /// the headings `Section One` and `Sub Section`; `Own` (index 1) has the
    /// heading `Local Heading`.
    fn index_with_headings() -> VaultIndex {
        let post = |slug: &str, title: &str, path: &str| crate::types::PostMeta {
            slug: slug.to_string(),
            title: title.to_string(),
            file_path: std::path::PathBuf::from(path),
            tags: vec![],
            created: None,
            published: None,
            updated: None,
            is_hub: false,
            hub_parent: None,
            description: None,
            visibility: None,
            source: crate::types::NoteSource::Notes,
            source_root: std::path::PathBuf::from("vault"),
            raw_content: String::new(),
        };
        VaultIndex {
            posts: vec![
                post("target-note", "Target Note", "vault/Sub/Target Note.md"),
                post("own", "Own", "vault/Own.md"),
            ],
            slug_map: [("target-note".to_string(), 0), ("own".to_string(), 1)].into(),
            name_map: [("Target Note".to_string(), 0), ("Own".to_string(), 1)].into(),
            heading_map: [
                (
                    "Target Note".to_string(),
                    vec!["section-one".to_string(), "sub-section".to_string()],
                ),
                ("Own".to_string(), vec!["local-heading".to_string()]),
            ]
            .into(),
            block_map: [
                ("Target Note".to_string(), Default::default()),
                ("Own".to_string(), Default::default()),
            ]
            .into(),
            drafts: Vec::new(),
        }
    }

    /// The wikilink pass over a line of the note `Own`, no code in it.
    fn wikilinks(line: &str) -> String {
        let mut mask = CodeMask::default();
        let written = convert_wikilinks(line, &index_with_headings(), 1, None, &mut mask);
        mask.restore(&written)
    }

    /// The Markdown link pass over a text of the note `Own`, no code in it.
    fn markdown_links(text: &str) -> String {
        convert_markdown_links(text, &index_with_headings(), 1, None, &CodeMask::default())
    }

    #[test]
    fn test_wikilink_names_a_note_with_extension_folder_or_other_case() {
        let link = r#"<a href="/posts/target-note">"#;
        assert_eq!(
            wikilinks("[[Target Note.md]]"),
            format!("{link}Target Note.md</a>")
        );
        assert_eq!(
            wikilinks("[[Sub/Target Note]]"),
            format!("{link}Sub/Target Note</a>")
        );
        assert_eq!(
            wikilinks("[[target note]]"),
            format!("{link}target note</a>")
        );
        assert_eq!(wikilinks("[[Other/Target Note]]"), "Other/Target Note");
    }

    #[test]
    fn test_wikilink_follows_a_chain_of_headings_to_the_last_one() {
        assert_eq!(
            wikilinks("[[Target Note#Section One#Sub Section]]"),
            r#"<a href="/posts/target-note#sub-section">Target Note &gt; Section One &gt; Sub Section</a>"#
        );
        assert_eq!(
            wikilinks("[[Target Note#Section One]]"),
            r#"<a href="/posts/target-note#section-one">Target Note &gt; Section One</a>"#
        );
        // A heading that the note does not have: the note alone.
        assert_eq!(
            wikilinks("[[Target Note#Section One#Nowhere]]"),
            r#"<a href="/posts/target-note">Target Note</a>"#
        );
    }

    #[test]
    fn test_wikilink_without_a_target_names_a_place_in_the_note_itself() {
        assert_eq!(
            wikilinks("[[#Local Heading]]"),
            r##"<a href="#local-heading">Local Heading</a>"##
        );
        assert_eq!(
            wikilinks("[[#Local Heading|여기]]"),
            r##"<a href="#local-heading">여기</a>"##
        );
        assert_eq!(
            wikilinks("[[#^local-block]]"),
            r##"<a href="#^local-block">^local-block</a>"##
        );
        // A heading of another note is not a heading of this one.
        assert_eq!(wikilinks("[[#Section One]]"), "Section One");
        assert_eq!(wikilinks("[[#Section One|이름]]"), "이름");
    }

    #[test]
    fn test_wikilink_with_neither_target_nor_place_stays_as_written() {
        assert_eq!(wikilinks("[[]] 와 [[|이름]]"), "[[]] 와 [[|이름]]");
    }

    #[test]
    fn test_wikilink_alias_in_a_table_is_written_with_a_backslash() {
        assert_eq!(
            wikilinks(r"| [[Target Note\|표 안 이름]] |"),
            r#"| <a href="/posts/target-note">표 안 이름</a> |"#
        );
    }

    // The display name of a link that is made (`link_text`).

    #[test]
    fn test_code_in_a_display_name_goes_out_as_written() {
        let link = r#"<a href="/posts/target-note">"#;
        assert_eq!(
            wikilinks("[[Target Note|`a < b` 보기]]"),
            format!("{link}`a < b` 보기</a>")
        );
        // The text around the code is escaped for HTML as before.
        assert_eq!(
            wikilinks("[[Target Note|a < b 와 `x & y`]]"),
            format!("{link}a &lt; b 와 `x & y`</a>")
        );
        // A link to a place in the note itself.
        assert_eq!(
            wikilinks("[[#Local Heading|`<b>` 쓰는 법]]"),
            r##"<a href="#local-heading">`<b>` 쓰는 법</a>"##
        );
    }

    #[test]
    fn test_a_dollar_in_a_display_name_is_a_character() {
        let link = r#"<a href="/posts/target-note">"#;
        // A formula goes out as its characters, each one that Markdown
        // could read behind a backslash.
        assert_eq!(
            wikilinks(r"[[Target Note|넓이 $\pi r^2$]]"),
            format!(r"{link}넓이 \$\\pi r\^2\$</a>")
        );
        assert_eq!(
            wikilinks("[[Target Note|$a < b$ 와 $$x*y$$]]"),
            format!(r"{link}\$a &lt; b\$ 와 \$\$x\*y\$\$</a>")
        );
        // A `$` that opens no formula.
        assert_eq!(
            wikilinks("[[Target Note|가격 $5]]"),
            format!(r"{link}가격 \$5</a>")
        );
        // One that has its backslash keeps the one.
        assert_eq!(
            wikilinks(r"[[Target Note|가격 \$5]]"),
            format!(r"{link}가격 \$5</a>")
        );
        // Code keeps its `$`.
        assert_eq!(
            wikilinks("[[Target Note|`$HOME` 과 $x$]]"),
            format!(r"{link}`$HOME` 과 \$x\$</a>")
        );
    }

    #[test]
    fn test_a_dollar_in_the_name_that_a_link_leaves_as_text_is_a_character() {
        // A note that is not there, and a heading that this note does not
        // have. The rest of the name stays as it stands in the line.
        assert_eq!(
            wikilinks("[[Nowhere|`a < b` 와 $x$ & 가격 $5]]"),
            r"`a < b` 와 \$x\$ & 가격 \$5"
        );
        assert_eq!(wikilinks("[[#Section One|이름 $x$]]"), r"이름 \$x\$");
        // Without a display name the name of the note stays as written.
        assert_eq!(wikilinks("[[가격 $5 노트]]"), "가격 $5 노트");
    }

    #[test]
    fn test_as_characters_puts_a_backslash_before_what_markdown_reads() {
        assert_eq!(as_characters("$a_1*b$"), r"\$a\_1\*b\$");
        assert_eq!(as_characters(r"\pi `x` [y](z)"), r"\\pi \`x\` \[y\]\(z\)");
        assert_eq!(
            as_characters("a < b & \"c\" > d"),
            "a &lt; b &amp; &quot;c&quot; &gt; d"
        );
        assert_eq!(as_characters("가 나 12"), "가 나 12");
    }

    #[test]
    fn test_markdown_link_to_a_note_becomes_an_anchor_to_its_post() {
        let link = r#"<a href="/posts/target-note">표시 글</a>"#;
        assert_eq!(markdown_links("[표시 글](Target%20Note.md)"), link);
        assert_eq!(markdown_links("[표시 글](<Target Note.md>)"), link);
        assert_eq!(markdown_links("[표시 글](Target%20Note)"), link);
        assert_eq!(markdown_links("[표시 글](Sub/Target%20Note.md)"), link);
        assert_eq!(markdown_links("[표시 글](../Sub/target%20note.MD)"), link);
        assert_eq!(
            markdown_links("앞 [하나](Target%20Note.md), [둘](Own.md) 뒤"),
            r#"앞 <a href="/posts/target-note">하나</a>, <a href="/posts/own">둘</a> 뒤"#
        );
    }

    #[test]
    fn test_markdown_link_carries_its_heading_block_and_title() {
        assert_eq!(
            markdown_links("[글](Target%20Note.md#Section%20One)"),
            r#"<a href="/posts/target-note#section-one">글</a>"#
        );
        assert_eq!(
            markdown_links("[글](Target%20Note.md#^para-one)"),
            r#"<a href="/posts/target-note#^para-one">글</a>"#
        );
        assert_eq!(
            markdown_links("[글](Target%20Note.md#Nowhere)"),
            r#"<a href="/posts/target-note">글</a>"#
        );
        assert_eq!(
            markdown_links(r#"[글](Target%20Note.md "제목 <1>")"#),
            r#"<a href="/posts/target-note" title="제목 &lt;1&gt;">글</a>"#
        );
    }

    #[test]
    fn test_markdown_link_text_stays_markdown() {
        assert_eq!(
            markdown_links("[**굵게** 와 [괄호]](Target%20Note.md)"),
            r#"<a href="/posts/target-note">**굵게** 와 [괄호]</a>"#
        );
        assert_eq!(
            markdown_links("[![그림](/assets/a.png)](Target%20Note.md)"),
            r#"<a href="/posts/target-note">![그림](/assets/a.png)</a>"#
        );
    }

    #[test]
    fn test_markdown_link_to_a_note_that_is_not_published_leaves_its_text() {
        assert_eq!(
            markdown_links("앞 [표시 글](Private%20Note.md) 뒤"),
            "앞 표시 글 뒤"
        );
        assert_eq!(
            markdown_links("[표시 글](Other/Target%20Note.md)"),
            "표시 글"
        );
    }

    #[test]
    fn test_markdown_link_that_names_no_note_is_left_as_written() {
        for text in [
            "[글](https://example.com/Target%20Note.md)",
            "[글](mailto:a@example.com)",
            "[글](/about)",
            "[글](no-such-name)",
            "[글](figure.png)",
            "[글](#^local-block)",
            "[글](#no-such-heading)",
            "[글](#local-heading)",
            "![그림](Target%20Note.md)",
            "`[글](Target%20Note.md)`",
            "[글][ref]\n\n[ref]: Target%20Note.md",
        ] {
            assert_eq!(markdown_links(text), text);
        }
    }

    #[test]
    fn test_markdown_link_to_a_heading_of_the_note_itself_gets_its_address() {
        assert_eq!(
            markdown_links("[여기](#Local%20Heading)"),
            r##"<a href="#local-heading">여기</a>"##
        );
        assert_eq!(
            markdown_links("[여기](<#Local Heading>)"),
            r##"<a href="#local-heading">여기</a>"##
        );
    }

    #[test]
    fn test_markdown_link_by_kind_of_note() {
        let index = index_with_headings();
        let pass = |kinds: [EntryKind; 2]| {
            convert_markdown_links(
                "[글](Target%20Note.md#Section%20One)",
                &index,
                1,
                Some(&kinds),
                &CodeMask::default(),
            )
        };
        assert_eq!(
            pass([EntryKind::Post, EntryKind::Post]),
            r#"<a href="/posts/target-note#section-one">글</a>"#
        );
        assert_eq!(pass([EntryKind::SitePage, EntryKind::Post]), "글");
        assert_eq!(
            pass([EntryKind::RetiredHomepage, EntryKind::Post]),
            r#"<a href="/">글</a>"#
        );
    }

    #[test]
    fn test_code_in_a_markdown_link_is_escaped_into_the_anchor() {
        let (mask, mark) = hidden_code();
        let index = index_with_headings();
        let content = convert_markdown_links(
            &format!("[see {mark}](<Target Note.md#^{mark}> \"{mark}\")"),
            &index,
            1,
            None,
            &mask,
        );
        assert_eq!(
            mask.restore(&content),
            format!(
                r#"<a href="/posts/target-note#^{CODE_AS_TEXT}" title="{CODE_AS_TEXT}">see `"><script>`</a>"#
            )
        );
    }

    #[test]
    fn test_links_to_this_note_are_spelled_out_before_the_text_is_embedded() {
        let index = index_with_headings();
        assert_eq!(
            links_from("[[#Section One]] 과 [[#^para-one|이름]]", &index, 0),
            "[[Target Note#Section One]] 과 [[Target Note#^para-one|이름]]"
        );
        assert_eq!(
            links_from("[여기](#Section%20One) 와 [저기](Own.md)", &index, 0),
            "[여기](<Target Note.md#Section%20One>) 와 [저기](Own.md)"
        );
        // A spelling other than the plain one is left alone.
        let titled = r##"[여기](#Section%20One "제목")"##;
        assert_eq!(links_from(titled, &index, 0), titled);
    }

    /// `(name, block, heading)` of each embed of a note on `line`.
    fn embeds_on(line: &str) -> Vec<(Option<&str>, Option<&str>, Option<&str>)> {
        note_embeds(line)
            .into_iter()
            .map(|embed| (embed.name, embed.block, embed.heading))
            .collect()
    }

    #[test]
    fn test_the_embeds_of_notes_on_a_line() {
        assert_eq!(
            embeds_on("앞 ![[Note]] 과 ![[ Note #Heading ]] 과 ![[Note#^b-1]] 뒤"),
            [
                (Some("Note"), None, None),
                (Some("Note"), None, Some("Heading")),
                (Some("Note"), Some("b-1"), None),
            ]
        );
        // Without a name: a part of the note the embed is written in.
        assert_eq!(
            embeds_on("![[#^b-1]] 과 ![[Note]] 과 ![[#제목 하나]]"),
            [
                (None, Some("b-1"), None),
                (Some("Note"), None, None),
                (None, None, Some("제목 하나")),
            ]
        );
        // Not embeds: a link, an embed without a name and without a part.
        assert!(embeds_on("[[Note]] 과 [[#제목]] 과 ![[]] 과 ![[#]]").is_empty());
        // Each embed says where it stands.
        let line = "한글 ![[Note]]";
        let embeds = note_embeds(line);
        assert_eq!(&line[embeds[0].range.clone()], "![[Note]]");
    }

    /// `(name, block, heading, bar)` of each embed of a note on `line`.
    fn barred_embeds_on(line: &str) -> Vec<(Option<&str>, Option<&str>, Option<&str>, &str)> {
        note_embeds(line)
            .into_iter()
            .map(|embed| (embed.name, embed.block, embed.heading, embed.bar))
            .collect()
    }

    #[test]
    fn test_an_embed_is_read_in_front_of_its_bar() {
        assert_eq!(
            barred_embeds_on("![[Note|글]] 과 ![[ Note #Heading |글]] 과 ![[Note#^b-1|글]]"),
            [
                (Some("Note"), None, None, "|글"),
                (Some("Note"), None, Some("Heading"), "|글"),
                (Some("Note"), Some("b-1"), None, "|글"),
            ]
        );
        // Without a name: a part of the note the embed is written in.
        assert_eq!(
            barred_embeds_on("![[#^b-1|글]] 과 ![[#제목 하나|글]]"),
            [
                (None, Some("b-1"), None, "|글"),
                (None, None, Some("제목 하나"), "|글"),
            ]
        );
        // The first bar ends the name. What follows it is words, whatever
        // it holds.
        assert_eq!(
            barred_embeds_on("![[Note|글#제목]] 과 ![[Note|하나|둘]] 과 ![[Note|]]"),
            [
                (Some("Note"), None, None, "|글#제목"),
                (Some("Note"), None, None, "|하나|둘"),
                (Some("Note"), None, None, "|"),
            ]
        );
        // In a table the bar carries a backslash, which is part of the bar.
        assert_eq!(
            barred_embeds_on("| ![[Note\\|글]] | ![[Note#제목\\|글]] |"),
            [
                (Some("Note"), None, None, "\\|글"),
                (Some("Note"), None, Some("제목"), "\\|글"),
            ]
        );
        // An id holds letters, digits and `-`. Anything else after `^` is a
        // heading, as without a bar.
        assert_eq!(
            barred_embeds_on("![[Note#^한글|글]]"),
            [(Some("Note"), None, Some("^한글"), "|글")]
        );
        // Without a bar nothing changes.
        assert_eq!(
            barred_embeds_on("![[Note]] 과 ![[Note#Heading]]"),
            [
                (Some("Note"), None, None, ""),
                (Some("Note"), None, Some("Heading"), ""),
            ]
        );
        // Each embed says where it stands, bar and words included.
        let line = "한글 ![[Note|글]] 뒤";
        let embeds = note_embeds(line);
        assert_eq!(&line[embeds[0].range.clone()], "![[Note|글]]");
    }

    #[test]
    fn test_what_names_nothing_before_a_bar_is_read_as_without_the_rule() {
        // No name and no part: the words are the name, as before.
        assert_eq!(
            barred_embeds_on("![[|글]] 과 ![[ |글]]"),
            [(Some("|글"), None, None, ""), (Some("|글"), None, None, ""),]
        );
        // A `#` with nothing behind it.
        assert_eq!(
            barred_embeds_on("![[Note#|글]] 과 ![[#|글]]"),
            [
                (Some("Note"), None, Some("|글"), ""),
                (None, None, Some("|글"), ""),
            ]
        );
    }

    /// Where the pattern without a name and the pattern with one share
    /// characters, the embed with a name is the one that counts: it is the
    /// one the catalog's check saw.
    #[test]
    fn test_an_embed_with_a_name_stands_where_the_two_patterns_meet() {
        assert_eq!(
            embeds_on("![[#제목 ![[Note]]"),
            [(Some("Note"), None, None)]
        );
    }

    #[test]
    fn test_blank_lines_at_the_ends_of_a_text_are_dropped() {
        assert_eq!(without_blank_ends("\n\n글\n\n둘째\n\n"), "글\n\n둘째");
        assert_eq!(without_blank_ends("\r\n  \r\n글\r\n"), "글");
        // The first line keeps what stands in front of it.
        assert_eq!(without_blank_ends("\n    code\n"), "    code");
        assert_eq!(without_blank_ends(" \n\t\n"), "");
        assert_eq!(without_blank_ends(""), "");
    }

    /// `text` put behind `written` at a place with the given lead.
    fn apart(written: &str, text: &str, lead: &str, opens: bool, nothing_follows: bool) -> String {
        let spot = Spot {
            lead: lead.to_string(),
            one_line: false,
            opens_its_block: opens,
            behind_a_box: false,
            behind_a_label: false,
        };
        let mut written = written.to_string();
        stand_apart(&mut written, text, &spot, nothing_follows);
        written
    }

    #[test]
    fn test_text_that_an_embed_brings_stands_on_lines_of_its_own() {
        let text = "하나\n\n둘";
        // At the top level, between words.
        assert_eq!(apart("앞 ", text, "", false, false), "앞\n\n하나\n\n둘\n\n");
        // The first thing in its paragraph, and the last on its line.
        assert_eq!(apart("", text, "", true, true), "하나\n\n둘\n");
        // In a quote: every line starts with the mark, a line that holds
        // nothing with the mark alone.
        assert_eq!(
            apart("> 앞 ", text, "> ", false, false),
            "> 앞\n>\n> 하나\n>\n> 둘\n>\n> "
        );
        // In a list item inside a quote.
        assert_eq!(
            apart("> - ", text, ">   ", true, true),
            "> - 하나\n>\n>   둘\n>"
        );
        // A line that holds only what starts it becomes the blank line.
        assert_eq!(
            apart("> ", text, "> ", false, true),
            ">\n> 하나\n>\n> 둘\n>"
        );
        assert_eq!(apart("", text, "", false, true), "\n하나\n\n둘\n");
        assert_eq!(apart("  ", text, "  ", false, true), "\n  하나\n\n  둘\n");
        // A line of a quote's paragraph that leaves the `>` out: an empty
        // line there would end the quote.
        assert_eq!(apart("", text, "> ", false, true), ">\n> 하나\n>\n> 둘\n>");
    }

    /// Behind a list marker, spaces in front of the first line would move
    /// the item's text to the right of the lines that follow.
    #[test]
    fn test_the_first_line_behind_a_marker_loses_its_spaces() {
        assert_eq!(
            apart("- ", "  하나\n둘", "  ", true, true),
            "- 하나\n  둘\n"
        );
        // Four spaces are code, which stays code behind the marker.
        assert_eq!(
            apart("- ", "    code\n\n글", "  ", true, true),
            "-     code\n\n  글\n"
        );
        // Not the first thing in its paragraph: the line stands as it is.
        assert_eq!(
            apart("- 앞 ", "  하나\n둘", "  ", false, true),
            "- 앞\n\n    하나\n  둘\n"
        );
    }

    /// Behind a lead a tab would stand for other columns than in its own
    /// note.
    #[test]
    fn test_tabs_in_front_of_a_brought_line_are_written_as_spaces() {
        assert_eq!(leading_tabs_as_spaces("\t- 안"), "    - 안");
        assert_eq!(leading_tabs_as_spaces("  \t- 안"), "    - 안");
        assert_eq!(leading_tabs_as_spaces("\t\t안"), "        안");
        assert_eq!(leading_tabs_as_spaces("> \t안"), ">   안");
        // A tab behind the first character of the text is text.
        assert_eq!(leading_tabs_as_spaces("안\t쪽"), "안\t쪽");
        assert_eq!(leading_tabs_as_spaces("    안"), "    안");
        assert_eq!(leading_tabs_as_spaces(""), "");

        assert_eq!(
            apart("1. ", "- 하나\n\t- 안쪽", "   ", true, true),
            "1. - 하나\n       - 안쪽\n"
        );
        // A tab in front of the first line: four columns, which is code.
        assert_eq!(
            apart("- ", "\tcode\n글", "  ", true, true),
            "-     code\n  글\n"
        );
        // At the top level the lines stand as they are written.
        assert_eq!(
            apart("", "- 하나\n\t- 안쪽", "", true, true),
            "- 하나\n\t- 안쪽\n"
        );
    }

    #[test]
    fn test_a_pass_that_asks_for_it_gets_the_place_of_each_line() {
        for content in [
            "하나\n둘 셋\n\n넷",
            "하나\r\n둘\r\n",
            "앞\n```js\ncode\n```\n뒤\n",
            "한 줄",
            "",
        ] {
            let mut seen = Vec::new();
            let with_places = transform_lines_outside_fences(content, |start, line| {
                seen.push((start, line.to_string()));
                line.to_uppercase()
            });
            for (start, line) in &seen {
                assert_eq!(&content[*start..*start + line.len()], line, "{content:?}");
            }
            // The same lines, and the same result, as the pass without places.
            let mut lines = Vec::new();
            let without = transform_outside_fences(content, |line| {
                lines.push(line.to_string());
                line.to_uppercase()
            });
            assert_eq!(with_places, without, "{content:?}");
            let seen: Vec<String> = seen.into_iter().map(|(_, line)| line).collect();
            assert_eq!(seen, lines, "{content:?}");
        }
    }

    #[test]
    fn test_a_reader_gets_the_lines_that_a_pass_gets() {
        for content in [
            "하나\n둘 셋\n\n넷",
            "하나\r\n둘\r\n",
            "앞\n```js\ncode\n```\n뒤\n",
            "앞\n```js title\ncode\n```",
            "앞\n```\n닫지 않은 울타리\n끝",
            "앞\n   ```\n들여 쓴 울타리의 줄\n   ```\n뒤",
            "앞\n~~~\n물결 울타리의 줄\n~~~\n뒤",
            "한 줄",
            "",
        ] {
            let mut given = Vec::new();
            transform_outside_fences(content, |line| {
                given.push(line.to_string());
                line.to_string()
            });
            assert_eq!(lines_outside_fences(content), given, "{content:?}");
        }
    }

    #[test]
    fn test_code_in_a_highlight_comes_back_as_code() {
        let (mask, mark) = hidden_code();
        let content = convert_highlights(&format!("==see {mark} & more=="));
        // What stands between the two tags is Markdown to the site: code
        // that was escaped with the body would show `&lt;` for `<`.
        assert_eq!(
            mask.restore(&content),
            "<mark>see `\"><script>` &amp; more</mark>"
        );
    }

    /// An index of one post, `Target`, whose note is `raw`.
    fn index_of(raw: &str) -> VaultIndex {
        let mut index = index_with_target();
        index.posts[0].raw_content = raw.to_string();
        index
    }

    #[test]
    fn test_a_callout_stays_the_quote_it_is_with_its_code() {
        // No pass writes a callout into HTML. The site's renderer makes it
        // out of the quote, and reads the code in its title and its body as
        // the note has it.
        for opener in ["> [!note]", "> [!note]-", "> [!note]+", "> [!my-type]"] {
            let note = format!("{opener} see `\"><script>`\n> body `\"><script>`\n\nafter\n");
            let (content, _) = transform_note(&index_of(&note), 0, None, &INLINE);
            assert_eq!(content.trim_end(), note.trim_end(), "{opener}");
        }
    }

    #[test]
    fn test_code_in_a_diagram_caption_is_escaped_into_the_caption() {
        // A fence line that holds a backtick is not a fence to the parser, so
        // the code span in it is taken out. The pattern here still reads the
        // line as a diagram fence.
        let mut mask = CodeMask::default();
        let content = mask.hide("```d2 caption=\"`<b>`\"\nA -> B\n```\n");
        assert!(content.contains(MARK), "the span left: {content:?}");
        let result = render_diagram_blocks_with(&content, "my-slug", &INLINE, &mask, mock_render);
        let result = mask.restore(&result);
        assert!(
            result.contains("<figcaption>`&lt;b&gt;`</figcaption>"),
            "{result}"
        );
        assert!(!result.contains("<b>"), "{result}");
    }

    /// The character a mask opens its marks with.
    const MARK: char = '\u{FDD0}';

    #[test]
    fn test_a_diagram_fence_shown_inside_a_code_block_is_not_rendered() {
        let text = "````md\n```d2\nA -> B\n```\n````\n\n~~~\n```mermaid\ngraph TD\n```\n~~~\n\n```d2\nC -> D\n```\n";
        let mut mask = CodeMask::default();
        let content = mask.hide(text);
        let mut rendered = Vec::new();
        let result = render_diagram_blocks_with(
            &content,
            "my-slug",
            &INLINE,
            &mask,
            |lang, source, _f, _c, _slug, _a| {
                rendered.push(format!("{lang}: {source}"));
                "<svg></svg>".to_string()
            },
        );
        assert_eq!(rendered, ["d2: C -> D\n"]);
        assert_eq!(
            mask.restore(&result),
            "````md\n```d2\nA -> B\n```\n````\n\n~~~\n```mermaid\ngraph TD\n```\n~~~\n\n<svg></svg>\n"
        );
    }

    /// Runs the diagram pass over `text` the way a note goes through it, its
    /// code taken out first. Returns what was given to the renderer and the
    /// text that comes out, its code back. Every diagram becomes `html`.
    fn diagrams_of(text: &str, html: &str) -> (Vec<String>, String) {
        let mut mask = CodeMask::default();
        let content = mask.hide(text);
        let mut rendered = Vec::new();
        let result = render_diagram_blocks_with(
            &content,
            "my-slug",
            &INLINE,
            &mask,
            |lang, source, _f, _c, _slug, _a| {
                rendered.push(format!("{lang}: {source}"));
                html.to_string()
            },
        );
        (rendered, mask.restore(&result))
    }

    #[test]
    fn test_a_diagram_in_a_callout_a_quote_or_a_list_item_is_rendered_in_place() {
        let text = "\
> [!note] 도표
> ```mermaid
> graph TD
>   A --> B
>
>   B --> C
> ```

- 항목
  ```d2
  A -> B
  ```
- 다음

> > ```typst
> > x
> > ```
";
        let (rendered, result) = diagrams_of(text, "<svg></svg>");
        assert_eq!(
            rendered,
            [
                "mermaid: graph TD\n  A --> B\n\n  B --> C\n",
                "d2: A -> B\n",
                "typst: x\n"
            ]
        );
        assert_eq!(
            result,
            "> [!note] 도표\n> <svg></svg>\n\n- 항목\n  <svg></svg>\n- 다음\n\n> > <svg></svg>\n"
        );
    }

    #[test]
    fn test_every_line_of_a_rendered_diagram_stays_in_its_block() {
        let html = "<div>\n<img />\n</div>";
        let (_, in_a_quote) = diagrams_of("> ```d2\n> A -> B\n> ```\n", html);
        assert_eq!(in_a_quote, "> <div>\n> <img />\n> </div>\n");
        let (_, in_an_item) = diagrams_of("1. 항목\n   ```d2\n   A -> B\n   ```\n", html);
        assert_eq!(in_an_item, "1. 항목\n   <div>\n   <img />\n   </div>\n");
        // A diagram that fails comes back as its code block, in its block too.
        let (_, failed) = diagrams_of("> ```d2\n> A -> B\n> ```\n", "```d2\nA -> B\n```");
        assert_eq!(failed, "> ```d2\n> A -> B\n> ```\n");
    }

    #[test]
    fn test_text_right_below_a_diagram_is_set_apart_by_a_blank_line() {
        // What a diagram becomes is HTML. Without the blank line the reader
        // would take the next line as more of that HTML.
        let (_, top) = diagrams_of("```d2\nA\n```\n다음 글 `<b>`\n", "<svg></svg>");
        assert_eq!(top, "<svg></svg>\n\n다음 글 `<b>`\n");
        let (_, quote) = diagrams_of("> ```d2\n> A\n> ```\n> 다음 글\n", "<svg></svg>");
        assert_eq!(quote, "> <svg></svg>\n>\n> 다음 글\n");
        let (_, item) = diagrams_of(
            "- 항목\n  ```d2\n  A\n  ```\n  이어지는 글\n- 다음\n",
            "<svg></svg>",
        );
        assert_eq!(item, "- 항목\n  <svg></svg>\n\n  이어지는 글\n- 다음\n");
        // A blank line that is there already, and text that has left the
        // block, need none.
        let (_, blank) = diagrams_of("```d2\nA\n```\n\n다음 글\n", "<svg></svg>");
        assert_eq!(blank, "<svg></svg>\n\n다음 글\n");
        let (_, left) = diagrams_of("> ```d2\n> A\n> ```\n밖의 글\n", "<svg></svg>");
        assert_eq!(left, "> <svg></svg>\n밖의 글\n");
    }

    #[test]
    fn test_a_fence_that_its_block_does_not_close_is_left_alone() {
        for text in [
            // The quote ends before the fence is closed; the fence below is
            // another code block.
            "> ```mermaid\n> graph TD\n\n```\ncode\n```\n",
            // The same, with the other block in a quote of its own.
            "> ```mermaid\n> graph TD\n\n> ```\n> code\n> ```\n",
            // A fence that is closed one quote deeper is not closed.
            "> ```mermaid\n> graph TD\n> > ```\n",
            // The list item ends before the fence is closed.
            "- 항목\n  ```d2\n  A -> B\n\n문단\n\n```\ncode\n```\n",
            // The same, and the line that ends the item holds a code span,
            // which stands as a mark in its line the way a line of code does.
            "- 항목\n  ```d2\n  A -> B\n글과 `코드` 줄\n  ```\n",
        ] {
            let (rendered, result) = diagrams_of(text, "<svg></svg>");
            assert!(rendered.is_empty(), "{text:?} rendered {rendered:?}");
            assert_eq!(result, text);
        }
    }

    #[test]
    fn test_a_fence_between_the_lines_of_an_html_block_is_rendered_as_before() {
        // To the parser this fence is text of the HTML block, not a code
        // block, so its lines carry no marks. At the top of a note the pass
        // reads on to the next line of backticks, as it always did.
        let (rendered, result) = diagrams_of(
            "<details>\n<summary>도표</summary>\n```d2\nA -> B\n```\n</details>\n",
            "<svg></svg>",
        );
        assert_eq!(rendered, ["d2: A -> B\n"]);
        assert_eq!(
            result,
            "<details>\n<summary>도표</summary>\n<svg></svg>\n\n</details>\n"
        );
    }

    #[test]
    fn test_page_namespace_rewrites_embeds_and_markdown_images() {
        let (embeds, embedded) =
            convert_image_embeds("![[a b.png|200]]", PAGE_ASSET_URL, &CodeMask::default());
        assert_eq!(embeds, r"![\|200](/assets/pages/a%20b.png)");
        assert_eq!(embedded, vec!["a b.png".to_string()]);
        let (markdown, _) =
            convert_markdown_images("![x](p.png)", PAGE_ASSET_URL, &CodeMask::default());
        assert_eq!(markdown, "![x](/assets/pages/p.png)");
    }

    #[test]
    fn test_image_embed_with_dot_dot_keeps_the_file_name_only() {
        let (content, images) =
            convert_image_embeds("![[../../x.png]]", POST_ASSET_URL, &CodeMask::default());
        assert_eq!(content, "![](/assets/x.png)");
        assert_eq!(images, vec!["x.png".to_string()]);
    }

    #[test]
    fn test_image_embed_caption_keeps_a_bracket_in_the_alt_text() {
        let (content, _) = convert_image_embeds(
            "![[figure.png|그림 7.1: 피벗 $A[r] = 4$를 기준으로 재배치된다.]]",
            POST_ASSET_URL,
            &CodeMask::default(),
        );
        assert_eq!(
            content,
            r"![그림 7\.1\: 피벗 \$A\[r\] \= 4\$를 기준으로 재배치된다\.](/assets/figure.png)"
        );
    }

    /// What `convert_image_embeds` writes for `embed`, a post's image.
    fn image_written_for(embed: &str) -> String {
        convert_image_embeds(embed, POST_ASSET_URL, &CodeMask::default()).0
    }

    #[test]
    fn test_an_image_embed_is_written_as_a_markdown_image() {
        assert_eq!(image_written_for("![[a.png]]"), "![](/assets/a.png)");
        assert_eq!(
            image_written_for("![[a.png|설명]]"),
            "![설명](/assets/a.png)"
        );
        // The line stays one line of text: what stands around the image and
        // the line below it are read as Markdown.
        assert_eq!(
            image_written_for("앞 ![[a.png]] 뒤 `코드`"),
            "앞 ![](/assets/a.png) 뒤 `코드`"
        );
    }

    #[test]
    fn test_an_image_size_stands_behind_a_bar_at_the_end_of_the_image_text() {
        assert_eq!(
            image_written_for("![[a.png|300]]"),
            r"![\|300](/assets/a.png)"
        );
        assert_eq!(
            image_written_for("![[a.png|300x200]]"),
            r"![\|300x200](/assets/a.png)"
        );
        // Any digits are a size, and the site reads the same digits as one.
        assert_eq!(image_written_for("![[a.png|0]]"), r"![\|0](/assets/a.png)");
        // In a table the note writes the bar with a backslash. The bar that
        // is written always has one, so it splits no cell.
        assert_eq!(
            image_written_for(r"| ![[a.png\|50]] |"),
            r"| ![\|50](/assets/a.png) |"
        );
        // A caption that holds a bar keeps it, as text.
        assert_eq!(
            image_written_for("![[a.png|왼쪽 | 오른쪽]]"),
            r"![왼쪽 \| 오른쪽](/assets/a.png)"
        );
    }

    #[test]
    fn test_an_image_tail_stays_behind_the_address() {
        assert_eq!(
            image_written_for("![[a.png#invert]]"),
            "![](/assets/a.png#invert)"
        );
        assert_eq!(
            image_written_for("![[a.png#invert|300]]"),
            r"![\|300](/assets/a.png#invert)"
        );
        // A `#` and nothing behind it adds nothing.
        assert_eq!(image_written_for("![[a.png#]]"), "![](/assets/a.png)");
        let (_, images) =
            convert_image_embeds("![[a.png#invert]]", POST_ASSET_URL, &CodeMask::default());
        assert_eq!(images, ["a.png"]);
    }

    #[test]
    fn test_an_image_address_keeps_letters_of_other_scripts_and_encodes_ascii_marks() {
        assert_eq!(
            image_written_for("![[화면 (1) #2.png]]"),
            "![](/assets/화면%20%281%29%20%232.png)"
        );
        assert_eq!(
            image_written_for("![[50%_a&b.png]]"),
            "![](/assets/50%25_a%26b.png)"
        );
    }

    #[test]
    fn test_every_image_format_obsidian_accepts_is_an_image() {
        let (content, images) = convert_image_embeds(
            "![[photo.avif]] ![[scan.BMP|40]]",
            POST_ASSET_URL,
            &CodeMask::default(),
        );
        assert_eq!(
            content,
            r"![](/assets/photo.avif) ![\|40](/assets/scan.BMP)"
        );
        assert_eq!(images, ["photo.avif", "scan.BMP"]);
    }

    fn failure(lang: &str, slug: &str) -> DiagramFailure {
        DiagramFailure {
            lang: lang.to_string(),
            slug: slug.to_string(),
        }
    }

    #[test]
    fn test_failure_message_names_each_failed_diagram() {
        let message = diagram_failure_message(&[
            failure("d2", "infrastructure-as-code"),
            failure("d2", "gitops"),
        ]);
        assert!(
            message.starts_with("2 diagram render(s) failed"),
            "{message}"
        );
        assert!(
            message.contains("d2 diagram in infrastructure-as-code"),
            "{message}"
        );
        assert!(message.contains("d2 diagram in gitops"), "{message}");
    }

    #[test]
    fn test_failure_message_blames_no_browser_for_a_d2_failure() {
        let message = diagram_failure_message(&[failure("d2", "infrastructure-as-code")]);
        assert!(!message.contains("mmdc"), "{message}");
        assert!(!message.contains("PUPPETEER_EXECUTABLE_PATH"), "{message}");
    }

    #[test]
    fn test_failure_message_gives_the_browser_hint_only_when_mermaid_failed() {
        let message = diagram_failure_message(&[
            failure("d2", "infrastructure-as-code"),
            failure("mermaid", "gitops"),
        ]);
        assert!(message.contains("PUPPETEER_EXECUTABLE_PATH"), "{message}");
    }

    #[test]
    fn test_render_themed_diagram_records_which_diagram_failed() {
        // The list is process-global and tests run in parallel, so this test
        // looks for its own uniquely named failure instead of an exact list.
        render_themed_diagram(
            "d2",
            "source",
            "records-which-diagram-failed",
            1,
            &INLINE,
            &ThemePair {
                light: "light",
                dark: "dark",
            },
            |_src, _theme| anyhow::bail!("reserved keywords are prohibited in edges"),
        );
        assert!(diagram_failures().contains(&failure("d2", "records-which-diagram-failed")));
        assert!(diagram_failure_count() >= 1);
    }

    #[test]
    fn test_strip_frontmatter_removes_yaml() {
        let input = "---\ntitle: Test\n---\n\nBody content";
        assert_eq!(strip_frontmatter(input), "\n\nBody content");
    }

    #[test]
    fn test_strip_frontmatter_no_frontmatter() {
        let input = "Just content";
        assert_eq!(strip_frontmatter(input), "Just content");
    }

    #[test]
    fn test_convert_markdown_images_rewrites_local_sources_and_collects_them() {
        let (content, images) = convert_markdown_images(
            "![Caption](figure.png)\n![Titled](../attachment/photo.jpg \"Title\")",
            POST_ASSET_URL,
            &CodeMask::default(),
        );
        assert_eq!(
            content,
            "![Caption](/assets/figure.png)\n![Titled](/assets/photo.jpg \"Title\")"
        );
        assert_eq!(
            images,
            vec!["figure.png".to_string(), "photo.jpg".to_string()]
        );
    }

    #[test]
    fn test_convert_markdown_images_leaves_external_sources_alone() {
        let input = "![External](https://example.com/image.png)";
        let (content, images) =
            convert_markdown_images(input, POST_ASSET_URL, &CodeMask::default());
        assert_eq!(content, input);
        assert!(images.is_empty());
    }

    #[test]
    fn test_transform_outside_fences_preserves_code_blocks() {
        let input = "before [[link]]\n```\n[[inside fence]]\n```\nafter [[link]]";
        let result = transform_outside_fences(input, |line| line.replace("[[link]]", "REPLACED"));
        assert!(result.contains("before REPLACED"));
        assert!(result.contains("[[inside fence]]"));
        assert!(result.contains("after REPLACED"));
    }

    #[test]
    fn test_fence_language_lowercased() {
        let input = "```C\nint x = 1;\n```\n";
        let result = transform_outside_fences(input, |line| line.to_string());
        assert!(
            result.starts_with("```c\n"),
            "Expected lowercase lang, got: {result}"
        );
    }

    #[test]
    fn test_fence_language_already_lowercase() {
        let input = "```rust\nlet x = 1;\n```\n";
        let result = transform_outside_fences(input, |line| line.to_string());
        assert!(result.starts_with("```rust\n"));
    }

    #[test]
    fn test_fence_no_language() {
        let input = "```\nplain code\n```\n";
        let result = transform_outside_fences(input, |line| line.to_string());
        assert!(result.starts_with("```\n"));
    }

    #[test]
    fn test_fence_info_string_keeps_its_case() {
        let input =
            "```d2 caption=\"그림 1. Scaled Dot-Product Attention의 ABC 흐름.\"\nA -> B\n```\n";
        let result = transform_outside_fences(input, |line| line.to_string());
        assert!(
            result
                .starts_with("```d2 caption=\"그림 1. Scaled Dot-Product Attention의 ABC 흐름.\""),
            "Expected the info string untouched, got: {result}"
        );
    }

    #[test]
    fn test_fence_info_reads_the_format_and_the_caption() {
        let info = parse_fence_info(r#" svg caption="그림 1. 흐름.""#).expect("info parses");
        assert_eq!(info.format.as_deref(), Some("svg"));
        assert_eq!(info.caption.as_deref(), Some("그림 1. 흐름."));
    }

    #[test]
    fn test_fence_info_reads_a_single_quoted_caption() {
        let info =
            parse_fence_info(r#" caption='그림 2. "현재 상태"의 역할.'"#).expect("info parses");
        assert_eq!(info.format, None);
        assert_eq!(
            info.caption.as_deref(),
            Some(r#"그림 2. "현재 상태"의 역할."#)
        );
    }

    #[test]
    fn test_fence_info_without_a_caption() {
        let info = parse_fence_info(" png").expect("info parses");
        assert_eq!(info.format.as_deref(), Some("png"));
        assert_eq!(info.caption, None);
    }

    #[test]
    fn test_fence_info_rejects_an_info_string_the_preprocessor_does_not_own() {
        assert!(parse_fence_info(r#" title="diagram.svg""#).is_none());
    }

    /// A diagram renderer that echoes the source, so the fence handling can be
    /// tested without the D2, Mermaid, and Typst binaries.
    fn mock_render(
        _lang: &str,
        source: &str,
        _format: Option<&str>,
        _counter: usize,
        _slug: &str,
        _assets: &AssetTarget<'_>,
    ) -> String {
        format!(r#"<div class="diagram-container">{source}</div>"#)
    }

    #[test]
    fn test_diagram_caption_wraps_the_rendered_diagram_in_a_figure() {
        let content = "```d2 caption=\"그림 1. 요청 흐름.\"\nClient -> Server\n```\n";
        let result = render_diagram_blocks_with(
            content,
            "my-slug",
            &INLINE,
            &CodeMask::default(),
            mock_render,
        );
        assert!(
            result.contains(r#"<figure class="image-figure diagram-figure">"#),
            "Expected a figure wrapper, got: {result}"
        );
        assert!(
            result.contains("<figcaption>그림 1. 요청 흐름.</figcaption>"),
            "Expected the caption in a figcaption, got: {result}"
        );
    }

    #[test]
    fn test_diagram_without_a_caption_stays_a_bare_diagram() {
        let content = "```d2\nClient -> Server\n```\n";
        let result = render_diagram_blocks_with(
            content,
            "my-slug",
            &INLINE,
            &CodeMask::default(),
            mock_render,
        );
        assert!(
            !result.contains("<figure"),
            "Expected no figure wrapper, got: {result}"
        );
        assert!(
            !result.contains("<figcaption>"),
            "Expected no caption, got: {result}"
        );
    }

    #[test]
    fn test_diagram_caption_is_html_escaped() {
        let content = "```d2 caption='그림 3. <b>굵게</b> & \"인용\".'\nClient -> Server\n```\n";
        let result = render_diagram_blocks_with(
            content,
            "my-slug",
            &INLINE,
            &CodeMask::default(),
            mock_render,
        );
        assert!(
            !result.contains("<b>"),
            "Expected the tags to be escaped, got: {result}"
        );
        assert!(
            !result.contains("\"인용\""),
            "Expected the quotes to be escaped, got: {result}"
        );
        assert!(
            result.contains(&format!(
                "<figcaption>{}</figcaption>",
                html_escape("그림 3. <b>굵게</b> & \"인용\".")
            )),
            "Expected the escaped caption in a figcaption, got: {result}"
        );
    }

    #[test]
    fn test_a_failed_diagram_keeps_its_code_block_and_its_caption_is_dropped() {
        let content = "```d2 caption=\"그림 1. 흐름.\"\nClient -> Server\n```\n";
        let result = render_diagram_blocks_with(
            content,
            "my-slug",
            &INLINE,
            &CodeMask::default(),
            |_lang, source, _f, _c, _slug, _a| format!("```d2\n{source}```"),
        );
        assert!(
            !result.contains("<figure"),
            "Expected no figure wrapper around a fallback, got: {result}"
        );
        assert!(
            result.contains("```d2"),
            "Expected the source code block, got: {result}"
        );
    }

    #[test]
    fn test_a_fence_with_a_foreign_info_string_stays_a_code_block() {
        let content = "```d2 title=\"diagram.svg\"\nClient -> Server\n```\n";
        let result = render_diagram_blocks_with(
            content,
            "my-slug",
            &INLINE,
            &CodeMask::default(),
            mock_render,
        );
        assert_eq!(result, content);
    }

    #[test]
    fn test_the_format_word_reaches_the_renderer() {
        let content = "```d2 png caption=\"그림 1. 흐름.\"\nClient -> Server\n```\n";
        let mut seen = None;
        render_diagram_blocks_with(
            content,
            "my-slug",
            &INLINE,
            &CodeMask::default(),
            |_lang, source, format, _c, _slug, _a| {
                seen = format.map(|word| word.to_string());
                source.to_string()
            },
        );
        assert_eq!(seen.as_deref(), Some("png"));
    }

    #[test]
    fn test_render_themed_diagram_wraps_in_container() {
        let result = render_themed_diagram(
            "test",
            "source",
            "my-slug",
            1,
            &INLINE,
            &ThemePair {
                light: "light",
                dark: "dark",
            },
            |_src, _theme| Ok("<svg>mock</svg>".to_string()),
        );
        assert!(
            result.starts_with(r#"<div class="diagram-container">"#),
            "Expected diagram-container wrapper, got: {result}"
        );
        assert!(
            result.ends_with("</div>"),
            "Expected closing </div>, got: {result}"
        );
        assert!(
            result.contains("diagram-light"),
            "Expected light variant, got: {result}"
        );
        assert!(
            result.contains("diagram-dark"),
            "Expected dark variant, got: {result}"
        );
    }

    // --- Highlight marker tests (U1 `u1-color-pipeline`) ---

    #[test]
    fn recognize_red_marker_strips_prefix_and_selects_class() {
        let (stripped, class) = recognize_highlight_body("🔴text");
        assert_eq!(stripped, "text");
        assert_eq!(class, Some(HighlightClass::Red));
    }

    #[test]
    fn recognize_maximal_prefix_two_markers() {
        let (stripped, class) = recognize_highlight_body("🔴🟠text");
        assert_eq!(stripped, "text");
        assert_eq!(class, Some(HighlightClass::Red));
    }

    #[test]
    fn unrecognized_first_char_returns_original_body() {
        let (stripped, class) = recognize_highlight_body("🍎text");
        assert_eq!(stripped, "🍎text");
        assert_eq!(class, None);
    }

    #[test]
    fn leading_space_means_default_highlight() {
        let (stripped, class) = recognize_highlight_body(" 🔴text");
        assert_eq!(stripped, " 🔴text");
        assert_eq!(class, None);
    }

    #[test]
    fn marker_only_body_returns_empty_stripped_with_class() {
        let (stripped, class) = recognize_highlight_body("🔴");
        assert_eq!(stripped, "");
        assert_eq!(class, Some(HighlightClass::Red));
    }

    #[test]
    fn multiple_markers_only_also_empty() {
        let (stripped, class) = recognize_highlight_body("🔴🟠");
        assert_eq!(stripped, "");
        assert_eq!(class, Some(HighlightClass::Red));
    }

    #[test]
    fn input_body_not_mutated() {
        let body = String::from("🔴text");
        let original = body.clone();
        let _ = recognize_highlight_body(&body);
        assert_eq!(body, original);
    }

    #[test]
    fn text_presentation_variant_not_recognized() {
        // 🟡︎ = U+1F7E1 U+FE0E
        let body = "🟡︎text";
        let (stripped, class) = recognize_highlight_body(body);
        assert_eq!(stripped, body);
        assert_eq!(class, None);
    }

    #[test]
    fn emoji_presentation_variant_not_recognized() {
        // 🟡️ = U+1F7E1 U+FE0F
        let body = "🟡️text";
        let (stripped, class) = recognize_highlight_body(body);
        assert_eq!(stripped, body);
        assert_eq!(class, None);
    }

    #[test]
    fn text_level_strips_marker_from_multiple_bodies() {
        let input = "before ==🔴red== middle ==🔵blue== after";
        let result = strip_marker_prefixes(input);
        assert_eq!(result, "before red middle blue after");
    }

    #[test]
    fn text_level_leaves_marker_only_body_untouched() {
        let input = "==🔴==";
        let result = strip_marker_prefixes(input);
        assert_eq!(result, "==🔴==");
    }

    #[test]
    fn text_level_skips_fenced_code() {
        let input = "before ==🔴red==\n```\n==🔴inside==\n```\nafter";
        let result = strip_marker_prefixes(input);
        assert!(result.contains("==🔴inside=="));
        assert!(result.contains("red"));
    }

    #[test]
    fn convert_highlights_red_emits_class() {
        let result = convert_highlights("==🔴text==");
        assert!(result.contains(r#"<mark class="hl-red">text</mark>"#));
    }

    #[test]
    fn convert_highlights_default_unchanged_bytes() {
        let result = convert_highlights("==plain==");
        assert_eq!(result, r#"<mark>plain</mark>"#);
    }

    #[test]
    fn convert_highlights_keeps_a_link_that_the_link_passes_made() {
        // To a post, to a place in the note itself, to the first page. The
        // text of the link is escaped once, by the pass that made it.
        assert_eq!(
            convert_highlights(r#"==<a href="/posts/target#sec">이름 &lt; 값</a> 강조 & 끝=="#),
            r#"<mark><a href="/posts/target#sec">이름 &lt; 값</a> 강조 &amp; 끝</mark>"#
        );
        assert_eq!(
            convert_highlights(r##"==🔴<a href="#here">여기</a> 와 <a href="/">첫 화면</a>=="##),
            r##"<mark class="hl-red"><a href="#here">여기</a> 와 <a href="/">첫 화면</a></mark>"##
        );
    }

    #[test]
    fn convert_highlights_escapes_every_other_tag_as_before() {
        for (body, escaped) in [
            ("<b>굵게</b>", "&lt;b&gt;굵게&lt;/b&gt;"),
            (
                r#"<a href="https://example.com">밖</a>"#,
                "&lt;a href=&quot;https://example.com&quot;&gt;밖&lt;/a&gt;",
            ),
            (
                r#"<a href="/posts/x" onclick="y">글</a>"#,
                "&lt;a href=&quot;/posts/x&quot; onclick=&quot;y&quot;&gt;글&lt;/a&gt;",
            ),
            (
                r#"<a href="/posts/x"><img src=y></a>"#,
                "&lt;a href=&quot;/posts/x&quot;&gt;&lt;img src=y&gt;&lt;/a&gt;",
            ),
            // A link that the highlight cuts in two is no link inside it.
            (
                r#"앞 <a href="/posts/x">이름"#,
                "앞 &lt;a href=&quot;/posts/x&quot;&gt;이름",
            ),
        ] {
            assert_eq!(
                convert_highlights(&format!("=={body}==")),
                format!("<mark>{escaped}</mark>"),
                "{body}"
            );
        }
    }

    #[test]
    fn convert_highlights_marker_only_literal() {
        let result = convert_highlights("==🔴==");
        assert_eq!(result, "==🔴==");
    }

    #[test]
    fn convert_highlights_marker_behind_unrecognized_literal() {
        let result = convert_highlights("==🔴🍎🟠text==");
        assert!(result.contains(r#"<mark class="hl-red">🍎🟠text</mark>"#));
    }

    #[test]
    fn convert_highlights_skips_fenced_code() {
        let input = "==🔴outside==\n```\n==🔴inside==\n```";
        let result = convert_highlights(input);
        assert!(result.contains(r#"<mark class="hl-red">outside</mark>"#));
        assert!(result.contains("==🔴inside=="));
    }

    #[test]
    fn vocabulary_test_walks_rendered_output() {
        let content = "==🔴r== ==🟠o== ==🟡y== ==🟢g== ==🔵b== ==🟣p==";
        let result = convert_highlights(content);
        for class in [
            "hl-red",
            "hl-orange",
            "hl-yellow",
            "hl-green",
            "hl-blue",
            "hl-purple",
        ] {
            assert!(
                result.contains(&format!(r#"class="{}""#, class)),
                "missing class {class} in {result}"
            );
        }
        // no other class may appear
        for extra in ["hl-pink", "hl-black", "hl-foo"] {
            assert!(!result.contains(&format!(r#"class="{}""#, extra)));
        }
    }

    #[test]
    fn mapping_test_asserts_exact_pairs() {
        let cases = [
            ("🔴", "hl-red"),
            ("🟠", "hl-orange"),
            ("🟡", "hl-yellow"),
            ("🟢", "hl-green"),
            ("🔵", "hl-blue"),
            ("🟣", "hl-purple"),
        ];
        for (marker, class) in cases {
            let result = convert_highlights(&format!("=={}text==", marker));
            assert!(
                result.contains(&format!(r#"class="{}""#, class)),
                "marker {marker} should map to {class}"
            );
        }
    }

    #[test]
    fn cardinality_test_vocabulary_size_is_six() {
        const VOCAB_SIZE: usize = 6;
        let markers: &[HighlightMarker] = &[
            HighlightMarker::Red,
            HighlightMarker::Orange,
            HighlightMarker::Yellow,
            HighlightMarker::Green,
            HighlightMarker::Blue,
            HighlightMarker::Purple,
        ];
        assert_eq!(markers.len(), VOCAB_SIZE);
        let classes: &[HighlightClass] = &[
            HighlightClass::Red,
            HighlightClass::Orange,
            HighlightClass::Yellow,
            HighlightClass::Green,
            HighlightClass::Blue,
            HighlightClass::Purple,
        ];
        assert_eq!(classes.len(), VOCAB_SIZE);
    }

    // --- U4 `u4-equals-fix`: `=`-containing highlight tests (ADR-002) ---

    #[test]
    fn convert_highlights_equals_in_body_converts() {
        let result = convert_highlights("==changed=0==");
        assert!(result.contains(r#"<mark>changed=0</mark>"#));
    }

    #[test]
    fn convert_highlights_body_starts_with_equals() {
        let result = convert_highlights("===x==");
        assert!(result.contains(r#"<mark>=x</mark>"#));
    }

    #[test]
    fn convert_highlights_adjacent_pairs_match_independently() {
        let result = convert_highlights("==a====b==");
        assert!(result.contains(r#"<mark>a</mark><mark>b</mark>"#));
    }

    #[test]
    fn convert_highlights_empty_body_stays_literal() {
        let result = convert_highlights("====");
        assert_eq!(result, "====");
    }

    #[test]
    fn convert_highlights_equals_body_with_marker() {
        let result = convert_highlights("==🔴changed=0==");
        assert!(result.contains(r#"<mark class="hl-red">changed=0</mark>"#));
    }

    #[test]
    fn convert_highlights_default_still_unchanged_after_equals_rule() {
        let result = convert_highlights("==plain==");
        assert_eq!(result, r#"<mark>plain</mark>"#);
    }

    // --- A backslash before `=` (syntax row c12) ---

    #[test]
    fn convert_highlights_a_backslash_turns_the_delimiters_into_text() {
        // The backslashes stay: the site's Markdown reader takes them out
        // and shows `==형광 아님==`.
        assert_eq!(convert_highlights(r"\==형광 아님\=="), r"\==형광 아님\==");
    }

    #[test]
    fn convert_highlights_an_escaped_opener_leaves_the_rest_text() {
        assert_eq!(convert_highlights(r"\==x=="), r"\==x==");
    }

    #[test]
    fn convert_highlights_an_escaped_equals_inside_a_pair_does_not_close_it() {
        assert_eq!(convert_highlights(r"==a\==b=="), r"<mark>a\==b</mark>");
    }

    #[test]
    fn convert_highlights_an_escaped_backslash_escapes_nothing() {
        assert_eq!(convert_highlights(r"\\==x=="), r"\\<mark>x</mark>");
    }

    #[test]
    fn convert_highlights_a_backslash_before_a_letter_is_a_backslash() {
        assert_eq!(
            convert_highlights(r"C:\dir ==x=="),
            r"C:\dir <mark>x</mark>"
        );
    }

    #[test]
    fn convert_highlights_equals_in_fenced_code_stays_literal() {
        let input = "==🔴outside==\n```\n==changed=0==\n```";
        let result = convert_highlights(input);
        assert!(result.contains(r#"<mark class="hl-red">outside</mark>"#));
        assert!(result.contains("==changed=0=="));
    }
}
