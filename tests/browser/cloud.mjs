// Stands in for TMA Cloud: the file calls the pages make, on files kept in memory, and `/office/`
// passed on to the tma-office under test. Answers have the shape of TMA Cloud's own.
import http from 'node:http';

/** What TMA Cloud adds to the policy of a page; the browser keeps to both. */
const SITE_POLICY =
  "default-src 'self'; script-src 'self' 'wasm-unsafe-eval' 'unsafe-inline'; object-src 'none'; " +
  "style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; " +
  "frame-src 'self'; worker-src 'self' blob:; frame-ancestors 'none'; base-uri 'self'; form-action 'self'";

const OFFICE = new URL(process.env.TMA_OFFICE ?? 'http://127.0.0.1:3200');
export const ME = { id: 'me', email: 'ada@example.test', name: 'Ada' };

export class Cloud {
  profile = ME;
  files = new Map();
  /** Every save, in order: `{ id, baseVersion, bytes }`. */
  saves = [];
  refuseSaves = null;

  add(id, name, bytes) {
    this.files.set(id, { id, name, bytes, contentVersion: 1, parentId: null, lock: null });
    return this.files.get(id);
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
    if (path === '/api/profile') return json(200, this.profile);
    if (path === '/api/files/upload') {
      const { file } = await form(req, body);
      const made = this.add(`new${this.files.size}`, file.name, Buffer.from(await file.arrayBuffer()));
      this.saves.push({ id: made.id, bytes: made.bytes });
      return json(200, about(made));
    }
    const [, id, what] = path.match(/^\/api\/files\/([^/]+)\/(\w+)$/) ?? [];
    const file = this.files.get(id);
    if (!file) return json(404, { message: 'File not found' });
    if (what === 'info') return json(200, about(file));
    if (what === 'download') {
      res.writeHead(200, { 'content-type': 'application/octet-stream' });
      return res.end(file.bytes);
    }
    const who = { userId: this.profile.id, device: req.headers['x-tma-device'] };
    const theirs = file.lock && (file.lock.userId !== who.userId || file.lock.device !== who.device);
    if (what === 'lock' && req.method === 'DELETE') {
      if (!theirs) file.lock = null;
      return json(200, { released: !theirs });
    }
    if (what === 'lock') {
      if (!theirs) file.lock = { ...who, name: this.profile.name };
      return json(200, { acquired: !theirs, lock: file.lock });
    }
    if (what === 'replace') {
      const { baseVersion, file: sent } = await form(req, body);
      if (theirs) return json(409, { message: `${file.lock.name} is editing this file` });
      if (Number(baseVersion) !== file.contentVersion) {
        return json(409, { message: 'This file was changed since you opened it' });
      }
      if (this.refuseSaves) return json(this.refuseSaves, { message: 'Try again later' });
      file.bytes = Buffer.from(await sent.arrayBuffer());
      file.contentVersion += 1;
      this.saves.push({ id, baseVersion: Number(baseVersion), bytes: file.bytes });
      return json(200, about(file));
    }
    return json(404, { message: 'Not found' });
  }
}

const about = ({ bytes, lock, ...file }) => file;

async function form(req, body) {
  const headers = { 'content-type': req.headers['content-type'] };
  return Object.fromEntries(await new Response(body, { headers }).formData());
}

function passOn(req, res) {
  const { hostname, port } = OFFICE;
  const onward = http.request({ hostname, port, path: req.url, method: req.method, headers: req.headers }, (answer) => {
    const policy = answer.headers['content-security-policy'];
    if (policy) answer.headers['content-security-policy'] = [policy, SITE_POLICY];
    res.writeHead(answer.statusCode, answer.headers);
    answer.pipe(res);
  });
  onward.on('error', (e) => res.writeHead(502).end(`tma-office does not answer: ${e.message}`));
  req.pipe(onward);
}
