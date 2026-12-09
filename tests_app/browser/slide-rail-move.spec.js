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

test('each content slide in the rail has a grip; dragging the grip moves the slide, the thumbnail never drags', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const deck = await openEditor(page, 'Grip deck');
  const slides = deck.locator('.rail-slide');
  // A new page may still be replacing the first one in the new frame; poll again then.
  const titles = () => slides.locator('.rail-title').allTextContents().catch(() => null);
  const before = await titles();
  const count = before.length;
  expect(count).toBeGreaterThanOrEqual(2);
  // Pressing or dragging the thumbnail itself opens the slide and moves nothing.
  let posts = 0;
  page.on('request', request => { if (request.url().endsWith('/slides/structure')) posts += 1; });
  await slides.nth(1).locator('.rail-open').dragTo(slides.nth(0).locator('.rail-open'), {targetPosition: {x: 40, y: 4}});
  await page.waitForTimeout(400);
  expect(posts).toBe(0);
  expect(await titles()).toEqual(before);
  await slides.nth(1).locator('.rail-open').click();
  await expect(deck.locator('.rail-slide.is-current .rail-title')).toHaveText(before[1]);

  // A grip on every content slide, none on the title, part dividers or the frames made from the deck.
  await expect(deck.locator('.rail-slide .rail-grip')).toHaveCount(count);
  await expect(deck.locator('.rail-item:not(.rail-slide) .rail-grip')).toHaveCount(0);
  await expect(deck.locator('.rail-item[draggable="true"]')).toHaveCount(0);
  await expect(deck.locator('.rail-grip[draggable="true"]')).toHaveCount(count);
  const grip = slides.nth(1).locator('.rail-grip');
  const number = Number(await slides.nth(1).locator('.rail-number').textContent());
  await expect(grip).toHaveAccessibleName(`Drag to move slide ${number}`);
  expect(await grip.evaluate(node => node.tagName)).toBe('BUTTON');

  // The grip shows when its slide is pointed at.
  await slides.nth(1).hover();
  await expect(grip).toHaveCSS('opacity', '1');

  // A structure edit swaps in a new page with a new rail; its grips must drag too.
  await deck.locator('[data-tool="up"]').click();
  await expect(page.locator('#notice')).toContainText('Slide moved');
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
  const swapped = [before[1], before[0], ...before.slice(2)];
  await expect.poll(titles).toEqual(swapped);
  expect(posts).toBe(1);

  // Drag the last slide by its grip onto the upper half of the first: it becomes the first slide and stays current.
  await slides.nth(count - 1).locator('.rail-grip').dragTo(slides.nth(0), {targetPosition: {x: 60, y: 6}});
  await expect(page.locator('#notice')).toContainText('Slide moved');
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
  await expect.poll(titles).toEqual([swapped[count - 1], ...swapped.slice(0, count - 1)]);
  await expect(deck.locator('.rail-slide.is-current .rail-title')).toHaveText(swapped[count - 1]);
  expect(posts).toBe(2);
  expect(errors).toEqual([]);
});

test('Alt+Up and Alt+Down on a grip move its slide; at the ends nothing happens', async ({page}) => {
  const deck = await openEditor(page, 'Grip keys deck');
  const slides = deck.locator('.rail-slide');
  // A new page may still be replacing the first one in the new frame; poll again then.
  const titles = () => slides.locator('.rail-title').allTextContents().catch(() => null);
  const before = await titles();
  let posts = 0;
  page.on('request', request => { if (request.url().endsWith('/slides/structure')) posts += 1; });

  await slides.nth(1).locator('.rail-grip').focus();
  await expect(slides.nth(1).locator('.rail-grip')).toHaveCSS('opacity', '1');
  await page.keyboard.press('Alt+ArrowUp');
  await expect(page.locator('#notice')).toContainText('Slide moved');
  await expect.poll(titles).toEqual([before[1], before[0], ...before.slice(2)]);
  await expect(deck.locator('.rail-slide.is-current .rail-title')).toHaveText(before[1]);
  await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
  expect(posts).toBe(1);

  // At the first place Alt+Up does nothing and shows no error.
  await page.locator('#notice').evaluate(node => { node.hidden = true; });
  await slides.nth(0).locator('.rail-grip').focus();
  await page.keyboard.press('Alt+ArrowUp');
  await page.waitForTimeout(400);
  expect(posts).toBe(1);
  await expect(page.locator('#notice')).toBeHidden();
  await page.keyboard.press('Alt+ArrowDown');
  await expect(page.locator('#notice')).toContainText('Slide moved');
  await expect.poll(titles).toEqual(before);
  expect(posts).toBe(2);

  // At the last place Alt+Down does nothing.
  const last = (await slides.count()) - 1;
  await page.locator('#notice').evaluate(node => { node.hidden = true; });
  await slides.nth(last).locator('.rail-grip').focus();
  await page.keyboard.press('Alt+ArrowDown');
  await page.waitForTimeout(400);
  expect(posts).toBe(2);
  await expect(page.locator('#notice')).toBeHidden();
  expect(await titles()).toEqual(before);
});
