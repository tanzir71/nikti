import { beforeEach, describe, expect, it } from 'vitest';

import { SETUP_VERSION, useUiStore } from './ui-store';

describe('evidence selection store', () => {
  beforeEach(() => {
    useUiStore.setState({
      evidenceSelection: null,
      evidenceOpen: false,
      selectedThreadId: 'thread-a',
      workbenchSegment: 'evidence',
      threadWorkbench: {},
    });
  });

  it('keeps background model checks off until enabled', () => {
    expect(useUiStore.getInitialState().quickChecksEnabled).toBe(false);
  });

  it('persists onboarding completion and the quick-check preference', () => {
    useUiStore.setState({ onboardingVersion: 0, quickChecksEnabled: true });

    useUiStore.getState().completeOnboarding();
    useUiStore.getState().setQuickChecksEnabled(false);

    expect(useUiStore.getState().onboardingVersion).toBe(SETUP_VERSION);
    expect(useUiStore.getState().quickChecksEnabled).toBe(false);
  });

  it('uses one selection value for the finding, evidence row, and source highlight', () => {
    useUiStore.getState().setEvidenceSelection({
      kind: 'finding',
      fingerprint: 'finding:cycle',
      rowId: 'edge:alpha-beta',
    });
    expect(useUiStore.getState().evidenceSelection).toEqual({
      kind: 'finding',
      fingerprint: 'finding:cycle',
      rowId: 'edge:alpha-beta',
    });
    expect(useUiStore.getState().evidenceOpen).toBe(true);
    expect(useUiStore.getState().workbenchSegment).toBe('evidence');

    useUiStore.getState().setEvidenceSelection(null);
    expect(useUiStore.getState().evidenceSelection).toBeNull();
    expect(useUiStore.getState().evidenceOpen).toBe(true);
  });

  it('restores the open state and active segment independently for each thread', () => {
    const store = useUiStore.getState();
    store.setEvidenceOpen(true);
    store.setWorkbenchSegment('coverage');
    store.setSelectedThreadId('thread-b');

    expect(useUiStore.getState().evidenceOpen).toBe(false);
    expect(useUiStore.getState().workbenchSegment).toBe('evidence');

    useUiStore.getState().setWorkbenchSegment('outputs');
    useUiStore.getState().setSelectedThreadId('thread-a');
    expect(useUiStore.getState().evidenceOpen).toBe(true);
    expect(useUiStore.getState().workbenchSegment).toBe('coverage');

    useUiStore.getState().setSelectedThreadId('thread-b');
    expect(useUiStore.getState().evidenceOpen).toBe(false);
    expect(useUiStore.getState().workbenchSegment).toBe('outputs');
  });
});
