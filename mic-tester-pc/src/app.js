'use strict';
const SINGLE_SECONDS = 10;
const ALL_SECONDS = 5;

const VERDICTS = {
  ok: ['good', 'Працює'],
  silent: ['bad', 'Немає сигналу: мікрофон несправний, вимкнений кнопкою або доступ до нього закрито'],
  quiet: ['warn', 'Дуже тихо: говоріть ближче або збільшіть гучність мікрофона в налаштуваннях'],
  noSpeech: ['warn', 'Чути лише рівний шум. Повторіть і говоріть під час тесту'],
  clipping: ['warn', 'Працює, але звук перевантажений. Говоріть тихіше або зменшіть гучність мікрофона'],
};
const STATUSES = {
  denied: ['bad', 'Система заборонила доступ до мікрофона'],
  lost: ['bad', 'Мікрофон відключився під час тесту'],
  openFailed: ['bad', 'Не вдалося відкрити мікрофон. Можливо, його зайняла інша програма'],
  rerouted: ['warn', 'Не перевірено: система відкрила інший мікрофон'],
  cancelled: ['muted', 'Тест зупинено зарано'],
};
const DONE = 'Готово. Прослухайте записи, щоб порівняти якість';

const $ = (id) => document.getElementById(id);
const results = new Map();
let mics = [];
let test = null; // {abort, id}
let playing = null; // {ctx, id}

// ---------- список мікрофонів ----------

function describe(device, index) {
  const label = device.label || `Мікрофон ${index + 1}`;
  let kind = 'Мікрофон';
  // Chromium сам дописує до назви «(Bluetooth)» або USB-код на кшталт «(046d:0825)».
  if (/bluetooth|hands-?free/i.test(label)) kind = 'Bluetooth';
  else if (/\([0-9a-f]{4}:[0-9a-f]{4}\)/i.test(label)) kind = 'USB';
  else if (/stereo mix|стерео ?мі?кшер|what u hear|^monitor of/i.test(label)) kind = 'Звук компʼютера, не мікрофон';
  const title = label.replace(/\s*\((bluetooth|[0-9a-f]{4}:[0-9a-f]{4})\)/gi, '').trim();
  return { id: device.deviceId, title, kind };
}

async function refreshDevices() {
  const devices = await navigator.mediaDevices.enumerateDevices();
  mics = devices
    // «default» і «communications» дублюють справжні мікрофони
    .filter((d) => d.kind === 'audioinput' && d.deviceId && !['default', 'communications'].includes(d.deviceId))
    .map(describe);
  render();
}

// ---------- тест ----------

async function run(queue, seconds) {
  if (test || !queue.length) return;
  stopPlayback();
  const abort = new AbortController();
  test = { abort, id: null };
  for (const mic of queue) {
    test.id = mic.id;
    level.clear();
    setStatus(`${mic.title}: підключаю…`);
    render();
    const result = await Recorder.record(mic.id, seconds, {
      signal: abort.signal,
      onLevel: (db, left) => {
        level.push(db);
        setStatus(`${mic.title}: говоріть, ще ${left} с`);
      },
    });
    results.set(mic.id, result);
    if (abort.signal.aborted) break;
  }
  test = null;
  level.clear();
  setStatus(DONE);
  await refreshDevices();
}

// ---------- відтворення ----------

function play(mic) {
  const same = playing && playing.id === mic.id;
  stopPlayback();
  if (same) return;
  const { pcm, sampleRate } = results.get(mic.id);
  const ctx = new AudioContext();
  const buffer = ctx.createBuffer(1, pcm.length, sampleRate);
  buffer.copyToChannel(pcm, 0);
  const source = ctx.createBufferSource();
  source.buffer = buffer;
  source.connect(ctx.destination);
  source.onended = () => { if (playing && playing.ctx === ctx) stopPlayback(); };
  source.start();
  playing = { ctx, id: mic.id };
  setStatus(`Відтворюю: ${mic.title}`);
  render();
}

