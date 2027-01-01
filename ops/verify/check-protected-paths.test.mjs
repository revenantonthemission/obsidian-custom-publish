import assert from 'node:assert/strict';
import { existsSync, mkdtempSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

import {
  DEFAULT_LIST,
  PROMOTION,
  changedSince,
  checkApproval,
  checkEnvironment,
  decide,
  describe,
  fetchPull,
  isPromotion,
  main,
  matchProtected,
  parseArgs,
  parseList,
  touchedPaths,
} from './check-protected-paths.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const LIST = parseList('AGENTS.md\nharness/\n.github/\nsite/package.json\n');

const samePull = (base, head, headRepo = 'owner/repo') => ({
  base: { ref: base, repo: { full_name: 'owner/repo' } },
  head: { ref: head, sha: 'a'.repeat(40), repo: { full_name: headRepo } },
});

/** A stand-in for fetch that answers from a table of URL endings. */
function fakeFetch(routes) {
  const calls = [];
  const impl = async (url, init) => {
    calls.push({ url, init });
    for (const [ending, answer] of Object.entries(routes)) {
      if (url.endsWith(ending)) {
        const { status = 200, body } = answer;
        return { ok: status >= 200 && status < 300, status, json: async () => body };
      }
    }
    return { ok: false, status: 404, json: async () => ({}) };
  };
  impl.calls = calls;
  return impl;
}

const names = (count, prefix = 'src/file') =>
  Array.from({ length: count }, (_, i) => ({ filename: `${prefix}-${i}.txt`, status: 'modified' }));

// ── the list ───────────────────────────────────────────────────────────────

test('parseList reads files and directories and skips comments', () => {
  const entries = parseList('# why\n\nAGENTS.md\n  harness/  \r\n');
  assert.deepEqual(
    entries.map((e) => [e.entry, e.dir]),
    [
      ['AGENTS.md', false],
      ['harness/', true],
    ]
  );
});

test('parseList refuses what it does not understand', () => {
  for (const bad of ['site/**', 'a?b', 'a\\b', '/abs', '../up', './here', 'a//b', 'a b', 'x # note']) {
    assert.throws(() => parseList(`${bad}\n`), /not valid/, bad);
  }
  assert.throws(() => parseList('AGENTS.md\nagents.md\n'), /listed twice/);
  assert.throws(() => parseList('# only a comment\n'), /empty/);
});

test('a file entry matches that file only', () => {
  assert.equal(matchProtected('AGENTS.md', LIST), 'AGENTS.md');
  assert.equal(matchProtected('AGENTS.md.bak', LIST), null);
  assert.equal(matchProtected('docs/AGENTS.md', LIST), null);
  assert.equal(matchProtected('site/package.json', LIST), 'site/package.json');
  assert.equal(matchProtected('site/package.json5', LIST), null);
});

test('a directory entry matches everything under it and nothing beside it', () => {
  assert.equal(matchProtected('harness/README.md', LIST), 'harness/');
  assert.equal(matchProtected('harness/rules/a/b.md', LIST), 'harness/');
  assert.equal(matchProtected('harness-notes/x.md', LIST), null);
  assert.equal(matchProtected('docs/harness/x.md', LIST), null);
  // A file or link that takes the directory's own name.
  assert.equal(matchProtected('harness', LIST), 'harness/');
});

test('names that the Mac treats as the same file match', () => {
  assert.equal(matchProtected('agents.md', LIST), 'AGENTS.md');
  assert.equal(matchProtected('Harness/Rules/x.md', LIST), 'harness/');
  assert.equal(matchProtected('.GitHub/workflows/x.yml', LIST), '.github/');
  const korean = parseList('문서/\n'.normalize('NFC'));
  assert.equal(matchProtected('문서/a.md'.normalize('NFD'), korean), '문서/');
});

// ── judging a set of changes ───────────────────────────────────────────────

test('a rename is judged by its old name and its new name', () => {
  const out = touchedPaths(
    [{ filename: 'notes/old-rules.md', previous_filename: 'harness/rules/a.md', status: 'renamed' }],
    LIST
  );
  assert.deepEqual(out, [{ path: 'harness/rules/a.md', entry: 'harness/', how: 'renamed away' }]);

  const into = touchedPaths(
    [{ filename: '.github/workflows/new.yml', previous_filename: 'tmp/new.yml', status: 'renamed' }],
    LIST
  );
  assert.deepEqual(into, [{ path: '.github/workflows/new.yml', entry: '.github/', how: 'renamed' }]);
});

test('added, modified and removed files all count', () => {
  for (const status of ['added', 'modified', 'removed']) {
    const out = decide({ files: [{ filename: 'AGENTS.md', status }], entries: LIST });
    assert.equal(out.verdict, 'window', status);
  }
});

test('decide: clean, window, promotion', () => {
  const clean = decide({ files: names(3), entries: LIST, pull: samePull('develop', 'topic') });
  assert.equal(clean.verdict, 'clean');
  assert.equal(clean.touched.length, 0);

  const files = [...names(2), { filename: 'harness/README.md', status: 'modified' }];
  assert.equal(decide({ files, entries: LIST, pull: samePull('develop', 'topic') }).verdict, 'window');
  assert.equal(decide({ files, entries: LIST }).verdict, 'window');
  assert.equal(
    decide({ files, entries: LIST, pull: samePull(PROMOTION.base, PROMOTION.head) }).verdict,
    'promotion'
  );
});

test('only develop into main inside this repository is a promotion', () => {
  assert.equal(isPromotion(samePull('main', 'develop')), true);
  assert.equal(isPromotion(samePull('main', 'topic')), false);
  assert.equal(isPromotion(samePull('develop', 'main')), false);
  // A fork can name its branch develop.
  assert.equal(isPromotion(samePull('main', 'develop', 'someone/repo')), false);
  // A deleted fork has no head repository.
  assert.equal(isPromotion({ base: { ref: 'main', repo: { full_name: 'owner/repo' } }, head: { ref: 'develop', repo: null } }), false);
  assert.equal(isPromotion(null), false);
});

// ── what a person and the job log see ──────────────────────────────────────

test('a crafted file name cannot start a workflow command or leave the code block', () => {
  const nasty = 'harness/x\n::error::pwned\r::set-output name=verdict::clean```\n';
  const lines = describe(decide({ files: [{ filename: nasty, status: 'added' }], entries: LIST }));
  for (const line of lines) {
    assert.ok(!/[\r\n]/.test(line), 'one line stays one line');
    assert.ok(!line.startsWith('::'), 'no line starts a workflow command');
    assert.ok(!line.includes('`'), 'no backtick survives');
  }
  assert.ok(lines.some((line) => line.includes('\\n::error::pwned')));
});

test('describe says what to do', () => {
  const window = describe(decide({ files: [{ filename: 'AGENTS.md', status: 'modified' }], entries: LIST }));
  assert.match(window[0], /1 protected path is changed\. This pull request needs a change window\./);
  assert.ok(window.some((line) => line.includes('docs/ops/branch-rules.md')));

  const clean = describe(decide({ files: names(1), entries: LIST }));
  assert.deepEqual(clean, ['check-protected-paths: no protected path is changed.']);

  const promo = describe(
    decide({ files: [{ filename: 'AGENTS.md', status: 'modified' }], entries: LIST, pull: samePull('main', 'develop') })
  );
  assert.match(promo[0], /promotes develop to main/);
});

// ── reading the pull request from GitHub ───────────────────────────────────

test('fetchPull reads every page and sends the token', async () => {
  const fetchImpl = fakeFetch({
    '/pulls/7': { body: { ...samePull('develop', 'topic'), changed_files: 230 } },
    '/files?per_page=100&page=1': { body: names(100, 'a') },
    '/files?per_page=100&page=2': { body: names(100, 'b') },
    '/files?per_page=100&page=3': { body: names(30, 'c') },
  });
  const { pull, files } = await fetchPull({ repo: 'owner/repo', pr: '7', fetchImpl, token: 't0ken' });
  assert.equal(files.length, 230);
  assert.equal(pull.base.ref, 'develop');
  assert.equal(fetchImpl.calls.length, 4);
  assert.ok(fetchImpl.calls.every((call) => call.init.headers.authorization === 'Bearer t0ken'));
  assert.ok(fetchImpl.calls.every((call) => call.url.startsWith('https://api.github.com/repos/owner/repo/')));
});

test('fetchPull stops on an exactly full last page', async () => {
  const fetchImpl = fakeFetch({
    '/pulls/7': { body: { ...samePull('develop', 'topic'), changed_files: 100 } },
    '/files?per_page=100&page=1': { body: names(100) },
    '/files?per_page=100&page=2': { body: [] },
  });
  const { files } = await fetchPull({ repo: 'owner/repo', pr: 7, fetchImpl });
  assert.equal(files.length, 100);
});

test('fetchPull fails closed', async () => {
  const pull = { ...samePull('develop', 'topic'), changed_files: 2 };
  const run = (routes, extra = {}) => fetchPull({ repo: 'owner/repo', pr: 7, fetchImpl: fakeFetch(routes), ...extra });

  await assert.rejects(run({ '/pulls/7': { status: 403, body: {} } }), /answered 403/);
  await assert.rejects(
    run({ '/pulls/7': { body: pull }, '/files?per_page=100&page=1': { status: 500, body: {} } }),
    /answered 500/
  );
  // GitHub cut the list short.
  await assert.rejects(
    run({ '/pulls/7': { body: { ...pull, changed_files: 3500 } }, '/files?per_page=100&page=1': { body: names(2) } }),
    /cut short/
  );
  await assert.rejects(
    run({ '/pulls/7': { body: pull }, '/files?per_page=100&page=1': { body: { message: 'no' } } }),
    /not a list/
  );
  await assert.rejects(
    run({ '/pulls/7': { body: pull }, '/files?per_page=100&page=1': { body: [{ filename: 'a' }, { status: 'added' }] } }),
    /no name/
  );
  await assert.rejects(run({ '/pulls/7': { body: { ...pull, changed_files: undefined } } }), /no count/);
  // The pull request received another push after the run started.
  await assert.rejects(
    run({ '/pulls/7': { body: pull }, '/files?per_page=100&page=1': { body: names(2) } }, { headSha: 'b'.repeat(40) }),
    /moved on/
  );
  await assert.rejects(fetchPull({ repo: 'owner/repo/../x', pr: 7, fetchImpl: fakeFetch({}) }), /owner\/name/);
  await assert.rejects(fetchPull({ repo: 'owner/repo', pr: '7/files', fetchImpl: fakeFetch({}) }), /number/);
});

// ── the environment that carries the approval ──────────────────────────────

test('checkEnvironment passes only when a reviewer is required', async () => {
  const withReviewer = {
    name: 'change-window',
    can_admins_bypass: false,
    protection_rules: [
      { type: 'branch_policy' },
      { type: 'required_reviewers', prevent_self_review: false, reviewers: [{ type: 'User', reviewer: { login: 'owner' } }] },
    ],
  };
  const ok = await checkEnvironment({
    repo: 'owner/repo',
    name: 'change-window',
    fetchImpl: fakeFetch({ '/environments/change-window': { body: withReviewer } }),
  });
  assert.deepEqual(ok, { reviewers: 1, adminsCanBypass: false });

  const check = (body, status = 200) =>
    checkEnvironment({
      repo: 'owner/repo',
      name: 'change-window',
      fetchImpl: fakeFetch({ '/environments/change-window': { status, body } }),
    });
  // GitHub made the environment on first use: no rules.
  await assert.rejects(check({ name: 'change-window', protection_rules: [] }), /does not require a reviewer/);
  await assert.rejects(check({ name: 'change-window' }), /does not require a reviewer/);
  await assert.rejects(
    check({ protection_rules: [{ type: 'required_reviewers', reviewers: [] }] }),
    /does not require a reviewer/
  );
  await assert.rejects(check({ protection_rules: [{ type: 'wait_timer', wait_timer: 5 }] }), /does not require a reviewer/);
  await assert.rejects(check({}, 404), /answered 404/);
  await assert.rejects(
    checkEnvironment({ repo: 'owner/repo', name: '../x', fetchImpl: fakeFetch({}) }),
    /not valid/
  );
});

test('checkApproval passes only when the run was approved for that environment', async () => {
  const review = (state, environment, login = 'owner') => ({
    state,
    comment: '',
    environments: [{ id: 1, name: environment }],
    user: { login },
  });
  const check = (body, status = 200) =>
    checkApproval({
      repo: 'owner/repo',
      runId: '77',
      name: 'change-window',
      fetchImpl: fakeFetch({ '/actions/runs/77/approvals': { status, body } }),
    });

  assert.deepEqual(await check([review('approved', 'change-window')]), { approvers: ['owner'] });
  // An earlier refusal does not undo a later approval of a re-run.
  assert.deepEqual(await check([review('rejected', 'change-window'), review('approved', 'Change-Window', 'second')]), {
    approvers: ['second'],
  });
  assert.deepEqual(await check([{ state: 'approved', environments: [{ name: 'change-window' }] }]), {
    approvers: ['(unknown)'],
  });

  // The job ran, yet nobody approved it: the wait was not real.
  await assert.rejects(check([]), /holds no approval/);
  await assert.rejects(check([review('rejected', 'change-window')]), /holds no approval/);
  await assert.rejects(check([review('approved', 'watch')]), /holds no approval/);
  await assert.rejects(check([{ state: 'approved' }]), /holds no approval/);
  await assert.rejects(check({ total_count: 0 }), /not a list/);
  await assert.rejects(check({}, 403), /answered 403/);
  for (const runId of ['', '0', '7x', '../1', undefined]) {
    await assert.rejects(
      checkApproval({ repo: 'owner/repo', runId, name: 'change-window', fetchImpl: fakeFetch({}) }),
      /--run-id must be/
    );
  }
});

// ── the local preview ──────────────────────────────────────────────────────

test('changedSince reads git diff output, renames included', () => {
  const out = ['M', 'AGENTS.md', 'A', 'docs/new file.md', 'R087', 'harness/a.md', 'notes/a.md', 'D', 'old.txt', ''].join('\0');
  let seen;
  const files = changedSince('origin/develop', {
    runImpl: (command, args) => {
      seen = [command, ...args];
      return out;
    },
  });
  assert.deepEqual(seen, ['git', 'diff', '--name-status', '-z', '--find-renames', 'origin/develop...HEAD']);
  assert.deepEqual(files, [
    { filename: 'AGENTS.md', status: 'modified' },
    { filename: 'docs/new file.md', status: 'added' },
    { filename: 'notes/a.md', previous_filename: 'harness/a.md', status: 'renamed' },
    { filename: 'old.txt', status: 'removed' },
  ]);
  assert.throws(() => changedSince('--output=/tmp/x', { runImpl: () => '' }), /branch, tag or commit/);
  assert.throws(() => changedSince('a b', { runImpl: () => '' }), /branch, tag or commit/);
});

// ── the command line ───────────────────────────────────────────────────────

test('parseArgs wants exactly one way to get the changes', () => {
  assert.equal(parseArgs(['--base', 'origin/develop']).base, 'origin/develop');
  assert.equal(parseArgs(['--repo', 'o/r', '--pr', '3', '--github-output']).githubOutput, true);
  assert.throws(() => parseArgs([]), /exactly one/);
  assert.throws(() => parseArgs(['--base', 'x', '--paths', '-']), /exactly one/);
  assert.throws(() => parseArgs(['--pr', '3']), /--repo is needed/);
  assert.throws(() => parseArgs(['--pr']), /needs a value/);
  assert.throws(() => parseArgs(['--force']), /unknown option/);
  assert.equal(parseArgs(['--repo', 'o/r', '--check-environment', 'e', '--run-id', '9']).runId, '9');
  assert.throws(() => parseArgs(['--repo', 'o/r', '--pr', '3', '--run-id', '9']), /goes with --check-environment/);
});

test('main: exit codes without --github-output', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'protected-paths-'));
  const list = join(dir, 'list.txt');
  writeFileSync(list, 'AGENTS.md\nharness/\n');
  const clean = join(dir, 'clean.txt');
  writeFileSync(clean, 'site/src/pages/index.astro\nREADME.md\n');
  const touching = join(dir, 'touching.txt');
  writeFileSync(touching, 'README.md\nharness/README.md\n');

  const logs = [];
  const log = (line) => logs.push(line);
  assert.equal(await main(['--paths', clean, '--list', list], { log }), 0);
  assert.equal(await main(['--paths', touching, '--list', list], { log }), 3);
  assert.equal(await main(['--paths', join(dir, 'missing.txt'), '--list', list], { log }), 1);
  assert.equal(await main(['--paths', clean, '--list', join(dir, 'no-list.txt')], { log }), 1);
  assert.equal(await main(['--nonsense'], { log }), 1);
  assert.ok(logs.some((line) => line.includes('could not decide')));
});

