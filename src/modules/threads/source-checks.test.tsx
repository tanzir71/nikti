import type { FetchReceipt } from '@contracts/index';
import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { SourceChecks, sourceCounts } from './source-checks';

const local: FetchReceipt = {
  source: 'local',
  status: 'cache_hit',
  rows: 1,
  message: 'Found a filing',
  asOf: null,
  licence: '',
  attribution: '',
};

describe('Thread source checks', () => {
  it('keeps missing receipts distinct from skipped and failed checks', () => {
    const receipts: FetchReceipt[] = [
      local,
      {
        ...local,
        source: 'gleif',
        status: 'failed',
        rows: 0,
        message: 'Unavailable',
      },
      {
        ...local,
        source: 'sec_edgar',
        status: 'skipped',
        rows: 0,
        message: 'Disabled',
      },
    ];
    expect(sourceCounts(receipts).attempted).toBe(2);
    render(
      <SourceChecks
        planned={['local', 'gleif', 'sec_edgar', 'imf']}
        receipts={receipts}
      />,
    );
    expect(screen.getByText('IMF')).toBeInTheDocument();
    expect(screen.getByText('SEC EDGAR')).toBeInTheDocument();
    expect(screen.getByText('1 row')).toBeInTheDocument();
    expect(screen.queryByText('0 rows')).not.toBeInTheDocument();
    expect(
      screen.getByText(
        '1 checked · 1 failed · 1 skipped · 1 without a recorded result',
      ),
    ).toBeInTheDocument();
  });

  it('does not count holes in an out-of-order live update as completed checks', () => {
    const receipts: FetchReceipt[] = [];
    receipts[2] = { ...local, status: 'fetching', rows: 0, message: 'Reading' };
    expect(sourceCounts(receipts).attempted).toBe(0);
    render(<SourceChecks receipts={receipts} live />);
    expect(screen.getByText('1 in progress')).toBeInTheDocument();
  });
});
