// Change paper-profile (T4): the route of a document. One vertical line at the left with a stop for each chapter; it is the way to
// move. The words of a section stand inside their stop. Opening the page again offers the last stop.
const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
const {long, makePiece, noSideways, removeMade, watch} = require('./document-tools');
const pictures = process.env.DISTILL_DOCUMENT_PICTURES;

const PAPER = [
  '# Heat and water in roasted beans', 'Lan Tran and Minh Le', '## Abstract', long('The first bean', 6),
  '## 1. Introduction', long('A dry bean', 14), '## 2. Materials and Methods', long('A weighed bean', 4),
  '### 2.1. Beans', long('A green bean', 6), '### 2.2. Drum_and_a_very_long_word_that_does_not_break_anywhere_in_a_narrow_window', long('A turning bean', 6),
  '## 3. Results', '### 3.1. Loss of water', long('A warm bean', 24), '### 3.2. Colour of the beans after a long time in a warm drum with much air', long('A brown bean', 24),
  '## 4. Conclusions', 'A bean loses water in a warm drum.', '## Acknowledgements', 'The authors thank the pilot plant.',
  '## References', '1. Smith, A. Heat in small drums. 2011.', '2. Jones, B. Water in beans. 2013.',
].join('\n\n');
const make = (page, options = {}) => makePiece(page, {text: PAPER, ...options});
const pageOf = id => `/api/generations/${id}/page`;

test.afterEach(({page}) => removeMade(page));

const stops = page => page.locator('.route-stop');
const here = page => page.locator('.route-stop.here>.route-link .route-name');
const topOf = (page, at) => page.locator('.chapter-note').nth(at).evaluate(node => Math.round(node.getBoundingClientRect().top));
/** Scrolls as a person does, with the wheel, until the top of a stop stands `top` pixels under the top of the window. */
async function wheelTo(page, at, top = 60) {
  await page.mouse.move(700, 500);
  for (let turn = 0; turn < 8; turn++) {
    const left = await topOf(page, at) - top, before = await page.evaluate(() => scrollY);
    if (Math.abs(left) < 30) return;
    await page.mouse.wheel(0, left);
    await page.waitForTimeout(350);
    if (await page.evaluate(() => scrollY) === before) return;
  }
}
async function light(page, scheme) {
  if (scheme === 'light') await page.locator('#theme-toggle').click();
}
async function picture(page, name) {
  if (!pictures) return;
  fs.mkdirSync(pictures, {recursive: true});
  await page.screenshot({path: path.join(pictures, `${name}.png`), animations: 'disabled'});
}

for (const width of [1600, 1280, 900, 375]) for (const scheme of ['light', 'dark']) {
  test(`the route leads to every stop at ${width} px, ${scheme}`, async ({page}) => {
    const errors = watch(page), narrow = width <= 1100;
    await page.setViewportSize({width, height: 800});
    const id = await make(page);
    await page.goto(pageOf(id));
    await light(page, scheme);
    await expect(stops(page)).toHaveCount(6);
    const bar = page.locator('.route-bar'), open = async () => { if (narrow) { await bar.click(); await expect(page.locator('#route-body')).toBeVisible(); } };
    if (narrow) {
      await expect(page.locator('#route-body')).toBeHidden();
      await expect(bar).toContainText('Overview');
      await expect(bar).toContainText('1/6');
      // A tap opens it; Escape and a tap outside close it.
      await bar.click();
      await expect(bar).toHaveAttribute('aria-expanded', 'true');
      await page.keyboard.press('Escape');
      await expect(page.locator('#route-body')).toBeHidden();
      await expect(bar).toBeFocused();
      await bar.click();
      await page.mouse.click(width / 2, 790);
      await expect(page.locator('#route-body')).toBeHidden();
      await expect(bar).toHaveAttribute('aria-expanded', 'false');
    } else await expect(bar).toBeHidden();
    await open();
    await expect(page.locator('.route-stop .route-link .route-name')).toHaveText(['Overview', '1 Introduction', '2 Materials and Methods', '3.1 Loss of water', /^3\.2 Colour of the beans/, '4 Conclusions']);
    // The heading over the divided section stands above its first part.
    await expect(page.locator('.route-above')).toHaveCount(1);
    await expect(page.locator('.route-above')).toContainText('3 Results');
    await picture(page, `route-${width}-${scheme}`);
    if (narrow) await page.keyboard.press('Escape');
    for (const at of [3, 5, 1]) {
      await open();
      await page.locator('.route-link').nth(at).click();
      await expect.poll(() => topOf(page, at)).toBeLessThan(140);
      await expect(stops(page).nth(at)).toHaveClass(/here/);
      await expect(page.locator('.route-link[aria-current="step"]')).toHaveCount(1);
      if (narrow) {
        await expect(page.locator('#route-body')).toBeHidden();
        await expect(bar).toContainText(`${at + 1}/6`);
        // To open the bar does not move the text.
        await page.waitForTimeout(700);
        const before = await page.evaluate(() => scrollY);
        await bar.focus();
        await open();
        await page.keyboard.press('Escape');
        expect(await page.evaluate(() => scrollY)).toBe(before);
      }
    }
    expect(await noSideways(page)).toBeLessThanOrEqual(0);
    await page.locator('.source-text').evaluateAll(nodes => nodes.forEach(node => { node.open = true; }));
    expect(await noSideways(page)).toBeLessThanOrEqual(0);
    await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
    expect(await noSideways(page)).toBeLessThanOrEqual(0);
    expect(errors).toEqual([]);
  });
}

