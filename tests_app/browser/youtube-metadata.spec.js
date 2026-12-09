// Y4 and Y4b of docs/changes/youtube-metadata.md: the source card of a YouTube piece on the page and
// the first slide, and the "most replayed" label in the slide footer. The pages are written by
// `--write-test-pages` (engine/src/test_pages.rs, write_youtube) into .feasibility/youtube-fixtures.
const {test, expect} = require('@playwright/test');
const fs = require('node:fs/promises');
const path = require('node:path');
const {pathToFileURL} = require('node:url');

const url = name => pathToFileURL(path.resolve('.feasibility/youtube-fixtures', name + '.html')).href;
const LOOKS = ['forest', 'maroon', 'navy', 'contrast', 'editorial', 'slate', 'workshop'];
const WIDTHS = [1280, 768, 375, 320];
const THEMES = ['light', 'dark'];
const pictures = process.env.DISTILL_YOUTUBE_PICTURES;

async function picture(locator, name) {
  if (!pictures) return;
  await fs.mkdir(pictures, {recursive: true});
  await locator.screenshot({path: path.join(pictures, name + '.png'), animations: 'disabled'});
}

async function open(page, name, theme, size) {
  await page.addInitScript(value => localStorage.setItem('visual-learning-theme', value), theme);
  await page.setViewportSize(size);
  await page.goto(url(name));
  await expect(page.locator('html')).toHaveAttribute('data-theme', theme);
}

// Every box of the card lies inside the box that holds it, and nothing makes the page scroll sideways.
async function overflow(container, parts) {
  return container.evaluate((box, selector) => {
    const outer = box.getBoundingClientRect(), problems = [];
    for (const item of box.querySelectorAll(selector)) {
      const inner = item.getBoundingClientRect();
      if (inner.left < outer.left - 1 || inner.right > outer.right + 1 || inner.bottom > outer.bottom + 1)
        problems.push(`${item.tagName} "${item.textContent}" ${Math.round(inner.left)}-${Math.round(inner.right)} in ${Math.round(outer.left)}-${Math.round(outer.right)}`);
    }
    if (document.scrollingElement.scrollWidth > innerWidth + 1) problems.push(`page scrolls sideways: ${document.scrollingElement.scrollWidth} > ${innerWidth}`);
    return problems;
  }, parts);
}

// WCAG contrast of an element's text against the first opaque background behind it.
async function contrast(locator) {
  return locator.evaluate(node => {
    const rgb = value => (value.match(/[\d.]+/g) || []).map(Number);
    const lum = ([r, g, b]) => [r, g, b].map(v => { v /= 255; return v <= .03928 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; })
      .reduce((sum, v, i) => sum + v * [.2126, .7152, .0722][i], 0);
    let back = node, fill = [255, 255, 255];
    while (back) { const c = rgb(getComputedStyle(back).backgroundColor); if (c.length === 3 || c[3] > 0.9) { fill = c.slice(0, 3); break; } back = back.parentElement; }
    const [a, b] = [lum(rgb(getComputedStyle(node).color)), lum(fill)];
    return (Math.max(a, b) + .05) / (Math.min(a, b) + .05);
  });
}

