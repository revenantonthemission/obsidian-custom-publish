// Run with: node --test ops/watch/check-published-build.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  UsageError,
  checkPublishedBuild,
  fetchPublished,
  formatSummary,
  judgeBuild,
  normalizeOrigin,
  parseArgs,
  parseBuildInfo,
} from './check-published-build.mjs';

const COMMIT = '0123456789abcdef0123456789abcdef01234567';
const OTHER = 'fedcba9876543210fedcba9876543210fedcba98';
const NOW = new Date('2026-12-26T12:00:00Z');
const ORIGIN = 'https://example.org';

function buildJson(overrides = {}) {
  return JSON.stringify({
    schema: 1,
    commit: COMMIT,
    ref: 'main',
    dirty: false,
    builtAt: '2026-12-26T00:40:00Z',
    ...overrides,
  });
}

/** A fetch stand-in: a map from path to a Response, a status, or an Error. */
function fakeFetch(routes, calls = []) {
  return async (url, init) => {
    calls.push({ url, init });
    const answer = routes[new URL(url).pathname];
    const value = typeof answer === 'function' ? answer(calls.length) : answer;
    if (value instanceof Error) throw value;
    if (value instanceof Response) return value;
    if (typeof value === 'number') return new Response('', { status: value });
    return new Response(value ?? 'not found', { status: value === undefined ? 404 : 200 });
  };
}

const quick = { backoffMs: [0], sleep: async () => {} };
const options = (extra = {}) => ({
  origin: ORIGIN,
  maxAgeHours: 26,
  expectRef: null,
  expectCommit: null,
  reportOnly: false,
  ...extra,
});

test('parseArgs reads every flag and requires an origin', () => {
  assert.deepEqual(
    parseArgs([
      '--origin', 'https://example.org/',
      '--max-age-hours', '30',
      '--expect-ref', 'main',
      '--expect-commit', COMMIT,
      '--report-only',
    ]),
    { origin: ORIGIN, maxAgeHours: 30, expectRef: 'main', expectCommit: COMMIT, reportOnly: true }
  );
  assert.equal(parseArgs(['--origin', ORIGIN]).maxAgeHours, 26);
  assert.throws(() => parseArgs([]), UsageError);
  assert.throws(() => parseArgs(['--origin']), UsageError);
  assert.throws(() => parseArgs(['--origin', ORIGIN, '--max-age-hours', '0']), UsageError);
  assert.throws(() => parseArgs(['--origin', ORIGIN, '--expect-commit', '0123456']), UsageError);
  assert.throws(() => parseArgs(['--origin', ORIGIN, '--expect-ref', 'a b']), UsageError);
  assert.throws(() => parseArgs(['--origin', ORIGIN, '--verbose']), UsageError);
});

test('normalizeOrigin accepts https and local http only, and nothing but an origin', () => {
  assert.equal(normalizeOrigin('https://example.org'), 'https://example.org');
  assert.equal(normalizeOrigin('http://127.0.0.1:8080'), 'http://127.0.0.1:8080');
  assert.equal(normalizeOrigin('http://localhost:8080/'), 'http://localhost:8080');
  for (const bad of [
    'http://example.org',
    'ftp://example.org',
    'example.org',
    'https://user:pw@example.org',
    'https://example.org/path',
    'https://example.org/?q=1',
    'https://example.org/#x',
  ]) {
    assert.throws(() => normalizeOrigin(bad), UsageError, bad);
  }
});

test('parseBuildInfo accepts the record the publish step writes', () => {
  const parsed = parseBuildInfo(buildJson());
  assert.equal(parsed.ok, true);
  assert.deepEqual(parsed.info, {
    commit: COMMIT,
    ref: 'main',
    dirty: false,
    builtAt: '2026-12-26T00:40:00Z',
    builtAtMs: Date.parse('2026-12-26T00:40:00Z'),
  });
  assert.equal(parseBuildInfo(buildJson({ ref: null })).ok, true);
});

