// Change back-and-forth reading: the history of places in the app's reader. As in a web browser, every jump keeps the place it
// left, Back walks them one by one, Forward walks the way again, and a new jump after going back drops the way forward.
const {test, expect} = require('@playwright/test');
const {long, makePiece, removeMade, watch} = require('./document-tools');

const PAPER = [
  '# Heat and water in roasted beans', '## Abstract', long('The first bean', 6), '## 1. Introduction', long('A dry bean', 14),
  '## 2. Methods', long('A weighed bean', 14), '## 3. Results', long('A warm bean', 24), '## 4. Conclusions', 'A bean loses water in a warm drum.',
].join('\n\n');
const clock = seconds => `00:${String(Math.floor(seconds / 60)).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')},000`;
const TALK = Array.from({length: 240}, (_, at) => `${at + 1}\n${clock(at * 5)} --> ${clock(at * 5 + 4)}\nCue ${at + 1}: a warm bean loses water while the drum turns and the air grows warm.`).join('\n\n');
test.afterEach(({page}) => removeMade(page));

const at = page => page.evaluate(() => Math.round(scrollY));
async function rest(page) {
  let before = -1;
  await expect.poll(async () => { const now = await at(page), same = now === before; before = now; return same; }, {intervals: [300]}).toBe(true);
  await page.waitForTimeout(350);
  return before;
}
async function press(page, key) { await page.keyboard.press(key); return rest(page); }
const near = (a, b) => expect(Math.abs(a - b)).toBeLessThanOrEqual(3);
async function open(page, made = {text: PAPER}) {
  await page.setViewportSize({width: 1400, height: 800});
  const id = await makePiece(page, made);
  await page.goto(`/api/generations/${id}/page/reading`);
  await expect(page.locator('.chapter-note').first()).toBeVisible();
  await rest(page);
  return id;
}

for (const [kind, made] of [['a document', {text: PAPER}], ['a transcript', {name: 'talk.srt', text: TALK}]]) {
  test(`Alt+Left and Alt+Right walk every jump by key, back and forward, on ${kind} page`, async ({page}) => {
    const errors = watch(page);
    await open(page, made);
    const places = [await at(page)];
    for (let step = 0; step < 3; step += 1) places.push(await press(page, 'Alt+ArrowDown'));
    expect(places[1]).toBeGreaterThan(places[0]);
    expect(places[3]).toBeGreaterThan(places[1]);
    // Back over each jump, one by one, and no press beyond the first place moves or leaves the page.
    for (const want of [places[2], places[1], places[0], places[0]]) near(await press(page, 'Alt+ArrowLeft'), want);
    for (const want of [places[1], places[2], places[3], places[3]]) near(await press(page, 'Alt+ArrowRight'), want);
    near(await press(page, 'Alt+Backspace'), places[2]);
    // A new jump after going back drops the way forward.
    const branch = await press(page, 'Alt+ArrowUp');
    near(await press(page, 'Alt+ArrowRight'), branch);
    near(await press(page, 'Alt+ArrowLeft'), places[2]);
    // Moving by keys alone shows no button.
    await expect(page.locator('.app-back')).toBeHidden();
    await expect(page.locator('.app-forward')).toBeHidden();
    expect(errors).toEqual([]);
  });
}

test('Alt+Down at the top goes to the first stop, and Alt+Up from it to the very top', async ({page}) => {
  await open(page);
  const first = await press(page, 'Alt+ArrowDown');
  expect(first).toBeGreaterThan(0);
  await expect(page.locator('.route-stop.here')).toHaveCount(1);
  expect(await page.locator('.route-stop').first().getAttribute('class')).toContain('here');
  expect(await press(page, 'Alt+ArrowUp')).toBe(0);
});

test('Alt+Down starts from where the page stands after scrolling by the keyboard', async ({page}) => {
  await open(page, {name: 'talk.srt', text: TALK});
  const first = await press(page, 'Alt+ArrowDown');
  await press(page, 'Alt+ArrowDown');
  await page.evaluate(() => document.activeElement.blur());
  await press(page, 'Home');
  near(await press(page, 'Alt+ArrowDown'), first);
});

