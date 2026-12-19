import { existsSync, readFileSync } from 'node:fs';
import { DEFAULT_CHECKS_LOG } from './post-deploy-check.mjs';

// slo-config.md §1–§3. S6 is availability over a rolling window, measured only
// at check time (no automatic probe, Q1 B), so its downtime is an upper bound:
// failed runs × typical interval between runs.
export const DEFAULT_WINDOW_DAYS = 30;
export const S6_TARGET = 0.999;
const DAY_MS = 24 * 60 * 60 * 1000;

export function parseArgs(argv = []) {
  const opts = {
    log: process.env.OBSIDIAN_BLOG_CHECKS_LOG || DEFAULT_CHECKS_LOG,
    days: DEFAULT_WINDOW_DAYS,
    now: new Date(),
    json: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--log') opts.log = argv[++i];
    else if (arg === '--days') opts.days = Number(argv[++i]);
    else if (arg === '--now') opts.now = new Date(argv[++i]);
    else if (arg === '--json') opts.json = true;
    else throw new Error(`알 수 없는 인자: ${arg}`);
  }
  if (!Number.isFinite(opts.days) || opts.days <= 0) throw new Error('--days는 양수여야 합니다');
  if (Number.isNaN(opts.now.getTime())) throw new Error('--now가 올바른 시각이 아닙니다');
  return opts;
}

export function parseLog(text = '') {
  const records = [];
  let malformed = 0;
  for (const line of text.split('\n')) {
    if (!line.trim()) continue;
    try {
      const record = JSON.parse(line);
      const time = Date.parse(record.timestamp);
      if (Number.isNaN(time) || typeof record.target !== 'string') throw new Error('shape');
      records.push({ ...record, time });
    } catch {
      malformed += 1;
    }
  }
  return { records, malformed };
}

/** Records written by one post-deploy-check invocation share a timestamp. */
function groupRuns(records) {
  const runs = new Map();
  for (const record of records) {
    if (!runs.has(record.time)) runs.set(record.time, []);
    runs.get(record.time).push(record);
  }
  return [...runs.entries()].sort(([a], [b]) => a - b).map(([time, items]) => ({ time, items }));
}

