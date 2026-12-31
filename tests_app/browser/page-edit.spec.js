// Change editor-finishing, M2: the interactive page in edit mode, on a finished page made by the test engine.
const {test, expect} = require('@playwright/test');
const fs = require('node:fs/promises');
const path = require('node:path');
const pictures = process.env.DISTILL_PAGE_EDIT_PICTURES;

async function picture(target, name) {
  if (!pictures) return;
  await fs.mkdir(pictures, {recursive: true});
  await target.screenshot({path: path.join(pictures, name + '.png'), animations: 'disabled'});
}

// The pages go again after each test: every spec shares one test library, and workspace.spec.js moves all of it within
// the five seconds of an assertion.
const made = [];
test.afterEach(async ({page}) => {
  if (!made.length) return;
  await page.goto('/#new');
  await page.evaluate(async ids => {
    for (const id of ids) await fetch(`/api/generations/${id}`, {method: 'DELETE', headers: {'x-distill': token}});
  }, made.splice(0));
});

// Makes the page and opens it in the reader. Returns its id and the reader's frame.
async function openPiece(page, language = 'en') {
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const id = await page.evaluate(async language => {
    const response = await fetch('/api/_test/page-piece', {method: 'POST', headers: {'x-distill': token, 'content-type': 'application/json'}, body: JSON.stringify({language})});
    if (!response.ok) throw new Error(await response.text());
    return (await response.json()).generation_id;
  }, language);
  made.push(id);
  await page.evaluate(id => openPage(id, false), id);
  const reader = page.frameLocator('#reader-frame');
  await expect(reader.locator('h1')).toBeVisible();
  return {id, reader};
}

async function startEdit(page, reader) {
  await page.getByRole('button', {name: 'Edit page'}).click();
  await expect(reader.locator('html')).toHaveClass(/editing/);
}

const status = page => page.locator('#edit-status');
const save = page => page.getByRole('button', {name: 'Save changes'});
const exported = async (page, id) => (await page.request.get(`/api/generations/${id}/export`)).text();

