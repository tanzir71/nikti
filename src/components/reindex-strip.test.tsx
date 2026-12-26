import { render } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import type { ReindexStatus } from '@contracts/index';

import { ReindexStrip } from './reindex-strip';

describe('ReindexStrip', () => {
  it.each([
    ['running', 'The prior index remains available'],
    ['complete', 'Rebuild complete'],
    ['failed', 'The prior index was retained'],
  ] satisfies Array<[ReindexStatus['state'], string]>)('renders the %s state visibly', (state, message) => {
    const { container } = render(<ReindexStrip status={{ state, message }} />);
    expect(container.querySelector('[role="status"]')).toHaveTextContent(message);
    expect(container.querySelector(`[data-reindex-state="${state}"] svg`)).toBeInTheDocument();
  });

  it('does not add chrome when no rebuild was requested', () => {
    const { container } = render(
      <ReindexStrip status={{ state: 'idle', message: 'Search index is ready' }} />,
    );
    expect(container).toBeEmptyDOMElement();
  });
});