function stopPlayback() {
  if (!playing) return;
  playing.ctx.close();
  playing = null;
  setStatus(DONE);
  render();
}

// ---------- екран ----------

function setStatus(text) {
  if ($('status').textContent !== text) $('status').textContent = text;
}

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function button(key, text, enabled, onClick) {
  const b = el('button', '', text);
  b.dataset.key = key;
  b.disabled = !enabled;
  b.addEventListener('click', onClick);
  return b;
}

function card(mic) {
  const box = el('section', test && test.id === mic.id ? 'card active' : 'card');
  box.append(el('h2', '', mic.title), el('p', 'kind', mic.kind));
  const r = results.get(mic.id);
  if (r) {
    const [tone, text] = r.status === 'done' ? VERDICTS[r.report.verdict] : STATUSES[r.status];
    box.append(el('p', `verdict ${tone}`, text));
    if (r.report) {
      const db = (v) => String(Math.round(v)).replace('-', '−');
      const khz = String(Math.round(r.deviceRate / 100) / 10).replace('.', ',');
      box.append(el('p', 'metrics', `Голос ${db(r.report.loudDb)} дБ · тиша ${db(r.report.floorDb)} дБ · ${khz} кГц`));
    }
  }
  const actions = el('div', 'actions');
  actions.append(button(`test ${mic.id}`, 'Перевірити', !test, () => run([mic], SINGLE_SECONDS)));
  if (r && r.pcm) {
    actions.append(button(`play ${mic.id}`, playing && playing.id === mic.id ? 'Стоп' : 'Прослухати', !test, () => play(mic)));
  }
  if (r && (r.status === 'denied' || (r.report && r.report.verdict === 'silent'))) {
    actions.append(button(`settings ${mic.id}`, 'Дозволи', !test, () => window.system.openMicSettings()));
  }
  box.append(actions);
  return box;
}

function render() {
  const focused = document.activeElement && document.activeElement.dataset.key;
  $('main').textContent = test ? 'Зупинити' : 'Перевірити всі';
  $('main').disabled = !test && !mics.length;
  $('list').replaceChildren(...(mics.length ? mics.map(card)
    : [el('p', '', 'Компʼютер не бачить жодного мікрофона. Підключіть його, і він зʼявиться тут.')]));
  if (focused) {
    const again = [...document.querySelectorAll('[data-key]')].find((b) => b.dataset.key === focused);
    if (again) again.focus();
  }
}

const level = {
  values: new Array(90).fill(0),
  push(db) {
    this.values.push(Math.max(0, Math.min(1, (db + 70) / 65))); // −70…−5 дБ
    this.values.shift();
    this.draw();
  },
  clear() {
    this.values.fill(0);
    this.draw();
  },
  draw() {
    const canvas = $('level');
    const { clientWidth: w, clientHeight: h } = canvas;
    const scale = window.devicePixelRatio;
    canvas.width = w * scale;
    canvas.height = h * scale;
    const g = canvas.getContext('2d');
    g.scale(scale, scale);
    g.lineCap = 'round';
    const step = w / this.values.length;
    g.lineWidth = step * 0.5;
    this.values.forEach((v, i) => {
      g.strokeStyle = v === 0 ? '#303c46' : v > 0.95 ? '#ff8a7a' : '#5cc8d7';
      const half = Math.max(1, v * (h / 2 - step));
      const x = step * (i + 0.5);
      g.beginPath();
      g.moveTo(x, h / 2 - half);
      g.lineTo(x, h / 2 + half);
      g.stroke();
    });
  },
};

$('main').addEventListener('click', () => {
  if (test) test.abort.abort();
  else run(mics.filter((m) => !m.kind.startsWith('Звук компʼютера')), ALL_SECONDS);
});
navigator.mediaDevices.addEventListener('devicechange', refreshDevices);
window.addEventListener('resize', () => level.draw());

setStatus('Натисніть «Перевірити» й говоріть звичайним голосом');
level.draw();
refreshDevices();
