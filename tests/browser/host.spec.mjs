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

/** How bright the bar at the top is. It is drawn, so its colour is read from a picture of it. */
async function brightness(page) {
  const { width } = page.viewportSize();
  const picture = await page.screenshot({ clip: { x: width / 2, y: 40, width: 60, height: 20 } });
  return page.evaluate(
    async (bytes) => {
      const image = await createImageBitmap(new Blob([new Uint8Array(bytes)]));
      const copy = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height });
      const pen = copy.getContext('2d');
      pen.drawImage(image, 0, 0);
      const data = pen.getImageData(0, 0, image.width, image.height).data.filter((_, i) => i % 4 !== 3);
      return data.reduce((sum, v) => sum + v, 0) / data.length;
    },
    [...picture],
  );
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
    await expect(page).toHaveTitle(`${name} - TMA Cloud`);
  });
}
