import type { Calculation, Covenant, Series } from './covenant';
import {
  Bell,
  Calculator,
  CalendarClock,
  FileSearch,
  GitCompare,
  ListChecks,
  MessageCircleQuestion,
  NotebookPen,
  PhoneCall,
  Download,
} from 'lucide-react';

export const example =
  'Whenever a watchlist company files, pull every claim with a number from the filing and the latest call, check each one, and update my memo. If the files leave something open, plan a call to investor relations and ask me first.';
export const icons = {
  when: CalendarClock,
  read: FileSearch,
  compare: GitCompare,
  calculate: Calculator,
  test: ListChecks,
  call: PhoneCall,
  draft: NotebookPen,
  tell: Bell,
  ask: MessageCircleQuestion,
  fetch: Download,
};
export type Verb = keyof typeof icons;
export type Step = {
  verb: Verb;
  sentence: string;
  permission: string;
  params: {
    edited: boolean;
    assumed: boolean;
    each: boolean;
    ifMissing: boolean;
  };
};
export type Draft = {
  title: string;
  text: string;
  steps: Step[];
  questions: string[];
  forms: string[];
  output: string;
  trigger: 'manual' | 'interval' | 'once' | 'folder' | 'filing' | 'figure';
  hour: number;
  at: number | null;
  interval: number;
  playbook: string | null;
  sanctions?: boolean;
  refreshLists?: boolean;
  sweep?: boolean;
  covenant?: Covenant | null;
  input?: string | null;
  entityId: string | null;
};
export type Saved = {
  id: string;
  version: number;
  enabled: boolean;
  nextAt: number | null;
  missedAt: number | null;
  draft: Draft;
};
export type Listing = {
  items: Saved[];
  periods: string[];
  runs: {
    id: string;
    workflow: string;
    version: number;
    status: string;
    at: number;
  }[];
  templates: string[];
  companies: { id: string; name: string }[];
  concepts: { id: string; labelEn: string }[];
  publicPeriods: string[];
  sweeps: { id: string; scope: string; at: number }[];
  covenantSeries: { series: Series; label: string }[];
};
export type Result = {
  id?: string;
  call?: string;
  pilot?: string;
  title: string;
  version?: number;
  period: string | null;
  status: string;
  memo: string | null;
  questions: string[];
  steps: { verb: Verb; status: string; result: string }[];
  answers: {
    company: string;
    question: string;
    verdict: string;
    period: string;
    source: { source: string; page: number };
    filing: { source: string; page: number } | null;
    gap: string | null;
  }[];
  companies?: { id: string; name: string; claims: number; uncertain: number }[];
  covenant?: Covenant;
  checks?: Calculation[];
  sweep?: {
    id?: string;
    thread?: string;
    requests: number;
    imports: number;
    checks: number;
    findings: {
      fingerprint: string;
      detector: string;
      company: string;
      headline: string;
      severity: string;
      rule: string;
      citations: { document: string; record: string; page: number }[];
    }[];
  };
  listChecks?: Record<
    string,
    {
      status: 'cached' | 'disabled' | 'failed' | 'offline' | 'refreshed';
      requests: number;
      shared: boolean;
      problem: string | null;
    }
  >;
  screening?: {
    stale?: string[];
    companies: number;
    lists: Record<string, number>;
    hits: {
      source: string;
      entityId: string;
      recordId: string;
      decision: boolean | null;
      company: { name: string };
      entry: { name: string };
    }[];
  };
  publicRows?: {
    label: string;
    period?: string;
    value: string;
    exact?: string;
    unit?: string;
    source: string;
    stale?: boolean;
  }[];
  differences: {
    company: string;
    metric: string;
    delta: string | null;
    page: number;
    previousPage: number;
    unit: string | null;
    period: string;
    prior: string;
  }[];
  gaps: {
    detector?: string;
    company: string;
    question: string;
    nearest: { period: string; page: number }[];
  }[];
};
export const labels = {
  manual: 'By hand',
  interval: 'At an interval',
  once: 'On a date',
  folder: 'When a watched file arrives',
  filing: 'When a company files',
  figure: 'When a tracked figure changes',
};
export const permissions: Record<Verb, string> = {
  when: 'Trigger',
  test: 'Stops when unsure',
  ask: 'Waits for you',
  call: 'Asks you each time',
  fetch: 'Asks you each time',
  tell: 'Runs alone',
  draft: 'Runs alone',
  compare: 'Runs alone',
  calculate: 'Runs alone',
  read: 'Runs alone',
};
export function startWorkflow(text: string, entityId?: string | null) {
  window.dispatchEvent(
    new CustomEvent('workflow-open', { detail: { text, entityId } }),
  );
}
export function reviewWorkflow(runId: string) {
  window.dispatchEvent(new CustomEvent('workflow-open', { detail: { runId } }));
}
export type Seed = {
  workflowId?: string;
  text?: string;
  entityId?: string | null;
  runId?: string;
};
export function preserve(next: Draft, previous?: Draft) {
  if (!previous) return next;
  const steps = next.steps.slice();
  previous.steps.forEach((item, i) => {
    if (!item.params.edited) return;
    const index = steps.findIndex(
      s => !s.params.edited && s.verb === item.verb,
    );
    if (index < 0) steps.splice(Math.min(i, steps.length), 0, item);
    else steps[index] = item;
  });
  const { trigger, hour, at, interval, forms } = previous;
  return {
    ...next,
    steps,
    refreshLists: !!(
      next.sanctions &&
      previous.sanctions &&
      previous.refreshLists
    ),
    questions: previous.questions,
    covenant:
      next.covenant && previous.covenant ? previous.covenant : next.covenant,
    entityId: next.playbook ? null : previous.entityId,
    input: next.playbook === previous.playbook ? previous.input : null,
    ...(previous.steps[0]?.params.edited
      ? { trigger, hour, at, interval, forms }
      : {}),
    ...(previous.steps.some(s => s.verb === 'draft' && s.params.edited)
      ? { output: previous.output }
      : {}),
  };
}
