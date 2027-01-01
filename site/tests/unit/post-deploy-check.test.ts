import { describe, expect, it, vi } from 'vitest';
import {
  appendCheckRecords,
  autoRecover,
  checkLegacyRedirect,
  checkStatus,
  formatBuildRecords,
  formatResults,
  mapFailureToTrigger,
  parseArgs,
  parseFirstPostLink,
  readRunReport,
  runChecks,
  runRecords,
  toBuildRecords,
  toCheckRecords,
} from '../../scripts/post-deploy-check.mjs';

type FetchResponse = {
  status: number;
  headers: { get(name: string): string | null };
  text(): Promise<string>;
};

const response = (
  status: number,
  headers: Record<string, string> = {},
  body = ''
): FetchResponse => ({
  status,
  headers: { get: (name: string) => headers[name.toLowerCase()] ?? null },
  text: async () => body,
});

describe('post-deploy-check', () => {
  it('parses the first post link from homepage HTML', () => {
    expect(parseFirstPostLink('<a href="/posts/alpha">A</a><a href="/posts/beta">B</a>')).toBe(
      '/posts/alpha'
    );
    expect(parseFirstPostLink('<p>no links</p>')).toBeNull();
  });

  it('maps H1/H2 to T1 and H3 to T2', () => {
    expect(mapFailureToTrigger('H1')).toEqual({ trigger: 'T1', severity: 'P1' });
    expect(mapFailureToTrigger('H2')).toEqual({ trigger: 'T1', severity: 'P1' });
    expect(mapFailureToTrigger('H3')).toEqual({ trigger: 'T2', severity: 'P2' });
  });

  it('checks a 200 status on the happy path', async () => {
    const fetchImpl = vi.fn().mockResolvedValue(response(200));
    const result = await checkStatus(fetchImpl, 'http://origin/', 200);
    expect(result).toEqual({ ok: true, status: 200, attempts: 1 });
  });

  it('retries a transient failure before succeeding', async () => {
    const fetchImpl = vi
      .fn()
      .mockResolvedValueOnce(response(503))
      .mockResolvedValueOnce(response(200));
    const sleepImpl = vi.fn().mockResolvedValue(undefined);
    const result = await checkStatus(fetchImpl, 'http://origin/', 200, {
      retries: 1,
      retryDelayMs: 1000,
      sleepImpl,
    });
    expect(result).toEqual({ ok: true, status: 200, attempts: 2 });
    expect(sleepImpl).toHaveBeenCalledWith(1000);
  });

  it('accepts a legacy redirect with 301, no-cache and a 200 target', async () => {
    const fetchImpl = vi.fn(async (url) => {
      if (String(url) === 'http://origin/tags') {
        return response(301, { location: '/writing/tags', 'cache-control': 'no-cache' });
      }
      return response(200);
    });
    const result = await checkLegacyRedirect(fetchImpl, 'http://origin', {
      retries: 0,
      retryDelayMs: 0,
    });
    expect(result.ok).toBe(true);
    expect(result.location).toBe('/writing/tags');
  });

  it('rejects a legacy redirect without Cache-Control: no-cache', async () => {
    const fetchImpl = vi.fn().mockResolvedValue(response(301, { location: '/writing/tags' }));
    const result = await checkLegacyRedirect(fetchImpl, 'http://origin', {
      retries: 0,
      retryDelayMs: 0,
    });
    expect(result.ok).toBe(false);
  });

  it('runs H1, H2 and H3 against both origins', async () => {
    const fetchImpl = vi.fn(async (url) => {
      const target = String(url);
      if (target === 'http://local/tags' || target === 'https://public/tags') {
        return response(301, { location: '/writing/tags', 'cache-control': 'no-cache' });
      }
      if (target.endsWith('/')) {
        return response(200, {}, '<a href="/posts/sample">Sample</a>');
      }
      return response(200);
    });
    const results = await runChecks({
      fetchImpl,
      localOrigin: 'http://local',
      publicOrigin: 'https://public',
      retries: 0,
      retryDelayMs: 0,
    });
    expect(results).toHaveLength(6);
    expect(results.every((r) => r.ok)).toBe(true);
    expect(results.filter((r) => r.origin === 'local')).toHaveLength(3);
    expect(results.filter((r) => r.origin === 'public')).toHaveLength(3);
  });

  /** Both origins healthy, except that `failing` decides which calls drop. */
  function siteWith(failing: (url: string, call: number) => boolean) {
    const calls = new Map<string, number>();
    const fetchImpl = vi.fn(async (url) => {
      const target = String(url);
      const call = (calls.get(target) ?? 0) + 1;
      calls.set(target, call);
      if (failing(target, call)) throw new Error('network down');
      if (target.endsWith('/tags') && !target.endsWith('/writing/tags')) {
        return response(301, { location: '/writing/tags', 'cache-control': 'no-cache' });
      }
      return response(200, {}, '<a href="/posts/sample">Sample</a>');
    });
    return { calls, fetchImpl };
  }

  it('rides out a brief outage on the front page and on a post', async () => {
    const { fetchImpl } = siteWith(
      (url, call) =>
        (url === 'https://public/' || url === 'https://public/posts/sample') && call <= 2
    );
    const results = await runChecks({
      fetchImpl,
      localOrigin: 'http://local',
      publicOrigin: 'https://public',
      retries: 2,
      retryDelayMs: 0,
    });
    expect(results.filter((r) => !r.ok)).toEqual([]);
    expect(
      results.filter((r) => r.origin === 'public' && r.check !== 'H3').map((r) => r.attempts)
    ).toEqual([3, 3]);
  });

  it('still fails a lasting outage without retrying every check in turn', async () => {
    const { calls, fetchImpl } = siteWith((url) => url.startsWith('https://public'));
    const results = await runChecks({
      fetchImpl,
      localOrigin: 'http://local',
      publicOrigin: 'https://public',
      retries: 2,
      retryDelayMs: 0,
    });
    expect(results.filter((r) => !r.ok).map((r) => `${r.check}:${r.origin}`)).toEqual([
      'H1:public',
      'H2:public',
      'H3:public',
    ]);
    expect(calls.get('https://public/')).toBe(3);
    expect(calls.get('https://public/posts/sample')).toBe(1);
    expect(calls.get('https://public/tags')).toBe(1);
  });

  it('finds a post on the writing index when the homepage has no post link', async () => {
    const fetchImpl = vi.fn(async (url) => {
      const target = String(url);
      if (target === 'http://local/' || target === 'https://public/') {
        return response(200, {}, '<a href="/writing">Writing</a>');
      }
      if (target === 'http://local/writing/all') {
        return response(200, {}, '<a href="/posts/sample">Sample</a>');
      }
      if (target.endsWith('/tags')) {
        return response(301, { location: '/writing/tags', 'cache-control': 'no-cache' });
      }
      return response(200);
    });
    const results = await runChecks({
      fetchImpl,
      localOrigin: 'http://local',
      publicOrigin: 'https://public',
      retries: 0,
      retryDelayMs: 0,
    });
    const h2 = results.filter((r) => r.check === 'H2');
    expect(h2).toHaveLength(2);
    expect(h2.every((r) => r.ok && r.path === '/posts/sample')).toBe(true);
  });

  it('redeploys with the no-recursion recipe after reverting', () => {
    const calls: Array<[string, string[]]> = [];
    const runImpl = vi.fn((command: string, args: string[]) => {
      calls.push([command, args]);
      return '';
    });
    autoRecover({ runImpl, mergeCommit: 'abc123' });
    expect(calls).toEqual([
      ['git', ['revert', '-m', '1', '--no-edit', 'abc123']],
      ['just', ['deploy-no-check']],
    ]);
  });

  it('formats results with status and retry count', () => {
    const text = formatResults([
      { check: 'H1', origin: 'local', ok: true, status: 200, attempts: 1 },
      {
        check: 'H3',
        origin: 'public',
        ok: false,
        status: 404,
        attempts: 5,
        location: '/writing/tags',
      },
    ]);
    expect(text).toContain('PASS H1 local status=200 attempts=1');
    expect(text).toContain('FAIL H3 public -> /writing/tags status=404 attempts=5');
  });

  it('parses the recursion-guard flag', () => {
    expect(parseArgs(['--no-post-check']).noPostCheck).toBe(true);
    expect(parseArgs([]).noPostCheck).toBe(false);
  });

  it('parses the checks-log path and the opt-out flag', () => {
    expect(parseArgs(['--checks-log', '/tmp/c.jsonl']).checksLog).toBe('/tmp/c.jsonl');
    expect(parseArgs(['--no-checks-log']).checksLog).toBeNull();
    expect(parseArgs([]).checksLog).toMatch(/obsidian-blog\/checks\.jsonl$/);
  });

  it('turns results into one record per check with the slo-config fields', () => {
    const records = toCheckRecords(
      [
        { check: 'H1', origin: 'public', ok: true, status: 200, attempts: 1 },
        { check: 'H2', origin: 'local', path: null, ok: false, status: null, attempts: 0 },
        {
          check: 'H3',
          origin: 'local',
          ok: false,
          status: 404,
          attempts: 5,
          location: '/writing/tags',
        },
      ],
      '2026-12-20T00:00:00.000Z'
    );
    expect(records).toHaveLength(3);
    expect(records[0]).toEqual({
      timestamp: '2026-12-20T00:00:00.000Z',
      target: 'H1:public',
      check: 'H1',
      origin: 'public',
      status: 'pass',
      httpStatus: 200,
      attempts: 1,
      note: '',
    });
    expect(records[1]).toMatchObject({ status: 'fail', path: null, note: '글 링크를 찾지 못함' });
    expect(records[2]).toMatchObject({
      status: 'fail',
      httpStatus: 404,
      location: '/writing/tags',
    });
    expect(new Set(records.map((r) => r.timestamp)).size).toBe(1);
  });

  it('appends JSONL lines after creating the log directory', () => {
    const appendImpl = vi.fn();
    const mkdirImpl = vi.fn();
    const written = appendCheckRecords(
      '/logs/obsidian-blog/checks.jsonl',
      [{ target: 'H1:local' }, { target: 'H1:public' }],
      { appendImpl, mkdirImpl }
    );
    expect(written).toBe(true);
    expect(mkdirImpl).toHaveBeenCalledWith('/logs/obsidian-blog', { recursive: true });
    expect(appendImpl).toHaveBeenCalledWith(
      '/logs/obsidian-blog/checks.jsonl',
      '{"target":"H1:local"}\n{"target":"H1:public"}\n'
    );
  });

  it('skips the write when logging is turned off or there is nothing to write', () => {
    const appendImpl = vi.fn();
    expect(appendCheckRecords(null, [{ target: 'H1:local' }], { appendImpl })).toBe(false);
    expect(appendCheckRecords('/x.jsonl', [], { appendImpl })).toBe(false);
    expect(appendImpl).not.toHaveBeenCalled();
  });
});

