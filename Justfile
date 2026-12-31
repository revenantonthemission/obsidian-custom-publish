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

# build.json first: every publish says which commit it is (docs/ops/monitoring.md).
deploy-no-check: deploy-preprocess site-build
    node {{site_dir}}/scripts/write-build-info.mjs {{site_dir}}/dist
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

# ── Verification ────────────────────────────────────────────────────────────
# One definition of "verified" for people, agents and CI: the GitHub Actions
# workflow (.github/workflows/verify.yml) calls these recipes and nothing else.
# What each one judges and where it runs: docs/ops/verification.md
#
# They build from the fixture vault only and never read the real one. They do
# overwrite generated output: content/, the copied JSON under site/public/ and
# site/dist/. They live here, not in site/package.json, because that file is an
# accessibility-review subject (see `crossunit` above).

# Fail when the running Node is not the version pinned in .node-version.
verify-node *flags:
    node ops/verify/check-node-version.mjs {{flags}}

# .generated/ goes too: the font materializer fails closed on output that
# another version of itself wrote.
#
# Clean install of the site dependencies, as a fresh clone needs.
verify-install:
    cd {{site_dir}} && rm -rf .generated && npm ci

# AGENTS.md is the one set of rules; CLAUDE.md and GEMINI.md only import it;
# no tool's own settings or instruction files are committed (harness/README.md).
#
# The working instructions read the same for every AI tool and model.
verify-harness:
    node ops/verify/check-harness.mjs

# Compares the commits on this branch with origin/develop, by file name only.
# Uncommitted edits are not seen. Exit 3 when a protected path is changed:
# such a pull request needs the owner's approval as a change window
# (harness/rules/protected-paths.md). Another base: just verify-protected-paths origin/main
#
# Does this branch change a protected path?
verify-protected-paths base="origin/develop":
    node ops/verify/check-protected-paths.mjs --base "{{base}}"

# Runs on Linux and macOS.
#
# Rust tests, fixture preprocess, unit and property tests, site build (no browser).
verify-fast: (verify-node "--overridable") verify-harness
    node --test ops/verify/check-node-version.test.mjs ops/verify/check-harness.test.mjs ops/verify/check-protected-paths.test.mjs ops/verify/branch-rules.test.mjs ops/watch/check-published-build.test.mjs ops/watch/ping-heartbeat.test.mjs
    cargo build --release --locked --manifest-path preprocessor/Cargo.toml
    cargo test --release --locked --manifest-path preprocessor/Cargo.toml
    ./preprocessor/target/release/obsidian-press ./fixtures/vault/Notes {{content}} --pages ./fixtures/vault/Pages
    cp {{content}}/search-index.json {{content}}/graph.json {{content}}/previews.json {{content}}/nav-tree.json {{site_dir}}/public/
    node {{site_dir}}/scripts/sync-public-assets.mjs {{content}}/assets {{site_dir}}/public/assets
    cd {{site_dir}} && npm run test:unit
    cd {{site_dir}} && npm run test:pbt
    cd {{site_dir}} && npx astro build

# Linux compares file names byte for byte, so there this also catches NFC/NFD
# mismatches that macOS hides. Needs an existing site build.
#
# Content check: every internal link in the build resolves to an emitted file.
verify-content:
    cd {{site_dir}} && node scripts/crossunit/link-sweep.mjs

# verify-fast, the content check, the cross-unit no-JS smoke and the end-to-end
# suite. macOS only: the end-to-end harness does not start on Linux. Extra
# flags go to Playwright, for example: just verify --trace off
#
# Pull requests are judged on verify-fast and verify-content (Linux). The
# browser part is judged where this recipe runs: the nightly job on the
# publishing Mac, before it publishes (docs/ops/verification.md).
#
# The full verification, browser checks included (macOS; needs Playwright browsers).
verify *playwright_flags: (verify-node "--strict") verify-fast verify-content
    cd {{site_dir}} && npx playwright test --config playwright.crossunit.config.ts {{playwright_flags}}
    cd {{site_dir}} && npm run test:e2e -- {{playwright_flags}}

# Not part of `verify`: it failed on every hosted-runner attempt (2026-12-22),
# so it is judged on the Mac. About 1,350 checks and 20 minutes.
#
# HIG browser suite, judged on the Mac.
verify-hig *playwright_flags:
    cd {{site_dir}} && npx playwright test --config playwright.hig.config.ts {{playwright_flags}}

d2-watch file:
    d2 --watch {{file}}

typst-render file out:
    typst compile {{file}} {{out}}