test('the mark follows the reading, also for a short last stop', async ({page}) => {
  const id = await make(page);
  await page.goto(pageOf(id));
  const seen = [], filled = [];
  for (let at = 0; at < 6; at++) {
    await wheelTo(page, at);
    seen.push(await here(page).textContent());
    filled.push(await page.locator('.route-fill').evaluate(node => node.offsetHeight));
  }
  expect(seen.map(name => name.split(' ')[0])).toEqual(['Overview', '1', '2', '3.1', '3.2', '4']);
  expect([...filled].sort((a, b) => a - b)).toEqual(filled);
  expect(filled[5]).toBeGreaterThan(filled[0]);
  // A stop that a person chose keeps its mark until the person scrolls.
  await page.locator('.route-link').nth(5).click();
  await page.waitForTimeout(1500);
  await expect(stops(page).nth(5)).toHaveClass(/here/);
  await page.locator('.route-link').nth(2).click();
  await page.waitForTimeout(700);
  await expect(stops(page).nth(2)).toHaveClass(/here/);
  await wheelTo(page, 1);
  await expect(stops(page).nth(1)).toHaveClass(/here/);
});

test('a short last stop at the end of the page is marked too', async ({page}) => {
  await page.setViewportSize({width: 1280, height: 1000});
  const id = await make(page);
  await page.goto(pageOf(id));
  // Without the views below there is no room to bring the last stop to the top.
  await page.evaluate(() => { for (const part of ['.learning-layout', '#view-nav', '#source-browser', 'footer']) document.querySelector(part).remove(); });
  await page.locator('.route-link').nth(5).click();
  await page.waitForTimeout(900);
  await expect(stops(page).nth(5)).toHaveClass(/here/);
  await wheelTo(page, 0);
  await expect(stops(page).nth(0)).toHaveClass(/here/);
  await page.mouse.move(700, 500);
  for (let turn = 0; turn < 40; turn++) { await page.mouse.wheel(0, 400); await page.waitForTimeout(30); }
  await expect(stops(page).nth(5)).toHaveClass(/here/);
});

test('in a window that shows the whole document the first stop is marked, and a chosen stop keeps its mark', async ({page}) => {
  const id = await make(page);
  await page.goto(pageOf(id));
  await page.evaluate(() => { for (const part of ['.learning-layout', '#view-nav', '#source-browser', 'footer']) document.querySelector(part).remove(); });
  await page.setViewportSize({width: 1280, height: await page.evaluate(() => document.documentElement.scrollHeight) + 200});
  await expect(stops(page).nth(0)).toHaveClass(/here/);
  // Nothing can scroll, so only the choice can move the mark.
  for (const at of [3, 1, 5]) {
    await page.locator('.route-link').nth(at).click();
    await page.waitForTimeout(700);
    await expect(stops(page).nth(at)).toHaveClass(/here/);
  }
});

test('the arrow keys move one stop while the route has the focus', async ({page}) => {
  const id = await make(page);
  await page.goto(pageOf(id));
  await page.locator('.route-link').nth(0).focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expect(page.locator('.route-link').nth(2)).toBeFocused();
  await expect(stops(page).nth(2)).toHaveClass(/here/);
  await expect.poll(() => topOf(page, 2)).toBeLessThan(140);
  await page.keyboard.press('ArrowUp');
  await expect(page.locator('.route-link').nth(1)).toBeFocused();
  await expect(stops(page).nth(1)).toHaveClass(/here/);
  await page.locator('#print-button').focus();
  await page.keyboard.press('ArrowDown');
  await expect(stops(page).nth(1)).toHaveClass(/here/);
});

