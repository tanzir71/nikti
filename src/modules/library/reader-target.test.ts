import { describe, expect, it } from 'vitest';
import { readerTargets } from './reader-target';

const file = {
  id: 'filing',
  page: 5,
  figure: '30.2%',
  sentence: 'Gross margin was 30.2%.',
  bbox: { x1: 10, y1: 40, x2: 100, y2: 60 },
};
const matches = [
  { documentId: file.id, page: 5, text: 'Freight', bbox: null },
  { documentId: file.id, page: 5, text: 'Returns', bbox: null },
  { documentId: file.id, page: 7, text: 'Notes', bbox: null },
];

describe('Reader navigation', () => {
  it('retains a thread citation over a file insight and other hits on the page', () => {
    const mark = {
      text: 'Change in useful life',
      bbox: { x1: 0.2, y1: 0.5, x2: 0.7, y2: 0.6 },
    };
    const result = readerTargets(file, { id: file.id, page: 5, mark }, matches);
    expect(result.initial).toEqual({ kind: 'citation', page: 5, ...mark });
    expect(result.pages.get(5)).toBe(result.citation);
    expect(result.insight.figure).toBe('30.2%');
    expect([...result.pages.keys()]).toEqual([5, 7]);
  });

  it('keeps the requested search hit distinct from other hits on its page', () => {
    const result = readerTargets(
      file,
      { id: file.id, match: matches[1] },
      matches,
    );
    expect(result.initial.text).toBe('Returns');
    expect(result.pages.get(5)).toBe(result.matches[1]);
    expect(result.matches[0].text).toBe('Freight');
  });

  it('never substitutes another excerpt when the link specifies only a page', () => {
    const result = readerTargets(file, { id: file.id, page: 5 }, matches);
    expect(result.initial).toEqual({ kind: 'page', page: 5 });
    expect(result.pages.get(5)).toBe(result.initial);
  });

  it('keeps the cited page even if it is absent from the search index', () => {
    const result = readerTargets(
      file,
      { id: file.id, page: 15, mark: { figure: '0006.20' } },
      [],
    );
    expect(result.initial.figure).toBe('0006.20');
    expect([...result.pages.keys()]).toEqual([15, 5]);
  });
});
