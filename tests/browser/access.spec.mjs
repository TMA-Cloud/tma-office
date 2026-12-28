// Who may change a document, and what a page does when that ends.
import { editors, open } from './editors.mjs';
import { AUTOSAVE, downloaded, drawn, expect, inOneFrame, save, test, watchDownloads } from './page.mjs';

const { word, excel, powerpoint } = editors;
const notice = (page) => page.locator('#notice');
const member = (cloud, ...permissions) => {
  cloud.profile = { ...cloud.profile, isSubUser: true, permissions };
};

test.beforeEach(({ cloud }) => {
  cloud.add('file', word.name, word.make());
});

test('without the right to edit, Word opens to read', async ({ page, cloud }) => {
  member(cloud, 'files.download', 'files.upload');
  await page.goto(`${cloud.url}/office/word/edit/?file=file`);
  await expect(page).toHaveURL(/word\/view/, { timeout: 90_000 });
  await expect(page.locator('#reason')).toContainText("You don't have permission to edit files.");
  await expect(page.getByText('Hello')).toBeAttached({ timeout: 90_000 });
});

for (const [app, editor] of Object.entries({ excel, powerpoint })) {
  test(`without the right to edit, ${app} takes back what is typed`, async ({ page, cloud }) => {
    member(cloud, 'files.download');
    cloud.add('file', editor.name, editor.make());
    const says = (text) => expect(notice(page)).toContainText(text, { timeout: 90_000 });
    // A notice goes away by itself, so each is watched for from before it comes.
    await Promise.all([says("View only. You don't have permission to edit files."), open(page, cloud, editor)]);
    await expect(notice(page)).toBeHidden();
    await Promise.all([says('View only.'), editor.change(page, 'Mine')]);
    // Long enough for AutoSave.
    await page.waitForTimeout(5000);
    expect(cloud.saves).toEqual([]);
  });
}

for (const [app, editor] of Object.entries({ excel, powerpoint })) {
  test(`what is typed right before Save is not in the copy of a view-only file in ${app}`, async ({ page, cloud }) => {
    member(cloud, 'files.download', 'files.upload');
    cloud.add('file', editor.name, editor.make());
    await open(page, cloud, editor);
    await inOneFrame(page, async () => {
      await page.keyboard.type('Mine');
      await save(page);
    });
    const name = page.getByRole('dialog').getByRole('textbox');
    await name.fill('Copy');
    await name.press('Enter');
    await expect(notice(page)).toContainText('Saved to TMA Cloud as Copy.');
    expect(editor.has(cloud.saves[0].bytes, 'Mine')).toBe(false);
  });
}

test('without the right to upload, Save As is a download', async ({ page, cloud }) => {
  member(cloud, 'files.download', 'files.edit');
  await watchDownloads(page);
  await open(page, cloud, word);
  await word.change(page, 'Mine');
  const { name, bytes } = await downloaded(page, () => page.keyboard.press('F12'));
  expect(name).toBe(word.name);
  expect(word.has(bytes, 'Mine')).toBe(true);
  await expect(notice(page)).toContainText('A copy was downloaded. The document in TMA Cloud was not changed.');
});

test('a copy of refused changes can be downloaded', async ({ page, cloud }) => {
  await watchDownloads(page);
  await open(page, cloud, word);
  cloud.refuseSaves = 507;
  await word.change(page, 'Mine');
  await save(page);
  const { name, bytes } = await downloaded(page, () => page.getByRole('button', { name: 'Download my copy' }).click());
  expect(name).toBe(word.name);
  expect(word.has(bytes, 'Mine')).toBe(true);
});

test('after signing in again the changes are saved', async ({ page, cloud }) => {
  await open(page, cloud, word);
  cloud.signedOut = true;
  await word.change(page, 'Mine');
  await save(page);
  await expect(notice(page)).toContainText('You are signed out. Sign in to TMA Cloud in another tab, then try again.');
  cloud.signedOut = false;
  // Nobody asks for it: AutoSave tries again.
  await expect.poll(() => word.has(cloud.files.get('file').bytes, 'Mine'), { timeout: 60_000 }).toBe(true);
});

test('changes are saved when the tab is left', async ({ page, cloud }) => {
  await open(page, cloud, word);
  const saved = (text) => word.has(cloud.files.get('file').bytes, text);
  await word.change(page, 'First');
  await expect.poll(() => saved('First'), AUTOSAVE).toBe(true);
  // AutoSave now waits half a minute.
  await word.change(page, 'Mine');
  await drawn(page);
  expect(saved('Mine')).toBe(false);
  await page.evaluate(() => {
    Object.defineProperty(document, 'hidden', { value: true });
    document.dispatchEvent(new Event('visibilitychange'));
  });
  await expect.poll(() => saved('Mine'), { timeout: 10_000 }).toBe(true);
});

test('the lock is kept while the page is open, and given back', async ({ page, cloud }) => {
  await open(page, cloud, word);
  const file = cloud.files.get('file');
  const until = file.lock.until;
  await expect.poll(() => file.lock.until, { timeout: 50_000 }).toBeGreaterThan(until);
  await page.goto('about:blank');
  await expect.poll(() => file.lock).toBeNull();
});

test('a page the Back button brings back takes its lock again at once', async ({ page, cloud }) => {
  await open(page, cloud, word);
  const file = cloud.files.get('file');
  const event = (name) => page.evaluate((n) => dispatchEvent(new PageTransitionEvent(n, { persisted: true })), name);
  await event('pagehide');
  await expect.poll(() => file.lock).toBeNull();
  await event('pageshow');
  await expect.poll(() => file.lock?.userId, { timeout: 5_000 }).toBe('me');
});

test('a save right before the page got its lock is no conflict', async ({ page, cloud }) => {
  cloud.savedBeforeLock = word.make('Theirs');
  await open(page, cloud, word);
  await word.change(page, 'Mine');
  await save(page);
  await expect.poll(() => word.has(cloud.files.get('file').bytes, 'Mine')).toBe(true);
  expect(cloud.saves[0].baseVersion).toBe(2);
  expect(word.has(cloud.files.get('file').bytes, 'Theirs'), 'what they saved is still there').toBe(true);
});

test('someone who takes over the document is noticed before a save', async ({ page, cloud }) => {
  await open(page, cloud, word);
  cloud.takeOver('file');
  await expect(notice(page)).toContainText(
    "Sam is now editing this document in another window. Your changes can't be saved",
    {
      timeout: 50_000,
    },
  );
  await expect(page.getByRole('button', { name: 'Save as a new file' })).toBeVisible();
});
