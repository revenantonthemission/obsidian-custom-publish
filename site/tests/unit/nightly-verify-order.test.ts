// The nightly job (Jenkinsfile) verifies first and publishes after, in one
// workspace. The verify recipe reads the fixture vault and leaves its output
// behind: fixture posts in content/, a test post the browser checks write for
// themselves, and their own build in site/dist/. None of that may reach the
// published site.
//
// Two things keep it out, and this suite holds both in place.
//
// 1. Order. The real preprocessor run comes after every step that writes test
//    content and before the site build. The pipeline text is checked here, the
//    way write-build-info.test.ts checks the deploy steps.
// 2. The real run clears what was there. It removes every managed folder of
//    the output before it writes (preprocessor/src/output.rs). That is run
//    here with the real binary over an output folder seeded with the browser
//    checks' test post.
//
// A third guard sits in the site build and has its own suite: meta files that
// the manifest does not list stop the build with WR001 (content-data.test.ts).
//
// The job also keeps state of its own in the workspace it verifies in, and the
// verify recipe asks git which files belong to the repository. That state must
// be ignored by git, or a dependency's own files are read as project files.
// The last group below holds that in place.
//
// The preprocessor binary must exist; `just verify-fast` and the nightly
// pipeline build it before this suite runs.
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { afterAll, describe, expect, test } from 'vitest';

const REPO_ROOT = resolve(import.meta.dirname, '..', '..', '..');
const PREPROCESSOR = join(REPO_ROOT, 'preprocessor', 'target', 'release', 'obsidian-press');
const FIXTURE_WRITER = join(
  REPO_ROOT,
  'site',
  'scripts',
  'profile',
  'homepage-fixture-content.mjs'
);

/** The pipeline without its comment lines, so a comment cannot stand in for a step. */
function pipelineSteps(): string {
  return readFileSync(join(REPO_ROOT, 'Jenkinsfile'), 'utf8')
    .split('\n')
    .filter((line) => !line.trim().startsWith('//'))
    .join('\n');
}

function occurrences(text: string, needle: string): number {
  return text.split(needle).length - 1;
}

const BROWSERS = "sh 'cd site && npx playwright install'";
const VERIFY = "sh 'just verify --trace off'";
const REAL_RUN = '--stamp-published';
const SITE_BUILD = "sh 'cd site && npx astro build'";

describe('the nightly job: verification first, the vault after', () => {
  const steps = pipelineSteps();

  test('it runs the recipe a merge is judged on, once', () => {
    expect(occurrences(steps, VERIFY), VERIFY).toBe(1);
  });

  test('it installs the browsers before the recipe needs them', () => {
    expect(occurrences(steps, BROWSERS), BROWSERS).toBe(1);
    expect(steps.indexOf(BROWSERS)).toBeLessThan(steps.indexOf(VERIFY));
  });

  test('it verifies before it reads the vault, and reads the vault before it builds the site', () => {
    expect(occurrences(steps, REAL_RUN), REAL_RUN).toBe(1);
    expect(occurrences(steps, SITE_BUILD), SITE_BUILD).toBe(1);
    expect(steps.indexOf(VERIFY)).toBeLessThan(steps.indexOf(REAL_RUN));
    expect(steps.indexOf(REAL_RUN)).toBeLessThan(steps.indexOf(SITE_BUILD));
  });

  test('nothing writes test content once the vault has been read', () => {
    const after = steps.slice(steps.indexOf(REAL_RUN));
    for (const writer of ['fixtures/', 'just verify', 'test:e2e', 'playwright']) {
      expect(after, `"${writer}" after the real preprocessor run`).not.toContain(writer);
    }
  });

  test('the verify stage has a time limit', () => {
    const stage = steps.slice(
      steps.indexOf("stage('Verify')"),
      steps.indexOf("stage('Preprocess')")
    );
    expect(stage).toMatch(/options \{\s*timeout\(time: \d+, unit: 'MINUTES'\)\s*\}/);
  });
});

