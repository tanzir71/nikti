import { describe, expect, it } from 'vitest';

import { looksLikeFinancialSentence, parsePastedGrid } from './paste';

function clipboard(html: string, text: string) {
  return { getData: (type: string) => type === 'text/html' ? html : text };
}

describe('pasted table detection', () => {
  it('prefers a copied HTML table and preserves exact displayed strings', () => {
    const parsed = parsePastedGrid(clipboard(
      '<table><tr><th>Metric</th><th>FY2024</th></tr><tr><td>Revenue</td><td>1,234.00</td></tr></table>',
      'Metric\tFY2024\nRevenue\t1,234.00',
    ));
    expect(parsed).toMatchObject({ source: 'html', rows: 2, columns: 2 });
    expect(parsed?.cells[1][1]).toBe('1,234.00');
  });

  it('parses quoted CSV without splitting embedded commas', () => {
    const parsed = parsePastedGrid(clipboard('', 'Metric,FY2023,FY2024\nRevenue,"1,000","1,200"'));
    expect(parsed?.cells[1]).toEqual(['Revenue', '1,000', '1,200']);
  });

  it('distinguishes a financial sentence from ordinary prose', () => {
    expect(looksLikeFinancialSentence('Revenue was SAR 1,200 in FY2024.')).toBe(true);
    expect(looksLikeFinancialSentence('Please explain this note.')).toBe(false);
  });
});