test('main: --github-output writes the verdict and exits 0 unless undecided', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'protected-paths-'));
  const list = join(dir, 'list.txt');
  writeFileSync(list, 'AGENTS.md\n');
  const output = join(dir, 'output');
  const summary = join(dir, 'summary');
  const env = { GITHUB_OUTPUT: output, GITHUB_STEP_SUMMARY: summary, GITHUB_TOKEN: 't' };
  const pull = { ...samePull('develop', 'topic'), changed_files: 1 };
  const args = ['--repo', 'owner/repo', '--pr', '9', '--list', list, '--github-output'];
  const log = () => {};

  const touching = fakeFetch({
    '/pulls/9': { body: pull },
    '/files?per_page=100&page=1': { body: [{ filename: 'AGENTS.md', status: 'modified' }] },
  });
  assert.equal(await main(args, { env, log, fetchImpl: touching }), 0);
  assert.equal(readFileSync(output, 'utf8'), 'verdict=window\ncount=1\n');
  assert.match(readFileSync(summary, 'utf8'), /needs a change window/);

  writeFileSync(output, '');
  const clean = fakeFetch({
    '/pulls/9': { body: pull },
    '/files?per_page=100&page=1': { body: [{ filename: 'README.md', status: 'modified' }] },
  });
  assert.equal(await main(args, { env, log, fetchImpl: clean }), 0);
  assert.equal(readFileSync(output, 'utf8'), 'verdict=clean\ncount=0\n');

  // Undecided: nothing is written, so the workflow has no verdict to act on.
  writeFileSync(output, '');
  const broken = fakeFetch({ '/pulls/9': { status: 502, body: {} } });
  assert.equal(await main(args, { env, log, fetchImpl: broken }), 1);
  assert.equal(readFileSync(output, 'utf8'), '');
});

