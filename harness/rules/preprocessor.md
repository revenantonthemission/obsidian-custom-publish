# Preprocessor rules (Rust)

> Carried over from the project notes that used to live in a local, untracked file
> (2026-12 revision). File references were checked against the tree when this was
> committed; counts and sizes are omitted because they go stale. If a statement here
> disagrees with the code, the code is right: fix this file in a change window.

## Architecture

- `preprocessor/` — Rust CLI, 5-pass pipeline (scan → link → transform → search → output). Shared regexes in `syntax.rs`, preview generation in `preview.rs`, nav tree in `nav_tree.rs`
- `site/` — Astro 7 + Preact islands, consumes `content/` from preprocessor
- `site/src/lib/render.ts` — custom unified pipeline (remark/rehype/Shiki/KaTeX). This is the actual rendering path, NOT `astro.config.mjs` markdown settings
- `content/` — generated, gitignored

## Vault folders

Two folders are published: the posts folder (`VAULT_PATH`, the vault's `Areas/Notes`) and the site pages folder (`PAGES_PATH`, the vault's `Areas/Pages`; Jenkins reads `OBSIDIAN_PAGES_PATH`). Point them at those two folders, never at the vault root. The defaults resolve under the home folder of the account that runs the build; machine paths are not written in this repository.

Image attachments live in each folder's own `attachment/`; the lookup never searches above the folder the note came from.

Verification never reads the real vault: `just verify*`, `just build` and `just preprocess` default to `fixtures/vault/`.

## Publishing CLI (contract C1)

- `obsidian-press <NOTES> <OUTPUT> [--pages <PAGES>] [--stamp-published]`
- Run order: folder guard → pages notice → scan both folders → catalog checks → stamp NOTES (only with `--stamp-published`) → rescan only if a file was stamped → write → diagram check → run report → summary. Nothing is stamped or written before every check passed
- Exit 0 success; exit 1 for a coded catalog finding, an uncoded read error (missing NOTES, unreadable file), PUB007 or a diagram failure; exit 2 for a usage error (clap parse errors too). Usage errors, each one line on stderr with resolved paths:
  - `error: --pages <PAGES> overlaps posts folder <NOTES>`
  - `error: output folder <OUTPUT> overlaps posts folder <NOTES>`
  - `error: output folder <OUTPUT> overlaps site pages folder <PAGES>`
  - `error: site pages folder <PAGES> is not a folder`
  - `error: posts folder <NOTES> is not a folder`
  - `error: cannot resolve <path>: '..' after a missing folder`
  - Overlap means equal or one inside the other, compared by path component after lowercasing (APFS is case-insensitive); a missing PAGES or OUTPUT resolves as its nearest existing ancestor plus the missing tail
- Notices (stderr, at most one per run): `notice: no site pages folder given; publishing no site pages`, `notice: site pages folder <path> not found; publishing no site pages`, and, after the walk, `notice: site pages folder <path> is empty; publishing no site pages` (no `.md` left after the skip rules)
- One walker (`walker.rs`) feeds the scan and the stamper in both folders: dot entries and `Drafts` are skipped with their subtree, and any symbolic link (file or folder) is skipped and reported once per run as `warning: skipped symbolic link <path>`. Stamping walks NOTES only and never writes through a link. A second walk (`walker::draft_notes`) reads only the names and places of the `.md` files in `Drafts`: it opens no file, enters no dot entry and follows no link, and the names answer one question, whether a link name that no published note has is a draft
- Folder-first classification (`catalog.rs`): every note in PAGES is a site page whatever its `visibility`; a NOTES note is a post (no `visibility` or `post`), the retired homepage note (`homepage`, at most one, optional) or PUB001. Site pages and the retired note are absent from posts, meta, graph, search, previews, nav tree, backlinks and related posts. Links render as: post → `/posts/<slug>[#fragment]`; retired note → `/` with no fragment (alias kept); site page → plain text; links from a site page add no backlink
- Coded diagnostics, `CODE path: detail`, batched and sorted by (path, code, other path): PUB001 unknown visibility (NOTES only), PUB003 more than one homepage note, PUB004–PUB006 whole/heading/block embed of the retired note, PUB007 write failure, PUB008 `site page slug "<slug>" clashes with <post|site page|retired homepage note> <other path>` or, for a post sharing the retired homepage note's slug, `post slug "<slug>" clashes with retired homepage note <other path>` (the post is `path`; otherwise the slug lookup could publish the private note's body under the post's metadata), PUB009 `<whole|heading|block> transclusion of site page: <embed>`, PUB010 a link whose name belongs to no published note and to no draft (a link to a draft is only the warning `draft-link`), or an embed whose name belongs to no published note, PUB011 a notation the site cannot show (search results, Bases, canvas). PUB002 (no homepage note) is retired; two posts sharing a slug keep the `slug collision` warning
- What stops the run because of a note's text is found in `stops.rs`, and nowhere else. It reads the note through the same mask as the transform step
- Warnings go through `warnings::warn`, which counts them by kind (`attachment`, `diagram`, `draft-link`, `embed`, `heading`, `hidden-rest`, `plugin-syntax`, `source`). A new kind is also written into the table in `docs/ops/monitoring.md`
- Last stdout line on success: `published <N> posts, <M> site pages, <K> assets` (K counts copied images, as listed in the manifest). The old `Homepage source:` and `Done.` lines are gone
- A site page that embeds a post does not support that post's Markdown images: the page body points at `/assets/pages/<name>` but the lookup stays in PAGES, so the run exits 0 with `warning: attachment not found: <name> (site page <page path>)`
- A site page whose files live in PAGES is the owner's choice of what to publish: anything placed in `Areas/Pages` is published as a page (folder-first; no `visibility` gate)

