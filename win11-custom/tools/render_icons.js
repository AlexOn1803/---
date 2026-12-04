// Renders icons-src/*.svg to PNG (256 px, transparent) with Playwright's Chromium.
// Usage: node tools/render_icons.js <icons-src dir> <png out dir>
const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');

(async () => {
  const [src, out] = process.argv.slice(2);
  fs.mkdirSync(out, { recursive: true });
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 256, height: 256 }, deviceScaleFactor: 1 });
  for (const f of fs.readdirSync(src).filter((n) => n.endsWith('.svg'))) {
    const svg = fs.readFileSync(path.join(src, f), 'utf8');
    await page.setContent(`<html><body style="margin:0;background:transparent">${svg}</body></html>`);
    await page.locator('svg').screenshot({ path: path.join(out, f.replace('.svg', '.png')), omitBackground: true });
  }
  await browser.close();
})();
