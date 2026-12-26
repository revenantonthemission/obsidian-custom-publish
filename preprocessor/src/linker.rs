use std::collections::BTreeSet;

use crate::links::{Local, inline_links, local};
use crate::syntax::{WIKILINK_RE, frontmatter_range};
use crate::transform::masked_body;
use crate::types::{GraphEdge, GraphJson, GraphNode, Link, LinkGraph, VaultIndex};

/// Parse all links to notes in the vault and build forward/back link maps.
///
/// Both ways of writing a link count: `[[Note]]` and `[text](Note.md)`.
/// Which note a link names is `VaultIndex::resolve_name`, as in the
/// transform, so the graph holds a link exactly when the page shows one.
///
/// A link in the frontmatter counts. In the body, a link written inside code
/// is text and does not count: the body is read the way the transform reads
/// it (`transform::masked_body`). A link to a place in the note itself
/// (`[[#Heading]]`) names no other note and does not count.
///
/// A note's backlinks come in the order of the slugs, each once. They are
/// written to the note's metadata and shown on its page in this order, so
/// the order has to be the same on every run (BR5.6): a hash set gives its
/// members in an order of its own each time.
pub fn resolve_links(index: &VaultIndex) -> LinkGraph {
    let wikilink_re = &*WIKILINK_RE;
    let n = index.posts.len();

    let mut forward_links: Vec<Vec<Link>> = vec![Vec::new(); n];
    let mut backlink_sets: Vec<BTreeSet<String>> = vec![BTreeSet::new(); n];

    for (i, post) in index.posts.iter().enumerate() {
        let frontmatter =
            frontmatter_range(&post.raw_content).map_or("", |range| &post.raw_content[range]);
        let (mask, body) = masked_body(&post.raw_content);
        let markdown_links = inline_links(&body).into_iter().filter_map(|link| {
            match local(&mask.restore(&link.dest)) {
                Some(Local::File { path, .. }) => Some(path),
                _ => None,
            }
        });
        let targets = wikilink_re
            .captures_iter(frontmatter)
            .map(|cap| cap[1].trim().to_string())
            .chain(
                wikilink_re
                    .captures_iter(&body)
                    .map(|cap| mask.restore(cap[1].trim())),
            )
            .chain(markdown_links);
        for target_name in targets {
            // Resolve the name as written to a post.
            if let Some(target_idx) = index.resolve_name(target_name.as_str()) {
                let target_slug = index.posts[target_idx].slug.clone();
                let source_slug = post.slug.clone();

                forward_links[i].push(Link {
                    target_slug: target_slug.clone(),
                });

                backlink_sets[target_idx].insert(source_slug);
            }
        }
    }

    let backlinks = backlink_sets
        .into_iter()
        .map(|set| set.into_iter().collect())
        .collect();

    LinkGraph {
        forward_links,
        backlinks,
    }
}

impl LinkGraph {
    /// Project the link graph into a JSON-serializable node/edge format.
    pub fn to_graph_json(&self, index: &VaultIndex) -> GraphJson {
        let nodes: Vec<GraphNode> = index
            .posts
            .iter()
            .enumerate()
            .map(|(i, post)| GraphNode {
                slug: post.slug.clone(),
                title: post.title.clone(),
                tags: post.tags.clone(),
                is_hub: post.is_hub,
                backlink_count: self.backlinks[i].len(),
            })
            .collect();

        let mut edges = Vec::new();
        for (i, links) in self.forward_links.iter().enumerate() {
            let source = &index.posts[i].slug;
            for link in links {
                edges.push(GraphEdge {
                    source: source.clone(),
                    target: link.target_slug.clone(),
                });
            }
        }

        // Normalize edges so source < target, then sort and dedup
        for edge in &mut edges {
            if edge.source > edge.target {
                std::mem::swap(&mut edge.source, &mut edge.target);
            }
        }
        edges.sort_by(|a, b| (&a.source, &a.target).cmp(&(&b.source, &b.target)));
        edges.dedup_by(|a, b| a.source == b.source && a.target == b.target);

        GraphJson { nodes, edges }
    }
}
