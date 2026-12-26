use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Returns true if the character is a Korean Hangul syllable, Jamo, or compatibility Jamo.
pub fn is_korean(c: char) -> bool {
    matches!(c, '\u{AC00}'..='\u{D7AF}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}')
}

/// Raw `visibility` frontmatter value as authored, before publication-scope
/// validation. `Scalar` keeps the exact string; `NonScalar` keeps a display
/// representation of a non-string value so diagnostics can show what was found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RawVisibility {
    Scalar(String),
    NonScalar(String),
}

/// The vault folder a note was scanned from (BR1.5). `Notes` sorts before
/// `Pages`, which gives the fixed scan order (slug, source, path) of BR1.7.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum NoteSource {
    /// The posts folder (`Areas/Notes`): posts and the retired homepage note.
    #[default]
    Notes,
    /// The site-pages folder (`Areas/Pages`): every note is a site page.
    Pages,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostMeta {
    pub slug: String,
    pub title: String,
    pub file_path: PathBuf,
    pub tags: Vec<String>,
    pub created: Option<String>,
    pub published: Option<String>,
    pub updated: Option<String>,
    pub is_hub: bool,
    pub hub_parent: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub visibility: Option<RawVisibility>,
    #[serde(default)]
    pub source: NoteSource,
    /// Canonical root of the folder the note came from. The attachment lookup
    /// never searches above it (BR1.6; NFR5.2).
    #[serde(skip)]
    pub source_root: PathBuf,
    /// The note as read: frontmatter and body, composed to NFC, with Obsidian
    /// and HTML comments already removed from the body (`comments.rs`).
    pub raw_content: String,
}

#[derive(Debug)]
pub struct VaultIndex {
    pub posts: Vec<PostMeta>,
    /// slug -> index into posts
    pub slug_map: HashMap<String, usize>,
    /// original filename (without .md) -> index into posts
    pub name_map: HashMap<String, usize>,
    /// title -> list of heading slugs (in document order, with -1/-2 suffixes for duplicates)
    pub heading_map: HashMap<String, Vec<String>>,
    /// title -> (block_id -> paragraph text without the ^block-id annotation)
    pub block_map: HashMap<String, HashMap<String, String>>,
}

impl VaultIndex {
    /// The note that a link names, as Obsidian finds it.
    ///
    /// A link names a note by its file name. The name may carry `.md`, may
    /// carry the folders in front of it, and is compared without regard to
    /// case: `[[Note]]`, `[[Note.md]]`, `[[folder/Note]]` and `[[note]]` all
    /// name `folder/Note.md`. A name written with folders names a note only
    /// when those are the folders the note is in, read from the note
    /// outwards, so a path from the root of the vault and a path from the
    /// folder that is published both fit.
    ///
    /// Every pass that follows a name asks here, so a link, an embed and the
    /// check of what may be embedded cannot disagree on which note is meant.
    pub fn resolve_name(&self, written: &str) -> Option<usize> {
        let written = written.trim();
        if let Some(&idx) = self.name_map.get(written) {
            return Some(idx);
        }

        let path = strip_md(written);
        let mut parts: Vec<&str> = path
            .split('/')
            .map(str::trim)
            .filter(|part| !matches!(*part, "" | "." | ".."))
            .collect();
        let name = parts.pop()?;
        let idx = match self.name_map.get(name) {
            Some(&idx) => idx,
            None => {
                let folded = name.to_lowercase();
                self.posts
                    .iter()
                    .position(|post| post.title.to_lowercase() == folded)?
            }
        };
        in_folders(&self.posts[idx].file_path, &parts).then_some(idx)
    }
}

/// `name` without a `.md` at its end, whatever the case of the extension.
fn strip_md(name: &str) -> &str {
    let cut = name.len().saturating_sub(3);
    match name.get(cut..) {
        Some(end) if end.eq_ignore_ascii_case(".md") && cut > 0 => &name[..cut],
        _ => name,
    }
}

