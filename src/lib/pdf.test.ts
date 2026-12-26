import { describe, expect, it } from 'vitest';

import { evidenceOverlayStyle } from './pdf-overlay';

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
      evidenceOverlayStyle({ x1: 0.6, y1: 0.75, x2: 0.1, y2: 0.25 }, dimensions),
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
