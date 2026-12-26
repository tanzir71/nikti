import type { Finding } from '@contracts/index';

export function lifecycleLabel(lifecycle: Finding['lifecycle']) {
  return lifecycle.replaceAll('_', ' ');
}
