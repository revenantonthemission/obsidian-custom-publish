import { execFileSync } from 'node:child_process';
import { appendFileSync, mkdirSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const DEFAULT_LOCAL_ORIGIN = 'http://127.0.0.1:8080';
export const DEFAULT_PUBLIC_ORIGIN = 'https://rvnnt.dev';
export const DEFAULT_RETRIES = 5;
export const DEFAULT_RETRY_DELAY_MS = 1000;
export const REQUEST_TIMEOUT_MS = 5000;
export const POST_INDEX_PATH = '/writing/all';
// SLO S6 data source (slo-config.md §2). OBSIDIAN_BLOG_CHECKS_LOG overrides it.
export const DEFAULT_CHECKS_LOG = join(homedir(), 'Library/Logs/obsidian-blog/checks.jsonl');
// What the preprocessor says about its run: how many warnings of each kind it
// gave (preprocessor/src/warnings.rs). It lies in the content folder of this
// checkout, which both publish paths write (Jenkinsfile, Justfile).
export const DEFAULT_RUN_REPORT = fileURLToPath(
  new URL('../../content/run-report.json', import.meta.url)
);
// The report is a local file, but its words become label values in the log
// store, so only what looks like a kind name and a count gets through.
const WARNING_KIND = /^[a-z][a-z0-9-]{0,39}$/;
const MAX_WARNING_KINDS = 32;

export function parseArgs(argv = []) {
  const opts = {
    noPostCheck: false,
    localOrigin: DEFAULT_LOCAL_ORIGIN,
    publicOrigin: DEFAULT_PUBLIC_ORIGIN,
    retries: DEFAULT_RETRIES,
    retryDelayMs: DEFAULT_RETRY_DELAY_MS,
    checksLog: process.env.OBSIDIAN_BLOG_CHECKS_LOG || DEFAULT_CHECKS_LOG,
    runReport: DEFAULT_RUN_REPORT,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--no-post-check') opts.noPostCheck = true;
    else if (arg === '--local-origin') opts.localOrigin = argv[++i];
    else if (arg === '--public-origin') opts.publicOrigin = argv[++i];
    else if (arg === '--retries') opts.retries = Number(argv[++i]);
    else if (arg === '--retry-delay-ms') opts.retryDelayMs = Number(argv[++i]);
    else if (arg === '--checks-log') opts.checksLog = argv[++i];
    else if (arg === '--no-checks-log') opts.checksLog = null;
    else if (arg === '--run-report') opts.runReport = argv[++i];
    else if (arg === '--no-run-report') opts.runReport = null;
    else throw new Error(`알 수 없는 인자: ${arg}`);
  }
  return opts;
}

export function parseFirstPostLink(html) {
  const match = /href="(\/posts\/[^"#?]+)"/.exec(html ?? '');
  if (!match) return null;
  return match[1];
}

export async function discoverPostPath(fetchImpl, localOrigin) {
  for (const path of ['/', POST_INDEX_PATH]) {
    try {
      const response = await request(fetchImpl, `${localOrigin}${path}`);
      const postPath = parseFirstPostLink(await response.text());
      if (postPath) return postPath;
    } catch {}
  }
  return null;
}

export function mapFailureToTrigger(check) {
  if (check === 'H1' || check === 'H2') return { trigger: 'T1', severity: 'P1' };
  return { trigger: 'T2', severity: 'P2' };
}

/** @typedef {{ status: number, headers: { get(name: string): string | null }, text(): Promise<string> }} FetchResponse */
/** @typedef {(url: string | URL, init?: object) => Promise<FetchResponse>} FetchLike */
/** @typedef {{ retries?: number, retryDelayMs?: number, sleepImpl?: (ms: number) => Promise<void> }} RetryOptions */

/** @param {FetchLike} fetchImpl */
async function request(fetchImpl, url, options = {}) {
  return fetchImpl(url, {
    ...options,
    signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
  });
}

/** @returns {FetchLike} */
function defaultFetch() {
  return (url, init) => globalThis.fetch(url, init);
}

async function sleep(ms) {
  await new Promise((resolve) => setTimeout(resolve, ms));
}

export async function checkStatus(
  fetchImpl,
  url,
  expected,
  { retries = 0, retryDelayMs = 0, sleepImpl = sleep } = {}
) {
  let lastStatus = null;
  for (let attempt = 0; attempt <= retries; attempt += 1) {
    try {
      const response = await request(fetchImpl, url);
      lastStatus = response.status;
      if (response.status === expected)
        return { ok: true, status: response.status, attempts: attempt + 1 };
    } catch {
      lastStatus = null;
    }
    if (attempt < retries) await sleepImpl(retryDelayMs);
  }
  return { ok: false, status: lastStatus, attempts: retries + 1 };
}

/** @param {FetchLike} fetchImpl @param {string} origin @param {RetryOptions} options */
export async function checkLegacyRedirect(
  fetchImpl,
  origin,
  { retries = 0, retryDelayMs = 0, sleepImpl = sleep } = {}
) {
  let last = { ok: false, status: null, attempts: retries + 1, location: null };
  for (let attempt = 0; attempt <= retries; attempt += 1) {
    try {
      const response = await request(fetchImpl, `${origin}/tags`, { redirect: 'manual' });
      const location = response.headers?.get?.('location') ?? null;
      const cacheControl = response.headers?.get?.('cache-control') ?? '';
      if (response.status !== 301 || !location || !/no-cache/i.test(cacheControl)) {
        last = { ok: false, status: response.status, attempts: attempt + 1, location };
      } else {
        const target = await checkStatus(fetchImpl, new URL(location, origin).toString(), 200);
        last = { ok: target.ok, status: response.status, attempts: attempt + 1, location };
        if (target.ok) return last;
      }
    } catch {
      last = { ok: false, status: null, attempts: attempt + 1, location: null };
    }
    if (attempt < retries) await sleepImpl(retryDelayMs);
  }
  return last;
}

export async function runChecks({
  fetchImpl = defaultFetch(),
  localOrigin = DEFAULT_LOCAL_ORIGIN,
  publicOrigin = DEFAULT_PUBLIC_ORIGIN,
  retries = DEFAULT_RETRIES,
  retryDelayMs = DEFAULT_RETRY_DELAY_MS,
  sleepImpl = sleep,
} = {}) {
  const results = [];
  const origins = [
    { name: 'local', base: localOrigin },
    { name: 'public', base: publicOrigin },
  ];

  const postPath = await discoverPostPath(fetchImpl, localOrigin);
  const retry = { retries, retryDelayMs, sleepImpl };

  for (const origin of origins) {
    // A failure here reverts the latest merge, so a brief network blip must
    // not count as one. An origin whose front page stays down has used its
    // retries: the later checks then try once, which keeps the run short.
    const h1 = await checkStatus(fetchImpl, `${origin.base}/`, 200, retry);
    const rest = h1.ok ? retry : { ...retry, retries: 0 };
    results.push({ check: 'H1', origin: origin.name, ...h1 });

    if (postPath) {
      const h2 = await checkStatus(fetchImpl, `${origin.base}${postPath}`, 200, rest);
      results.push({ check: 'H2', origin: origin.name, path: postPath, ...h2 });
    } else {
      results.push({
        check: 'H2',
        origin: origin.name,
        path: null,
        ok: false,
        status: null,
        attempts: 0,
      });
    }

    const h3 = await checkLegacyRedirect(fetchImpl, origin.base, rest);
    results.push({ check: 'H3', origin: origin.name, ...h3 });
  }

  return results;
}

export function formatResults(results) {
  return results
    .map((r) => {
      const detail = r.path ? ` ${r.path}` : r.location ? ` -> ${r.location}` : '';
      return `${r.ok ? 'PASS' : 'FAIL'} ${r.check} ${r.origin}${detail} status=${r.status ?? 'none'} attempts=${r.attempts}`;
    })
    .join('\n');
}

/**
 * One JSONL record per check result. `timestamp`, `target`, `status` and
 * `note` are the fields slo-config.md §2 names; the rest keep the detail
 * that formatResults prints so a failure can be traced from the log alone.
 */
export function toCheckRecords(results, timestamp = new Date().toISOString()) {
  return results.map((r) => ({
    timestamp,
    target: `${r.check}:${r.origin}`,
    check: r.check,
    origin: r.origin,
    status: r.ok ? 'pass' : 'fail',
    httpStatus: r.status ?? null,
    attempts: r.attempts,
    ...(r.path !== undefined ? { path: r.path } : {}),
    ...(r.location ? { location: r.location } : {}),
    note: r.ok
      ? ''
      : r.check === 'H2' && !r.path
        ? '글 링크를 찾지 못함'
        : 'post-deploy-check 실패',
  }));
}

/**
 * The run report as this script takes it: the count of each kind of warning,
 * sorted by kind, or the one word that says why there is none.
 *
 * @typedef {{ ok: true, warnings: ReadonlyArray<readonly [string, number]> }
 *   | { ok: false, reason: 'missing' | 'unreadable' | 'not-json' | 'shape' }} RunReport
 */

/**
 * Read the preprocessor's run report. Never throws: a report that cannot be
 * read is an answer too, and the deploy that just passed must not fail here.
 * The reason is one fixed word, so no path of this machine reaches the log.
 *
 * @param {string} path
 * @param {{ readImpl?: (path: string, encoding: 'utf8') => string }} [options]
 * @returns {RunReport}
 */
export function readRunReport(path, { readImpl = readFileSync } = {}) {
  let text;
  try {
    text = readImpl(path, 'utf8');
  } catch (error) {
    return { ok: false, reason: error?.code === 'ENOENT' ? 'missing' : 'unreadable' };
  }
  let report;
  try {
    report = JSON.parse(text);
  } catch {
    return { ok: false, reason: 'not-json' };
  }
  const warnings = report?.warnings;
  if (
    report?.schema !== 1 ||
    warnings === null ||
    typeof warnings !== 'object' ||
    Array.isArray(warnings)
  ) {
    return { ok: false, reason: 'shape' };
  }
  const entries = Object.entries(warnings);
  const wellFormed =
    entries.length > 0 &&
    entries.length <= MAX_WARNING_KINDS &&
    entries.every(
      ([kind, count]) => WARNING_KIND.test(kind) && Number.isSafeInteger(count) && count >= 0
    );
  if (!wellFormed) return { ok: false, reason: 'shape' };
  return { ok: true, warnings: entries.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)) };
}

