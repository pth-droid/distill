// Change back-and-forth reading (step 1): a move that leaves the place being read keeps that place, and one button brings the person
// back to the same thing at the same height. The move that keeps a place is a link in the text that jumps to a passage of the full text
// (a hit of the search here); moving along the route keeps nothing.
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
/** Leaves the place by a link in the text: a hit of the search of the full text. A click from the script, because a real click would first
 *  scroll the found line into view, and that moves the place being read. `where` is the page, or the frame of the app. */
async function jumpAway(where) {
  await where.locator('#source-browser').evaluate(node => { node.open = true; });
  await where.locator('#source-search').fill('warm bean');
  await where.locator('.source-found').first().evaluate(node => node.click());
}
const settle = page => page.waitForTimeout(700);

test('moving along the route keeps no place and shows no button', async ({page}) => {
  await open(page);
  await page.locator('.route-link').nth(2).click();
  await settle(page);
  await page.locator('.route-link').nth(4).click();
  await settle(page);
  await page.keyboard.press('Alt+ArrowUp');
  await settle(page);
  await expect(back(page)).toBeHidden();
});

test('a link that jumps to the full text shows the button, and the button brings the same place back', async ({page}) => {
  const errors = watch(page);
  await open(page);
  await page.locator('.route-link').nth(2).click();
  await settle(page);
  await page.mouse.move(700, 500);
  await page.mouse.wheel(0, 300);
  await settle(page);
  const before = await reading(page);
  await expect(back(page)).toBeHidden();
  await jumpAway(page);
  await settle(page);
  await expect(back(page)).toBeVisible();
  expect((await reading(page)).text).not.toBe(before.text);
  await back(page).click();
  const after = await reading(page);
  expect(after.text).toBe(before.text);
  expect(Math.abs(after.top - before.top)).toBeLessThanOrEqual(2);
  await expect(back(page)).toBeHidden();
  expect(errors).toEqual([]);
});

test('the button is short, shows the key only on hover or focus, and follows the key that is set', async ({page}) => {
  await open(page);
  await jumpAway(page);
  await expect(back(page)).toBeVisible();
  await expect(back(page)).toContainText('Back');
  // The key is in the button but stays hidden until the mouse is over it.
  await expect(back(page).locator('.route-back-key')).toHaveText('Alt+Backspace');
  await expect(back(page).locator('.route-back-key')).toBeHidden();
  await back(page).hover();
  await expect(back(page).locator('.route-back-key')).toBeVisible();
  await page.mouse.move(5, 5);
  await expect(back(page).locator('.route-back-key')).toBeHidden();
  await expect(back(page)).toHaveAttribute('aria-label', /Back to where I was reading/);
  const box = await back(page).boundingBox();
  expect(box.height).toBeLessThanOrEqual(40);
  expect(box.width).toBeLessThanOrEqual(120);
});

test('scrolling back to the place by hand removes the button', async ({page}) => {
  await open(page);
  await page.locator('.route-link').nth(3).click();
  await settle(page);
  await jumpAway(page);
  await expect(back(page)).toBeVisible();
  // By hand: back to where the reading was.
  await page.locator('.route-link').nth(3).click();
  await expect(back(page)).toBeHidden({timeout: 5000});
});

test('on a phone-sized window the button fits, has no key beside it, and works by keyboard', async ({page}) => {
  await open(page, 375);
  await jumpAway(page);
  await expect(back(page)).toBeVisible();
  const box = await back(page).boundingBox();
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(375);
  await expect(back(page).locator('.route-back-key')).toBeHidden();
  await back(page).focus();
  await page.keyboard.press('Enter');
  await expect(back(page)).toBeHidden();
  await expect(page.locator('#route-status, [role=status]').first()).toContainText(/Back at the place/);
});

test('Alt+Backspace goes back, and does nothing when there is no place to go back to', async ({page}) => {
  await open(page);
  await page.keyboard.press('Alt+Backspace');
  await expect(back(page)).toBeHidden();
  await page.locator('.route-link').nth(1).click();
  await settle(page);
  const before = await reading(page);
  await jumpAway(page);
  await expect(back(page)).toBeVisible();
  await page.keyboard.press('Alt+Backspace');
  const after = await reading(page);
  expect(after.text).toBe(before.text);
  expect(Math.abs(after.top - before.top)).toBeLessThanOrEqual(2);
  await expect(back(page)).toBeHidden();
  await page.keyboard.press('Alt+Backspace');
  await expect(back(page)).toBeHidden();
});

test('the shortcut can be changed in the settings and the page hears it, with the focus in the page or outside it', async ({page}) => {
  await page.setViewportSize({width: 1400, height: 800});
  const id = await makePiece(page, {text: PAPER});
  await page.goto('/#settings/keys');
  await expect(page.locator('#key-back')).toHaveText('Alt+Backspace');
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
  await settle(page);
  await jumpAway(frame);
  await expect(frame.locator('.route-back')).toBeVisible();
  await expect(frame.locator('.route-back .route-back-key')).toHaveText('Alt+A');  // in the button; shown on hover
  // Alt+Backspace no longer does it; Alt+A does, with the focus in the page.
  await page.keyboard.press('Alt+Backspace');
  await expect(frame.locator('.route-back')).toBeVisible();
  await page.keyboard.press('Alt+a');
  await expect(frame.locator('.route-back')).toBeHidden();
  // With the focus in the window of the app, outside the frame.
  await jumpAway(frame);
  await expect(frame.locator('.route-back')).toBeVisible();
  await page.evaluate(() => { document.body.tabIndex = -1; document.body.focus(); });
  expect(await page.evaluate(() => document.activeElement === document.body)).toBe(true);
  await page.keyboard.press('Alt+a');
  await expect(frame.locator('.route-back')).toBeHidden();
  // Reset.
  await page.evaluate(() => setKey('back', KEY_DEFAULTS.back));
});

