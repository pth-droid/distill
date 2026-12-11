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

// Test media are made by FFmpeg at test time (tones and a test picture); no recording of a person.
const {spawnSync} = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
function makeMedia(name, args) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'distill-pw-media-'));
  const output = path.join(folder, name);
  const result = spawnSync('ffmpeg', ['-nostdin', '-v', 'error', '-y', ...args, output]);
  if (result.status !== 0) throw new Error(`FFmpeg could not make ${name}: ${result.stderr}`);
  return output;
}
const TWO_TRACKS = ['-f', 'lavfi', '-i', 'testsrc=size=160x120:rate=5', '-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=16000',
  '-f', 'lavfi', '-i', 'sine=frequency=880:sample_rate=16000', '-t', '4', '-map', '0:v', '-map', '1:a', '-map', '2:a', '-c:v', 'mpeg4', '-c:a', 'aac',
  '-ac:a:1', '2', '-metadata:s:a:0', 'language=vie', '-metadata:s:a:1', 'language=eng', '-disposition:a:0', 'default', '-disposition:a:1', '0'];
const ONE_TRACK = ['-f', 'lavfi', '-i', 'testsrc=size=160x120:rate=5', '-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=16000', '-t', '4',
  '-c:v', 'mpeg4', '-c:a', 'aac', '-ac', '2', '-metadata:s:a:0', 'language=eng'];

async function importAudio(page, file) {
  await page.goto('/');
  await page.getByRole('button', {name: 'Audio file', exact: true}).click();
  await page.locator('#source-file').setInputFiles(file);
  await page.locator('#create-button').click();
  await expect(page.locator('#approve-audio')).toBeVisible();
}

test('AC-L7: the approval card lists both audio tracks, the default one chosen, and sends the chosen one', async ({page}) => {
  await importAudio(page, makeMedia('two.mkv', TWO_TRACKS));
  const choice = page.locator('#audio-track');
  await expect(choice.locator('option')).toHaveCount(2);
  await expect(choice).toHaveValue('0');
  await expect(choice.locator('option').nth(0)).toContainText('(vie)');
  await expect(choice.locator('option').nth(1)).toContainText('(eng)');
  await choice.selectOption('1');
  // The answer is caught here: no transcription service is asked in this test.
  let sent = null;
  await page.route('**/api/jobs/*/approve', async route => { sent = route.request().postDataJSON(); await route.fulfill({status: 409, json: {detail: 'Stopped by the test.'}}); });
  await page.locator('#audio-consent').check();
  const paid = page.locator('#paid-audio-confirm');
  if (await paid.count()) await paid.check();
  const free = page.locator('#free-confirm');
  if (await free.count()) await free.check();
  await page.locator('#approve-audio').click();
  await expect.poll(() => sent && sent.audio_track).toBe(1);
});

test('AC-L8: a file with one audio track shows the track line and no choice', async ({page}) => {
  await importAudio(page, makeMedia('one.mp4', ONE_TRACK));
  await expect(page.locator('#audio-track')).toHaveCount(0);
  await expect(page.locator('.track-line')).toContainText('(eng)');
});
