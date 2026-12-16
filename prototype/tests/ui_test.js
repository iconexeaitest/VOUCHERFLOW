// Screen walk: opens every menu item with the demo workspace loaded and fails on any
// page error or failed API call. Run with the app on VF_PORT (default 18777) and
// VF_TOKEN (default abc123):  node tests/ui_test.js [screenshot-folder]
const { chromium } = require('playwright');
const PORT = process.env.VF_PORT || '18777', TOKEN = process.env.VF_TOKEN || 'abc123';
const SHOTS = process.argv[2] || '';
(async () => {
  const b = await chromium.launch();
  const p = await b.newPage({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: SHOTS ? 2 : 1 });
  const errs = [];
  p.on('pageerror', e => errs.push('page error: ' + e.message));
  p.on('response', r => { if (r.url().includes('/api/') && r.status() >= 500) errs.push(`${r.status()} ${r.url()}`); });
  await p.goto(`http://127.0.0.1:${PORT}/#t=${TOKEN}`);
  await p.waitForSelector('.ri');
  if (await p.$('#demo')) { await p.click('#demo'); await p.waitForTimeout(1500); }
  const ids = await p.$$eval('.ri[data-go]', a => a.map(x => x.dataset.go));
  let ok = 0;
  for (const id of ids) {
    await p.click(`.ri[data-go="${id}"]`);
    await p.waitForTimeout(450);
    const title = await p.$eval('.main', m => m.innerText.slice(0, 60)).catch(() => '');
    if (!title.trim()) errs.push(`${id}: empty screen`); else ok++;
    if (SHOTS && ['C1', 'C2', 'B1', 'B4', 'L2', 'S5', 'R11', 'R12', 'R13', 'R14', 'R15'].includes(id))
      await p.screenshot({ path: `${SHOTS}/app_${id}.png` });
  }
  // A few v3 actions that need no outside service.
  await p.click('.ri[data-go="R14"]'); await p.waitForTimeout(400);
  await p.click('#pc'); await p.waitForTimeout(800);
  await p.click('.ri[data-go="S5"]'); await p.waitForTimeout(400);
  await p.click('#bn'); await p.waitForTimeout(800);
  const bk = await p.$$eval('[data-rs]', x => x.length);
  if (bk < 1) errs.push('S5: no backup listed after Back up now');
  await p.click('.ri[data-go="R11"]'); await p.waitForTimeout(600);
  const per = await p.$$eval('#per option', x => x.length);
  if (per < 1) errs.push('R11: no return period listed');
  // Split dialog on the first withdrawal row in B1
  await p.click('.ri[data-go="B1"]'); await p.waitForTimeout(500);
  const rowSel = 'tbody tr td input[type=checkbox]';
  if (await p.$(rowSel)) {
    await p.click(rowSel); await p.click('#spl'); await p.waitForTimeout(500);
    if (!(await p.$('.dlg #spAdd'))) errs.push('B1: split dialog did not open');
    else if (SHOTS) await p.screenshot({ path: `${SHOTS}/app_B1_split.png` });
    const cancel = await p.$('.dlg .ft button'); if (cancel) await cancel.click();
  }
  // S1: office switch on (terms + reference), route to the automated session, then off again.
  await p.click('.ri[data-go="S1"]'); await p.waitForTimeout(500);
  if (!(await p.$('#rseg button[data-r="browser"][disabled]'))) errs.push('S1: automated route should be disabled while the switch is off');
  await p.click('#ofs'); await p.waitForTimeout(300);
  if (!(await p.$('.dlg #ofa'))) errs.push('S1: switch dialog did not open');
  else {
    await p.check('.dlg #ofa'); await p.fill('.dlg [data-f="ref"]', 'Letter 12/2026 dated 01-12-2026');
    await p.click('.dlg .ft button.pri'); await p.waitForTimeout(700);
    await p.click('#rseg button[data-r="browser"]'); await p.waitForTimeout(700);
    if (!(await p.$('#pgo'))) errs.push('S1: portal session form not shown for the automated route');
    else if (SHOTS) await p.screenshot({ path: `${SHOTS}/app_S1_portal.png` });
    await p.click('#rseg button[data-r="manual"]'); await p.waitForTimeout(600);
    await p.click('#ofs'); await p.waitForTimeout(600);
    if (!(await p.$('#rseg button[data-r="browser"][disabled]'))) errs.push('S1: switch did not turn off');
  }
  await b.close();
  console.log(`${ok}/${ids.length} screens rendered; ${errs.length} problem(s)`);
  errs.forEach(e => console.log('  ' + e));
  process.exit(errs.length ? 1 : 0);
})();
