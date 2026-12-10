const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
const {pathToFileURL} = require('node:url');
const {measure} = require('./slide-measure');

// Task I1 of change ai-illustrations: a deck holds an AI picture. A slide with the layout `picture` shows its points
// on one side and its picture on the other, with the visible label "Minh họa do AI tạo" or "AI-made illustration".
// The browser server writes the pages before the suite starts (engine/src/test_pages.rs, test_picture_deck.rs). The
// pictures are the three drawings of the probe (our own model output) and JPEGs drawn by code; every text is invented.
const fixture = name => pathToFileURL(path.resolve(`.feasibility/picture-display/${name}.html`)).href;
const LOOKS = ['forest', 'maroon', 'navy', 'contrast', 'editorial', 'slate', 'workshop'];
const VI = 'Minh họa do AI tạo';
const EN = 'AI-made illustration';
// Set I1_SHOTS to a folder to keep a screenshot of each case; the suite writes none otherwise.
const SHOTS = process.env.I1_SHOTS || '';
async function shoot(target, name) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, {recursive: true});
  await target.screenshot({path: path.join(SHOTS, `${name}.png`)});
}
// A screenshot of the deck in a window larger than its canvas, so the slide shows below the bar of the deck.
async function shootDeck(page, name) {
  if (!SHOTS) return;
  const size = page.viewportSize();
  await page.setViewportSize({width: 1600, height: 1000});
  await page.waitForTimeout(500);
  await shoot(page, name);
  await page.setViewportSize(size);
  await page.waitForTimeout(300);
}

// Nothing leaves the machine: the page makes no request and raises no error.
function watch(page, context) {
  const problems = [];
  page.on('pageerror', error => problems.push(error.message));
  page.on('console', message => { if (message.type() === 'error') problems.push(message.text()); });
  page.on('request', request => { if (/^https?:/.test(request.url())) problems.push(`remote request ${request.url()}`); });
  return context.setOffline(true).then(() => problems);
}

const pictureFrames = page => page.locator('.slide-frame').filter({has: page.locator('.slide.kind-picture')});
const decoded = img => img.evaluate(node => node.naturalWidth > 0 && node.naturalHeight > 0);
// The deck shows the slide named by its hash; the current frame is the one on view.
async function show(page, frame) {
  const number = await frame.evaluate(node => Number(node.id.replace('slide-', '')));
  await page.evaluate(n => { location.hash = `#slide-${n}`; }, number);
  await expect(page.locator(`#slide-${number}`)).toHaveClass(/is-current/);
  // The deck fits the text of each slide with motion off; let it finish.
  await page.waitForTimeout(250);
  return page.locator(`#slide-${number} .slide`);
}

for (const look of LOOKS) {
  test(`deck ${look}: each picture slide is an img with its data, the points beside it, and the visible label`, async ({page, context}) => {
    await page.setViewportSize({width: 1280, height: 720});
    const problems = await watch(page, context);
    await page.goto(fixture(`deck-${look}`));
    await expect(page.locator('html')).toHaveAttribute('data-look', look);
    await expect(page.locator('.slide.kind-picture')).toHaveCount(3);
    const expected = ['data:image/svg+xml;base64,', 'data:image/svg+xml;base64,', 'data:image/jpeg;base64,'];
    for (let nth = 0; nth < 3; nth++) {
      const slide = await show(page, pictureFrames(page).nth(nth));
      const picture = slide.locator('.picture-slide-frame img');
      await expect(picture).toBeVisible();
      expect(await picture.getAttribute('src')).toContain(expected[nth]);
      expect(await decoded(picture), `picture ${nth} is decoded`).toBe(true);
      const label = slide.locator('.picture-label');
      await expect(label).toBeVisible();
      await expect(label).toHaveText(VI);
      // 16:9, whole, inside the slide, and beside the points (the side follows the variant).
      const [box, text, frame, shown] = await Promise.all([picture.boundingBox(), slide.locator('.picture-slide-text').boundingBox(), slide.locator('.picture-slide-frame').boundingBox(), slide.boundingBox()]);
      expect(Math.abs(box.width / box.height - 16 / 9)).toBeLessThan(0.03);
      expect(box.x).toBeGreaterThanOrEqual(shown.x - 1);
      expect(box.x + box.width).toBeLessThanOrEqual(shown.x + shown.width + 1);
      expect(box.width).toBeGreaterThan(shown.width / 3);
      const variant = await slide.evaluate(node => Number((node.className.match(/variant-(\d)/) || [])[1]));
      if (variant === 2) expect(frame.x + frame.width).toBeLessThanOrEqual(text.x + 1);
      else expect(frame.x).toBeGreaterThanOrEqual(text.x + text.width - 1);
      // The picture is never inlined as markup, and the points are the slide's own.
      await expect(slide.locator('.picture-slide svg, .picture-slide script, .picture-slide object, .picture-slide iframe')).toHaveCount(0);
      expect(await slide.locator('.picture-points li').count()).toBeGreaterThanOrEqual(2);
      await expect(slide.locator('h2')).not.toHaveText('');
      if (look === 'forest' || nth === 0) await shootDeck(page, `deck-${look}-${nth}-${variant === 2 ? 'left' : 'right'}`);
    }
    expect(problems).toEqual([]);
  });
}

