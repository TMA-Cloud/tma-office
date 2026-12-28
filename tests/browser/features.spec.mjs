// What an editor asks the page or TMA Cloud for, apart from saving: another name, a new file, a print, a link.
import { written } from './docx.mjs';
import { editors, open } from './editors.mjs';
import { AUTOSAVE, downloaded, drawn, expect, noAutosave, ready, save, test, watchDownloads } from './page.mjs';
import { linked } from './pdf.mjs';

const { word, excel, powerpoint, pdf } = editors;
const notice = (page) => page.locator('#notice');

test.beforeEach(({ cloud }) => {
  cloud.add('file', word.name, word.make(), 'folder');
});

/** By a click on the document's name at the top. */
async function rename(page, name) {
  await page.mouse.click(page.viewportSize().width / 2, 16);
  await drawn(page);
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.type(name);
  await page.keyboard.press('Enter');
  // WordCraft ignores a click in the frame that closes the box.
  await drawn(page);
}

test('a new name in the editor is the new name in TMA Cloud', async ({ page, cloud }) => {
  await open(page, cloud, word);
  await rename(page, 'Invitation');
  const file = cloud.files.get('file');
  await expect.poll(() => file.name).toBe('Invitation.docx');
  await expect(page).toHaveTitle('Invitation.docx - TMA Cloud');
  await word.focus(page);
  await word.change(page, 'Mine');
  await save(page);
  await expect.poll(() => word.has(file.bytes, 'Mine'), 'it is still the same file').toBe(true);
});

test('Save As goes on in the new file', async ({ page, cloud }) => {
  await noAutosave(page);
  await open(page, cloud, word);
  await word.change(page, 'Mine');
  await page.keyboard.press('F12');
  const name = page.getByRole('dialog').getByRole('textbox');
  await name.fill('Invitation');
  await name.press('Enter');
  await expect(notice(page)).toContainText('Saved to TMA Cloud as Invitation.docx');
  const made = cloud.files.get(cloud.saves[0].id);
  expect([made.name, made.parentId]).toEqual(['Invitation.docx', 'folder']);
  await expect(page).toHaveURL(new RegExp(`file=${made.id}$`));
  await word.focus(page);
  await word.change(page, 'More');
  await save(page);
  await expect.poll(() => word.has(made.bytes, 'More')).toBe(true);
  expect(word.has(cloud.files.get('file').bytes, 'Mine'), 'the first is as it was').toBe(false);
});

test('AutoSave goes on after TMA Cloud refused a new file', async ({ page, cloud }) => {
  await open(page, cloud, word);
  await word.change(page, 'Mine');
  await expect.poll(() => cloud.saves.length, 'it is on').toBeGreaterThan(0);
  cloud.refuseSaves = 400;
  await page.keyboard.press('F12');
  await page.getByRole('dialog').getByRole('textbox').press('Enter');
  await expect(notice(page)).toContainText('Not saved.');
  cloud.refuseSaves = null;
  await word.focus(page);
  await word.change(page, 'More');
  await expect.poll(() => word.has(cloud.files.get('file').bytes, 'More'), AUTOSAVE).toBe(true);
});

test('what is downloaded instead of a new file has the name typed for it', async ({ page, cloud }) => {
  await watchDownloads(page);
  await open(page, cloud, word);
  await word.change(page, 'Mine');
  await page.keyboard.press('F12');
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('textbox').fill('Invitation');
  const { name, bytes } = await downloaded(page, () =>
    dialog.getByRole('button', { name: 'Download instead' }).click(),
  );
  expect(name).toBe('Invitation.docx');
  expect(word.has(bytes, 'Mine')).toBe(true);
});

test("PowerPoint's Save As writes a file PowerPoint opens", async ({ page, cloud }) => {
  cloud.add('file', powerpoint.name, powerpoint.make());
  await open(page, cloud, powerpoint);
  await powerpoint.change(page, 'Mine');
  await page.keyboard.press('ControlOrMeta+Shift+S');
  const name = page.getByRole('dialog').getByRole('textbox');
  await name.fill('Talk');
  await name.press('Enter');
  await expect(notice(page)).toContainText('Saved to TMA Cloud as Talk.pptx');
  expect(powerpoint.has(cloud.saves.at(-1).bytes, 'Mine')).toBe(true);
});

/** Where a browser prints no PDF from a frame. */
const byHand = { firefox: ['word', 'excel'], webkit: ['word'] };
/** The button that prints, once Ctrl+P showed it. */
const PRINT = { word: { x: 264, y: 120 }, pdf: { x: 1098, y: 656 } };

