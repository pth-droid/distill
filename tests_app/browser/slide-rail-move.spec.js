const {test, expect} = require('@playwright/test');

// Slide rail move (docs/changes/slide-rail-move.md): a structure edit swaps in the new edit page without a flash, and a
// grip on each content slide in the rail moves it by drag or by keyboard.
const srt = '1\n00:00:10,000 --> 00:00:15,000\nHeating affects reaction speed.\n\n2\n00:01:20,000 --> 00:01:25,000\nDevelopment time changes aroma.\n';

async function makeDeck(page, label) {
  const title = `${label} ${Date.now()}`;
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.getByRole('button', {name: 'Lecture slides', exact: true}).click();
  await page.getByRole('button', {name: 'Transcript file', exact: true}).click();
  await page.locator('#source-file').setInputFiles({name: 'deck.srt', mimeType: 'text/plain', buffer: Buffer.from(srt.replace('Heating', `Heating (${title})`))});
  await page.locator('#import-title').fill(title);
  await page.getByRole('button', {name: 'Create lecture slides'}).click();
  await expect(page.locator('#job-detail')).toContainText('Your lecture slides are ready.', {timeout: 20000});
  await page.getByRole('button', {name: 'Present lecture slides'}).click();
  return title;
}

async function openEditor(page, label) {
  await page.setViewportSize({width: 1500, height: 1500});
  await makeDeck(page, label);
  const deck = page.frameLocator('#reader-frame');
  await expect(deck.locator('#counter')).toHaveText(/^1 \//);
  await page.getByRole('button', {name: 'Edit slides'}).click();
  await expect(deck.locator('html')).toHaveClass(/editing/);
  await expect(deck.locator('.rail-slide').first()).toBeVisible();
  return deck;
}

// What the owner sees, sampled at every frame the parent page paints: the element at the middle of the reader area must
// be a reader frame whose page has loaded. A frame whose address just changed, or a new frame that has not loaded yet,
// is the blank or loading page the owner saw as a flash.
async function watchFlash(page) {
  await page.evaluate(() => {
    const wrap = document.querySelector('.frame-wrap');
    const loaded = new WeakSet(wrap.querySelectorAll('iframe'));
    const watch = window.flashWatch = {samples: 0, blank: 0, seen: []};
    document.addEventListener('load', event => { if (event.target.tagName === 'IFRAME') loaded.add(event.target); }, true);
    new MutationObserver(records => {
      for (const record of records) {
        if (record.type === 'attributes') loaded.delete(record.target);
        for (const node of record.addedNodes) if (node.tagName === 'IFRAME' && !node.src) loaded.delete(node);
      }
    }).observe(wrap, {subtree: true, childList: true, attributes: true, attributeFilter: ['src']});
    const sample = () => {
      const box = wrap.getBoundingClientRect(), shown = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
      watch.samples += 1;
      if (!shown || shown.tagName !== 'IFRAME' || !loaded.has(shown)) { watch.blank += 1; watch.seen.push(shown ? shown.tagName : 'nothing'); }
      requestAnimationFrame(sample);
    };
    requestAnimationFrame(sample);
  });
}
const flashes = page => page.evaluate(() => ({samples: window.flashWatch.samples, blank: window.flashWatch.blank}));

// The new edit page answers a little late, so a blank frame between the two pages would be painted many times over.
async function slowEditPage(page, delay = 400) {
  await page.route(/\/slides\/edit\?r=/, async route => { await new Promise(resolve => setTimeout(resolve, delay)); await route.continue(); });
}

test('a structure edit swaps in the new page without a flash: move up, move down, undo, redo', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const deck = await openEditor(page, 'No flash deck');
  const slides = deck.locator('.rail-slide');
  // A new page may still be replacing the first one in the new frame; poll again then.
  const titles = () => slides.locator('.rail-title').allTextContents().catch(() => null);
  const before = await titles();
  expect(before.length).toBeGreaterThanOrEqual(2);
  await slowEditPage(page);
  await watchFlash(page);

  const step = async (tool, order, current) => {
    await deck.locator(`[data-tool="${tool}"]`).click();
    await expect(page.locator('#notice')).toContainText(/Slide moved|Undone|Redone/);
    await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
    await expect(deck.locator('.slide-frame').first()).toBeAttached();
    await expect.poll(titles).toEqual(order);
    await expect(deck.locator('.rail-slide.is-current .rail-title')).toHaveText(current);
    await expect(page.locator('#edit-status')).not.toContainText('still opening');
  };
  const swapped = [before[1], before[0], ...before.slice(2)];
  await slides.nth(1).locator('.rail-open').click();
  await expect(deck.locator('.rail-slide.is-current .rail-title')).toHaveText(before[1]);
  await step('up', swapped, before[1]);
  await step('down', before, before[1]);
  // Undo and redo reopen at the same place in the deck, whichever slide is there now.
  await step('undo', swapped, swapped[1]);
  await step('redo', before, before[1]);

  const seen = await flashes(page);
  expect(seen.samples).toBeGreaterThan(20);
  expect(seen.blank, 'frames painted with a blank or loading reader page').toBe(0);
  // One reader frame is left, it is the one the workspace talks to, and it holds the keyboard focus.
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
  await expect(page.locator('.frame-wrap iframe')).toHaveAttribute('id', 'reader-frame');
  expect(await page.evaluate(() => document.activeElement?.id)).toBe('reader-frame');
  expect(errors).toEqual([]);
});

