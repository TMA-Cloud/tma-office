// Stands in for TMA Cloud: the file calls the pages make, on files kept in memory, and `/office/`
// passed on to the tma-office under test. Answers have the shape of TMA Cloud's own.
import http from 'node:http';

/** What TMA Cloud adds to the policy of a page; the browser keeps to both. */
const SITE_POLICY =
  "default-src 'self'; script-src 'self' 'wasm-unsafe-eval' 'unsafe-inline'; object-src 'none'; " +
  "style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; " +
  "frame-src blob:; worker-src 'self' blob:; frame-ancestors 'self'; base-uri 'self'; form-action 'self'";

const OFFICE = new URL(process.env.TMA_OFFICE ?? 'http://127.0.0.1:3200');
/** The headers TMA Cloud passes on to tma-office and back; `routes/office.rs` there has the lists. */
const ASKED = ['accept', 'accept-encoding', 'if-none-match', 'if-modified-since', 'range'];
const ANSWERED = [
  ...['content-type', 'content-length', 'content-encoding', 'content-range', 'content-security-policy'],
  ...['accept-ranges', 'cache-control', 'etag', 'last-modified', 'vary'],
];
/** How long an edit lock holds without being renewed. */
const LEASE = 120_000;
export const ME = { id: 'me', email: 'ada@example.test', name: 'Ada' };

export class Cloud {
  profile = ME;
  signedOut = false;
  files = new Map();
  /** Every save, in order: `{ id, baseVersion, bytes }`. */
  saves = [];
  /** The status every save is refused with. */
  refuseSaves = null;
  /** Whether saves wait for their answer until this is false again. */
  hold = false;
  /** How many saves have reached TMA Cloud and wait like that, or did. */
  held = 0;
  /** How many answers to a save get lost: the file is stored, but the line is cut before the page hears of it. */
  loseAnswers = 0;
  /** Bytes someone else saves right before the page gets its lock. */
  savedBeforeLock = null;
  /** What a page did that TMA Cloud never allows; each test ends by looking here. */
  mistakes = [];

  add(id, name, bytes, parentId = null) {
    this.files.set(id, { id, name, bytes, contentVersion: 1, parentId, lock: null });
    return this.files.get(id);
  }

  /** Has someone else take the lock of a file. */
  takeOver(id) {
    this.files.get(id).lock = { userId: 'sam', device: 'laptop', name: 'Sam', until: Infinity };
  }

  async start() {
    this.server = http.createServer((req, res) => this.answer(req, res));
    await new Promise((ready) => this.server.listen(0, '127.0.0.1', ready));
    this.url = `http://127.0.0.1:${this.server.address().port}`;
    return this;
  }

  stop() {
    this.server.closeAllConnections();
    this.server.close();
  }

  may(permission) {
    return !this.profile.isSubUser || this.profile.permissions.includes(permission);
  }

