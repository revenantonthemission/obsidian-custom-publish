use regex::Regex;
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use lindera::dictionary::DictionaryKind;
use lindera::mode::Mode;
use lindera::segmenter::Segmenter;
use lindera::tokenizer::Tokenizer;
use serde::Serialize;

use crate::syntax::{
    BLOCK_REF_STRIP_RE, EMBED_OR_WIKILINK_RE, HTML_TAG_RE, INLINE_MARKDOWN_RE, MARKDOWN_LINK_RE,
    is_text_by_a_backslash,
};
use crate::transform::{strip_frontmatter, strip_marker_prefixes};
use crate::types::VaultIndex;

/// Inline markdown delimiters except `==`, which is handled by
/// `strip_marker_prefixes` so that recognized marker emojis are stripped
/// together with their `==` delimiters (Contract 2).
static INLINE_MARKDOWN_NO_EQ: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\*{1,2}|_{1,2}|`|~~)").unwrap());

#[derive(Debug, Serialize)]
pub struct SearchIndex {
    pub documents: Vec<SearchDocument>,
    pub inverted_index: BTreeMap<String, Vec<SearchHit>>,
}

#[derive(Debug, Serialize)]
pub struct SearchDocument {
    pub slug: String,
    pub title: String,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub doc_idx: usize,
    pub count: usize,
}

/// Maximum characters for search snippets.
const SNIPPET_MAX_CHARS: usize = 200;
/// Minimum token length to include in index (filters particles/punctuation).
const MIN_TOKEN_CHARS: usize = 2;
/// Boost multiplier for title tokens in the inverted index.
const TITLE_TOKEN_BOOST: usize = 2;

/// Build a full-text search index from all posts in the vault.
///
/// Uses lindera with the Korean MeCab dictionary for morphological tokenization,
/// which correctly segments Korean text that has no spaces between morphemes.
pub fn build_search_index(index: &VaultIndex) -> SearchIndex {
    let tokenizer = build_tokenizer();

    let mut documents = Vec::with_capacity(index.posts.len());
    let mut inverted_index: BTreeMap<String, Vec<SearchHit>> = BTreeMap::new();

    for (doc_idx, post) in index.posts.iter().enumerate() {
        let plain_text = strip_markdown(&post.raw_content);
        let snippet = make_snippet(&plain_text, SNIPPET_MAX_CHARS);

        documents.push(SearchDocument {
            slug: post.slug.clone(),
            title: post.title.clone(),
            snippet,
        });

        // Tokenize and build inverted index
        let tokens = tokenize_text(&tokenizer, &plain_text);

        // Also tokenize the title with higher implicit weight (by including it)
        let title_tokens = tokenize_text(&tokenizer, &post.title);

        let mut token_counts: HashMap<String, usize> = HashMap::new();

        // Title tokens boosted
        for token in &title_tokens {
            *token_counts.entry(token.clone()).or_default() += TITLE_TOKEN_BOOST;
        }

        for token in &tokens {
            *token_counts.entry(token.clone()).or_default() += 1;
        }

        for (token, count) in token_counts {
            inverted_index
                .entry(token)
                .or_default()
                .push(SearchHit { doc_idx, count });
        }
    }

    SearchIndex {
        documents,
        inverted_index,
    }
}

/// Create a lindera tokenizer with the Korean dictionary.
fn build_tokenizer() -> Tokenizer {
    let dictionary = lindera::dictionary::load_embedded_dictionary(DictionaryKind::KoDic)
        .expect("failed to load Korean dictionary");
    let segmenter = Segmenter::new(Mode::Normal, dictionary, None);
    Tokenizer::new(segmenter)
}

/// Tokenize text into a vec of normalized token strings.
/// Filters out tokens shorter than 2 characters (particles, punctuation).
fn tokenize_text(tokenizer: &Tokenizer, text: &str) -> Vec<String> {
    let tokens = tokenizer.tokenize(text).unwrap_or_default();
    tokens
        .into_iter()
        .map(|t| t.surface.to_lowercase())
        .filter(|t: &String| t.chars().count() >= MIN_TOKEN_CHARS)
        .filter(|t: &String| {
            !t.chars()
                .all(|c| c.is_ascii_punctuation() || c.is_whitespace())
        })
        .collect()
}

/// Strip markdown syntax to produce plain text for indexing.
fn strip_markdown(content: &str) -> String {
    let content = strip_frontmatter(content);

    let mut result = Vec::new();
    let mut in_code_fence = false;

    for line in content.lines() {
        // 2. Track and skip fenced code blocks entirely
        if line.starts_with("```") {
            in_code_fence = !in_code_fence;
            continue;
        }
        if in_code_fence {
            continue;
        }

        // 3. Skip horizontal rules (---, ***, ___)
        let trimmed = line.trim();
        if (trimmed.starts_with("---") || trimmed.starts_with("***") || trimmed.starts_with("___"))
            && trimmed
                .chars()
                .all(|c| c == '-' || c == '*' || c == '_' || c == ' ')
            && trimmed.len() >= 3
        {
            continue;
        }

        // 4. Strip heading markers but keep text
        let line = if trimmed.starts_with('#') {
            trimmed.trim_start_matches('#').trim_start()
        } else {
            line
        };

        // 5. Strip HTML tags (callout divs, anchors, etc.)
        let line = HTML_TAG_RE.replace_all(line, "");

        // 6. Strip wikilinks/embeds: [[target|display]] -> display. A link
        // that a backslash turned into text (`\[[Note]]`) stays as written.
        let line = EMBED_OR_WIKILINK_RE.replace_all(&line, |caps: &regex::Captures| {
            if is_text_by_a_backslash(&line, caps) {
                return caps[0].to_string();
            }
            caps.get(2)
                .or_else(|| caps.get(1))
                .map(|m| m.as_str().to_string())
                .unwrap_or_default()
        });
        // 7. Strip markdown links: [text](url) -> text
        let line = MARKDOWN_LINK_RE.replace_all(&line, "$1");
        // 8. Strip inline markdown except `==`. The `==…==` spans are handled
        // by `strip_marker_prefixes`, which strips the recognized marker prefix
        // and removes the `==` delimiters together (Contract 2).
        let line = INLINE_MARKDOWN_NO_EQ.replace_all(&line, "");
        let line = strip_marker_prefixes(&line);
        // 9. Strip block references
        let line = BLOCK_REF_STRIP_RE.replace_all(&line, "");

        result.push(line.to_string());
    }

    result.join("\n")
}

