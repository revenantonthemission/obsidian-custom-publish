#!/usr/bin/env bash
# Installs the command-line tools the verification needs on a GitHub-hosted
# runner: just, d2, typst (Homebrew, the same source the Mac uses) and mmdc
# (npm, pinned by MERMAID_CLI_VERSION). Node comes from actions/setup-node and
# Rust from the runner image.
#
# Not for a developer machine: there, docs/ops/mac-mini-restore.md lists the
# same tools. This script only writes to the runner's own directories and to
# `.puppeteer-config.json` (gitignored) in the checkout.
set -euo pipefail

: "${MERMAID_CLI_VERSION:?set MERMAID_CLI_VERSION (see .github/workflows/verify.yml)}"
: "${RUNNER_TEMP:?this script runs on a GitHub Actions runner}"
: "${GITHUB_PATH:?this script runs on a GitHub Actions runner}"

export HOMEBREW_NO_ANALYTICS=1 HOMEBREW_NO_ENV_HINTS=1 HOMEBREW_NO_INSTALL_CLEANUP=1

case "$(uname -s)" in
  Linux)
    brew=/home/linuxbrew/.linuxbrew/bin/brew
    chrome=/usr/bin/google-chrome
    # Chrome cannot use its sandbox on the hosted Linux runner.
    puppeteer_config='{"executablePath":"%s","args":["--no-sandbox"]}\n'
    ;;
  Darwin)
    brew=$(command -v brew)
    chrome='/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
    puppeteer_config='{"executablePath":"%s"}\n'
    ;;
  *)
    echo "install-runner-tools: unsupported system $(uname -s)" >&2
    exit 1
    ;;
esac

[ -x "$brew" ] || { echo "install-runner-tools: Homebrew not found at ${brew:-<none>}" >&2; exit 1; }
[ -x "$chrome" ] || { echo "install-runner-tools: Chrome not found at $chrome" >&2; exit 1; }

"$brew" install just d2 typst

# Expose only the three tools, not Homebrew's whole bin directory, so nothing
# else it installed can shadow a system command in later steps.
tool_bin="$RUNNER_TEMP/verify-bin"
mkdir -p "$tool_bin"
brew_bin="$("$brew" --prefix)/bin"
for tool in just d2 typst; do
  ln -sf "$brew_bin/$tool" "$tool_bin/$tool"
done
echo "$tool_bin" >> "$GITHUB_PATH"

# PUPPETEER_SKIP_DOWNLOAD (set by the workflow) keeps this from fetching a
# second browser; mmdc renders with the runner's Chrome.
npm install --global "@mermaid-js/mermaid-cli@${MERMAID_CLI_VERSION}"

# The preprocessor passes this file to mmdc when it exists in its working
# directory (preprocessor/src/mermaid.rs).
# shellcheck disable=SC2059
printf "$puppeteer_config" "$chrome" > .puppeteer-config.json

echo "--- tool versions"
"$tool_bin/just" --version
"$tool_bin/d2" --version
"$tool_bin/typst" --version
mmdc --version
node --version
npm --version
cargo --version
rustc --version
rsync --version | head -1
"$chrome" --version || true