  async answer(req, res) {
    if (req.url.startsWith('/office/')) return passOn(req, res);
    const json = (status, body) => {
      res.writeHead(status, { 'content-type': 'application/json' });
      res.end(JSON.stringify(body));
    };
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const body = Buffer.concat(chunks);
    const [path] = req.url.split('?');
    if (req.method !== 'GET' && req.headers['x-requested-with'] !== 'XMLHttpRequest') {
      this.mistakes.push(`${req.method} ${path} without X-Requested-With`);
      return json(403, { message: 'Forbidden: missing CSRF header' });
    }
    if (this.signedOut) return json(401, { message: 'Not authenticated' });
    if (path === '/api/profile') return json(200, this.profile);

    const [, id, what] = path.match(/^\/api\/files\/(?:([^/]+)\/)?(\w+)$/) ?? [];
    const needs = {
      ...{ download: 'files.download', lock: 'files.edit', replace: 'files.edit', rename: 'files.edit' },
      upload: 'files.upload',
    }[what];
    if (needs && !(what === 'lock' && req.method === 'DELETE') && !this.may(needs)) {
      this.mistakes.push(`${req.method} ${path} without the right to`);
      return json(403, { message: 'You do not have permission to do this' });
    }
    if (what === 'upload') return this.upload(req, body, json);
    if (what === 'rename') {
      const change = JSON.parse(body);
      const renamed = this.files.get(change.id);
      renamed.name = change.name;
      return json(200, about(renamed));
    }
    const file = this.files.get(id);
    if (!file) return json(404, { message: 'File not found' });
    if (what === 'info') return json(200, about(file));
    if (what === 'download') {
      res.writeHead(200, { 'content-type': 'application/octet-stream' });
      return res.end(file.bytes);
    }
    const who = { userId: this.profile.id, device: req.headers['x-tma-device'] };
    if (file.lock?.until < Date.now()) file.lock = null;
    const theirs = file.lock && (file.lock.userId !== who.userId || file.lock.device !== who.device);
    if (what === 'lock' && req.method === 'DELETE') {
      if (!theirs) file.lock = null;
      return json(200, { released: true });
    }
    if (what === 'lock') {
      if (this.savedBeforeLock) {
        file.bytes = this.savedBeforeLock;
        file.contentVersion += 1;
        this.savedBeforeLock = null;
      }
      if (!theirs) file.lock = { ...who, name: this.profile.name, until: Date.now() + LEASE };
      return json(200, { acquired: !theirs, lock: file.lock });
    }
    if (what === 'replace') return this.replace(file, theirs, req, res, body, json);
    return json(404, { message: 'Not found' });
  }

  async upload(req, body, json) {
    const { file, parentId } = await form(req, body);
    if (this.refuseSaves) return json(this.refuseSaves, { message: 'Try again later' });
    const made = this.add(`new${this.files.size}`, file.name, Buffer.from(await file.arrayBuffer()), parentId ?? null);
    this.saves.push({ id: made.id, bytes: made.bytes });
    return json(200, about(made));
  }

  async replace(file, theirs, req, res, body, json) {
    const { baseVersion, file: sent } = await form(req, body);
    if (this.hold) this.held += 1;
    while (this.hold) await new Promise((done) => setTimeout(done, 50));
    if (this.loseAnswers > 0) {
      this.loseAnswers -= 1;
      if (Number(baseVersion) === file.contentVersion) await this.store(file, baseVersion, sent);
      return res.destroy();
    }
    if (this.refuseSaves) return json(this.refuseSaves, { message: 'Try again later' });
    if (Number(baseVersion) !== file.contentVersion) {
      return json(409, { message: 'This file was changed since you opened it' });
    }
    if (theirs) return json(409, { message: `${file.lock.name} is editing this file` });
    await this.store(file, baseVersion, sent);
    return json(200, about(file));
  }

  async store(file, baseVersion, sent) {
    file.bytes = Buffer.from(await sent.arrayBuffer());
    file.contentVersion += 1;
    this.saves.push({ id: file.id, baseVersion: Number(baseVersion), bytes: file.bytes });
  }
}

const about = ({ bytes, lock, ...file }) => file;

/** The fields of an upload. The server reads them as they come, so the file has to be the last. */
async function form(req, body) {
  const headers = { 'content-type': req.headers['content-type'] };
  const fields = [...(await new Response(body, { headers }).formData())];
  return Object.fromEntries(fields.slice(0, 1 + fields.findIndex(([name]) => name === 'file')));
}

function passOn(req, res) {
  const { hostname, port } = OFFICE;
  const headers = Object.fromEntries(
    ASKED.filter((name) => req.headers[name]).map((name) => [name, req.headers[name]]),
  );
  const onward = http.request({ hostname, port, path: req.url, method: req.method, headers }, (answer) => {
    const back = Object.fromEntries(
      ANSWERED.filter((name) => answer.headers[name]).map((name) => [name, answer.headers[name]]),
    );
    const policy = back['content-security-policy'];
    if (policy) back['content-security-policy'] = [policy, SITE_POLICY];
    res.writeHead(answer.statusCode, back);
    answer.pipe(res);
  });
  onward.on('error', (e) => res.writeHead(502).end(`tma-office does not answer: ${e.message}`));
  req.pipe(onward);
}