test('clicks in the route and in the text are steps; the buttons walk them both ways', async ({page}) => {
  const errors = watch(page);
  await open(page);
  const top = await at(page);
  await page.locator('.route-link').nth(1).click();
  const stop = await rest(page);
  await page.locator('#source-browser').evaluate(node => { node.open = true; });
  await page.locator('#source-search').fill('warm bean');
  const before = await rest(page);
  await page.locator('.source-found').first().evaluate(node => node.click());
  const found = await rest(page);
  const back = page.locator('.app-back'), forward = page.locator('.app-forward');
  await expect(back).toBeVisible();
  await expect(forward).toBeDisabled();
  await expect(page.locator('.route-back')).toBeHidden();
  await back.click();
  near(await rest(page), before);
  await back.click();
  near(await rest(page), top);
  // At the first place the pair stays where it is; only Back is dimmed.
  await expect(back).toBeDisabled();
  await forward.click();
  await rest(page);
  await forward.click();
  near(await rest(page), found);
  await expect(forward).toBeDisabled();
  expect(stop).toBeGreaterThan(top);
  expect(errors).toEqual([]);
});

test('a citation that keeps the text in place leaves no empty step behind', async ({page}) => {
  await open(page);
  await page.locator('#source-browser').evaluate(node => { node.open = true; });
  await page.locator('#source-search').fill('warm bean');
  await page.locator('.source-found').first().evaluate(node => node.click());
  await rest(page);
  await page.evaluate(() => scrollTo({top: 700, behavior: 'instant'}));
  const reading = await rest(page);
  for (let press = 0; press < 3; press += 1) {
    await page.locator('#chapter-notes .note-quotes button.source-link').first().evaluate(node => node.click());
    near(await rest(page), reading);
  }
  await page.locator('.app-back').click();
  expect(Math.abs(await rest(page) - reading)).toBeGreaterThan(40);
});

test('in the app window Alt+Left and Alt+Right walk the places and never leave the piece', async ({page}) => {
  const errors = watch(page);
  await page.setViewportSize({width: 1400, height: 800});
  const id = await makePiece(page, {text: PAPER});
  await page.goto('/');
  await page.evaluate(id => openPage(id), id);
  const frame = page.frameLocator('#reader-frame');
  await expect(frame.locator('.route-stop').first()).toHaveClass(/here/);
  const inFrame = () => frame.locator('html').evaluate(() => Math.round(scrollY));
  const outside = () => page.evaluate(() => { document.body.tabIndex = -1; document.body.focus(); });
  await outside();
  await page.keyboard.press('Alt+ArrowDown');
  await expect.poll(inFrame).toBeGreaterThan(0);
  const stop = await inFrame();
  await outside();
  await page.keyboard.press('Alt+ArrowLeft');
  await expect.poll(inFrame).toBe(0);
  await outside();
  await page.keyboard.press('Alt+ArrowLeft');
  await page.keyboard.press('Alt+ArrowRight');
  await expect.poll(inFrame).toBe(stop);
  await expect(page.locator('#view-reader')).toBeVisible();
  expect(errors).toEqual([]);
});

test('the pair is part of the route and covers no text, wide and narrow, and pointing at it moves nothing', async ({page}) => {
  await open(page);
  await page.locator('.route-link').nth(1).click();
  await rest(page);
  await page.locator('#source-browser').evaluate(node => { node.open = true; });
  await page.locator('#source-search').fill('warm bean');
  await page.locator('.source-found').first().evaluate(node => node.click());
  await rest(page);
  const box = selector => page.locator(selector).boundingBox();
  const inside = (part, whole) => part.x >= whole.x && part.x + part.width <= whole.x + whole.width;
  for (const width of [1400, 900, 420]) {
    await page.setViewportSize({width, height: 800});
    await rest(page);
    const whole = await box(width > 1100 ? '.route' : '.route-bar');
    const before = [await box('.app-back'), await box('.app-forward')];
    for (const part of before) expect(inside(part, whole)).toBe(true);
    await page.locator('.app-back').hover();
    expect([await box('.app-back'), await box('.app-forward')]).toEqual(before);
    if (width <= 1100) {
      const name = await box('.route-now');
      expect(name.x + name.width).toBeLessThanOrEqual(before[0].x);
      expect(before[1].x + before[1].width).toBeLessThanOrEqual((await box('.route-count')).x);
    }
  }
});

