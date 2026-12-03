const {test, expect} = require('@playwright/test');

// AC-G1/AC-G2. API calls go through the page's own fetch (see connections-section.spec.js).
const readSettings = page => page.evaluate(async () => (await (await fetch('/api/settings')).json()).preferences);
const removeConnection = (page, id) => page.evaluate(async id => {
  const token = document.querySelector('meta[name="distill-token"]').content;
  await fetch(`/api/connections/${id}`, {method: 'DELETE', headers: {'x-distill': token}});
}, id);

async function openEditor(page) {
  await page.goto('/#settings/ai');
  await expect(page.getByRole('heading', {name: 'AI providers', exact: true})).toBeVisible();
  await page.getByRole('button', {name: 'Add connection'}).click();
  await expect(page.locator('#connection-editor')).toBeVisible();
}

test('add a connection: choose OpenAI-compatible, Google Gemini or Anthropic', async ({page}) => {
  await openEditor(page);
  const kinds = page.getByRole('group', {name: 'Connection type'});
  await expect(kinds.getByRole('button')).toHaveText(['OpenAI-compatible', 'Google Gemini', 'Anthropic']);
  await expect(kinds.getByRole('button', {name: 'OpenAI-compatible'})).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('#connection-endpoint')).toHaveValue('');

  // Google Gemini fills in its own name, address and format; the person adds the key and the model.
  await kinds.getByRole('button', {name: 'Google Gemini'}).click();
  await expect(kinds.getByRole('button', {name: 'Google Gemini'})).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('#connection-name')).toHaveValue('Google Gemini');
  await expect(page.locator('#connection-endpoint')).toHaveValue('https://generativelanguage.googleapis.com/v1beta');
  await expect(page.locator('#connection-model')).toHaveAttribute('placeholder', /gemini-2\.5-flash/);
  await expect(page.locator('#connection-token-row')).toBeHidden();
  await expect(page.locator('#connection-key-optional')).toBeHidden();

  // Back to OpenAI-compatible: the Gemini values that were filled in are cleared, typed values are kept.
  await kinds.getByRole('button', {name: 'OpenAI-compatible'}).click();
  await expect(page.locator('#connection-name')).toHaveValue('');
  await expect(page.locator('#connection-endpoint')).toHaveValue('');
  await page.locator('#connection-endpoint').fill('https://my-provider.example/v1');
  await kinds.getByRole('button', {name: 'Anthropic'}).click();
  await expect(page.locator('#connection-endpoint')).toHaveValue('https://my-provider.example/v1');
  await expect(page.locator('#connection-compatible-options')).toBeHidden();
});

test('a Google Gemini connection saves with the native format', async ({page}, testInfo) => {
  // The Python app gets no new features (delta G-P1): it refuses the Gemini format.
  test.skip(!/playwright\.rust\.config/.test(testInfo.config.configFile || ''), 'Rust app only');
  await openEditor(page);
  const before = Object.keys((await readSettings(page)).api_connections || {});
  await page.getByRole('group', {name: 'Connection type'}).getByRole('button', {name: 'Google Gemini'}).click();
  await page.locator('#connection-model').fill('gemini-2.5-flash');
  await page.locator('#connection-key').fill('test-key-for-isolated-browser');
  await page.getByRole('button', {name: 'Save connection', exact: true}).click();
  await expect(page.locator('#connection-editor')).toBeHidden();
  const after = await readSettings(page);
  const id = Object.keys(after.api_connections).find(key => !before.includes(key));
  try {
    expect(after.api_connections[id]).toMatchObject({name: 'Google Gemini', protocol: 'gemini', model: 'gemini-2.5-flash',
      endpoint: 'https://generativelanguage.googleapis.com/v1beta'});
    expect(JSON.stringify(after)).not.toContain('test-key-for-isolated-browser');
    // Editing it opens on the Google Gemini type.
    await page.locator('.api-connection').filter({hasText: 'Google Gemini'}).locator('summary').click();
    await page.locator(`[data-edit-connection="${id}"]`).click();
    await expect(page.getByRole('group', {name: 'Connection type'}).getByRole('button', {name: 'Google Gemini'})).toHaveAttribute('aria-pressed', 'true');
  } finally {
    await removeConnection(page, id);
  }
});