test('a refused structure edit leaves the old page in place and shows the error', async ({page}) => {
  const deck = await openEditor(page, 'Refused edit deck');
  await page.evaluate(() => { document.getElementById('reader-frame').dataset.mark = 'old'; });
  await watchFlash(page);
  await page.route(/\/slides\/structure$/, route => route.fulfill({status: 409, contentType: 'application/json', body: JSON.stringify({detail: 'These slides changed in another window. Open them again.'})}));
  await deck.locator('.rail-slide').nth(1).locator('.rail-open').click();
  await deck.locator('[data-tool="up"]').click();
  await expect(page.locator('#notice')).toHaveText('These slides changed in another window. Open them again.');
  await expect(page.locator('#notice')).toHaveClass(/error/);
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
  await expect(page.locator('#reader-frame')).toHaveAttribute('data-mark', 'old');
  expect((await flashes(page)).blank).toBe(0);
});

test('the old page cannot change the edit state while the new page loads, and the workspace keeps working after swaps', async ({page}) => {
  // Light theme first: the new page must take it from the workspace through the swap.
  await page.goto('/#new');
  if (await page.evaluate(() => document.documentElement.dataset.theme) !== 'light') await page.locator('#theme-toggle').click();
  const deck = await openEditor(page, 'Stale frame deck');
  let release;
  const held = new Promise(resolve => { release = resolve; });
  await page.route(/\/slides\/edit\?r=/, async route => { await held; await route.continue(); });

  await deck.locator('.rail-slide').nth(1).locator('.rail-open').click();
  await deck.locator('[data-tool="up"]').click();
  await expect(page.locator('#notice')).toContainText('Slide moved');
  // The old page stays on screen while the new one loads, and only the new one is the reader frame.
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(2);
  await expect(page.locator('#reader-frame')).toHaveCount(1);
  const old = page.locator('.frame-wrap iframe:not(#reader-frame)').contentFrame();
  // Typing in the old page reports a change; the workspace must not take it.
  const field = old.locator('.slide-frame.is-current [data-field]').first();
  await field.click();
  await page.keyboard.type(' stale');
  await page.waitForTimeout(400);
  await expect(page.locator('#edit-status')).not.toContainText('not saved');
  release();
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
  await expect(deck.locator('html')).toHaveAttribute('data-theme', 'light');
  await expect(deck.locator('.rail-slide.is-current')).toBeVisible();
  // The new page reported its version, so the next edit goes through.
  await deck.locator('[data-tool="down"]').click();
  await expect(page.locator('#notice')).toContainText('Slide moved');
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
  await expect(page.locator('#edit-status')).not.toContainText('not saved');
  // Full screen and leaving edit mode act on the current frame.
  await expect(deck.locator('.rail-slide.is-current')).toBeVisible();
  await page.evaluate(() => toggleReaderFullscreen());
  await expect.poll(() => page.evaluate(() => document.fullscreenElement?.id)).toBe('reader-frame');
  await page.evaluate(() => toggleReaderFullscreen());
  await expect.poll(() => page.evaluate(() => document.fullscreenElement)).toBe(null);
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  await expect(deck.locator('html')).not.toHaveClass(/editing/);
  await expect(deck.locator('#counter')).toHaveText(/\//);
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
});

// A third content slide, added through the app's own path (Add slide, then the Points template), so the rail has a
// slide between two others.
async function addPointsSlide(page, deck) {
  await deck.locator('.rail-slide').last().locator('.rail-open').click();
  await deck.locator('[data-tool="add"]').click();
  await page.locator('#insert-dialog [data-template="points"]').click();
  await expect(page.locator('#notice')).toContainText('Blank slide added');
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
  await expect(deck.locator('.rail-slide')).toHaveCount(3);
}

// Where the drop line is: the index of the rail item it sits just before (the list's length when it sits after the last
// item), how far it is from that boundary, its width against a thumbnail's, and the rail items' places.
function readLine(rail) {
  const items = [...rail.querySelectorAll('.rail-item')].map(item => item.getBoundingClientRect());
  const tops = items.map(box => Math.round(box.top * 10) / 10);
  const line = rail.querySelector('.rail-drop-line');
  if (!line || line.hidden || !line.getClientRects().length || getComputedStyle(line).display === 'none') return {shown: false, tops};
  const box = line.getBoundingClientRect(), y = box.top + box.height / 2;
  let gap = -1, distance = Infinity;
  for (let k = 0; k <= items.length; k++) {
    const edge = k === 0 ? items[0].top : k === items.length ? items[k - 1].bottom : (items[k - 1].bottom + items[k].top) / 2;
    if (Math.abs(edge - y) < distance) { distance = Math.abs(edge - y); gap = k; }
  }
  const shot = rail.querySelector('.rail-slide .rail-shot').getBoundingClientRect();
  return {shown: true, gap, distance, height: box.height, width: box.width, shotWidth: shot.width, left: box.left - shot.left, tops};
}

// Press on a thumbnail, then move over each stop ({item, at: fraction of its height}) and read the line there.
async function dragAndRead(page, deck, from, stops) {
  const rail = deck.locator('.edit-rail');
  const start = await from.boundingBox();
  await page.mouse.move(start.x + start.width / 2, start.y + start.height / 2);
  await page.mouse.down();
  await page.mouse.move(start.x + start.width / 2, start.y + start.height / 2 + 6, {steps: 2});
  const seen = [];
  for (const stop of stops) {
    const box = await stop.item.boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height * stop.at, {steps: 4});
    seen.push(await rail.evaluate(readLine));
  }
  return seen;
}

