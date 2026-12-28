import { readFileSync } from 'node:fs';
import { AUTOSAVE, drawn, expect, inOneFrame, inOrder, MIXED, ready, save, test, typeAtOnce } from './page.mjs';
import { cellsOf, xlsx } from './xlsx.mjs';

const rows = [
  ['Rent', 900],
  ['Food', 350],
  ['Total', '=B1+B2'],
];

test.beforeEach(({ cloud }) => {
  cloud.add('budget', 'Budget.xlsx', xlsx(rows));
});

/** Opens the workbook and gives the keyboard to its cells, with A1 chosen. */
async function open(page, cloud, id = 'budget') {
  await page.goto(`${cloud.url}/office/excel/?file=${id}`);
  await ready(page);
  const { width, height } = page.viewportSize();
  await page.mouse.click(width / 2, height * 0.6);
  await page.keyboard.press('ControlOrMeta+Home');
}

/** The cells of the last save; none before the first. */
const saved = (cloud) => (cloud.saves.length ? cellsOf(cloud.saves.at(-1).bytes) : {});

async function type(page, text) {
  await page.keyboard.type(text);
  await page.keyboard.press('Enter');
}

test('a changed cell is saved and formulas follow', async ({ page, cloud }) => {
  await open(page, cloud);
  await page.keyboard.press('ArrowRight');
  await type(page, '1000');
  await save(page);
  await expect(page.locator('#notice')).toContainText('Saved to TMA Cloud');
  expect(saved(cloud)).toEqual({ A1: 'Rent', B1: '1000', A2: 'Food', B2: '350', A3: 'Total', B3: '=B1+B2' });
  expect(cellsOf(cloud.saves.at(-1).bytes, true).B3).toBe('1350');

  // The next save comes by itself.
  await type(page, '400');
  await expect.poll(() => saved(cloud).B2, AUTOSAVE).toBe('400');
  inOrder(cloud);
});

test('a second window can only read, until it saves a file of its own', async ({ page, context, cloud }) => {
  await open(page, cloud);
  const second = await context.newPage();
  await second.goto(`${cloud.url}/office/excel/?file=budget`);
  await expect(second.locator('#notice')).toContainText('View only. You are editing this document in another window', {
    timeout: 90_000,
  });
  await expect(second.locator('#notice'), 'what comes next is a notice of its own').toBeHidden({ timeout: 20_000 });
  await open(second, cloud);
  // A notice goes away by itself, so it is watched for from before it comes.
  await Promise.all([expect(second.locator('#notice')).toContainText('View only.'), type(second, 'Mine')]);
  await save(second);
  const name = second.getByRole('dialog').getByRole('textbox');
  await name.fill('Copy');
  await name.press('Enter');
  await expect(second.locator('#notice')).toContainText('Saved to TMA Cloud as Copy.xlsx');
  expect(saved(cloud).A1, 'what was typed is not in it').toBe('Rent');
  await second.close();
  await page.waitForTimeout(1000);
  expect(cloud.files.get('budget').lock, 'and leaves the first its lock').not.toBeNull();
});

const OLD = {
  xls: ['This kind of file can be read here, but not written.', '=B1*2'],
  ods: ['Only the values of an ods file are shown here, not its formulas or formatting.', '1800'],
};
for (const [kind, [why, total]] of Object.entries(OLD)) {
  test(`an ${kind} file is shown and can be saved as an xlsx`, async ({ page, cloud }) => {
    cloud.add('old', `Old.${kind}`, readFileSync(`old/old.${kind}`));
    await page.goto(`${cloud.url}/office/excel/?file=old`);
    await expect(page.locator('#notice')).toContainText(why, { timeout: 90_000 });
    await ready(page);
    expect(cloud.files.get('old').lock).toBeNull();
    await save(page);
    const name = page.getByRole('dialog').getByRole('textbox');
    await name.fill('New');
    await name.press('Enter');
    await expect(page.locator('#notice')).toContainText('Saved to TMA Cloud as New.xlsx');
    expect(saved(cloud)).toEqual({ A1: 'Rent', B1: '900', A2: 'Total', B2: total });
  });
}

for (const [what, answer] of [
  ['after its password', 'demo'],
  ['when its password is not given', null],
]) {
  test(`a workbook with a password stays as it is, ${what}`, async ({ page, cloud }) => {
    const locked = readFileSync('old/password.xlsx');
    const file = cloud.add('locked', 'Locked.xlsx', locked);
    await page.goto(`${cloud.url}/office/excel/?file=locked`);
    await ready(page);
    if (answer) {
      await page.mouse.click(617, 332);
      await page.keyboard.type(answer);
      await drawn(page);
    }
    await page.keyboard.press(answer ? 'Enter' : 'Escape');
    await drawn(page);
    await page.mouse.click(640, 430);
    await type(page, 'Mine');
    await save(page);
    // Long enough for AutoSave.
    await page.waitForTimeout(5000);
    expect(cloud.saves).toEqual([]);
    expect(file.bytes).toBe(locked);
  });
}

test('letters that come faster than the page draws are all kept, in order', async ({ page, cloud }) => {
  await open(page, cloud);
  await typeAtOnce(page, `Rent and power ${MIXED}`);
  await page.keyboard.press('Enter');
  await expect.poll(() => saved(cloud).A1, AUTOSAVE).toBe(`Rent and power ${MIXED}`);
});

for (const key of ['ControlOrMeta+s', 'F12']) {
  test(`${key} saves a cell that is still open for typing`, async ({ page, cloud }) => {
    await open(page, cloud);
    await page.keyboard.press('ArrowRight');
    await page.keyboard.type('1000');
    await drawn(page);
    await page.keyboard.press(key);
    if (key === 'F12') await page.getByRole('dialog').getByRole('textbox').press('Enter');
    await expect(page.locator('#notice')).toContainText('Saved to TMA Cloud');
    expect(saved(cloud).B1).toBe('1000');
  });
}

test('a letter typed right after Ctrl+S is kept', async ({ page, cloud }) => {
  await open(page, cloud);
  await page.keyboard.press('ArrowRight');
  await type(page, '1000');
  await drawn(page);
  await inOneFrame(page, async () => {
    await save(page);
    await page.keyboard.type('475');
  });
  await page.keyboard.press('Enter');
  await drawn(page);
  await save(page);
  await expect.poll(() => cloud.saves.length).toBeGreaterThan(1);
  expect(saved(cloud).B2).toBe('475');
});

test('a phone changes a cell @phone', async ({ page, cloud, isMobile }) => {
  test.skip(!isMobile, 'typing with a keyboard has its own tests');
  await page.goto(`${cloud.url}/office/excel/?file=budget`);
  await ready(page);
  const { width, height } = page.viewportSize();
  await page.touchscreen.tap(width / 2, height * 0.6);
  await page.waitForTimeout(1000);
  await type(page, 'From a phone');
  await expect.poll(() => Object.values(saved(cloud)), AUTOSAVE).toContain('From a phone');
});
