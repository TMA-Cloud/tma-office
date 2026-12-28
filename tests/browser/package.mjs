// Office packages for the tests: a zip of XML parts, made without compression and read back after a save.
import { crc32, inflateRawSync } from 'node:zlib';

export const xml = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>';
export const office = 'http://schemas.openxmlformats.org';

/** A part's `_rels` file; `relations` maps each id to `[kind, target]`. */
export function rels(relations) {
  const lines = Object.entries(relations).map(
    ([id, [kind, target]]) =>
      `<Relationship Id="${id}" Type="${office}/officeDocument/2006/relationships/${kind}" Target="${target}"/>`,
  );
  return `${xml}<Relationships xmlns="${office}/package/2006/relationships">${lines.join('')}</Relationships>`;
}

/** `[Content_Types].xml`; `parts` maps each part to its kind below `application/vnd.openxmlformats-officedocument.`. */
export function types(parts) {
  const lines = Object.entries(parts).map(
    ([name, kind]) =>
      `<Override PartName="/${name}" ContentType="application/vnd.openxmlformats-officedocument.${kind}+xml"/>`,
  );
  return `${xml}<Types xmlns="${office}/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>${lines.join('')}</Types>`;
}

export const escaped = (text) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;');

export function zip(parts) {
  const files = [];
  const directory = [];
  let offset = 0;
  for (const [name, text] of Object.entries(parts)) {
    const data = Buffer.from(text);
    const about = Buffer.alloc(26);
    about.writeUInt16LE(20, 0);
    about.writeUInt32LE(crc32(data), 10);
    about.writeUInt32LE(data.length, 14);
    about.writeUInt32LE(data.length, 18);
    about.writeUInt16LE(name.length, 22);
    const file = Buffer.concat([Buffer.from('PK\x03\x04'), about, Buffer.from(name), data]);
    const place = Buffer.alloc(14);
    place.writeUInt32LE(offset, 10);
    directory.push(Buffer.from('PK\x01\x02\x14\x00', 'latin1'), about, place, Buffer.from(name));
    files.push(file);
    offset += file.length;
  }
  const list = Buffer.concat(directory);
  const end = Buffer.alloc(22);
  end.write('PK\x05\x06', 0, 'latin1');
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(list.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...files, list, end]);
}

export function unzip(file, wanted) {
  const end = file.lastIndexOf('PK\x05\x06', undefined, 'latin1');
  let at = file.readUInt32LE(end + 16);
  while (file.readUInt32LE(at) === 0x02014b50) {
    const [name, extra, comment] = [28, 30, 32].map((field) => file.readUInt16LE(at + field));
    if (file.toString('utf8', at + 46, at + 46 + name) === wanted) {
      const start = file.readUInt32LE(at + 42);
      const from = start + 30 + file.readUInt16LE(start + 26) + file.readUInt16LE(start + 28);
      const data = file.subarray(from, from + file.readUInt32LE(at + 20));
      return file.readUInt16LE(at + 10) === 0 ? data : inflateRawSync(data);
    }
    at += 46 + name + extra + comment;
  }
  throw new Error(`no ${wanted} in the file`);
}