test('a content slide drags by its thumbnail; the title and other frames do not drag; no grip', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const deck = await openEditor(page, 'Direct drag deck');
  const slides = deck.locator('.rail-slide');
  const titles = () => slides.locator('.rail-title').allTextContents().catch(() => null);
  const before = await titles();
  let posts = 0;
  page.on('request', request => { if (request.url().endsWith('/slides/structure')) posts += 1; });
  await expect(deck.locator('.rail-grip')).toHaveCount(0);
  await expect(deck.locator('.rail-slide[draggable="true"]')).toHaveCount(before.length);
  await expect(deck.locator('.rail-item[draggable="true"]')).toHaveCount(before.length);
  // A plain click opens the slide.
  await slides.nth(1).locator('.rail-open').click();
  await expect(deck.locator('.rail-slide.is-current .rail-title')).toHaveText(before[1]);
  expect(posts).toBe(0);
  // Drag the second slide's thumbnail onto the upper half of the first: it becomes the first slide and stays current.
  await slides.nth(1).dragTo(slides.nth(0), {targetPosition: {x: 60, y: 6}});
  await expect(page.locator('#notice')).toContainText('Slide moved');
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
  await expect.poll(titles).toEqual([before[1], before[0]]);
  await expect(deck.locator('.rail-slide.is-current .rail-title')).toHaveText(before[1]);
  expect(posts).toBe(1);
  // After the page swap the new rail drags too.
  await slides.nth(1).dragTo(slides.nth(0), {targetPosition: {x: 60, y: 6}});
  await expect.poll(titles).toEqual(before);
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
  expect(posts).toBe(2);
  // The title frame and the frames made from the deck do not drag (this one-part deck has no divider).
  await deck.locator('.rail-item:not(.rail-slide)').last().dragTo(slides.nth(1), {targetPosition: {x: 60, y: 6}});
  await deck.locator('.rail-item').first().dragTo(slides.nth(1), {targetPosition: {x: 60, y: 6}});
  await page.waitForTimeout(400);
  expect(posts).toBe(2);
  expect(await titles()).toEqual(before);
  expect(errors).toEqual([]);
});

