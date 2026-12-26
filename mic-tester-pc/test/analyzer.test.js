'use strict';
const test = require('node:test');
const assert = require('node:assert');
const { analyze, rmsDb } = require('../src/analyzer.js');

const RATE = 16000;

/** Дві секунди тиші, дві секунди тону; рівний шум присутній завжди. */
function signal(tone, noise, offset = 0) {
  let seed = 1;
  const random = () => ((seed = (seed * 48271) % 2147483647) / 2147483647) * 2 - 1;
  return Float32Array.from({ length: RATE * 4 }, (_, i) => {
    const v = offset + noise * random() + (i > RATE * 2 ? tone * Math.sin((2 * Math.PI * 300 * i) / RATE) : 0);
    return Math.max(-1, Math.min(1, v));
  });
}

const cases = [
  ['ok', signal(0.2, 0.001)],
  ['silent', new Float32Array(RATE * 4)],
  ['silent', new Float32Array(0)],
  ['silent', signal(0, 0, 0.03125)],
  ['quiet', signal(0.0012, 0.0002)],
  ['noSpeech', signal(0, 0.03)],
  ['clipping', signal(1.8, 0.001)],
];
cases.forEach(([verdict, pcm], i) => test(`висновок ${i + 1}: ${verdict}`, () => {
  assert.equal(analyze(pcm, RATE).verdict, verdict);
}));

test('повна синусоїда дає −3 дБ', () => {
  const pcm = Float32Array.from({ length: RATE }, (_, i) => Math.sin((2 * Math.PI * 100 * i) / RATE));
  assert.ok(Math.abs(rmsDb(pcm) + 3.01) < 0.05);
});