function median(values) {
  if (values.length === 0) return null;
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

function passRate(runs, checks) {
  const relevant = runs.filter((run) => run.items.some((r) => checks.includes(r.check)));
  const passed = relevant.filter((run) =>
    run.items.filter((r) => checks.includes(r.check)).every((r) => r.status === 'pass')
  );
  return {
    runs: relevant.length,
    passed: passed.length,
    met: relevant.length === 0 ? null : passed.length === relevant.length,
  };
}

export function budgetState(remainingRatio) {
  if (remainingRatio === null) return '판정 불가';
  if (remainingRatio <= 0) return '고갈';
  if (remainingRatio < 0.25) return '위험';
  if (remainingRatio <= 0.5) return '주의';
  return '정상';
}

export function summarize(records, { now = new Date(), days = DEFAULT_WINDOW_DAYS } = {}) {
  const end = now.getTime();
  const windowMs = days * DAY_MS;
  const start = end - windowMs;
  const inWindow = records.filter((r) => r.time > start && r.time <= end);
  const runs = groupRuns(inWindow);

  // S6: `/` reachable on both the origin and the public path (H1).
  const h1Runs = runs.filter((run) => run.items.some((r) => r.check === 'H1'));
  const failedH1Runs = h1Runs.filter((run) =>
    run.items.some((r) => r.check === 'H1' && r.status !== 'pass')
  );
  const gaps = h1Runs.slice(1).map((run, i) => run.time - h1Runs[i].time);
  const intervalMs = median(gaps);
  const downtimeUpperMs = intervalMs === null ? null : failedH1Runs.length * intervalMs;
  const budgetMs = windowMs * (1 - S6_TARGET);
  const availabilityUpper =
    downtimeUpperMs === null ? null : Math.max(0, 1 - downtimeUpperMs / windowMs);
  const remainingRatio =
    downtimeUpperMs === null ? null : Math.max(0, (budgetMs - downtimeUpperMs) / budgetMs);

  const byTarget = {};
  for (const r of inWindow.filter((item) => item.check === 'H1')) {
    byTarget[r.target] ??= { checks: 0, passed: 0 };
    byTarget[r.target].checks += 1;
    if (r.status === 'pass') byTarget[r.target].passed += 1;
  }

  return {
    window: { start: new Date(start).toISOString(), end: new Date(end).toISOString(), days },
    records: inWindow.length,
    runs: runs.length,
    firstRun: runs[0] ? new Date(runs[0].time).toISOString() : null,
    s6: {
      target: S6_TARGET,
      checkRuns: h1Runs.length,
      failedRuns: failedH1Runs.length,
      byTarget,
      intervalMs,
      downtimeUpperMs,
      budgetMs,
      availabilityLowerBound: availabilityUpper,
      budgetRemaining: remainingRatio,
      budgetState: budgetState(remainingRatio),
      met: availabilityUpper === null ? null : availabilityUpper >= S6_TARGET,
      // A window only counts as a full SLO period once the log covers it.
      fullWindow: runs.length > 0 && runs[0].time - start < 2 * DAY_MS,
    },
    s3: passRate(runs, ['H1', 'H2']),
    s4: passRate(runs, ['H3']),
  };
}

function minutes(ms) {
  if (ms === null) return '알 수 없음';
  const total = Math.round(ms / 1000);
  return `${Math.floor(total / 60)}분 ${total % 60}초`;
}

function percent(ratio, digits = 3) {
  return ratio === null ? '알 수 없음' : `${(ratio * 100).toFixed(digits)}%`;
}

function verdict(met) {
  if (met === null) return '데이터 없음';
  return met ? '충족' : '미충족';
}

export function formatReport(summary, { log } = {}) {
  const { s6, s3, s4 } = summary;
  const lines = [
    `SLO 보고 — ${summary.window.start.slice(0, 10)} ~ ${summary.window.end.slice(0, 10)} (${summary.window.days}일)`,
    `기록: ${log ?? '-'} · 실행 ${summary.runs}회 · 레코드 ${summary.records}건`,
  ];
  if (summary.runs === 0) {
    lines.push(
      '창 안에 체크 기록이 없습니다. 배포 후 post-deploy-check가 실행되면 기록이 쌓입니다.'
    );
    return lines.join('\n');
  }
  if (!s6.fullWindow) {
    lines.push(
      `주의: 첫 기록이 ${summary.firstRun}이라 ${summary.window.days}일 창을 다 채우지 못했습니다.`
    );
  }
  lines.push(
    '',
    `S6 가용성(목표 ${percent(s6.target, 1)}): ${verdict(s6.met)}`,
    `  확인 ${s6.checkRuns}회 중 실패 ${s6.failedRuns}회, 확인 간격 중앙값 ${minutes(s6.intervalMs)}`,
    `  하한 가용성 ${percent(s6.availabilityLowerBound)} · 장애 상한 ${minutes(s6.downtimeUpperMs)} / 예산 ${minutes(s6.budgetMs)}`,
    `  남은 예산 ${percent(s6.budgetRemaining, 1)} → ${s6.budgetState}`
  );
  for (const [target, counts] of Object.entries(s6.byTarget).sort()) {
    lines.push(`  ${target}: ${counts.passed}/${counts.checks} 통과`);
  }
  lines.push(
    `S3 배포 후 도달성(H1·H2, 목표 100%): ${s3.passed}/${s3.runs} → ${verdict(s3.met)}`,
    `S4 구주소 리디렉션(H3, 목표 100%): ${s4.passed}/${s4.runs} → ${verdict(s4.met)}`
  );
  return lines.join('\n');
}

export function main(argv = [], { readImpl = readFileSync, existsImpl = existsSync } = {}) {
  const opts = parseArgs(argv);
  const text = existsImpl(opts.log) ? readImpl(opts.log, 'utf8') : '';
  const { records, malformed } = parseLog(text);
  const summary = summarize(records, opts);
  if (opts.json) console.log(JSON.stringify({ log: opts.log, malformed, ...summary }, null, 2));
  else {
    console.log(formatReport(summary, { log: opts.log }));
    if (malformed > 0) console.log(`읽지 못한 줄 ${malformed}개를 건너뛰었습니다.`);
  }
  return 0;
}

const invokedPath = process.argv[1] ? new URL(`file://${process.argv[1]}`).href : '';
if (invokedPath && import.meta.url === invokedPath) {
  process.exitCode = main(process.argv.slice(2));
}