test('edit page: every text changes in place, is checked, saved and drawn again; undo and redo step through it', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const {id, reader} = await openPiece(page);
  const title = await reader.locator('h1').textContent();
  await expect(page.getByRole('button', {name: 'Edit slides'})).toBeHidden();
  await startEdit(page, reader);
  await expect(page.locator('#reader-export')).toBeHidden();
  await expect(page.locator('#page-edit')).toBeHidden();
  await expect(status(page)).toHaveText('Click a text to change it, or hide a part with its eye button. Select an idea to change its texts.');
  await expect(save(page)).toBeDisabled();

  const heading = reader.locator('[data-field="title"]');
  await heading.fill('My own page title');
  await expect(status(page)).toHaveText('1 change not saved yet.');
  // An empty text names its place and cannot be saved; Esc puts it back.
  const question = reader.locator('[data-field="main_question"]');
  const asked = await question.textContent();
  await question.fill('');
  await expect(status(page)).toHaveText('Main question: a text is empty. Type it, or press Esc in it to put it back.');
  await expect(save(page)).toBeDisabled();
  await question.press('Escape');
  await expect(question).toHaveText(asked);

  // An idea: its texts are changed in its panel, and its card shows the new title at once.
  await reader.locator('#view-1 [data-unit-id="heat"]').click();
  const idea = reader.locator('[data-field="idea.heat.title"]');
  await idea.fill('x'.repeat(181));
  await expect(status(page)).toHaveText(/^Idea “x+…”: a text is too long, 181 of 180 characters\.$/);
  await idea.fill('Three ways to heat a bean');
  await expect(reader.locator('#view-1 [data-unit-id="heat"] strong')).toHaveText('Three ways to heat a bean');
  await reader.locator('[data-field="idea.heat.explanation"]').fill('Line one.\nLine two.');
  await reader.locator('[data-field="idea.heat.caveat.1"]').fill('Lamp roasters are for homes.');
  // Another idea and back: the change is still there.
  await reader.locator('#view-1 [data-unit-id="drying"]').click();
  await reader.locator('#view-1 [data-unit-id="heat"]').click();
  await expect(idea).toHaveText('Three ways to heat a bean');
  await reader.locator('[data-field="view.steps.title"]').fill('The roast in order');
  await expect(reader.locator('#view-nav')).toContainText('The roast in order');
  await reader.locator('.limitation-box summary', {hasText: 'limitations'}).click();
  await reader.locator('[data-field="limitations.1"]').fill('It covers one roast only.');
  // The source's own words offer nothing to type in.
  await expect(reader.locator('.evidence-entry [data-field], #source-browser [data-field], time[data-field]')).toHaveCount(0);
  await expect(status(page)).toHaveText('6 changes not saved yet.');
  await save(page).click();
  await expect(page.locator('#notice')).toHaveText('Page saved.');
  await expect(page.locator('#edit-bar')).toBeHidden();
  await expect(page.locator('#reader-export')).toBeVisible();
  await expect(reader.locator('h1')).toHaveText('My own page title');
  // The page opens again at the idea that was open, and nothing on it can be typed in.
  await expect(reader.locator('#detail-content h2')).toHaveText('Three ways to heat a bean');
  await expect(reader.locator('.detail-explanation')).toContainText('Line one.\nLine two.');
  await expect(reader.locator('[data-field]')).toHaveCount(0);
  const file = await exported(page, id);
  for (const text of ['My own page title', 'The roast in order', 'Lamp roasters are for homes.', 'It covers one roast only.']) expect(file).toContain(text);
  expect(file).not.toContain(title);
  // The route of a page says "distill-page-stop" to the app; only the editor's own parts must stay out of the file.
  expect(file).not.toContain('distill-page-edit');

  await startEdit(page, reader);
  await reader.getByRole('button', {name: 'Undo (1)'}).click();
  await expect(page.locator('#notice')).toHaveText('Undone.');
  await expect(reader.locator('h1')).toHaveText(title);
  await reader.getByRole('button', {name: 'Redo (1)'}).click();
  await expect(page.locator('#notice')).toHaveText('Redone.');
  await expect(reader.locator('h1')).toHaveText('My own page title');
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  await expect(reader.locator('html')).not.toHaveClass(/editing/);
  expect(errors).toEqual([]);
});

test('edit page: the library card, the recent list, the search and the header follow the page title', async ({page}) => {
  const {id, reader} = await openPiece(page);
  const header = page.locator('#reader-title'), card = page.locator(`.page-card[data-card="${id}"] h2`);
  // Opened as a person opens it, so the header has the library's name of the page.
  await page.locator('.nav-item[data-view="library"]').click();
  await expect(card).toBeVisible();
  const title = await card.textContent();
  await page.locator(`.page-card[data-card="${id}"] [data-open]`).click();
  await expect(header).toHaveText(title);
  await startEdit(page, reader);
  await reader.locator('[data-field="title"]').fill('A title of my own');
  await save(page).click();
  await expect(header).toHaveText('A title of my own');
  for (const [step, name] of [['Undo (1)', title], ['Redo (1)', 'A title of my own']]) {
    if (step.startsWith('Undo')) await startEdit(page, reader);
    await reader.getByRole('button', {name: step}).click();
    await expect(header).toHaveText(name);
  }
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  await page.locator('.nav-item[data-view="new"]').click();
  await expect(page.locator(`#recent-list [data-open="${id}"] .recent-title`)).toHaveText('A title of my own');
  await page.locator('.nav-item[data-view="library"]').click();
  await page.locator('#library-search').fill('title of my own');
  await expect(page.locator('.page-card')).toHaveCount(1);
  await expect(card).toHaveText('A title of my own');
  await page.locator('#library-search').fill('');
});

