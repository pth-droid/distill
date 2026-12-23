// Change editor-finishing, M4, AC-R8: the small repairs that the owner checks of M1 to M3 left.
const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
const {pathToFileURL} = require('node:url');
const pictures = process.env.DISTILL_RELEASE_PICTURES;
async function picture(page, name) {
  if (!pictures) return;
  fs.mkdirSync(pictures, {recursive: true});
  await page.screenshot({path: path.join(pictures, `${name}.png`), animations: 'disabled'});
}
const folder = '.feasibility/arrange-display';
const decks = () => fs.readdirSync(folder).filter(name => /^edit-/.test(name)).sort().map(name => path.join(folder, name));

// Where a line of text stands: the top of an empty inline box of no height put at its end.
const baseline = node => { const mark = document.createElement('span'); mark.style.cssText = 'display:inline-block;width:0;height:0;all:initial;display:inline-block'; node.append(mark); const y = mark.getBoundingClientRect().bottom; mark.remove(); return y; };

test('the wordmark in the bar of a deck is in line with the title', async ({page}) => {
  for (const width of [1500, 800]) {
    await page.setViewportSize({width, height: 900});
    await page.goto(pathToFileURL(decks()[0]).href);
    await page.evaluate(() => document.fonts.ready);
    const [word, title] = [await page.locator('.deck-bar > .wordmark').evaluate(baseline), await page.locator('.deck-title').evaluate(baseline)];
    expect(Math.abs(word - title), `${word} and ${title} at ${width}`).toBeLessThanOrEqual(1);
  }
  await picture(page, 'deck-bar');
});

// Every text of the slide marked as written by the AI, and every list with room for one more block.
function withMarks(file, to) {
  const page = fs.readFileSync(file, 'utf8'), fields = [...new Set([...page.matchAll(/data-field="([^"]+)"/g)].map(match => match[1]))], lists = {};
  for (const field of fields) for (const [, list] of [field.match(/^(.*\b(?:points|entries|columns|objectives|takeaways))\.\d+/), field.match(/^(.*\.columns)\.\d+\./), field.replace(/\.columns\.\d+\.points\./, '.rows.').match(/^(.*\.rows)\.\d+/)].filter(Boolean)) lists[list] = {count: 9, keep: 1};
  const mark = (id, value) => `<script type="application/json" id="${id}">${JSON.stringify(value)}</script>`;
  const bare = page.replace(/<script type="application\/json" id="distill-(?:ai-texts|removable|addable)">[^<]*<\/script>/g, '');
  fs.writeFileSync(to, bare.replace('</head>', () => mark('distill-ai-texts', fields) + mark('distill-removable', lists) + mark('distill-addable', Object.keys(lists)) + '</head>'));
  return pathToFileURL(to).href;
}
for (const [view, width, height] of [['canvas', 1500, 900], ['small canvas', 1000, 640], ['phone', 390, 844]]) test(`no mark "AI edit" lies over an Add control: ${view}`, async ({page}, testInfo) => {
  test.setTimeout(240000);
  await page.setViewportSize({width, height});
  await page.emulateMedia({reducedMotion: 'reduce'});
  const met = [];
  let marks = 0;
  for (const deck of decks()) {
    await page.goto(withMarks(deck, testInfo.outputPath(path.basename(deck))));
    await page.evaluate(() => document.fonts.ready);
    const total = await page.locator('.slide-frame').count();
    for (let number = 1; number <= total; number++) {
      const frame = page.locator('.slide-frame').nth(number - 1);
      if (width > 760) { await page.evaluate(n => { location.hash = `#slide-${n}`; }, number); await expect(frame).toHaveClass(/is-current/); }
      else await frame.evaluate(node => node.scrollIntoView({block: 'center'}));
      await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
      const found = await page.evaluate(() => {
        const seen = selector => [...document.querySelectorAll(selector)].map(node => node.getBoundingClientRect()).filter(r => r.width);
        const [tags, adds] = [seen('.block-ai'), seen('.block-add')];
        return {tags: tags.length, met: tags.filter(a => adds.some(b => a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top)).length};
      });
      marks += found.tags;
      if (found.met) met.push(`${path.basename(deck)} slide ${number}: ${found.met}`);
    }
  }
  console.log(view, marks, 'marks checked');
  expect(marks).toBeGreaterThan(50);
  expect(met).toEqual([]);
});

const made = [];
test.afterEach(async ({page}) => {
  if (!made.length) return;
  await page.goto('/#new');
  await page.evaluate(async ids => { for (const id of ids) await fetch(`/api/generations/${id}`, {method: 'DELETE', headers: {'x-distill': token}}); }, made.splice(0));
});
async function openPiece(page) {
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const id = await page.evaluate(async () => (await (await fetch('/api/_test/page-piece', {method: 'POST', headers: {'x-distill': token, 'content-type': 'application/json'}, body: '{"language":"en"}'})).json()).generation_id);
  made.push(id);
  await page.evaluate(id => openPage(id, false), id);
  await expect(page.frameLocator('#reader-frame').locator('h1')).toBeVisible();
}

test('the title of the reader keeps room in a narrow window', async ({page}) => {
  await openPiece(page);
  // The bar with the most controls: a deck has all of them.
  await page.evaluate(() => { for (const button of document.querySelectorAll('.reader-actions > *')) button.hidden = false; document.getElementById('page-edit').hidden = true; });
  for (const width of [1100, 900, 820, 760, 700, 660, 620, 390]) {
    await page.setViewportSize({width, height: 800});
    const room = await page.locator('#reader-title').evaluate(node => ({box: node.clientWidth, over: document.documentElement.scrollWidth - document.documentElement.clientWidth, screen: innerWidth}));
    expect(room.box, `at ${width}`).toBeGreaterThanOrEqual(200);
    expect(room.over, `at ${width}`).toBeLessThanOrEqual(0);
    if (width === 760) await picture(page, 'reader-narrow-760');
  }
});

for (const [width, height] of [[1400, 900], [390, 844]]) test(`the notice of an applied AI text does not lie over the hint line: ${width}`, async ({page}) => {
  await page.setViewportSize({width, height});
  await openPiece(page);
  await page.getByRole('button', {name: 'Edit page'}).click();
  await expect(page.locator('#edit-status')).toBeVisible();
  await page.evaluate(() => notice('AI text applied and saved. Undo takes it back.'));
  await page.evaluate(() => Promise.all(document.getElementById('notice').getAnimations().map(animation => animation.finished)));
  const [note, ...others] = await page.evaluate(() => ['#notice', '#edit-status', '#edit-save', '#edit-cancel', '#reader-title', '.rail-nav'].map(at => document.querySelector(at).getBoundingClientRect().toJSON()));
  await picture(page, `notice-edit-${width}`);
  for (const other of others) expect(note.left < other.right && note.right > other.left && note.top < other.bottom && note.bottom > other.top).toBe(false);
  expect(note.bottom).toBeLessThanOrEqual(height);
});
