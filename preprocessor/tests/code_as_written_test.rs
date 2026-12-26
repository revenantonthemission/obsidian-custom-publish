//! What a note writes inside code stays as written.
//!
//! Obsidian shows a code block and a code span as they are: a link, a
//! highlight, a callout or an embed written there is an example of the
//! syntax, not the thing itself. The cases scan a temporary on-disk vault and
//! read everything that looks for Obsidian syntax in a body: the transformed
//! body, the heading and block maps, the link graph, and the catalog's check
//! of embeds.

mod common;

use std::path::PathBuf;

use common::{make_index, make_post, put};
use obsidian_press::catalog::{DiagnosticCode, PublicationCatalog};
use obsidian_press::linker::resolve_links;
use obsidian_press::scanner::scan_vault;
use obsidian_press::transform::{
    transform_content, transform_content_publication, transform_content_with_assets,
};
use obsidian_press::types::{NoteSource, PostMeta, VaultIndex};
use tempfile::TempDir;

const TARGET: (&str, &str) = ("Target.md", "대상 글.\n");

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

#[test]
fn a_link_inside_code_is_not_made() {
    let note = "\
밖의 [[Target]] 링크.

인라인 `[[Target]]` 코드.

~~~
[[Target]] 물결 펜스
~~~

````md
```js
[[Target]] 백틱 넷
```
[[Target|둘째]]
````

- 항목

  ```
  [[Target]] 목록 안
  ```

문단.

    [[Target]] 들여쓴 코드

> ```
> [[Target]] 인용 안
> ```
";
    let (_tmp, index) = vault(&[TARGET, ("Note.md", note)]);
    let out = body(&index, "note");

    // The one link outside code is made. Everything else is the note.
    let link = r#"<a href="/posts/target">Target</a>"#;
    assert_eq!(
        out.trim_end(),
        note.replace("밖의 [[Target]]", &format!("밖의 {link}"))
            .trim_end()
    );
}

#[test]
fn highlights_block_ids_callouts_and_embeds_inside_code_stay_text() {
    let note = "\
`==형광 아님==` 그리고 `글 ^not-id`

~~~md
==형광 아님==
> [!note] 예시
> 내용
글 ^also-not
![[Target]]
![[figure.png|설명]]
![대체](photo.png)
~~~
";
    let (_tmp, index) = vault(&[TARGET, ("Note.md", note)]);
    let (out, images) = transform_content_with_assets(&index, index.slug_map["note"], None);

    assert_eq!(out.trim_end(), note.trim_end());
    assert!(images.is_empty(), "no image is copied for code: {images:?}");
    assert!(
        index.block_map["Note"].is_empty(),
        "no block is named in code: {:?}",
        index.block_map["Note"]
    );
}

