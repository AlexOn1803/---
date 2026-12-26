'use strict';
/* Рахує рівні звуку й робить висновок. Пороги ті самі, що в Android-версії. */
(function (root) {
  const FLOOR_DB = -96;
  const QUIET_DB = -50; // тихіше за це голос майже не чути
  const SPEECH_RANGE_DB = 10; // мінімальна різниця між голосом і тишею
  const CLIP_LEVEL = 32700 / 32768;
  const CLIP_SHARE = 0.001;

  function rmsDb(pcm, from = 0, to = pcm.length) {
    if (to <= from) return FLOOR_DB;
    let mean = 0;
    for (let i = from; i < to; i++) mean += pcm[i];
    mean /= to - from;
    let sum = 0;
    for (let i = from; i < to; i++) sum += (pcm[i] - mean) ** 2; // без постійного зміщення
    const rms = Math.sqrt(sum / (to - from));
    return rms <= 0 ? FLOOR_DB : Math.max(FLOOR_DB, 20 * Math.log10(rms));
  }

  function analyze(pcm, sampleRate) {
    const window = Math.max(1, Math.floor(sampleRate / 10));
    const start = pcm.length > window * 6 ? window * 3 : 0; // клацання під час увімкнення
    const levels = [];
    for (let i = start; i + window <= pcm.length; i += window) levels.push(rmsDb(pcm, i, i + window));
    if (!levels.length) return { verdict: 'silent', loudDb: FLOOR_DB, floorDb: FLOOR_DB };
    levels.sort((a, b) => a - b);
    const floorDb = levels[Math.floor(levels.length / 10)];
    const loudDb = levels[Math.floor(((levels.length - 1) * 9) / 10)];

    let clipped = 0;
    for (let i = start; i < pcm.length; i++) if (Math.abs(pcm[i]) >= CLIP_LEVEL) clipped++;

    let verdict = 'ok';
    if (levels[levels.length - 1] <= FLOOR_DB) verdict = 'silent';
    else if (clipped > (pcm.length - start) * CLIP_SHARE) verdict = 'clipping';
    else if (loudDb < QUIET_DB) verdict = 'quiet';
    else if (loudDb - floorDb < SPEECH_RANGE_DB) verdict = 'noSpeech';
    return { verdict, loudDb, floorDb };
  }

  const api = { rmsDb, analyze, FLOOR_DB };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.Analyzer = api;
})(typeof self !== 'undefined' ? self : this);
