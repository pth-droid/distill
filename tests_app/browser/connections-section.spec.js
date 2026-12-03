const {test, expect} = require('@playwright/test');

// API calls go through the page's own fetch: on this machine a filter on loopback breaks Node's HTTP client
// on reused connections, and the browser is what the app uses anyway.
const readSettings = page => page.evaluate(async () => (await (await fetch('/api/settings')).json()).preferences);
const saveSettings = (page, preferences) => page.evaluate(async body => {
  const token = document.querySelector('meta[name="distill-token"]').content;
  const response = await fetch('/api/settings', {method: 'PUT', headers: {'content-type': 'application/json', 'x-distill': token}, body: JSON.stringify(body)});
  if (!response.ok) throw new Error(`PUT /api/settings ${response.status}`);
}, preferences);

async function openHub(page) {
  await page.goto('/#settings/ai');
  await expect(page.getByRole('heading', {name: 'AI providers', exact: true})).toBeVisible();
}

test('with no saved connection the "Your connections" section is not shown', async ({page}) => {
  await openHub(page);
  const current = await readSettings(page);
  test.skip(Object.keys(current.api_connections || {}).length > 0 || current.provider === 'deepseek', 'Needs a library with no saved connection');
  await expect(page.locator('#your-connections')).toBeHidden();
  await expect(page.getByText('No API connections yet')).toHaveCount(0);
});

test('an existing DeepSeek connection shows in the section under the short title "DeepSeek"', async ({page}) => {
  await openHub(page);
  const original = await readSettings(page);
  await saveSettings(page, {...original, provider: 'deepseek'});
  try {
    await openHub(page);
    await page.reload();
    await expect(page.locator('#your-connections')).toBeVisible();
    await expect(page.getByRole('heading', {name: 'Your connections', exact: true})).toBeVisible();
    await expect(page.locator('#legacy-deepseek > summary')).toHaveText('DeepSeek');
    await expect(page.getByText('No API connections yet')).toHaveCount(0);
  } finally {
    await saveSettings(page, original);
  }
});
