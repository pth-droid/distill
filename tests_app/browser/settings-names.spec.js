const {test, expect} = require('@playwright/test');

// Task A of change local-sources-r2: the owner's names for two Settings sections (English page; the Vietnamese words stay
// as they are), and the model fields. An empty model field means the default model of the tool, and Settings says which
// one: the name is the placeholder of the field, and one hint tells what an empty field does and what to type to get the
// tool's own default.

async function token(page) { return page.evaluate(() => document.querySelector('meta[name="distill-token"]').content); }
async function put(page, body) {
  const response = await page.request.put('/api/settings', {headers: {'x-distill': await token(page), 'content-type': 'application/json'}, data: body});
  expect(response.ok(), await response.text()).toBe(true);
}
const saved = async page => (await (await page.request.get('/api/settings')).json()).preferences;

async function open(page, section) {
  await page.goto(`/#settings/${section}`);
  // Only the hash changes from the page that was open before: load the settings again, so that they are the saved ones.
  await page.reload();
  await expect(page.locator('#storage-details')).not.toBeEmpty();
}

test('settings en: the menu and the sections are named AI Analyzer and Illustration Image', async ({page}) => {
  await page.goto('/');
  const before = await saved(page);
  await put(page, {language: 'en'});
  try {
    await open(page, 'defaults');
    await expect(page.locator('.settings-nav a')).toHaveText([/Defaults$/, /Slide looks$/, /Illustration Image$/, /AI Analyzer$/, /Transcription$/, /Library and tools$/]);
    await page.locator('.settings-nav a[data-section="ai"]').click();
    await expect(page.locator('#settings-ai')).toBeVisible();
    await expect(page.getByRole('heading', {name: 'AI Analyzer', exact: true, level: 2})).toBeVisible();
    await page.locator('.settings-nav a[data-section="illustrations"]').click();
    await expect(page.locator('#settings-illustrations')).toBeVisible();
    await expect(page.getByRole('heading', {name: 'Illustration Image', exact: true, level: 2})).toBeVisible();
    // The old names are nowhere in the page (the hidden sections too).
    expect(await page.content()).not.toMatch(/>\s*AI providers\s*<|>\s*AI illustrations\s*</);
  } finally {
    await put(page, {language: before.language});
  }
});

test('settings vi: the illustration section is named Illustration Image and says its words in English, like the other tabs', async ({page}) => {
  await page.goto('/');
  const before = await saved(page);
  await put(page, {language: 'vi'});
  try {
    await open(page, 'illustrations');
    await expect(page.locator('.settings-nav a[data-section="illustrations"]')).toHaveText(/Illustration Image$/);
    await expect(page.getByRole('heading', {name: 'Illustration Image', exact: true, level: 2})).toBeVisible();
    // The words of the whole section, and of the menu, are English: no Vietnamese letter, and none of the old Vietnamese names.
    const section = await page.locator('#settings-illustrations').innerText();
    const menu = await page.locator('.settings-nav').innerText();
    for (const text of [section, menu]) {
      expect(text).not.toMatch(/[ạảãàáâậầấẩẫăặằắẳẵẹẻẽèéêệềếểễịỉĩìíọỏõòóôộồốổỗơợờớởỡụủũùúưựừứửữỵỷỹỳýđ]/i);
      expect(text).not.toMatch(/Ảnh minh họa|Ảnh tả thực/);
    }
    expect(menu).toContain('Illustration Image');
  } finally {
    await put(page, {language: before.language});
  }
});

test('settings: an empty model field shows the default model of its tool and one hint, and a typed name is saved as typed', async ({page}) => {
  await page.goto('/');
  const before = await saved(page);
  await put(page, {codex_model: '', claude_code_model: ''});
  try {
    await open(page, 'defaults');
    const fields = [
      {input: '#codex-model', hint: '#codex-model-hint', name: 'gpt-6.1-terra', key: 'codex_model'},
      {input: '#claude-code-model', hint: '#claude-code-model-hint', name: 'sonnet', key: 'claude_code_model'},
    ];
    for (const field of fields) {
      await expect(page.locator(field.input)).toHaveValue('');
      await expect(page.locator(field.input)).toHaveAttribute('placeholder', field.name);
      await expect(page.locator(field.hint)).toHaveText(`Empty uses ${field.name}. Type CLI default to use the tool's own default.`);
    }
    // Nothing is saved for an empty field; a typed name is saved as typed (CLI default too), and an empty field again is empty.
    await page.locator('#claude-code-model').fill('haiku');
    await page.locator('#codex-model').fill('CLI default');
    await page.locator('#settings-form').getByRole('button', {name: 'Save preferences'}).click();
    await expect(page.locator('#settings-form')).toBeHidden();
    expect(await saved(page)).toMatchObject({claude_code_model: 'haiku', codex_model: 'CLI default'});
    await page.reload();
    await expect(page.locator('#claude-code-model')).toHaveValue('haiku');
    await expect(page.locator('#codex-model')).toHaveValue('CLI default');
    await page.locator('#claude-code-model').fill('');
    await page.locator('#codex-model').fill('');
    await page.locator('#settings-form').getByRole('button', {name: 'Save preferences'}).click();
    await expect(page.locator('#settings-form')).toBeHidden();
    expect(await saved(page)).toMatchObject({claude_code_model: '', codex_model: ''});
  } finally {
    await put(page, {codex_model: before.codex_model || '', claude_code_model: before.claude_code_model || ''});
  }
});
