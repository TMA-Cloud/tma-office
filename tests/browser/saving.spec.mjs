// What becomes of the changes when a save does not go well, or another document is open too. The same for every
// editor, since each has its own way to save.
import { editors, open } from './editors.mjs';
import { downloaded, drawn, expect, inOrder, save, test, watchDownloads } from './page.mjs';

const notice = (page) => page.locator('#notice');

/** Whether the browser would ask before it leaves the page. */
const asksToLeave = (page) =>
  page.evaluate(() => {
    const leaving = new Event('beforeunload', { cancelable: true });
    window.dispatchEvent(leaving);
    return leaving.defaultPrevented;
  });

/** Closes the document in front, whose changes the editor asks about, and has it save them. */
async function closeAndSave(page) {
  await page.keyboard.press('ControlOrMeta+w');
  await drawn(page);
  await page.keyboard.press('Enter');
  await drawn(page);
}

for (const [app, editor] of Object.entries(editors)) {
  test.describe(app, () => {
    test.beforeEach(({ cloud }) => {
      cloud.add('file', editor.name, editor.make(), 'folder');
    });
    const saved = (cloud, text) => editor.has(cloud.files.get('file').bytes, text);

    test('a save that fails loses nothing and can be repeated', async ({ page, cloud }) => {
      await open(page, cloud, editor);
      expect(await asksToLeave(page), 'nothing was changed').toBe(false);
      cloud.refuseSaves = 503;
      await editor.change(page, 'Kept');
      await save(page);
      await expect(notice(page)).toContainText('Not saved. Try again later. Your changes are still open here.');
      expect(await asksToLeave(page)).toBe(true);

      cloud.refuseSaves = null;
      await save(page);
      await expect(notice(page)).toContainText('Saved to TMA Cloud');
      expect(saved(cloud, 'Kept')).toBe(true);
      await drawn(page);
      expect(await asksToLeave(page)).toBe(false);
    });

    test('a save refused in a hidden tab makes the page ask before it closes', async ({ page, cloud }) => {
      await open(page, cloud, editor);
      cloud.hold = true;
      await editor.change(page, 'Kept');
      await save(page);
      await expect.poll(() => cloud.held).toBe(1);
      // A hidden tab draws nothing, so the editor hears of no answer.
      await page.evaluate(() => {
        window.requestAnimationFrame = () => 0;
      });
      cloud.refuseSaves = 503;
      cloud.hold = false;
      await expect(notice(page)).toContainText('Not saved.');
      expect(await asksToLeave(page)).toBe(true);
    });

    test('what is typed while a save is under way is saved after it', async ({ page, cloud }) => {
      await open(page, cloud, editor);
      cloud.hold = true;
      await editor.change(page, 'First');
      await save(page);
      await drawn(page);
      await editor.change(page, 'Second');
      expect(cloud.saves, 'the first is still under way').toHaveLength(0);
      expect(await asksToLeave(page)).toBe(true);
      cloud.hold = false;
      // AutoSave may have come before it, with half of the first word.
      const between = ({ bytes }) => editor.has(bytes, 'First') && !editor.has(bytes, 'Second');
      await expect.poll(() => cloud.saves.some(between)).toBe(true);
      await drawn(page);
      await save(page);
      await expect.poll(() => saved(cloud, 'First') && saved(cloud, 'Second')).toBe(true);
    });

    test('a save by hand during another one is not dropped', async ({ page, cloud }) => {
      await open(page, cloud, editor);
      cloud.hold = true;
      await editor.change(page, 'First');
      if (editor.noAutosave) await save(page);
      await expect.poll(() => cloud.held, 'one is under way').toBe(1);
      await editor.change(page, 'Second');
      await save(page);
      await drawn(page);
      cloud.hold = false;
      // Less than AutoSave waits after its last one, so it is not what saves this.
      await expect.poll(() => saved(cloud, 'First') && saved(cloud, 'Second'), { timeout: 15_000 }).toBe(true);
      inOrder(cloud);
    });

    test('Save As during another save still asks for a name', async ({ page, cloud }) => {
      await open(page, cloud, editor);
      cloud.hold = true;
      await editor.change(page, 'Mine');
      if (editor.noAutosave) await save(page);
      await expect.poll(() => cloud.held, 'one is under way').toBe(1);
      await page.keyboard.press(editor.saveAs);
      const name = page.getByRole('dialog').getByRole('textbox');
      await name.fill('Copy');
      cloud.hold = false;
      await name.press('Enter');
      await expect(notice(page)).toContainText('Saved to TMA Cloud as Copy.');
      const copy = [...cloud.files.values()].find((file) => file.name.startsWith('Copy.'));
      expect(editor.has(copy.bytes, 'Mine')).toBe(true);
    });

    test('a save whose answer got lost is no conflict', async ({ page, cloud }) => {
      await open(page, cloud, editor);
      // Browsers repeat a request by themselves once or twice.
      cloud.loseAnswers = 9;
      await editor.change(page, 'First');
      await save(page);
      await expect(notice(page)).toContainText("Not saved. TMA Cloud can't be reached.");
      cloud.loseAnswers = 0;
      await editor.change(page, 'Second');
      await save(page);
      await expect.poll(() => saved(cloud, 'Second')).toBe(true);
      expect(saved(cloud, 'First')).toBe(true);
      await drawn(page);
      expect(await asksToLeave(page)).toBe(false);
    });

    test('another document beside it never replaces it', async ({ page, cloud }) => {
      const original = cloud.files.get('file').bytes;
      await watchDownloads(page);
      await open(page, cloud, editor);
      await editor.beside(page, editor.name, editor.make('Theirs'));
      await editor.focus(page);
      await editor.change(page, 'Beside');
      const { bytes } = await downloaded(page, () => save(page));
      expect(editor.has(bytes, 'Beside')).toBe(true);
      await expect(notice(page)).toContainText("This document isn't in TMA Cloud");
      // Long enough for AutoSave.
      await page.waitForTimeout(4000);
      expect(cloud.saves).toEqual([]);
      expect(cloud.files.get('file').bytes.equals(original)).toBe(true);
    });

    test('a newer version is not saved over, and the changes go to a new file beside it', async ({ page, cloud }) => {
      await open(page, cloud, editor);
      cloud.files.get('file').contentVersion = 7;
      await editor.change(page, 'Mine');
      await save(page);
      await expect(notice(page)).toContainText('Not saved. This file was changed since you opened it.');
      await page.getByRole('button', { name: 'Save as a new file' }).click();
      const name = page.getByRole('dialog').getByRole('textbox');
      await name.fill('Mine');
      await name.press('Enter');
      await expect(notice(page)).toContainText('Saved to TMA Cloud as Mine.');
      const made = cloud.files.get(cloud.saves[0].id);
      expect(editor.has(made.bytes, 'Mine')).toBe(true);
      expect(made.parentId, 'in the same folder').toBe('folder');
      expect(saved(cloud, 'Mine')).toBe(false);
      await expect.poll(() => made.lock?.userId, 'it is the open one now').toBe('me');
      expect(cloud.files.get('file').lock).toBeNull();
    });
  });
}

