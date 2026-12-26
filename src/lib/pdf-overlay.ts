import type { BBox } from '@contracts/index';

export interface PdfPageDimensions {
  renderedWidth: number;
  renderedHeight: number;
  sourceWidth: number;
  sourceHeight: number;
}

function clippedBounds(bbox: BBox, dimensions: PdfPageDimensions) {
  const normalized = [bbox.x1, bbox.y1, bbox.x2, bbox.y2].every(
    value => value >= 0 && value <= 1,
  );
  const sourceWidth = normalized ? 1 : dimensions.sourceWidth;
  const sourceHeight = normalized ? 1 : dimensions.sourceHeight;
  const clamp = (value: number, maximum: number) =>
    Math.min(maximum, Math.max(0, value));
  const x1 = clamp(Math.min(bbox.x1, bbox.x2), sourceWidth);
  const x2 = clamp(Math.max(bbox.x1, bbox.x2), sourceWidth);
  const y1 = clamp(Math.min(bbox.y1, bbox.y2), sourceHeight);
  const y2 = clamp(Math.max(bbox.y1, bbox.y2), sourceHeight);
  return { x1, y1, x2, y2, sourceWidth, sourceHeight };
}

// Imports without span coordinates carry either a page-sized box or an
// empty one. Neither identifies a passage.
export function isPageRegion(bbox: BBox, dimensions: PdfPageDimensions) {
  const { x1, y1, x2, y2, sourceWidth, sourceHeight } = clippedBounds(
    bbox,
    dimensions,
  );
  return (
    x2 > x1 &&
    y2 > y1 &&
    (x2 - x1 < sourceWidth * 0.99 || y2 - y1 < sourceHeight * 0.99)
  );
}

export function evidenceOverlayStyle(
  bbox: BBox,
  dimensions: PdfPageDimensions,
) {
  const { x1, y1, x2, y2, sourceWidth, sourceHeight } = clippedBounds(
    bbox,
    dimensions,
  );
  return {
    left: `${(x1 / sourceWidth) * dimensions.renderedWidth}px`,
    top: `${(y1 / sourceHeight) * dimensions.renderedHeight}px`,
    width: `${((x2 - x1) / sourceWidth) * dimensions.renderedWidth}px`,
    height: `${((y2 - y1) / sourceHeight) * dimensions.renderedHeight}px`,
  };
}