test('the picture slides use both sides of the canvas over a deck', async ({page, context}) => {
  await page.setViewportSize({width: 1280, height: 720});
  const problems = await watch(page, context);
  await page.goto(fixture('overflow-forest'));
  const variants = await page.locator('.slide.kind-picture').evaluateAll(list => list.map(node => Number((node.className.match(/variant-(\d)/) || [])[1])));
  expect(variants.length).toBeGreaterThanOrEqual(9);
  expect(new Set(variants)).toEqual(new Set([1, 2]));
  expect(problems).toEqual([]);
});

test('deck en: the label is in English', async ({page, context}) => {
  await page.setViewportSize({width: 1280, height: 720});
  const problems = await watch(page, context);
  await page.goto(fixture('deck-en'));
  for (let nth = 0; nth < 3; nth++) {
    const slide = await show(page, pictureFrames(page).nth(nth));
    await expect(slide.locator('.picture-label')).toHaveText(EN);
    await expect(slide.locator('.picture-label')).toBeVisible();
  }
  expect(await page.evaluate(() => document.body.innerText)).not.toContain(VI);
  await shootDeck(page, 'deck-en');
  expect(problems).toEqual([]);
});

for (const scheme of ['light', 'dark']) {
  test(`the text and the label of a picture slide keep their contrast in every look, ${scheme}`, async ({page, context}) => {
    await page.setViewportSize({width: 1280, height: 720});
    const problems = await watch(page, context);
    await page.addInitScript(value => localStorage.setItem('visual-learning-theme', value), scheme);
    const weak = [];
    for (const look of LOOKS) {
      await page.goto(fixture(`deck-${look}`));
      await expect(page.locator('html')).toHaveAttribute('data-theme', scheme);
      for (let nth = 0; nth < 3; nth++) {
        const slide = await show(page, pictureFrames(page).nth(nth));
        const found = await slide.evaluate(node => {
          const channels = text => (text.match(/[\d.]+/g) || []).slice(0, 4).map(Number);
          const luminance = ([r, g, b]) => [r, g, b].map(c => c / 255).map(c => c <= .03928 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4).reduce((sum, c, i) => sum + c * [.2126, .7152, .0722][i], 0);
          const ratio = (a, b) => { const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p); return (x + .05) / (y + .05); };
          const ground = channels(getComputedStyle(node).backgroundColor);
          const nodes = [...node.querySelectorAll('.eyebrow, h2, .picture-points li, .picture-label')].filter(item => [...item.childNodes].some(child => child.nodeType === 3 && child.textContent.trim()));
          return nodes.map(item => ({name: item.className || item.tagName, ratio: ratio(channels(getComputedStyle(item).color), ground)}));
        });
        expect(found.length).toBeGreaterThan(3);
        for (const item of found) if (item.ratio < 4.5) weak.push(`${look} ${scheme} slide ${nth} ${item.name}: ${item.ratio.toFixed(2)}`);
      }
      if (look === 'forest' || look === 'navy') await shootDeck(page, `deck-${look}-${scheme}`);
    }
    expect(weak).toEqual([]);
    expect(problems).toEqual([]);
  });
}

