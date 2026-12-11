// Change local-sources (R1): local files. The page reads the one format list of the engine (GET /api/formats).
const {test, expect} = require('@playwright/test');

test('the audio file field accepts exactly the audio and video kinds of the format list', async ({page}) => {
  await page.goto('/');
  const list = await page.evaluate(() => fetch('/api/formats').then(response => response.json()));
  const audio = list.formats.filter(item => item.route === 'audio').map(item => item.ext);
  expect(audio).toContain('.mov');
  expect(audio).toContain('.mkv');
  await page.getByRole('button', {name: 'Audio file', exact: true}).click();
  await expect(page.locator('#source-file')).toHaveAttribute('accept', audio.join(','));
});
