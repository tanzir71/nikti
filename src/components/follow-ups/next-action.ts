import { appEvent } from '@/brand';
import type { NextAction } from '@contracts/index';

// Gap cards and next-step pills refer to the same stored action. Reopening
// an old result must never act on an old permission or choose a candidate.
export function dispatchNext(
  action: NextAction,
  label = '',
  threadId?: string,
) {
  const emit = (name: string, detail: unknown) =>
    window.dispatchEvent(new CustomEvent(appEvent(name), { detail }));
  switch (action.action) {
    case 'attach_filing':
    case 'import_workbook':
      window.dispatchEvent(new Event(appEvent('open-attachment')));
      break;
    case 'enable_source':
      emit('review-source', { id: action.connectorId, threadId });
      break;
    case 'run_skill':
      emit('prefill-composer', '/' + action.skillId + ' ');
      break;
    case 'rephrase':
      emit('open-clarify', { suggestion: action.suggestion, threadId });
      break;
    case 'confirm_entity':
      emit('open-clarify', { candidates: action.candidates, threadId });
      break;
    case 'ask_as_general': {
      const concept = label
        .replace(/^Ask (?:as |about )?/iu, '')
        .replace(/ general(?:ly)?$/iu, '')
        .trim();
      emit(
        'prefill-composer',
        concept && concept !== 'a general question'
          ? 'Explain ' + concept + ' in general terms.'
          : 'Explain the current thread subject in general terms.',
      );
      break;
    }
  }
}
