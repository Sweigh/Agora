/**
 * Release notes (latest.json `notes`, written in Markdown for the GitHub
 * release) split into blocks for Settings → Updates. Only the subset the
 * notes use is understood: headings (`# x`, or a line that is only `**x**`),
 * `-`/`*` bullets, paragraphs, and inline `**bold**` / `` `code` ``. Anything
 * else stays plain text. The result is data rendered as elements, never as
 * HTML, so downloaded notes can't inject markup.
 */

export type InlinePart = { text: string; bold?: boolean; code?: boolean };

export type NotesBlock =
  | { kind: "heading"; parts: InlinePart[] }
  | { kind: "list"; items: InlinePart[][] }
  | { kind: "para"; parts: InlinePart[] };

/** `**bold**` and `` `code` `` inside a line; unmatched markers stay as text */
export function parseInline(line: string): InlinePart[] {
  const parts: InlinePart[] = [];
  const re = /\*\*(.+?)\*\*|`([^`]+)`/g;
  let last = 0;
  for (let m = re.exec(line); m; m = re.exec(line)) {
    if (m.index > last) parts.push({ text: line.slice(last, m.index) });
    if (m[1] !== undefined) parts.push({ text: m[1], bold: true });
    else parts.push({ text: m[2], code: true });
    last = m.index + m[0].length;
  }
  if (last < line.length) parts.push({ text: line.slice(last) });
  return parts.length ? parts : [{ text: line }];
}

const HEADING = /^#{1,6}\s+(.+?)\s*#*$/;
const BOLD_LINE = /^\*\*([^*].*?)\*\*:?$/;
const BULLET = /^[-*•]\s+(.*)$/;

export function parseReleaseNotes(notes: string): NotesBlock[] {
  const blocks: NotesBlock[] = [];
  let para: string[] = [];
  let list: InlinePart[][] | null = null;
  const flushPara = () => {
    if (para.length) blocks.push({ kind: "para", parts: parseInline(para.join(" ")) });
    para = [];
  };
  const flushList = () => {
    if (list?.length) blocks.push({ kind: "list", items: list });
    list = null;
  };
  for (const raw of notes.replace(/\r\n?/g, "\n").split("\n")) {
    const line = raw.trim();
    if (!line) {
      flushPara();
      flushList();
      continue;
    }
    const h = HEADING.exec(line) ?? BOLD_LINE.exec(line);
    if (h) {
      flushPara();
      flushList();
      blocks.push({ kind: "heading", parts: parseInline(h[1]) });
      continue;
    }
    const b = BULLET.exec(line);
    if (b) {
      flushPara();
      (list ??= []).push(parseInline(b[1]));
      continue;
    }
    // An indented line right after a bullet continues that bullet
    if (list && /^\s/.test(raw)) {
      const items: InlinePart[][] = list;
      items[items.length - 1] = [...items[items.length - 1], { text: " " }, ...parseInline(line)];
      continue;
    }
    flushList();
    para.push(line);
  }
  flushPara();
  flushList();
  return blocks;
}