describe("the real run clears the browser checks' test post", () => {
  // What the browser checks write into content/ for themselves, relative to it.
  const TEST_POST = ['meta/fixture-e2e-post.json', 'posts/fixture-e2e-post.md'];
  let work: string | undefined;

  afterAll(() => {
    if (work) rmSync(work, { recursive: true, force: true });
  });

  test('the seeded paths are the ones the browser checks write', () => {
    // If the writer grows another file, seed it below as well.
    const source = readFileSync(FIXTURE_WRITER, 'utf8');
    const registered = /registerInManifest\(\[([^\]]*)\]\)/.exec(source);
    expect(registered, 'the writer registers its files in the manifest').not.toBeNull();
    const paths = [...registered![1].matchAll(/'([^']+)'/g)].map((match) => match[1]);
    expect(paths.sort()).toEqual([...TEST_POST].sort());
  });

  test('a run over an output folder that holds the test post leaves no trace of it', () => {
    if (!existsSync(PREPROCESSOR)) {
      throw new Error(
        `this suite runs the preprocessor: build it first with ` +
          `"cargo build --release --manifest-path preprocessor/Cargo.toml" (no file at ${PREPROCESSOR})`
      );
    }
    work = mkdtempSync(join(tmpdir(), 'nightly-order-'));
    const vault = join(work, 'notes');
    const content = join(work, 'content');
    mkdirSync(vault);
    writeFileSync(join(vault, 'Post.md'), '---\npublished: 2026-01-02\n---\n글.\n');

    // The state the verify recipe leaves: the test post, listed in the manifest.
    for (const path of TEST_POST) {
      mkdirSync(dirname(join(content, path)), { recursive: true });
      writeFileSync(join(content, path), path.endsWith('.json') ? '{}\n' : '시험용 글.\n');
    }
    writeFileSync(join(content, 'manifest.json'), `${JSON.stringify(TEST_POST)}\n`);

    const run = spawnSync(PREPROCESSOR, [vault, content], { encoding: 'utf8' });
    expect(run.status, `${run.stdout}\n${run.stderr}`).toBe(0);

    for (const path of TEST_POST) {
      expect(existsSync(join(content, path)), path).toBe(false);
    }
    const manifest: string[] = JSON.parse(readFileSync(join(content, 'manifest.json'), 'utf8'));
    expect(manifest).toContain('meta/post.json');
    expect(manifest.filter((entry) => entry.includes('fixture-e2e-post'))).toEqual([]);
  });
});

// The verify recipe runs in the job's workspace, and one of its checks
// (ops/verify/check-harness.mjs) lists every file git tracks or would add.
// Whatever the job keeps in the workspace for itself has to be ignored by git,
// or that check reads it as project source. The first night the recipe ran in
// the job (2026-12-30) it did: the job's cargo home is in the workspace, git
// did not ignore it, a dependency ships an AGENTS.md of its own, and the
// publish stopped.
describe('the nightly job: what it keeps in the workspace is ignored by git', () => {
  /** Workspace-relative folders the pipeline's environment block points a tool at. */
  function workspaceFolders(): string[] {
    return [...pipelineSteps().matchAll(/=\s*"\$\{WORKSPACE\}\/([^"]+)"/g)].map((match) => match[1]);
  }

  function ignoredByGit(path: string): boolean {
    const result = spawnSync('git', ['check-ignore', '--quiet', path], { cwd: REPO_ROOT });
    expect(result.error, `git check-ignore ${path}`).toBeUndefined();
    // 0: ignored. 1: not ignored. Anything else is git failing, not an answer.
    expect([0, 1], `git check-ignore ${path} exited ${result.status}`).toContain(result.status);
    return result.status === 0;
  }

  test('the job keeps its cargo home in the workspace', () => {
    expect(workspaceFolders()).toContain('.cargo');
  });

  test('git ignores every folder the job keeps there, down to a dependency file', () => {
    for (const folder of workspaceFolders()) {
      const dependencyFile = `${folder}/registry/src/index.example/some-crate-1.0.0/AGENTS.md`;
      expect(ignoredByGit(dependencyFile), `${dependencyFile} must be ignored (.gitignore)`).toBe(true);
    }
  });

  test('the question is a real one: a tracked file is not ignored', () => {
    expect(ignoredByGit('Jenkinsfile')).toBe(false);
  });
});
