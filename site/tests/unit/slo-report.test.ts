import { describe, expect, it } from 'vitest';
import {
  budgetState,
  formatReport,
  parseArgs,
  parseLog,
  summarize,
} from '../../scripts/slo-report.mjs';

const DAY = 24 * 60 * 60 * 1000;
const NOW = new Date('2026-12-21T00:00:00.000Z');

function run(daysAgo: number, overrides: Record<string, string> = {}) {
  const timestamp = new Date(NOW.getTime() - daysAgo * DAY).toISOString();
  return ['H1', 'H2', 'H3'].flatMap((check) =>
    ['local', 'public'].map((origin) => ({
      timestamp,
      target: `${check}:${origin}`,
      check,
      origin,
      status: overrides[`${check}:${origin}`] ?? 'pass',
    }))
  );
}

function log(records: object[]) {
  return records.map((r) => JSON.stringify(r)).join('\n');
}

describe('slo-report', () => {
  it('parses JSONL and skips malformed lines', () => {
    const { records, malformed } = parseLog(`${log(run(1))}\nnot json\n{"target":"H1:local"}\n\n`);
    expect(records).toHaveLength(6);
    expect(malformed).toBe(2);
  });

  it('reports no data for an empty log', () => {
    const summary = summarize([], { now: NOW });
    expect(summary.runs).toBe(0);
    expect(summary.s6.met).toBeNull();
    expect(formatReport(summary)).toContain('체크 기록이 없습니다');
  });

  it('meets every SLO when 30 daily runs all pass', () => {
    const records = Array.from({ length: 30 }, (_, i) => run(i)).flat();
    const { records: parsed } = parseLog(log(records));
    const summary = summarize(parsed, { now: NOW });
    expect(summary.runs).toBe(30);
    expect(summary.s6).toMatchObject({
      checkRuns: 30,
      failedRuns: 0,
      intervalMs: DAY,
      downtimeUpperMs: 0,
      met: true,
      budgetState: '정상',
      fullWindow: true,
    });
    expect(summary.s6.byTarget['H1:public']).toEqual({ checks: 30, passed: 30 });
    expect(summary.s3).toEqual({ runs: 30, passed: 30, met: true });
    expect(summary.s4).toEqual({ runs: 30, passed: 30, met: true });
  });

  it('bounds downtime by failed runs times the check interval', () => {
    const records = Array.from({ length: 30 }, (_, i) =>
      run(i, i === 5 ? { 'H1:public': 'fail' } : {})
    ).flat();
    const summary = summarize(parseLog(log(records)).records, { now: NOW });
    expect(summary.s6.failedRuns).toBe(1);
    expect(summary.s6.downtimeUpperMs).toBe(DAY);
    expect(summary.s6.met).toBe(false);
    expect(summary.s6.budgetState).toBe('고갈');
    expect(summary.s6.byTarget['H1:public']).toEqual({ checks: 30, passed: 29 });
    expect(summary.s3.met).toBe(false);
    expect(summary.s4.met).toBe(true);
  });

  it('keeps H3 failures out of S6 and in S4', () => {
    const records = [run(2), run(1, { 'H3:public': 'fail' }), run(0)].flat();
    const summary = summarize(parseLog(log(records)).records, { now: NOW });
    expect(summary.s6.failedRuns).toBe(0);
    expect(summary.s4).toEqual({ runs: 3, passed: 2, met: false });
  });

  it('ignores records outside the window and flags a partial window', () => {
    const records = [run(40), run(3), run(2)].flat();
    const summary = summarize(parseLog(log(records)).records, { now: NOW });
    expect(summary.runs).toBe(2);
    expect(summary.s6.fullWindow).toBe(false);
    expect(formatReport(summary)).toContain('창을 다 채우지 못했습니다');
  });

  it('maps the remaining budget to the error-budget policy', () => {
    expect(budgetState(null)).toBe('판정 불가');
    expect(budgetState(0)).toBe('고갈');
    expect(budgetState(0.2)).toBe('위험');
    expect(budgetState(0.5)).toBe('주의');
    expect(budgetState(0.9)).toBe('정상');
  });

  it('parses arguments and rejects bad values', () => {
    const opts = parseArgs(['--log', '/tmp/c.jsonl', '--days', '7', '--json']);
    expect(opts).toMatchObject({ log: '/tmp/c.jsonl', days: 7, json: true });
    expect(() => parseArgs(['--days', '0'])).toThrow();
    expect(() => parseArgs(['--now', 'nope'])).toThrow();
    expect(() => parseArgs(['--bogus'])).toThrow();
  });
});