test('the words of a section stand in their stop, and the stop in view opens its sub-sections', async ({page}) => {
  const errors = watch(page);
  const id = await make(page);
  await page.goto(pageOf(id));
  const methods = page.locator('.chapter-note').nth(2);
  await expect(methods.locator('.source-text')).toHaveCount(3);
  await expect(methods.locator('.source-text[open]')).toHaveCount(0);
  // More than two sections stand in one closed box; one or two stand by themselves.
  await expect(page.locator('.source-texts')).toHaveCount(1);
  await expect(methods.locator('.source-texts>summary')).toHaveText('Read the original text (3 parts)');
  await expect(methods.locator('.source-text:visible')).toHaveCount(0);
  await expect(methods.locator('.source-text summary').nth(1)).toContainText('Read the original text of section 2.1');
  // Only the stop in view shows its sub-sections.
  await expect(page.locator('.route-subs:visible')).toHaveCount(1);
  await page.locator('.route-link').nth(2).click();
  const sub = page.locator('.route-stop.here .route-subs a');
  await expect(sub).toHaveCount(2);
  await sub.nth(0).click();
  await expect(methods.locator('.source-text').nth(1)).toHaveAttribute('open', '');
  await expect(methods.locator('.source-text').nth(1)).toContainText('A green bean 1 loses water');
  await expect(methods.locator('.source-text').nth(1).locator('summary')).toBeFocused();
  await expect(methods.locator('.source-text').nth(1).locator('summary')).toBeInViewport();
  await expect(methods.locator('.source-text:visible')).toHaveCount(3);
  await expect(stops(page).nth(2)).toHaveClass(/here/);
  // Each passage once on the page; only what the AI did not read stays at the end.
  const ids = await page.locator('[data-snippet-id]').evaluateAll(nodes => nodes.map(node => node.dataset.snippetId));
  expect(new Set(ids).size).toBe(ids.length);
  expect(ids.length).toBe(await page.evaluate(() => JSON.parse(document.getElementById('learning-data').textContent).source.snippets.length));
  await expect(page.locator('#source-browser .source-group')).toHaveCount(2);
  await expect(page.locator('#source-browser .source-aside')).toHaveCount(2);
  // The place of a passage carries its passages, for the button that opens the original.
  const evidence = page.locator('.chapter-note .note-quotes [data-place-ids]').first();
  const named = (await evidence.getAttribute('data-place-ids')).split(' ');
  expect(ids).toEqual(expect.arrayContaining(named));
  expect(errors).toEqual([]);
});

test('the search and an idea open the stop that holds the passage', async ({page}) => {
  const errors = watch(page);
  const id = await make(page);
  await page.goto(pageOf(id));
  await page.locator('.route-tail a').filter({hasText: 'Search'}).click();
  await expect(page.locator('#source-search')).toBeFocused();
  await page.locator('#source-search').fill('a green bean 1 loses');
  await expect(page.locator('.source-found')).toHaveCount(1);
  await expect(page.locator('.source-found')).toContainText('section 2.1');
  await page.locator('.source-found').click();
  const passage = page.locator('.chapter-note').nth(2).locator('.source-row.highlight');
  await expect(passage).toBeFocused();
  await expect(passage).toBeInViewport();
  await expect(stops(page).nth(2)).toHaveClass(/here/);
  // A passage that the AI did not read is found in its place at the end.
  await page.locator('#source-search').fill('smith, a.');
  await page.locator('.source-found').click();
  await expect(page.locator('.source-aside .source-row.highlight')).toBeFocused();
  // From the quote of an idea to its passage.
  const idea = page.locator('.note-idea').first(), quotes = idea.locator('.note-quotes');
  await idea.locator('.quotes-button').click();
  await expect(quotes.locator('blockquote').first()).toBeVisible();
  await quotes.getByRole('button', {name: 'Show in the full text'}).first().click();
  await expect(page.locator('.chapter-note .highlight').first()).toBeInViewport();
  await expect(page.locator('.chapter-note .source-text[open]')).not.toHaveCount(0);
  expect(errors).toEqual([]);
});

