import { useState } from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import {
  companyMentionPattern,
  mentionFragment,
  useCompanyMentions,
} from './company-mention-picker';

vi.mock('@/lib/ipc', () => ({
  isDesktopRuntime: () => true,
  listResearchCompanies: async () => ({
    companies: [
      { id: 'a', name: 'Example Glass', cached: true },
      { id: 'b', name: 'Example Steel', cached: false },
    ],
  }),
}));

function Composer({ send }: { send: () => void }) {
  const [text, setText] = useState('');
  const mentions = useCompanyMentions(text, (company, fragment) => {
    setText(
      text.slice(0, fragment.at) +
        '@' +
        company.name +
        ' ' +
        text.slice(fragment.cursor),
    );
  });
  return (
    <>
      <textarea
        {...mentions.field}
        value={text}
        onChange={event => {
          mentions.track(event);
          setText(event.currentTarget.value);
        }}
        onKeyDown={event => {
          if (!mentions.keyDown(event) && event.key === 'Enter') send();
        }}
      />
      {mentions.picker}
    </>
  );
}

describe('company mentions', () => {
  it('finds an active local mention and ignores email-like text', () => {
    expect(mentionFragment('Compare @Al No')).toEqual({
      at: 8,
      cursor: 14,
      query: 'Al No',
    });
    expect(mentionFragment('mail@example.com')).toBeNull();
  });
  it('selects the active company before sending, even if Enter arrives during search', async () => {
    const send = vi.fn();
    render(<Composer send={send} />);
    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: 'Compare @Ex' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    await screen.findByRole('option', { name: /Example Steel/ });
    fireEvent.keyDown(input, { key: 'ArrowDown' });
    const chosen = screen.getByRole('option', { selected: true });
    expect(chosen).toHaveTextContent('Example Steel');
    expect(input).toHaveAttribute('aria-activedescendant', chosen.id);
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(input).toHaveValue('Compare @Example Steel ');
    fireEvent.change(input, {
      target: { value: 'Compare @Example Steel revenue' },
    });
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument();
    expect(send).not.toHaveBeenCalled();
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(send).toHaveBeenCalledOnce();
  });
  it('closes the menu on Escape without deleting the question', () => {
    render(<Composer send={vi.fn()} />);
    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: 'Compare @Ex' } });
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument();
    expect(input).toHaveValue('Compare @Ex');
  });
  it('removes literal mentions without consuming similar names or email text', () => {
    const question =
      'Compare @A+B (Glass) and @A+B (Steel) for user@A+B (Glass)';
    expect(question.replace(companyMentionPattern('A+B (Glass)'), '')).toBe(
      'Compare and @A+B (Steel) for user@A+B (Glass)',
    );
  });
});