test('Alt+Down and Alt+Up move between sections, Alt+F searches, and none of them shows the button', async ({page}) => {
  await open(page);
  const here = () => page.locator('.route-stop.here>.route-link .route-name').textContent();
  const first = await here();
  await page.keyboard.press('Alt+ArrowDown');
  await expect.poll(here).not.toBe(first);
  const second = await here();
  await page.keyboard.press('Alt+ArrowUp');
  await expect.poll(here).toBe(first);
  expect(second).not.toBe(first);
  await page.keyboard.press('Alt+f');
  await expect(page.locator('#source-search')).toBeFocused();
  // Typing in the search box is not touched by plain letters.
  await page.keyboard.type('bean');
  await expect(page.locator('#source-search')).toHaveValue('bean');
  await expect(back(page)).toBeHidden();
});

test('settings: the new shortcuts are listed, and one key cannot be given twice', async ({page}) => {
  await page.goto('/#settings/keys');
  await expect(page.locator('#key-next')).toHaveText('Alt+Down');
  await expect(page.locator('#key-prev')).toHaveText('Alt+Up');
  await expect(page.locator('#key-search')).toHaveText('Alt+F');
  await page.locator('#key-next').click();
  await page.keyboard.press('Alt+ArrowUp');
  await expect(page.locator('#key-next-hint')).toContainText('already used');
  await page.keyboard.press('Escape');
  await expect(page.locator('#key-next')).toHaveText('Alt+Down');
});

test('the shortcuts stay silent while a person types in the search box', async ({page}) => {
  await open(page);
  await jumpAway(page);
  await expect(back(page)).toBeVisible();
  await page.locator('#source-search').focus();
  await page.keyboard.press('Alt+Backspace');
  await expect(back(page)).toBeVisible();
  await page.locator('#source-search').evaluate(node => node.blur());
  await page.keyboard.press('Alt+Backspace');
  await expect(back(page)).toBeHidden();
});

test('the right Alt key (AltGr: Ctrl+Alt with the AltGraph state) counts as Alt in the page', async ({page}) => {
  await open(page);
  await jumpAway(page);
  await expect(back(page)).toBeVisible();
  const graph = await page.evaluate(() => {
    const event = new KeyboardEvent('keydown', {code: 'Backspace', key: 'Backspace', ctrlKey: true, altKey: true, modifierAltGraph: true, bubbles: true, cancelable: true});
    document.body.dispatchEvent(event);
    return {graph: event.getModifierState('AltGraph'), prevented: event.defaultPrevented};
  });
  expect(graph).toEqual({graph: true, prevented: true});
  // A plain Ctrl+Alt (no AltGraph state) is not the shortcut.
  await jumpAway(page);
  const plain = await page.evaluate(() => {
    const event = new KeyboardEvent('keydown', {code: 'Backspace', key: 'Backspace', ctrlKey: true, altKey: true, bubbles: true, cancelable: true});
    document.body.dispatchEvent(event);
    return event.defaultPrevented;
  });
  expect(plain).toBe(false);
});

test('the app window loads its shortcut script without an error, and the shortcuts reach the page from outside the frame', async ({page}) => {
  const errors = watch(page);
  await page.setViewportSize({width: 1400, height: 800});
  const id = await makePiece(page, {text: PAPER});
  await page.goto('/');
  await page.evaluate(id => openPage(id), id);
  const frame = page.frameLocator('#reader-frame');
  await expect(frame.locator('.route-stop').first()).toHaveClass(/here/);
  // A script that fails to parse (a name that app.js already uses) would leave these undefined.
  expect(await page.evaluate(() => typeof keys + typeof KEY_ACTIONS)).toBe('objectobject');
  await jumpAway(frame);
  await expect(frame.locator('.route-back')).toBeVisible();
  await page.evaluate(() => { document.body.tabIndex = -1; document.body.focus(); });
  await page.keyboard.press('Alt+Backspace');
  await expect(frame.locator('.route-back')).toBeHidden();
  expect(errors).toEqual([]);
});

test('Alt+Down and Alt+Up still move between sections from the search box', async ({page}) => {
  await open(page);
  const here = () => page.locator('.route-stop.here>.route-link .route-name').textContent();
  const first = await here();
  await page.keyboard.press('Alt+f');
  await expect(page.locator('#source-search')).toBeFocused();
  await page.locator('.route-link').nth(1).click();
  await expect.poll(here).not.toBe(first);
  const second = await here();
  await page.locator('#source-search').evaluate(node => node.focus({preventScroll: true}));
  await page.keyboard.press('Alt+ArrowDown');
  await expect.poll(here).not.toBe(second);
});
