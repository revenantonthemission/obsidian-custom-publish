//! Publication catalog (U1 BR2.1–BR2.8): classifies every scanned note as a
//! post, a site page or the retired homepage note, checks the publishing
//! boundary, and hands later passes two read-only views.
//!
//! Classification is folder-first (BR2.1): every note from the pages folder is
//! a site page and its `visibility` is never read. Posts-folder notes are
//! classified by `visibility` (BR2.2). Every finding of BR2.2–BR2.6 is
//! collected in one batch, sorted by (path, code, other path) and reported
//! before anything is stamped or written (BR2.7).
//!
//! The same batch holds what stops a run in the text of a note (`stops.rs`):
//! a link or an embed that names no published note, and a notation that the
//! site cannot show.

use std::collections::HashMap;

use crate::stops::Stop;
use crate::transform::{NoteEmbed, masked_body, note_embeds, transform_outside_fences};
use crate::types::{NoteSource, PostMeta, RawVisibility, VaultIndex};

/// Publication scope of a posts-folder note's `visibility` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicationScope {
    Post,
    Homepage,
}

/// The publication decision for one scanned note (entities.md CatalogEntry).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// A posts-folder note: listed, indexed and written under `posts/`.
    Post,
    /// A pages-folder note: written under `pages/`, never listed.
    SitePage,
    /// The retired `visibility: homepage` note: never written; links to it
    /// render as `/`.
    RetiredHomepage,
}

impl EntryKind {
    /// The word PUB008 uses for the clashing note.
    fn noun(self) -> &'static str {
        match self {
            EntryKind::Post => "post",
            EntryKind::SitePage => "site page",
            EntryKind::RetiredHomepage => "retired homepage note",
        }
    }
}

/// Stable diagnostic vocabulary. PUB002 is retired (BR2.3); codes outside
/// this enum cannot be emitted. The order is the sort order within one path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiagnosticCode {
    /// Unknown `visibility` value or type in the posts folder.
    Pub001,
    /// More than one homepage note.
    Pub003,
    /// Whole transclusion of the retired homepage note.
    Pub004,
    /// Heading transclusion of the retired homepage note.
    Pub005,
    /// Block transclusion of the retired homepage note.
    Pub006,
    /// Output write failure (raised by the writer, not the catalog).
    Pub007,
    /// A site page shares its slug with another note, or a post shares its
    /// slug with the retired homepage note.
    Pub008,
    /// Transclusion of a site page.
    Pub009,
    /// A link or an embed names a note that is not published.
    Pub010,
    /// A notation whose result the site cannot show: a search query block,
    /// a Bases block, an embed of a canvas or of a base.
    Pub011,
}

impl DiagnosticCode {
    pub fn as_str(self) -> &'static str {
        match self {
            DiagnosticCode::Pub001 => "PUB001",
            DiagnosticCode::Pub003 => "PUB003",
            DiagnosticCode::Pub004 => "PUB004",
            DiagnosticCode::Pub005 => "PUB005",
            DiagnosticCode::Pub006 => "PUB006",
            DiagnosticCode::Pub007 => "PUB007",
            DiagnosticCode::Pub008 => "PUB008",
            DiagnosticCode::Pub009 => "PUB009",
            DiagnosticCode::Pub010 => "PUB010",
            DiagnosticCode::Pub011 => "PUB011",
        }
    }
}

/// One publication-boundary finding. `path` is the offending note (for
/// PUB008 the site page, else the post); `other_path` is the clashing note (PUB008 only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicationDiagnostic {
    pub code: DiagnosticCode,
    pub path: String,
    pub other_path: Option<String>,
    pub detail: String,
}

/// Sort a batch into the reporting order (path, code, other path) (BR2.7).
/// The sort is stable, so findings with equal keys keep document order.
pub fn sort_diagnostics(diags: &mut [PublicationDiagnostic]) {
    diags.sort_by(|a, b| {
        (a.path.as_str(), a.code, &a.other_path).cmp(&(b.path.as_str(), b.code, &b.other_path))
    });
}