test('a connection that stays away for several saves makes no conflict', async ({ page, cloud }) => {
  const { word } = editors;
  const file = cloud.add('file', word.name, word.make());
  await open(page, cloud, word);
  // The first is stored without an answer; those after it are not, as they still name the version before.
  cloud.loseAnswers = 1000;
  for (const text of ['First', 'Second']) {
    const left = cloud.loseAnswers;
    await word.change(page, text);
    await save(page);
    await expect.poll(() => cloud.loseAnswers).toBeLessThan(left);
    await expect(notice(page)).toContainText("Not saved. TMA Cloud can't be reached.");
    await drawn(page);
  }
  cloud.loseAnswers = 0;
  await word.change(page, 'Third');
  await save(page);
  await expect.poll(() => word.has(file.bytes, 'Third')).toBe(true);
  expect(word.has(file.bytes, 'First Second')).toBe(true);
});

// PdfCraft closes a document as soon as it handed it over, before TMA Cloud has it.
test.describe('closing a PDF', () => {
  const editor = editors.pdf;
  test.beforeEach(({ cloud }) => {
    cloud.add('file', editor.name, editor.make());
  });

  test('one from this computer is saved to this computer', async ({ page, cloud }) => {
    await watchDownloads(page);
    await open(page, cloud, editor);
    await editor.beside(page, 'Other.pdf', editor.make('Theirs'));
    await editor.change(page, 'Beside');
    const { name, bytes } = await downloaded(page, () => closeAndSave(page));
    expect(name).toBe('Other.pdf');
    expect(editor.has(bytes, 'Beside')).toBe(true);
    expect(cloud.saves).toEqual([]);
  });

  test('two with the same name are not mixed up', async ({ page, cloud }) => {
    await open(page, cloud, editor);
    await editor.beside(page, editor.name, editor.make('Theirs'));
    await editor.change(page, 'Beside');
    await closeAndSave(page);
    await page.waitForTimeout(1000);
    expect(cloud.saves).toEqual([]);
    expect(await asksToLeave(page), 'it stays open').toBe(true);
  });

  test('changes TMA Cloud refused are open again', async ({ page, cloud }) => {
    await open(page, cloud, editor);
    await editor.change(page, 'Kept');
    cloud.refuseSaves = 503;
    await closeAndSave(page);
    await expect(notice(page)).toContainText('Not saved. Try again later. Your changes are still open here.');
    await drawn(page);
    expect(await asksToLeave(page)).toBe(true);
    cloud.refuseSaves = null;
    await save(page);
    await expect(notice(page)).toContainText('Saved to TMA Cloud');
    expect(editor.has(cloud.files.get('file').bytes, 'Kept')).toBe(true);
  });
});