#[test]
fn the_same_syntax_next_to_code_is_still_read() {
    let note = "\
`코드` 옆의 [[Target|링크]] 와 ==형광== 글 ^real-id

> [!note] 제목
> `[[Target]]` 은 코드, [[Target]] 은 링크
";
    let (_tmp, index) = vault(&[TARGET, ("Note.md", note)]);
    let out = body(&index, "note");

    assert!(
        out.contains(
            r#"`코드` 옆의 <a href="/posts/target">링크</a> 와 <mark>형광</mark> 글 <span id="^real-id"></span>"#
        ),
        "{out}"
    );
    assert!(
        out.contains(r#"`[[Target]]` 은 코드, <a href="/posts/target">Target</a> 은 링크"#),
        "{out}"
    );
    assert!(
        out.contains(r#"<div class="callout callout-note">"#),
        "{out}"
    );
    assert_eq!(index.block_map["Note"].len(), 1);
}

/// A pass may match text that holds code. Where it writes that text into a
/// block of HTML, a callout title, the code is text of that block, the way
/// it was before code was told apart: escaped, backticks included. Where
/// the site reads the text as Markdown again, the body of a callout or what
/// a highlight holds, the code is as the note has it: escaped there, a `<`
/// would show as `&lt;`.
#[test]
fn code_inside_a_match_is_written_for_the_one_who_reads_it() {
    let note = "> [!note] `<b>` 쓰는 법\n> 본문의 `<b>`\n\n==강조 `<i>` & 끝==\n";
    let (_tmp, index) = vault(&[("Note.md", note)]);
    let out = body(&index, "note");

    assert!(
        out.contains(r#"<div class="callout-title">`&lt;b&gt;` 쓰는 법</div>"#),
        "{out}"
    );
    assert!(out.contains("\n\n본문의 `<b>`\n\n"), "{out}");
    assert!(out.contains("<mark>강조 `<i>` &amp; 끝</mark>"), "{out}");
}

const GUIDE: &str = "\
# 개요

`[[Target]]` 를 쓴다 ^use

## `make` 쓰는 법

```sh
# 주석은 제목이 아니다
make install ^not-a-block
```

설치 끝.

## 다음

뒤의 글.
";

#[test]
fn a_heading_or_a_block_id_inside_code_is_not_one() {
    let (_tmp, index) = vault(&[("Guide.md", GUIDE)]);

    // The heading that holds code keeps the slug the site gives it.
    assert_eq!(index.heading_map["Guide"], ["개요", "make-쓰는-법", "다음"]);
    let blocks = &index.block_map["Guide"];
    assert_eq!(blocks.len(), 1, "{blocks:?}");
    assert_eq!(blocks["use"], "`[[Target]]` 를 쓴다");
}

#[test]
fn a_link_to_a_heading_reads_the_headings_outside_code() {
    let (_tmp, index) = vault(&[
        ("Guide.md", GUIDE),
        (
            "Note.md",
            "[[Guide#`make` 쓰는 법]]\n\n[[Guide#주석은 제목이 아니다]]\n",
        ),
    ]);
    let out = body(&index, "note");

    assert!(
        out.contains(r#"<a href="/posts/guide#make-쓰는-법">"#),
        "the heading with code is found: {out}"
    );
    assert!(
        out.contains(r#"<a href="/posts/guide">Guide</a>"#),
        "a comment in a script is no heading to link to: {out}"
    );
}

#[test]
fn an_embedded_note_keeps_its_code() {
    let (_tmp, index) = vault(&[
        TARGET,
        ("Guide.md", GUIDE),
        ("Whole.md", "![[Guide]]\n"),
        ("Section.md", "![[Guide#`make` 쓰는 법]]\n"),
        ("Block.md", "![[Guide#^use]]\n"),
    ]);

    let whole = body(&index, "whole");
    assert!(!whole.contains("<a "), "{whole}");
    assert!(
        whole.contains(r#"`[[Target]]` 를 쓴다 <span id="^use"></span>"#),
        "{whole}"
    );
    assert!(
        whole.contains("```sh\n# 주석은 제목이 아니다\nmake install ^not-a-block\n```"),
        "{whole}"
    );

    // The section runs to the next heading. The comment line in the script
    // is not a heading and does not end it.
    assert_eq!(
        body(&index, "section").trim_end(),
        "## `make` 쓰는 법\n\n```sh\n# 주석은 제목이 아니다\nmake install ^not-a-block\n```\n\n설치 끝."
    );

    assert_eq!(body(&index, "block").trim_end(), "`[[Target]]` 를 쓴다");
}

#[test]
fn a_link_inside_code_is_not_counted() {
    let (_tmp, index) = vault(&[
        TARGET,
        (
            "In Code.md",
            "`[[Target]]`\n\n```\n[[Target]]\n```\n\n~~~\n[[Target]]\n~~~\n\n    [[Target]]\n",
        ),
        ("In Text.md", "`코드` 옆의 [[Target]]\n"),
        (
            "In Frontmatter.md",
            "---\ndescription: \"[[Target]] 요약\"\n---\n본문.\n",
        ),
    ]);
    let graph = resolve_links(&index);

    let mut backlinks = graph.backlinks[index.slug_map["target"]].clone();
    backlinks.sort();
    // A link in the frontmatter counted before and still does.
    assert_eq!(backlinks, ["in-frontmatter", "in-text"]);
    assert!(graph.forward_links[index.slug_map["in-code"]].is_empty());
}

/// A post in the posts folder: path `vault/<slug>.md`, title `T <slug>`.
fn post(slug: &str, body: &str) -> PostMeta {
    make_post(slug, &format!("T {slug}"), None, body)
}

/// A note in the site-pages folder: path `pages/<slug>.md`.
fn page(slug: &str, body: &str) -> PostMeta {
    let mut note = make_post(slug, &format!("T {slug}"), None, body);
    note.source = NoteSource::Pages;
    note.file_path = PathBuf::from(format!("pages/{slug}.md"));
    note
}

/// The check of embeds and the transform read code the same way.
///
/// The code block here is fenced with tildes and holds a line of three
/// backticks. A reader that took that line for a fence would see the embed
/// below it as code and pass it over. The transform, which knows the line is
/// code, would then bring the site page into the post with nothing reported.
#[test]
fn an_embed_below_a_code_block_that_holds_a_fence_line_is_reported() {
    let diags = PublicationCatalog::build(make_index(vec![
        page("about", "소개.\n"),
        post("p1", "~~~\n```\n~~~\n\n![[T about]]\n"),
    ]))
    .unwrap_err();

    let found: Vec<_> = diags.iter().map(|d| (d.code, d.path.as_str())).collect();
    assert_eq!(found, [(DiagnosticCode::Pub009, "vault/p1.md")]);
}

#[test]
fn an_embed_inside_code_is_text_to_the_check_and_to_the_transform() {
    let note = "`![[T about]]`\n\n~~~\n![[T about]]\n~~~\n\n    ![[T about]]\n";
    let catalog = PublicationCatalog::build(make_index(vec![
        page("about", "소개 본문.\n"),
        post("p1", note),
    ]))
    .expect("an embed written as code is not an embed");

    let targets = catalog.link_targets();
    let (out, _) =
        transform_content_publication(targets, targets.slug_map["p1"], Some(catalog.kinds()), None);
    assert_eq!(out.trim_end(), note.trim_end());
}
