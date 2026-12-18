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
    const bad = await p.$eval('.main', m => { const e = m.querySelector('.msg.err'); return e && m.querySelector('.pagebody') && m.querySelectorAll('.pagebody > *').length === 1 ? e.innerText : ''; }).catch(() => '');
    if (!title.trim()) errs.push(`${id}: empty screen`); else if (bad) errs.push(`${id}: screen failed: ${bad}`); else ok++;
    if (SHOTS && ['C1', 'C2', 'C3', 'B1', 'B2', 'Q1', 'B4', 'L2', 'L5', 'L6', 'P5', 'S5', 'R11', 'R12', 'R13', 'R14', 'R15'].includes(id))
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
  // Chain C1: Run chain in B1 opens a result dialog that ends at the Gate; close it. L6 lists the chain with its run button.
  if (!(await p.$('#chn'))) errs.push('B1: Run chain button missing');
  else {
    await p.click('#chn'); await p.waitForTimeout(2500);
    const ct = await p.$eval('.dlg', d => d.innerText).catch(() => '');
    if (!/Gate/.test(ct)) errs.push('B1: Run chain gave no result dialog with the Gate step');
    else if (SHOTS) await p.screenshot({ path: `${SHOTS}/app_B1_chain.png` });
    const cc = await p.$('.dlg .ft button'); if (cc) await cc.click();
    await p.waitForTimeout(500);
  }
  await p.click('.ri[data-go="L6"]'); await p.waitForTimeout(600);
  if (!(await p.$('[data-run="C1"]'))) errs.push('L6: no Run button for chain C1');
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
  // 0.5: rate-wise map, bulk proposals, global rule, live ledger suggestions, masters plan
  await p.click('.ri[data-go="P5"]'); await p.waitForTimeout(600);
  if ((await p.$$('#mt tr[data-r]')).length < 1) errs.push('P5: no rate lines');
  else { await p.click('#ma'); await p.waitForTimeout(900); const t = await p.$eval('.dlg', d => d.innerText).catch(() => ''); if (!/mapped/i.test(t)) errs.push('P5: apply gave no result'); else if (SHOTS) await p.screenshot({ path: `${SHOTS}/app_P5_applied.png` }); const c = await p.$('.dlg .ft button'); if (c) await c.click(); }
  await p.click('.ri[data-go="L2"]'); await p.waitForTimeout(500);
  await p.click('#mine'); await p.waitForTimeout(900);
  if (!(await p.$('#pall'))) errs.push('L2: bulk bar missing');
  await p.click('.ri[data-go="L5"]'); await p.waitForTimeout(500);
  await p.fill('#gp', 'EPFO|EPF'); await p.fill('#gl', 'PF Payable'); await p.click('#gs'); await p.waitForTimeout(800);
  if (!(await p.$('[data-ge]'))) errs.push('L5: global rule not listed after save');
  await p.click('.ri[data-go="L1"]'); await p.waitForTimeout(500);
  await p.fill('#rl', 'electric'); await p.waitForTimeout(900);
  const opts = await p.$$eval('#ledl option', o => o.map(x => x.value));
  if (!opts.includes('Electricity Charges')) errs.push('L1: no ledger suggestion for "electric"');
  // B1: filter, rule from filter (auto code U....)
  await p.click('.ri[data-go="B1"]'); await p.waitForTimeout(600);
  await p.fill('.gfilt input', 'interest'); await p.waitForTimeout(500);
  const shown = await p.$eval('.gfilt span', x => x.textContent);
  if (!/match/.test(shown)) errs.push('B1: filter shows no match count');
  await p.click('#rff'); await p.waitForTimeout(600);
  if (!(await p.$('.dlg [data-f="pattern"]'))) errs.push('B1: rule-from-filter dialog did not open');
  else { await p.fill('.dlg [data-f="ledger"]', 'Bank Interest'); await p.click('.dlg .ft button.pri'); await p.waitForTimeout(900);
    await p.click('.ri[data-go="L1"]'); await p.waitForTimeout(500);
    const codes = await p.$$eval('td.mono', t => t.map(x => x.textContent)); if (!codes.some(c => /^U\d{4}$/.test(c))) errs.push('L1: no U-coded rule'); else if (SHOTS) await p.screenshot({ path: `${SHOTS}/app_L1_codes.png` }); }
  await p.fill('.gfilt input', '').catch(() => {});
  // Ctrl+K finds data; picking a hit opens the screen with the filter set
  await p.keyboard.press('Control+k'); await p.waitForTimeout(200); await p.keyboard.type('Gokul'); await p.waitForTimeout(800);
  const kinds = await p.$$eval('.pal a span', x => x.map(y => y.textContent));
  if (!kinds.includes('Sale')) errs.push('Ctrl+K: no data hit for "Gokul"');
  else { await p.click('.pal a:has(span:text-is("Sale"))'); await p.waitForTimeout(700);
    const fv = await p.$eval('.gfilt input', x => x.value).catch(() => ''); if (!fv) errs.push('Ctrl+K: screen opened without the filter set'); else if (SHOTS) await p.screenshot({ path: `${SHOTS}/app_find.png` }); }
  await p.click('.ri[data-go="C3"]'); await p.waitForTimeout(700);
  if (!(await p.$('#bk')) || !(await p.$('#am'))) errs.push('C3: books and masters panel missing');
  await b.close();
  console.log(`${ok}/${ids.length} screens rendered; ${errs.length} problem(s)`);
  errs.forEach(e => console.log('  ' + e));
  process.exit(errs.length ? 1 : 0);
})();
