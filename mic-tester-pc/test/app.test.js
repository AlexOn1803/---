'use strict';
/* Запускає справжню програму з файлом замість мікрофона. MIC_TESTER_EXE – перевірити зібраний файл. */
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { _electron } = require('playwright-core');

const root = path.join(__dirname, '..');

/** WAV: чергуються тон і тиша; amplitude 0 дає повну тишу. */
function wav(amplitude) {
  const rate = 48000;
  const n = rate * 2;
  const b = Buffer.alloc(44 + n * 2);
  b.write('RIFF', 0); b.writeUInt32LE(36 + n * 2, 4); b.write('WAVEfmt ', 8);
  b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22);
  b.writeUInt32LE(rate, 24); b.writeUInt32LE(rate * 2, 28); b.writeUInt16LE(2, 32); b.writeUInt16LE(16, 34);
  b.write('data', 36); b.writeUInt32LE(n * 2, 40);
  for (let i = 0; i < n; i++) {
    const on = i % rate < rate / 2;
    b.writeInt16LE(Math.round(on ? amplitude * Math.sin((2 * Math.PI * 440 * i) / rate) : 0), 44 + i * 2);
  }
  return b;
}

async function launch(t, amplitude) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mic-'));
  const file = path.join(dir, 'in.wav');
  fs.writeFileSync(file, wav(amplitude));
  const args = ['--use-fake-device-for-media-stream', `--use-file-for-fake-audio-capture=${file}`,
    `--user-data-dir=${path.join(dir, 'profile')}`];
  if (process.platform === 'linux') args.push('--no-sandbox');
  const exe = process.env.MIC_TESTER_EXE;
  const app = await _electron.launch(exe ? { executablePath: exe, args } : { args: [...args, root] });
  t.after(async () => {
    await app.close();
    fs.rmSync(dir, { recursive: true, force: true });
  });
  const page = await app.firstWindow();
  await page.locator('.card').first().waitFor();
  return page;
}

test('перевіряє всі мікрофони й відтворює запис', { concurrency: true }, async (t) => {
  const page = await launch(t, 8000);
  const cards = await page.locator('.card').count();
  assert.ok(cards >= 1);
  await page.click('#main');
  await page.locator('.card.active').waitFor();
  assert.equal(await page.textContent('#main'), 'Зупинити');
  await page.getByText('Готово.').waitFor({ timeout: 40000 });
  assert.deepEqual(await page.locator('.verdict').allTextContents(), Array(cards).fill('Працює'));
  if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT });
  await page.getByText('Прослухати').first().click();
  await page.getByText('Відтворюю').waitFor();
  await page.getByRole('button', { name: 'Стоп' }).click();
  await page.getByText('Готово.').waitFor();
});

test('тиша, зупинка й відключений мікрофон', { concurrency: true }, async (t) => {
  const page = await launch(t, 0);
  const first = page.locator('.card').first();
  await first.getByText('Перевірити').click();
  await page.locator('.card.active').waitFor();
  await page.click('#main');
  await first.getByText('Тест зупинено зарано').waitFor();

  await page.evaluate(async () => { await run([mics[0]], 2); });
  assert.match(await first.locator('.verdict').textContent(), /^Немає сигналу/);

  await page.evaluate(async () => { await run([{ ...mics[0], id: 'f'.repeat(64) }], 2); });
  assert.equal(await page.evaluate(() => results.get('f'.repeat(64)).status), 'lost');
});
