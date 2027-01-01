// Run with: node --test ops/verify/check-node-version.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { checkNodeVersion, parsePinnedVersion } from './check-node-version.mjs';

test('parsePinnedVersion accepts one exact version, with or without a leading v', () => {
  assert.equal(parsePinnedVersion('24.14.0\n'), '24.14.0');
  assert.equal(parsePinnedVersion('v24.14.0'), '24.14.0');
  assert.equal(parsePinnedVersion('# pinned\n24.14.0\n\n'), '24.14.0');
});

test('parsePinnedVersion rejects ranges, majors and multiple lines', () => {
  for (const text of ['24', '24.14', '^24.14.0', '>=24.0.0', 'lts/*', '', '24.14.0\n24.24.0\n']) {
    assert.throws(() => parsePinnedVersion(text), /\.node-version must/, JSON.stringify(text));
  }
});

test('an exact match passes as a verdict', () => {
  const result = checkNodeVersion({ pinned: '24.14.0', running: 'v24.14.0' });
  assert.deepEqual([result.ok, result.verdict], [true, true]);
});

test('another patch release fails and says why', () => {
  const result = checkNodeVersion({ pinned: '24.14.0', running: '24.24.0' });
  assert.deepEqual([result.ok, result.verdict], [false, false]);
  assert.match(result.message, /24\.24\.0 is running, but \.node-version pins 24\.14\.0/);
  assert.match(result.message, /accessibility review record/);
});

test('the override only works where it was offered', () => {
  const env = { VERIFY_NODE_MISMATCH: 'warn' };
  const base = { pinned: '24.14.0', running: '22.24.0' };
  assert.equal(checkNodeVersion({ ...base, env }).ok, false, 'not offered');
  const waved = checkNodeVersion({ ...base, overridable: true, env });
  assert.deepEqual([waved.ok, waved.verdict], [true, false]);
  assert.match(waved.message, /not a verdict/);
});

test('the override never works in CI', () => {
  const result = checkNodeVersion({
    pinned: '24.14.0',
    running: '22.24.0',
    overridable: true,
    env: { VERIFY_NODE_MISMATCH: 'warn', CI: 'true' },
  });
  assert.equal(result.ok, false);
});