/// Take the first `max_chars` characters as a snippet.
fn make_snippet(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut s: String = trimmed.chars().take(max_chars).collect();
        s.push_str("...");
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_markdown_removes_marker_emoji_and_delimiters() {
        let stripped = strip_markdown("==🔴important text==");
        assert_eq!(stripped, "important text");
        assert!(!stripped.contains("🔴"));
        assert!(!stripped.contains("=="));
    }

    #[test]
    fn strip_markdown_removes_marker_emoji_from_multiple_spans() {
        let stripped = strip_markdown("before ==🔴highlighted== after");
        assert_eq!(stripped, "before highlighted after");
        assert!(!stripped.contains("🔴"));
        assert!(!stripped.contains("=="));
    }

    #[test]
    fn strip_markdown_keeps_marker_only_body_literal() {
        let stripped = strip_markdown("==🔴==");
        assert_eq!(stripped, "==🔴==");
    }

    #[test]
    fn strip_markdown_keeps_unrecognized_leading_emoji_literal() {
        let stripped = strip_markdown("==🍎text==");
        assert_eq!(stripped, "🍎text");
        assert!(!stripped.contains("=="));
    }

    #[test]
    fn strip_markdown_keeps_fenced_code_untouched() {
        let input = "before ==🔴red==\n```\n==🔴inside==\n```\nafter";
        let stripped = strip_markdown(input);
        // Fenced content is skipped entirely by strip_markdown, so the
        // ==🔴inside== span never reaches strip_marker_prefixes.
        assert!(!stripped.contains("==🔴inside=="));
        assert!(stripped.contains("before red"));
        assert!(stripped.contains("after"));
    }
}
