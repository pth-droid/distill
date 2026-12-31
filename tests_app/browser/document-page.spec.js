// Change paper-profile (T3): the page of a piece made from a document. Its full text stands by section, inside the stops of the
// route (T4: document-route.spec.js), with what the AI did not read at the end; the words are the words of a document.
const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
const {long, makePiece, noSideways, removeMade, watch} = require('./document-tools');
// A folder for pictures of the page, for a person who wants to look at it.
const pictures = process.env.DISTILL_DOCUMENT_PICTURES;
const TALK = /transcript|speaker|timestamp|bản chép|chép lời|người nói|diễn giả|mốc thời gian|video gốc/i;

const PAPER = [
  '# Heat and water in roasted beans', 'Lan Tran and Minh Le', '## Abstract', long('The first bean', 6),
  '## 1. Introduction', long('A dry bean', 12), '## 2. Results', '### 2.1. Loss of water', long('A warm bean', 12),
  '### 2.2. Colour_and_a_very_long_word_that_does_not_break_anywhere_in_a_narrow_window', long('A brown bean', 12),
  '## 3. Conclusions', long('A cooled bean', 8), '## Acknowledgements', 'The authors thank the pilot plant.',
  '## References', '1. Smith, A. Heat in small drums. 2011.', '2. Jones, B. Water in beans. 2013.',
].join('\n\n');

const make = (page, options = {}) => makePiece(page, {text: PAPER, ...options});
test.afterEach(({page}) => removeMade(page));
async function picture(page, name) {
  if (!pictures) return;
  fs.mkdirSync(pictures, {recursive: true});
  await page.screenshot({path: path.join(pictures, `${name}.png`), animations: 'disabled'});
}

for (const [width, scheme] of [[1280, 'light'], [1280, 'dark'], [375, 'light'], [375, 'dark']]) {
  test(`the full text of a document stands by section, at ${width} px, ${scheme}`, async ({page}) => {
    const errors = watch(page);
    await page.setViewportSize({width, height: 900});
    const id = await make(page);
    await page.goto(`/api/generations/${id}/page`);
    await expect(page).toHaveTitle(/Heat and water in roasted beans/);
    // The page opens dark; its button changes it.
    if (scheme === 'light') await page.locator('#theme-toggle').click();
    const paper = await page.evaluate(() => getComputedStyle(document.body).backgroundColor.match(/\d+/g).slice(0, 3).reduce((sum, part) => sum + Number(part), 0) / 3);
    if (scheme === 'light') expect(paper).toBeGreaterThan(200); else expect(paper).toBeLessThan(60);
    const browser = page.locator('#source-browser');
    // By the keyboard alone: the search and the parts set aside open with Enter, and the search field is the next stop.
    await browser.locator('summary').focus();
    await page.keyboard.press('Enter');
    await expect(browser).toHaveAttribute('open', '');
    await page.keyboard.press('Tab');
    await expect(page.locator('#source-search')).toBeFocused();
    // The words of each section stand in a stop, in the order of the document.
    await page.locator('.source-text').evaluateAll(nodes => nodes.forEach(node => { node.open = true; }));
    const seen = await page.locator('.source-text summary, .source-head').evaluateAll(nodes => nodes.map(node => node.querySelector('.source-text-title')?.textContent || node.textContent));
    expect(seen.slice(2)).toEqual(['Introduction', '2. Results', 'Loss of water', 'Colour_and_a_very_long_word_that_does_not_break_anywhere_in_a_narrow_window', 'Conclusions']);
    expect(seen[1]).toContain('“Abstract”');
    // What the AI did not read is marked, stands at the end, and only that.
    const aside = page.locator('.source-aside');
    await expect(aside.locator('.source-group-title')).toHaveText([/^Author statements/, /^References/]);
    await expect(aside.last().locator('.source-group-title')).toContainText('Not read by the AI');
    await expect(aside.last()).toContainText('Smith, A.');
    await expect(page.locator('.chapter-note').filter({hasText: 'Not read by the AI'})).toHaveCount(0);
    // Every passage once.
    const ids = await page.locator('[data-snippet-id]').evaluateAll(nodes => nodes.map(node => node.dataset.snippetId));
    expect(new Set(ids).size).toBe(ids.length);
    expect(await noSideways(page)).toBeLessThanOrEqual(0);
    await browser.evaluate(node => node.scrollIntoView({behavior: 'instant'}));
    await picture(page, `made-${width}-${scheme}`);
    // The words that a person can meet on the page, its hidden parts and its labels too.
    const words = await page.evaluate(() => {
      const copy = document.body.cloneNode(true);
      copy.querySelectorAll('script,style').forEach(node => node.remove());
      const labels = [...copy.querySelectorAll('[aria-label],[title],[placeholder]')].flatMap(node => ['aria-label', 'title', 'placeholder'].map(name => node.getAttribute(name) || ''));
      return copy.textContent + labels.join(' ');
    });
    expect(words).not.toMatch(TALK);
    // Nobody named the language of this document: there is no line for it.
    await expect(page.locator('#source-meta')).toContainText('Document: Markdown');
    await expect(page.locator('#source-meta')).not.toContainText('language');
    expect(errors).toEqual([]);
  });
}