test('edit page: unsaved changes ask before they go, and a page changed elsewhere saves nothing', async ({page}) => {
  const {id, reader} = await openPiece(page);
  await startEdit(page, reader);
  const conclusion = reader.locator('[data-field="main_conclusion"]');
  await conclusion.fill('A conclusion that is not kept');
  await expect(status(page)).toHaveText('1 change not saved yet.');
  page.once('dialog', dialog => { expect(dialog.message()).toBe('Discard your changes to this page?'); dialog.dismiss(); });
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  await expect(conclusion).toHaveText('A conclusion that is not kept');
  page.once('dialog', dialog => dialog.dismiss());
  await page.getByRole('button', {name: 'Back to library'}).click();
  await expect(page.locator('#edit-bar')).toBeVisible();

  // The same page saved in another window in the meantime.
  await page.evaluate(async id => {
    const version = pageEdit.edit.version;
    await json(`/api/generations/${id}/page/edits`, {method: 'PUT', body: JSON.stringify({version, changes: [{field: 'title', text: 'Changed elsewhere'}]})});
  }, id);
  await save(page).click();
  await expect(page.locator('#notice')).toHaveText('This page changed in another window. Cancel, then edit it again.');
  await expect(conclusion).toHaveText('A conclusion that is not kept');
  page.once('dialog', dialog => dialog.accept());
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  await expect(reader.locator('h1')).toHaveText('Changed elsewhere');
  await expect(reader.locator('.conclusion')).not.toContainText('A conclusion that is not kept');
});

test('edit page: it opens and closes at the place being read', async ({page}) => {
  const {reader} = await openPiece(page);
  const top = () => reader.locator('#chapter-2').evaluate(node => Math.round(node.getBoundingClientRect().top));
  await reader.locator('#chapter-2').evaluate(node => { document.documentElement.style.scrollBehavior = 'auto'; scrollTo(0, scrollY + node.getBoundingClientRect().top - 60); });
  await expect.poll(() => page.evaluate(() => pageEdit.place?.part)).toMatch(/^chapter:/);
  await expect.poll(() => page.evaluate(() => pageEdit.place?.offset)).toBe(60);
  await startEdit(page, reader);
  await expect.poll(async () => Math.abs(await top() - 60)).toBeLessThan(4);
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  await expect(reader.locator('html')).not.toHaveClass(/editing/);
  await expect.poll(async () => Math.abs(await top() - 60)).toBeLessThan(4);
});

test('edit page: a page without its records says so and stays open', async ({page}) => {
  await page.goto('/#library');
  await page.locator('.page-card').last().getByRole('button', {name: /Explore/}).click();
  const reader = page.frameLocator('#reader-frame');
  await expect(reader.locator('h1')).toBeVisible();
  await page.getByRole('button', {name: 'Edit page'}).click();
  await expect(page.locator('#notice')).toHaveText('The records of this page cannot be read again, so it cannot be edited.');
  await expect(page.locator('#edit-bar')).toBeHidden();
  await expect(reader.locator('h1')).toBeVisible();
});

const hide = (scope, name) => scope.getByRole('button', {name: `Hide this ${name}`, exact: true}).first();
const show = (scope, name) => scope.getByRole('button', {name: `Show this ${name}`, exact: true}).first();

