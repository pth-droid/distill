const {test, expect} = require('@playwright/test');

// The engine's answers are stubbed: no test asks GitHub or runs a speech engine (change speech-engine-updates).
const status = (extra = {}) => ({installed: true, version: '0.6.0', source: 'built-in', previous: null, graphics_card: false, problem: null, fixed: false, changing: false, ...extra});

async function stub(page, state) {
  await page.route(/\/api\/tools\/speech-engine(\?.*)?$/, route => {
    const check = new URL(route.request().url()).searchParams.get('check') === 'true';
    if (!check) return route.fulfill({json: state.current});
    state.checks += 1;
    const latest = state.latest;
    return route.fulfill({json: {...state.current, latest, update_available: latest !== state.current.version}});
  });
  await page.route('**/api/tools/speech-engine/update', route => {
    state.updates += 1;
    if (state.fail) {
      state.current = {...state.current, problem: `Speech engine ${state.latest} did not work on this computer: it did not write the test clip correctly. Distill keeps version ${state.current.version}.`};
      return route.fulfill({status: 502, json: {detail: state.current.problem}});
    }
    state.current = status({version: state.latest, source: 'downloaded', previous: state.current.version});
    return route.fulfill({json: {...state.current, updated: true}});
  });
  await page.route('**/api/tools/speech-engine/previous', route => {
    state.backs += 1;
    const {version, previous} = state.current;
    state.current = status({version: previous, source: previous === '0.6.0' ? 'built-in' : 'downloaded', previous: version});
    return route.fulfill({json: state.current});
  });
}

const start = (extra = {}) => ({current: status(extra), latest: '0.7.0', checks: 0, updates: 0, backs: 0, fail: false});

test('settings show the speech engine and ask GitHub only on a click, then update and go back', async ({page}) => {
  const state = start();
  await stub(page, state);
  await page.goto('/#settings/library');
  const text = page.locator('#speech-status');
  await expect(text).toHaveText('Version 0.6.0, which came with Distill.');
  await expect(text).toHaveAttribute('aria-live', 'polite');
  await expect(page.locator('#speech-update')).toBeHidden();
  await expect(page.locator('#speech-previous')).toBeHidden();
  await expect(page.locator('#speech-problem')).toBeHidden();
  expect(state.checks).toBe(0);

  await page.getByRole('group', {name: 'Speech engine'}).getByRole('button', {name: 'Check for update'}).click();
  await expect(text).toHaveText('Version 0.6.0, which came with Distill. Version 0.7.0 is available.');
  expect(state.checks).toBe(1);

  await page.locator('#speech-update').click();
  await expect(page.locator('#notice')).toContainText('Speech engine updated to 0.7.0.');
  await expect(text).toHaveText('Version 0.7.0, downloaded.');
  await expect(page.locator('#speech-update')).toBeHidden();
  await expect(page.locator('#speech-previous')).toHaveText('Use previous version (0.6.0)');

  await page.locator('#speech-previous').click();
  await expect(page.locator('#notice')).toContainText('Speech engine 0.6.0 is in use again.');
  await expect(text).toHaveText('Version 0.6.0, which came with Distill.');
  await expect(page.locator('#speech-previous')).toHaveText('Use previous version (0.7.0)');
  expect([state.updates, state.backs]).toEqual([1, 1]);
});

test('an update that does not work says which version, and the button stays to try again', async ({page}) => {
  const state = {...start(), fail: true};
  await stub(page, state);
  await page.goto('/#settings/library');
  await page.locator('#speech-check').click();
  await page.locator('#speech-update').click();
  await expect(page.locator('#notice')).toContainText('Speech engine 0.7.0 did not work');
  await expect(page.locator('#speech-problem')).toContainText('Speech engine 0.7.0 did not work');
  await expect(page.locator('#speech-status')).toContainText('Version 0.6.0');
  await expect(page.locator('#speech-update')).toBeEnabled();
});

test('settings say that the newest version is in use, or why GitHub could not be asked', async ({page}) => {
  const state = {...start({version: '0.7.0', source: 'downloaded', previous: '0.6.0'}), latest: '0.7.0'};
  await stub(page, state);
  await page.goto('/#settings/library');
  await page.locator('#speech-check').click();
  await expect(page.locator('#speech-status')).toHaveText('Version 0.7.0, downloaded. This is the newest version.');
  await expect(page.locator('#speech-update')).toBeHidden();
  await page.unrouteAll();
  await page.route(/\/api\/tools\/speech-engine\?check=true$/, route => route.fulfill({json: status({latest_error: 'GitHub could not be asked for the release of the speech engine. Check the internet connection.'})}));
  await page.locator('#speech-check').click();
  await expect(page.locator('#speech-status')).toContainText('GitHub could not be asked');
});

test('the graphics card option is off, marked experimental, and turns on or says why it stays off', async ({page}) => {
  const state = start();
  await stub(page, state);
  const choices = [];
  await page.route('**/api/tools/speech-engine/gpu', route => {
    const {on} = route.request().postDataJSON();
    choices.push(on);
    if (on && state.noCard) {
      state.current = {...state.current, problem: 'The graphics card stays off: only the built-in graphics of the processor were found.'};
      return route.fulfill({status: 502, json: {detail: state.current.problem}});
    }
    state.current = {...state.current, graphics_card: on, problem: null};
    return route.fulfill({json: state.current});
  });
  await page.goto('/#settings/library');
  const card = page.getByRole('checkbox', {name: 'Use the graphics card Experimental'});
  await expect(card).not.toBeChecked();
  await expect(card).toHaveAccessibleDescription(/dedicated graphics card/);

  await card.focus();
  await page.keyboard.press('Space');
  await expect(page.locator('#notice')).toContainText('now use the graphics card');
  await expect(card).toBeChecked();
  await card.click();
  await expect(page.locator('#notice')).toContainText('now use the processor');
  await expect(card).not.toBeChecked();

  state.noCard = true;
  await card.click();
  await expect(page.locator('#notice')).toContainText('only the built-in graphics');
  await expect(page.locator('#speech-problem')).toContainText('The graphics card stays off');
  await expect(card).not.toBeChecked();
  expect(choices).toEqual([true, false, true]);
});

test('an engine named by DISTILL_TRANSCRIBE has no buttons, and a running change holds them', async ({page}) => {
  const state = start({fixed: true});
  await stub(page, state);
  await page.goto('/#settings/library');
  await expect(page.locator('#speech-status')).toContainText('DISTILL_TRANSCRIBE');
  await expect(page.locator('#speech-check')).toBeHidden();
  state.current = status({changing: true, previous: '0.7.0'});
  await page.goto('/#settings/defaults');
  await page.goto('/#settings/library');
  await expect(page.locator('#speech-status')).toContainText('A change of the speech engine is running');
  await expect(page.locator('#speech-check')).toBeDisabled();
  await expect(page.locator('#speech-previous')).toBeDisabled();
});
