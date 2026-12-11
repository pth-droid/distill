const {test, expect} = require('@playwright/test');

// Part B of change local-sources-r2 (B1): the services of "Illustration Image" and the styles they make. The list shows Off,
// Claude (SVG only), Codex and each saved Gemini and OpenAI-compatible connection; a tool or a key that is missing is marked
// and the service cannot be chosen. "Realistic picture" can be chosen only with a service that makes pictures; with Claude it
// says why not. Nothing here calls a service: the connections point at an address that nothing answers.

async function api(page, method, url, data) {
  return page.evaluate(async ([method, url, data]) => {
    const token = document.querySelector('meta[name="distill-token"]').content;
    const response = await fetch(url, {method, headers: {'x-distill': token, 'content-type': 'application/json'}, body: data === undefined ? undefined : JSON.stringify(data)});
    let body = null;
    try { body = await response.json(); } catch { body = null; }
    return {status: response.status, ok: response.ok, body};
  }, [method, url, data]);
}
const saved = async page => (await (await page.request.get('/api/settings')).json()).preferences;

const connection = (name, protocol, extra = {}) => ({name, endpoint: 'http://127.0.0.1:9/v1', model: 'image-model', protocol, ...extra});

// A library with a connection of each kind, and the settings page of the illustrations in English.
async function withConnections(page, use) {
  await page.goto('/');
  const before = await saved(page);
  const ids = [];
  const add = async body => {
    const created = await api(page, 'POST', '/api/connections', body);
    expect(created.status, JSON.stringify(created.body)).toBe(201);
    ids.push(created.body.id);
    return created.body.id;
  };
  try {
    const found = {
      gemini: await add(connection('Gemini Test', 'gemini', {api_key: 'test-key-a', price_per_picture: 0.04})),
      images: await add(connection('Images Test', 'openai', {api_key: 'test-key-b'})),
      keyless: await add(connection('No Key Test', 'openai')),
      claude: await add(connection('Anthropic Test', 'anthropic', {api_key: 'test-key-c'})),
    };
    expect((await api(page, 'PUT', '/api/settings', {language: 'en'})).ok).toBe(true);
    await use(found);
  } finally {
    await page.goto('/');
    await api(page, 'PUT', '/api/settings', {illustration_provider: 'off', illustration_style: 'illustration', language: before.language});
    for (const id of ids) await api(page, 'DELETE', `/api/connections/${id}`);
  }
}

async function open(page) {
  await page.goto('/#settings/illustrations');
  await page.reload();
  await expect(page.locator('#storage-details')).not.toBeEmpty();
  await expect(page.locator('#settings-illustrations')).toBeVisible();
}

const optionsOf = async page => page.locator('#settings-illustration-provider option').evaluateAll(nodes => nodes.map(node => ({value: node.value, text: node.textContent, disabled: node.disabled})));

test('services: Claude (SVG only), Codex and each saved Gemini and OpenAI-compatible connection are listed, and what is missing is marked', async ({page}) => {
  await withConnections(page, async ids => {
    await open(page);
    const options = await optionsOf(page);
    const by = value => options.find(option => option.value === value);
    expect(options[0]).toMatchObject({value: 'off', text: 'Off (default)', disabled: false});
    // The two tools: found in the test build, so they can be chosen.
    expect(by('claude_code').text).toMatch(/^Claude Code.*\(SVG only\)$/);
    expect(by('codex').text).toMatch(/^Codex/);
    expect(by('claude_code').disabled || by('codex').disabled).toBe(false);
    // The saved connections that make pictures: a Gemini one by its name, an OpenAI-compatible one as such; a key that is
    // not saved is marked, and that service cannot be chosen.
    expect(by(ids.gemini)).toMatchObject({text: 'Gemini Test · image-model', disabled: false});
    expect(by(ids.images)).toMatchObject({text: 'OpenAI compatible · Images Test · image-model', disabled: false});
    expect(by(ids.keyless)).toMatchObject({text: 'OpenAI compatible · No Key Test · image-model · key missing', disabled: true});
    // A connection of the Anthropic protocol is not a service that makes pictures.
    expect(by(ids.claude)).toBeUndefined();
    expect(options.map(option => option.value)).toEqual(['off', 'claude_code', 'codex', ids.gemini, ids.images, ids.keyless]);
    // Choosing the paid ones says that each picture is billed to the account.
    await expect(page.locator('#settings-illustration-bill')).toBeHidden();
    await page.locator('#settings-illustration-provider').selectOption(ids.gemini);
    await expect(page.locator('#settings-illustration-bill')).toBeVisible();
    await expect(page.locator('#settings-illustration-bill')).toContainText('billed to your account');
    await page.locator('#settings-illustration-provider').selectOption('codex');
    await expect(page.locator('#settings-illustration-bill')).toBeHidden();
  });
});

