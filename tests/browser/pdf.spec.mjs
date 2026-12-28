import { readFileSync } from 'node:fs';
import { addNote, editors, streams } from './editors.mjs';
import { pdf } from './pdf.mjs';
import { drawn, expect, MIXED, ready, save, test } from './page.mjs';

test.beforeEach(({ cloud }) => {
  cloud.add('paper', 'Paper.pdf', pdf('Hello', 'Second'));
});

async function open(page, cloud) {
  await page.goto(`${cloud.url}/office/pdf/?file=paper`);
  await ready(page);
}

test('a note is saved when asked, never by itself, and the original stays inside', async ({ page, cloud }) => {
  const original = cloud.files.get('paper').bytes;
  await open(page, cloud);
  await addNote(page, MIXED);
  await page.waitForTimeout(5000);
  expect(cloud.saves).toHaveLength(0);

  await save(page);
  await expect(page.locator('#notice')).toContainText('Saved to TMA Cloud');
  const { bytes, baseVersion } = cloud.saves[0];
  expect(baseVersion).toBe(1);
  expect(editors.pdf.has(bytes, MIXED)).toBe(true);
  expect(bytes.subarray(0, original.length).equals(original)).toBe(true);
});

test('without the right to edit, a note is taken back', async ({ page, cloud }) => {
  cloud.profile = { ...cloud.profile, isSubUser: true, permissions: ['files.download'] };
  const told = () => expect(page.locator('#notice')).toContainText('View only.', { timeout: 90_000 });
  // A notice goes away by itself, so each is watched for from before it comes.
  await Promise.all([told(), open(page, cloud)]);
  await expect(page.locator('#notice'), 'what comes next is a notice of its own').toBeHidden({ timeout: 20_000 });
  await Promise.all([told(), addNote(page, 'Mine')]);
  await save(page);
  await page.waitForTimeout(1000);
  expect(cloud.saves).toHaveLength(0);
});

// The editor hands the picture to a worker of ours, with models of its own to fetch.
test('the text of a scanned page is recognized', async ({ page, cloud, browserName }) => {
  test.skip(browserName !== 'chromium', 'slow, and the same code in every browser');
  cloud.add('scan', 'Scan.pdf', readFileSync('scan.pdf'));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(`${cloud.url}/office/pdf/?file=scan`);
  await ready(page);
  await page.keyboard.press('ControlOrMeta+k');
  await drawn(page);
  await page.keyboard.type('recognize text');
  await drawn(page);
  await page.keyboard.press('Enter');
  await page.waitForTimeout(3000);
  // "Recognize text" in the dialog.
  await page.mouse.click(780, 733);
  await expect(async () => {
    await save(page);
    await page.waitForTimeout(1000);
    expect(streams(cloud.saves.at(-1)?.bytes ?? Buffer.alloc(0))).toContain('(48213)');
  }).toPass({ timeout: 100_000, intervals: [5000] });
});
