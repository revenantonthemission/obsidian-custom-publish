use obsidian_press::scanner::scan_vault;
use obsidian_press::transform::transform_content;
use std::path::Path;

fn fixture_setup() -> obsidian_press::types::VaultIndex {
    scan_vault(Path::new("../fixtures/vault/Notes")).unwrap()
}

#[test]
fn test_wikilinks_converted_to_html_links() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-links"];
    let result = transform_content(&index, post_idx);
    assert!(result.contains(r#"<a href="/posts/simple-post">"#));
}

#[test]
fn test_alias_links_use_alias_text() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-links"];
    let result = transform_content(&index, post_idx);
    assert!(result.contains(r#"<a href="/posts/simple-post">alias link</a>"#));
}

/// A callout is published as the quote the note has. The site's renderer
/// makes the callout out of it (site/src/lib/callouts.ts), so the Markdown
/// parser there decides what belongs to it.
#[test]
fn test_callouts_stay_quotes_for_the_site() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-callouts"];
    let result = transform_content(&index, post_idx);
    assert!(result.contains("> [!note] Important Note\n> This is a note callout.\n"));
    assert!(result.contains("> [!warning]\n> This is a warning without a title.\n"));
    assert!(!result.contains("class=\"callout"), "{result}");
}

#[test]
fn test_transclusions_inlined() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-transclusion"];
    let result = transform_content(&index, post_idx);
    // Should contain content from Simple Post, not the ![[]] syntax
    assert!(!result.contains("![[Simple Post]]"));
    assert!(result.contains("simple post with no special syntax"));
}

#[test]
fn test_latex_passed_through_unchanged() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-math"];
    let result = transform_content(&index, post_idx);
    assert!(result.contains("$f(x) = x^2 + 1$"));
    assert!(result.contains(r"\int_0^1"));
}

#[test]
fn test_footnotes_preserved() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-footnotes"];
    let result = transform_content(&index, post_idx);
    assert!(result.contains("[^context-switch]"));
    assert!(result.contains("[^tlb-flush]"));
}

/// The transform writes a link to a note that is not there as its words. A
/// publishing run does not get this far with such a link: the catalog stops
/// it (PUB010), so the fixture vault holds none. The transform keeps the
/// rule for text that it reads without the catalog.
#[test]
fn test_unresolved_wikilinks_become_plain_text() {
    let vault = tempfile::TempDir::new().unwrap();
    std::fs::write(
        vault.path().join("Note.md"),
        "---\npublished: 2025-02-10\n---\nIt also has a [[Nonexistent Page]] link.\n",
    )
    .unwrap();
    let index = scan_vault(vault.path()).unwrap();
    let result = transform_content(&index, index.slug_map["note"]);
    assert!(!result.contains("[["), "{result}");
    assert!(
        result.contains("It also has a Nonexistent Page link."),
        "{result}"
    );
}

#[test]
fn test_inline_comments_stripped() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-formatting"];
    let result = transform_content(&index, post_idx);
    assert!(!result.contains("%%inline comment%%"));
    assert!(!result.contains("inline comment"));
    assert!(result.contains("Visible text"));
    assert!(result.contains("more visible text"));
}

#[test]
fn test_block_comments_stripped() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-formatting"];
    let result = transform_content(&index, post_idx);
    assert!(!result.contains("This is a block comment"));
    assert!(!result.contains("spans multiple lines"));
    assert!(result.contains("Text after block comment"));
}

#[test]
fn test_highlights_converted_to_mark_tags() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-formatting"];
    let result = transform_content(&index, post_idx);
    assert!(result.contains("<mark>highlighted text</mark>"));
    assert!(!result.contains("==highlighted text=="));
}

#[test]
fn test_multiple_highlights_on_one_line() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-formatting"];
    let result = transform_content(&index, post_idx);
    assert!(result.contains("<mark>highlights</mark>"));
    assert!(result.contains("<mark>one line</mark>"));
}

#[test]
fn test_heading_transclusion() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-transclusion"];
    let result = transform_content(&index, post_idx);
    // The heading transclusion syntax should be resolved
    assert!(
        !result.contains("![[Simple Post#Introduction]]"),
        "Heading transclusion syntax should be removed"
    );
    // Should contain the Introduction section content
    assert!(result.contains("Some intro text here"));
    assert!(result.contains("More introduction content"));
    assert!(result.contains("End of heading transclusion"));
}