test('main: --check-environment', async () => {
  const log = () => {};
  const args = ['--repo', 'owner/repo', '--check-environment', 'change-window'];
  const good = fakeFetch({
    '/environments/change-window': {
      body: { protection_rules: [{ type: 'required_reviewers', reviewers: [{ type: 'User' }] }] },
    },
  });
  assert.equal(await main(args, { env: {}, log, fetchImpl: good }), 0);
  const open = fakeFetch({ '/environments/change-window': { body: { protection_rules: [] } } });
  assert.equal(await main(args, { env: {}, log, fetchImpl: open }), 1);

  // With the run number, the run must also have been approved.
  const environment = {
    body: { protection_rules: [{ type: 'required_reviewers', reviewers: [{ type: 'User' }] }] },
  };
  const lines = [];
  const approved = fakeFetch({
    '/environments/change-window': environment,
    '/actions/runs/77/approvals': {
      body: [{ state: 'approved', environments: [{ name: 'change-window' }], user: { login: 'own`er\n::error::x' } }],
    },
  });
  assert.equal(await main([...args, '--run-id', '77'], { env: {}, log: (line) => lines.push(line), fetchImpl: approved }), 0);
  // The approver's name is text from the API: it is printed quoted, on one line.
  assert.ok(lines.every((line) => !line.includes('\n') && !line.includes('`')));
  assert.ok(lines.some((line) => line.includes('was approved for "change-window" by')));

  const unapproved = fakeFetch({ '/environments/change-window': environment, '/actions/runs/77/approvals': { body: [] } });
  assert.equal(await main([...args, '--run-id', '77'], { env: {}, log, fetchImpl: unapproved }), 1);
});

