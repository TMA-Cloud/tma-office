// What a page takes from TMA Cloud, whichever editor it shows: the theme, and the name of the tab.
import { docx } from './docx.mjs';
import { expect, ready, test } from './page.mjs';
import { pdf } from './pdf.mjs';
import { pptx } from './pptx.mjs';
import { xlsx } from './xlsx.mjs';

const pages = {
  'word/edit': ['Letter.docx', () => docx('Hello')],
  excel: ['Budget.xlsx', () => xlsx([['Rent', 900]])],
  powerpoint: ['Kickoff.pptx', () => pptx('Hello')],
  pdf: ['Lease.pdf', () => pdf('Hello')],
};

/** The pixels of a part of the page, each as [red, green, blue]. */
async function pixels(page, clip) {
  const picture = await page.screenshot({ clip });
  return page.evaluate(
    async (bytes) => {
      const image = await createImageBitmap(new Blob([new Uint8Array(bytes)]));
      const copy = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height });
      const pen = copy.getContext('2d');
      pen.drawImage(image, 0, 0);
      const { data } = pen.getImageData(0, 0, image.width, image.height);
      return Array.from({ length: data.length / 4 }, (_, i) => [...data.slice(i * 4, i * 4 + 3)]);
    },
    [...picture],
  );
}

/** How bright the bar at the top is. It is drawn, so its color is read from a picture of it. */
async function brightness(page) {
  const values = (await pixels(page, { x: page.viewportSize().width / 2, y: 40, width: 60, height: 20 })).flat();
  return values.reduce((sum, v) => sum + v, 0) / values.length;
}

/** How many colors the top of the page has: a blank one has one. */
async function colors(page) {
  const top = await pixels(page, { x: 0, y: 0, width: page.viewportSize().width, height: 150 });
  return new Set(top.map(String)).size;
}

for (const [path, [name, make]] of Object.entries(pages)) {
  test(`${path}: the theme and the tab are TMA Cloud's @phone`, async ({ page, cloud }) => {
    cloud.add('file', name, make());
    await page.emulateMedia({ colorScheme: 'dark' });
    await page.addInitScript(() => localStorage.setItem('tma-prefs', '(theme:Light,grid_view:false)'));
    await page.goto(`${cloud.url}/office/${path}/?file=file`);
    await ready(page);
    // The browser asks for dark.
    expect(await brightness(page)).toBeGreaterThan(180);
    expect(await colors(page), 'and something is drawn').toBeGreaterThan(20);
    await expect(page).toHaveTitle(`${name} - TMA Cloud`);
  });
}

test('a theme chosen in TMA Cloud shows in a page that is open', async ({ page, context, cloud }) => {
  cloud.add('file', 'Letter.docx', docx('Hello'));
  await page.goto(`${cloud.url}/office/word/edit/?file=file`);
  await ready(page);
  const light = await brightness(page);
  const web = await context.newPage();
  await web.goto(`${cloud.url}/office/word/view/`);
  await web.evaluate(() => localStorage.setItem('tma-prefs', '(theme:Dark,grid_view:false)'));
  await page.bringToFront();
  await expect.poll(() => brightness(page)).toBeLessThan(light / 2);
});
