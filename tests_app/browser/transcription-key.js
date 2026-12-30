'use strict';
// Saves a made-up key in the isolated test server, so that Settings lets the service be chosen, and loads the page again.
async function transcriptionKey(page, provider) {
  const token = await page.evaluate(() => document.querySelector('meta[name="distill-token"]').content);
  const response = await page.request.put(`/api/credentials/${provider}`, {headers: {'x-distill': token}, data: {key: 'test-key-for-isolated-browser'}});
  if (!response.ok()) throw new Error(await response.text());
  await page.reload();
  await page.locator('#storage-details:not(:empty)').waitFor({state: 'attached'});
}
module.exports = {transcriptionKey};
