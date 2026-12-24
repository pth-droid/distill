// Change early-create-choice, AC-4: the Library page reads its list again every 2.5 s. A card that did not change is not
// drawn again, and a control that has the keyboard focus keeps it when the cards do change.
const {test, expect} = require('@playwright/test');

const focused = page => page.evaluate(() => {
  const active = document.activeElement, card = active.closest('.page-card');
  return card ? `${['review', 'delete', 'open'].find(name => active.dataset[name])} ${card.dataset.card}` : active.tagName;
});
const refreshes = async (page, count) => { for (let i = 0; i < count; i++) await page.waitForResponse(answer => answer.url().includes('/api/library?')); };

// The list is read again only when a job is complete, so one piece is made first.
async function openLibrary(page) {
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles({name: 'focus.srt', mimeType: 'text/plain', buffer: Buffer.from(`1\n00:00:10,000 --> 00:00:15,000\nHeating affects reaction speed (${Date.now()}).\n`)});
  await page.locator('#import-title').fill('Focus piece');
  await page.locator('#create-button').click();
  await expect(page.locator('#job-detail')).toContainText('ready', {timeout: 20000});
  await page.goto('/#library');
  await expect(page.locator('.page-card').nth(1)).toBeVisible();
  return page.locator('.page-card').first().getAttribute('data-card');
}

test('a focused control on a card keeps the focus while the list is read again', async ({page}) => {
  const id = await openLibrary(page);
  await page.locator(`[data-review="${id}"]`).focus();
  await page.evaluate(id => { window.firstCard = document.querySelector(`[data-card="${id}"]`); }, id);
  await refreshes(page, 3);
  await page.waitForTimeout(200);
  expect(await focused(page)).toBe(`review ${id}`);
  // Nothing changed, so the card is the same element.
  expect(await page.evaluate(id => window.firstCard === document.querySelector(`[data-card="${id}"]`), id)).toBe(true);
});

test('a card that changed is drawn again, and the focus stays on the same control', async ({page}) => {
  const id = await openLibrary(page);
  const card = page.locator(`[data-card="${id}"]`);
  await page.locator(`[data-delete="${id}"]`).focus();
  // The piece is marked from another place, so only the next reading of the list can show it.
  const review = on => page.evaluate(async ({id, on}) => (await fetch(`/api/generations/${id}/reviewed`, {method: 'PUT', headers: {'x-distill': token, 'content-type': 'application/json'}, body: JSON.stringify({reviewed: on})})).status, {id, on});
  expect(await review(true)).toBe(200);
  await expect(card.locator('.tag.reviewed')).toBeVisible();
  expect(await focused(page)).toBe(`delete ${id}`);
  expect(await card.locator('[data-seed]').evaluate(cover => cover.style.getPropertyValue('--mx'))).toMatch(/%$/);
  expect(await review(false)).toBe(200);
  await expect(card.locator('.tag.reviewed')).toHaveCount(0);
});

test('a new order and a card that is gone show at once, and the focus stays on the same control', async ({page}) => {
  const id = await openLibrary(page);
  const order = () => page.locator('.page-card').evaluateAll(cards => cards.map(card => card.dataset.card));
  const before = await order();
  let change = list => [...list].reverse();
  await page.route('**/api/library?*', async route => {
    const answer = await route.fetch(), body = await answer.json();
    await route.fulfill({response: answer, json: {...body, generations: change(body.generations)}});
  });
  await page.locator(`[data-card="${id}"] [data-open]`).focus();
  await expect.poll(order).toEqual([...before].reverse());
  expect(await focused(page)).toBe(`open ${id}`);
  change = list => list.filter(item => item.id === id);
  await expect.poll(order).toEqual([id]);
  expect(await focused(page)).toBe(`open ${id}`);
});
