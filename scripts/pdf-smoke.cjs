// Drives the built app through a PDF: import, compress, side-by-side preview, settings and save.
// Usage: SQUEEZE_PDF=<a real PDF> node scripts/pdf-smoke.cjs
const fs = require('node:fs/promises'), path = require('node:path'), assert = require('node:assert/strict');
const { launch, waitForFile } = require('./tauri-harness.cjs');
const root = path.join(__dirname, '..'), work = path.join(process.env.SQUEEZE_QA || path.join(root, 'qa'), 'pdf-' + Date.now());

(async () => {
  const src = process.env.SQUEEZE_PDF;
  assert.ok(src, 'set SQUEEZE_PDF');
  await fs.mkdir(work, { recursive: true });
  const pdf = path.join(work, 'sample.pdf');
  await fs.copyFile(src, pdf);
  const checks = [], errors = [];
  const { app, page } = await launch();
  page.on('pageerror', e => errors.push(e.message));
  try {
    await page.waitForFunction(() => document.querySelector('#format').options.length > 0);
    await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: p }); }, [pdf]);
    await page.locator('#addFiles').click();
    await page.waitForFunction(() => document.querySelector('.queue-row .doc-thumb') && document.querySelector('.q-saved'), null, { timeout: 120000 });
    const snap = () => page.evaluate(() => [document.querySelector('#pdfPreset').value, document.querySelector('#pdfPpi').value, document.querySelector('#pdfQuality').value, document.querySelector('#queueBody').innerText.replace(/\n/g, ' ')].join(' | '));
    console.error('after import:', await snap());
    checks.push('PDF imports with a document tile and compresses on its own');

    assert.equal(await page.locator('#pdfSettings').isVisible(), true);
    assert.equal(await page.locator('#imageSettings').isVisible(), false);
    assert.equal(await page.locator('#stageHud').isVisible(), false);
    assert.match(await page.locator('#currentDimensions').textContent(), /\d+ pages?/);
    checks.push('PDF settings replace image settings; page count shown');

    const before = await page.evaluate(() => document.querySelector('#pdfBefore').src);
    const after = await page.evaluate(() => document.querySelector('#pdfAfter').src);
    assert.match(before, /squeeze\.localhost\/.+\/original/);
    assert.match(after, /squeeze\.localhost\/.+\/output/);
    await page.waitForTimeout(2500);
    const frames = page.frames().map(f => f.url());
    assert.ok(frames.some(u => u.includes('/original')) && frames.some(u => u.includes('/output')), 'both PDFs load: ' + frames.join(' '));
    await page.screenshot({ path: path.join(work, 'pdf-view.png') });
    checks.push('Original and compressed PDFs open side by side');

    const first = await page.evaluate(() => document.querySelector('.q-saved').textContent);
    await page.locator('#pdfPreset').selectOption('small');
    await page.waitForFunction(f => { const s = document.querySelector('.q-saved'); return s && !s.classList.contains('stale') && s.textContent !== f; }, first, { timeout: 120000 });
    console.error('after small:', await snap());
    const second = await page.evaluate(() => document.querySelector('.q-saved').textContent);
    checks.push(`Changing the PDF preset recompresses (${first} then ${second})`);

    await page.locator('#pdfPreset').selectOption('keep');
    assert.equal(await page.locator('#pdfQuality').isDisabled(), true);
    await page.waitForFunction(() => { const s = document.querySelector('.q-saved'); return s && !s.classList.contains('stale'); }, null, { timeout: 120000 });
    checks.push('"Keep images" disables the image controls');

    await page.locator('#pdfPreset').selectOption('balanced');
    await page.waitForFunction(() => { const s = document.querySelector('.q-saved'); return s && !s.classList.contains('stale'); }, null, { timeout: 120000 });
    console.error('before save:', await snap());
    const target = path.join(work, 'saved.pdf');
    await app.evaluate(({ dialog }, t) => { dialog.showSaveDialog = async () => ({ canceled: false, filePath: t }); }, target);
    await page.locator('#saveCurrent').click();
    await waitForFile(target);
    const head = (await fs.readFile(target)).subarray(0, 5).toString();
    assert.equal(head, '%PDF-');
    const [a, b] = await Promise.all([fs.stat(pdf), fs.stat(target)]);
    assert.ok(b.size < a.size, 'saved PDF is smaller');
    checks.push(`Save writes a smaller PDF (${(a.size / 1048576).toFixed(1)} MB to ${(b.size / 1048576).toFixed(1)} MB)`);

    // Settings is one scrolling page: every section is visible, and the side menu jumps and follows.
    await page.locator('#settingsBtn').click();
    assert.equal(await page.evaluate(() => [...document.querySelectorAll('#settingsPanes section')].filter(s => !s.hidden && s.offsetHeight > 0).length), 4);
    await page.screenshot({ path: path.join(work, 'settings-top.png') });
    await page.locator('.settings-nav [data-pane=about]').click();
    await page.waitForTimeout(700);
    assert.ok(await page.evaluate(() => { const box = document.querySelector('#settingsPanes').getBoundingClientRect(), s = document.querySelector('#settingsPanes [data-pane=about]').getBoundingClientRect(); return s.top >= box.top - 2 && s.top < box.top + 60; }), 'About is scrolled to the top');
    assert.equal(await page.locator('.settings-nav [data-pane=about]').getAttribute('aria-current'), '');
    await page.locator('#settingsPanes').evaluate(e => { e.scrollTop = 0; e.dispatchEvent(new Event('scroll')); });
    assert.equal(await page.locator('.settings-nav [data-pane=appearance]').getAttribute('aria-current'), '');
    await page.locator('#settingsPanes [data-pane=language]').scrollIntoViewIfNeeded();
    await page.screenshot({ path: path.join(work, 'settings-language.png') });
    await page.keyboard.press('Escape');
    checks.push('Settings show all sections on one page; the side menu jumps to a section and follows the scroll');

    const pickLang = async code => { await page.locator('#settingsBtn').click(); await page.locator(`[data-lang=${code}]`).click(); await page.waitForTimeout(500); await page.keyboard.press('Escape'); await page.waitForFunction(() => !document.querySelector('#settingsDialog').open); };
    await pickLang('ar');
    await page.screenshot({ path: path.join(work, 'pdf-arabic.png') });
    await pickLang('en');
    await page.screenshot({ path: path.join(work, 'pdf-english.png') });
    checks.push('Screenshots in English and Arabic');
  } catch (e) {
    errors.push(e.stack || String(e));
  } finally {
    await app.close();
  }
  console.log(JSON.stringify({ work, checks, errors }, null, 2));
  process.exit(errors.length ? 1 : 0);
})();
