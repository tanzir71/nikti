import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import type { Verdict } from '@contracts/index';

import { VerdictMark } from './verdict-mark';

describe('VerdictMark', () => {
  it.each([
    ['confirmed', 'Confirmed'],
    ['contradicted', 'Contradicted'],
    ['unsupported', 'Unsupported'],
    ['not_checked', 'Not checked'],
  ] satisfies Array<[Verdict, string]>)('%s remains distinct without colour', (verdict, label) => {
    const { container } = render(<VerdictMark verdict={verdict} />);
    const mark = screen.getByLabelText(`Verdict: ${label}`);
    expect(mark).toHaveAttribute('data-verdict', verdict);
    expect(mark).toHaveTextContent(label);
    expect(container.querySelector(`[data-verdict-icon="${verdict}"]`)).toBeInTheDocument();
  });
});
