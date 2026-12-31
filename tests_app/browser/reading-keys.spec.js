// Change back-and-forth reading: a page made from a transcript has the reading shortcuts too. The app adds them when it shows the
// page (renderer::for_reading), so a page made before them has them without being made again.
const {test, expect} = require('@playwright/test');
const {makePiece, removeMade, watch} = require('./document-tools');

const clock = seconds => `00:${String(Math.floor(seconds / 60)).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')},000`;
const TALK = Array.from({length: 240}, (_, at) => `${at + 1}\n${clock(at * 5)} --> ${clock(at * 5 + 4)}\nCue ${at + 1}: a warm bean loses water while the drum turns and the air grows warm.`).join('\n\n');
test.afterEach(({page}) => removeMade(page));

const back = where => where.locator('.app-back');
const make = page => makePiece(page, {name: 'talk.srt', text: TALK});
async function open(page) {
  await page.setViewportSize({width: 1400, height: 800});
  const id = await make(page);
  await page.goto(`/api/generations/${id}/page/reading`);
  await expect(page.locator('.chapter-note').first()).toBeVisible();
}
const scrolled = page => page.evaluate(() => Math.round(scrollY));
/** Waits until a smooth scroll has ended. */
async function still(page) {
  let before = -1;
  await expect.poll(async () => { const now = await scrolled(page), same = now === before; before = now; return same; }, {intervals: [250]}).toBe(true);
  return before;
}

test('Alt+Down and Alt+Up move between the sections of a transcript page, also from the search box', async ({page}) => {
  const errors = watch(page);
  await open(page);
  const top = await still(page);
  await page.keyboard.press('Alt+ArrowDown');
  const first = await still(page);
  expect(first).toBeGreaterThan(top);
  await page.keyboard.press('Alt+ArrowDown');
  const second = await still(page);
  expect(second).toBeGreaterThan(first);
  await page.keyboard.press('Alt+ArrowUp');
  expect(await still(page)).toBe(first);
  await page.keyboard.press('Alt+f');
  await expect(page.locator('#source-search')).toBeFocused();
  const atSearch = await still(page);
  await page.keyboard.press('Alt+ArrowUp');
  expect(await still(page)).toBeLessThan(atSearch);
  await expect(back(page)).toBeHidden();
  expect(errors).toEqual([]);
});

test('a citation that jumps to the transcript can be come back from with the button and with Alt+Backspace', async ({page}) => {
  const errors = watch(page);
  await open(page);
  // A time in the chapter notes opens the words beside the text (one-layout.spec.js); one above them leads to the transcript.
  const citation = page.locator('.conclusion .inline-citation').first();
  for (const way of ['button', 'key']) {
    await citation.evaluate(node => node.scrollIntoView({block: 'center', behavior: 'instant'}));
    const height = () => citation.evaluate(node => Math.round(node.getBoundingClientRect().top));
    const before = await height();
    await expect(back(page)).toBeDisabled();
    await citation.click();
    await still(page);
    await expect(back(page)).toBeEnabled();
    if (way === 'button') await back(page).click(); else await page.keyboard.press('Alt+Backspace');
    expect(Math.abs(await height() - before)).toBeLessThanOrEqual(2);
    await expect(back(page)).toBeDisabled();
  }
  expect(errors).toEqual([]);
});

test('in the app window the keys reach a transcript page from outside the frame, and follow the settings', async ({page}) => {
  const errors = watch(page);
  await page.setViewportSize({width: 1400, height: 800});
  const id = await make(page);
  await page.goto('/#settings/keys');
  await page.locator('#key-next').click();
  await page.keyboard.press('Alt+n');
  await page.evaluate(id => openPage(id), id);
  const frame = page.frameLocator('#reader-frame');
  await expect(frame.locator('.chapter-note').first()).toBeVisible();
  const inFrame = () => frame.locator('html').evaluate(() => Math.round(scrollY));
  const top = await inFrame();
  await page.evaluate(() => { document.body.tabIndex = -1; document.body.focus(); });
  await page.keyboard.press('Alt+n');
  await expect.poll(inFrame).toBeGreaterThan(top);
  await page.evaluate(() => setKey('next', KEY_DEFAULTS.next));
  expect(errors).toEqual([]);
});
