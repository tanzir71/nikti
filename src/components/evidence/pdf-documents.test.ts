import { expect, it, vi } from 'vitest';
import { acquirePdf } from './pdf-documents';

it('shares concurrent thumbnails and releases the document only after the last user', () => {
  const documents = new Map();
  const close = vi.fn();
  const load = vi.fn(() => ({ pdf: new Promise<never>(() => {}), close }));
  const first = acquirePdf(documents, 'filing', load);
  const next = acquirePdf(documents, 'filing', load);
  expect(next.pdf).toBe(first.pdf);
  expect(load).toHaveBeenCalledOnce();
  first.release();
  first.release();
  expect(close).not.toHaveBeenCalled();
  next.release();
  expect(close).toHaveBeenCalledOnce();
  expect(documents.size).toBe(0);
});

it('scopes documents to a single panel even with the same local file identifier', () => {
  const load = () => ({ pdf: new Promise<never>(() => {}), close: vi.fn() });
  const first = acquirePdf(new Map(), 'filing', load);
  const other = acquirePdf(new Map(), 'filing', load);
  expect(first.pdf).not.toBe(other.pdf);
  first.release();
  other.release();
});
