use std::path::Path;
use std::sync::LazyLock;
use std::sync::Mutex;

use regex::Regex;

use crate::catalog::EntryKind;
use crate::code::CodeMask;
use crate::comments::strip_comments;
use crate::syntax::{
    BLOCK_ID_RE, IMAGE_EMBED_RE, IMAGE_SIZE_RE, MARKDOWN_IMAGE_RE, TRANSCLUSION_RE, WIKILINK_RE,
    frontmatter_range,
};
use crate::types::VaultIndex;

/// Escape HTML special characters to prevent XSS.
fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

static CALLOUT_START_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^>\s*\[!(\w+)\]([+-])?\s*(.*)$").unwrap());

static FENCE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?ms)^```(d2|typst|mermaid)([^\n]*)\n(.*?)^```").unwrap());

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
/// wikilink conversion, callout conversion, and diagram rendering (D2/Typst).
/// Leaves LaTeX, footnotes, and Mermaid untouched.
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
    transform_note(index, post_idx, kinds, &assets)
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

/// Transform one note for publication: links by `kinds` (BR3.1–BR3.3) and
/// image and diagram URLs in the `assets` namespace. Returns the transformed
/// body and the referenced image file names (final path component only).
pub fn transform_note(
    index: &VaultIndex,
    post_idx: usize,
    kinds: Option<&[EntryKind]>,
    assets: &AssetTarget<'_>,
) -> (String, Vec<String>) {
    let raw = &index.posts[post_idx].raw_content;
    let slug = &index.posts[post_idx].slug;
    let is_hub = index.posts[post_idx].is_hub;
    // The passes below find Obsidian syntax with patterns. They run over the
    // body with its code taken out, so what is written inside code stays as
    // written, and the code comes back at the end.
    let (mut mask, content) = masked_body(raw);
    let (content, mut images) = convert_image_embeds(&content, assets.url, &mask);
    let content = resolve_transclusions(&content, index, &mut mask);
    let (content, markdown_images) = convert_markdown_images(&content, assets.url, &mask);
    images.extend(markdown_images);
    images.sort();
    images.dedup();
    let content = convert_wikilinks(&content, index, kinds, &mask);
    let content = if is_hub {
        crate::hub_dates::augment_hub_child_links(&content, index)
    } else {
        content
    };
    let content = inject_block_anchors(&content);
    let content = convert_highlights(&content, &mask);
    let content = convert_callouts(&content, &mask);
    let content = render_diagram_blocks(&content, slug, assets, &mask);
    let content = mask.restore(&content);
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
    let body = strip_frontmatter(raw);
    // The scan already removed comments (`scanner::read_note`). Callers that
    // build an index by hand, as tests do, still get them removed here.
    let body = strip_comments(&body);
    let mut mask = CodeMask::default();
    let body = mask.hide(&body);
    (mask, body)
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
pub(crate) fn scan_highlight_spans(content: &str, mut f: impl FnMut(&str) -> String) -> String {
    transform_outside_fences(content, |line| {
        let mut result = String::new();
        let mut inside = false;
        let mut body_start = 0;
        let mut i = 0;
        let chars: Vec<char> = line.chars().collect();
        while i < chars.len() {
            if i + 1 < chars.len() && chars[i] == '=' && chars[i + 1] == '=' {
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
/// A `==` inside code is not a delimiter. Code inside a highlight is part of
/// its body and is escaped with it.
fn convert_highlights(content: &str, mask: &CodeMask) -> String {
    scan_highlight_spans(content, |body: &str| {
        let (stripped, class) = recognize_highlight_body(body);
        if stripped.is_empty() {
            // Marker-only body: emit the original source text unchanged (BR3.5).
            return format!("=={}==", body);
        }
        let class_attr = class
            .map(|c| format!(r#" class="{}""#, c.as_str()))
            .unwrap_or_default();
        format!(
            r#"<mark{class_attr}>{}</mark>"#,
            html_escape(&mask.restore(&stripped))
        )
    })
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
    let mut result = String::with_capacity(content.len());
    let mut in_fence = false;

    for line in content.lines() {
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
            result.push_str(&f(line));
            result.push('\n');
        }
    }

    if in_fence {
        eprintln!("warning: unclosed code fence detected — transforms skipped after opening fence");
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
/// and `![[image.png|caption]]` embeds to HTML `<img>` tags.
///
/// A numeric pipe value is a width or `widthxheight`; any other value is the
/// image's alt text, which the site renders as a caption.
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
                // The file name and the caption go into attributes.
                let target = mask.restore(&caps[1]);
                let Some(filename) = Path::new(&target).file_name().and_then(|n| n.to_str()) else {
                    return caps[0].to_string();
                };
                images.push(filename.to_string());
                let src = format!("{url}/{}", html_escape(filename));
                let suffix = caps.get(3).map(|m| mask.restore(m.as_str()));
                let suffix = suffix.as_deref().map(str::trim).filter(|s| !s.is_empty());

                match suffix {
                    Some(value) => match IMAGE_SIZE_RE.captures(value) {
                        Some(size) => {
                            let width = &size[1];
                            match size.get(2) {
                                Some(height) => format!(
                                    r#"<img src="{src}" alt="" width="{width}" height="{}" />"#,
                                    height.as_str()
                                ),
                                None => {
                                    format!(r#"<img src="{src}" alt="" width="{width}" />"#)
                                }
                            }
                        }
                        None => format!(r#"<img src="{src}" alt="{}" />"#, html_escape(value)),
                    },
                    None => format!(r#"<img src="{src}" alt="" />"#),
                }
            })
            .to_string()
    });
    images.sort();
    images.dedup();
    (result, images)
}

/// Rewrite local Markdown image sources (`![alt](file.png)`) to the note's
/// asset namespace (`url`) and report the filenames so the caller copies them
/// from the vault's attachment folder. External and root-relative sources are
/// left alone.
///
/// Runs after transclusion resolution so images inside transcluded notes are
/// rewritten too.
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

/// Replace `![[Note Name]]`, `![[Note Name#^block-id]]`, or `![[Note Name#Heading]]`
/// with the referenced content.
///
/// - Full-note transclusions inline the entire body.
/// - Block transclusions inline just the paragraph carrying the `^block-id` annotation.
/// - Heading transclusions inline everything from the heading to the next heading
///   of the same or higher level.
///
/// Note: `convert_image_embeds` must run BEFORE this function in the pipeline,
/// so image embeds (`![[file.png]]`) are already converted to `<img>` tags
/// and won't match TRANSCLUSION_RE.
///
/// The text brought in has its code taken out by the same `mask` as the note
/// that embeds it, so the later passes leave that code alone too. For a whole
/// note and for a section the code is read from the embedded note as a whole,
/// not from the piece brought in. A block is one line and is read on its own.
fn resolve_transclusions(content: &str, index: &VaultIndex, mask: &mut CodeMask) -> String {
    transform_outside_fences(content, |line| {
        TRANSCLUSION_RE
            .replace_all(line, |caps: &regex::Captures| {
                // `shown` is the match as it stands in the line; the name and
                // the heading that are looked up are the text as written.
                let name_shown = caps[1].trim();
                let name = mask.restore(name_shown);
                let name = name.as_str();
                let block_id = caps.get(2).map(|m| m.as_str());
                let heading_shown = caps.get(3).map(|m| m.as_str().trim());

                if let Some(block_id) = block_id {
                    // Block transclusion: inline the specific paragraph
                    if let Some(blocks) = index.block_map.get(name)
                        && let Some(text) = blocks.get(block_id)
                    {
                        return mask.hide(text);
                    }
                    format!("{name_shown}#^{block_id}")
                } else if let Some(heading_shown) = heading_shown {
                    // Heading transclusion: inline content under a specific heading
                    let heading = mask.restore(heading_shown);
                    if let Some(&target_idx) = index.name_map.get(name) {
                        let target_content = &index.posts[target_idx].raw_content;
                        let body = mask.hide(&strip_frontmatter(target_content));
                        heading_section(&body, &heading, mask).unwrap_or_else(|| {
                            eprintln!("warning: heading '{heading}' not found in '{name}'");
                            format!("{name_shown}#{heading_shown}")
                        })
                    } else {
                        format!("{name_shown}#{heading_shown}")
                    }
                } else if let Some(&target_idx) = index.name_map.get(name) {
                    // Full-note transclusion
                    let target_content = &index.posts[target_idx].raw_content;
                    mask.hide(&strip_frontmatter(target_content))
                } else {
                    name_shown.to_string()
                }
            })
            .to_string()
    })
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
fn convert_wikilinks(
    content: &str,
    index: &VaultIndex,
    kinds: Option<&[EntryKind]>,
    mask: &CodeMask,
) -> String {
    let kind_of = |idx: usize| kinds.map_or(EntryKind::Post, |k| k[idx]);
    transform_outside_fences(content, |line| {
        WIKILINK_RE
            .replace_all(line, |caps: &regex::Captures| {
                // A link that is made is made from the text as written. A
                // link that is not made leaves its text as it stands in the
                // line (`shown`).
                let target_shown = caps[1].trim();
                let target_name = mask.restore(target_shown);
                let target_name = target_name.as_str();
                let heading_raw = caps.get(2).map(|m| mask.restore(m.as_str().trim()));
                let heading_raw = heading_raw.as_deref();
                let alias_shown = caps.get(3).map(|m| m.as_str().trim());
                let alias = alias_shown.map(|alias| mask.restore(alias));
                let alias = alias.as_deref();

                let Some(&target_idx) = index.name_map.get(target_name) else {
                    return alias_shown.unwrap_or(target_shown).to_string();
                };
                match kind_of(target_idx) {
                    EntryKind::SitePage => alias_shown.unwrap_or(target_shown).to_string(),
                    EntryKind::RetiredHomepage => {
                        format!(
                            r#"<a href="/">{}</a>"#,
                            html_escape(alias.unwrap_or(target_name))
                        )
                    }
                    EntryKind::Post => {
                        post_link(index, target_idx, target_name, heading_raw, alias)
                    }
                }
            })
            .to_string()
    })
}

/// Anchor to a post, with a validated heading fragment or a block fragment.
fn post_link(
    index: &VaultIndex,
    target_idx: usize,
    target_name: &str,
    heading_raw: Option<&str>,
    alias: Option<&str>,
) -> String {
    let slug = &index.posts[target_idx].slug;

    // Determine fragment: block reference (^id) or heading reference
    let (fragment, is_block_ref) = match heading_raw {
        // Block reference: no slugification needed. It goes into `href`,
        // so it is escaped like any other text written into a tag.
        Some(h) if h.starts_with('^') => (Some(format!("#{}", html_escape(h))), true),
        Some(h) => {
            // Heading reference — slugify and validate
            let h_slug = crate::scanner::slugify_heading(h);
            let valid = index
                .heading_map
                .get(target_name)
                .is_some_and(|headings| headings.contains(&h_slug));
            if !valid {
                eprintln!("warning: heading '{h}' not found in '{target_name}'");
            }
            (valid.then(|| format!("#{h_slug}")), false)
        }
        None => (None, false),
    };

    let href = match &fragment {
        Some(frag) => format!("/posts/{slug}{frag}"),
        None => format!("/posts/{slug}"),
    };
    let display = match (alias, heading_raw, is_block_ref) {
        (Some(a), _, _) => html_escape(a),
        (None, Some(h), false) if fragment.is_some() => {
            format!("{} &gt; {}", html_escape(target_name), html_escape(h))
        }
        // Block ref or invalid heading: show the note name only.
        (None, Some(_), _) | (None, None, _) => html_escape(target_name),
    };
    format!(r#"<a href="{href}">{display}</a>"#)
}

/// Convert Obsidian callout syntax to HTML divs.
///
/// Input:
/// ```text
/// > [!note] Optional Title
/// > Content line
/// ```
///
/// Output:
/// ```html
/// <div class="callout callout-note">
/// <div class="callout-title">Optional Title</div>
/// <p>Content line</p>
/// </div>
/// ```
///
/// The title is written into an HTML block, where Markdown is not read, so
/// code in a title shows as the text it is, backticks included.
fn convert_callouts(content: &str, mask: &CodeMask) -> String {
    let callout_start = &*CALLOUT_START_RE;
    let mut result = Vec::new();
    let mut lines = content.lines().peekable();

    while let Some(line) = lines.next() {
        if let Some(caps) = callout_start.captures(line) {
            let callout_type = caps[1].to_lowercase();
            let collapse_marker = caps.get(2).map(|m| m.as_str());
            let title = mask.restore(caps[3].trim());
            let body = collect_callout_body(&mut lines);

            match collapse_marker {
                Some("-") | Some("+") => {
                    render_collapsible_callout(
                        &mut result,
                        &callout_type,
                        &title,
                        &body,
                        collapse_marker.unwrap(),
                    );
                }
                _ => {
                    render_static_callout(&mut result, &callout_type, &title, &body);
                }
            }
        } else {
            result.push(line.to_string());
        }
    }

    result.join("\n")
}

/// Collect callout body lines (lines starting with `> `) from the iterator.
fn collect_callout_body(lines: &mut std::iter::Peekable<std::str::Lines<'_>>) -> String {
    let mut body_lines = Vec::new();
    while let Some(next) = lines.peek() {
        if let Some(stripped) = next.strip_prefix("> ") {
            body_lines.push(stripped.to_string());
            lines.next();
        } else if next.starts_with('>') {
            body_lines.push(String::new());
            lines.next();
        } else {
            break;
        }
    }
    body_lines.join("\n")
}

/// Render a collapsible callout as `<details>/<summary>`.
fn render_collapsible_callout(
    result: &mut Vec<String>,
    callout_type: &str,
    title: &str,
    body: &str,
    marker: &str,
) {
    let open_attr = if marker == "+" { " open" } else { "" };
    result.push(format!(
        r#"<details class="callout callout-{callout_type}"{open_attr}>"#
    ));
    let summary = if !title.is_empty() {
        html_escape(title)
    } else {
        callout_type.to_string()
    };
    result.push(format!(
        r#"<summary class="callout-title">{summary}</summary>"#
    ));
    result.push(String::new());
    result.push(body.to_string());
    result.push(String::new());
    result.push("</details>".to_string());
}

/// Render a static (non-collapsible) callout as `<div>`.
fn render_static_callout(result: &mut Vec<String>, callout_type: &str, title: &str, body: &str) {
    result.push(format!(r#"<div class="callout callout-{callout_type}">"#));
    if !title.is_empty() {
        result.push(format!(
            r#"<div class="callout-title">{}</div>"#,
            html_escape(title)
        ));
    }
    result.push(String::new());
    result.push(body.to_string());
    result.push(String::new());
    result.push("</div>".to_string());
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
    let mut counter = 0;

    FENCE_RE
        .replace_all(content, |caps: &regex::Captures| {
            let lang = &caps[1];
            // caps[2] = the info string; caps[3] = diagram source. The
            // caption goes into HTML and the source to the renderer, so both
            // are read as written.
            let Some(info) = parse_fence_info(&mask.restore(&caps[2])) else {
                // An info string the preprocessor does not own: the fence stays
                // the code block it was.
                return caps[0].to_string();
            };
            let source = &mask.restore(&caps[3]);
            counter += 1;

            let rendered = render(lang, source, info.format.as_deref(), counter, slug, assets);
            match info.caption {
                Some(caption) if !is_render_fallback(&rendered) => {
                    figure_with_caption(&rendered, &caption)
                }
                _ => rendered,
            }
        })
        .to_string()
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
                    eprintln!("warning: failed to write {}: {e}", path.display());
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
            eprintln!("warning: d2 {format:?} rendering failed for {slug}: {e}");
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
                eprintln!("warning: d2 ascii output was not UTF-8 for {slug}: {e}");
                "<!-- d2 ascii render failed: not UTF-8 -->".to_string()
            }
        },
        Err(e) => {
            eprintln!("warning: d2 text rendering failed for {slug}-{counter}: {e}");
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
                    eprintln!("warning: failed to write {}: {e}", path.display());
                    return format!("<!-- {lang} render failed: {e} -->");
                }
                format!(r#"<img src="{url}/{filename}" class="diagram diagram-{lang}" alt="" />"#)
            } else {
                format!(r#"<div class="diagram diagram-{lang}">{svg}</div>"#)
            }
        }
        Err(e) => {
            eprintln!("warning: {lang} rendering failed for {slug}: {e}");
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
        eprintln!("warning: {lang} rendering failed for {slug}: {e}");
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
                        eprintln!("warning: failed to write {}: {e}", path.display());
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
                eprintln!("warning: {lang} {variant} theme rendering failed for {slug}: {e}");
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

    /// The highlight pass over a text that holds no code.
    fn convert_highlights(content: &str) -> String {
        super::convert_highlights(content, &CodeMask::default())
    }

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
        }
    }

    // A pass may match text that holds code: a caption, an alias, a title.
    // What it writes into a tag is that text as written, escaped, never the
    // mark, so the code cannot come back as markup.

    #[test]
    fn test_code_in_an_image_caption_is_escaped_into_the_alt_text() {
        let (mask, mark) = hidden_code();
        let (content, _) =
            convert_image_embeds(&format!("![[a.png|{mark}]]"), POST_ASSET_URL, &mask);
        assert_eq!(
            mask.restore(&content),
            format!(r#"<img src="/assets/a.png" alt="{CODE_AS_TEXT}" />"#)
        );
    }

    #[test]
    fn test_code_in_an_image_name_is_escaped_into_the_source() {
        let (mask, mark) = hidden_code();
        let (content, images) =
            convert_image_embeds(&format!("![[a{mark}.png]]"), POST_ASSET_URL, &mask);
        assert_eq!(
            mask.restore(&content),
            format!(r#"<img src="/assets/a{CODE_AS_TEXT}.png" alt="" />"#)
        );
        assert_eq!(images, ["a`\"><script>`.png"]);
    }

    #[test]
    fn test_code_in_a_link_is_escaped_into_the_anchor() {
        let (mask, mark) = hidden_code();
        let index = index_with_target();
        let content = convert_wikilinks(
            &format!("[[Target|{mark}]] and [[Target#^{mark}]]"),
            &index,
            None,
            &mask,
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
        let (mask, mark) = hidden_code();
        let index = index_with_target();
        let content = convert_wikilinks(&format!("[[Missing|see {mark}]]"), &index, None, &mask);
        assert_eq!(content, format!("see {mark}"));
    }

    #[test]
    fn test_code_in_a_highlight_is_escaped_with_its_body() {
        let (mask, mark) = hidden_code();
        let content = super::convert_highlights(&format!("==see {mark}=="), &mask);
        assert_eq!(
            mask.restore(&content),
            format!("<mark>see {CODE_AS_TEXT}</mark>")
        );
    }

    #[test]
    fn test_code_in_a_callout_title_is_escaped_into_the_title() {
        let (mask, mark) = hidden_code();
        for (opener, title_tag) in [
            ("> [!note]", "div"),
            ("> [!note]-", "summary"),
            ("> [!note]+", "summary"),
        ] {
            let content = convert_callouts(&format!("{opener} see {mark}\n> body {mark}"), &mask);
            let content = mask.restore(&content);
            assert!(
                content.contains(&format!(
                    r#"<{title_tag} class="callout-title">see {CODE_AS_TEXT}</{title_tag}>"#
                )),
                "{opener}: {content}"
            );
            // The body is Markdown again, after a blank line: the code is
            // back where the note had it.
            assert!(
                content.contains("\n\nbody `\"><script>`\n\n"),
                "{opener}: {content}"
            );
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

    #[test]
    fn test_page_namespace_rewrites_embeds_and_markdown_images() {
        let (embeds, embedded) =
            convert_image_embeds("![[a b.png|200]]", PAGE_ASSET_URL, &CodeMask::default());
        assert_eq!(
            embeds,
            r#"<img src="/assets/pages/a b.png" alt="" width="200" />"#
        );
        assert_eq!(embedded, vec!["a b.png".to_string()]);
        let (markdown, _) =
            convert_markdown_images("![x](p.png)", PAGE_ASSET_URL, &CodeMask::default());
        assert_eq!(markdown, "![x](/assets/pages/p.png)");
    }

    #[test]
    fn test_image_embed_with_dot_dot_keeps_the_file_name_only() {
        let (content, images) =
            convert_image_embeds("![[../../x.png]]", POST_ASSET_URL, &CodeMask::default());
        assert_eq!(content, r#"<img src="/assets/x.png" alt="" />"#);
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
            r#"<img src="/assets/figure.png" alt="그림 7.1: 피벗 $A[r] = 4$를 기준으로 재배치된다." />"#
        );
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

    #[test]
    fn convert_highlights_equals_in_fenced_code_stays_literal() {
        let input = "==🔴outside==\n```\n==changed=0==\n```";
        let result = convert_highlights(input);
        assert!(result.contains(r#"<mark class="hl-red">outside</mark>"#));
        assert!(result.contains("==changed=0=="));
    }
}
