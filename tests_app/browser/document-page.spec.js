// Change paper-profile (T3): the page of a piece made from a document. Its full text stands by section, with what the AI did not
// read at the end; a passage is named by its section and page; the words are the words of a document.
const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
// A folder for pictures of the page, for a person who wants to look at it.
const pictures = process.env.DISTILL_DOCUMENT_PICTURES;
const TALK = /transcript|speaker|timestamp|bản chép|chép lời|người nói|diễn giả|mốc thời gian|video gốc/i;

const long = (word, times) => Array.from({length: times}, (_, at) => `${word} ${at + 1} loses water while the drum turns and the air grows warm.`).join(' ');
const PAPER = [
  '# Heat and water in roasted beans', 'Lan Tran and Minh Le', '## Abstract', long('The first bean', 6),
  '## 1. Introduction', long('A dry bean', 12), '## 2. Results', '### 2.1. Loss of water', long('A warm bean', 12),
  '### 2.2. Colour_and_a_very_long_word_that_does_not_break_anywhere_in_a_narrow_window', long('A brown bean', 12),
  '## 3. Conclusions', long('A cooled bean', 8), '## Acknowledgements', 'The authors thank the pilot plant.',
  '## References', '1. Smith, A. Heat in small drums. 2011.', '2. Jones, B. Water in beans. 2013.',
].join('\n\n');

const made = [];
test.afterEach(async ({page}) => {
  if (!made.length) return;
  await page.goto('/#new');
  await page.evaluate(async ids => { for (const id of ids) await fetch(`/api/generations/${id}`, {method: 'DELETE', headers: {'x-distill': token}}); }, made.splice(0));
});
function watch(page) {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  return errors;
}
/** Makes a piece from a document through the form, as a person does, and gives its id. */
async function make(page, {name = 'beans.md', text = PAPER, title = '', language = 'en', named = 'unknown'} = {}) {
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const id = await page.evaluate(async ({name, text, title, language, named}) => {
    const form = new FormData();
    form.append('file', new File([text], name, {type: 'text/markdown'}));
    form.append('title', title);
    form.append('language', named);
    form.append('preference_json', JSON.stringify({language}));
    form.append('paid_usage_approved', 'true');
    const answer = await fetch('/api/import', {method: 'POST', headers: {'x-distill': token}, body: form});
    const made = await answer.json(), job = made.job;
    if (!answer.ok) throw new Error(JSON.stringify(made));
    let now = null;
    for (let turn = 0; turn < 100; turn++) {
      now = await (await fetch(`/api/jobs/${job.id}`)).json();
      if (now.state === 'complete') return now.generation_id || now.result?.generation_id;
      if (['failed', 'cancelled'].includes(now.state)) throw new Error(now.message);
      await new Promise(done => setTimeout(done, 200));
    }
    throw new Error(`the job did not finish: ${JSON.stringify(now).slice(0, 600)}`);
  }, {name, text, title, language, named});
  expect(id).toBeTruthy();
  made.push(id);
  return id;
}
async function picture(page, name) {
  if (!pictures) return;
  fs.mkdirSync(pictures, {recursive: true});
  await page.screenshot({path: path.join(pictures, `${name}.png`), animations: 'disabled'});
}
const noSideways = page => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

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
    // By the keyboard alone: the full text opens with Enter, and the search field is the next stop.
    await browser.locator('summary').focus();
    await page.keyboard.press('Enter');
    await expect(browser).toHaveAttribute('open', '');
    await page.keyboard.press('Tab');
    await expect(page.locator('#source-search')).toBeFocused();
    const titles = page.locator('.source-group-title');
    await expect(titles.filter({hasText: '2.1. Loss of water'})).toBeVisible();
    const seen = await titles.evaluateAll(nodes => nodes.map(node => node.firstChild.textContent));
    expect(seen.slice(-3)).toEqual(['3. Conclusions', 'Author statements', 'References']);
    expect(seen.indexOf('1. Introduction')).toBeLessThan(seen.indexOf('2. Results'));
    // What the AI did not read is marked, and only that.
    const aside = page.locator('.source-aside');
    await expect(aside.last().locator('.source-group-title')).toContainText('Not read by the AI');
    await expect(aside.last()).toContainText('Smith, A.');
    await expect(page.locator('.source-group:not(.source-aside)').filter({hasText: 'Not read by the AI'})).toHaveCount(0);
    // Every passage once.
    const ids = await page.locator('#transcript-list [data-snippet-id]').evaluateAll(nodes => nodes.map(node => node.dataset.snippetId));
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
  await expect(page.locator('.source-group')).toHaveCount(1);
  await expect(page.locator('.source-group-title')).toContainText('References');
  await expect(page.locator('#source-result-count')).toContainText('1 passages');
  await page.locator('#source-search').fill('no such words');
  await expect(page.locator('.source-group')).toHaveCount(0);
  // From an idea to its passage, also after a search and with the full text closed.
  await page.evaluate(() => { document.getElementById('source-browser').open = false; });
  const show = page.getByRole('button', {name: 'Show in the full text', includeHidden: true}).first();
  await show.evaluate(button => { for (let node = button; node; node = node.parentElement) if (node.tagName === 'DETAILS') node.open = true; });
  await show.focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('#source-browser')).toHaveAttribute('open', '');
  await expect(page.locator('#transcript-list .highlight').first()).toBeFocused();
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
  await page.locator('#source-browser summary').click();
  await expect(page.locator('#transcript-list .source-group-note').first()).toHaveText('The document has no clear sections; Distill divided it');
});
