import type { InferenceStatus } from '@contracts/index';
import type { LocalServer } from '@/modules/settings/data';

export type ModelCheck = Pick<
  InferenceStatus,
  | 'state'
  | 'model'
  | 'providerLabel'
  | 'plainChatAvailable'
  | 'jsonSchemaAvailable'
  | 'toolCallingAvailable'
  | 'contextLength'
>;

export function modelDetail(
  provider: string,
  model: string,
  server?: LocalServer,
  check?: ModelCheck,
) {
  const host = provider === 'LM Studio' ? '127.0.0.1:1234' : '127.0.0.1:11434';
  if (server && !server.found) return 'No server found.';
  if (server && !server.models.length) return 'Found. No model installed.';
  if (model && check?.model === model && check.providerLabel === provider) {
    if (check.state === 'ready') {
      if (check.contextLength != null && check.contextLength < 8192)
        return 'Found. Short context window.';
      if (
        check.plainChatAvailable &&
        check.jsonSchemaAvailable &&
        check.toolCallingAvailable
      )
        return 'Found at ' + host + '. Passes all three checks.';
      if (!check.toolCallingAvailable && !check.jsonSchemaAvailable)
        return 'Chat only. No tools or structured output.';
      return (
        'Found at ' +
        host +
        '. ' +
        (check.toolCallingAvailable
          ? 'Tools available.'
          : 'Structured output available.')
      );
    }
    if (check.state === 'unreachable') return 'The model is unreachable.';
    if (check.state === 'incompatible')
      return 'The model failed the compatibility check.';
  }
  if (!server) return 'Check ' + host + ' when you start.';
  if (server.models.length > 1 && !model)
    return 'Found. Choose an installed model.';
  return 'Found at ' + host + '.';
}
