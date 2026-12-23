const {test, expect} = require('@playwright/test');

// AC-V32: a list opens below its field when it fits there, and above only when it does not. The list of a start-page chip
// hangs from the whole chip: at its left edge, 6 px from its border, and at least as wide. The browser's own rule opens a
// list on the side with more room, so the "below" cases leave less room below the field than above it.
const EDGE = 7; // The padding and the border of a list, around its options.

/* Opens the select and measures its list against `frame` (the chip, or the select itself). */
async function openList(page, select, frame) {
  await select.click();
  await expect.poll(() => select.evaluate(node => node.matches(':open'))).toBe(true);
  // The list moves into its place; measure it at rest.
  const read = () => page.evaluate(([node, holder]) => {
    const box = item => { const rect = item.getBoundingClientRect(); return {left: rect.left, right: rect.right, top: rect.top, bottom: rect.bottom}; };
    const options = [...node.options].map(box), field = box(holder);
    return {field, left: options[0].left, right: options[0].right, top: options[0].top, bottom: options.at(-1).bottom, below: innerHeight - field.bottom, above: field.top};
  }, [select.handle, frame.handle]);
  let last = '';
  await expect.poll(async () => { const now = JSON.stringify(await read()), rest = now === last; last = now; return rest; }, {intervals: [250]}).toBe(true);
  const list = JSON.parse(last);
  await page.keyboard.press('Escape');
  // The browser keeps the side of a list for as long as its box is there, and the box stays until the closing movement
  // (under 0.2 s) has ended. Only then is the next opening a new choice of the side.
  await expect.poll(() => select.evaluate(node => getComputedStyle(node, '::picker(select)').display)).toBe('none');
  return {...list, left: list.left - EDGE, right: list.right + EDGE, top: list.top - EDGE, bottom: list.bottom + EDGE, height: list.bottom - list.top + 2 * EDGE};
}

/* Makes the window end `room` px under the field. */
async function leaveBelow(page, frame, room) {
  await expect.poll(async () => {
    const {bottom, height} = await frame.evaluate(node => ({bottom: node.getBoundingClientRect().bottom, height: innerHeight}));
    if (Math.abs(height - bottom - room) < 1) return true;
    await page.setViewportSize({width: 1280, height: Math.round(bottom + room)});
    return false;
  }).toBe(true);
}

async function bothSides(page, select, frame) {
  await page.setViewportSize({width: 1280, height: 1000});
  const withHandle = async locator => Object.assign(locator, {handle: await locator.elementHandle()});
  await withHandle(select); await withHandle(frame);
  const {height} = await openList(page, select, frame);
  await leaveBelow(page, frame, height + 24);
  const below = await openList(page, select, frame);
  expect(Math.abs(below.below - height - 24), 'the field did not move').toBeLessThan(2);
  expect(below.above, 'more room above than below').toBeGreaterThan(below.below);
  await leaveBelow(page, frame, 40);
  const above = await openList(page, select, frame);
  return {below, above};
}

const chips = [['language', 'Language'], ['knowledge_level', 'Level'], ['provider', 'AI'], ['slide_theme', 'Look']];
for (const [key, name] of chips) test(`AC-V32: the list of the ${name} chip hangs from the chip, below it, and above only without room`, async ({page}) => {
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  if (key === 'slide_theme') await page.getByRole('button', {name: 'Lecture slides', exact: true}).click();
  const select = page.locator(`[data-pick="${key}"]`), chip = page.locator('.chip-pick').filter({has: page.locator(`[data-pick="${key}"]`)});
  const {below, above} = await bothSides(page, select, chip);
  expect(below.top - below.field.bottom).toBeCloseTo(6, 0);
  expect(above.field.top - above.bottom).toBeCloseTo(6, 0);
  for (const list of [below, above]) {
    expect(list.left).toBeCloseTo(list.field.left, 0);
    expect(list.right - list.left).toBeGreaterThanOrEqual(list.field.right - list.field.left - 1);
  }
});

test('AC-V32: the list of an ordinary form field opens below it, and above only without room', async ({page}) => {
  await page.goto('/#settings/defaults');
  // Everything the settings load has its place before the measuring.
  await expect(page.locator('#video-row')).toHaveAttribute('data-ready', 'true');
  await page.waitForLoadState('networkidle');
  const select = page.locator('#settings-provider');
  await expect(select).toBeVisible();
  // The field stands low in the window, with more room above it than below.
  await page.evaluate(() => { document.body.style.paddingTop = '420px'; });
  const {below, above} = await bothSides(page, select, page.locator('#settings-provider'));
  expect(below.top - below.field.bottom).toBeCloseTo(6, 0);
  expect(above.field.top - above.bottom).toBeCloseTo(6, 0);
});
