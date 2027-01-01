//! A link names the same note however Obsidian lets it be written.
//!
//! Obsidian finds a note by its file name: with or without `.md`, with or
//! without its folders, in any case, as `[[Note]]` or as `[text](Note.md)`.
//! The cases scan a temporary on-disk vault and read everything that follows
//! a name: the transformed body, the link graph, the embeds, and the
//! catalog's check of what may be embedded.

mod common;

use common::{make_index, make_post, put};
use obsidian_press::catalog::{DiagnosticCode, PublicationCatalog};
use obsidian_press::linker::resolve_links;
use obsidian_press::scanner::scan_vault;
use obsidian_press::transform::transform_content;
use obsidian_press::types::{NoteSource, PostMeta, VaultIndex};
use tempfile::TempDir;

const TARGET: (&str, &str) = (
    "Sub/Target Note.md",
    "첫 문단. ^para-one\n\n## Section One\n\n내용.\n\n### Sub Section\n\n하위 내용.\n",
);

/// Write the notes to a temporary vault and scan it.
fn vault(notes: &[(&str, &str)]) -> (TempDir, VaultIndex) {
    let tmp = TempDir::new().unwrap();
    for (name, body) in notes {
        put(tmp.path(), name, body);
    }
    let index = scan_vault(tmp.path()).unwrap();
    (tmp, index)
}

fn body(index: &VaultIndex, slug: &str) -> String {
    transform_content(index, index.slug_map[slug])
}

