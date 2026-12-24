// Change paper-profile (T8): on the Create view a written document can be named: automatic, research paper, thesis or other. The
// choice is asked and sent only for a document, and it is Automatic again for the next one.
const {test, expect} = require('@playwright/test');
const {noSideways, watch} = require('./document-tools');

const choose = (page, name, mimeType) => page.locator('#source-file').setInputFiles({name, mimeType, buffer: Buffer.from('# Heat\n\nA bean loses water.')});
async function fileTab(page) {
  await page.goto('/');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.locator('[data-input="file"]').click();
}

test('the document type stands only with a document, and starts at Automatic', async ({page}) => {
  const errors = watch(page), row = page.locator('#paper-row'), type = name => row.getByRole('button', {name, exact: true});
  await fileTab(page);
  await expect(row).toBeHidden();
  await choose(page, 'paper.pdf', 'application/pdf');
  await expect(row).toBeVisible();
  await expect(row).toContainText('Document type');
  await expect(row.getByRole('button')).toHaveText(['Automatic', 'Research paper', 'Thesis', 'Other']);
  await expect(type('Automatic')).toHaveAttribute('aria-pressed', 'true');
  await type('Thesis').click();
  await expect(type('Thesis')).toHaveAttribute('aria-pressed', 'true');
  await expect(type('Automatic')).toHaveAttribute('aria-pressed', 'false');
  for (const [name, kind] of [['talk.wav', 'audio/wav'], ['captions.srt', 'application/x-subrip']]) { await choose(page, name, kind); await expect(row).toBeHidden(); }
  await choose(page, 'notes.md', 'text/markdown');
  await expect(row).toBeVisible();
  for (const width of [900, 375]) { await page.setViewportSize({width, height: 812}); await expect(type('Other')).toBeVisible(); expect(await noSideways(page)).toBe(0); }
  await page.setViewportSize({width: 1280, height: 800});
  const picker = page.waitForEvent('filechooser');
  await page.locator('#change-file').click();
  await picker;
  await expect(row).toBeHidden();
  await choose(page, 'next.pdf', 'application/pdf');
  await expect(type('Automatic')).toHaveAttribute('aria-pressed', 'true');
  expect(errors).toEqual([]);
});

test('the type is sent with a document and with nothing else', async ({page}) => {
  const sent = [];
  await page.route(/\/api\/(import|audio-import|jobs)$/, async route => {
    if (route.request().method() !== 'POST') return route.continue();
    sent.push(route.request().postData());
    await route.fulfill({status: 409, contentType: 'application/json', body: JSON.stringify({detail: 'Stopped by the test.'})});
  });
  const create = async () => { const count = sent.length; await page.locator('#new-paid').evaluate(node => { node.checked = true; }); await page.locator('#create-button').click(); await expect.poll(() => sent.length).toBe(count + 1); return sent.at(-1); };
  await fileTab(page);
  await choose(page, 'paper.md', 'text/markdown');
  await page.locator('#paper-row').getByRole('button', {name: 'Research paper', exact: true}).click();
  expect(await create()).toContain('"document_type":"research"');
  await choose(page, 'talk.srt', 'application/x-subrip');
  expect(await create()).not.toContain('document_type');
  await page.locator('[data-input="youtube"]').click();
  await page.locator('#video-url').fill('https://www.youtube.com/watch?v=dQw4w9WgXcQ');
  expect(await create()).not.toContain('document_type');
});
