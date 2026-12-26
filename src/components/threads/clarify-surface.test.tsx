import { fireEvent, render, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { ClarifySurface } from './clarify-surface';

it('requires a named choice even without an existing thread context', () => {
  const onUse = vi.fn();
  render(
    <ClarifySurface
      context={null}
      candidates={[
        { name: 'First Materials', id: 'first', source: 'local' },
        { name: 'Second Materials', id: 'second', source: 'gleif' },
      ]}
      onUse={onUse}
      onClose={vi.fn()}
    />,
  );
  const use = screen.getByRole('button', { name: 'Use complete question' });
  fireEvent.change(screen.getByLabelText('Metric'), {
    target: { value: 'cash flow' },
  });
  expect(use).toBeDisabled();
  fireEvent.change(screen.getByRole('combobox', { name: 'Company' }), {
    target: { value: '1' },
  });
  expect(onUse).not.toHaveBeenCalled();
  fireEvent.click(use);
  expect(onUse).toHaveBeenCalledWith('Show cash flow for Second Materials.');
});

it('can build an editable question from an empty context', () => {
  const onUse = vi.fn();
  render(
    <ClarifySurface context={null} onUse={onUse} onClose={vi.fn()} hasDraft />,
  );
  fireEvent.change(screen.getByLabelText('Company'), {
    target: { value: 'Example Materials' },
  });
  fireEvent.change(screen.getByLabelText('Period'), {
    target: { value: 'FY2025' },
  });
  fireEvent.click(screen.getByRole('button', { name: 'Replace draft' }));
  expect(onUse).toHaveBeenCalledWith(
    'Show available evidence for Example Materials for FY2025.',
  );
});