/**
 * One JSONL record per kind of build warning, in the shape of the check
 * records: `check` is the kind, `origin` is `build`, `status` is `pass` for
 * none and `warn` otherwise, `count` is the number of warning lines. A report
 * that could not be read gives one `fail` record, so that silence about
 * warnings is never taken for "no warnings". Records hold counts and fixed
 * words only (docs/ops/monitoring.md).
 *
 * @param {RunReport} report
 * @param {string} [timestamp]
 */
export function toBuildRecords(report, timestamp = new Date().toISOString()) {
  if (!report.ok) {
    return [
      {
        timestamp,
        target: 'run-report:build',
        check: 'run-report',
        origin: 'build',
        status: 'fail',
        count: null,
        note: `빌드 보고서를 읽지 못함 (${report.reason})`,
      },
    ];
  }
  return report.warnings.map(([kind, count]) => ({
    timestamp,
    target: `${kind}:build`,
    check: kind,
    origin: 'build',
    status: count === 0 ? 'pass' : 'warn',
    count,
    note: count === 0 ? '' : `빌드 경고 ${count}건`,
  }));
}

/**
 * Every record of one run: the checks of the site, then the warnings of the
 * build that was published, all under one timestamp, so one publish stays
 * one run in the log (slo-report.mjs groups by it). `runReport` is the path
 * of the run report, or null to leave the build out.
 *
 * @param {object[]} results
 * @param {{ runReport?: string | null, timestamp?: string, readImpl?: (path: string, encoding: 'utf8') => string }} [options]
 */
