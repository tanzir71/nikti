import { describe, expect, it } from 'vitest';

import { excerptRegions } from './pdf-excerpt';
import { evidenceOverlayStyle, isPageRegion } from './pdf-overlay';

const dimensions = {
  renderedWidth: 300,
  renderedHeight: 400,
  sourceWidth: 600,
  sourceHeight: 800,
};

describe('evidenceOverlayStyle', () => {
  it('scales absolute PDF coordinates to the rendered page', () => {
    expect(
      evidenceOverlayStyle({ x1: 60, y1: 80, x2: 180, y2: 240 }, dimensions),
    ).toEqual({
      left: '30px',
      top: '40px',
      width: '60px',
      height: '80px',
    });
  });

  it('supports normalized coordinates even when corners arrive reversed', () => {
    expect(
      evidenceOverlayStyle(
        { x1: 0.6, y1: 0.75, x2: 0.1, y2: 0.25 },
        dimensions,
      ),
    ).toEqual({
      left: '30px',
      top: '100px',
      width: '150px',
      height: '200px',
    });
  });

  it('clamps absolute coordinates to the source page', () => {
    expect(
      evidenceOverlayStyle({ x1: -20, y1: 700, x2: 700, y2: 900 }, dimensions),
    ).toEqual({
      left: '0px',
      top: '350px',
      width: '300px',
      height: '50px',
    });
  });
});

describe('PDF citation locations', () => {
  const first = { x1: 16, y1: 50, x2: 97, y2: 60 };
  const next = { x1: 100, y1: 50, x2: 130, y2: 60 };
  const second = { x1: 16, y1: 68, x2: 60, y2: 78 };

  it('leaves page-only and missing pointers unmarked', () => {
    for (const bbox of [
      { x1: 0, y1: 0, x2: 0, y2: 0 },
      { x1: 1, y1: 1, x2: 0, y2: 0 },
      { x1: 0, y1: 0, x2: 600, y2: 800 },
      { x1: -200, y1: 30, x2: -2, y2: 42 },
    ])
      expect(isPageRegion(bbox, dimensions)).toBe(false);
    expect(isPageRegion(first, dimensions)).toBe(true);
  });

  it('joins neighbouring runs without filling space between lines', () => {
    const runs = [
      { text: 'Table header' },
      { text: 'Useful life', bounds: first },
      { text: 'changed', bounds: next },
      { text: 'in July.', bounds: second },
    ];
    expect(excerptRegions(runs, '…Useful life  changed in July.…')).toEqual([
      { ...first, x2: 130 },
      second,
    ]);
    expect(first.x2).toBe(97);
    expect(excerptRegions(runs, 'Useful life…in July.')).toEqual([]);
  });

  it('can locate the original figure when the sentence is a summary', () => {
    const runs = [
      { text: 'Reported profit', bounds: first },
      { text: '98.40', bounds: next },
    ];
    expect(excerptRegions(runs, 'Profit moved to 98.40', '98.40')).toEqual([
      next,
    ]);
    expect(excerptRegions(runs, 'Reported profit 98.40')).toEqual([]);
    expect(
      excerptRegions([...runs, { text: '98.40' }], undefined, '98.40'),
    ).toEqual([]);
  });

  it.each([
    '112',
    '-12',
    '−12',
    '12.20',
    '12,000',
    '1,012',
    '12%',
    '12x',
    '12.12',
  ])('does not match a partial amount inside %s', text => {
    expect(excerptRegions([{ text, bounds: first }], undefined, '12')).toEqual(
      [],
    );
  });
});