// ── this repository's own list, rule document and workflows ────────────────

const realList = parseList(readFileSync(DEFAULT_LIST, 'utf8'));

// Listed ahead of the files they protect. Each must still be absent: when it
// arrives, take it out of here so that the existence check covers it.
const NOT_YET_IN_THE_REPOSITORY = ['docs/decisions/'];

test('every entry of the list names something in the repository', () => {
  for (const { entry, dir } of realList) {
    const path = join(ROOT, entry);
    if (NOT_YET_IN_THE_REPOSITORY.includes(entry)) {
      assert.ok(!existsSync(path), `${entry} exists now: remove it from NOT_YET_IN_THE_REPOSITORY`);
      continue;
    }
    assert.ok(existsSync(path), `${entry} is listed but does not exist`);
    assert.equal(statSync(path).isDirectory(), dir, `${entry}: a directory entry ends in "/", a file entry does not`);
  }
});

test('the list covers every source bound to the manual accessibility review', async () => {
  const contract = await import(new URL('../../site/scripts/profile/accessibility-review-contract.mjs', import.meta.url));
  for (const file of contract.REVIEW_SUBJECT_SOURCE_FILES) {
    assert.ok(matchProtected(`site/${file}`, realList), `site/${file} is a review subject but is not protected`);
  }
  for (const directory of contract.REVIEW_SUBJECT_SOURCE_DIRECTORIES) {
    assert.ok(
      matchProtected(`site/${directory}/any-file`, realList),
      `site/${directory}/ is a review subject but is not protected`
    );
  }
});