/// The lines of `note` as published, one line of output for each.
fn lines(note: &str) -> Vec<String> {
    let (_tmp, index) = vault(&[TARGET, ("Note.md", note)]);
    body(&index, "note")
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

#[test]
fn every_spelling_of_a_wikilink_reaches_the_post() {
    let out = lines(
        "\
[[Target Note]]

[[Target Note.md]]

[[Sub/Target Note]]

[[target note]]

[[Target Note|이름]]
",
    );
    let link = |text: &str| format!(r#"<a href="/posts/target-note">{text}</a>"#);
    assert_eq!(
        out,
        [
            link("Target Note"),
            link("Target Note.md"),
            link("Sub/Target Note"),
            link("target note"),
            link("이름"),
        ]
    );
}

#[test]
fn a_wikilink_names_a_heading_a_chain_of_headings_or_a_block() {
    let out = lines(
        "\
[[Target Note#Section One]]

[[Target Note#Section One#Sub Section]]

[[Target Note.md#Sub Section|이름]]

[[Target Note#^para-one]]
",
    );
    assert_eq!(
        out,
        [
            r#"<a href="/posts/target-note#section-one">Target Note &gt; Section One</a>"#,
            r#"<a href="/posts/target-note#sub-section">Target Note &gt; Section One &gt; Sub Section</a>"#,
            r#"<a href="/posts/target-note#sub-section">이름</a>"#,
            r#"<a href="/posts/target-note#^para-one">Target Note</a>"#,
        ]
    );
}

#[test]
fn a_markdown_link_reaches_the_post_like_a_wikilink() {
    let out = lines(
        "\
[표시 글](Target%20Note.md)

[표시 글](<Target Note.md>)

[표시 글](Sub/Target%20Note.md#Section%20One)

[표시 글](<../Sub/Target Note.md#^para-one>)

[**굵은** 글](Target%20Note.md \"설명\")
",
    );
    assert_eq!(
        out,
        [
            r#"<a href="/posts/target-note">표시 글</a>"#,
            r#"<a href="/posts/target-note">표시 글</a>"#,
            r#"<a href="/posts/target-note#section-one">표시 글</a>"#,
            r#"<a href="/posts/target-note#^para-one">표시 글</a>"#,
            r#"<a href="/posts/target-note" title="설명">**굵은** 글</a>"#,
        ]
    );
}

#[test]
fn a_link_to_a_place_in_the_note_itself() {
    let out = lines(
        "\
## Local Heading

문단 ^local-block

[[#Local Heading]]

[[#^local-block]]

[여기](#Local%20Heading)

[[#No Such Heading]]
",
    );
    assert_eq!(
        out[2..],
        [
            r##"<a href="#local-heading">Local Heading</a>"##,
            r##"<a href="#^local-block">^local-block</a>"##,
            r##"<a href="#local-heading">여기</a>"##,
            "No Such Heading",
        ]
    );
}

#[test]
fn a_link_in_a_table_is_written_with_an_escaped_bar() {
    let out = lines(
        "\
| 열 |
| --- |
| [[Target Note\\|표 안 이름]] |
| ![[figure.png\\|50]] |
",
    );
    assert_eq!(
        out[2..],
        [
            r#"| <a href="/posts/target-note">표 안 이름</a> |"#,
            r"| ![\|50](/assets/figure.png) |",
        ]
    );
}

#[test]
fn a_markdown_link_to_a_note_that_is_not_published_shows_no_file_name() {
    let note = "\
[비공개 글](Private%20Diary.md) 과 [다른 폴더](Elsewhere/Target%20Note.md)

[바깥](https://example.com/Private%20Diary.md)
";
    let (_tmp, index) = vault(&[TARGET, ("Note.md", note)]);
    let out = body(&index, "note");
    assert_eq!(
        out.trim_end(),
        "비공개 글 과 다른 폴더\n\n[바깥](https://example.com/Private%20Diary.md)"
    );
}

#[test]
fn links_of_both_kinds_count_in_the_graph() {
    let note = "\
[[Target Note.md]] 와 [글](Target%20Note.md) 와 [[sub/target note#Section One]]

[[#Section One]] 은 이 글 안이고, `[글](Target%20Note.md)` 는 코드예요.

[없는 글](No%20Such.md) 과 [바깥](https://example.com/)
";
    let (_tmp, index) = vault(&[TARGET, ("Note.md", note)]);
    let graph = resolve_links(&index);
    let from = index.slug_map["note"];
    let to = index.slug_map["target-note"];

    let targets: Vec<&str> = graph.forward_links[from]
        .iter()
        .map(|link| link.target_slug.as_str())
        .collect();
    assert_eq!(targets, ["target-note", "target-note", "target-note"]);
    assert_eq!(graph.backlinks[to], ["note"]);
    assert!(graph.backlinks[from].is_empty());
}

#[test]
fn an_embed_names_its_note_like_a_link() {
    let note = "\
![[target note.md]]

![[Sub/Target Note#Section One]]

![[TARGET NOTE#^para-one]]

![[Elsewhere/Target Note]]
";
    let (_tmp, index) = vault(&[TARGET, ("Note.md", note)]);
    let out = body(&index, "note");
    assert!(out.starts_with("첫 문단."), "the whole note: {out}");
    assert_eq!(out.matches("## Section One").count(), 2, "{out}");
    assert_eq!(out.matches("첫 문단.").count(), 2, "{out}");
    assert!(out.trim_end().ends_with("Elsewhere/Target Note"), "{out}");
}

#[test]
fn links_to_its_own_headings_survive_being_embedded() {
    let part = "\
## 처음

[[#끝]] 과 [끝으로](#끝) 그리고 `[[#끝]]`

## 끝

마지막 문단.
";
    let (_tmp, index) = vault(&[("Part.md", part), ("Whole.md", "![[Part]]\n")]);

    // On its own page the links stay in the page. The Markdown link already
    // carries the address of the heading and is left as written.
    let own = body(&index, "part");
    assert!(
        own.contains(r##"<a href="#끝">끝</a> 과 [끝으로](#끝) 그리고 `[[#끝]]`"##),
        "{own}"
    );

    // Embedded, they lead to the page of the note they were written in.
    let embedded = body(&index, "whole");
    assert!(
        embedded.contains(
            r#"<a href="/posts/part#끝">Part &gt; 끝</a> 과 <a href="/posts/part#끝">끝으로</a> 그리고 `[[#끝]]`"#
        ),
        "{embedded}"
    );
}

// The catalog's check of what may be embedded follows the same names.

fn post(slug: &str, body: &str) -> PostMeta {
    make_post(slug, &format!("T {slug}"), None, body)
}

fn page(slug: &str, body: &str) -> PostMeta {
    let mut note = make_post(slug, &format!("T {slug}"), None, body);
    note.source = NoteSource::Pages;
    note.file_path = std::path::PathBuf::from(format!("pages/{slug}.md"));
    note
}

#[test]
fn embedding_a_site_page_is_reported_under_every_spelling_of_its_name() {
    for embed in [
        "![[T about]]",
        "![[T about.md]]",
        "![[t ABOUT]]",
        "![[pages/T about]]",
        "![[T about.md#소개]]",
        "![[t about#^b1]]",
    ] {
        let diags = PublicationCatalog::build(make_index(vec![
            page("about", "## 소개\n문단 ^b1\n"),
            post("p1", &format!("앞\n{embed}\n뒤\n")),
        ]))
        .expect_err(embed);
        let codes: Vec<DiagnosticCode> = diags.iter().map(|d| d.code).collect();
        assert_eq!(codes, [DiagnosticCode::Pub009], "{embed}");
    }

    // A name with folders that are not the page's folders names no note, in
    // the check and in the transform alike: it is not an embed of the page.
    // It stops the run as an embed of a note that is not there.
    let diags = PublicationCatalog::build(make_index(vec![
        page("about", "소개.\n"),
        post("p1", "![[elsewhere/T about]]\n"),
    ]))
    .expect_err("an embed of a note that is not there");
    let codes: Vec<DiagnosticCode> = diags.iter().map(|d| d.code).collect();
    assert_eq!(codes, [DiagnosticCode::Pub010]);
}
