import { readFileSync } from 'node:fs';
import { inflateSync } from 'node:zlib';
import { pdf } from './pdf.mjs';
import { expect, ready, save, test } from './page.mjs';

test.beforeEach(({ cloud }) => {
  cloud.add('paper', 'Paper.pdf', pdf('Hello', 'Second'));
});

async function open(page, cloud) {
  await page.goto(`${cloud.url}/office/pdf/?file=paper`);
  await ready(page);
}

/** Puts a sticky note on the page, by PdfCraft's own search for its tools. */
async function addNote(page, text) {
  await page.keyboard.press('ControlOrMeta+k');
  await page.waitForTimeout(500);
  await page.keyboard.type('sticky note');
  await page.waitForTimeout(500);
  await page.keyboard.press('Enter');
  await page.waitForTimeout(500);
  const { width, height } = page.viewportSize();
  const [x, y] = [width * 0.5, height * 0.5];
  await page.mouse.click(x, y);
  await page.waitForTimeout(500);
  await page.keyboard.type(text);
  await page.waitForTimeout(500);
  // "Post", below the text.
  await page.mouse.click(x + 37, y + 137);
  await page.waitForTimeout(500);
}

/** Text in a PDF is UTF-16 in hexadecimal or as bytes, or plain. */
function holds(bytes, text) {
  const utf16 = Buffer.from(text, 'utf16le').swap16();
  return (
    bytes.includes(utf16) ||
    bytes.includes(text) ||
    bytes.toString('latin1').toLowerCase().includes(utf16.toString('hex'))
  );
}

test('a note is saved when asked, never by itself, and the original stays inside', async ({ page, cloud }) => {
  const original = cloud.files.get('paper').bytes;
  await open(page, cloud);
  await addNote(page, 'Zoë 😀 was here');
  await page.waitForTimeout(5000);
  expect(cloud.saves).toHaveLength(0);

  await save(page);
  await expect(page.locator('#notice')).toContainText('Saved to TMA Cloud');
  const { bytes, baseVersion } = cloud.saves[0];
  expect(baseVersion).toBe(1);
  expect(holds(bytes, 'Zoë 😀 was here')).toBe(true);
  expect(bytes.subarray(0, original.length).equals(original)).toBe(true);
});

test('without the right to edit, a note is taken back', async ({ page, cloud }) => {
  cloud.profile = { ...cloud.profile, isSubUser: true, permissions: [] };
  await open(page, cloud);
  await expect(page.locator('#notice')).toContainText('View only.');
  await page.waitForTimeout(8000);
  await addNote(page, 'Mine');
  await expect(page.locator('#notice')).toContainText('View only.');
  await save(page);
  await page.waitForTimeout(1000);
  expect(cloud.saves).toHaveLength(0);
});

/** The page drawings in a PDF, unpacked. */
function drawings(bytes) {
  const file = bytes.toString('latin1');
  const streams = [...file.matchAll(/stream\r?\n(.*?)endstream/gs)].map(([, inside]) => {
    try {
      return inflateSync(Buffer.from(inside, 'latin1')).toString('latin1');
    } catch {
      return inside;
    }
  });
  return streams.join('\n');
}

// The editor hands the picture to a worker of ours, with models of its own to fetch.
test('the text of a scanned page is recognized', async ({ page, cloud, browserName }) => {
  test.skip(browserName !== 'chromium', 'slow, and the same code in every browser');
  cloud.add('scan', 'Scan.pdf', readFileSync('scan.pdf'));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(`${cloud.url}/office/pdf/?file=scan`);
  await ready(page);
  await page.keyboard.press('ControlOrMeta+k');
  await page.waitForTimeout(500);
  await page.keyboard.type('recognize text');
  await page.waitForTimeout(500);
  await page.keyboard.press('Enter');
  await page.waitForTimeout(3000);
  // "Recognize text" in the dialog.
  await page.mouse.click(780, 733);
  await expect(async () => {
    await save(page);
    await page.waitForTimeout(1000);
    expect(drawings(cloud.saves.at(-1)?.bytes ?? Buffer.alloc(0))).toContain('(48213)');
  }).toPass({ timeout: 100_000, intervals: [5000] });
});
