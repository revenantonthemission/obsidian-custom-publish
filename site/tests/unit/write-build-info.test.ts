import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import {
  BUILD_INFO_FILE,
  BuildInfoError,
  composeBuildInfo,
  normalizeRef,
  readGitState,
  writeBuildInfo,
} from '../../scripts/write-build-info.mjs';

const COMMIT = '0123456789abcdef0123456789abcdef01234567';
const NOW = new Date('2026-12-25T15:31:02.456Z');
const SCRIPT = resolve(__dirname, '../../scripts/write-build-info.mjs');

const created: string[] = [];
function tempDir() {
  const dir = mkdtempSync(join(tmpdir(), 'build-info-'));
  created.push(dir);
  return dir;
}
afterEach(() => {
  for (const dir of created.splice(0)) rmSync(dir, { recursive: true, force: true });
});

describe('normalizeRef', () => {
  it('reduces remote and full ref names to the branch name', () => {
    expect(normalizeRef('origin/develop')).toBe('develop');
    expect(normalizeRef('refs/heads/main')).toBe('main');
    expect(normalizeRef('refs/remotes/origin/main')).toBe('main');
    expect(normalizeRef(' work/topic-1 \n')).toBe('work/topic-1');
  });

  it('publishes nothing for a detached checkout or an odd value', () => {
    for (const raw of [
      'HEAD',
      '',
      '   ',
      undefined,
      null,
      42,
      'a b',
      '../x',
      'x;rm -rf',
      '-flag',
    ]) {
      expect(normalizeRef(raw), JSON.stringify(raw)).toBeNull();
    }
  });
});

describe('composeBuildInfo', () => {
  it('holds only the schema, commit, branch, dirty flag and build time', () => {
    const info = composeBuildInfo({
      commit: COMMIT,
      ref: 'origin/develop',
      dirty: false,
      now: NOW,
    });
    expect(info).toEqual({
      schema: 1,
      commit: COMMIT,
      ref: 'develop',
      dirty: false,
      builtAt: '2026-12-25T15:31:02Z',
    });
    expect(Object.isFrozen(info)).toBe(true);
  });

  it('rejects a short or malformed commit', () => {
    for (const commit of ['0123456', `${COMMIT}0`, COMMIT.toUpperCase(), '', undefined]) {
      expect(() => composeBuildInfo({ commit, ref: 'main', dirty: false, now: NOW })).toThrowError(
        BuildInfoError
      );
    }
  });

  it('rejects an invalid time', () => {
    expect(() =>
      composeBuildInfo({ commit: COMMIT, ref: 'main', dirty: false, now: new Date('nope') })
    ).toThrowError(/build time/);
  });

  it('treats only a literal true as dirty', () => {
    const base = { commit: COMMIT, ref: 'main', now: NOW };
    expect(composeBuildInfo({ ...base, dirty: true }).dirty).toBe(true);
    expect(composeBuildInfo({ ...base, dirty: 'yes' }).dirty).toBe(false);
  });
});

describe('readGitState', () => {
  function fakeGit(answers: Record<string, string | Error>) {
    return (_command: string, args: string[]) => {
      const answer = answers[args.join(' ')];
      if (answer === undefined) throw new Error(`unexpected git ${args.join(' ')}`);
      if (answer instanceof Error) throw answer;
      return answer;
    };
  }

  it('prefers the build server branch variable over a detached HEAD', () => {
    const state = readGitState({
      env: { GIT_BRANCH: 'origin/develop' },
      run: fakeGit({
        'rev-parse HEAD': `${COMMIT}\n`,
        'status --porcelain --untracked-files=no': '',
      }),
    });
    expect(state).toEqual({ commit: COMMIT, ref: 'origin/develop', dirty: false });
  });

  it('falls back to git for the branch and reports modified tracked files', () => {
    const state = readGitState({
      env: {},
      run: fakeGit({
        'rev-parse HEAD': COMMIT,
        'status --porcelain --untracked-files=no': ' M Justfile\n',
        'rev-parse --abbrev-ref HEAD': 'develop\n',
      }),
    });
    expect(state).toEqual({ commit: COMMIT, ref: 'develop', dirty: true });
  });

  it('fails with a code when git cannot read the commit', () => {
    expect(() =>
      readGitState({ env: {}, run: fakeGit({ 'rev-parse HEAD': new Error('not a repository') }) })
    ).toThrowError(expect.objectContaining({ code: 'BUILD_INFO_GIT_UNAVAILABLE' }));
  });
});

