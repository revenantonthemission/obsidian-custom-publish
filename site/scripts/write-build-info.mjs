#!/usr/bin/env node
// Writes <dist>/build.json: which commit the published site was built from,
// and when. The file is public (it is served at /build.json), so it holds
// nothing but that: no paths, no host names, no build-server details.
//
// Why it exists: a watcher outside this machine reads /build.json to tell
// "the site answers" apart from "the site answers with last week's build".
// Publishing stopped for two months in 2026 without anything noticing; the
// age of this file is what makes that visible.
//
// It runs after `astro build` and before the copy to the web root, from the
// Jenkins pipeline and the Justfile deploy recipe. It is a separate script, not
// an Astro integration, because astro.config.mjs and package.json are
// accessibility-review subjects and must not change for this.
//
// Usage: node site/scripts/write-build-info.mjs <dist-dir>
//   Exit 0 and one summary line on success; exit 1 when the commit cannot be
//   read or <dist-dir> is not a finished build; exit 2 on a usage error. A
//   failure stops the deploy: publishing a build that cannot say what it is
//   would defeat the check.

import { execFileSync } from 'node:child_process';
import { existsSync, renameSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

export const BUILD_INFO_FILE = 'build.json';
export const BUILD_INFO_SCHEMA = 1;

const COMMIT = /^[0-9a-f]{40}$|^[0-9a-f]{64}$/;
const REF = /^[A-Za-z0-9][A-Za-z0-9._/-]{0,199}$/;

export class BuildInfoError extends Error {
  constructor(code, message) {
    super(message);
    this.name = 'BuildInfoError';
    this.code = code;
  }
}

/**
 * A branch name as a reader expects it: `origin/develop` and
 * `refs/heads/develop` both become `develop`. A detached checkout (`HEAD`), an
 * empty value or anything that is not a plain branch name becomes null, so an
 * odd environment value is never published.
 */
export function normalizeRef(raw) {
  if (typeof raw !== 'string') return null;
  const name = raw
    .trim()
    .replace(/^refs\/heads\//, '')
    .replace(/^refs\/remotes\/[^/]+\//, '')
    .replace(/^origin\//, '');
  if (name === '' || name === 'HEAD' || !REF.test(name) || name.includes('..')) return null;
  return name;
}

/** The record itself. Pure: every input is an argument. */
export function composeBuildInfo({ commit, ref, dirty, now }) {
  if (typeof commit !== 'string' || !COMMIT.test(commit)) {
    throw new BuildInfoError('BUILD_INFO_COMMIT_INVALID', 'the commit is not a full hash');
  }
  if (!(now instanceof Date) || Number.isNaN(now.getTime())) {
    throw new BuildInfoError('BUILD_INFO_TIME_INVALID', 'the build time is not a valid date');
  }
  return Object.freeze({
    schema: BUILD_INFO_SCHEMA,
    commit,
    ref: normalizeRef(ref),
    // True when tracked files differed from the commit, so the commit alone
    // does not describe what was published.
    dirty: dirty === true,
    builtAt: `${now.toISOString().slice(0, 19)}Z`,
  });
}

/**
 * Reads the commit, the branch and whether tracked files were modified.
 * `run` is injectable for tests. The branch comes from the build server's
 * variable when it is set (its checkout is detached), otherwise from git.
 */
export function readGitState({ cwd, env = process.env, run = execFileSync } = {}) {
  const git = (...args) =>
    run('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
  let commit;
  try {
    commit = git('rev-parse', 'HEAD');
  } catch {
    throw new BuildInfoError('BUILD_INFO_GIT_UNAVAILABLE', 'git could not read the current commit');
  }
  let dirty;
  try {
    dirty = git('status', '--porcelain', '--untracked-files=no') !== '';
  } catch {
    throw new BuildInfoError('BUILD_INFO_GIT_UNAVAILABLE', 'git could not read the tree status');
  }
  let ref = env.GIT_BRANCH || env.BRANCH_NAME || null;
  if (!ref) {
    try {
      ref = git('rev-parse', '--abbrev-ref', 'HEAD');
    } catch {
      ref = null;
    }
  }
  return { commit, ref, dirty };
}

/**
 * Writes the record into a finished build. The temporary name plus rename
 * means a reader never sees half a file.
 */
export function writeBuildInfo(distDir, info) {
  const root = resolve(distDir);
  if (!existsSync(join(root, 'index.html'))) {
    throw new BuildInfoError(
      'BUILD_INFO_DIST_MISSING',
      'the build output has no index.html; run the site build first'
    );
  }
  const target = join(root, BUILD_INFO_FILE);
  const temporary = join(root, `.${BUILD_INFO_FILE}.tmp`);
  writeFileSync(temporary, `${JSON.stringify(info, null, 2)}\n`);
  renameSync(temporary, target);
  return target;
}

function main(argv) {
  if (argv.length !== 1 || argv[0].startsWith('-')) {
    console.error('usage: write-build-info.mjs <dist-dir>');
    return 2;
  }
  try {
    const info = composeBuildInfo({ ...readGitState(), now: new Date() });
    writeBuildInfo(argv[0], info);
    console.log(
      `build-info: wrote ${BUILD_INFO_FILE} commit=${info.commit.slice(0, 7)} ref=${info.ref ?? 'none'} dirty=${info.dirty} builtAt=${info.builtAt}`
    );
    return 0;
  } catch (error) {
    if (error instanceof BuildInfoError) {
      console.error(`build-info: ${error.code}: ${error.message}`);
      return 1;
    }
    throw error;
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exitCode = main(process.argv.slice(2));
}