test('parseBuildInfo rejects anything that is not exactly a build record', () => {
  const cases = [
    ['<!doctype html><title>Just a moment</title>', 'not JSON'],
    ['[]', 'not a JSON object'],
    ['null', 'not a JSON object'],
    [buildJson({ schema: 2 }), 'unknown schema'],
    [buildJson({ commit: '0123456' }), 'commit is not a full hash'],
    [buildJson({ commit: `${COMMIT}\n| injected |` }), 'commit is not a full hash'],
    [buildJson({ ref: '<script>' }), 'ref is not a branch name'],
    [buildJson({ dirty: 'no' }), 'dirty is not a boolean'],
    [buildJson({ builtAt: '2026-12-26 00:40' }), 'builtAt is not a UTC timestamp'],
    [buildJson({ builtAt: '2026-13-41T00:40:00Z' }), 'builtAt is not a real date'],
  ];
  for (const [text, reason] of cases) {
    assert.deepEqual(parseBuildInfo(text), { ok: false, reason }, text.slice(0, 40));
  }
});

test('judgeBuild: fresh inside the limit, stale past it', () => {
  const { info } = parseBuildInfo(buildJson());
  assert.deepEqual(judgeBuild(info, { now: NOW, maxAgeHours: 26 }), { ageHours: 11.3, problems: [] });

  const later = new Date('2026-12-27T02:41:00Z');
  const stale = judgeBuild(info, { now: later, maxAgeHours: 26 });
  assert.equal(stale.ageHours, 26);
  assert.deepEqual(stale.problems.map((problem) => problem.verdict), ['stale']);

  const edge = new Date('2026-12-27T02:40:00Z');
  assert.deepEqual(judgeBuild(info, { now: edge, maxAgeHours: 26 }).problems, []);
});

test('judgeBuild: a build time in the future is a clock problem, small skew is not', () => {
  const { info } = parseBuildInfo(buildJson());
  const before = (minutes) => new Date(info.builtAtMs - minutes * 60_000);
  assert.deepEqual(judgeBuild(info, { now: before(4), maxAgeHours: 26 }).problems, []);
  assert.deepEqual(
    judgeBuild(info, { now: before(6), maxAgeHours: 26 }).problems.map((problem) => problem.verdict),
    ['clock']
  );
});

test('judgeBuild: branch, commit and dirty expectations', () => {
  const { info } = parseBuildInfo(buildJson({ ref: 'develop', dirty: true }));
  const result = judgeBuild(info, {
    now: NOW,
    maxAgeHours: 26,
    expectRef: 'main',
    expectCommit: OTHER,
  });
  assert.deepEqual(result.problems.map((problem) => problem.verdict), ['wrong-ref', 'wrong-commit', 'dirty']);
  assert.match(result.problems[0].detail, /came from develop, not main/);
  assert.match(result.problems[1].detail, /is 0123456, not fedcba9/);

  const unnamed = parseBuildInfo(buildJson({ ref: null })).info;
  assert.match(
    judgeBuild(unnamed, { now: NOW, maxAgeHours: 26, expectRef: 'main' }).problems[0].detail,
    /an unnamed checkout/
  );
});

test('fetchPublished retries network errors and 5xx, not other answers', async () => {
  const calls = [];
  const flaky = fakeFetch(
    { '/': (count) => (count < 3 ? new Error('connect ECONNRESET') : 200) },
    calls
  );
  const recovered = await fetchPublished(`${ORIGIN}/`, { ...quick, fetchImpl: flaky });
  assert.deepEqual(recovered, { status: 200, error: null, body: null, attempts: 3 });
  assert.equal(calls[0].init.redirect, 'manual');
  assert.equal(calls[0].init.headers['user-agent'], 'published-build-watch/1');

  const down = await fetchPublished(`${ORIGIN}/`, { ...quick, fetchImpl: fakeFetch({ '/': 530 }) });
  assert.deepEqual(down, { status: 530, error: null, body: null, attempts: 3 });

  const gone = await fetchPublished(`${ORIGIN}/`, { ...quick, fetchImpl: fakeFetch({ '/': 404 }) });
  assert.equal(gone.attempts, 1);

  const moved = await fetchPublished(`${ORIGIN}/`, { ...quick, fetchImpl: fakeFetch({ '/': 301 }) });
  assert.deepEqual([moved.status, moved.attempts], [301, 1]);

  const timeout = Object.assign(new Error('timed out'), { name: 'TimeoutError' });
  const silent = await fetchPublished(`${ORIGIN}/`, { ...quick, fetchImpl: fakeFetch({ '/': timeout }) });
  assert.deepEqual(silent, { status: null, error: 'timed out', body: null, attempts: 3 });
});