for (const [app, editor] of Object.entries({ word, excel, pdf })) {
  test(`${app} prints through the browser`, async ({ page, cloud, browserName }) => {
    cloud.add('file', editor.name, editor.make());
    const problems = [];
    page.on('console', (message) => {
      if (/Content Security Policy|couldn't print|Refused to load/.test(message.text())) problems.push(message.text());
    });
    await watchDownloads(page);
    await open(page, cloud, editor);
    await page.keyboard.press('ControlOrMeta+p');
    await drawn(page);
    if (PRINT[app]) await page.mouse.click(PRINT[app].x, PRINT[app].y);
    // WordCraft knows that Safari won't, and Firefox refuses it: the person prints from a tab of its own.
    if (byHand[browserName]?.includes(app)) {
      const opened = page.context().waitForEvent('page');
      await page.getByRole('button', { name: /^Open (the )?PDF$/ }).click();
      await opened;
      return;
    }
    await expect(page.locator('iframe')).toBeAttached();
    // PdfCraft prints a picture of each page instead.
    const type = app === 'pdf' ? 'image/png' : 'application/pdf';
    expect(await page.evaluate(() => window.lastMade.type)).toBe(type);
    await page.waitForTimeout(2000);
    expect(problems).toEqual([]);
  });
}

test('a CSV file is shown, but not changed', async ({ page, cloud }) => {
  cloud.add('file', 'Budget.csv', Buffer.from('Rent,900\nFood,350\n'));
  await page.goto(`${cloud.url}/office/excel/?file=file`);
  await expect(notice(page)).toContainText('View only. This kind of file can be read here, but not written.', {
    timeout: 90_000,
  });
  await ready(page);
  await excel.focus(page);
  await excel.change(page, 'Mine');
  await page.waitForTimeout(5000);
  expect(cloud.saves).toEqual([]);
});

for (const app of Object.keys(editors)) {
  test(`${app} says so when a file cannot be read, and leaves it to others`, async ({ page, cloud }) => {
    const file = cloud.add('broken', editors[app].name, Buffer.from('PK\x03\x04, and nothing more'));
    await page.goto(`${cloud.url}/office/${editors[app].path}/?file=broken`);
    await expect(page.locator('#status')).toContainText(app === 'word' ? "can't be shown" : "couldn't be opened");
    await expect.poll(() => file.lock).toBeNull();
  });
}

test('a page that cannot get its editor says so', async ({ page, cloud }) => {
  await page.route(/\.wasm$/, (route) => route.abort());
  await page.goto(`${cloud.url}/office/word/edit/?file=file`);
  await expect(page.locator('#status')).toContainText("The page couldn't be loaded.");
});

for (const [app, editor] of Object.entries(editors)) {
  test(`${app} gets the font a typed letter needs, and no other`, async ({ page, cloud }) => {
    cloud.add('file', editor.name, editor.make());
    const fonts = [];
    page.on('request', (request) => {
      const [, font] = /\/office\/fonts\/([\w-]+)\.ttf$/.exec(request.url()) ?? [];
      if (font) fonts.push(font);
    });
    await open(page, cloud, editor);
    expect(fonts).not.toContain('ethiopic');
    await editor.change(page, 'ሀ');
    await expect.poll(() => fonts).toContain('ethiopic');
    expect(fonts).not.toContain('armenian');
  });
}

test('Word gets the dictionary of the language of the text', async ({ page, cloud }) => {
  cloud.add('file', word.name, written('es-ES', 'Hola amigos'));
  const asked = page.waitForRequest(/\/office\/dictionaries\/es\.dic$/);
  await open(page, cloud, word);
  await word.change(page, 'palabrra');
  expect((await (await asked).response()).status()).toBe(200);
});

test('a link in a document opens a page that knows nothing of this one', async ({ page, context, cloud }) => {
  await context.route('https://example.test/**', (route) => route.fulfill({ body: 'There' }));
  cloud.add('file', pdf.name, linked('Hello', 'https://example.test/there'));
  await open(page, cloud, pdf);
  const opened = context.waitForEvent('page');
  await page.mouse.click(page.viewportSize().width / 2, 450);
  await drawn(page);
  // PdfCraft asks first; this is its "Open link".
  await page.mouse.click(725, 444);
  const other = await opened;
  await other.waitForLoadState();
  expect([other.url(), await other.evaluate(() => window.opener)]).toEqual(['https://example.test/there', null]);
});