/// Exact stderr line for one diagnostic: `CODE path: detail`.
pub fn format_diagnostic(d: &PublicationDiagnostic) -> String {
    format!("{} {}: {}", d.code.as_str(), d.path, d.detail)
}

/// Print one line per diagnostic to stderr in batch order.
pub fn report_diagnostics(diags: &[PublicationDiagnostic]) {
    for d in diags {
        eprintln!("{}", format_diagnostic(d));
    }
}

/// Parse an authored `visibility` value into a scope (BR2.2). Anything but the
/// exact lowercase scalars `post`/`homepage` is an error carrying the value.
pub fn parse_scope(visibility: &Option<RawVisibility>) -> Result<PublicationScope, String> {
    match visibility {
        None => Ok(PublicationScope::Post),
        Some(RawVisibility::Scalar(s)) if s == "post" => Ok(PublicationScope::Post),
        Some(RawVisibility::Scalar(s)) if s == "homepage" => Ok(PublicationScope::Homepage),
        Some(RawVisibility::Scalar(s)) => Err(format!("unknown visibility value {s:?}")),
        Some(RawVisibility::NonScalar(repr)) => Err(format!("non-scalar visibility value {repr}")),
    }
}

/// Validated publication catalog: the only supplier of notes downstream.
///
/// `link_targets()` holds every entry and is used only to decide how a link
/// renders (BR3.1–BR3.3). `posts_only()` holds posts only and feeds meta,
/// posts, graph, search, previews, nav tree, backlinks and related posts
/// (BR2.8); site pages and the retired note are absent from its notes and
/// lookup maps, so a discovery builder cannot see them even by name.
#[derive(Debug)]
pub struct PublicationCatalog {
    link_targets: VaultIndex,
    kinds: Vec<EntryKind>,
    posts_only: VaultIndex,
    draft_link_warnings: Vec<String>,
}

impl PublicationCatalog {
    /// Classify and check every note, or fail with the whole sorted batch.
    pub fn build(index: VaultIndex) -> Result<PublicationCatalog, Vec<PublicationDiagnostic>> {
        let mut diags = Vec::new();
        let kinds = classify(&index, &mut diags);
        check_homepage_cardinality(&index, &kinds, &mut diags);
        check_slug_clashes(&index, &kinds, &mut diags);
        check_embeds(&index, &kinds, &mut diags);
        let draft_link_warnings = check_text(&index, &kinds, &mut diags);

        if !diags.is_empty() {
            sort_diagnostics(&mut diags);
            return Err(diags);
        }

        let kinds: Vec<EntryKind> = kinds.into_iter().map(Option::unwrap).collect();
        let posts_only = filtered_index(&index, &kinds, EntryKind::Post);
        Ok(PublicationCatalog {
            link_targets: index,
            kinds,
            posts_only,
            draft_link_warnings,
        })
    }

    /// One warning line for each note and each way it writes a link to a
    /// note that waits in `Drafts` (`stops.rs`), in the order of the notes.
    /// The site shows such a link as its words. The caller prints the lines
    /// of the scan it publishes from.
    pub fn draft_link_warnings(&self) -> &[String] {
        &self.draft_link_warnings
    }

    /// Link-rendering view: every entry.
    pub fn link_targets(&self) -> &VaultIndex {
        &self.link_targets
    }

    /// Discovery view: posts only.
    pub fn posts_only(&self) -> &VaultIndex {
        &self.posts_only
    }

    /// Kind of every entry, parallel to `link_targets().posts`. The transform
    /// uses it to decide how a wikilink renders (BR3.1–BR3.3).
    pub fn kinds(&self) -> &[EntryKind] {
        &self.kinds
    }

    /// Kind of the entry at `idx` within `link_targets().posts`.
    pub fn kind_of(&self, idx: usize) -> EntryKind {
        self.kinds[idx]
    }

