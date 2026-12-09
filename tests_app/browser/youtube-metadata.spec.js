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
  // A scaled slide in the phone copy comes out black as an element picture; a clip of the page does not.
  const page = locator.page(), box = await locator.boundingBox(), view = page.viewportSize();
  const file = path.join(pictures, name + '.png');
  if (box && box.y >= 0 && box.y + box.height <= view.height) await page.screenshot({path: file, clip: box, animations: 'disabled'});
  else await locator.screenshot({path: file, animations: 'disabled'});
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
    // Computed colours can be color(srgb ...) or oklab(...); a canvas turns any of them into sRGB bytes.
    const paint = document.createElement('canvas').getContext('2d', {willReadFrequently: true});
    const rgb = value => {
      paint.clearRect(0, 0, 1, 1); paint.fillStyle = '#000'; paint.fillStyle = value; paint.fillRect(0, 0, 1, 1);
      const [r, g, b, a] = paint.getImageData(0, 0, 1, 1).data;
      return [r, g, b, a / 255];
    };
    const lum = ([r, g, b]) => [r, g, b].map(v => { v /= 255; return v <= .03928 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; })
      .reduce((sum, v, i) => sum + v * [.2126, .7152, .0722][i], 0);
    // Translucent backgrounds (a tint) are laid over the first opaque one behind them.
    let back = node, fill = [255, 255, 255];
    const layers = [];
    while (back) { const c = rgb(getComputedStyle(back).backgroundColor); if (c[3] > 0.9) { fill = c.slice(0, 3); break; } if (c[3] > 0) layers.push(c); back = back.parentElement; }
    for (const [r, g, b, a] of layers.reverse()) fill = [r, g, b].map((v, i) => v * a + fill[i] * (1 - a));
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

  // Y3r (F1): the page with the card shows one length, the card's; a page without a card keeps its own.
  test('the page with the card shows one length only', async ({page}) => {
    for (const [name, length] of [['page-vi', 'Thời lượng'], ['page-en', 'Length']]) {
      await open(page, name, 'light', {width: 1280, height: 900});
      await expect(page.locator('#source-meta > span').first()).toBeVisible();
      await expect(page.locator('#source-meta')).not.toContainText(/Source span|Thời lượng nguồn/);
      await expect(page.locator('#overview').getByText(length, {exact: true})).toHaveCount(1);
    }
    await page.goto(url('../grammar-fixtures/timeline'));
    await expect(page.locator('.source-card')).toHaveCount(0);
    await expect(page.locator('#source-meta')).toContainText(/Source span: |Thời lượng nguồn: /);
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

// The foot line of a slide with the label: one line, the label whole and clear of the running title.
async function footIssues(frame) {
  return frame.evaluate(article => {
    const foot = article.querySelector('.slide-foot'), label = foot.querySelector('.replayed');
    const sources = foot.querySelector('.sources'), name = foot.querySelector('.deck-name');
    const box = node => node.getBoundingClientRect(), problems = [];
    const [l, s, n] = [label, sources, name].map(box);
    const scale = l.height / label.offsetHeight || 1, line = parseFloat(getComputedStyle(foot).lineHeight) * scale;
    if (l.height > line * 1.6) problems.push(`label is ${l.height}px tall for a ${line}px line`);
    if ([...foot.children].some(child => box(child).top > l.bottom - 1)) problems.push('the foot line wraps');
    if (l.left < s.left - 1 || l.right > s.right + 1) problems.push(`label ${l.left}-${l.right} cut by its sources ${s.left}-${s.right}`);
    if (n.width > 0 && l.right > n.left - 1) problems.push(`label ends ${l.right}, title starts ${n.left}`);
    if (label.scrollWidth > label.clientWidth + 1) problems.push('label text cut');
    return problems;
  });
}

// A stress case: the slide also shows two more source times, as a slide citing three ideas does.
async function addTimes(frame) {
  await frame.evaluate(article => {
    const sources = article.querySelector('.sources'), time = sources.querySelector('.time');
    for (const text of ['▶ 1:02:03', '▶ 1:15:59']) { const copy = time.cloneNode(); copy.textContent = text; sources.append(copy); }
  });
}

test.describe('Y4b most replayed label', () => {
  for (const look of LOOKS) {
    for (const theme of THEMES) {
      test(`the label sits beside the time in ${look}, ${theme}`, async ({page}) => {
        await open(page, `deck-0-${look}`, theme, {width: 1280, height: 800});
        const labelled = page.locator('.slide-frame').filter({has: page.locator('.slide-foot .replayed')});
        const count = await labelled.count();
        expect(count).toBeGreaterThan(0);
        // App-written slides never carry it.
        await expect(page.locator(':is(.kind-title,.kind-objectives,.kind-question,.kind-agenda,.kind-divider,.kind-recap,.kind-limits) .replayed')).toHaveCount(0);
        for (let index = 0; index < count; index++) {
          const frame = labelled.nth(index);
          await page.goto(url(`deck-0-${look}`) + '#' + await frame.getAttribute('id'));
          await expect(frame).toHaveClass(/is-current/);
          const label = frame.locator('.replayed');
          await expect(label).toBeVisible();
          await expect(label).toHaveText(/Được xem lại nhiều/);
          await expect(label).toHaveAttribute('title', /không phải mức độ quan trọng/);
          await expect(label.locator('+ .time')).toHaveCount(1);
          expect(await footIssues(frame)).toEqual([]);
          // The foot line is as tall as on a slide without the label.
          const plain = page.locator('.slide-frame').filter({has: page.locator('.sources .time')}).filter({hasNot: page.locator('.replayed')}).first();
          const height = async article => article.locator('.slide-foot').evaluate(node => node.offsetHeight);
          expect(Math.abs(await height(frame) - await height(plain))).toBeLessThanOrEqual(1);
          expect(await contrast(label)).toBeGreaterThanOrEqual(4.5);
          if (index === 0) await picture(frame.locator('.slide-box'), `label-${look}-${theme}`);
          await addTimes(frame);
          expect(await footIssues(frame), 'with three times').toEqual([]);
        }
      });
    }
  }

  for (const size of [{width: 375, height: 812}, {width: 320, height: 568}, {width: 812, height: 375}]) {
    for (const theme of THEMES) {
      test(`the phone copy keeps the label on one line at ${size.width}x${size.height}, ${theme}`, async ({page}) => {
        await open(page, 'phone', theme, size);
        const frame = page.locator('.slide-frame').filter({has: page.locator('.slide-foot .replayed')}).first();
        await page.goto(url('phone') + '#' + await frame.getAttribute('id'));
        await expect(frame).toHaveClass(/is-current/);
        await expect(frame.locator('.replayed')).toBeVisible();
        expect(await footIssues(frame)).toEqual([]);
        await picture(frame.locator('.slide-box'), `label-phone-${size.width}x${size.height}-${theme}`);
        await addTimes(frame);
        expect(await footIssues(frame), 'with three times').toEqual([]);
      });
    }
  }

  test('the English deck says "Often replayed" and the outline shows no times', async ({page}) => {
    await open(page, 'deck-en', 'light', {width: 1280, height: 800});
    const label = page.locator('.slide-foot .replayed').first();
    await expect(label).toHaveText(/^Often replayed/);
    await expect(label).toHaveAttribute('title', 'Viewers replayed this part of the video more than the rest. This shows viewer behaviour, not importance.');
    await expect(page.locator('.outline .time, .outline .replayed')).toHaveCount(0);
  });

  test('the printed deck keeps the label', async ({page}) => {
    await open(page, 'deck-0-forest', 'light', {width: 1280, height: 800});
    await page.emulateMedia({media: 'print'});
    const frame = page.locator('.slide-frame').filter({has: page.locator('.slide-foot .replayed')}).first();
    await expect(frame.locator('.replayed')).toBeVisible();
    expect(await footIssues(frame)).toEqual([]);
  });

  test('the slide editor shows the label on the slide and its thumbnail', async ({page}) => {
    await open(page, 'editor', 'light', {width: 1366, height: 900});
    const shown = await page.locator('.slide-frame .slide-foot .replayed').count();
    expect(shown).toBeGreaterThan(0);
    await expect(page.locator('.rail-shot .replayed')).toHaveCount(shown);
    const item = page.locator('.rail-slide').filter({has: page.locator('.rail-shot .replayed')}).first();
    await item.scrollIntoViewIfNeeded();
    await picture(item, 'label-editor-thumbnail');
  });

  test('the reading page marks the timeline section that viewers replayed', async ({page}) => {
    await open(page, 'page-en', 'dark', {width: 1280, height: 900});
    const items = page.locator('.timeline > li');
    await expect(items).toHaveCount(4);
    await expect(items.nth(1).locator('.replayed')).toHaveText(/^Often replayed/);
    await expect(page.locator('.timeline .replayed')).toHaveCount(1);
    expect(await contrast(items.nth(1).locator('.replayed'))).toBeGreaterThanOrEqual(4.5);
    await picture(page.locator('.timeline'), 'label-page-timeline');
    await page.setViewportSize({width: 320, height: 900});
    expect(await overflow(items.nth(1), '.replayed, time')).toEqual([]);
  });

  test('pages without a curve show no label and no card', async ({page}) => {
    for (const name of ['../variant-fixtures/gallery-0-forest', '../figure-fixtures/roast-deck', '../grammar-fixtures/timeline']) {
      await page.goto(url(name));
      await expect(page.locator('.replayed, .source-card')).toHaveCount(0);
    }
  });
});
