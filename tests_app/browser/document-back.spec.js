// Change back-and-forth reading (step 1): a move that leaves the place being read keeps that place, and one button brings the person
// back to the same thing at the same height. The moves here: a stop of the route, and a passage of the full text.
const {test, expect} = require('@playwright/test');
const {long, makePiece, removeMade, watch} = require('./document-tools');

const PAPER = [
  '# Heat and water in roasted beans', '## Abstract', long('The first bean', 6), '## 1. Introduction', long('A dry bean', 14),
  '## 2. Methods', long('A weighed bean', 14), '## 3. Results', long('A warm bean', 24), '## 4. Conclusions', 'A bean loses water in a warm drum.',
].join('\n\n');
test.afterEach(({page}) => removeMade(page));

const back = page => page.locator('.route-back');
/** The thing at the reading line, as the page itself takes it, with its height on the screen. */
const reading = page => page.evaluate(() => {
  const column = document.querySelector('.route-column').getBoundingClientRect();
  const node = document.elementFromPoint(column.left + Math.min(column.width / 2, 300), innerHeight / 3);
  return {text: (node.textContent || '').trim().slice(0, 60), top: Math.round(node.getBoundingClientRect().top)};
});
async function open(page, width = 1400) {
  await page.setViewportSize({width, height: 800});
  const id = await makePiece(page, {text: PAPER});
  await page.goto(`/api/generations/${id}/page`);
  await expect(page.locator('.route-stop')).toHaveCount(5);
}
const scrollSettled = async page => { await page.waitForTimeout(700); };

test('a move in the route can be undone with the button, to the same place', async ({page}) => {
  const errors = watch(page);
  await open(page);
  await expect(back(page)).toBeHidden();
  await page.locator('.route-link').nth(2).click();
  await scrollSettled(page);
  await page.mouse.move(700, 500);
  await page.mouse.wheel(0, 300);
  await scrollSettled(page);
  const before = await reading(page);
  await page.locator('.route-link').nth(4).click();
  await scrollSettled(page);
  await expect(back(page)).toBeVisible();
  expect((await reading(page)).text).not.toBe(before.text);
  await back(page).click();
  const after = await reading(page);
  expect(after.text).toBe(before.text);
  expect(Math.abs(after.top - before.top)).toBeLessThanOrEqual(2);
  await expect(back(page)).toBeHidden();
  await expect(page.locator('.route-stop.here')).toHaveCount(1);
  expect(errors).toEqual([]);
});

test('a passage of the full text can be left and come back from', async ({page}) => {
  const errors = watch(page);
  await open(page);
  await page.locator('.route-link').nth(1).click();
  await scrollSettled(page);
  const before = await reading(page);
  await page.locator('#source-browser').evaluate(node => { node.open = true; });
  await page.locator('#source-search').fill('warm bean');
  await page.locator('.source-found').first().click();
  await scrollSettled(page);
  await expect(back(page)).toBeVisible();
  await back(page).click();
  const after = await reading(page);
  expect(after.text).toBe(before.text);
  expect(Math.abs(after.top - before.top)).toBeLessThanOrEqual(2);
  expect(errors).toEqual([]);
});

test('arrow keys in the route are one trip, and scrolling back by hand removes the button', async ({page}) => {
  await open(page);
  await page.locator('.route-link').first().focus();
  const start = await reading(page);
  for (let turn = 0; turn < 3; turn++) await page.keyboard.press('ArrowDown');
  await scrollSettled(page);
  await expect(back(page)).toBeVisible();
  await back(page).click();
  expect((await reading(page)).text).toBe(start.text);
  await expect(back(page)).toBeHidden();
  // By hand: go away, then scroll back to where it was.
  await page.locator('.route-link').nth(3).click();
  await scrollSettled(page);
  await expect(back(page)).toBeVisible();
  await page.evaluate(() => scrollTo({top: 0, behavior: 'instant'}));
  await expect(back(page)).toBeHidden();
});

test('the button is reachable by keyboard and works on a phone-sized window', async ({page}) => {
  await open(page, 375);
  await page.locator('.route-bar').click();
  await page.locator('.route-link').nth(3).click();
  await scrollSettled(page);
  const box = await back(page).boundingBox();
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(375);
  await back(page).focus();
  await page.keyboard.press('Enter');
  await expect(back(page)).toBeHidden();
  await expect(page.locator('#route-status, [role=status]').first()).toContainText(/Back at the place/);
});

test('Alt+B goes back, and does nothing when there is no place to go back to', async ({page}) => {
  await open(page);
  await page.keyboard.press('Alt+b');
  await expect(back(page)).toBeHidden();
  await page.locator('.route-link').nth(1).click();
  await scrollSettled(page);
  const before = await reading(page);
  await page.locator('.route-link').nth(4).click();
  await scrollSettled(page);
  await expect(back(page)).toBeVisible();
  await page.keyboard.press('Alt+b');
  const after = await reading(page);
  expect(after.text).toBe(before.text);
  expect(Math.abs(after.top - before.top)).toBeLessThanOrEqual(2);
  await expect(back(page)).toBeHidden();
});

test('the shortcut can be changed in the settings and the page hears it, with the focus in the page or outside it', async ({page}) => {
  await page.setViewportSize({width: 1400, height: 800});
  const id = await makePiece(page, {text: PAPER});
  await page.goto('/#settings/keys');
  await expect(page.locator('#key-back')).toHaveText('Alt+B');
  await page.locator('#key-back').click();
  await page.keyboard.press('Alt+a');
  await expect(page.locator('#key-back')).toHaveText('Alt+A');
  // A key that Windows or the browser uses, or a bare letter, is refused and the old one stays.
  await page.locator('#key-back').click();
  await page.keyboard.press('Alt+ArrowLeft');
  await expect(page.locator('#key-back-hint')).toContainText('cannot be used');
  await page.keyboard.press('x');
  await expect(page.locator('#key-back-hint')).toContainText('cannot be used');
  await page.keyboard.press('Escape');
  await expect(page.locator('#key-back')).toHaveText('Alt+A');
  await page.evaluate(id => openPage(id), id);
  const frame = page.frameLocator('#reader-frame');
  await expect(frame.locator('.route-stop').first()).toHaveClass(/here/);
  await frame.locator('.route-link').nth(1).click();
  await page.waitForTimeout(700);
  await frame.locator('.route-link').nth(4).click();
  await page.waitForTimeout(700);
  await expect(frame.locator('.route-back')).toBeVisible();
  await expect(frame.locator('.route-back')).toHaveAttribute('title', /Alt\+A/);
  // Alt+B no longer does it; Alt+A does, with the focus in the page.
  await page.keyboard.press('Alt+b');
  await expect(frame.locator('.route-back')).toBeVisible();
  await page.keyboard.press('Alt+a');
  await expect(frame.locator('.route-back')).toBeHidden();
  // With the focus in the window of the app, outside the frame.
  await frame.locator('.route-link').nth(4).click();
  await page.waitForTimeout(700);
  await expect(frame.locator('.route-back')).toBeVisible();
  await page.locator('#reader-frame').evaluate(node => { node.blur(); document.body.focus(); });
  await page.keyboard.press('Alt+a');
  await expect(frame.locator('.route-back')).toBeHidden();
  // Reset.
  await page.evaluate(() => setBackKey(BACK_DEFAULT));
});