test.describe('Y4 source card', () => {
  for (const theme of THEMES) {
    for (const width of WIDTHS) {
      test(`the page shows the card at ${width} px, ${theme}`, async ({page}) => {
        await open(page, 'page-vi', theme, {width, height: 900});
        const card = page.locator('#overview .source-card');
        await expect(card).toBeVisible();
        await expect(card.locator('dt')).toHaveText(['Kênh', 'Ngày đăng', 'Thời lượng', 'Video']);
        await expect(card.locator('dd')).toHaveText(['Trạm Cà Phê <Lab> & Bạn', '3 tháng 12, 2026', '8:00', 'youtube.com/watch?v=L_Guz73e6fw']);
        await expect(card.locator('a')).toHaveAttribute('href', 'https://www.youtube.com/watch?v=L_Guz73e6fw');
        await expect(card.locator('img, picture, svg')).toHaveCount(0);
        expect(await overflow(card, 'dt, dd')).toEqual([]);
        for (const part of ['dt', 'dd', 'a']) expect(await contrast(card.locator(part).first())).toBeGreaterThanOrEqual(4.5);
        await picture(page.locator('#overview'), `card-page-${width}-${theme}`);
      });
    }
  }

  test('the English page names the card in English and prints it', async ({page}) => {
    await open(page, 'page-en', 'light', {width: 1280, height: 900});
    const card = page.locator('.source-card');
    await expect(card.locator('dt')).toHaveText(['Channel', 'Published', 'Length', 'Video']);
    await expect(card.locator('dd').nth(1)).toHaveText('December 3, 2026');
    await expect(card.locator('dd').nth(2)).toHaveText('4:00');
    await page.emulateMedia({media: 'print'});
    await expect(card).toBeVisible();
    expect(await overflow(card, 'dt, dd')).toEqual([]);
    await picture(page.locator('#overview'), 'card-page-print');
  });

  for (const look of LOOKS) {
    for (const theme of THEMES) {
      test(`the first slide shows the card in ${look}, ${theme}, in each title composition`, async ({page}) => {
        for (const first of [0, 1, 2, 3]) {
          await open(page, `deck-${first}-${look}`, theme, {width: 1280, height: 800});
          const slide = page.locator('#slide-1 .slide');
          await expect(slide).toHaveClass(/kind-title/);
          const card = slide.locator('dl.meta.source-card');
          await expect(card).toBeVisible();
          await expect(card.locator('dt')).toHaveText(['Kênh', 'Ngày đăng', 'Thời lượng', 'Số phần', 'Video']);
          await expect(card.locator('a')).toHaveAttribute('href', 'https://www.youtube.com/watch?v=L_Guz73e6fw');
          // The card stays on the 1280x720 canvas, above the foot line, and is readable.
          // (In one composition the list is a full-height panel; its entries are what must fit.)
          expect(await overflow(slide, '.source-card dt, .source-card dd, .lead, h1')).toEqual([]);
          const foot = await slide.locator('.slide-foot').boundingBox();
          for (const box of await card.locator('dt, dd').evaluateAll(items => items.map(item => item.getBoundingClientRect().toJSON()))) {
            const apart = box.right <= foot.x + 1 || box.x >= foot.x + foot.width - 1 || box.bottom <= foot.y + 1 || box.y >= foot.y + foot.height - 1;
            expect(apart, `card entry at ${JSON.stringify(box)} meets the foot line`).toBe(true);
          }
          for (const part of ['dt', 'dd', 'a']) expect(await contrast(card.locator(part).first()), `${part} in ${look}`).toBeGreaterThanOrEqual(4.5);
          const variant = await slide.evaluate(node => node.className.match(/variant-\d/)[0]);
          await picture(page.locator('#slide-1 .slide-box'), `card-slide-${look}-${variant}-${theme}`);
        }
      });
    }
  }

  for (const width of [768, 375, 320]) {
    test(`the deck's first slide keeps the card inside at ${width} px`, async ({page}) => {
      await open(page, 'deck-0-forest', 'light', {width, height: 800});
      const slide = page.locator('#slide-1 .slide');
      await expect(slide.locator('.source-card')).toBeVisible();
      expect(await overflow(slide, '.source-card dt, .source-card dd')).toEqual([]);
      await picture(page.locator('#slide-1 .slide-box'), `card-slide-${width}`);
    });
  }

  for (const size of [{width: 375, height: 812}, {width: 320, height: 568}, {width: 812, height: 375}]) {
    test(`the phone copy shows the card at ${size.width}x${size.height}`, async ({page}) => {
      await open(page, 'phone', 'dark', size);
      await expect(page.locator('html')).toHaveAttribute('data-mode', 'phone');
      const slide = page.locator('#slide-1 .slide');
      await expect(slide.locator('.source-card')).toBeVisible();
      expect(await overflow(slide, '.source-card dt, .source-card dd')).toEqual([]);
      await picture(page.locator('#slide-1 .slide-box'), `card-phone-${size.width}x${size.height}`);
    });
  }

  test('the printed deck keeps the card on the first page', async ({page}) => {
    await open(page, 'deck-0-forest', 'light', {width: 1280, height: 800});
    await page.emulateMedia({media: 'print'});
    const slide = page.locator('#slide-1 .slide');
    await expect(slide.locator('.source-card')).toBeVisible();
    expect(await overflow(slide, '.source-card dt, .source-card dd')).toEqual([]);
  });

  test('the slide editor shows the card but offers none of it for editing', async ({page}) => {
    await open(page, 'editor', 'light', {width: 1366, height: 900});
    await expect(page.locator('html')).toHaveClass(/editing/);
    const card = page.locator('#slide-1 .source-card');
    await expect(card).toBeVisible();
    await expect(card.locator('[data-field], [contenteditable]')).toHaveCount(0);
    await expect(page.locator('.rail-shot .source-card').first()).toBeAttached();
    expect(await contrast(card.locator('a'))).toBeGreaterThanOrEqual(4.5);
    await picture(page.locator('body'), 'card-editor');
  });
});