export function runRecords(
  results,
  { runReport = null, timestamp = new Date().toISOString(), readImpl } = {}
) {
  const build = runReport ? toBuildRecords(readRunReport(runReport, { readImpl }), timestamp) : [];
  return { checks: toCheckRecords(results, timestamp), build };
}

/** One line for the log of the run: the kinds that had warnings. */
export function formatBuildRecords(records) {
  const unread = records.find((r) => r.status === 'fail');
  if (unread) return `빌드 경고: ${unread.note}`;
  const warned = records.filter((r) => r.status === 'warn');
  if (warned.length === 0) return '빌드 경고: 없음';
  return `빌드 경고: ${warned.map((r) => `${r.check}=${r.count}`).join(' ')}`;
}

export function appendCheckRecords(
  path,
  records,
  { appendImpl = appendFileSync, mkdirImpl = mkdirSync } = {}
) {
  if (!path || records.length === 0) return false;
  mkdirImpl(dirname(path), { recursive: true });
  appendImpl(path, records.map((record) => `${JSON.stringify(record)}\n`).join(''));
  return true;
}

function run(command, args) {
  return execFileSync(command, args, {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  }).trim();
}

export function latestMergeCommit() {
  try {
    return run('git', ['log', '-1', '--merges', '--format=%H']) || null;
  } catch {
    return null;
  }
}

