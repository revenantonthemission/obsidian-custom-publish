// Run with: node --test ops/verify/check-harness.test.mjs
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  INSTRUCTIONS,
  MAX_INSTRUCTIONS_BYTES,
  POINTER_FILES,
  blankCode,
  checkEntryFiles,
  checkNeutralDocuments,
  checkRepository,
  findToolSpecificPaths,
  listRepositoryPaths,
} from './check-harness.mjs';

const REPO_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');

/** A reader over an in-memory set of files. */
const reader = (files) => (path) => (Object.hasOwn(files, path) ? files[path] : null);

const GOOD_ENTRY_FILES = {
  'AGENTS.md': '# 작업 지침\n',
  'CLAUDE.md': '@AGENTS.md\n',
  'GEMINI.md': '@./AGENTS.md\n',
};

/** Writes files into a fresh folder and returns it with the repository paths. */
function workingCopy(files) {
  const root = mkdtempSync(join(tmpdir(), 'check-harness-'));
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), text);
  }
  return { root, paths: Object.keys(files).sort() };
}

test('blankCode hides code spans and fenced blocks and keeps every offset', () => {
  const text = [
    'Read `@AGENTS.md` first.',
    '```text',
    '@docs/secret-rules.md',
    '```',
    'Then ``a ` b`` and @real.',
  ].join('\n');
  const blanked = blankCode(text);
  assert.equal(blanked.length, text.length);
  assert.equal(blanked.split('\n').length, text.split('\n').length);
  assert.doesNotMatch(blanked, /AGENTS|secret-rules|a ` b/);
  assert.match(blanked, /^Read {14}first\.$/m);
  assert.match(blanked, /@real\./);
});

test('blankCode keeps hiding until the fence that opened the block closes it', () => {
  const blanked = blankCode(['~~~', '```', 'Claude', '~~~', 'after'].join('\n'));
  assert.doesNotMatch(blanked, /Claude/);
  assert.match(blanked, /after/);
});

test('blankCode sees a fence inside a list item or a block quote', () => {
  const blanked = blankCode(
    ['1. 이렇게 합니다.', '', '    ```sh', '    claude --version', '    ```', '', '> ```', '> @docs/x.md', '> ```', '끝'].join('\n')
  );
  assert.doesNotMatch(blanked, /claude|@docs/);
  assert.match(blanked, /이렇게 합니다/);
  assert.match(blanked, /끝/);
});

test('the entry files pass when each holds its one import line', () => {
  assert.deepEqual(checkEntryFiles(reader(GOOD_ENTRY_FILES)), []);
  assert.deepEqual(
    checkEntryFiles(reader({ ...GOOD_ENTRY_FILES, 'CLAUDE.md': '@AGENTS.md', 'GEMINI.md': '@./AGENTS.md\r\n' })),
    [],
    'a missing final newline and CRLF are the same line'
  );
});

test('an entry file that holds anything besides its line is a finding', () => {
  for (const extra of ['@AGENTS.md\n\n## Claude Code\n\nUse plan mode.\n', '@AGENTS.md\n@docs/extra.md\n', '\n@AGENTS.md\n', '']) {
    const findings = checkEntryFiles(reader({ ...GOOD_ENTRY_FILES, 'CLAUDE.md': extra }));
    assert.equal(findings.length, 1, JSON.stringify(extra));
    assert.match(findings[0], /^CLAUDE\.md: must hold the single line "@AGENTS\.md" and nothing else/);
  }
});

test('each entry file must use the form its own tool documents', () => {
  const findings = checkEntryFiles(reader({ ...GOOD_ENTRY_FILES, 'GEMINI.md': '@AGENTS.md\n' }));
  assert.equal(findings.length, 1);
  assert.match(findings[0], /^GEMINI\.md: must hold the single line "@\.\/AGENTS\.md"/);
});

test('a missing entry file or instruction file is a finding', () => {
  const { 'GEMINI.md': _gone, ...withoutGemini } = GOOD_ENTRY_FILES;
  assert.match(checkEntryFiles(reader(withoutGemini))[0], /^GEMINI\.md: missing/);
  assert.match(checkEntryFiles(reader({ ...GOOD_ENTRY_FILES, 'AGENTS.md': '  \n' }))[0], /^AGENTS\.md: missing or empty/);
  const { 'AGENTS.md': _none, ...withoutInstructions } = GOOD_ENTRY_FILES;
  assert.match(checkEntryFiles(reader(withoutInstructions))[0], /^AGENTS\.md: missing or empty/);
});

test('the instruction file must stay small enough for every tool to read whole', () => {
  const atLimit = 'a'.repeat(MAX_INSTRUCTIONS_BYTES);
  assert.deepEqual(checkEntryFiles(reader({ ...GOOD_ENTRY_FILES, 'AGENTS.md': atLimit })), []);
  const findings = checkEntryFiles(reader({ ...GOOD_ENTRY_FILES, 'AGENTS.md': `${atLimit}b` }));
  assert.equal(findings.length, 1);
  assert.match(findings[0], new RegExp(`^AGENTS\\.md: ${MAX_INSTRUCTIONS_BYTES + 1} bytes, over the`));
  // Bytes, not characters: Korean text is three bytes a syllable.
  const korean = '가'.repeat(Math.floor(MAX_INSTRUCTIONS_BYTES / 3) + 1);
  assert.equal(checkEntryFiles(reader({ ...GOOD_ENTRY_FILES, 'AGENTS.md': korean })).length, 1);
});

test('ordinary project files are not tool-specific paths', () => {
  assert.deepEqual(
    findToolSpecificPaths([
      'AGENTS.md',
      'CLAUDE.md',
      'GEMINI.md',
      'README.md',
      'harness/README.md',
      'harness/adapters/README.md',
      '.github/workflows/verify.yml',
      '.github/pull_request_template.md',
      'docs/ai/STATE.md',
      'fixtures/vault/Notes/Simple Post.md',
      'site/src/pages/agents.astro',
    ]),
    []
  );
});

test('instruction files below the root, and override files, are findings', () => {
  const paths = [
    'site/AGENTS.md',
    'preprocessor/CLAUDE.md',
    'docs/GEMINI.md',
    'AGENTS.override.md',
    'CLAUDE.local.md',
    'fixtures/vault/Notes/claude.md',
    '.github/copilot-instructions.md',
    '.cursorrules',
    '.mcp.json',
    'opencode.json',
  ];
  const findings = findToolSpecificPaths(paths);
  assert.equal(findings.length, paths.length);
  for (const [index, path] of paths.entries()) {
    assert.ok(findings[index].startsWith(`${path}: a file some tools read as instructions or settings`), findings[index]);
  }
});

test("a tool's own folder is a finding at any depth", () => {
  const paths = [
    '.claude/settings.json',
    '.claude/skills/improve/SKILL.md',
    '.codex/config.toml',
    '.cursor/rules/site.mdc',
    '.gemini/settings.json',
    'site/.cursor/mcp.json',
    '.github/instructions/site.instructions.md',
    '.github/agents/reviewer.md',
    'aidlc/spaces/main/intents/one.md',
  ];
  const findings = findToolSpecificPaths(paths);
  assert.equal(findings.length, paths.length);
  assert.match(findings[0], /^\.claude\/settings\.json: inside \.claude\/, one tool's own folder/);
  assert.match(findings[6], /inside \.github\/instructions\//);
});

test('rules and procedures may not name a tool or a model, except in code', () => {
  const exists = () => true;
  const named = checkNeutralDocuments(
    [{ path: 'harness/rules/x.md', text: '# X\n\nClaude는 계획 모드를 씁니다.\n판단은 Opus, 읽기는 gpt-5.\n' }],
    exists
  );
  assert.equal(named.length, 3);
  assert.match(named[0], /^harness\/rules\/x\.md:3: names a tool or model \("Claude"\)/);
  assert.match(named[1], /^harness\/rules\/x\.md:4: names a tool or model \("Opus"\)/);
  assert.match(named[2], /\("gpt"\)/);

  const inCode = checkNeutralDocuments(
    [{ path: 'AGENTS.md', text: '한 줄 파일은 `CLAUDE.md`와 `GEMINI.md`입니다.\n\n```sh\nclaude --version\n```\n' }],
    exists
  );
  assert.deepEqual(inCode, []);
});

test('the one document about attaching tools may name them, and nothing else may', () => {
  const text = '| Codex | 스스로 읽습니다 |\n\n[Claude Code 문서](https://code.claude.com/docs/en/memory)\n';
  const exists = () => true;
  assert.deepEqual(checkNeutralDocuments([{ path: 'harness/adapters/README.md', text }], exists), []);
  assert.equal(checkNeutralDocuments([{ path: 'harness/adapters/other.md', text }], exists).length, 2);
});

test('an import directive outside code is a finding in every instruction document', () => {
  for (const path of ['AGENTS.md', 'harness/adapters/README.md']) {
    const findings = checkNeutralDocuments(
      [{ path, text: '규칙은 여기에 있습니다.\n@harness/rules/security.md\n메일은 owner@example.com 입니다.\n' }],
      () => true
    );
    assert.equal(findings.length, 1, path);
    assert.match(findings[0], new RegExp(`^${path.replace('.', '\\.')}:2: "@harness/rules/security\\.md" reads as an import`));
  }
});

test('relative links must resolve to a file or folder in the repository', () => {
  const known = new Set(['AGENTS.md', 'harness/README.md', 'harness/rules/security.md', 'harness/rules', 'docs/ai/STATE.md']);
  const exists = (path) => known.has(path);
  const text = [
    '[상태](../docs/ai/STATE.md) [보안](rules/security.md#비밀) [규칙](rules/) [목차](../AGENTS.md)',
    '[형식](https://agents.md/) [위로](#top) [메일](mailto:owner@example.com)',
    '[없는 문서](rules/missing.md)',
    '[밖](../../outside.md)',
    '`[코드 안](rules/also-missing.md)`',
  ].join('\n');
  const findings = checkNeutralDocuments([{ path: 'harness/README.md', text }], exists);
  assert.equal(findings.length, 2);
  assert.match(findings[0], /^harness\/README\.md:3: link to rules\/missing\.md does not resolve/);
  assert.match(findings[1], /^harness\/README\.md:4: link to \.\.\/\.\.\/outside\.md does not resolve/);
});

test('checkRepository reads a working copy and reports every kind of finding', () => {
  const good = workingCopy({
    ...GOOD_ENTRY_FILES,
    'AGENTS.md': '# 작업 지침\n\n[틀](harness/README.md)\n',
    'harness/README.md': '# 일하는 틀\n\n[목차](../AGENTS.md)\n',
    'docs/notes.md': 'Claude와 Codex를 다룬 글은 지침이 아니므로 검사하지 않습니다.\n',
  });
  const bad = workingCopy({
    ...GOOD_ENTRY_FILES,
    'CLAUDE.md': '@AGENTS.md\n\nAlways use the biggest model.\n',
    'harness/rules/x.md': 'Sonnet으로 읽습니다. [없음](missing.md)\n',
    '.claude/settings.json': '{}\n',
    'site/AGENTS.md': '# 다른 지침\n',
  });
  try {
    assert.deepEqual(checkRepository(good.root, good.paths), { documents: 2, findings: [] });
    const { findings } = checkRepository(bad.root, bad.paths);
    assert.equal(findings.length, 5, findings.join('\n'));
    assert.ok(findings.some((finding) => finding.startsWith('CLAUDE.md: must hold the single line')));
    assert.ok(findings.some((finding) => finding.startsWith('.claude/settings.json: inside .claude/')));
    assert.ok(findings.some((finding) => finding.startsWith('site/AGENTS.md: a file some tools read')));
    assert.ok(findings.some((finding) => finding.includes('names a tool or model ("Sonnet")')));
    assert.ok(findings.some((finding) => finding.includes('link to missing.md does not resolve')));
  } finally {
    rmSync(good.root, { recursive: true, force: true });
    rmSync(bad.root, { recursive: true, force: true });
  }
});

test('this repository passes', () => {
  const paths = listRepositoryPaths(REPO_ROOT);
  assert.ok(paths.includes(INSTRUCTIONS), 'git lists the instruction file');
  for (const name of Object.keys(POINTER_FILES)) assert.ok(paths.includes(name), `git lists ${name}`);
  const { documents, findings } = checkRepository(REPO_ROOT, paths);
  assert.deepEqual(findings, []);
  assert.ok(documents >= 2);
});
