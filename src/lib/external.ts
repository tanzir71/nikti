import { desktop } from './ipc';
import { errorMessage } from './error-message';
import { appEvent } from '@/brand';

export async function openUrl(address: string) {
  try {
    await desktop<void>('open_external_link', { address });
  } catch (error) {
    window.dispatchEvent(
      new CustomEvent(appEvent('link-error'), {
        detail: errorMessage(error),
      }),
    );
  }
}
