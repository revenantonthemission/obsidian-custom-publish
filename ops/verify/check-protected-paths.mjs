#!/usr/bin/env node
// Does a set of changed files touch a protected path?
//
// A protected path changes only in a change window: a pull request the owner
// approves as one (harness/rules/protected-paths.md). This script answers the
// question above and nothing else. Who approves, and how, lives in the
// workflow that calls it (.github/workflows/protected-paths.yml) and in
// docs/ops/branch-rules.md.
//
// It reads file names only. It never checks out, fetches or runs a pull
// request's code, so it is safe to run with the base repository's token.
//
// Usage
//   node ops/verify/check-protected-paths.mjs --repo <owner/name> --pr <number> [--head-sha <sha>] [--github-output]
//   node ops/verify/check-protected-paths.mjs --base <git ref>
//   node ops/verify/check-protected-paths.mjs --paths <file, or - for standard input>
//   node ops/verify/check-protected-paths.mjs --repo <owner/name> --check-environment <name> [--run-id <number>]
//
// Exit codes
//   0  no protected path is changed, or the pull request is a promotion
//   3  a protected path is changed: the pull request needs a change window
//   1  could not decide (list unreadable, API error, truncated file list)
//
// With --github-output the verdict goes to $GITHUB_OUTPUT as
// verdict=clean|promotion|window and the exit code is 0 for all three, so a
// workflow can branch on it. An undecided run still exits 1.
//
// --check-environment confirms that the named environment requires a
// reviewer. GitHub creates a missing environment on first use with no rules
// at all, which would turn an approval gate into an open door; a job that
// waits on an environment calls this to fail instead. With --run-id it also
// confirms that the review history of that workflow run holds an approval of
// the environment, so the job fails if it was let through any other way.