// F24: each way into a text opens the box of the stop and the box of the section.
test('a link with "#", also in a saved file, opens both boxes and lands on the passage', async ({page, browser}, testInfo) => {
  const errors = watch(page), id = await make(page);
  await page.goto(pageOf(id));
  const wanted = await page.locator('.source-row', {hasText: 'A turning bean 1 loses'}).getAttribute('id');
  const heading = await page.locator('.source-texts .source-text>summary').nth(1).getAttribute('id');
  const lands = async (view, name) => {
    const node = view.locator(`#${name}`);
    await expect(node).toBeInViewport();
    await expect(view.locator('.source-texts')).toHaveAttribute('open', '');
    await expect(view.locator('.route-stop').nth(2)).toHaveClass(/here/);
    // Under the thin bar or the top of the window, not behind it.
    expect(await node.evaluate(item => item.getBoundingClientRect().top)).toBeGreaterThanOrEqual(0);
  };
  await page.evaluate(name => { location.hash = name; }, wanted);
  await lands(page, wanted);
  await page.goto('about:blank');
  await page.goto(`${pageOf(id)}#${heading}`);
  await lands(page, heading);
  const file = testInfo.outputPath('linked.html');
  fs.writeFileSync(file, await (await page.request.get(`/api/generations/${id}/export`)).text());
  const context = await browser.newContext({viewport: {width: 375, height: 800}}), saved = await context.newPage();
  await saved.goto(`file:///${file.replace(/\\/g, '/')}#${wanted}`);
  await lands(saved, wanted);
  await context.close();
  expect(errors).toEqual([]);
});

test('the links of an idea of a stop open in the panel below, and the panel leads back', async ({page}) => {
  const id = await make(page);
  await page.goto(pageOf(id));
  // An idea opens in its place (document-digest.spec.js); from there its links are one step away.
  await page.locator('.chapter-note .note-idea-title').first().click();
  const idea = page.locator('.chapter-note .idea-panel').first(), stop = await page.locator('.chapter-note').evaluateAll(nodes => nodes.findIndex(node => node.querySelector('.note-idea-title')));
  await idea.click();
  await expect(page.locator('#detail-panel')).toBeInViewport();
  await expect(stops(page).nth(stop)).toHaveClass(/here/);
  await page.locator('#detail-panel .back-link').click();
  await expect(idea).toBeInViewport();
  await expect(idea).toBeFocused();
});

test('above twelve stops the route still reaches every section', async ({page}) => {
  const parts = ['# A long report on beans'];
  const numbers = [];
  for (let chapter = 1; chapter <= 20; chapter++) {
    parts.push(`## ${chapter}. ${chapter === 1 ? 'Introduction' : `Bean number ${chapter}`}`, long(`Bean ${chapter}`, 5)); numbers.push(`${chapter}`);
    if (chapter % 2 === 0) { parts.push(`### ${chapter}.1. Heat of bean ${chapter}`, long(`Heat ${chapter}`, 5), `#### ${chapter}.1.1. Drum of bean ${chapter}`, long(`Drum ${chapter}`, 5)); numbers.push(`${chapter}.1`, `${chapter}.1.1`); }
  }
  expect(numbers.length).toBe(40);
  const id = await makePiece(page, {name: 'report.md', text: parts.join('\n\n')});
  await page.goto(pageOf(id));
  expect(await stops(page).count()).toBeLessThanOrEqual(12);
  const reached = new Set();
  for (let at = 0; at < await stops(page).count(); at++) {
    await page.locator('.route-link').nth(at).click();
    await expect(stops(page).nth(at)).toHaveClass(/here/);
    for (const name of await page.locator('.route-stop.here').locator('.route-link, .route-subs a').locator('.route-name').allTextContents()) reached.add((name.match(/^\d+(\.\d+)*/) || [name])[0]);
  }
  // The title of the document stands before its first heading, in a part of its own.
  expect([...reached].filter(name => name !== 'Opening').sort()).toEqual(numbers.sort());
  // The last level leads to its own text.
  const last = page.locator('.route-stop.here .route-subs a').last();
  await last.click();
  await expect(page.locator('.source-text[open]').last()).toContainText('Drum 20 1 loses water');
});