test('edit page: each part hides and shows with its control, and a hidden part is not in the page or the file', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const {id, reader} = await openPiece(page);
  const before = await exported(page, id);
  const figure = reader.locator('.figure-section').first(), figureTitle = await figure.locator('h2').textContent();
  await startEdit(page, reader);

  const view = reader.locator('#view-1');
  await hide(view.locator('.section-heading'), 'view').click();
  await expect(view).toHaveClass(/part-hidden/);
  await expect(view.locator('.section-heading .hidden-tag')).toHaveText('Hidden');
  // The icon shows the state, an open eye for a shown part and a crossed one for a hidden part; the name says the action.
  const crossed = scope => scope.locator('.edit-hide').first().locator('path[d="M4 4l16 16"]');
  await expect(crossed(view.locator('.section-heading'))).toHaveCount(1);
  await expect(show(view.locator('.section-heading'), 'view')).toHaveText('Show');
  const card = view.locator('.idea-card').first();
  await expect(crossed(card)).toHaveCount(0);
  await expect(hide(card, 'idea')).toHaveAttribute('title', 'Hide this idea');
  await hide(card, 'idea').click();
  await expect(crossed(card)).toHaveCount(1);
  await expect(show(card, 'idea')).toHaveAttribute('title', 'Show this idea');
  // A figure that goes with the idea is hidden too: its icon says so, its word is still the action.
  const figureHeading = figure.locator('.section-heading');
  if (await figureHeading.locator('.hidden-tag').textContent()) await expect(crossed(figureHeading)).toHaveCount(1);
  await show(card, 'idea').click();
  await expect(crossed(card)).toHaveCount(0);
  await expect(crossed(figureHeading)).toHaveCount(0);
  await expect(view).toBeVisible();
  // The last view stays, with a message.
  await hide(reader.locator('#view-0 .section-heading'), 'view').click();
  await expect(page.locator('#notice')).toHaveText('A page needs at least one visible view. Show another view or idea first.');
  await expect(reader.locator('#view-0')).not.toHaveClass(/part-hidden/);
  await hide(figure.locator('.section-heading'), 'figure').click();
  await expect(status(page)).toHaveText('2 changes not saved yet.');

  // An idea and its quote, its caveat and its screen text, from its panel; the caveat's copy goes with it in the file.
  const panel = reader.locator('#detail-content');
  await reader.locator('#edit-ideas summary').click();
  await reader.locator('#edit-ideas [data-unit-id="heat"]').click();
  await hide(panel.locator('p.caveat').first(), 'note').click();
  await panel.locator('p.caveat').first().scrollIntoViewIfNeeded();
  for (const theme of ['light', 'dark']) { await reader.locator('html').evaluate((root, theme) => { root.dataset.theme = theme; }, theme); await picture(page, `note-${theme}-1280`); }
  await expect(panel.locator('p.caveat').first().locator('.hidden-tag')).toHaveText('Hidden');
  await reader.locator('#edit-ideas [data-unit-id="shot"]').click();
  const quote = await panel.locator('blockquote').first().textContent();
  await hide(panel.locator('.evidence-entry').first(), 'quote').click();
  await reader.locator('#edit-ideas [data-unit-id="drying"]').click();
  await hide(panel.locator('.screen-additions'), 'screen text').click();
  await expect(panel.locator('.screen-additions')).toHaveClass(/part-hidden/);
  const printed = await panel.locator('.screen-items td').first().textContent();
  // The keyboard reaches a control and works it.
  await reader.locator('#edit-ideas [data-unit-id="gas"]').click();
  const control = hide(panel.locator('.edit-part-row'), 'idea');
  await control.focus();
  await page.keyboard.press('Enter');
  await expect(panel).toHaveClass(/part-hidden/);
  await expect(reader.locator('#view-0 [data-relationship-id="gas_ror"]')).toHaveClass(/idea-hidden/);
  await expect(status(page)).toHaveText('6 changes not saved yet.');
  await save(page).click();
  await expect(page.locator('#notice')).toHaveText('Page saved.');

  await expect(reader.locator('.visual-section[data-visual-type]')).toHaveCount(1);
  await expect(reader.locator('[data-unit-id="gas"]')).toHaveCount(0);
  const file = await exported(page, id);
  for (const text of ['Roast steps', figureTitle, 'Only one roaster was measured.', quote, 'Công suất gas']) {
    expect(before).toContain(text);
    expect(file, text).not.toContain(text);
  }
  expect(before).toContain(printed);
  expect(file).not.toContain(printed);

  // Everything is still there to be shown again; then the file is the one it was.
  await startEdit(page, reader);
  await expect(reader.locator('#view-1')).toHaveClass(/part-hidden/);
  await reader.getByRole('button', {name: 'Undo (1)'}).click();
  await expect(page.locator('#notice')).toHaveText('Undone.');
  await expect(reader.locator('.part-hidden')).toHaveCount(0);
  expect(await exported(page, id)).toBe(before);
  expect(errors).toEqual([]);
});