    /// Index of the retired homepage note within `link_targets().posts`.
    pub fn retired_idx(&self) -> Option<usize> {
        self.kinds
            .iter()
            .position(|k| *k == EntryKind::RetiredHomepage)
    }

    /// The retired homepage note, when the posts folder still holds one.
    pub fn retired(&self) -> Option<&PostMeta> {
        self.retired_idx().map(|i| &self.link_targets.posts[i])
    }

    /// Indices of the site pages within `link_targets().posts`, in scan order.
    pub fn site_page_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.kinds
            .iter()
            .enumerate()
            .filter(|(_, k)| **k == EntryKind::SitePage)
            .map(|(i, _)| i)
    }

    /// The site pages, in scan order (slug, source, path).
    pub fn site_pages(&self) -> impl Iterator<Item = &PostMeta> + '_ {
        self.site_page_indices()
            .map(|i| &self.link_targets.posts[i])
    }
}

fn path_of(note: &PostMeta) -> String {
    note.file_path.display().to_string()
}

/// BR2.1–BR2.2: folder first, then `visibility` for posts-folder notes. An
/// unclassifiable note gets PUB001 and no kind.
fn classify(index: &VaultIndex, diags: &mut Vec<PublicationDiagnostic>) -> Vec<Option<EntryKind>> {
    index
        .posts
        .iter()
        .map(|note| {
            if note.source == NoteSource::Pages {
                return Some(EntryKind::SitePage);
            }
            match parse_scope(&note.visibility) {
                Ok(PublicationScope::Post) => Some(EntryKind::Post),
                Ok(PublicationScope::Homepage) => Some(EntryKind::RetiredHomepage),
                Err(detail) => {
                    diags.push(PublicationDiagnostic {
                        code: DiagnosticCode::Pub001,
                        path: path_of(note),
                        other_path: None,
                        detail,
                    });
                    None
                }
            }
        })
        .collect()
}

/// BR2.3: zero homepage notes is fine; more than one is PUB003.
fn check_homepage_cardinality(
    index: &VaultIndex,
    kinds: &[Option<EntryKind>],
    diags: &mut Vec<PublicationDiagnostic>,
) {
    let mut paths: Vec<String> = index
        .posts
        .iter()
        .zip(kinds)
        .filter(|(_, k)| **k == Some(EntryKind::RetiredHomepage))
        .map(|(note, _)| path_of(note))
        .collect();
    if paths.len() < 2 {
        return;
    }
    paths.sort();
    diags.push(PublicationDiagnostic {
        code: DiagnosticCode::Pub003,
        path: paths[0].clone(),
        other_path: None,
        detail: format!(
            "{} homepage sources declared: {}",
            paths.len(),
            paths.join(", ")
        ),
    });
}

/// BR2.4: a site page shares its slug with no other note, and a post shares
/// its slug with no retired homepage note. One PUB008 per clashing pair; the
/// published note (site page, else post) is `path`, and for two site pages
/// the earlier path is. A post/retired clash must fail: output looks bodies
/// up by slug, so the private note's body could otherwise be published under
/// the post's metadata (FR2.2, review R-01). Two posts sharing a slug keep
/// the scanner's warning and are not checked here.
fn check_slug_clashes(
    index: &VaultIndex,
    kinds: &[Option<EntryKind>],
    diags: &mut Vec<PublicationDiagnostic>,
) {
    let mut by_slug: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, note) in index.posts.iter().enumerate() {
        by_slug.entry(note.slug.as_str()).or_default().push(i);
    }

    for (slug, members) in by_slug {
        for (n, &a) in members.iter().enumerate() {
            for &b in &members[n + 1..] {
                let Some((published, other)) = clash_pair(index, kinds, a, b) else {
                    continue;
                };
                let published_kind = kinds[published].map_or("note", EntryKind::noun);
                let other_kind = kinds[other].map_or("note", EntryKind::noun);
                let other_path = path_of(&index.posts[other]);
                diags.push(PublicationDiagnostic {
                    code: DiagnosticCode::Pub008,
                    path: path_of(&index.posts[published]),
                    detail: format!(
                        "{published_kind} slug \"{slug}\" clashes with {other_kind} {other_path}"
                    ),
                    other_path: Some(other_path),
                });
            }
        }
    }
}