test('fetchPublished refuses a body larger than a build record', async () => {
  const big = await fetchPublished(`${ORIGIN}/build.json`, {
    ...quick,
    readBody: true,
    fetchImpl: fakeFetch({ '/build.json': 'x'.repeat(5000) }),
  });
  assert.equal(big.status, 200);
  assert.equal(big.body, null);
  assert.equal(big.error, 'the response is larger than expected');
});

test('checkPublishedBuild: healthy site with a fresh build', async () => {
  const record = await checkPublishedBuild(options(), {
    now: NOW,
    fetchOptions: { ...quick, fetchImpl: fakeFetch({ '/': '<html>', '/build.json': buildJson() }) },
  });
  assert.equal(record.ok, true);
  assert.equal(record.verdict, 'fresh');
  assert.equal(record.checkedAt, '2026-12-26T12:00:00Z');
  assert.deepEqual(record.home, { status: 200, error: null, attempts: 1 });
  assert.deepEqual(record.build, {
    status: 200,
    error: null,
    attempts: 1,
    commit: COMMIT,
    ref: 'main',
    dirty: false,
    builtAt: '2026-12-26T00:40:00Z',
    ageHours: 11.3,
  });
});

test('checkPublishedBuild: each unhealthy verdict', async () => {
  const run = (routes, extra = {}, now = NOW) =>
    checkPublishedBuild(options(extra), { now, fetchOptions: { ...quick, fetchImpl: fakeFetch(routes) } });

  const down = await run({ '/': 530, '/build.json': buildJson() });
  assert.deepEqual([down.ok, down.verdict, down.build], [false, 'down', null]);
  assert.equal(down.detail, 'the front page answered 530');

  const unreachable = await run({ '/': new Error('getaddrinfo ENOTFOUND') });
  assert.equal(unreachable.verdict, 'down');
  assert.equal(unreachable.detail, 'the front page did not answer (network error)');

  const missing = await run({ '/': '<html>' });
  assert.deepEqual([missing.ok, missing.verdict], [false, 'missing']);
  assert.equal(missing.detail, '/build.json answered 404');

  const invalid = await run({ '/': '<html>', '/build.json': '<html>challenge</html>' });
  assert.deepEqual([invalid.ok, invalid.verdict], [false, 'invalid']);
  assert.equal(invalid.detail, '/build.json is not a build record: not JSON');

  const stale = await run({ '/': '<html>', '/build.json': buildJson({ builtAt: '2026-12-24T00:40:00Z' }) });
  assert.deepEqual([stale.ok, stale.verdict, stale.build.ageHours], [false, 'stale', 59.3]);

  const wrongRef = await run(
    { '/': '<html>', '/build.json': buildJson({ ref: 'develop' }) },
    { expectRef: 'main' }
  );
  assert.deepEqual([wrongRef.ok, wrongRef.verdict], [false, 'wrong-ref']);
});

test('the record never carries text from the response beyond validated fields', async () => {
  const hostile = '{"schema":1,"commit":"<img src=x onerror=alert(1)>","ref":"main","dirty":false,"builtAt":"2026-12-26T00:40:00Z"}';
  const record = await checkPublishedBuild(options(), {
    now: NOW,
    fetchOptions: { ...quick, fetchImpl: fakeFetch({ '/': '<html>', '/build.json': hostile }) },
  });
  assert.equal(record.verdict, 'invalid');
  assert.doesNotMatch(JSON.stringify(record), /onerror/);
  assert.doesNotMatch(formatSummary(record), /onerror/);
});

test('formatSummary shows the verdict and the build in a table', async () => {
  const record = await checkPublishedBuild(options(), {
    now: NOW,
    fetchOptions: { ...quick, fetchImpl: fakeFetch({ '/': '<html>', '/build.json': buildJson() }) },
  });
  const summary = formatSummary(record);
  assert.match(summary, /\| Verdict \| \*\*fresh\*\* \|/);
  assert.match(summary, /\| Build commit \| `0123456` \|/);
  assert.match(summary, /\| Age \| 11\.3 h \(limit 26 h\) \|/);

  const downSummary = formatSummary({
    ok: false,
    verdict: 'down',
    detail: 'the front page answered 530',
    checkedAt: '2026-12-26T12:00:00Z',
    maxAgeHours: 26,
    home: { status: 530, error: null, attempts: 3 },
    build: null,
  });
  assert.match(downSummary, /\*\*down\*\* \(not healthy\)/);
  assert.match(downSummary, /\| Build commit \| unknown \|/);
});