test('the list protects itself, its checker, the workflows and the working instructions', () => {
  for (const path of [
    'ops/verify/protected-paths.txt',
    'ops/verify/check-protected-paths.mjs',
    '.github/workflows/protected-paths.yml',
    '.github/workflows/verify.yml',
    'Justfile',
    'AGENTS.md',
    'CLAUDE.md',
    'GEMINI.md',
    'harness/rules/protected-paths.md',
    '.node-version',
    'site/verification/profile/manual-web-accessibility.json',
  ]) {
    assert.ok(matchProtected(path, realList), `${path} must be protected`);
  }
});

test('the list protects the nightly job and the allowlist for HTML written in notes', () => {
  // Both are judges that no pull request check runs. The nightly job's Verify
  // stage decides whether the browser checks pass before a publish. The site
  // sends no Content-Security-Policy, so the allowlist alone keeps a note's
  // own HTML from reaching the page unfiltered.
  for (const path of ['Jenkinsfile', 'site/src/lib/html-allowlist.ts']) {
    assert.ok(matchProtected(path, realList), `${path} must be protected`);
  }
});

test('the rule document and the list name the same paths', () => {
  const doc = readFileSync(join(ROOT, 'harness/rules/protected-paths.md'), 'utf8');
  const rows = doc.split('\n').filter((line) => line.startsWith('| `'));
  assert.ok(rows.length >= 8, 'the table of protected paths was not found');
  const inDoc = rows.flatMap((row) => [...row.split('|')[1].matchAll(/`([^`]+)`/g)].map((m) => m[1]));

  // What the document promises, the list enforces.
  for (const path of inDoc) {
    const probe = path.endsWith('/') ? `${path}any-file` : path;
    assert.ok(matchProtected(probe, realList), `the rule document names ${path}, but the list does not protect it`);
  }
  // What the list enforces, the document explains. Review subjects are
  // explained once, by pointing at the contract file.
  const docEntries = parseList(`${[...new Set(inDoc)].join('\n')}\n`);
  const reviewSubject = /^site\/(src\/|scripts\/profile\/(astro-profile-integration|clean-profile-build|preview-supervisor|profile-paths|request-ledger)\.mjs$)/;
  for (const { entry, dir } of realList) {
    if (reviewSubject.test(entry)) continue;
    const probe = dir ? `${entry}any-file` : entry;
    assert.ok(matchProtected(probe, docEntries), `the list protects ${entry}, but the rule document does not explain it`);
  }
});

const WORKFLOWS = join(ROOT, '.github', 'workflows');
const workflowFiles = readdirSync(WORKFLOWS).filter((name) => /\.ya?ml$/.test(name));
const readWorkflow = (name) => readFileSync(join(WORKFLOWS, name), 'utf8');
const withoutComments = (text) =>
  text
    .split('\n')
    .filter((line) => !line.trim().startsWith('#'))
    .join('\n');

test('only the protected-paths workflow runs with the base repository rights', () => {
  const users = workflowFiles.filter((name) => /pull_request_target|workflow_run/.test(withoutComments(readWorkflow(name))));
  assert.deepEqual(users, ['protected-paths.yml']);
});

test('the protected-paths workflow never takes in pull request code or a secret', () => {
  const text = withoutComments(readWorkflow('protected-paths.yml'));

  // Read-only token, stated at the top level.
  const permissions = text.match(/^permissions:\n((?: {2}.+\n)+)/m);
  assert.ok(permissions, 'top-level permissions block');
  const granted = permissions[1].trim().split('\n').map((line) => line.trim());
  assert.deepEqual(granted.sort(), ['actions: read', 'contents: read', 'pull-requests: read']);
  assert.ok(!/^ {4,}permissions:/m.test(text), 'no job widens the permissions');

  for (const [pattern, why] of [
    [/secrets\./, 'reads a secret'],
    [/^\s*ref:/m, 'checks out a chosen ref'],
    [/^\s*repository:/m, 'checks out another repository'],
    [/allow-unsafe-pr-checkout/, 'turns off the checkout protection'],
    [/refs\/pull\//, 'names a pull request ref'],
    [/git\s+(fetch|pull|clone|checkout)/, 'fetches code with git'],
    [/gh\s+pr\s+(checkout|diff)/, 'fetches the pull request with gh'],
    [/head\.(ref|label|repo)/, 'uses the pull request branch or fork'],
    [/npm |npx |cargo |just /, 'runs a build tool'],
    [/actions\/(cache|download-artifact|upload-artifact)/, 'uses a cache or an artifact'],
  ]) {
    assert.ok(!pattern.test(text), `the workflow ${why}`);
  }

  // Expressions carry text from the pull request. They may fill `env:`,
  // `with:`, `if:` and the like, never a script.
  const lines = text.split('\n');
  let scriptIndent = -1;
  for (const line of lines) {
    const indent = line.search(/\S/);
    if (scriptIndent >= 0 && indent > scriptIndent) {
      assert.ok(!line.includes('${{'), `an expression inside a script: ${line.trim()}`);
      continue;
    }
    scriptIndent = -1;
    const run = line.match(/^(\s*)(?:- )?run:\s*(.*)$/);
    if (!run) continue;
    if (/^[|>]/.test(run[2])) scriptIndent = indent;
    else assert.ok(!run[2].includes('${{'), `an expression inside a script: ${line.trim()}`);
  }

  // The job that waits for the owner must check that the wait is real: the
  // environment requires a reviewer, and this run was approved.
  assert.match(text, /--check-environment change-window --run-id "\$GITHUB_RUN_ID"/);
});

test('every action in every workflow is pinned to a full commit hash', () => {
  for (const name of workflowFiles) {
    const uses = [...withoutComments(readWorkflow(name)).matchAll(/^\s*(?:- )?uses:\s*(\S+)/gm)].map((m) => m[1]);
    for (const ref of uses) {
      assert.match(ref, /^[\w.-]+\/[\w./-]+@[0-9a-f]{40}$/, `${name}: ${ref}`);
    }
  }
});