/// The (published, other) order of two same-slug notes when they clash under
/// BR2.4, or `None` when they may share the slug (post/post, or a pair where
/// neither is a site page and no post meets the retired note).
fn clash_pair(
    index: &VaultIndex,
    kinds: &[Option<EntryKind>],
    a: usize,
    b: usize,
) -> Option<(usize, usize)> {
    match (kinds[a], kinds[b]) {
        (Some(EntryKind::SitePage), Some(EntryKind::SitePage)) => {
            if path_of(&index.posts[a]) <= path_of(&index.posts[b]) {
                Some((a, b))
            } else {
                Some((b, a))
            }
        }
        (Some(EntryKind::SitePage), _) => Some((a, b)),
        (_, Some(EntryKind::SitePage)) => Some((b, a)),
        (Some(EntryKind::Post), Some(EntryKind::RetiredHomepage)) => Some((a, b)),
        (Some(EntryKind::RetiredHomepage), Some(EntryKind::Post)) => Some((b, a)),
        _ => None,
    }
}

/// BR2.5–BR2.6: no published body (posts, site pages, and notes that failed
/// classification) embeds the retired note or a site page. The retired note's
/// own body is not checked: it is never published. An embed written inside
/// code is text and is skipped. The body is read the way the transform reads
/// it (`transform::masked_body`), so the check sees every embed that the
/// transform would bring in from the note itself. What an embedded note
/// embeds in turn is seen where that note is checked.
///
/// The transform reads a part of a note on its own when it brings it into
/// another note, and such a part can show an embed where the whole note
/// shows code. So the transform keeps the rule a second time and brings
/// nothing but posts (`transform::Embeds`).
fn check_embeds(
    index: &VaultIndex,
    kinds: &[Option<EntryKind>],
    diags: &mut Vec<PublicationDiagnostic>,
) {
    let mut protected: HashMap<&str, EntryKind> = HashMap::new();
    for (note, kind) in index.posts.iter().zip(kinds) {
        if let Some(kind @ (EntryKind::SitePage | EntryKind::RetiredHomepage)) = kind {
            protected.insert(note.title.as_str(), *kind);
        }
    }
    if protected.is_empty() {
        return;
    }

    for (note, kind) in index.posts.iter().zip(kinds) {
        if *kind == Some(EntryKind::RetiredHomepage) {
            continue;
        }
        let (mask, body) = masked_body(&note.raw_content);
        transform_outside_fences(&body, |line| {
            // The embeds as the transform reads them (`note_embeds`): the
            // name stands in front of a bar, so `![[Page|words]]` names the
            // note `Page` here as it does there.
            for embed in note_embeds(line) {
                // Without a name the embed brings a part of the note itself.
                let Some(name) = embed.name else { continue };
                let name = mask.restore(name);
                // The note the transform would bring in for this name
                // (`VaultIndex::resolve_name`): `![[page.md]]` and
                // `![[PAGE]]` embed the same note as `![[Page]]`. A name
                // that is a protected note's own name counts whatever the
                // name resolves to.
                let resolved =
                    index
                        .resolve_name(&name)
                        .and_then(|idx| kinds[idx])
                        .filter(|kind| {
                            matches!(kind, EntryKind::SitePage | EntryKind::RetiredHomepage)
                        });
                let Some(target) = protected.get(name.as_str()).copied().or(resolved) else {
                    continue;
                };
                let matched = mask.restore(&line[embed.range.clone()]);
                diags.push(embed_diagnostic(note, target, &embed, &matched));
            }
            line.to_string()
        });
    }
}