test('a Vietnamese piece has common headings in Vietnamese beside the heading of the document', async ({page}) => {
  const id = await make(page, {language: 'vi'});
  await page.goto(pageOf(id));
  await expect(page.locator('.route-link .route-name')).toHaveText(['Tổng quan', '1 Mở đầu', '2 Vật liệu và phương pháp', '3.1 Loss of water', /^3\.2 Colour/, '4 Kết luận']);
  await expect(page.locator('.chapter-note').nth(2).locator('.chapter-head')).toContainText('Materials and Methods');
  await expect(page.locator('.source-text summary').nth(3)).toContainText('Đọc nguyên văn mục 2');
});

test('a document without headings says that Distill divided it', async ({page}) => {
  const id = await makePiece(page, {name: 'flat.md', text: Array.from({length: 24}, (_, at) => long(`Bean ${at}`, 12)).join('\n\n')});
  await page.goto(pageOf(id));
  await expect(page.locator('.route-note')).toHaveText('The document has no clear sections; Distill divided it');
  await expect(page.locator('.route-link .route-name').first()).toHaveText('Part 1');
});

test('a document of one short text has a route too', async ({page}) => {
  const id = await makePiece(page, {name: 'note.md', text: long('One bean', 6)});
  await page.goto(pageOf(id));
  await expect(stops(page)).toHaveCount(1);
  await expect(stops(page).first()).toHaveClass(/here/);
  await expect(page.locator('.source-text')).toHaveCount(1);
});

test('opening the page again in the app offers the last stop and does not jump', async ({page}) => {
  const errors = watch(page);
  await page.setViewportSize({width: 1700, height: 900});
  const id = await make(page), frame = page.frameLocator('#reader-frame');
  const open = async () => { await page.goto('/#new'); await page.reload(); await page.evaluate(id => openPage(id), id); await expect(frame.locator('.route-stop').first()).toHaveClass(/here/); };
  await open();
  await expect(frame.locator('.route-resume')).toHaveCount(0);
  await frame.locator('.route-link').nth(3).click();
  await expect(frame.locator('.route-stop').nth(3)).toHaveClass(/here/);
  await page.waitForTimeout(400);
  await open();
  await expect(frame.locator('.route-resume')).toHaveText('Continue at 3.1 Loss of water');
  await expect(frame.locator('.source-texts')).not.toHaveAttribute('open', '');
  await page.waitForTimeout(500);
  await expect(frame.locator('.route-stop').first()).toHaveClass(/here/);
  await frame.locator('.route-resume').click();
  await expect(frame.locator('.route-stop').nth(3)).toHaveClass(/here/);
  await expect(frame.locator('.chapter-note').nth(3).locator('.chapter-head h3')).toBeInViewport();
  expect(errors).toEqual([]);
});

test('a saved file remembers the stop by itself and works without the app', async ({page, browser}, testInfo) => {
  const id = await make(page);
  const text = await page.evaluate(async id => (await fetch(`/api/generations/${id}/export`)).text(), id);
  const file = testInfo.outputPath('saved.html');
  fs.writeFileSync(file, text);
  const context = await browser.newContext(), saved = await context.newPage(), errors = watch(saved), asked = [];
  saved.on('request', request => { if (!request.url().startsWith('file:')) asked.push(request.url()); });
  await saved.goto(`file:///${file.replace(/\\/g, '/')}`);
  await saved.locator('.route-link').nth(4).click();
  await expect(stops(saved).nth(4)).toHaveClass(/here/);
  await saved.waitForTimeout(400);
  await saved.goto('about:blank');
  await saved.goto(`file:///${file.replace(/\\/g, '/')}`);
  await expect(saved.locator('.route-resume')).toContainText('Continue at 3.2 Colour of the beans');
  expect(await saved.evaluate(() => scrollY)).toBe(0);
  expect(asked).toEqual([]);
  expect(errors).toEqual([]);
  await context.close();
});