test('Alt+Up and Alt+Down on a focused content thumbnail move its slide; at the ends nothing happens', async ({page}) => {
  const deck = await openEditor(page, 'Thumbnail keys deck');
  const slides = deck.locator('.rail-slide');
  const titles = () => slides.locator('.rail-title').allTextContents().catch(() => null);
  const before = await titles();
  let posts = 0;
  page.on('request', request => { if (request.url().endsWith('/slides/structure')) posts += 1; });

  await slides.nth(1).locator('.rail-open').focus();
  await page.keyboard.press('Alt+ArrowUp');
  await expect(page.locator('#notice')).toContainText('Slide moved');
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
  await expect.poll(titles).toEqual([before[1], before[0], ...before.slice(2)]);
  await expect(deck.locator('.rail-slide.is-current .rail-title')).toHaveText(before[1]);
  expect(posts).toBe(1);

  // At the first place Alt+Up does nothing and shows no error.
  await page.locator('#notice').evaluate(node => { node.hidden = true; });
  await slides.nth(0).locator('.rail-open').focus();
  await page.keyboard.press('Alt+ArrowUp');
  await page.waitForTimeout(400);
  expect(posts).toBe(1);
  await expect(page.locator('#notice')).toBeHidden();
  await page.keyboard.press('Alt+ArrowDown');
  await expect(page.locator('#notice')).toContainText('Slide moved');
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
  await expect.poll(titles).toEqual(before);
  expect(posts).toBe(2);

  // At the last place Alt+Down does nothing.
  const last = (await slides.count()) - 1;
  await page.locator('#notice').evaluate(node => { node.hidden = true; });
  await slides.nth(last).locator('.rail-open').focus();
  await page.keyboard.press('Alt+ArrowDown');
  await page.waitForTimeout(400);
  expect(posts).toBe(2);
  await expect(page.locator('#notice')).toBeHidden();
  // The title frame's thumbnail has no keyboard move.
  await deck.locator('.rail-item').first().locator('.rail-open').focus();
  await page.keyboard.press('Alt+ArrowDown');
  await page.waitForTimeout(400);
  expect(posts).toBe(2);
  expect(await titles()).toEqual(before);
});

test('a drop line shows where the dragged slide will land, without moving the rail, and goes after the drop', async ({page}) => {
  const deck = await openEditor(page, 'Drop line deck');
  await addPointsSlide(page, deck);
  const slides = deck.locator('.rail-slide'), items = deck.locator('.rail-item');
  const titles = () => slides.locator('.rail-title').allTextContents().catch(() => null);
  const before = await titles();
  // Rail items: the deck's opening frames, then the three content slides A, B, C, then the closing frames. The fixture deck
  // has one part, so it has no part divider (the renderer draws dividers only for two parts or more).
  const index = async locator => locator.evaluate(node => [...node.parentElement.children].indexOf(node));
  const [a, b, c] = [await index(slides.nth(0)), await index(slides.nth(1)), await index(slides.nth(2))];
  await expect(deck.locator('.rail-divider')).toHaveCount(0);
  expect([b, c]).toEqual([a + 1, a + 2]);
  const still = await deck.locator('.edit-rail').evaluate(readLine);
  expect(still.shown).toBe(false);

  const seen = await dragAndRead(page, deck, slides.nth(0), [
    {item: slides.nth(0), at: 0.5},     // over itself: nothing changes
    {item: slides.nth(1), at: 0.25},    // upper half of B: A stays where it is
    {item: slides.nth(1), at: 0.75},    // lower half of B: between B and C
    {item: slides.nth(2), at: 0.25},    // upper half of C: the same gap
    {item: slides.nth(2), at: 0.75},    // lower half of C: the end of the part
    {item: items.first(), at: 0.5},     // the title frame: no drop
  ]);
  const shown = seen.map(sample => sample.shown ? sample.gap : null);
  expect(shown).toEqual([null, null, c, c, c + 1, null]);
  for (const sample of seen) {
    expect(sample.tops, 'the rail does not move while the line moves').toEqual(still.tops);
    if (!sample.shown) continue;
    expect(sample.distance).toBeLessThan(3);
    expect(Math.abs(sample.width - sample.shotWidth)).toBeLessThan(2);
    expect(Math.abs(sample.left)).toBeLessThan(2);
    expect(sample.height).toBeGreaterThanOrEqual(3);
  }
  // Drop at the end of the part: A goes last, the line goes.
  const end = await slides.nth(2).boundingBox();
  await page.mouse.move(end.x + end.width / 2, end.y + end.height * 0.75, {steps: 3});
  await page.mouse.up();
  await expect(page.locator('#notice')).toContainText('Slide moved');
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
  await expect.poll(titles).toEqual([before[1], before[2], before[0]]);
  expect((await deck.locator('.edit-rail').evaluate(readLine)).shown).toBe(false);

  // Drag the last slide over the upper half of the first: the line marks the top of the list. Let go outside the rail:
  // nothing moves and the line goes.
  const [line] = await dragAndRead(page, deck, slides.nth(2), [{item: slides.nth(0), at: 0.25}]);
  expect(line.shown).toBe(true);
  expect(line.gap).toBe(a);
  const away = await deck.locator('.edit-tools').boundingBox();
  await page.mouse.move(away.x + away.width / 2, away.y + away.height / 2, {steps: 4});
  await page.mouse.up();
  await page.waitForTimeout(300);
  expect((await deck.locator('.edit-rail').evaluate(readLine)).shown).toBe(false);
  expect(await titles()).toEqual([before[1], before[2], before[0]]);
});
