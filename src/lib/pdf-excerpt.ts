import type { BBox } from '@contracts/index';

export type TextRun = {
  text: string;
  // Keep the text of rotated/unsupported runs in the ambiguity check.
  bounds?: BBox;
};

function normalized(text: string) {
  return text.trim().replace(/\s+/gu, ' ');
}

function matchOnce(text: string, needle: string) {
  if (!needle) return;
  const start = text.indexOf(needle);
  if (start < 0 || start !== text.lastIndexOf(needle)) return;
  const end = start + needle.length;
  // Never present part of a longer number as the source of a figure.
  if (
    /^\p{Nd}/u.test(needle) &&
    /(?:[\p{L}\p{Nd}+\-−]|\p{Nd}[.,٫٬])$/u.test(text.slice(0, start))
  )
    return;
  if (
    /\p{Nd}$/u.test(needle) &&
    /^(?:[\p{L}\p{Nd}%٪]|[.,٫٬]\p{Nd})/u.test(text.slice(end))
  )
    return;
  return { start, end };
}

// Match literal PDF text, then keep each line's original glyph-run bounds.
// A union over the whole excerpt would also paint columns in between.
export function excerptRegions(
  runs: TextRun[],
  excerpt?: string,
  figure?: string,
): BBox[] {
  let text = '';
  const offsets = [];
  for (const run of runs) {
    const piece = normalized(run.text);
    if (!piece) continue;
    if (text) text += ' ';
    offsets.push({ start: text.length, end: text.length + piece.length, run });
    text += piece;
  }
  const quote = normalized(excerpt ?? '').replace(/^…\s*|\s*…$/gu, '');
  const literal = normalized(figure ?? '');
  // A whole page of indexed text adds no information as a highlight.
  const match = (value: string) =>
    value === text && offsets.length > 1 ? undefined : matchOnce(text, value);
  const matched = match(quote) ?? match(literal);
  if (!matched) return [];
  const boxes: BBox[] = [];
  for (const { start, end, run } of offsets) {
    if (end <= matched.start || start >= matched.end) continue;
    const box = run.bounds;
    if (!box) return [];
    const previous = boxes.at(-1);
    const height = box.y2 - box.y1;
    if (
      previous &&
      Math.abs(box.y1 - previous.y1) <= height * 0.2 &&
      Math.abs(box.y2 - previous.y2) <= height * 0.2 &&
      box.x1 <= previous.x2 + height * 0.6 &&
      box.x2 >= previous.x1 - height * 0.6
    ) {
      previous.x1 = Math.min(previous.x1, box.x1);
      previous.x2 = Math.max(previous.x2, box.x2);
      previous.y1 = Math.min(previous.y1, box.y1);
      previous.y2 = Math.max(previous.y2, box.y2);
    } else {
      boxes.push({ ...box });
    }
  }
  return boxes;
}