export function autoRecover({ runImpl = run, mergeCommit = '' } = {}) {
  const sha = mergeCommit || latestMergeCommit();
  if (!sha) return { attempted: false, reason: '되돌릴 병합 커밋을 찾지 못함' };
  runImpl('git', ['revert', '-m', '1', '--no-edit', sha]);
  runImpl('just', ['deploy-no-check']);
  return { attempted: true, reverted: sha };
}

export async function main(argv = []) {
  const opts = parseArgs(argv);
  if (opts.noPostCheck) {
    console.log('post-deploy-check: --no-post-check, 검사와 자동 복구를 건너뜁니다.');
    return 0;
  }

  const results = await runChecks(opts);
  console.log(formatResults(results));
  // A log write failure must not turn a healthy deploy into a revert. The
  // warnings of the build ride along in the same record; they are written
  // down and never decide the outcome below.
  try {
    const { checks, build } = runRecords(results, { runReport: opts.runReport });
    if (build.length > 0) console.log(formatBuildRecords(build));
    if (appendCheckRecords(opts.checksLog, [...checks, ...build])) {
      console.log(`체크 기록: ${opts.checksLog}`);
    }
  } catch (error) {
    console.log(`체크 기록 실패(검사 결과에는 영향 없음): ${error.message}`);
  }
  const failed = results.filter((r) => !r.ok);
  if (failed.length === 0) return 0;

  for (const item of failed) {
    const { trigger, severity } = mapFailureToTrigger(item.check);
    console.log(`FAIL ${item.check}/${item.origin}: trigger=${trigger} severity=${severity}`);
  }

  try {
    console.log(`자동 복구: ${JSON.stringify(autoRecover())}`);
  } catch (error) {
    console.log(`자동 복구 실패: ${error.message}`);
  }
  return 1;
}

const invokedPath = process.argv[1] ? new URL(`file://${process.argv[1]}`).href : '';
if (invokedPath && import.meta.url === invokedPath) {
  process.exitCode = await main(process.argv.slice(2));
}
