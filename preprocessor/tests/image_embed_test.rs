use obsidian_press::catalog::PublicationCatalog;
use obsidian_press::linker::resolve_links;
use obsidian_press::output::write_output;
use obsidian_press::scanner::scan_vault;
use obsidian_press::transform::{transform_content, transform_content_with_assets};
use std::path::Path;
use tempfile::TempDir;

fn fixture_setup() -> (
    obsidian_press::types::VaultIndex,
    obsidian_press::types::LinkGraph,
) {
    let index = scan_vault(Path::new("../fixtures/vault/Notes")).unwrap();
    let graph = resolve_links(&index);
    (index, graph)
}

#[test]
fn test_image_embed_basic() {
    let (index, _graph) = fixture_setup();
    let post_idx = index.slug_map["post-with-transclusion"];
    let result = transform_content(&index, post_idx);
    assert!(
        result.contains("![](/assets/test-image.png)"),
        "Expected a Markdown image for the basic embed, got:\n{result}"
    );
}

#[test]
fn test_image_embed_with_width() {
    let (index, _graph) = fixture_setup();
    let post_idx = index.slug_map["post-with-transclusion"];
    let result = transform_content(&index, post_idx);
    assert!(
        result.contains(r"![\|300](/assets/test-image.png)"),
        "Expected the width behind a bar in the image text, got:\n{result}"
    );
}

#[test]
fn test_image_embed_with_dimensions() {
    let (index, _graph) = fixture_setup();
    let post_idx = index.slug_map["post-with-transclusion"];
    let result = transform_content(&index, post_idx);
    assert!(
        result.contains(r"![\|300x200](/assets/test-image.png)"),
        "Expected the width and height behind a bar in the image text, got:\n{result}"
    );
}

#[test]
fn test_image_embed_with_caption() {
    let (index, _graph) = fixture_setup();
    let post_idx = index.slug_map["post-with-transclusion"];
    let result = transform_content(&index, post_idx);
    assert!(
        result.contains("![A test caption](/assets/test-image.png)"),
        "Expected the caption as the image text, got:\n{result}"
    );
}

#[test]
fn test_markdown_image_is_rewritten_to_assets() {
    let (index, _graph) = fixture_setup();
    let post_idx = index.slug_map["post-with-transclusion"];
    let result = transform_content(&index, post_idx);
    assert!(
        result.contains("![A Markdown caption](/assets/markdown-only.png)"),
        "Expected the Markdown image source to be rewritten, got:\n{result}"
    );
}

#[test]
fn test_markdown_image_file_is_copied_to_assets() {
    let (index, _graph) = fixture_setup();
    let tmp = TempDir::new().unwrap();
    let catalog = PublicationCatalog::build(index).unwrap();
    write_output(&catalog, tmp.path()).unwrap();

    let asset_path = tmp.path().join("assets/markdown-only.png");
    assert!(
        asset_path.exists(),
        "Markdown image should be copied to assets/ directory by write_output"
    );
}

#[test]
fn test_image_embed_not_treated_as_transclusion() {
    let (index, _graph) = fixture_setup();
    let post_idx = index.slug_map["post-with-transclusion"];
    let result = transform_content(&index, post_idx);
    // Image filenames should NOT appear as plain text (which is what transclusion does for unresolved names)
    assert!(
        !result.contains("test-image.png\n"),
        "Image filename should not appear as plain text from transclusion fallback, got:\n{result}"
    );
}

#[test]
fn test_image_files_returned_by_transform() {
    let (index, _graph) = fixture_setup();
    let post_idx = index.slug_map["post-with-transclusion"];

    let tmp_dir = std::env::temp_dir().join("obsidian-press-test-assets");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    let (_content, images) = transform_content_with_assets(&index, post_idx, Some(&tmp_dir));

    // Should report the referenced image filename
    assert!(
        images.contains(&"test-image.png".to_string()),
        "Expected test-image.png in referenced images list, got: {images:?}"
    );

    // Clean up
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn test_image_files_copied_to_assets_by_write_output() {
    let (index, _graph) = fixture_setup();
    let tmp = TempDir::new().unwrap();
    let catalog = PublicationCatalog::build(index).unwrap();
    write_output(&catalog, tmp.path()).unwrap();

    let asset_path = tmp.path().join("assets/test-image.png");
    assert!(
        asset_path.exists(),
        "Image file should be physically copied to assets/ directory by write_output"
    );
}