/// What stops a run in the text of a published note (`stops.rs`): a link or
/// an embed that names no note is PUB010, and a notation that the site
/// cannot show is PUB011. One finding for each way it is written in the
/// note, in the order the note has them.
///
/// A link to a note that waits in `Drafts` does not stop the run. The
/// warning lines for those links are returned, in the order of the notes.
///
/// Every note is read but the retired homepage note, which is never
/// published. A name is looked up among all notes of the run, so a link to a
/// site page or to the retired note is no finding: the transform writes the
/// one as its words and the other as a link to `/` (BR3.1–BR3.3).
fn check_text(
    index: &VaultIndex,
    kinds: &[Option<EntryKind>],
    diags: &mut Vec<PublicationDiagnostic>,
) -> Vec<String> {
    let mut draft_link_warnings = Vec::new();
    for (note, kind) in index.posts.iter().zip(kinds) {
        if *kind == Some(EntryKind::RetiredHomepage) {
            continue;
        }
        let text = crate::stops::read(index, &note.raw_content);
        draft_link_warnings.extend(
            text.draft_links
                .iter()
                .map(|link| link.warning(&note.file_path)),
        );
        for found in text.stops {
            let code = match found.stop {
                Stop::MissingLink | Stop::MissingEmbed => DiagnosticCode::Pub010,
                Stop::QueryBlock | Stop::BaseBlock | Stop::CanvasEmbed | Stop::BaseEmbed => {
                    DiagnosticCode::Pub011
                }
            };
            diags.push(PublicationDiagnostic {
                code,
                path: path_of(note),
                other_path: None,
                detail: found.detail(),
            });
        }
    }
    draft_link_warnings
}

fn embed_diagnostic(
    note: &PostMeta,
    target: EntryKind,
    embed: &NoteEmbed<'_>,
    matched: &str,
) -> PublicationDiagnostic {
    let form = if embed.block.is_some() {
        2
    } else if embed.heading.is_some() {
        1
    } else {
        0
    };
    let (code, detail) = match target {
        EntryKind::SitePage => (
            DiagnosticCode::Pub009,
            format!(
                "{} transclusion of site page: {matched}",
                ["whole", "heading", "block"][form]
            ),
        ),
        _ => (
            [
                DiagnosticCode::Pub004,
                DiagnosticCode::Pub005,
                DiagnosticCode::Pub006,
            ][form],
            format!(
                "{} transclusion of homepage source: {matched}",
                ["full", "heading", "block"][form]
            ),
        ),
    };
    PublicationDiagnostic {
        code,
        path: path_of(note),
        other_path: None,
        detail,
    }
}

/// Clone the entries of one kind into a fresh index, rebuilding every lookup
/// map so other entries cannot be resolved from the view.
fn filtered_index(index: &VaultIndex, kinds: &[EntryKind], keep: EntryKind) -> VaultIndex {
    let posts: Vec<PostMeta> = index
        .posts
        .iter()
        .zip(kinds)
        .filter(|(_, k)| **k == keep)
        .map(|(p, _)| p.clone())
        .collect();

    let slug_map: HashMap<String, usize> = posts
        .iter()
        .enumerate()
        .map(|(i, p)| (p.slug.clone(), i))
        .collect();
    let name_map: HashMap<String, usize> = posts
        .iter()
        .enumerate()
        .map(|(i, p)| (p.title.clone(), i))
        .collect();
    let heading_map = index
        .heading_map
        .iter()
        .filter(|(title, _)| name_map.contains_key(*title))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let block_map = index
        .block_map
        .iter()
        .filter(|(title, _)| name_map.contains_key(*title))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    VaultIndex {
        posts,
        slug_map,
        name_map,
        heading_map,
        block_map,
        // A view for discovery asks nothing of drafts.
        drafts: Vec::new(),
    }
}