test('edit page: a page without its transcript still reads: citations, chapters, evidence and print', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const {id, reader} = await openPiece(page);
  await startEdit(page, reader);
  await hide(reader.locator('main'), 'transcript').click();
  await reader.locator('#view-1 [data-unit-id="heat"]').click();
  await hide(reader.locator('#detail-content .evidence-entry').first(), 'quote').click();
  await save(page).click();
  await expect(page.locator('#notice')).toHaveText('Page saved.');
  await expect(reader.locator('#source-browser')).toBeHidden();
  // The page opened again at the idea whose only quote is hidden: it does not claim that there is no evidence.
  await expect(reader.locator('#selected-evidence')).toContainText('This page does not show the quotes for this point.');
  await reader.locator('#view-1 [data-unit-id="drying"]').click();
  const entry = reader.locator('#selected-evidence .evidence-entry').first();
  await expect(entry.getByRole('button', {name: 'Show in transcript'})).toHaveCount(0);
  await entry.locator('summary').click();
  await expect(entry.locator('.source-context p')).toHaveCount(1);
  await expect(reader.locator('#view-1 .inline-citation').first()).toHaveAttribute('href', /youtube\.com/);
  await expect(reader.locator('.chapter-head .source-link').first()).toHaveText(/\d:\d\d/);
  await reader.locator('body').evaluate(() => dispatchEvent(new Event('beforeprint')));
  await expect(reader.locator('#print-reference .evidence-entry').first()).toBeAttached();
  expect(await exported(page, id)).not.toContain('Complete source');
  expect(errors).toEqual([]);
});

for (const language of ['en', 'vi']) for (const theme of ['light', 'dark']) for (const width of [1280, 390]) {
  test(`edit page ${language} ${theme} ${width}: the controls fit and can be read`, async ({page}) => {
    await page.setViewportSize({width, height: 900});
    await page.emulateMedia({colorScheme: theme});
    const {reader} = await openPiece(page, language);
    await startEdit(page, reader);
    await reader.locator('html').evaluate((root, theme) => { root.dataset.theme = theme; root.style.scrollBehavior = 'auto'; }, theme);
    const word = {en: ['Hide this view', 'Hide this idea', 'Hidden'], vi: ['Ẩn góc nhìn này', 'Ẩn ý tưởng này', 'Đang ẩn']}[language];
    await reader.locator('#view-1').getByRole('button', {name: word[0]}).click();
    await reader.locator('#edit-ideas summary').click();
    await reader.locator('#edit-ideas [data-unit-id="drying"]').click();
    await reader.locator('#detail-content .edit-part-row').getByRole('button', {name: word[1]}).click();
    await expect(reader.locator('#detail-content .edit-part-row .hidden-tag')).toHaveText(word[2]);
    expect(await reader.locator('html').evaluate(root => root.scrollWidth - root.clientWidth)).toBeLessThanOrEqual(0);
    // The controls and tags keep a readable contrast and are not dimmed.
    const weak = await reader.locator('.hidden-tag, .edit-hide').evaluateAll(nodes => {
      const channels = colour => colour.match(/[\d.]+/g).map(Number);
      const light = ([r, g, b]) => [r, g, b].map(v => { v /= 255; return v <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; }).reduce((sum, v, i) => sum + v * [.2126, .7152, .0722][i], 0);
      return nodes.filter(node => node.offsetParent).filter(node => {
        const style = getComputedStyle(node), a = light(channels(style.color)), b = light(channels(style.backgroundColor));
        let dim = 1;
        for (let up = node; up; up = up.parentElement) dim *= Number(getComputedStyle(up).opacity);
        return dim < 1 || (Math.max(a, b) + .05) / (Math.min(a, b) + .05) < 4.5;
      }).map(node => node.outerHTML.slice(0, 120));
    });
    expect(weak).toEqual([]);
    if (language === 'en') {
      for (const [name, target] of [['tools', '.edit-tools'], ['ideas', '#edit-ideas'], ['view', '#view-1'], ['idea', '#detail-panel'], ['figure', '.figure-section .section-heading'], ['quote', '#detail-content .evidence-entry .edit-hide'], ['transcript', '#source-browser']]) {
        await reader.locator(target).first().scrollIntoViewIfNeeded();
        await picture(page, `${name}-${theme}-${width}`);
      }
    }
  });
}