/// True when the folders written in a link, outermost first, are the folders
/// `path` lies in, read from the file outwards. Compared without regard to
/// case and composed (NFC), as note names are.
fn in_folders(path: &std::path::Path, folders: &[&str]) -> bool {
    use unicode_normalization::UnicodeNormalization;

    let mut dirs = path
        .parent()
        .into_iter()
        .flat_map(|parent| parent.components().rev())
        .map(|dir| {
            dir.as_os_str()
                .to_string_lossy()
                .nfc()
                .collect::<String>()
                .to_lowercase()
        });
    folders
        .iter()
        .rev()
        .all(|folder| dirs.next().is_some_and(|dir| dir == folder.to_lowercase()))
}

// --- Link resolution types (Pass 2) ---

#[derive(Debug, Clone)]
pub struct Link {
    pub target_slug: String,
}

#[derive(Debug)]
pub struct LinkGraph {
    /// Per-post forward links (indexed same as VaultIndex.posts)
    pub forward_links: Vec<Vec<Link>>,
    /// Per-post backlink slugs (indexed same as VaultIndex.posts), each once,
    /// in the order of the slugs
    pub backlinks: Vec<Vec<String>>,
}

#[derive(Debug, Serialize)]
pub struct GraphJson {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

#[derive(Debug, Serialize)]
pub struct GraphNode {
    pub slug: String,
    pub title: String,
    pub tags: Vec<String>,
    pub is_hub: bool,
    pub backlink_count: usize,
}

#[derive(Debug, Serialize)]
pub struct GraphEdge {
    pub source: String,
    pub target: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(title: &str, path: &str) -> PostMeta {
        PostMeta {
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
            source_root: PathBuf::from("/vault/Areas/Notes"),
            raw_content: String::new(),
        }
    }

    fn index() -> VaultIndex {
        let posts = vec![
            note("Target Note", "/vault/Areas/Notes/Target Note.md"),
            note("Nested Target", "/vault/Areas/Notes/Sub/Nested Target.md"),
            note("끝.md", "/vault/Areas/Notes/끝.md.md"),
            note("한글 노트", "/vault/Areas/Notes/묶음/한글 노트.md"),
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
        }
    }

    #[test]
    fn a_name_as_written_names_its_note() {
        let index = index();
        assert_eq!(index.resolve_name("Target Note"), Some(0));
        assert_eq!(index.resolve_name("  Target Note "), Some(0));
        assert_eq!(index.resolve_name("No Such Note"), None);
        assert_eq!(index.resolve_name(""), None);
    }

    #[test]
    fn the_extension_is_optional() {
        let index = index();
        assert_eq!(index.resolve_name("Target Note.md"), Some(0));
        assert_eq!(index.resolve_name("Target Note.MD"), Some(0));
        // A note whose own name ends in `.md` is found by that name first.
        assert_eq!(index.resolve_name("끝.md"), Some(2));
        assert_eq!(index.resolve_name("끝.md.md"), Some(2));
        assert_eq!(index.resolve_name(".md"), None);
        // Another extension names a file that is not a note.
        assert_eq!(index.resolve_name("Target Note.png"), None);
    }

    #[test]
    fn case_does_not_matter() {
        let index = index();
        assert_eq!(index.resolve_name("target note"), Some(0));
        assert_eq!(index.resolve_name("TARGET NOTE.md"), Some(0));
    }

    #[test]
    fn folders_must_be_the_folders_of_the_note() {
        let index = index();
        assert_eq!(index.resolve_name("Sub/Nested Target"), Some(1));
        assert_eq!(index.resolve_name("sub/nested target.md"), Some(1));
        assert_eq!(index.resolve_name("Areas/Notes/Sub/Nested Target"), Some(1));
        assert_eq!(index.resolve_name("../Sub/Nested Target.md"), Some(1));
        assert_eq!(index.resolve_name("./Target Note.md"), Some(0));
        assert_eq!(index.resolve_name("묶음/한글 노트"), Some(3));
        assert_eq!(index.resolve_name("Other/Nested Target"), None);
        assert_eq!(index.resolve_name("Sub/Target Note"), None);
        assert_eq!(index.resolve_name("Sub/"), None);
    }
}