import { execFileSync } from 'node:child_process';
import { appendFileSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const NAME = 'check-protected-paths';
const HERE = dirname(fileURLToPath(import.meta.url));

export const DEFAULT_LIST = join(HERE, 'protected-paths.txt');

// `develop` reaches `main` through a pull request that carries every change
// since the last promotion. Each of those changes was judged when it entered
// `develop`, so the promotion itself is not a change window.
export const PROMOTION = Object.freeze({ head: 'develop', base: 'main' });

// GitHub lists at most 3,000 files for a pull request, 100 to a page.
const PAGE_SIZE = 100;
const MAX_PAGES = 31;

const USAGE = `Usage:
  node ops/verify/check-protected-paths.mjs --repo <owner/name> --pr <number> [--head-sha <sha>] [--github-output]
  node ops/verify/check-protected-paths.mjs --base <git ref>
  node ops/verify/check-protected-paths.mjs --paths <file, or - for standard input>
  node ops/verify/check-protected-paths.mjs --repo <owner/name> --check-environment <name> [--run-id <number>]
Options:
  --list <file>   the protected path list (default: ops/verify/protected-paths.txt)`;

// The Mac's file system folds case and Unicode form, so two names that differ
// only that way are one file there. Compare the way the Mac would.
const fold = (text) => text.normalize('NFC').toLowerCase();

/** Parse the list file into entries. Throws on anything it does not understand. */
export function parseList(text) {
  const entries = [];
  const seen = new Set();
  const problems = [];
  text.split(/\r?\n/).forEach((raw, index) => {
    const line = raw.trim();
    if (line === '' || line.startsWith('#')) return;
    const where = `line ${index + 1}`;
    if (/[*?[\]\\]/.test(line)) {
      problems.push(`${where}: wildcards and backslashes are not supported`);
      return;
    }
    if (/\s/.test(line)) {
      problems.push(`${where}: one path per line, comments on their own line`);
      return;
    }
    const parts = line.replace(/\/$/, '').split('/');
    if (line.startsWith('/') || parts.some((part) => part === '' || part === '.' || part === '..')) {
      problems.push(`${where}: write the path from the repository root, without ./ or ../`);
      return;
    }
    const key = fold(line);
    if (seen.has(key)) {
      problems.push(`${where}: listed twice`);
      return;
    }
    seen.add(key);
    entries.push({ entry: line, key, dir: line.endsWith('/') });
  });
  if (problems.length > 0) {
    throw new Error(`the protected path list is not valid:\n  ${problems.join('\n  ')}`);
  }
  if (entries.length === 0) throw new Error('the protected path list is empty');
  return entries;
}

/** The list entry that protects `path`, or null. */
export function matchProtected(path, entries) {
  const key = fold(path);
  for (const item of entries) {
    if (!item.dir) {
      if (key === item.key) return item.entry;
      continue;
    }
    // A directory entry also covers a file or link that takes the directory's
    // own name.
    if (key.startsWith(item.key) || key === item.key.slice(0, -1)) return item.entry;
  }
  return null;
}

/** Every protected path among the changed files, old names of renames included. */
export function touchedPaths(files, entries) {
  const touched = [];
  for (const file of files) {
    const names = [[file.filename, file.status || 'changed']];
    if (file.previous_filename) names.push([file.previous_filename, 'renamed away']);
    for (const [path, how] of names) {
      const entry = matchProtected(path, entries);
      if (entry) touched.push({ path, entry, how });
    }
  }
  return touched;
}

/** True for the pull request that promotes `develop` to `main` inside this repository. */
export function isPromotion(pull) {
  const headRepo = pull?.head?.repo?.full_name;
  return (
    pull?.base?.ref === PROMOTION.base &&
    pull?.head?.ref === PROMOTION.head &&
    typeof headRepo === 'string' &&
    headRepo !== '' &&
    headRepo === pull?.base?.repo?.full_name
  );
}

/** clean: nothing protected changed. promotion: see PROMOTION. window: needs the owner. */
export function decide({ files, entries, pull = null }) {
  const touched = touchedPaths(files, entries);
  if (touched.length === 0) return { verdict: 'clean', touched };
  if (pull && isPromotion(pull)) return { verdict: 'promotion', touched };
  return { verdict: 'window', touched };
}

async function getJson(url, { fetchImpl, token }) {
  const headers = { accept: 'application/vnd.github+json', 'user-agent': NAME };
  if (token) headers.authorization = `Bearer ${token}`;
  const response = await fetchImpl(url, { headers });
  if (!response.ok) throw new Error(`GitHub answered ${response.status} for ${url}`);
  return response.json();
}

function repoUrl(repo, apiUrl) {
  if (!/^[\w.-]+\/[\w.-]+$/.test(repo ?? '')) throw new Error('--repo must look like owner/name');
  return `${apiUrl.replace(/\/+$/, '')}/repos/${repo}`;
}

/** The pull request and the names of every file it changes. Fails closed. */
export async function fetchPull({
  repo,
  pr,
  headSha = '',
  fetchImpl = globalThis.fetch,
  token = '',
  apiUrl = 'https://api.github.com',
}) {
  if (!/^[1-9]\d*$/.test(String(pr))) throw new Error('--pr must be a pull request number');
  const base = `${repoUrl(repo, apiUrl)}/pulls/${pr}`;
  const pull = await getJson(base, { fetchImpl, token });
  if (!Number.isInteger(pull?.changed_files)) {
    throw new Error('the pull request answer has no count of changed files');
  }
  if (headSha && pull?.head?.sha !== headSha) {
    throw new Error('the pull request has moved on since this run started; the next run judges it');
  }

  const files = [];
  for (let page = 1; ; page += 1) {
    if (page > MAX_PAGES) throw new Error('GitHub keeps returning full pages of files');
    const batch = await getJson(`${base}/files?per_page=${PAGE_SIZE}&page=${page}`, {
      fetchImpl,
      token,
    });
    if (!Array.isArray(batch)) throw new Error('the list of changed files is not a list');
    for (const file of batch) {
      const previous = file?.previous_filename;
      if (typeof file?.filename !== 'string' || file.filename === '') {
        throw new Error('a changed file has no name');
      }
      if (previous !== undefined && previous !== null && typeof previous !== 'string') {
        throw new Error('a renamed file has an unreadable old name');
      }
      files.push({
        filename: file.filename,
        previous_filename: previous || undefined,
        status: typeof file.status === 'string' ? file.status : 'changed',
      });
    }
    if (batch.length < PAGE_SIZE) break;
  }

  // Past its limit GitHub cuts the list short without saying so. A pull
  // request that cannot be seen whole cannot be judged from names.
  if (files.length !== pull.changed_files) {
    throw new Error(
      `GitHub lists ${files.length} changed files but the pull request has ${pull.changed_files}; ` +
        'the list is cut short, so this check cannot decide'
    );
  }
  return { pull, files };
}

/** Does the environment make a job wait for a reviewer? Throws when it does not. */
export async function checkEnvironment({
  repo,
  name,
  fetchImpl = globalThis.fetch,
  token = '',
  apiUrl = 'https://api.github.com',
}) {
  if (!/^[\w.-]+$/.test(name ?? '')) throw new Error('the environment name is not valid');
  const environment = await getJson(`${repoUrl(repo, apiUrl)}/environments/${name}`, {
    fetchImpl,
    token,
  });
  const rules = Array.isArray(environment?.protection_rules) ? environment.protection_rules : [];
  const reviewers = rules
    .filter((rule) => rule?.type === 'required_reviewers')
    .flatMap((rule) => (Array.isArray(rule.reviewers) ? rule.reviewers : []));
  if (reviewers.length === 0) {
    throw new Error(
      `the environment "${name}" does not require a reviewer, so waiting on it approves nothing. ` +
        'The owner sets it up: docs/ops/branch-rules.md'
    );
  }
  return { reviewers: reviewers.length, adminsCanBypass: environment.can_admins_bypass === true };
}

/** Does the run's review history hold an approval of the environment? Throws when it does not. */
export async function checkApproval({
  repo,
  runId,
  name,
  fetchImpl = globalThis.fetch,
  token = '',
  apiUrl = 'https://api.github.com',
}) {
  if (!/^[\w.-]+$/.test(name ?? '')) throw new Error('the environment name is not valid');
  if (!/^[1-9]\d*$/.test(String(runId ?? ''))) throw new Error('--run-id must be the number of a workflow run');
  const reviews = await getJson(`${repoUrl(repo, apiUrl)}/actions/runs/${runId}/approvals`, {
    fetchImpl,
    token,
  });
  if (!Array.isArray(reviews)) throw new Error('the review history of the run is not a list');
  // GitHub does not tell environment names apart by case.
  const wanted = name.toLowerCase();
  const approvals = reviews.filter(
    (review) =>
      review?.state === 'approved' &&
      Array.isArray(review.environments) &&
      review.environments.some((item) => typeof item?.name === 'string' && item.name.toLowerCase() === wanted)
  );
  if (approvals.length === 0) {
    throw new Error(
      `the review history of this run holds no approval of the environment "${name}", ` +
        'so nobody approved this change window. The owner approves it: docs/ops/branch-rules.md'
    );
  }
  return {
    approvers: approvals.map((review) => (typeof review.user?.login === 'string' ? review.user.login : '(unknown)')),
  };
}

/** Files changed on this branch since it left `base`, as GitHub would list them. */
export function changedSince(base, { runImpl = execFileSync } = {}) {
  if (!/^[\w./-]+$/.test(base ?? '') || base.startsWith('-')) {
    throw new Error('--base must be a branch, tag or commit');
  }
  const out = runImpl('git', ['diff', '--name-status', '-z', '--find-renames', `${base}...HEAD`], {
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  });
  const fields = out.split('\0');
  const files = [];
  for (let i = 0; i < fields.length; ) {
    const status = fields[i];
    if (status === '') break;
    const kind = status[0];
    if (kind === 'R' || kind === 'C') {
      files.push({
        filename: fields[i + 2],
        previous_filename: kind === 'R' ? fields[i + 1] : undefined,
        status: kind === 'R' ? 'renamed' : 'copied',
      });
      i += 3;
    } else {
      files.push({ filename: fields[i + 1], status: STATUS_WORDS[kind] ?? 'changed' });
      i += 2;
    }
  }
  if (files.some((file) => typeof file.filename !== 'string' || file.filename === '')) {
    throw new Error('could not read the output of git diff');
  }
  return files;
}

const STATUS_WORDS = { A: 'added', D: 'removed', M: 'modified', T: 'changed' };

function readPaths(source) {
  const text = readFileSync(source === '-' ? 0 : source, 'utf8');
  return text
    .split(/\r?\n/)
    .filter((line) => line !== '')
    .map((filename) => ({ filename, status: 'changed' }));
}

// File names come from the pull request, so they are untrusted text. Quoting
// them keeps a crafted name from starting a workflow command or breaking out
// of the summary's code block.
const quote = (text) => JSON.stringify(text).replace(/`/g, "'");

/** The lines a person reads. */
export function describe({ verdict, touched }) {
  const lines = [];
  const count = touched.length;
  const paths = count === 1 ? '1 protected path is' : `${count} protected paths are`;
  if (verdict === 'clean') {
    lines.push(`${NAME}: no protected path is changed.`);
    return lines;
  }
  if (verdict === 'promotion') {
    lines.push(
      `${NAME}: this pull request promotes ${PROMOTION.head} to ${PROMOTION.base}. ` +
        `${paths} changed; each change was judged when it entered ${PROMOTION.head}.`
    );
  } else {
    lines.push(`${NAME}: ${paths} changed. This pull request needs a change window.`);
  }
  for (const item of touched) {
    lines.push(`  - ${quote(item.path)} (${item.how}; protected by ${item.entry})`);
  }
  if (verdict === 'window') {
    lines.push('  The rule: harness/rules/protected-paths.md');
    lines.push('  How a change window is approved: docs/ops/branch-rules.md');
  }
  return lines;
}

export function parseArgs(argv) {
  const opts = { list: DEFAULT_LIST, githubOutput: false };
  const takesValue = {
    '--repo': 'repo',
    '--pr': 'pr',
    '--head-sha': 'headSha',
    '--base': 'base',
    '--paths': 'paths',
    '--list': 'list',
    '--check-environment': 'environment',
    '--run-id': 'runId',
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--github-output') {
      opts.githubOutput = true;
    } else if (takesValue[arg]) {
      const value = argv[i + 1];
      if (value === undefined) throw new Error(`${arg} needs a value`);
      opts[takesValue[arg]] = value;
      i += 1;
    } else {
      throw new Error(`unknown option ${quote(arg)}`);
    }
  }
  const modes = [opts.pr, opts.base, opts.paths, opts.environment].filter((v) => v !== undefined);
  if (modes.length !== 1) {
    throw new Error('give exactly one of --pr, --base, --paths, --check-environment');
  }
  if ((opts.pr || opts.environment) && !opts.repo) throw new Error('--repo is needed');
  if (opts.runId !== undefined && !opts.environment) {
    throw new Error('--run-id goes with --check-environment');
  }
  return opts;
}

export async function main(argv, { env = process.env, log = console.log, fetchImpl } = {}) {
  let opts;
  try {
    opts = parseArgs(argv);
  } catch (error) {
    log(`${NAME}: ${error.message}`);
    log(USAGE);
    return 1;
  }

  const api = {
    fetchImpl: fetchImpl ?? globalThis.fetch,
    token: env.GITHUB_TOKEN || env.GH_TOKEN || '',
    apiUrl: env.GITHUB_API_URL || 'https://api.github.com',
  };

  try {
    if (opts.environment) {
      const found = await checkEnvironment({ repo: opts.repo, name: opts.environment, ...api });
      log(`${NAME}: the environment "${opts.environment}" requires a reviewer.`);
      if (found.adminsCanBypass) {
        log('  Note: administrators may still start its jobs without a review.');
      }
      if (opts.runId !== undefined) {
        const { approvers } = await checkApproval({
          repo: opts.repo,
          runId: opts.runId,
          name: opts.environment,
          ...api,
        });
        log(`${NAME}: this run was approved for "${opts.environment}" by ${approvers.map(quote).join(', ')}.`);
      }
      return 0;
    }

    const entries = parseList(readFileSync(opts.list, 'utf8'));
    let files;
    let pull = null;
    if (opts.pr) {
      ({ pull, files } = await fetchPull({ repo: opts.repo, pr: opts.pr, headSha: opts.headSha, ...api }));
    } else if (opts.base) {
      files = changedSince(opts.base);
    } else {
      files = readPaths(opts.paths);
    }

    const result = decide({ files, entries, pull });
    const lines = describe(result);
    for (const line of lines) log(line);

    if (opts.githubOutput) {
      if (!env.GITHUB_OUTPUT) throw new Error('--github-output needs $GITHUB_OUTPUT');
      appendFileSync(env.GITHUB_OUTPUT, `verdict=${result.verdict}\ncount=${result.touched.length}\n`);
      if (env.GITHUB_STEP_SUMMARY) {
        appendFileSync(env.GITHUB_STEP_SUMMARY, `\`\`\`text\n${lines.join('\n')}\n\`\`\`\n`);
      }
      return 0;
    }
    return result.verdict === 'window' ? 3 : 0;
  } catch (error) {
    log(`${NAME}: could not decide. ${error.message}`);
    return 1;
  }
}

const invokedPath = process.argv[1] ? new URL(`file://${process.argv[1]}`).href : '';
if (invokedPath && import.meta.url === invokedPath) {
  process.exitCode = await main(process.argv.slice(2));
}
