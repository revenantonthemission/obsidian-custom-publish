#!/usr/bin/env node
// Looks at the published site from outside and answers one question: is it up,
// and is the build it serves recent?
//
// It reads two public addresses, the front page and /build.json (written by
// site/scripts/write-build-info.mjs at publish time), and judges the age of
// the build. The nightly publish refreshes that file every day, so a build
// older than the limit means publishing has stopped, even while the site still
// answers. That is the failure the checks on the build machine cannot see:
// they only run at the end of a publish that worked.
//
// It needs nothing but Node: no dependencies, no credentials, no repository
// state. The scheduled workflow .github/workflows/watch.yml runs it; so can a
// person, from any machine.
//
// Usage:
//   node ops/watch/check-published-build.mjs --origin https://example.org
//     [--max-age-hours 26] [--expect-ref main] [--expect-commit <full hash>]
//     [--report-only]
//
//   --max-age-hours   how old the published build may be (default 26: one day
//                     between publishes plus two hours of slack)
//   --expect-ref      fail unless the build came from this branch
//   --expect-commit   fail unless the build is exactly this commit
//   --report-only     print the verdict but always exit 0
//
// Output: one JSON line on stdout (the record), a short summary on stderr, and
// a table in the GitHub job summary when GITHUB_STEP_SUMMARY is set.
// Exit: 0 healthy, 1 not healthy, 2 usage error.
//
// What to do about each verdict: docs/ops/monitoring.md

import { appendFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

export const DEFAULT_MAX_AGE_HOURS = 26;
export const BUILD_INFO_PATH = '/build.json';
export const USER_AGENT = 'published-build-watch/1';

const MAX_BODY_BYTES = 4096;
const FUTURE_SLACK_MS = 5 * 60 * 1000;
const COMMIT = /^[0-9a-f]{40}$|^[0-9a-f]{64}$/;
const REF = /^[A-Za-z0-9][A-Za-z0-9._/-]{0,199}$/;
const BUILT_AT = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/;
const LOOPBACK = new Set(['127.0.0.1', 'localhost', '[::1]']);

export class UsageError extends Error {}

/** Command-line options. Throws UsageError with a message fit to print. */
export function parseArgs(argv) {
  const options = {
    origin: null,
    maxAgeHours: DEFAULT_MAX_AGE_HOURS,
    expectRef: null,
    expectCommit: null,
    reportOnly: false,
  };
  const args = [...argv];
  const value = (flag) => {
    const next = args.shift();
    if (next === undefined || next.startsWith('--')) throw new UsageError(`${flag} needs a value`);
    return next;
  };
  while (args.length > 0) {
    const flag = args.shift();
    switch (flag) {
      case '--origin':
        options.origin = normalizeOrigin(value(flag));
        break;
      case '--max-age-hours': {
        const hours = Number(value(flag));
        if (!Number.isFinite(hours) || hours <= 0 || hours > 24 * 366) {
          throw new UsageError('--max-age-hours must be a positive number of hours');
        }
        options.maxAgeHours = hours;
        break;
      }
      case '--expect-ref': {
        const ref = value(flag);
        if (!REF.test(ref)) throw new UsageError('--expect-ref must be a branch name');
        options.expectRef = ref;
        break;
      }
      case '--expect-commit': {
        const commit = value(flag);
        if (!COMMIT.test(commit)) throw new UsageError('--expect-commit must be a full commit hash');
        options.expectCommit = commit;
        break;
      }
      case '--report-only':
        options.reportOnly = true;
        break;
      default:
        throw new UsageError(`unknown argument: ${flag}`);
    }
  }
  if (!options.origin) throw new UsageError('--origin is required');
  return options;
}

/**
 * Only an https origin, or plain http on this machine (to look at the local
 * server during a drill). No path, query or credentials: the two addresses the
 * check reads are fixed.
 */
export function normalizeOrigin(raw) {
  let url;
  try {
    url = new URL(raw);
  } catch {
    throw new UsageError('--origin must be a URL such as https://example.org');
  }
  const local = LOOPBACK.has(url.hostname);
  if (url.protocol !== 'https:' && !(url.protocol === 'http:' && local)) {
    throw new UsageError('--origin must use https (http is accepted for this machine only)');
  }
  if (url.username || url.password || url.search || url.hash || (url.pathname !== '/' && url.pathname !== '')) {
    throw new UsageError('--origin must be an origin only: no path, query or credentials');
  }
  return url.origin;
}

/**
 * Validates the text of /build.json. Every field is checked against a strict
 * shape, so the values can be printed and compared without further escaping.
 * Returns { ok: true, info } or { ok: false, reason }.
 */
export function parseBuildInfo(text) {
  let data;
  try {
    data = JSON.parse(text);
  } catch {
    return { ok: false, reason: 'not JSON' };
  }
  if (data === null || typeof data !== 'object' || Array.isArray(data)) {
    return { ok: false, reason: 'not a JSON object' };
  }
  if (data.schema !== 1) return { ok: false, reason: 'unknown schema' };
  if (typeof data.commit !== 'string' || !COMMIT.test(data.commit)) {
    return { ok: false, reason: 'commit is not a full hash' };
  }
  if (data.ref !== null && (typeof data.ref !== 'string' || !REF.test(data.ref))) {
    return { ok: false, reason: 'ref is not a branch name' };
  }
  if (typeof data.dirty !== 'boolean') return { ok: false, reason: 'dirty is not a boolean' };
  if (typeof data.builtAt !== 'string' || !BUILT_AT.test(data.builtAt)) {
    return { ok: false, reason: 'builtAt is not a UTC timestamp' };
  }
  const builtAtMs = Date.parse(data.builtAt);
  if (Number.isNaN(builtAtMs)) return { ok: false, reason: 'builtAt is not a real date' };
  return {
    ok: true,
    info: { commit: data.commit, ref: data.ref, dirty: data.dirty, builtAt: data.builtAt, builtAtMs },
  };
}

/**
 * The verdict for a build record that parsed. Pure. The first problem found
 * names the verdict; all of them are listed in `problems`.
 */
export function judgeBuild(info, { now, maxAgeHours, expectRef = null, expectCommit = null }) {
  const ageMs = now.getTime() - info.builtAtMs;
  const ageHours = Math.round((ageMs / 3_600_000) * 10) / 10;
  const problems = [];
  if (ageMs < -FUTURE_SLACK_MS) {
    problems.push({ verdict: 'clock', detail: 'the build time is in the future' });
  } else if (ageMs > maxAgeHours * 3_600_000) {
    problems.push({
      verdict: 'stale',
      detail: `the published build is ${ageHours} hours old (limit ${maxAgeHours})`,
    });
  }
  if (expectRef !== null && info.ref !== expectRef) {
    problems.push({
      verdict: 'wrong-ref',
      detail: `the build came from ${info.ref ?? 'an unnamed checkout'}, not ${expectRef}`,
    });
  }
  if (expectCommit !== null && info.commit !== expectCommit) {
    problems.push({
      verdict: 'wrong-commit',
      detail: `the build is ${info.commit.slice(0, 7)}, not ${expectCommit.slice(0, 7)}`,
    });
  }
  if (info.dirty) {
    problems.push({ verdict: 'dirty', detail: 'the build included uncommitted changes' });
  }
  return { ageHours, problems };
}

/** Reads a response body but gives up past `limit` bytes. */
async function readLimited(response, limit) {
  if (!response.body) return '';
  const reader = response.body.getReader();
  const decoder = new TextDecoder('utf-8', { fatal: false });
  let size = 0;
  let text = '';
  for (;;) {
    const { done, value } = await reader.read();
    if (done) return text + decoder.decode();
    size += value.byteLength;
    if (size > limit) {
      await reader.cancel().catch(() => {});
      return null;
    }
    text += decoder.decode(value, { stream: true });
  }
}

/**
 * One address, a few attempts. A status below 500 is an answer and is not
 * retried; a network error, a timeout or a 5xx is. Redirects are not followed:
 * a published file that redirects is reported as such, never chased to
 * another host.
 */
export async function fetchPublished(url, {
  fetchImpl = globalThis.fetch,
  attempts = 3,
  timeoutMs = 10_000,
  backoffMs = [5_000, 15_000],
  sleep = (ms) => new Promise((done) => setTimeout(done, ms)),
  readBody = false,
} = {}) {
  let last = { status: null, error: 'not attempted', body: null, attempts: 0 };
  for (let attempt = 1; attempt <= attempts; attempt += 1) {
    try {
      const response = await fetchImpl(url, {
        method: 'GET',
        redirect: 'manual',
        headers: { 'user-agent': USER_AGENT, accept: readBody ? 'application/json' : 'text/html' },
        signal: AbortSignal.timeout(timeoutMs),
      });
      let body = null;
      let error = null;
      if (response.status === 200 && readBody) {
        body = await readLimited(response, MAX_BODY_BYTES);
        if (body === null) error = 'the response is larger than expected';
      } else {
        await response.body?.cancel?.().catch(() => {});
      }
      last = { status: response.status, error, body, attempts: attempt };
      if (response.status < 500) return last;
    } catch (error) {
      const name = error?.name === 'TimeoutError' ? 'timed out' : 'network error';
      last = { status: null, error: name, body: null, attempts: attempt };
    }
    if (attempt < attempts) await sleep(backoffMs[Math.min(attempt - 1, backoffMs.length - 1)]);
  }
  return last;
}

/**
 * The whole check. Returns the record that is printed; `ok` decides the exit
 * code. Verdicts, most serious first:
 *   down          the front page did not answer 200
 *   missing       the site is up but /build.json is not there
 *   invalid       /build.json is there but is not a build record
 *   clock, stale, wrong-ref, wrong-commit, dirty   see judgeBuild
 *   fresh         healthy
 */
export async function checkPublishedBuild(options, { now = new Date(), fetchOptions = {} } = {}) {
  const record = {
    ok: false,
    verdict: 'down',
    detail: '',
    origin: options.origin,
    checkedAt: `${now.toISOString().slice(0, 19)}Z`,
    maxAgeHours: options.maxAgeHours,
    home: null,
    build: null,
  };

  const home = await fetchPublished(`${options.origin}/`, fetchOptions);
  record.home = { status: home.status, error: home.error, attempts: home.attempts };
  if (home.status !== 200) {
    record.detail = home.status === null
      ? `the front page did not answer (${home.error})`
      : `the front page answered ${home.status}`;
    return record;
  }

  const file = await fetchPublished(`${options.origin}${BUILD_INFO_PATH}`, {
    ...fetchOptions,
    readBody: true,
  });
  record.build = { status: file.status, error: file.error, attempts: file.attempts };
  if (file.status !== 200 || file.body === null) {
    record.verdict = 'missing';
    record.detail = file.status === null
      ? `${BUILD_INFO_PATH} did not answer (${file.error})`
      : file.status === 200
        ? `${BUILD_INFO_PATH}: ${file.error}`
        : `${BUILD_INFO_PATH} answered ${file.status}`;
    return record;
  }

  const parsed = parseBuildInfo(file.body);
  if (!parsed.ok) {
    record.verdict = 'invalid';
    record.detail = `${BUILD_INFO_PATH} is not a build record: ${parsed.reason}`;
    return record;
  }

  const { info } = parsed;
  const { ageHours, problems } = judgeBuild(info, {
    now,
    maxAgeHours: options.maxAgeHours,
    expectRef: options.expectRef,
    expectCommit: options.expectCommit,
  });
  record.build = {
    ...record.build,
    commit: info.commit,
    ref: info.ref,
    dirty: info.dirty,
    builtAt: info.builtAt,
    ageHours,
  };
  if (problems.length > 0) {
    record.verdict = problems[0].verdict;
    record.detail = problems.map((problem) => problem.detail).join('; ');
    return record;
  }
  record.ok = true;
  record.verdict = 'fresh';
  record.detail = `the published build is ${ageHours} hours old (limit ${options.maxAgeHours})`;
  return record;
}

/** A small Markdown table for the GitHub job summary. Validated values only. */
export function formatSummary(record) {
  const build = record.build ?? {};
  const rows = [
    ['Verdict', `**${record.verdict}**${record.ok ? '' : ' (not healthy)'}`],
    ['Detail', record.detail],
    ['Checked at', record.checkedAt],
    ['Front page', record.home?.status ?? record.home?.error ?? 'not checked'],
    ['Build commit', build.commit ? `\`${build.commit.slice(0, 7)}\`` : 'unknown'],
    ['Built from', build.ref ?? 'unknown'],
    ['Built at', build.builtAt ?? 'unknown'],
    ['Age', build.ageHours === undefined ? 'unknown' : `${build.ageHours} h (limit ${record.maxAgeHours} h)`],
  ];
  return [
    '### Published build',
    '',
    '| | |',
    '| --- | --- |',
    ...rows.map(([name, cell]) => `| ${name} | ${cell} |`),
    '',
  ].join('\n');
}

async function main(argv, env) {
  let options;
  try {
    options = parseArgs(argv);
  } catch (error) {
    if (!(error instanceof UsageError)) throw error;
    console.error(`check-published-build: ${error.message}`);
    console.error('usage: check-published-build.mjs --origin <https-origin> [--max-age-hours N] [--expect-ref BRANCH] [--expect-commit HASH] [--report-only]');
    return 2;
  }
  const record = await checkPublishedBuild(options);
  console.log(JSON.stringify(record));
  console.error(`check-published-build: ${record.verdict}: ${record.detail}`);
  if (env.GITHUB_STEP_SUMMARY) {
    try {
      appendFileSync(env.GITHUB_STEP_SUMMARY, `${formatSummary(record)}\n`);
    } catch {
      // The summary is a convenience; the verdict above is the result.
    }
  }
  if (options.reportOnly) return 0;
  return record.ok ? 0 : 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exitCode = await main(process.argv.slice(2), process.env);
}
