// Change paper-profile (T5): "Open the original". From a place in a piece made from a PDF, the app window shows the page of the
// original as a picture with the passage marked. A browser, a shared or a printed page has no such button.
const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
// A folder for pictures of the panel, for a person who wants to look at it.
const pictures = process.env.DISTILL_DOCUMENT_PICTURES;

const lines = (x, top, texts) => texts.map((text, at) => [x, top - 12.5 * at, text]);
const paragraph = (x, top, word) => lines(x, top, [`The ${word} sample was dried for two days in a dark room and then`, 'it was put into a closed glass vessel with a small amount of salt', 'at the bottom, so that the water in the air stayed the same during', 'the whole test.']);
/** Three pages: two paragraphs and one that goes on over the page break; its end and one more; a paragraph in two columns. */
const PAGES = [
  [...paragraph(60, 760, 'amber'), ...paragraph(60, 500, 'brown'), ...lines(60, 100, ['The green sample was dried for two days in a dark room and then', 'it was put into a closed glass vessel with a small amount of salt', 'at the bottom, so that the water in the air stayed the same dur-'])],
  [...lines(60, 760, ['ing the whole test.']), ...paragraph(60, 600, 'white')],
  [...lines(50, 740, ['Coffee is one of the most popular drinks in', 'the world, and it is also one of the goods', 'that are traded most. The roasting of the', 'beans changes how they look and how they', 'taste, and it takes out the water that the']), ...lines(320, 740, ['fresh beans still hold. The heat also breaks', 'down large molecules into smaller ones and', 'makes new ones.'])],
];
function pdf(pages) {
  const objects = ['<</Type/Catalog/Pages 2 0 R>>', `<</Type/Pages/Count ${pages.length}/Kids[${pages.map((_, at) => `${4 + 2 * at} 0 R`).join(' ')}]>>`, '<</Type/Font/Subtype/Type1/BaseFont/Times-Roman>>'];
  for (const [at, runs] of pages.entries()) {
    const drawing = runs.map(([x, y, text]) => `BT /F 10 Tf ${x} ${y} Td (${text}) Tj ET`).join('\n');
    objects.push(`<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<</Font<</F 3 0 R>>>>/Contents ${5 + 2 * at} 0 R>>`, `<</Length ${drawing.length}>>stream\n${drawing}\nendstream`);
  }
  let text = '%PDF-1.4\n';
  const places = objects.map((object, at) => { const place = text.length; text += `${at + 1} 0 obj${object}endobj\n`; return place; });
  const start = text.length;
  text += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${places.map(place => `${String(place).padStart(10, '0')} 00000 n \n`).join('')}trailer<</Size ${objects.length + 1}/Root 1 0 R>>\nstartxref\n${start}\n%%EOF`;
  return text;
}

const made = [];
test.afterEach(async ({page}) => {
  if (!made.length) return;
  await page.unrouteAll({behavior: 'ignoreErrors'});
  await page.goto('/#new');
  await page.evaluate(async ids => { for (const id of ids) await fetch(`/api/generations/${id}`, {method: 'DELETE', headers: {'x-distill': token}}); }, made.splice(0));
});
function watch(page) {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  return errors;
}
const appWindow = page => page.addInitScript(() => { window.distillDesktop = true; });
/** Without a right column the document's own words stand under their stops, all at once (change reading-focus). These tests
    press many of them, so the page is told that it has no room for the column. */
const noColumn = page => page.addInitScript(() => {
  const own = Object.getOwnPropertyDescriptor(Element.prototype, 'clientWidth');
  Object.defineProperty(Element.prototype, 'clientWidth', {configurable: true, get() { const width = own.get.call(this); return this.classList.contains('route-column') ? Math.min(700, width) : width; }});
});
/** Makes a piece from the PDF (or from Markdown), and opens it as a person does. */
async function piece(page, {wide = false, name = 'paper.pdf', text = pdf(PAGES), type = 'application/pdf', language = 'en'} = {}) {
  if (!wide) await noColumn(page);
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const id = await page.evaluate(async ({name, text, type, language}) => {
    const form = new FormData();
    form.append('file', new File([text], name, {type}));
    form.append('title', 'Dried samples');
    form.append('language', 'unknown');
    form.append('preference_json', JSON.stringify({language}));
    form.append('paid_usage_approved', 'true');
    const answer = await fetch('/api/import', {method: 'POST', headers: {'x-distill': token}, body: form}), made = await answer.json();
    if (!answer.ok) throw new Error(JSON.stringify(made));
    for (let turn = 0; turn < 150; turn++) {
      const now = await (await fetch(`/api/jobs/${made.job.id}`)).json();
      if (now.state === 'complete') return now.generation_id || now.result?.generation_id;
      if (['failed', 'cancelled'].includes(now.state)) throw new Error(JSON.stringify(now).slice(0, 600));
      await new Promise(done => setTimeout(done, 200));
    }
    throw new Error('the job did not finish');
  }, {name, text, type, language});
  made.push(id);
  await page.evaluate(async id => { await loadLibrary(); openPage(id); }, id);
  const frame = page.frameLocator('#reader-frame');
  if (!wide) await openTexts(frame);
  return {id, frame};
}
/** The document's own words stand in closed boxes in the stops of the route: opens each, as a person does. */
async function openTexts(frame) {
  const boxes = frame.locator('.stop-texts details.source-text');
  await expect(boxes.first()).toBeAttached();
  for (const box of await boxes.all()) await box.locator('summary').first().click();
  await expect(frame.locator('.stop-texts details.source-text:not([open])')).toHaveCount(0);
}
const row = (frame, words) => frame.locator('.source-row', {hasText: words});
const button = (frame, words) => row(frame, words).locator('.open-original');
/** Searches the full text, in the closed part at the end of the page. */
async function search(frame, words) {
  const part = frame.locator('#source-browser');
  if (await part.getAttribute('open') === null) await part.locator('summary').first().click();
  await frame.locator('#source-search').fill(words);
}
/** The buttons of each element that names a place: in it, or beside the button, link or summary that holds it. */
const buttonsOfPlaces = frame => frame.locator('body').evaluate(() => [...document.querySelectorAll('[data-place-ids]')].map(place => {
  const holder = place.closest('button, a, summary');
  if (holder?.querySelector('.open-original')) return 'a button in a button, a link or a head';
  if (holder) return Number(Boolean(holder.nextElementSibling?.matches('.open-original')));
  return place.querySelectorAll('.open-original').length;
}));
/** Each place has one button, and no button stands anywhere else. */
async function oneButtonEach(frame) {
  await expect(async () => {
    const counts = await buttonsOfPlaces(frame);
    expect(counts.length).toBeGreaterThan(0);
    expect(counts.filter(count => count !== 1)).toEqual([]);
    expect(await frame.locator('.open-original').count()).toBe(counts.length);
  }).toPass({timeout: 5000});
}
/** Shows the piece with other quotes under its ideas: the test provider gives each idea one quote only. */
async function quotes(page, groups) {
  await page.route('**/page/reading*', async route => {
    const answer = await route.fetch(), html = await answer.text();
    const body = html.replace(/(id="learning-data">)([\s\S]*?)(<\/script>)/, (_, start, text, end) => {
      const data = JSON.parse(text), find = words => data.source.snippets.find(snippet => snippet.text.startsWith(words));
      data.knowledge.units.forEach(unit => { unit.evidence = groups.map(words => ({snippet_ids: words.map(word => find(word).id), quote: find(words[0]).text})); });
      return start + JSON.stringify(data).replace(/</g, '\\u003c') + end;
    });
    await route.fulfill({response: answer, body});
  });
}
/** Where the marks stand, in shares of the page. */
const marks = page => page.locator('.original-mark').evaluateAll(items => items.map(item => {
  const box = item.getBoundingClientRect(), whole = item.parentElement.getBoundingClientRect();
  return {left: (box.left - whole.left) / whole.width, right: (box.right - whole.left) / whole.width, top: (box.top - whole.top) / whole.height, bottom: (box.bottom - whole.top) / whole.height};
}));
/** Whether a mark lies around the text that starts at x, from the first line to the last one (points of the page). */
function around(mark, x, first, last) {
  const near = (share, points, whole, by) => Math.abs(share * whole - points) < by;
  expect(near(mark.left, x, 595, 6), `left ${mark.left * 595}`).toBe(true);
  expect(near(mark.top, 842 - first - 8, 842, 6), `top ${mark.top * 842}`).toBe(true);
  expect(near(mark.bottom, 842 - last + 2, 842, 6), `bottom ${mark.bottom * 842}`).toBe(true);
}
async function picture(page, name) {
  if (!pictures) return;
  fs.mkdirSync(pictures, {recursive: true});
  await page.screenshot({path: path.join(pictures, `${name}.png`)});
}

test('AC-P11: a place opens the page of the original with the passage marked: in a page, over a page break, in two columns', async ({page}) => {
  const errors = watch(page);
  await appWindow(page);
  const {frame} = await piece(page);
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 1 of 3');
  await expect(page.locator('#original-title')).toBeFocused();
  await expect(page.locator('#original-paper img')).toHaveJSProperty('complete', true);
  expect(await page.locator('#original-paper img').evaluate(image => image.naturalWidth)).toBeGreaterThan(1000);
  await expect(page.locator('#original-passages')).toContainText('The brown sample was dried');
  let found = await marks(page);
  expect(found).toHaveLength(1);
  around(found[0], 60, 500, 462.5);
  // The sheet stands at the mark.
  await expect(page.locator('.original-mark')).toBeInViewport();
  expect(await page.locator('#original-sheet').evaluate(sheet => sheet.scrollTop)).toBeGreaterThan(0);
  await expect(button(frame, 'The brown sample')).toHaveAttribute('aria-expanded', 'true');
  await picture(page, 'panel-middle');

  // Over a page break: a mark on each page, and the steps go from one to the other and end at the last page.
  await button(frame, 'The green sample').click();
  await expect(page.locator('#original-status')).toHaveText('The passage is on pages 1, 2.');
  await expect(button(frame, 'The brown sample')).toHaveAttribute('aria-expanded', 'false');
  found = await marks(page);
  expect(found).toHaveLength(1);
  around(found[0], 60, 100, 75);
  await expect(page.locator('#original-previous')).toBeDisabled();
  await page.locator('#original-next').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 2 of 3');
  found = await marks(page);
  expect(found).toHaveLength(1);
  around(found[0], 60, 760, 760);
  await page.locator('#original-next').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 3 of 3');
  expect(await marks(page)).toHaveLength(0);
  await expect(page.locator('#original-next')).toBeDisabled();
  await page.locator('#original-previous').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 2 of 3');

  // Two columns: a mark in each.
  await button(frame, 'Coffee is one').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 3 of 3');
  found = (await marks(page)).sort((one, other) => one.left - other.left);
  expect(found).toHaveLength(2);
  around(found[0], 50, 740, 690);
  around(found[1], 320, 740, 715);
  await picture(page, 'panel-columns');

  // Escape closes the panel and the focus is on the button again, also when the key is pressed in the page.
  await page.locator('#original-close').focus();
  await page.keyboard.press('Escape');
  await expect(page.locator('#original-panel')).toBeHidden();
  await expect(button(frame, 'Coffee is one')).toBeFocused();
  await expect(button(frame, 'Coffee is one')).toHaveAttribute('aria-expanded', 'false');
  await page.keyboard.press('Enter');
  await expect(page.locator('#original-title')).toHaveText('Original, page 3 of 3');
  await button(frame, 'The amber sample').focus();
  await page.keyboard.press('Escape');
  await expect(page.locator('#original-panel')).toBeHidden();
  expect(errors).toEqual([]);
});

test('AC-P11: a place that is drawn later has a button too, and in a place that is a button itself it stands beside it', async ({page}) => {
  await appWindow(page);
  const {frame} = await piece(page);
  await expect(button(frame, 'The brown sample')).toHaveCount(1);
  const id = await row(frame, 'The brown sample').getAttribute('data-snippet-id');
  await frame.locator('main').evaluate((main, id) => {
    const place = document.createElement('button');
    place.id = 'late'; place.textContent = '3.1, page 1'; place.dataset.placeIds = id;
    main.prepend(place);
  }, id);
  await expect(frame.locator('#late + .open-original')).toHaveAttribute('aria-label', 'Open the original: 3.1, page 1');
  await frame.locator('#late + .open-original').click();
  await expect(page.locator('#original-passages')).toContainText('The brown sample was dried');
  await frame.locator('#late').evaluate(place => place.remove());
  await expect(frame.locator('main > .open-original')).toHaveCount(0);
  await oneButtonEach(frame);
  // A search and another detail level draw parts of the page again: one button for each place, not two.
  await search(frame, 'white');
  await expect(frame.locator('.source-found')).toHaveCount(1);
  await oneButtonEach(frame);
  await search(frame, '');
  await frame.getByRole('button', {name: 'Detailed', exact: true}).click();
  await expect(frame.locator('.source-row')).toHaveCount(5);
  await expect(frame.locator('.source-row .open-original')).toHaveCount(5);
  await oneButtonEach(frame);
});

test('F24: in the one box of many sections each row keeps its button', async ({page}) => {
  await appWindow(page);
  const {id, frame} = await piece(page);
  await page.route('**/page/reading*', async route => {
    const answer = await route.fetch(), html = await answer.text();
    const body = html.replace(/(id="learning-data">)([\s\S]*?)(<\/script>)/, (_, start, text, end) => {
      const data = JSON.parse(text);
      data.document.groups = data.document.groups.flatMap(group => group.aside ? [group] : group.ids.map((one, at) => ({...group, head: at ? null : group.head, ids: [one]})));
      return start + JSON.stringify(data).replace(/</g, '\\u003c') + end;
    });
    await route.fulfill({response: answer, body});
  });
  await page.evaluate(id => openPage(id), id);
  const box = frame.locator('.source-texts');
  await expect(box.locator('>summary')).toHaveText(/^Read the original text \(5 parts\)/);
  await expect(box.locator('.source-row .open-original')).toHaveCount(5);
  await oneButtonEach(frame);
  await box.locator('>summary').click();
  await box.locator('.source-text', {hasText: 'The white sample'}).locator('summary').click();
  await button(frame, 'The white sample').click();
  await expect(page.locator('#original-passages')).toContainText('The white sample was dried');
});

test('in a wide window a row of the right column opens the page of the original', async ({page}) => {
  await appWindow(page);
  await page.setViewportSize({width: 1440, height: 900});
  const {frame} = await piece(page, {wide: true}), place = row(frame, 'The green sample');
  await expect(place).toBeHidden();
  await frame.locator('.chapter-note', {has: place}).locator('.side-source').click();
  await expect(place).toBeVisible();
  await button(frame, 'The green sample').click();
  await expect(page.locator('#original-passages')).toContainText('The green sample');
});

test('AC-P11: in the rows of the full text the place itself is the button, and it can be seen, named and pressed', async ({page}) => {
  await appWindow(page);
  const {frame} = await piece(page), place = row(frame, 'The green sample').locator('.source-link'), press = button(frame, 'The green sample');
  await expect(place).toHaveText('pages 1–2');
  await expect(frame.locator('.source-row').getByText('Open the original')).toHaveCount(0);
  await expect(press).toHaveAccessibleName('Pages 1–2, open the original');
  await expect(press).toHaveAttribute('title', 'Pages 1–2, open the original');
  // It looks like something to press before a mouse is over it, on both grounds.
  await expect(press.locator('svg')).toBeVisible();
  for (const theme of ['light', 'dark']) {
    const [line, contrast] = await press.evaluate((item, theme) => {
      document.documentElement.dataset.theme = theme;
      const light = colour => { const [r, g, b] = colour.match(/[\d.]+/g).map(part => part / 255).map(part => part <= .04045 ? part / 12.92 : ((part + .055) / 1.055) ** 2.4); return .2126 * r + .7152 * g + .0722 * b; };
      const [high, low] = [light(getComputedStyle(item).color), light(getComputedStyle(document.body).backgroundColor)].sort((one, other) => other - one);
      return [getComputedStyle(item).textDecorationLine, (high + .05) / (low + .05)];
    }, theme);
    expect(line).toBe('underline');
    expect(contrast).toBeGreaterThanOrEqual(4.5);
  }
  await frame.locator('.source-row .open-original').first().focus();
  await page.keyboard.press('Tab');
  expect(await frame.locator('.source-row .open-original').nth(1).evaluate(item => [item.matches(':focus-visible'), parseFloat(getComputedStyle(item).outlineWidth) >= 2])).toEqual([true, true]);
  // A row of one word is one line high.
  expect(await row(frame, 'The white sample').evaluate(item => {
    const words = item.querySelector('p'), kept = words.textContent, style = getComputedStyle(item);
    words.textContent = 'applied';
    const lines = (item.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom)) / parseFloat(getComputedStyle(words).lineHeight);
    words.textContent = kept;
    return lines;
  })).toBeLessThan(1.1);
  // Without its passages it is plain text again.
  const ids = await place.getAttribute('data-place-ids');
  await place.evaluate(item => { delete item.dataset.placeIds; });
  await expect(press).toHaveCount(0);
  await expect(place).toHaveText('pages 1–2');
  await place.evaluate((item, ids) => { item.dataset.placeIds = ids; }, ids);
  await press.press('Enter');
  await expect(page.locator('#original-status')).toHaveText('The passage is on pages 1, 2.');
  await page.locator('#original-close').click();
  // On a narrow window it is large enough for a finger, and it does not lie on the words under it.
  await page.setViewportSize({width: 375, height: 780});
  const [width, height, room] = await press.evaluate(item => {
    const box = item.getBoundingClientRect();
    return [box.width, box.height, item.closest('.source-row').querySelector('p').getBoundingClientRect().top - box.bottom];
  });
  expect(Math.min(width, height)).toBeGreaterThanOrEqual(44);
  expect(room).toBeGreaterThanOrEqual(0);
});

test('AC-P11: the place in a row has Vietnamese words in a Vietnamese piece', async ({page}) => {
  await appWindow(page);
  const {frame} = await piece(page, {language: 'vi'});
  await expect(row(frame, 'The brown sample').locator('.source-link')).toHaveText('trang 1');
  await expect(button(frame, 'The brown sample')).toHaveAccessibleName('Trang 1, xem trang gốc');
});

test('AC-P11: the evidence of an idea has one button for each place, and several quotes open their first page with all passages marked', async ({page}) => {
  await appWindow(page);
  await quotes(page, [['The amber sample'], ['The brown sample'], ['The white sample', 'The green sample']]);
  const {frame} = await piece(page);
  const box = frame.locator('.note-quotes').first(), panel = frame.locator('#detail-panel');
  await box.locator('summary').first().click();
  await oneButtonEach(frame);
  await expect(box.locator('.evidence-group')).toHaveCount(1);
  await expect(box.locator('.open-original')).toHaveCount(2);
  const twoQuotes = async () => {
    await expect(page.locator('#original-title')).toHaveText('Original, page 1 of 3');
    await expect(page.locator('#original-passages blockquote')).toHaveCount(2);
    await expect(page.locator('.original-mark')).toHaveCount(2);
    const found = (await marks(page)).sort((one, other) => one.top - other.top);
    around(found[0], 60, 760, 722.5);
    around(found[1], 60, 500, 462.5);
  };
  await box.locator('.evidence-group .open-original').click();
  await twoQuotes();
  await expect(box).toHaveAttribute('open', '');
  // One quote from two pages, the later page named first: the first page, and the other one is a step away.
  await box.locator('.evidence-block > .evidence-entry .open-original').click();
  await expect(page.locator('#original-status')).toHaveText('The passage is on pages 1, 2.');
  await expect(page.locator('#original-title')).toHaveText('Original, page 1 of 3');
  expect(await marks(page)).toHaveLength(1);
  await page.locator('#original-next').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 2 of 3');
  expect(await marks(page)).toHaveLength(2);
  await page.locator('#original-close').click();
  // The same evidence in the panel of the idea.
  await frame.locator('.note-idea-title').first().click();
  await expect(panel.locator('.open-original')).toHaveCount(2);
  await oneButtonEach(frame);
  await panel.locator('.evidence-group .open-original').click();
  await twoQuotes();
  await expect(panel).toHaveClass(/active/);
});

test('AC-P11: a place under a stop title, in a search result and in the head of a box keeps its own use beside its button', async ({page}) => {
  await appWindow(page);
  const {frame} = await piece(page), stop = frame.locator('.stop-place').first(), box = frame.locator('.note-quotes').first();
  const id = await row(frame, 'The white sample').getAttribute('data-snippet-id');
  // The page names the passages of a place; where it does not do so yet, the test does.
  const name = place => place.evaluate((node, id) => { node.dataset.placeIds ||= id; }, id);
  await name(stop);
  await oneButtonEach(frame);
  // Under a title the place itself is the button: no words of a second button beside it.
  await expect(stop.locator('.open-original')).toHaveClass(/in-row/);
  await expect(stop.locator('.open-original')).toHaveAccessibleName(/, open the original$/);
  await stop.locator('.open-original').click();
  await expect(page.locator('.original-mark').first()).toBeInViewport();
  await page.locator('#original-close').click();

  // A search result is a button that goes to the passage in the full text; the button of its place stands nearer to it than to the next one.
  await search(frame, 'sample');
  const found = frame.locator('.source-found');
  await expect(found).toHaveCount(4);
  for (const place of await frame.locator('.source-found-place').all()) await name(place);
  await oneButtonEach(frame);
  const [above, below] = await found.first().evaluate(result => {
    const button = result.nextElementSibling, box = button.getBoundingClientRect();
    return [box.top - result.getBoundingClientRect().bottom, button.nextElementSibling.getBoundingClientRect().top - box.bottom];
  });
  expect(above).toBeGreaterThanOrEqual(0);
  expect(below).toBeGreaterThanOrEqual(above + 6);
  await found.last().locator('+ .open-original').click();
  await expect(page.locator('#original-passages')).toContainText('The white sample was dried');
  await expect(frame.locator('#source-search')).toHaveValue('sample');
  await found.last().click();
  await expect(frame.locator('#source-search')).toHaveValue('');
  await expect(row(frame, 'The white sample')).toBeFocused();

  // In the head of a box: the button neither opens nor closes the box, and the head still does.
  const head = box.locator('summary').first();
  await name(head);
  await head.click();
  await oneButtonEach(frame);
  await box.locator('summary + .open-original').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 2 of 3');
  await expect(box).toHaveAttribute('open', '');
  await head.click();
  await expect(box).not.toHaveAttribute('open', '');
});

test('AC-P11: on a narrow window the panel covers the page, keeps the keyboard and has a way back', async ({page}) => {
  await page.setViewportSize({width: 390, height: 780});
  await appWindow(page);
  const {frame} = await piece(page);
  // The bar of the app lies over the lower edge of the window: the row comes to the middle first, as a person brings it.
  await button(frame, 'The brown sample').evaluate(item => item.scrollIntoView({block: 'center', behavior: 'instant'}));
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 1 of 3');
  const box = await page.locator('#original-panel').boundingBox();
  expect([box.x, box.y, box.width, box.height].map(Math.round)).toEqual([0, 0, 390, 780]);
  await expect(page.locator('.original-mark')).toBeInViewport();
  await picture(page, 'panel-narrow');
  for (let press = 0; press < 8; press++) {
    await page.keyboard.press('Tab');
    expect(await page.evaluate(() => $('original-panel').contains(document.activeElement))).toBe(true);
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await page.locator('#original-back').click();
  await expect(page.locator('#original-panel')).toBeHidden();
  await expect(button(frame, 'The brown sample')).toBeFocused();
});

test('AC-P12: without the original the panel says so in plain words and shows the saved passage', async ({page}) => {
  await appWindow(page);
  const {frame} = await piece(page);
  const words = await page.evaluate(() => ORIGINAL_TEXT.en);
  let state = '';
  await page.route('**/original?*', async route => {
    const answer = await (await route.fetch()).json();
    for (const key of ['page', 'pages', 'width', 'height', 'marks', 'picture']) delete answer[key];
    await route.fulfill({json: {...answer, state}});
  });
  for (state of ['not_kept', 'too_large', 'gone', 'changed', 'unreadable', 'reader_missing']) {
    await button(frame, 'The brown sample').click();
    await expect(page.locator('#original-problem')).toHaveText(words[state]);
    await expect(page.locator('#original-saved')).toBeVisible();
    await expect(page.locator('#original-passages blockquote')).toContainText('The brown sample was dried for two days');
    await expect(page.locator('#original-passages .hint')).toContainText('page 1');
    await expect(page.locator('#original-sheet')).toBeHidden();
    await expect(page.locator('#original-steps')).toBeHidden();
  }
  await picture(page, 'panel-gone');
  await page.unrouteAll({behavior: 'ignoreErrors'});
  // An engine that does not answer: the message of the app, and the next press asks again.
  await page.route('**/original?*', route => route.fulfill({status: 503, json: {detail: 'The library is busy.'}}));
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#original-problem')).toHaveText('The library is busy.');
  await page.unrouteAll({behavior: 'ignoreErrors'});
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 1 of 3');
  await expect(page.locator('#original-problem')).toBeHidden();
});

test('AC-P12: a browser, a printed page, an exported page, an edited page and a piece of another kind have no button', async ({page, browser}) => {
  await appWindow(page);
  const {id, frame} = await piece(page);
  await expect(button(frame, 'The brown sample')).toBeVisible();
  // On paper a place in the full text is plain text again, like the words beside it; every other button is gone.
  await page.emulateMedia({media: 'print'});
  await expect(row(frame, 'The brown sample').locator('.source-link')).toHaveText('page 1');
  await expect(row(frame, 'The brown sample').locator('.source-link')).toBeVisible();
  await expect(button(frame, 'The brown sample').locator('svg')).toBeHidden();
  expect(await button(frame, 'The brown sample').evaluate(item => {
    const own = getComputedStyle(item), text = getComputedStyle(item.closest('.source-row').querySelector('p'));
    return [own.textDecorationLine, own.borderTopWidth, own.color === text.color, own.fontWeight === text.fontWeight, own.backgroundColor];
  })).toEqual(['none', '0px', true, true, 'rgba(0, 0, 0, 0)']);
  await expect(frame.locator('.open-original').filter({hasText: 'Open the original'})).not.toHaveCount(0);
  await expect(frame.locator('.open-original:visible').filter({hasText: 'Open the original'})).toHaveCount(0);
  await page.emulateMedia({media: null});

  // The panel goes when the person starts to edit, and the page in edit mode has no buttons.
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 1 of 3');
  await page.locator('#page-edit').click();
  await expect(page.locator('#original-panel')).toBeHidden();
  await expect(frame.locator('.edit-tools, .edit-part-bar').first()).toBeAttached();
  await expect(frame.locator('.open-original')).toHaveCount(0);

  const exported = await page.evaluate(async id => (await fetch(`/api/generations/${id}/export`)).text(), id);
  const other = await browser.newPage();
  await noColumn(other);
  await other.goto('about:blank');
  await other.setContent(exported);
  await openTexts(other);
  await expect(other.locator('.source-row', {hasText: 'The brown sample'}).locator('.source-link')).toHaveText('page 1');
  await expect(other.locator('.open-original')).toHaveCount(0);
  await other.close();

  // The same piece in a browser: the script waits for the app window, which never speaks.
  const visitor = await browser.newPage();
  await noColumn(visitor);
  await visitor.goto('/#library');
  await visitor.evaluate(async id => { await loadLibrary(); openPage(id); }, id);
  const theirs = visitor.frameLocator('#reader-frame');
  await openTexts(theirs);
  await expect(row(theirs, 'The brown sample').locator('.source-link')).toHaveText('page 1');
  await expect(theirs.locator('.open-original')).toHaveCount(0);
  await visitor.close();

  const beans = Array.from({length: 40}, (_, at) => `Bean ${at + 1} loses water while the drum turns and the air grows warm.`).join('\n\n');
  const markdown = await piece(page, {name: 'beans.md', type: 'text/markdown', text: `# Beans\n\n${beans}`});
  await expect(row(markdown.frame, 'Bean 3 loses').first()).toBeAttached();
  await expect(markdown.frame.locator('.open-original')).toHaveCount(0);
});