test('the edit page shows the picture and its label, and only the points are texts to change', async ({page, context}) => {
  await page.setViewportSize({width: 1280, height: 720});
  const problems = await watch(page, context);
  for (const [name, label] of [['deck-edit-vi', VI], ['deck-edit-en', EN]]) {
    await page.goto(fixture(name));
    // The editor makes a thumbnail of each slide for its rail, so the page holds the three slides and their copies.
    await expect(pictureFrames(page)).toHaveCount(3);
    const slide = await show(page, pictureFrames(page).nth(0));
    await expect(slide.locator('.picture-slide-frame img')).toBeVisible();
    expect(await decoded(slide.locator('.picture-slide-frame img'))).toBe(true);
    await expect(slide.locator('.picture-label')).toHaveText(label);
    await expect(slide.locator('.picture-points [data-field]')).toHaveCount(3);
    await expect(slide.locator('[data-field$=".title"]')).toHaveCount(1);
    await expect(slide.locator('.picture-slide-frame [data-field], .picture-slide-frame [contenteditable]')).toHaveCount(0);
    await expect(slide.locator('.picture-slide-frame img')).not.toHaveAttribute('contenteditable', /.*/);
  }
  await shootDeck(page, 'deck-edit-vi');
  expect(problems).toEqual([]);
});

test('a picture file that fails its check, or is gone, leaves a plain slide of points', async ({page, context}) => {
  await page.setViewportSize({width: 1280, height: 720});
  const problems = await watch(page, context);
  await page.goto(fixture('deck-hostile'));
  // One of the three files was replaced by a drawing with a script: its slide is plain; the other two keep theirs.
  await expect(page.locator('.slide.kind-picture')).toHaveCount(2);
  await expect(page.locator('.slide.kind-points').first()).toContainText('Nhiệt đến hạt theo ba đường');
  expect(await page.evaluate(() => window.__pwned)).toBeUndefined();
  expect(await page.evaluate(() => document.documentElement.outerHTML)).not.toContain('__pwned');
  await expect(page.locator('.slide.kind-points').first().locator('li')).not.toHaveCount(0);
  await expect(page.locator('.slide.kind-points').first().locator('img, .picture-label')).toHaveCount(0);
  // The slide of the replaced drawing: its title is in the deck and it carries the points and no picture.
  const plain = page.locator('.slide-frame').filter({has: page.locator('.slide.kind-points', {hasText: 'Nhiệt đến hạt theo ba đường'})});
  await expect(plain).toHaveCount(1);
  await show(page, plain);
  // The points of a plain slide appear one by one in a talk; show them all for the picture.
  await page.evaluate(() => document.querySelectorAll('.build-pending').forEach(item => item.classList.remove('build-pending')));
  await shootDeck(page, 'deck-hostile-plain-first-slide');
  await page.goto(fixture('deck-missing'));
  await expect(page.locator('.slide.kind-picture')).toHaveCount(0);
  await expect(page.locator('.picture-label, .slide img')).toHaveCount(0);
  expect(await page.evaluate(() => document.documentElement.outerHTML)).not.toContain('picture-slide');
  await expect(page.locator('.slide.kind-points').first()).toContainText('Nhiệt đến hạt theo ba đường');
  expect(problems).toEqual([]);
});

test('on a narrow screen and in the phone copy nothing runs sideways and the picture goes below the points', async ({page, context}) => {
  const problems = await watch(page, context);
  for (const [name, width, height] of [['deck-forest', 375, 667], ['deck-forest', 320, 568], ['deck-forest-phone', 375, 667], ['deck-forest-phone', 320, 568], ['deck-navy-phone', 375, 667]]) {
    await page.setViewportSize({width, height});
    await page.goto(fixture(name));
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), `${name} ${width}`).toBe(true);
    for (let nth = 0; nth < 3; nth++) {
      const slide = await show(page, pictureFrames(page).nth(nth));
      const picture = slide.locator('.picture-slide-frame img');
      expect(await decoded(picture)).toBe(true);
      await expect(slide.locator('.picture-label')).toHaveText(VI);
      await expect(slide.locator('.picture-label')).toBeVisible();
      const [text, frame, box] = await Promise.all([slide.locator('.picture-slide-text').boundingBox(), slide.locator('.picture-slide-frame').boundingBox(), slide.boundingBox()]);
      // Always inside the slide. A deck on a narrow screen reads as stacked cards: one column, the picture under the
      // points. A phone copy presents the 1280x720 canvas at every width, so it keeps the two columns, scaled.
      expect(frame.x + frame.width).toBeLessThanOrEqual(box.x + box.width + 1);
      expect(frame.x).toBeGreaterThanOrEqual(box.x - 1);
      if (name.includes('phone')) expect(frame.y + frame.height).toBeLessThanOrEqual(box.y + box.height + 1);
      else expect(frame.y, `${name} ${width} slide ${nth}`).toBeGreaterThanOrEqual(text.y + text.height - 1);
      if (nth === 0 && name !== 'deck-navy-phone') {
        // The entrance of a slide fades in; the picture is kept only when it has been given time to settle.
        await page.waitForTimeout(700);
        // The phone copy shows the canvas whole between bars; its page is the picture to look at.
        await shoot(name.includes('phone') ? page : slide, `${name}-${width}`);
      }
    }
  }
  expect(problems).toEqual([]);
});

