import { PRODUCT_NAME } from '@/brand';
import type { FollowUp, SkillManifest, ThreadSummary } from '@contracts/index';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { Composer } from './composer';
import { createThreadDrafts } from './use-thread-draft';
import * as ipc from '@/lib/ipc';

const skill: SkillManifest = {
  id: 'coverage_report',
  title: 'Coverage Report',
  description: 'Summarize source coverage.',
  category: 'automation',
  keywords: ['coverage', 'sources'],
  outputs: ['xlsx'],
  requires: [],
  requiresInference: false,
  narrates: false,
  examplePrompt: 'Run coverage report for the current thread',
  maturity: 'stable',
  params: [],
  sharesEngineWith: null,
};

vi.mock('@/lib/ipc', () => ({
  importPortfolioWorkbook: vi.fn(),
  importThreadPdf: vi.fn(),
  getThreadContext: vi.fn(() => Promise.resolve({ state: { version: 0, subject: { entities: [], metrics: [], periods: [], countries: [], concepts: [] }, focus: null, turns: [], pins: { entities: [], metrics: [], periods: [], countries: [], concepts: [] } }, latestResolution: null })),
  setThreadContextPins: vi.fn(),
  isDesktopRuntime: () => true,
  listSkills: () => Promise.resolve([skill]),
  recordFollowUpEvent: vi.fn(() => Promise.resolve()),
  runFollowUp: vi.fn(() => Promise.resolve({ kind: 'unavailable', message: 'Not available in fixture.' })),
  routeInput: vi.fn(() => Promise.resolve({ route: 'question', frame: { intent: 'concept', entities: [], metrics: [], periods: [], countries: [], skill: null, sources: ['local'], confidence: 0.9 } })),
}));

vi.mock('@/lib/pdf', () => ({ extractPdfText: vi.fn() }));

const thread = {
  id: 'thread-1',
  title: 'Fixture',
  kind: 'review',
  pinned: false,
  scope: 'portfolio',
  period: null,
  updated_at: '2026-08-11T00:00:00Z',
} satisfies ThreadSummary;

const followUp = {
  id: 'next-1',
  label: `Show what ${PRODUCT_NAME} can reach now`,
  detail: 'Open current source coverage.',
  category: 'explore',
  action: { kind: 'open', surface: { kind: 'coverage', entityId: null } },
  readiness: { state: 'ready', expected: null },
  cost: 'instant',
  templateId: 'floor.coverage',
} satisfies FollowUp;

const askFollowUp = {
  id: 'ask-1',
  label: 'Why did profit fall?',
  detail: 'Continue with the exact company, metric, and period.',
  category: 'deepen',
  action: {
    kind: 'ask',
    text: "Why did ACME's net profit fall from FY2024 to FY2025?",
    frame: null,
  },
  readiness: { state: 'ready', expected: null },
  cost: 'local',
  templateId: 'signal.large_change',
} satisfies FollowUp;

describe('Composer slash menu', () => {
  it('opens only for a line-leading slash and inserts the executable skill command', async () => {
    render(<Composer thread={thread} onEntry={vi.fn()} responding={false} onCancel={vi.fn()} />);
    const composer = screen.getByRole('textbox', { name: 'Thread composer' });
    fireEvent.change(composer, { target: { value: 'ratio /' } });
    expect(screen.queryByRole('listbox', { name: 'Skills' })).not.toBeInTheDocument();

    fireEvent.change(composer, { target: { value: '/' } });
    await waitFor(() => expect(screen.getByRole('listbox', { name: 'Skills' })).toBeInTheDocument());
    fireEvent.click(screen.getByRole('option', { name: /coverage_report/i }));
    expect(composer).toHaveValue('/coverage_report ');
  });

  it('runs non-Ask ghost actions instead of pasting their label', async () => {
    const { rerender } = render(<Composer thread={thread} onEntry={vi.fn()} responding={false} onCancel={vi.fn()} suggestedFollowUp={followUp} />);
    const composer = screen.getByRole('textbox', { name: 'Thread composer' });
    expect(composer).toHaveAttribute('placeholder', 'Ask a follow-up, or type @ to add a company');
    fireEvent.focus(composer);
    expect(composer).toHaveAttribute('placeholder', followUp.label);

    fireEvent.keyDown(composer, { key: 'Tab' });
    expect(composer).toHaveValue('');
    await waitFor(() => expect(ipc.runFollowUp).toHaveBeenCalledWith(thread.id, followUp.id));
    expect(ipc.recordFollowUpEvent).toHaveBeenCalledWith(followUp.id, 'clicked', thread.id);

    rerender(<Composer thread={thread} onEntry={vi.fn()} responding={false} onCancel={vi.fn()} suggestedFollowUp={null} />);
    rerender(<Composer thread={thread} onEntry={vi.fn()} responding={false} onCancel={vi.fn()} suggestedFollowUp={followUp} />);
    fireEvent.change(composer, { target: { value: '' } });
    fireEvent.keyDown(composer, { key: 'Escape' });
    expect(composer).toHaveAttribute('placeholder', 'Ask a follow-up, or type @ to add a company');
    await waitFor(() => expect(ipc.recordFollowUpEvent).toHaveBeenCalledWith(followUp.id, 'dismissed', thread.id));
  });

  it('inserts an Ask action text on Tab and never inserts its display label', () => {
    render(<Composer thread={thread} onEntry={vi.fn()} responding={false} onCancel={vi.fn()} suggestedFollowUp={askFollowUp} />);
    const composer = screen.getByRole('textbox', { name: 'Thread composer' });

    fireEvent.keyDown(composer, { key: 'Tab' });

    expect(composer).toHaveValue(askFollowUp.action.text);
    expect(composer).not.toHaveValue(askFollowUp.label);
  });
});

describe('Drafts while switching threads',()=>{
  it('reserves text, the pasted table, files and research mode for the original thread',()=>{
    const drafts=createThreadDrafts();
    const make = (id:string) => <Composer key={id} drafts={drafts} thread={{...thread,id}} onEntry={vi.fn()} responding={false} onCancel={vi.fn()}/>;
    const {container,rerender} = render(make('first'));
    const field=()=>screen.getByRole('textbox',{name:'Thread composer'});
    fireEvent.change(field(),{target:{value:'Review my table'}});
    fireEvent.change(container.querySelector('input[type="file"]')!,{target:{files:[new File(['example'],'private.xlsx')]}});
    fireEvent.paste(field(),{clipboardData:{getData:(type:string)=>type==='text/plain'?'Year\tRevenue\n2024\t16.25':''}});
    fireEvent.click(screen.getByRole('switch',{name:'Deep research'}));
    rerender(make('second'));
    expect(field()).toHaveValue('');
    expect(screen.queryByText('private.xlsx')).not.toBeInTheDocument();
    expect(screen.queryByText(/Pasted table/)).not.toBeInTheDocument();
    expect(screen.getByRole('switch',{name:'Deep research'})).not.toBeChecked();
    fireEvent.change(field(),{target:{value:'Second draft'}});
    rerender(make('first'));
    expect(field()).toHaveValue('Review my table');
    expect(screen.getByText('private.xlsx')).toBeInTheDocument();
    expect(screen.getByText(/Pasted table/)).toBeInTheDocument();
    expect(screen.getByRole('switch',{name:'Deep research'})).toBeChecked();
    rerender(make('second'));
    expect(field()).toHaveValue('Second draft');
  });
});
