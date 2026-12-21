vault    := env("VAULT_PATH", "./fixtures/vault/Notes")
pages    := env("PAGES_PATH", "./fixtures/vault/Pages")
content  := "./content"
site_dir := "./site"
web_root := env("WEB_ROOT", env("HOME") / "Sites/obsidian-blog")

# deploy publishes the real vault (dev/test recipes keep the fixtures default)
publish_vault   := env("VAULT_PATH", env("HOME") / "Library/Mobile Documents/iCloud~md~obsidian/Documents/Obsidian Vault/Areas/Notes")
publish_pages   := env("PAGES_PATH", env("HOME") / "Library/Mobile Documents/iCloud~md~obsidian/Documents/Obsidian Vault/Areas/Pages")
puppeteer_chrome := env("PUPPETEER_EXECUTABLE_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")

build: preprocess site-build

preprocess:
    cargo run --release --manifest-path preprocessor/Cargo.toml -- "{{vault}}" {{content}} --pages "{{pages}}"
    cp {{content}}/search-index.json {{site_dir}}/public/search-index.json
    cp {{content}}/graph.json {{site_dir}}/public/graph.json
    cp {{content}}/previews.json {{site_dir}}/public/previews.json
    cp {{content}}/nav-tree.json {{site_dir}}/public/nav-tree.json
    node {{site_dir}}/scripts/sync-public-assets.mjs {{content}}/assets {{site_dir}}/public/assets

dev: preprocess
    cd {{site_dir}} && npx astro dev

site-build:
    cd {{site_dir}} && npx astro build

deploy: deploy-no-check
    node {{site_dir}}/scripts/post-deploy-check.mjs

deploy-no-check: deploy-preprocess site-build
    bash {{site_dir}}/scripts/publish-dist.sh {{site_dir}}/dist "{{web_root}}"

# Foreground run of the local server (launchd runs the same script as dev.rvnnt.blog)
serve:
    node {{site_dir}}/scripts/local-server.mjs "{{web_root}}"

deploy-preprocess:
    PUPPETEER_EXECUTABLE_PATH="{{puppeteer_chrome}}" cargo run --release --manifest-path preprocessor/Cargo.toml -- --stamp-published "{{publish_vault}}" {{content}} --pages "{{publish_pages}}"
    cp {{content}}/search-index.json {{site_dir}}/public/search-index.json
    cp {{content}}/graph.json {{site_dir}}/public/graph.json
    cp {{content}}/previews.json {{site_dir}}/public/previews.json
    cp {{content}}/nav-tree.json {{site_dir}}/public/nav-tree.json
    node {{site_dir}}/scripts/sync-public-assets.mjs {{content}}/assets {{site_dir}}/public/assets

test:
    cd preprocessor && cargo test

# SLO S6/S3/S4 report from the post-deploy check log (checks.jsonl).
# Extra flags pass through: just slo-report --days 7 --json
slo-report *args:
    node {{site_dir}}/scripts/slo-report.mjs {{args}}

# F-6: compare launchd/tunnel settings and the web root with the recorded baseline.
drift:
    node {{site_dir}}/scripts/check-drift.mjs

# U3 cross-unit gate (LC-U3-06/07). Lives here, not in site/package.json:
# that file is a review subject — any edit moves the accessibility-record
# digest and fails test:e2e closed. Requires an existing site build.
crossunit:
    cd {{site_dir}} && node scripts/crossunit/link-sweep.mjs && npx playwright test --config playwright.crossunit.config.ts

d2-watch file:
    d2 --watch {{file}}

typst-render file out:
    typst compile {{file}} {{out}}