test('the app window asks the engine only for passage ids that the page of this piece names', async ({page}) => {
  await appWindow(page);
  const {frame} = await piece(page);
  await expect(button(frame, 'The brown sample')).toBeVisible();
  const asked = [];
  page.on('request', request => { if (request.url().includes('/original')) asked.push(request.url()); });
  const say = message => frame.locator('body').evaluate((_, message) => window.parent.postMessage(message, '*'), message);
  for (const ids of [[], ['../../secret'], ['s000001', '..'], ['s000001&page=9'], [7], 's000001', Array.from({length: 401}, (_, at) => `s${String(at).padStart(6, '0')}`)]) await say({type: 'distill-original', ids});
  // Another window is not the reader's frame, whatever it says.
  await page.evaluate(() => window.postMessage({type: 'distill-original', ids: ['s000001']}, '*'));
  await page.waitForTimeout(300);
  await expect(page.locator('#original-panel')).toBeHidden();
  expect(asked).toEqual([]);
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 1 of 3');
  expect(asked).toHaveLength(1);
});

test('the original and the summary video share one place: who is asked for last has it, and the video comes back', async ({page}) => {
  await appWindow(page);
  await page.route(/\/api\/generations\/[^/]+\/video$/, async route => {
    const status = await (await route.fetch()).json();
    await route.fulfill({json: {...status, available: true, videos: {upright: {url: '/static/none.mp4', seconds: 20, bytes: 1000, voice: false, made_at: '2026-01-01T00:00:00Z'}}}});
  });
  const {frame} = await piece(page);
  await expect(page.locator('#video-panel')).toBeVisible();
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 1 of 3');
  await expect(page.locator('#video-panel')).toBeHidden();
  await expect(page.locator('#reader-video')).toHaveAttribute('aria-expanded', 'false');
  await page.locator('#reader-video').click();
  await expect(page.locator('#original-panel')).toBeHidden();
  await expect(page.locator('#video-panel')).toBeVisible();
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#video-panel')).toBeHidden();
  await page.locator('#original-close').click();
  await expect(page.locator('#video-panel')).toBeVisible();
});

test('the words of the panel exist in English and in Vietnamese', async ({page}) => {
  await page.goto('/#new');
  const [en, vi] = await page.evaluate(() => ['en', 'vi'].map(language => Object.entries(ORIGINAL_TEXT[language]).map(([key, value]) => [key, typeof value])));
  expect(vi).toEqual(en);
});
