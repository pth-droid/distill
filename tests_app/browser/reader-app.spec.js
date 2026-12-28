// Change reader-design-fixes: what a person meets when the app shows a page or a deck.
// Back and reload keep the person in the piece; the search forgets no accent and keeps its hits; the top of a page is short;
// a zoomed or small window shows the text. The saved and exported files stay as they were.
const {test, expect} = require('@playwright/test');
const {makePiece, removeMade, watch} = require('./document-tools');

const clock = seconds => `00:${String(Math.floor(seconds / 60)).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')},000`;
const TALK = Array.from({length: 60}, (_, at) => `${at + 1}\n${clock(at * 5)} --> ${clock(at * 5 + 4)}\nCue ${at + 1}: a warm bean loses water while the drum turns.`).join('\n\n');

const digests = [];
async function digestPiece(page) {
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const id = await page.evaluate(async () => (await (await fetch('/api/_test/digest-piece', {method: 'POST', headers: {'x-distill': token, 'Content-Type': 'application/json'}, body: JSON.stringify({digest: 'whole'})})).json()).generation_id);
  expect(id).toBeTruthy();
  digests.push(id);
  return id;
}
async function deck(page) {
  const title = `Reader app deck ${Date.now()}`;
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.getByRole('button', {name: 'Lecture slides', exact: true}).click();
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles({name: 'deck.srt', mimeType: 'text/plain', buffer: Buffer.from(`1\n00:00:10,000 --> 00:00:15,000\nHeat changes reaction speed (${title}).\n\n2\n00:01:20,000 --> 00:01:25,000\nDevelopment time changes aroma.\n`)});
  await page.locator('#import-title').fill(title);
  await page.getByRole('button', {name: 'Create lecture slides'}).click();
  await expect(page.locator('#job-detail')).toContainText('Your lecture slides are ready.', {timeout: 20000});
  const library = await (await page.request.get('/api/library')).json();
  return library.generations.find(item => item.title === title || item.metadata?.title === title).id;
}
test.afterEach(async ({page}) => {
  await removeMade(page);
  if (!digests.length) return;
  await page.goto('/#new');
  await page.evaluate(async ids => { for (const id of ids) await fetch(`/api/generations/${id}`, {method: 'DELETE', headers: {'x-distill': token}}); }, digests.splice(0));
});

/** Opens a piece as a person does: from the Library. */
async function fromLibrary(page, id) {
  await page.locator('.nav-item[data-view="library"]').click();
  await page.locator(`#view-library [data-open="${id}"]`).first().click();
  await expect(page.locator('#view-reader')).toBeVisible();
}
const inFrame = page => page.frameLocator('#reader-frame');

test('Back returns to the Library and Forward to the page; a reload keeps the page', async ({page}) => {
  const errors = watch(page);
  const id = await digestPiece(page);
  await fromLibrary(page, id);
  await expect(page).toHaveURL(new RegExp(`#reader/${id}$`));
  const title = await page.locator('#reader-title').textContent();
  await expect(inFrame(page).locator('h1')).toBeVisible();
  await page.reload();
  await expect(page.locator('#view-reader')).toBeVisible();
  await expect(page.locator('#reader-title')).toHaveText(title);
  await expect(inFrame(page).locator('h1')).toBeVisible();
  await page.goBack();
  await expect(page.locator('#view-library')).toBeVisible();
  await page.goForward();
  await expect(page.locator('#view-reader')).toBeVisible();
  await expect(inFrame(page).locator('h1')).toBeVisible();
  expect(errors).toEqual([]);
});

test('after a second piece, one Back goes to the Library: the frame adds no step of its own', async ({page}) => {
  const first = await digestPiece(page), second = await makePiece(page, {name: 'talk.srt', text: TALK});
  await page.reload();
  await fromLibrary(page, first);
  await expect(inFrame(page).locator('h1')).toBeVisible();
  await fromLibrary(page, second);
  await expect(inFrame(page).locator('h1')).toBeVisible();
  await page.goBack();
  await expect(page.locator('#view-library')).toBeVisible();
  await page.goBack();
  await expect(page.locator('#view-reader')).toBeVisible();
  await expect(page).toHaveURL(new RegExp(`#reader/${first}$`));
});