test('services: with Claude only "Illustration" can be chosen and "Realistic picture" says why not; Codex, Gemini and OpenAI-compatible make both', async ({page}) => {
  await withConnections(page, async ids => {
    await open(page);
    const realistic = page.locator('input[name="settings-illustration-style"][value="realistic"]');
    const illustration = page.locator('input[name="settings-illustration-style"][value="illustration"]');
    const reason = page.locator('#settings-realistic-reason');
    const service = page.locator('#settings-illustration-provider');
    const save = async () => {
      await page.locator('#settings-form').getByRole('button', {name: 'Save preferences'}).click();
      await expect(page.locator('#settings-form')).toBeHidden();
    };
    // No service chosen: the picture style needs one.
    await expect(realistic).toBeDisabled();
    await expect(reason).toHaveText('Needs an image service; none is set up.');
    // Claude: the drawing only, with the reason in words.
    await service.selectOption('claude_code');
    await expect(realistic).toBeDisabled();
    await expect(illustration).toBeChecked();
    await expect(reason).toHaveText('Claude makes drawings (SVG) only.');
    // The three that make pictures: both styles can be chosen, and the choice is saved with the service.
    for (const id of ['codex', ids.gemini, ids.images]) {
      await service.selectOption(id);
      await expect(realistic, id).toBeEnabled();
      await expect(reason, id).not.toHaveText('Claude makes drawings (SVG) only.');
    }
    await service.selectOption(ids.gemini);
    await realistic.check();
    await save();
    expect(await saved(page)).toMatchObject({illustration_provider: ids.gemini, illustration_style: 'realistic'});
    await page.reload();
    await expect(page.locator('#settings-illustration-provider')).toHaveValue(ids.gemini);
    await expect(realistic).toBeChecked();
    await expect(realistic).toBeEnabled();
    // Turning to Claude puts the style back to Illustration (the engine refuses the other pair), and the pair is saved.
    await service.selectOption('claude_code');
    await expect(illustration).toBeChecked();
    await expect(realistic).toBeDisabled();
    await save();
    expect(await saved(page)).toMatchObject({illustration_provider: 'claude_code', illustration_style: 'illustration'});
    // A service whose key is missing is listed, marked, and not offered for choosing.
    await expect(service.locator(`option[value="${ids.keyless}"]`)).toBeDisabled();
  });
});

test('connection editor: the price per picture is an optional field of a Gemini or OpenAI-compatible connection, and is saved and shown again', async ({page}) => {
  await page.goto('/');
  const before = await saved(page);
  await page.goto('/#settings/ai');
  await page.reload();
  await expect(page.getByRole('heading', {name: 'AI Analyzer', exact: true})).toBeVisible();
  await page.getByRole('button', {name: 'Add connection'}).click();
  const price = page.locator('#connection-picture-price');
  await page.locator('#connection-name').fill('Priced Test');
  await page.locator('#connection-endpoint').fill('http://127.0.0.1:9/v1');
  await page.locator('#connection-model').fill('image-model');
  await page.locator('#connection-key').fill('test-key-price');
  await page.locator('summary', {hasText: 'Connection options'}).click();
  await expect(page.getByLabel('Price per picture, USD', {exact: false})).toBeVisible();
  await expect(price).toHaveValue('');
  // The Anthropic protocol makes no picture: no price field.
  await page.locator('[data-connection-kind="anthropic"]').click();
  await expect(price).toBeHidden();
  await page.locator('[data-connection-kind="openai"]').click();
  await expect(price).toBeVisible();
  await price.fill('0.05');
  await page.getByRole('button', {name: 'Save connection', exact: true}).click();
  await expect(page.locator('#connection-editor')).toBeHidden();
  const after = await saved(page);
  const id = Object.keys(after.api_connections).find(key => after.api_connections[key].name === 'Priced Test');
  try {
    expect(after.api_connections[id].price_per_picture).toBe(0.05);
    // Open it again: the price is there; empty it: the price is gone.
    await page.locator('.api-connection').filter({hasText: 'Priced Test'}).locator('summary').click();
    await page.locator('.api-connection').filter({hasText: 'Priced Test'}).getByRole('button', {name: /Edit/}).click();
    await expect(price).toHaveValue('0.05');
    await price.fill('');
    await page.getByRole('button', {name: 'Save connection', exact: true}).click();
    await expect(page.locator('#connection-editor')).toBeHidden();
    expect((await saved(page)).api_connections[id].price_per_picture).toBeUndefined();
  } finally {
    await api(page, 'DELETE', `/api/connections/${id}`);
    await api(page, 'PUT', '/api/settings', {provider: before.provider});
  }
});

// Owner, 2026-12-12 (the click path of the lead): the hint under the service list follows the service that is chosen, at once and
// before anything is saved, in the English words of the section whatever the language of the Settings.
const HINTS = {
  off: 'When off, the app makes no pictures.',
  claude_code: 'Claude Code draws the picture as an SVG drawing. It uses your Claude subscription.',
  codex: 'Codex makes the picture with its image tool. It uses your Codex subscription.',
  paid: 'The picture is made through the API of this connection, with the key saved in it.',
};
const VIETNAMESE_LETTER = /[ạảãàáâậầấẩẫăặằắẳẵẹẻẽèéêệềếểễịỉĩìíọỏõòóôộồốổỗơợờớởỡụủũùúưựừứửữỵỷỹỳýđ]/i;

for (const language of ['vi', 'en']) {
  test(`services ${language}: the hint under the list follows the chosen service at once, and is in English`, async ({page}) => {
    await withConnections(page, async ids => {
      await api(page, 'PUT', '/api/settings', {language});
      await open(page);
      const service = page.locator('#settings-illustration-provider');
      const hint = page.locator('#settings-illustration-provider-hint');
      await expect(service).toHaveValue('off');
      await expect(hint).toHaveText(HINTS.off);
      for (const [choice, expected] of [['claude_code', HINTS.claude_code], ['codex', HINTS.codex], [ids.gemini, HINTS.paid], [ids.images, HINTS.paid], ['off', HINTS.off], ['codex', HINTS.codex]]) {
        await service.selectOption(choice);
        // Nothing was saved: the hint is the one of the service now chosen.
        await expect(hint, `${choice}`).toHaveText(expected);
        expect(await hint.innerText()).not.toMatch(VIETNAMESE_LETTER);
      }
      await expect(page.locator('#settings-form')).toBeVisible();
      expect((await saved(page)).illustration_provider ?? 'off').toBe('off');
    });
  });
}
