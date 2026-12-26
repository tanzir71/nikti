import { describe, expect, it } from 'vitest';

import { terminalSymbol, toCommandPreview } from './commands';

describe('toCommandPreview', () => {
  it('preserves stored references and pipeline identifiers', () => {
    expect(toCommandPreview('TRACE claim:AbcDef', 'Portfolio').command).toBe('TRACE claim:AbcDef');
    expect(toCommandPreview('ACME FA | derive value percent_change as change', 'Portfolio').command).toBe('ACME FA | derive value percent_change as change');
  });
  it('passes the safe terminal language through unchanged', () => {
    expect(toCommandPreview('NORTHERN CYCLE', 'Northern Portfolio')).toEqual({
      command: 'NORTHERN CYCLE',
      translated: false,
      mode: 'command',
    });
  });

  it('shows the command generated from prose before execution', () => {
    expect(
      toCommandPreview(
        'which companies depend on one customer?',
        'Northern Portfolio',
      ),
    ).toEqual({
      command: 'NORTHERN_PORTFOLIO CONC',
      translated: true,
      mode: 'command',
    });
  });

  it('does not expose a sql or eval language', () => {
    expect(toCommandPreview('sql select * from facts', 'Portfolio').translated).toBe(
      true,
    );
    expect(toCommandPreview('eval(1 + 1)', 'Portfolio').translated).toBe(true);
  });

  it('creates a closed unicode-safe scope symbol', () => {
    expect(terminalSymbol('محفظة الشمال')).toBe('محفظة_الشمال');
  });

  it('keeps prose as a reviewed view request inside a view thread', () => {
    expect(toCommandPreview('show the financial facts', 'Northern Portfolio', 'view')).toEqual({
      command: 'show the financial facts',
      translated: true,
      mode: 'view',
    });
  });
});
