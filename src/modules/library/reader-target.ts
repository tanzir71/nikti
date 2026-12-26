import type { BBox } from '@contracts/index';

/** Keep the original location and literal together across in-app navigation. */
export interface SourceMark {
  bbox?: BBox | null;
  text?: string;
  figure?: string;
}

export interface Passage {
  documentId: string;
  page: number;
  text: string;
  bbox: BBox | null;
}

export interface DocumentTarget {
  id: string;
  page?: number;
  record?: string;
  mark?: SourceMark;
  match?: Passage;
}

export type OpenDocument = (
  id: string,
  page?: number,
  record?: string,
  mark?: SourceMark,
) => void;

export type ReaderLocation = SourceMark & {
  page: number;
  kind: 'citation' | 'match' | 'insight' | 'passage' | 'page';
  index?: number;
};

type FileSource = {
  id: string;
  page: number | null;
  bbox: BBox | null;
  figure: string | null;
  sentence: string;
};

// One thumbnail per cited page, but never collapse distinct passages on it.
// A direct page link must not inherit the first unrelated match on that page.
export function readerTargets(
  file: FileSource,
  target: DocumentTarget | undefined,
  hits: Passage[],
) {
  const entry = target?.id === file.id ? target : undefined;
  const citation: ReaderLocation | undefined =
    entry?.page && entry.mark
      ? { ...entry.mark, kind: 'citation', page: entry.page }
      : undefined;
  const insight: ReaderLocation = {
    kind: 'insight',
    page: file.page || 1,
    text: file.sentence,
    figure: file.figure ?? undefined,
    bbox: file.bbox,
  };
  const forFile = hits.filter(p => p.documentId === file.id);
  const matches: ReaderLocation[] = forFile.map((p, index) => ({
    ...p,
    index,
    kind: 'match',
  }));
  const selected = entry?.match;
  const initial: ReaderLocation =
    citation ??
    (selected?.documentId === file.id
      ? (matches[forFile.indexOf(selected)] ?? { ...selected, kind: 'match' })
      : entry?.page
        ? { kind: 'page', page: entry.page }
        : (matches[0] ?? insight));
  const pages = new Map<number, ReaderLocation>();
  for (const location of [initial, ...matches, insight]) {
    if (location.kind === 'insight' && !file.page) continue;
    if (!pages.has(location.page)) pages.set(location.page, location);
  }
  return { initial, citation, insight, matches, pages };
}