test('the search finds a passage in its section, and an idea leads to its passage', async ({page}) => {
  const errors = watch(page);
  const id = await make(page);
  await page.goto(`/api/generations/${id}/page`);
  await page.locator('#source-browser summary').click();
  await page.locator('#source-search').fill('smith, a.');
  await expect(page.locator('.source-found')).toHaveCount(1);
  await expect(page.locator('.source-found')).toContainText('References');
  await expect(page.locator('#source-result-count')).toContainText('1 passages');
  await page.locator('#source-search').fill('no such words');
  await expect(page.locator('.source-found')).toHaveCount(0);
  // From an idea to its passage, also after a search and with the full text closed.
  await page.evaluate(() => { document.getElementById('source-browser').open = false; });
  // The box with the source support of the overview, at the end of the page. The quotes under an idea stay hidden until
  // their own button is pressed, so the first button of the page is not one a person can reach.
  const show = page.locator('.limitation-box').getByRole('button', {name: 'Show in the full text', includeHidden: true}).first();
  await show.evaluate(button => { for (let node = button; node; node = node.parentElement) if (node.tagName === 'DETAILS') node.open = true; });
  await show.focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('.chapter-note .source-text[open]')).not.toHaveCount(0);
  await expect(page.locator('.chapter-note .highlight').first()).toBeFocused();
  expect(errors).toEqual([]);
});

test('a Vietnamese piece has Vietnamese words, and a typed title wins', async ({page}) => {
  const id = await make(page, {title: 'Hạt cà phê của tôi', language: 'vi'});
  await page.goto(`/api/generations/${id}/page`);
  await expect(page).toHaveTitle(/Hạt cà phê của tôi/);
  await page.locator('#source-browser summary').click();
  await expect(page.locator('#source-meta')).toContainText('Tài liệu: Markdown');
  await expect(page.locator('#source-meta')).not.toContainText('Ngôn ngữ nguồn');
  await expect(page.locator('.source-aside').last().locator('.source-group-title')).toContainText('Tài liệu tham khảo');
  await expect(page.locator('.source-aside').last().locator('.source-group-title')).toContainText('AI không đọc phần này');
  expect(await page.locator('body').innerText()).not.toMatch(TALK);
});

test('a language that was named still shows', async ({page}) => {
  const id = await make(page, {named: 'fr'});
  await page.goto(`/api/generations/${id}/page`);
  await expect(page.locator('#source-meta')).toContainText('Source language: fr');
});

test('a document without headings says that Distill divided it', async ({page}) => {
  const id = await make(page, {name: 'flat.md', text: Array.from({length: 24}, (_, at) => long(`Bean ${at}`, 12)).join('\n\n')});
  await page.goto(`/api/generations/${id}/page`);
  await expect(page.locator('#chapter-notes .source-group-note').first()).toHaveText('The document has no clear sections; Distill divided it.');
});
