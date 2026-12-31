const {test, expect} = require('@playwright/test');

// A structure edit swaps in a new reader frame. Full screen belongs to the area around the frame, so it stays.
const srt = '1\n00:00:10,000 --> 00:00:15,000\nHeating affects reaction speed.\n\n2\n00:01:20,000 --> 00:01:25,000\nDevelopment time changes aroma.\n';

test('full screen stays through slide edits in the editor, and F leaves it', async ({page}) => {
  await page.setViewportSize({width: 1500, height: 900});
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.getByRole('button', {name: 'Lecture slides', exact: true}).click();
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles({name: 'deck.srt', mimeType: 'text/plain', buffer: Buffer.from(srt)});
  await page.locator('#import-title').fill(`Full screen edit ${Date.now()}`);
  await page.getByRole('button', {name: 'Create lecture slides'}).click();
  await expect(page.locator('#job-detail')).toContainText('Your lecture slides are ready.', {timeout: 20000});
  await page.getByRole('button', {name: 'Present lecture slides'}).click();
  await page.getByRole('button', {name: 'Edit slides'}).click();
  const deck = page.frameLocator('#reader-frame');
  await expect(deck.locator('.rail-slide').first()).toBeVisible();
  // The whole screen: the full screen element is around the reader frame and as large as the window.
  const full = () => page.evaluate(() => {
    const element = document.fullscreenElement, frame = document.getElementById('reader-frame');
    return Boolean(element?.contains(frame)) && frame.clientWidth === innerWidth && frame.clientHeight === innerHeight;
  });

  await deck.locator('.rail-slide').nth(1).locator('.rail-open').click();
  await page.keyboard.press('f');
  await expect.poll(full).toBe(true);
  for (const tool of ['up', 'down']) {
    const old = await page.locator('#reader-frame').elementHandle();
    await deck.locator(`[data-tool="${tool}"]`).click();
    await page.waitForFunction(frame => !frame.isConnected, old);
    await expect(page.locator('.frame-wrap iframe')).toHaveCount(1);
    expect(await full()).toBe(true);
  }
  // The new frame takes the keys.
  await page.keyboard.press('f');
  await expect.poll(() => page.evaluate(() => document.fullscreenElement)).toBe(null);
});