test('the page editor of a document edits, hides and undoes, with the route beside it', async ({page}) => {
  const errors = watch(page);
  page.on('dialog', dialog => dialog.accept());
  await page.setViewportSize({width: 1700, height: 900});
  const id = await make(page), frame = page.frameLocator('#reader-frame');
  await page.evaluate(id => openPage(id), id);
  await page.locator('#page-edit').click();
  await expect(frame.locator('.edit-tools')).toBeVisible();
  await expect(frame.locator('.route-resume')).toHaveCount(0);
  await frame.locator('.route-link').nth(2).click();
  await expect(frame.locator('.route-stop').nth(2)).toHaveClass(/here/);
  await expect(frame.locator('.chapter-note').nth(2).locator('.chapter-head h3')).toBeInViewport();
  // The bar of the editor does not cover the route.
  const [bar, first] = [await frame.locator('.edit-tools').boundingBox(), await frame.locator('.route-stop').first().boundingBox()];
  expect(first.y).toBeGreaterThanOrEqual(bar.y + bar.height - 1);
  // The box of many sections works in the editor too, with all its rows.
  await frame.locator('.route-stop.here .route-subs a').nth(1).click();
  await expect(frame.locator('.source-texts .source-text:visible')).toHaveCount(3);
  await expect(frame.locator('.source-text[open] .source-row p')).toContainText('A turning bean 1 loses');
  await expect(frame.locator('.source-text[open]')).toBeInViewport();
  const question = frame.locator('.main-question [data-field]');
  await question.fill('What does a warm drum do to a bean?');
  // The quote of an idea can be hidden where it stands in the stop.
  const idea = frame.locator('.note-idea').first(), quotes = idea.locator('.note-quotes');
  await idea.locator('.quotes-button').click();
  await quotes.locator('.evidence-entry .edit-hide').first().click();
  await expect(quotes.locator('.evidence-entry').first()).toHaveClass(/part-hidden/);
  await expect(page.locator('#edit-status')).toContainText('2 changes');
  await page.locator('#edit-save').click();
  await expect(page.locator('#edit-bar')).toBeHidden();
  await expect(frame.locator('.main-question')).toHaveText('What does a warm drum do to a bean?');
  await expect(frame.locator('.route-stop')).toHaveCount(6);
  await page.locator('#page-edit').click();
  await frame.getByRole('button', {name: /^Undo/}).click();
  await expect(frame.locator('.main-question')).not.toHaveText('What does a warm drum do to a bean?');
  // Hiding the full text takes the words out of the stops too.
  await frame.locator('.edit-part-row', {hasText: 'also left out of the full text'}).locator('.edit-hide').click();
  await page.locator('#edit-save').click();
  await expect(page.locator('#edit-bar')).toBeHidden();
  await expect(frame.locator('.route-stop')).toHaveCount(6);
  await expect(frame.locator('.source-text')).toHaveCount(0);
  await expect(frame.locator('.route-subs a')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('Ask AI changes an idea of a stop, and one Undo takes it back', async ({page}) => {
  const errors = watch(page);
  await page.setViewportSize({width: 1700, height: 900});
  const id = await make(page), frame = page.frameLocator('#reader-frame'), box = frame.locator('.ask-box');
  await page.evaluate(id => openPage(id), id);
  await page.locator('#page-edit').click();
  await expect(frame.locator('.edit-tools')).toBeVisible();
  // The idea is opened from its stop; its text stands in the panel.
  const idea = frame.locator('.chapter-note .note-idea-title').first();
  await idea.click();
  const summary = frame.locator('.detail-summary [data-field]'), before = await summary.textContent();
  await summary.click();
  await frame.locator('.ask-tools').getByRole('button', {name: 'Ask AI'}).click();
  await box.locator('textarea').fill('Say it more clearly');
  await box.getByRole('button', {name: 'Ask', exact: true}).click();
  await expect(summary).toHaveText(`${before} more clearly`);
  await box.getByRole('button', {name: 'Apply'}).click();
  await expect(page.locator('#notice')).toHaveText('AI text applied and saved. Undo takes it back.');
  await expect(frame.locator('.route-stop')).toHaveCount(6);
  const saved = async () => (await page.request.get(`/api/generations/${id}/export`)).text();
  expect(await saved()).toContain(`${before} more clearly`);
  await frame.locator('.route-link').nth(1).click();
  await expect(frame.locator('.route-stop').nth(1)).toHaveClass(/here/);
  await frame.getByRole('button', {name: /^Undo/}).click();
  await expect(page.locator('#notice')).toHaveText('Undone.');
  expect(await saved()).not.toContain(`${before} more clearly`);
  await expect(frame.locator('.route-stop')).toHaveCount(6);
  expect(errors).toEqual([]);
});

test('the print has the ideas and leaves out the closed text on purpose', async ({page}) => {
  const id = await make(page);
  await page.goto(pageOf(id));
  await page.locator('.source-text summary').nth(1).click();
  await page.emulateMedia({media: 'print'});
  await page.evaluate(() => dispatchEvent(new Event('beforeprint')));
  await expect(page.locator('.route')).toBeHidden();
  await expect(page.locator('.print-text-note')).toContainText('not printed');
  await expect(page.locator('.source-text:visible')).toHaveCount(1);
  await expect(page.locator('.source-texts')).toBeHidden();
  // An open section in an open box is printed without the line of the box; a closed box prints nothing.
  await page.locator('.source-texts').evaluate(box => { box.open = true; box.querySelectorAll('.source-text')[1].open = true; });
  await expect(page.locator('.source-text:visible')).toHaveCount(2);
  await expect(page.locator('.source-texts>summary')).toBeHidden();
  await expect(page.locator('.source-text:visible').last()).toContainText('A green bean 1 loses');
  await page.locator('.source-texts').evaluate(box => { box.open = false; });
  await expect(page.locator('.source-text:visible')).toHaveCount(1);
  await expect(page.locator('.chapter-note').first()).toBeVisible();
  await expect(page.locator('#print-reference')).toBeVisible();
  await expect(page.locator('#source-browser')).toBeHidden();
  const [column, body] = await page.evaluate(() => ['.route-column', 'body'].map(part => document.querySelector(part).getBoundingClientRect().width));
  expect(column).toBeGreaterThan(body * .9);
});

const PLACES = [
  '# Heat in beans', '## 1. Introduction to the heat of a dry bean', long('A dry bean', 10), '## 2. Results',
  '### 2.1. Determination of Glass Transition Temperature', 'Table 1. Heat of three beans.', 'Green | 20 | 0.48', 'Light | 21 | 0.39', 'Dark | 22 | 0.38', long('A warm bean', 24),
  '### 2.2. Loss of water of a brown bean in the drum', long('A brown bean', 24), '## 3. Conclusions on the loss of water in all beans', 'A bean loses water in a warm drum.',
].join('\n\n');

for (const width of [1280, 375]) test(`the name of the stop in view shows as much as before, at ${width} px`, async ({page}) => {
  await page.setViewportSize({width, height: 900});
  const id = await make(page, {text: PLACES});
  await page.goto(pageOf(id));
  const open = async () => { if (width <= 1100) await page.locator('.route-bar').click(); };
  // The height of the line, and the length of the name on each of its lines.
  const sizes = () => page.locator('.route-link').evaluateAll(links => links.map(link => {
    const name = document.createRange();
    name.selectNodeContents(link.querySelector('.route-name').lastChild);
    return [link.offsetHeight, ...[...name.getClientRects()].map(part => Math.round(part.width))];
  }));
  await open();
  const before = await sizes(), count = before.length;
  expect(count).toBeGreaterThan(3);
  for (let at = 0; at < count; at++) {
    await page.locator('.route-link').nth(at).click();
    await expect(stops(page).nth(at)).toHaveClass(/here/);
    // The thin bar holds the whole name too, and keeps its height.
    if (width <= 1100) {
      const [below, aside, height] = await page.locator('.route-now').evaluate(node => [node.scrollHeight - node.clientHeight, node.scrollWidth - node.clientWidth, node.closest('.route-bar').offsetHeight]);
      expect(Math.max(below, aside)).toBeLessThanOrEqual(2);
      expect(height).toBe(52);
    }
    await open();
    expect((await sizes())[at]).toEqual(before[at]);
  }
});

/** Shows the page of a piece with other quotes under its first idea: the test provider gives each idea one quote only. */
async function quote(page, address, choose) {
  await page.route(address, async route => {
    const answer = await route.fetch(), html = await answer.text();
    const body = html.replace(/(id="learning-data">)([\s\S]*?)(<\/script>)/, (_, start, text, end) => {
      const data = JSON.parse(text), snippets = data.source.snippets;
      const evidence = choose(words => { const found = snippets.find(snippet => snippet.text.startsWith(words)); return {snippet_ids: [found.id], quote: found.text}; }, data);
      data.knowledge.units.forEach(unit => { unit.evidence = evidence; });
      return start + JSON.stringify(data).replace(/</g, '\\u003c') + end;
    });
    await route.fulfill({response: answer, body});
  });
}
const rows = pick => [pick('Table 1.'), pick('Green'), pick('Light'), pick('A brown bean'), pick('Dark')];

test('neighbouring quotes of one place stand together, with one place and one button', async ({page}) => {
  const errors = watch(page), id = await make(page, {text: PLACES});
  await quote(page, `**${pageOf(id)}`, rows);
  await page.goto(pageOf(id));
  const idea = page.locator('.note-idea').first(), box = idea.locator('.note-quotes');
  await idea.locator('.quotes-button').click();
  // Every quote stays, in the order of the idea.
  await expect(box.locator('blockquote')).toHaveText([/^Table 1/, /^Green/, /^Light/, /^A brown bean/, /^Dark/]);
  for (let at = 0; at < 5; at++) await expect(box.locator('blockquote').nth(at)).toBeVisible();
  await expect(box.locator('[data-place-ids]')).toHaveText(['section 2.1', 'section 2.2', 'section 2.1']);
  await expect(box.getByRole('button', {name: 'Show in the full text'})).toHaveCount(3);
  await expect(box.locator('.source-context')).toHaveCount(3);
  const ids = (await box.locator('[data-place-ids]').first().getAttribute('data-place-ids')).split(' ');
  expect(new Set(ids).size).toBe(3);
  // The one button shows all the passages of the group.
  await box.getByRole('button', {name: 'Show in the full text'}).first().click();
  for (const one of ids) await expect(page.locator(`#source-${one}`)).toHaveClass(/highlight/);
  await expect(page.locator('.source-row.highlight')).toHaveCount(3);
  await expect(page.locator(`#source-${ids[0]}`)).toBeInViewport();
  // The context names each passage once.
  await box.locator('.source-context summary').first().click();
  const words = await box.locator('.source-context').first().locator('p').allTextContents();
  expect(new Set(words).size).toBe(words.length);
  expect(words.filter(text => /^(Table 1|Green|Light)/.test(text))).toHaveLength(3);
  // The panel of the idea shows its evidence in the same way.
  await idea.locator('.note-idea-title').click();
  await idea.locator('.idea-panel').click();
  await expect(page.locator('#detail-panel blockquote')).toHaveCount(5);
  await expect(page.locator('#detail-panel .evidence-block [data-place-ids]')).toHaveCount(3);
  expect(errors).toEqual([]);
});

test('each quote of a group keeps its own eye in the editor, and a page without its full text keeps the group', async ({page}) => {
  const errors = watch(page);
  await page.setViewportSize({width: 1700, height: 900});
  const id = await make(page, {text: PLACES}), frame = page.frameLocator('#reader-frame'), idea = frame.locator('.note-idea').first(), box = idea.locator('.note-quotes');
  await quote(page, new RegExp(`/api/generations/${id}/page/(edit|reading)`), rows);
  await page.evaluate(id => openPage(id), id);
  await page.locator('#page-edit').click();
  await idea.locator('.quotes-button').click();
  await expect(box.locator('.edit-hide')).toHaveCount(5);
  await box.locator('.edit-hide').nth(1).click();
  await expect(box.locator('.evidence-entry').nth(1)).toHaveClass(/part-hidden/);
  await expect(box.locator('.evidence-entry.part-hidden')).toHaveCount(1);
  await expect(box.locator('[data-place-ids]')).toHaveCount(3);
  await box.locator('.edit-hide').nth(1).click();
  await frame.locator('.edit-part-row', {hasText: 'also left out of the full text'}).locator('.edit-hide').click();
  await page.unroute(new RegExp(`/api/generations/${id}/page/(edit|reading)`));
  await page.locator('#edit-save').click();
  await expect(page.locator('#edit-bar')).toBeHidden();
  // The saved page now holds only the passages that its ideas and answers cite; the test takes the first of them: two more stand beside it here.
  await quote(page, new RegExp(`/api/generations/${id}/page/reading`), (_, data) => {
    const [first] = data.source.snippets, [section] = data.document.places[first.id];
    [['more1', section], ['more2', 'section 9']].forEach(([id, place]) => { data.source.snippets.push({...first, id, text: `Words of ${id}`}); data.document.places[id] = [place, null, null]; });
    return [first, ...data.source.snippets.slice(-2)].map(({id, text}) => ({snippet_ids: [id], quote: text}));
  });
  await page.evaluate(id => openPage(id), id);
  await idea.locator('.quotes-button').click();
  await expect(box.locator('blockquote')).toHaveCount(3);
  await expect(box.locator('[data-place-ids]')).toHaveCount(2);
  await expect(box.getByRole('button', {name: 'Show in the full text'})).toHaveCount(0);
  await expect(box.locator('.source-context').first().locator('p')).toHaveCount(2);
  expect(errors).toEqual([]);
});