test('printing a deck keeps every picture and its label', async ({page, context}) => {
  const problems = await watch(page, context);
  await page.setViewportSize({width: 1280, height: 720});
  await page.goto(fixture('deck-forest'));
  await page.emulateMedia({media: 'print'});
  const found = await page.evaluate(() => [...document.querySelectorAll('.slide.kind-picture')].map(slide => {
    const label = slide.querySelector('.picture-label').getBoundingClientRect();
    const image = slide.querySelector('.picture-slide-frame img');
    const box = image.getBoundingClientRect();
    return {label: label.width > 0 && label.height > 0, image: box.width > 0 && box.height > 0 && image.naturalWidth > 0, shown: getComputedStyle(slide.querySelector('.picture-label')).visibility};
  }));
  expect(found).toEqual([1, 2, 3].map(() => ({label: true, image: true, shown: 'visible'})));
  expect(problems).toEqual([]);
});

// Text on a picture slide never lies on top of other text and never starts above its content area, with the real length of
// text of the overflow fixtures, in every look, light and dark, on the canvas and at phone widths (change slide-overflow).
const VIEWS = [
  {name: 'deck 1280x720', suffix: '', width: 1280, height: 720},
  {name: 'deck 375', suffix: '', width: 375, height: 667},
  {name: 'deck 320', suffix: '', width: 320, height: 568},
  {name: 'phone copy 375', suffix: '-phone', width: 375, height: 667},
  {name: 'phone copy 320', suffix: '-phone', width: 320, height: 568},
];
for (const look of LOOKS) for (const view of VIEWS) {
  test(`picture slide overflow: ${look}, ${view.name}: no text covers other text, in light and dark`, async ({page}) => {
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.setViewportSize({width: view.width, height: view.height});
    await page.goto(fixture(`overflow-${look}${view.suffix}`));
    await page.evaluate(() => document.fonts.ready);
    await page.addStyleTag({content: '.slide-frame{visibility:visible!important}'});
    await page.evaluate(() => {
      document.querySelectorAll('.build-pending').forEach(item => item.classList.remove('build-pending'));
      for (const animation of document.getAnimations()) try { animation.finish(); } catch {}
    });
    expect(await page.locator('.slide.kind-picture').count()).toBeGreaterThanOrEqual(9);
    for (const scheme of ['light', 'dark']) {
      await page.evaluate(value => { document.documentElement.dataset.theme = value; }, scheme);
      const problems = await page.evaluate(measure);
      expect(problems.map(item => `${scheme} #${item.slide} ${item.layout}: ${item.problem}: "${item.text}"`)).toEqual([]);
    }
    // Every picture slide fits as the deck lays it out: none is cut.
    await expect(page.locator('.slide.cut')).toHaveCount(0);
    expect(errors).toEqual([]);
  });
}

// ---- the app: the reader under its sandbox policy, the editor and the layout dialog ----

async function openPiece(page, language, title) {
  await page.goto('/');
  const made = await page.evaluate(async body => {
    const token = document.querySelector('meta[name="distill-token"]').content;
    const response = await fetch('/api/_test/picture-piece', {method: 'POST', headers: {'x-distill': token, 'content-type': 'application/json'}, body: JSON.stringify(body)});
    return {ok: response.ok, status: response.status, text: await response.text()};
  }, {language});
  expect(made.ok, made.text).toBe(true);
  await page.goto('/#library');
  await page.reload();
  await page.locator('.page-card').filter({hasText: title}).first().getByRole('button', {name: /Present/}).click();
  return page.frameLocator('#reader-frame');
}

