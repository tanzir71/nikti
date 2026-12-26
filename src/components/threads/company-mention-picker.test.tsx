import { describe, expect, it } from 'vitest';

import { mentionFragment } from './company-mention-picker';

describe('company mentions', () => {
  it('finds an active local mention and ignores email-like text', () => {
    expect(mentionFragment('Compare @Al No')).toEqual({ at: 8, cursor: 14, query: 'Al No' });
    expect(mentionFragment('mail@example.com')).toBeNull();
  });
});
