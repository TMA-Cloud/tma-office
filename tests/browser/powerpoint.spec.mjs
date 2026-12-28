import { readFileSync } from 'node:fs';
import { drawn, expect, MIXED, ready, save, test, typeAtOnce } from './page.mjs';
import { pptx, slideText } from './pptx.mjs';

test.beforeEach(({ cloud }) => {
  cloud.add('talk', 'Talk.pptx', pptx('Hello', 'Second'));
});

/** Opens the presentation and puts the cursor in the text of its first slide. */
async function open(page, cloud) {
  await page.goto(`${cloud.url}/office/powerpoint/?file=talk`);
  await focus(page);
}

async function focus(page) {
  await ready(page);
  const { width, height } = page.viewportSize();
  await page.mouse.dblclick(width * 0.55, height * 0.55);
  await drawn(page);
}

const saved = (cloud) => slideText(cloud.saves.at(-1).bytes);

test('changed text is saved, by hand and by itself', async ({ page, cloud }) => {
  await open(page, cloud);
  await page.keyboard.press('End');
  await page.keyboard.type(' world');
  await drawn(page);
  await save(page);
  await expect(page.locator('#notice')).toContainText('Saved to TMA Cloud');
  expect(cloud.saves[0].baseVersion).toBe(1);
  expect(saved(cloud)).toBe('Hello world');

  await page.keyboard.type('!');
  await expect.poll(() => cloud.saves.length, { timeout: 20_000 }).toBe(2);
  expect(cloud.saves[1].baseVersion).toBe(2);
  expect(saved(cloud)).toBe('Hello world!');
});

test('letters that come faster than the page draws keep their order', async ({ page, cloud }) => {
  await open(page, cloud);
  await page.keyboard.press('End');
  await typeAtOnce(page, MIXED);
  await expect.poll(() => cloud.saves.length, { timeout: 20_000 }).toBe(1);
  expect(saved(cloud)).toBe(`Hello${MIXED}`);
});

test('a ppt file is shown and can be saved as a pptx', async ({ page, cloud }) => {
  cloud.add('old', 'Old.ppt', readFileSync('old/old.ppt'));
  await page.goto(`${cloud.url}/office/powerpoint/?file=old`);
  await expect(page.locator('#notice')).toContainText('View only.', { timeout: 90_000 });
  await ready(page);
  expect(cloud.files.get('old').lock).toBeNull();
  await save(page);
  const name = page.getByRole('dialog').getByRole('textbox');
  await name.fill('New');
  await name.press('Enter');
  await expect(page.locator('#notice')).toContainText('Saved to TMA Cloud as New.pptx');
  expect(saved(cloud)).toBe('An old talk');
});

test('a presentation with macros is view-only and nothing typed stays in it', async ({ page, cloud }) => {
  cloud.add('macros', 'Macros.pptm', pptx('Hello'));
  await page.goto(`${cloud.url}/office/powerpoint/?file=macros`);
  await expect(page.locator('#notice')).toContainText('Editing would remove its macros.', { timeout: 90_000 });
  await focus(page);
  await page.keyboard.type('Mine');
  await save(page);
  const name = page.getByRole('dialog').getByRole('textbox');
  await name.fill('Copy');
  await name.press('Enter');
  await expect(page.locator('#notice')).toContainText('Saved to TMA Cloud as Copy.pptx');
  expect(saved(cloud)).toBe('Hello');
  expect(cloud.files.get('macros').lock).toBeNull();
});
