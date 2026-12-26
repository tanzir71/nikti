import { Command } from 'lucide-react';
import type { ThreadKind, ThreadSummary } from '@contracts/index';

export function kindLabel(kind: ThreadKind) {
  return {
    surveillance: 'Surveillance thread',
    terminal: 'Command thread',
    view: 'Exploratory view',
    review: 'Document review',
  }[kind];
}

export function relativeTime(value: string) {
  const elapsed = Date.now() - new Date(value).getTime();
  if (elapsed < 60_000) return 'now';
  if (elapsed < 3_600_000) return `${Math.floor(elapsed / 60_000)}m`;
  if (elapsed < 86_400_000) return `${Math.floor(elapsed / 3_600_000)}h`;
  return `${Math.floor(elapsed / 86_400_000)}d`;
}

export function compactHealth(value: string) {
  if (value.startsWith('ready')) return 'Local index ready';
  if (value.startsWith('Browser')) return 'Browser preview';
  return 'Checking services';
}

export function sortThreads(a: ThreadSummary, b: ThreadSummary) {
  if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
  return b.updated_at.localeCompare(a.updated_at) || a.id.localeCompare(b.id);
}
