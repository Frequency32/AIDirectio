/** A piece of an answer. The page shows every piece as text; nothing in an answer can become a link, a picture or HTML. */
export type Span = { kind: "text" | "bold" | "code"; text: string };
export type Block = { kind: "text" | "heading"; spans: Span[] } | { kind: "code"; text: string };

/** Understands the few signs models use most: **bold**, `code`, # headings, - lists and blocks between ```. */
export function format(answer: string): Block[] {
  const blocks: Block[] = [];
  let lines: string[] = [];
  let code: { fence: string; lines: string[] } | null = null;
  const flush = () => {
    const text = lines.join("\n").replace(/^\n+|\s+$/g, "");
    if (text) blocks.push({ kind: "text", spans: spans(text) });
    lines = [];
  };
  for (const line of answer.split("\n")) {
    const fence = /^\s*(`{3,})/.exec(line)?.[1];
    if (code) {
      if (fence && fence.length >= code.fence.length && line.trim() === fence) {
        blocks.push({ kind: "code", text: code.lines.join("\n") });
        code = null;
      } else code.lines.push(line);
    } else if (fence) {
      flush();
      code = { fence, lines: [] };
    } else if (/^#{1,6} +\S/.test(line)) {
      flush();
      blocks.push({ kind: "heading", spans: spans(line.replace(/^#+ +/, "").replace(/\*\*/g, "")) });
    } else lines.push(line.replace(/^(\s*)[-*] +(?=\S)/, "$1• "));
  }
  // The end hasn't arrived yet.
  if (code) blocks.push({ kind: "code", text: code.lines.join("\n") });
  flush();
  return blocks;
}

function spans(text: string): Span[] {
  const found: Span[] = [];
  let from = 0;
  for (const match of text.matchAll(/`([^`\n]+)`|\*\*(?=\S)([^\n]*?\S)\*\*/g)) {
    if (match.index > from) found.push({ kind: "text", text: text.slice(from, match.index) });
    found.push(match[1] !== undefined ? { kind: "code", text: match[1] } : { kind: "bold", text: match[2]! });
    from = match.index + match[0].length;
  }
  if (from < text.length) found.push({ kind: "text", text: text.slice(from) });
  return found;
}
