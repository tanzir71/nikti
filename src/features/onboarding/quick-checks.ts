import type { InferenceStatus, Readiness } from '@contracts/index';

export type QuickCheckAction = 'configure_model' | 'retry_model' | 'open_sources';

export interface QuickCheckIssue {
  key: string;
  category: 'model' | 'storage' | 'sources';
  title: string;
  detail: string;
  action: QuickCheckAction;
  actionLabel: string;
}

export function quickCheckIssue(
  readiness: Readiness | null,
  inference: InferenceStatus,
): QuickCheckIssue | null {
  if (readiness && !readiness.portfolioDatabase.healthy) {
    return {
      key: `portfolio:${readiness.portfolioDatabase.reason ?? 'unavailable'}`,
      category: 'storage',
      title: 'Local workspace needs attention',
      detail: readiness.portfolioDatabase.reason ?? 'The portfolio database is unavailable.',
      action: 'open_sources',
      actionLabel: 'View status',
    };
  }

  if (inference.state === 'unreachable') {
    const isLmStudio = inference.providerLabel?.toLowerCase().includes('lm studio') ?? false;
    return {
      key: `model:${inference.state}:${inference.providerLabel ?? ''}:${inference.model ?? ''}`,
      category: 'model',
      title: isLmStudio ? 'Start LM Studio' : `${inference.providerLabel ?? 'Local model'} is offline`,
      detail: isLmStudio
        ? `Open LM Studio, load ${inference.model ?? 'your model'}, then enable Start server in Developer.`
        : 'Start the configured provider and load the selected model, then check again.',
      action: 'retry_model',
      actionLabel: 'Check again',
    };
  }

  if (inference.state === 'incompatible') {
    const modelMissing = inference.message.includes('was not returned by /models');
    return {
      key: `model:${inference.state}:${inference.providerLabel ?? ''}:${inference.model ?? ''}`,
      category: 'model',
      title: modelMissing ? 'Load the selected model' : 'Model setup needs attention',
      detail: modelMissing ? `Load ${inference.model ?? 'the selected model'} in ${inference.providerLabel ?? 'your provider'}, then check again.` : inference.message,
      action: 'configure_model',
      actionLabel: 'Model settings',
    };
  }

  if (readiness && (!readiness.referenceDatabase.healthy || readiness.referenceHttpError)) {
    const detail = readiness.referenceHttpError
      ?? readiness.referenceDatabase.reason
      ?? 'Live public sources are unavailable; cached data remains usable.';
    return {
      key: `sources:${detail}`,
      category: 'sources',
      title: 'Public sources need attention',
      detail,
      action: 'open_sources',
      actionLabel: 'View sources',
    };
  }

  return null;
}
