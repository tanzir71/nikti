import { PRODUCT_NAME } from '@/brand';
import type { FollowUp } from '@contracts/index';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { FollowUpBar } from './follow-up-bar';

const followUps: FollowUp[] = [
  {
    id: 'one',
    label: `Show what ${PRODUCT_NAME} can reach now`,
    detail: 'Open coverage.',
    category: 'explore',
    action: { kind: 'open', surface: { kind: 'coverage', entityId: null } },
    readiness: { state: 'ready', expected: null },
    cost: 'instant',
    templateId: 'floor.coverage',
  },
  {
    id: 'two',
    label: 'Compare with peers',
    detail: 'Open the peer picker.',
    category: 'compare',
    action: { kind: 'open', surface: { kind: 'peer_picker', entityId: 'entity-1' } },
    readiness: {
      state: 'unlockable',
      needs: 'pick peers',
      unlock: { kind: 'open', surface: { kind: 'peer_picker', entityId: 'entity-1' } },
    },
    cost: 'instant',
    templateId: 'answer.compare.peers',
  },
];

describe('FollowUpBar', () => {
  it('announces readiness and runs the selected action', async () => {
    const onRun = vi.fn();
    render(<FollowUpBar threadId="thread" anchorId="message" followUps={followUps} latest onRun={onRun} />);
    expect(screen.getByRole('group', { name: 'Next steps' })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Compare with peers, needs: pick peers' }));
    await waitFor(() => expect(onRun).toHaveBeenCalledWith(followUps[1]));
  });

  it('runs the latest primary with Alt+1', async () => {
    const onRun = vi.fn();
    render(<FollowUpBar threadId="thread" anchorId="message" followUps={followUps} latest onRun={onRun} />);
    fireEvent.keyDown(window, { altKey: true, key: '1' });
    await waitFor(() => expect(onRun).toHaveBeenCalledWith(followUps[0]));
  });

  it('collapses historical anchors', () => {
    render(<FollowUpBar threadId="thread" anchorId="message" followUps={followUps} latest={false} onRun={vi.fn()} />);
    expect(screen.getByText('Next steps (2)')).toBeInTheDocument();
  });
});