## Generated content (contract C2)

- `posts/<slug>.md` + `meta/<slug>.json` (posts only); `pages/<slug>.md` + `pages/<slug>.json` (`{slug, title}`) for site pages
- `assets/` holds post images and diagrams; `assets/pages/` holds site-page images and diagrams, and page bodies point at `/assets/pages/…`. An embed is reduced to its file name, so `![[../x.png]]` can never write outside OUTPUT
- `graph.json`, `search-index.json`, `previews.json`, `nav-tree.json`, `manifest.json` (sorted, lists `pages/*`, never `homepage/*`)
- `run-report.json`: the counts of the warnings and of the Obsidian notations the site draws differently. Numbers and fixed words only, no note name, path or text. The site does not read it and it is not published
- The site's data layer fails closed with `WR001 <path>: content manifest missing — run the preprocessor` or `WR001 <path>: meta files differ from manifest` when `content/meta` disagrees with the preprocessor's `manifest.json`; `getAllPostMeta()` takes an optional content folder as a test seam
- `CONTENT_DIR_OVERRIDE=<folder>` is test-only: it points `src/lib/data.ts` at another content tree for an isolated unit-test build (`buildSiteInto(outDir, timeout, { CONTENT_DIR_OVERRIDE })`, as `tests/unit/writing-empty-build.test.ts` does for the empty `/writing`). Jenkins, `just deploy` and the HIG runner never set it. It is honoured only in a Vitest run, marked by a non-empty `VITEST` (Vitest sets it; `buildSiteInto`'s child build inherits it). Anywhere else a set override fails the build closed with `WR002 CONTENT_DIR_OVERRIDE: set outside a Vitest run — unset it; it is test-only` (`resolveContentDir(env)` in `data.ts`). It moves only `data.ts`'s reads, not `render.ts`'s assets folder
- No `homepage/` is written; a stale one from an older run is removed with the other managed namespaces. The site has no homepage artifact reader, and HP001–HP004 and the profile slot are gone

## Reading a note

- Comments are removed when the note is read (`comments.rs`). New code that reads a body reads only what is left after that
- Code that looks for a notation in a body reads the text with code and math masked (`transform::masked_body`)
- Which note a name means is asked of `VaultIndex::resolve_name`
- A list that ends up in the output is written in a defined order, never in the order of a hash set
- Text brought in by an embed stays inside the block the embed stands in. Ask `layout.rs` for the extent of the block. Images of that text are looked up next to the note they are written in

## Rust gotchas

- `Vec::dedup()` only removes consecutive duplicates — always `sort()` first
- lindera token field is `surface`, not `text`; feature is `embed-ko-dic`
- Compile regexes with `LazyLock`, not inside functions
- Regex transforms in `transform.rs` must use `transform_outside_fences()` to skip fenced code blocks
- Korean (Hangul) is alphabetic, not logographic — don't count syllable blocks as individual words
- `![[image.png]]` embeds are written as Markdown images; a numeric pipe value (`|width` or `|widthxheight`) sizes the image and any other pipe value becomes its caption; Markdown `![alt](file.png)` sources are rewritten to `/assets/` and copied too; only referenced images are copied from `attachment/` to output assets
- Shared regexes (`WIKILINK_RE`, `BLOCK_ID_RE`, etc.) live in `syntax.rs` — never duplicate in other modules
- Korean text is multi-byte UTF-8 (3 bytes/char) — use `char_indices()` not byte slicing for truncation