describe('writeBuildInfo', () => {
  const info = composeBuildInfo({ commit: COMMIT, ref: 'develop', dirty: false, now: NOW });

  it('writes build.json into a finished build and leaves no temporary file', () => {
    const dist = tempDir();
    writeFileSync(join(dist, 'index.html'), '<!doctype html>');
    const target = writeBuildInfo(dist, info);
    expect(target).toBe(join(dist, BUILD_INFO_FILE));
    expect(JSON.parse(readFileSync(target, 'utf8'))).toEqual(info);
    expect(readdirSync(dist).sort()).toEqual(['build.json', 'index.html']);
  });

  it('refuses a folder that is not a build', () => {
    expect(() => writeBuildInfo(tempDir(), info)).toThrowError(
      expect.objectContaining({ code: 'BUILD_INFO_DIST_MISSING' })
    );
  });
});

describe('deploy definitions', () => {
  // Every way of publishing has to carry the record, or the watcher reports a
  // missing build the next day. Both definitions are checked here so that an
  // edit to either one is caught before it is merged.
  const root = resolve(__dirname, '../../..');
  const cases = [
    {
      file: 'Jenkinsfile',
      write: "sh 'node site/scripts/write-build-info.mjs site/dist'",
      publish: "sh 'bash site/scripts/publish-dist.sh site/dist",
    },
    {
      file: 'Justfile',
      write: 'node {{site_dir}}/scripts/write-build-info.mjs {{site_dir}}/dist',
      publish: 'bash {{site_dir}}/scripts/publish-dist.sh {{site_dir}}/dist',
    },
  ];

  for (const { file, write, publish } of cases) {
    it(`${file} writes build.json before it copies the build to the web root`, () => {
      const text = readFileSync(join(root, file), 'utf8');
      const writeAt = text.indexOf(write);
      const publishAt = text.indexOf(publish);
      expect(writeAt, `${file} does not call write-build-info.mjs`).toBeGreaterThan(-1);
      expect(publishAt, `${file} does not call publish-dist.sh`).toBeGreaterThan(-1);
      expect(writeAt).toBeLessThan(publishAt);
      expect(text.split(write).length - 1, 'called exactly once').toBe(1);
    });
  }
});

describe('command line', () => {
  it('writes the record for this checkout and prints one summary line', () => {
    const dist = tempDir();
    writeFileSync(join(dist, 'index.html'), '<!doctype html>');
    const result = spawnSync(process.execPath, [SCRIPT, dist], {
      encoding: 'utf8',
      env: { ...process.env, GIT_BRANCH: 'origin/develop' },
    });
    expect(result.status, result.stderr).toBe(0);
    expect(result.stdout).toMatch(
      /^build-info: wrote build\.json commit=[0-9a-f]{7} ref=develop dirty=(true|false) builtAt=\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ\n$/
    );
    const written = JSON.parse(readFileSync(join(dist, 'build.json'), 'utf8'));
    expect(Object.keys(written)).toEqual(['schema', 'commit', 'ref', 'dirty', 'builtAt']);
    expect(written.commit).toMatch(/^[0-9a-f]{40}$/);
    // Public file: nothing in it may look like a path or a host.
    expect(JSON.stringify(written)).not.toMatch(/\/Users\/|\/home\/|localhost|127\.0\.0\.1/);
  });

  it('exits 2 without exactly one folder argument', () => {
    for (const args of [[], ['a', 'b'], ['--help']]) {
      const result = spawnSync(process.execPath, [SCRIPT, ...args], { encoding: 'utf8' });
      expect(result.status).toBe(2);
      expect(result.stderr).toContain('usage: write-build-info.mjs <dist-dir>');
    }
  });

  it('exits 1 with a code when the folder is not a build', () => {
    const result = spawnSync(process.execPath, [SCRIPT, tempDir()], { encoding: 'utf8' });
    expect(result.status).toBe(1);
    expect(result.stderr).toContain('build-info: BUILD_INFO_DIST_MISSING');
  });
});