#[test]
fn test_heading_transclusion_boundary() {
    // Unit-test the heading section extraction directly
    let content = "## First\n\nContent A.\n\n## Second\n\nContent B.\n\n## Third\n\nContent C.\n";
    let section = obsidian_press::transform::extract_heading_section(content, "Second");
    let section = section.expect("Section should be found");
    assert!(
        section.contains("Content B"),
        "Should include section content"
    );
    assert!(
        !section.contains("Content A"),
        "Should not include prior section"
    );
    assert!(
        !section.contains("Content C"),
        "Should stop at next same-level heading"
    );
}

#[test]
fn test_hub_page_child_links_get_auto_dates() {
    let index = fixture_setup();
    let post_idx = index.slug_map["hub-page"];
    let result = transform_content(&index, post_idx);

    // Simple Post has published: 2025-01-15 in its frontmatter
    assert!(
        result.contains(
            r#"<time class="hub-child-date" datetime="2025-01-15">2025년 1월 15일</time>"#
        ),
        "Expected auto-appended date for Simple Post, got:\n{result}"
    );
    // Manual annotation should be stripped
    assert!(
        !result.contains("@2020-01-01"),
        "Manual annotation should be stripped, got:\n{result}"
    );
}

#[test]
fn test_non_hub_file_wikilinks_not_augmented() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-links"];
    let result = transform_content(&index, post_idx);

    // Post With Links is NOT a hub, so even if it contains list-item wikilinks,
    // they should NOT be augmented with dates
    assert!(
        !result.contains("hub-child-date"),
        "Non-hub post should not have hub-child-date elements, got:\n{result}"
    );
}

#[test]
fn red_marker_renders_with_class_in_fixture() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-formatting"];
    let result = transform_content(&index, post_idx);
    assert!(
        result.contains(r#"<mark class="hl-red">red highlight</mark>"#),
        "red marker should render with hl-red class, got:\n{result}"
    );
    assert!(
        !result.contains("==🔴red highlight=="),
        "marker character should not remain, got:\n{result}"
    );
}

#[test]
fn all_six_markers_render_with_correct_classes() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-formatting"];
    let result = transform_content(&index, post_idx);
    let cases = [
        ("🔴", "hl-red", "red highlight"),
        ("🟠", "hl-orange", "orange highlight"),
        ("🟡", "hl-yellow", "yellow highlight"),
        ("🟢", "hl-green", "green highlight"),
        ("🔵", "hl-blue", "blue highlight"),
        ("🟣", "hl-purple", "purple highlight"),
    ];
    for (marker, class, text) in cases {
        let expected = format!(r#"<mark class="{class}">{text}</mark>"#);
        assert!(
            result.contains(&expected),
            "marker {marker} should render as {expected}, got:\n{result}"
        );
        assert!(
            !result.contains(&format!("=={marker}{text}==")),
            "marker character should not remain for {marker}, got:\n{result}"
        );
    }
}

#[test]
fn fixture_highlight_link_count_unchanged() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-formatting"];
    let result = transform_content(&index, post_idx);
    // The highlighted link must still render as a link inside a mark, count = 1.
    let link_mark = "<mark>[Simple Post](/posts/simple-post/)</mark>";
    let count = result.matches(link_mark).count();
    assert_eq!(
        count, 1,
        "highlighted link count must remain 1, got {count}, result:\n{result}"
    );
}

#[test]
fn equals_containing_highlight_converts() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-formatting"];
    let result = transform_content(&index, post_idx);
    assert!(
        result.contains(r#"<mark>changed=0</mark>"#),
        "==changed=0== should render as <mark>changed=0</mark>, got:\n{result}"
    );
    assert!(
        !result.contains("==changed=0=="),
        "marker delimiters should not remain"
    );
}

#[test]
fn body_starting_with_equals_converts() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-formatting"];
    let result = transform_content(&index, post_idx);
    assert!(
        result.contains(r#"<mark>=x</mark>"#),
        "===x== should render <mark>=x</mark>"
    );
    assert!(!result.contains("===x=="));
}

#[test]
fn adjacent_pairs_match_independently() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-formatting"];
    let result = transform_content(&index, post_idx);
    assert!(
        result.contains(r#"<mark>a</mark><mark>b</mark>"#),
        "==a====b== should render two adjacent marks, got:\n{result}"
    );
}

#[test]
fn empty_body_stays_literal() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-formatting"];
    let result = transform_content(&index, post_idx);
    assert!(result.contains("===="), "==== should stay literal");
    assert!(
        !result.contains("<mark></mark>"),
        "no empty mark should be emitted"
    );
}
