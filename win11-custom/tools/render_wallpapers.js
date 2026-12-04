// Renders wallpapers-src/aurora-{dark,light}.svg to 3840x2160 JPG.
// Usage: node tools/render_wallpapers.js <wallpapers-src dir> <out dir>
const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');

(async () => {
  const [src, out] = process.argv.slice(2);
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1600, height: 900 }, deviceScaleFactor: 2.4 });
  for (const mode of ['dark', 'light']) {
    const svg = fs.readFileSync(path.join(src, `aurora-${mode}.svg`), 'utf8');
    await page.setContent(`<html><body style="margin:0">${svg}</body></html>`);
    await page.screenshot({ path: path.join(out, `wallpaper-${mode}.jpg`), type: 'jpeg', quality: 92 });
  }
  await browser.close();
})();