test('a reload keeps a deck, and Back leaves it for the Library', async ({page}) => {
  const id = await deck(page);
  await fromLibrary(page, id);
  await expect(page).toHaveURL(new RegExp(`#reader/${id}$`));
  await expect(inFrame(page).locator('#counter')).toHaveText(/^1 \//);
  await inFrame(page).locator('body').press('ArrowRight');
  await expect(inFrame(page).locator('#counter')).toHaveText(/^2 \//);
  // The deck tells the app its slide with a message: the reload waits until the app has it.
  await expect.poll(() => page.evaluate(() => sessionStorage.getItem('distill-slide'))).toContain(',2]');
  await page.reload();
  await expect(page.locator('#view-reader')).toBeVisible();
  await expect(inFrame(page).locator('#counter')).toHaveText(/^2 \//);
  // Editing and leaving the editor load the frame again: neither is a step of Back.
  await page.locator('#reader-edit').click();
  await expect(inFrame(page).locator('html')).toHaveClass(/editing/);
  await page.locator('#edit-cancel').click();
  await expect(inFrame(page).locator('html')).not.toHaveClass(/editing/);
  await expect(page).toHaveURL(new RegExp(`#reader/${id}$`));
  await page.goBack();
  await expect(page.locator('#view-library')).toBeVisible();
  await page.evaluate(id => fetch(`/api/generations/${id}`, {method: 'DELETE', headers: {'x-distill': token}}), id);
});

test('an address of a piece that is gone shows the Library', async ({page}) => {
  await page.goto('/#reader/0000000000000000000000000000dead');
  await expect(page.locator('#view-library')).toBeVisible();
  await expect(page).toHaveURL(/#library$/);
});

test('the search needs no accents, finds ideas and source text, and keeps its hits after a jump', async ({page}) => {
  const errors = watch(page);
  await page.setViewportSize({width: 1400, height: 800});
  await page.goto(`/api/generations/${await digestPiece(page)}/page/reading`);
  const search = page.locator('#source-search'), hits = page.locator('.app-hit');
  await page.locator('#source-browser').evaluate(node => { node.open = true; });
  await search.fill('xoài');
  await expect(hits.first()).toBeVisible();
  const accented = await hits.count();
  await search.fill('xoai');
  await expect(hits).toHaveCount(accented);
  await expect(hits.first().locator('mark')).toHaveText(/xoài/i);
  await hits.first().click();
  await expect(page.locator('.app-found')).toBeInViewport();
  await expect(search).toHaveValue('xoai');
  await expect(hits).toHaveCount(accented);
  const back = page.locator('.app-search-return');
  await expect(back).toBeVisible();
  await back.click();
  await expect(hits.first()).toBeInViewport();
  await expect(hits.first()).toBeFocused();
  await expect(back).toBeHidden();
  // The page's own search of the source text stays. A jump from one of its results keeps what was typed.
  await search.fill('mango');
  await expect(page.locator('.app-hits-group').first()).toBeVisible();
  const passage = page.locator('.source-found').first();
  await passage.click();
  await expect(search).not.toBeInViewport();
  await search.scrollIntoViewIfNeeded();
  await expect(search).toHaveValue('mango');
  await expect(page.locator('.source-found').first()).toBeVisible();
  await search.fill('zzzzqq');
  await expect(hits).toHaveCount(0);
  await expect(page.locator('.app-hits')).toContainText('zzzzqq');
  await search.fill('');
  await expect(page.locator('.app-hits')).toBeHidden();
  expect(errors).toEqual([]);
});

test('the top of a page is short in the app, and the saved page is as it was', async ({page}) => {
  const errors = watch(page);
  await page.setViewportSize({width: 1200, height: 700});
  const id = await digestPiece(page);
  await page.goto(`/api/generations/${id}/page/reading`);
  await expect(page.locator('.reader-header')).toBeHidden();
  await expect(page.locator('footer #print-button')).toBeVisible();
  const full = page.locator('details.app-conclusion');
  await expect(full).not.toHaveAttribute('open', '');
  await expect(full.locator('.conclusion')).toBeHidden();
  await expect(page.locator('.chapter-note .stop-answer').first()).toBeInViewport();
  await full.locator('summary').click();
  await expect(full.locator('.conclusion')).toBeVisible();
  await page.goto(`/api/generations/${id}/page`);
  await expect(page.locator('.reader-header')).toBeVisible();
  await expect(page.locator('#overview > .conclusion')).toBeVisible();
  await expect(page.locator('.app-conclusion')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('a window at 200% zoom gives the text the screen, and the actions stay within reach', async ({page}) => {
  const id = await digestPiece(page);
  await page.setViewportSize({width: 1280, height: 800});
  await fromLibrary(page, id);
  await page.setViewportSize({width: 640, height: 400});
  await expect(inFrame(page).locator('h1')).toBeVisible();
  const box = await page.locator('#reader-frame').boundingBox();
  expect(box.y).toBeLessThan(90);
  expect(box.y + box.height).toBeLessThanOrEqual(401);
  await expect(page.locator('.rail-nav')).toBeHidden();
  await expect(page.locator('#reader-export')).toBeHidden();
  await page.locator('#reader-more').click();
  await expect(page.locator('#reader-export')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator('#reader-export')).toBeHidden();
  // The light and dark switch of the hidden rail is in the same menu.
  const theme = () => page.evaluate(() => document.documentElement.dataset.theme);
  const before = await theme();
  await page.locator('#reader-more').click();
  await page.locator('#reader-theme').click();
  await expect.poll(theme).not.toBe(before);
  await page.locator('#view-reader .back').click();
  await expect(page.locator('.rail-nav')).toBeVisible();
  await page.setViewportSize({width: 1280, height: 800});
  await fromLibrary(page, id);
  await expect(page.locator('#reader-export')).toBeVisible();
  await expect(page.locator('#reader-more')).toBeHidden();
});