test('the app reader shows the pictures under its sandbox policy, and the editor keeps them in the rail', async ({page}) => {
  const problems = [];
  page.on('pageerror', error => problems.push(error.message));
  page.on('console', message => { if (message.type() === 'error') problems.push(message.text()); });
  await page.setViewportSize({width: 1500, height: 1500});
  const reader = await openPiece(page, 'vi', 'Picture slides fixture (vi)');
  await expect(reader.locator('.slide.kind-picture')).toHaveCount(3);
  const first = reader.locator('.slide-frame').filter({has: reader.locator('.slide.kind-picture')}).first();
  await expect(first.locator('.picture-slide-frame img')).toHaveCount(1);
  expect(await decoded(first.locator('.picture-slide-frame img'))).toBe(true);
  await expect(first.locator('.picture-label')).toHaveText(VI);
  // The editor: the rail has a thumbnail of each picture slide, with its picture, and no editing mark in a thumbnail.
  await page.getByRole('button', {name: 'Edit slides'}).click();
  await expect(reader.locator('html')).toHaveClass(/editing/);
  await expect(reader.locator('.rail-shot .slide.kind-picture')).toHaveCount(3);
  await expect(reader.locator('.rail-shot .slide.kind-picture img')).toHaveCount(3);
  expect(await decoded(reader.locator('.rail-shot .slide.kind-picture img').first())).toBe(true);
  await expect(reader.locator('.rail-shot [data-field]')).toHaveCount(0);
  await reader.locator('.rail-slide').filter({has: reader.locator('.rail-shot .slide.kind-picture')}).first().locator('.rail-open').click();
  const edited = reader.locator('.slide-frame.is-current');
  await expect(edited.locator('.slide.kind-picture')).toHaveCount(1);
  await expect(edited.locator('.picture-label')).toBeVisible();
  await expect(edited.locator('.picture-points [data-field]').first()).toBeVisible();
  await expect(edited.locator('.picture-slide-frame [data-field]')).toHaveCount(0);
  if (SHOTS) { fs.mkdirSync(SHOTS, {recursive: true}); await page.screenshot({path: path.join(SHOTS, 'app-editor-rail.png')}); }

  // The layout dialog knows the layout: it is the current one of this slide and no other slide can take it.
  await reader.locator('.rail-slide').filter({has: reader.locator('.rail-shot .slide.kind-picture')}).first().locator('.rail-open').click();
  await reader.locator('[data-tool="layout"]').click();
  const dialog = page.locator('#layout-dialog');
  await expect(dialog.locator('.layout-option')).toHaveCount(11);
  const option = dialog.locator('.layout-option[data-layout="picture"]');
  await expect(option).toContainText('Picture beside text');
  await expect(option).toContainText('current');
  // A slide of points cannot become a picture slide by a layout change: its reason says what is needed.
  await dialog.locator('.layout-option[data-layout="points"]').click();
  await expect(page.locator('#layout-apply')).toBeEnabled();
  if (SHOTS) { await page.waitForTimeout(900); await page.screenshot({path: path.join(SHOTS, 'app-layout-dialog.png')}); }
  // Applying another layout takes the picture off the slide, and Undo puts the same picture back.
  await page.locator('#layout-apply').click();
  await expect(page.locator('#notice')).toContainText('Layout changed');
  await expect(reader.locator('.rail-shot .slide.kind-picture')).toHaveCount(2);
  await reader.locator('[data-tool="undo"]').click();
  await expect(reader.locator('.rail-shot .slide.kind-picture')).toHaveCount(3);
  expect(await decoded(reader.locator('.rail-shot .slide.kind-picture img').first())).toBe(true);
  expect(problems).toEqual([]);
});

test('the app reader shows the English label', async ({page}) => {
  const problems = [];
  page.on('pageerror', error => problems.push(error.message));
  page.on('console', message => { if (message.type() === 'error') problems.push(message.text()); });
  await page.setViewportSize({width: 1280, height: 800});
  const reader = await openPiece(page, 'en', 'Picture slides fixture (en)');
  await expect(reader.locator('.slide.kind-picture')).toHaveCount(3);
  await expect(reader.locator('.picture-label').first()).toHaveText(EN);
  expect(problems).toEqual([]);
});