// The warnings of the build, carried into the publish record
// (docs/ops/monitoring.md, "발행의 경고").
describe('post-deploy-check: build warnings', () => {
  const reportText = (warnings: unknown, schema: unknown = 1) =>
    JSON.stringify({ schema, warnings });
  const reading = (text: string) => ({ readImpl: () => text });
  const TIME = '2026-12-27T15:31:40.000Z';

  it('reads the run report of this checkout unless told otherwise', () => {
    expect(parseArgs([]).runReport).toMatch(/[/\\]content[/\\]run-report\.json$/);
    expect(parseArgs([]).runReport).not.toMatch(/[/\\]site[/\\]/);
    expect(parseArgs(['--run-report', '/tmp/r.json']).runReport).toBe('/tmp/r.json');
    expect(parseArgs(['--no-run-report']).runReport).toBeNull();
  });

  it('reads the count of every kind, sorted by kind', () => {
    const report = readRunReport(
      '/any',
      reading(reportText({ 'plugin-syntax': 1, attachment: 0, 'hidden-rest': 2 }))
    );
    expect(report).toEqual({
      ok: true,
      warnings: [
        ['attachment', 0],
        ['hidden-rest', 2],
        ['plugin-syntax', 1],
      ],
    });
  });

  it('reads what the preprocessor writes', () => {
    // The exact text `run_report_json` gives for a run without warnings
    // (preprocessor/tests/run_report_test.rs holds the same text).
    const written = `{
  "schema": 1,
  "warnings": {
    "attachment": 0,
    "diagram": 0,
    "draft-link": 0,
    "embed": 0,
    "heading": 0,
    "hidden-rest": 0,
    "plugin-syntax": 0,
    "source": 0
  }
}`;
    const report = readRunReport('/any', reading(written));
    expect(report.ok).toBe(true);
    expect(report.ok && report.warnings.map(([kind]) => kind)).toEqual([
      'attachment',
      'diagram',
      'draft-link',
      'embed',
      'heading',
      'hidden-rest',
      'plugin-syntax',
      'source',
    ]);
  });

  it('says in one fixed word why a report could not be read', () => {
    const missing = () => {
      throw Object.assign(new Error('ENOENT: no such file, open /Users/someone/content'), {
        code: 'ENOENT',
      });
    };
    const denied = () => {
      throw Object.assign(new Error('EACCES: permission denied'), { code: 'EACCES' });
    };
    expect(readRunReport('/any', { readImpl: missing })).toEqual({ ok: false, reason: 'missing' });
    expect(readRunReport('/any', { readImpl: denied })).toEqual({
      ok: false,
      reason: 'unreadable',
    });
    expect(readRunReport('/any', reading('{ not json'))).toEqual({ ok: false, reason: 'not-json' });
  });

  it.each([
    ['another schema', reportText({ attachment: 0 }, 2)],
    ['no schema', JSON.stringify({ warnings: { attachment: 0 } })],
    ['no warnings', JSON.stringify({ schema: 1 })],
    ['warnings that are a list', reportText(['attachment'])],
    ['warnings that are null', reportText(null)],
    ['no kind at all', reportText({})],
    ['a count that is text', reportText({ attachment: '3' })],
    ['a count below zero', reportText({ attachment: -1 })],
    ['a count that is a fraction', reportText({ attachment: 1.5 })],
    ['a kind with a path in it', reportText({ '/Users/someone/Notes/Diary.md': 1 })],
    ['a kind with spaces', reportText({ 'hidden rest': 1 })],
    ['a kind in capitals', reportText({ HiddenRest: 1 })],
    ['a kind that is too long', reportText({ ['a'.repeat(41)]: 1 })],
    [
      'more kinds than a report can have',
      reportText(Object.fromEntries(Array.from({ length: 33 }, (_, i) => [`kind-${i}`, 0]))),
    ],
    ['a report that is a list', '[]'],
    ['a report that is null', 'null'],
  ])('does not take %s for a report', (_name, text) => {
    expect(readRunReport('/any', reading(text))).toEqual({ ok: false, reason: 'shape' });
  });

  it('writes one record per kind: pass for none, warn with the count otherwise', () => {
    const records = toBuildRecords(
      {
        ok: true,
        warnings: [
          ['attachment', 0],
          ['hidden-rest', 2],
        ],
      },
      TIME
    );
    expect(records).toEqual([
      {
        timestamp: TIME,
        target: 'attachment:build',
        check: 'attachment',
        origin: 'build',
        status: 'pass',
        count: 0,
        note: '',
      },
      {
        timestamp: TIME,
        target: 'hidden-rest:build',
        check: 'hidden-rest',
        origin: 'build',
        status: 'warn',
        count: 2,
        note: '빌드 경고 2건',
      },
    ]);
  });

  it('writes one fail record when the report could not be read', () => {
    expect(toBuildRecords({ ok: false, reason: 'missing' }, TIME)).toEqual([
      {
        timestamp: TIME,
        target: 'run-report:build',
        check: 'run-report',
        origin: 'build',
        status: 'fail',
        count: null,
        note: '빌드 보고서를 읽지 못함 (missing)',
      },
    ]);
  });

  it('keeps a build record apart from the checks of the site', () => {
    // The alert rules and the SLO report select by check (H1–H3) or by
    // origin (local, public). A build record must match none of them.
    const records = [
      ...toBuildRecords({ ok: true, warnings: [['hidden-rest', 2]] }, TIME),
      ...toBuildRecords({ ok: false, reason: 'shape' }, TIME),
    ];
    for (const record of records) {
      expect(record.origin).toBe('build');
      expect(['local', 'public']).not.toContain(record.origin);
      expect(record.check).not.toMatch(/^H\d$/);
      expect(typeof record.target).toBe('string');
    }
  });

  it('puts the checks and the build warnings of one run under one timestamp', () => {
    const results = [{ check: 'H1', origin: 'public', ok: true, status: 200, attempts: 1 }];
    const { checks, build } = runRecords(results, {
      runReport: '/any',
      ...reading(reportText({ 'hidden-rest': 1, source: 0 })),
    });
    expect(checks.map((r: { target: string }) => r.target)).toEqual(['H1:public']);
    expect(build.map((r) => [r.target, r.status])).toEqual([
      ['hidden-rest:build', 'warn'],
      ['source:build', 'pass'],
    ]);
    const stamps = new Set([...checks, ...build].map((r) => r.timestamp));
    expect(stamps.size).toBe(1);
    expect(Number.isNaN(Date.parse([...stamps][0]))).toBe(false);
  });

  it('leaves the build out when it is given no report to read', () => {
    const results = [{ check: 'H1', origin: 'public', ok: true, status: 200, attempts: 1 }];
    const readImpl = vi.fn();
    expect(runRecords(results, { runReport: null, readImpl }).build).toEqual([]);
    expect(runRecords(results).build).toEqual([]);
    expect(readImpl).not.toHaveBeenCalled();
  });

  it('still records the checks when the report cannot be read', () => {
    const results = [{ check: 'H1', origin: 'public', ok: false, status: 503, attempts: 6 }];
    const { checks, build } = runRecords(results, {
      runReport: '/any',
      readImpl: () => {
        throw new Error('disk on fire');
      },
    });
    expect(checks).toHaveLength(1);
    expect(checks[0]).toMatchObject({ target: 'H1:public', status: 'fail' });
    expect(build.map((r) => [r.target, r.status])).toEqual([['run-report:build', 'fail']]);
  });

  it('sums the build warnings up in one line for the log of the run', () => {
    const none = toBuildRecords(
      {
        ok: true,
        warnings: [
          ['attachment', 0],
          ['hidden-rest', 0],
        ],
      },
      TIME
    );
    const some = toBuildRecords(
      {
        ok: true,
        warnings: [
          ['attachment', 0],
          ['hidden-rest', 2],
          ['plugin-syntax', 1],
        ],
      },
      TIME
    );
    expect(formatBuildRecords(none)).toBe('빌드 경고: 없음');
    expect(formatBuildRecords(some)).toBe('빌드 경고: hidden-rest=2 plugin-syntax=1');
    expect(formatBuildRecords(toBuildRecords({ ok: false, reason: 'not-json' }, TIME))).toBe(
      '빌드 경고: 빌드 보고서를 읽지 못함 (not-json)'
    );
  });
});
