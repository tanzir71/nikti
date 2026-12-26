import { fireEvent, render, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { CommandPalette } from './command-palette';

vi.mock('@/lib/ipc', () => ({ isDesktopRuntime: () => false }));

function palette() {
  const actions = {
    onCreate: vi.fn(),
    onNavigate: vi.fn(),
    onSettings: vi.fn(),
    onCompany: vi.fn(),
    onBrowseSkills: vi.fn(),
    onSelect: vi.fn(),
    onRunSkill: vi.fn(),
    onCommand: vi.fn(),
    onClose: vi.fn(),
  };
  render(
    <CommandPalette
      {...actions}
      companies={[
        {
          id: 'north',
          name: 'North Freight',
          symbol: 'NHFS',
          changes: 0,
          latest: null,
        },
        {
          id: 'halden',
          name: 'Halden Freight Systems',
          symbol: 'HFS',
          changes: 0,
          latest: null,
        },
      ]}
      threads={[
        {
          id: 'west',
          title: 'West quarterly report',
          scope: 'West',
          pinned: false,
          period: null,
          kind: 'review',
          updated_at: '2026-12-10',
        },
        {
          id: 'east',
          title: 'East quarterly report',
          scope: 'East',
          pinned: false,
          period: null,
          kind: 'review',
          updated_at: '2026-12-10',
        },
      ]}
    />,
  );
  return { ...actions, field: screen.getByRole('combobox') };
}

it('keeps focus in Find while moving between local matches', () => {
  const { field, onSelect, onCreate } = palette();
  fireEvent.change(field, { target: { value: 'quarterly' } });
  expect(screen.getByRole('option', { selected: true })).toHaveTextContent(
    'West quarterly report',
  );
  fireEvent.keyDown(field, { key: 'ArrowDown' });
  expect(screen.getByRole('option', { selected: true })).toHaveTextContent(
    'East quarterly report',
  );
  expect(field).toHaveFocus();
  fireEvent.keyDown(field, { key: 'Enter' });
  expect(onSelect).toHaveBeenCalledWith('east');
  expect(onCreate).not.toHaveBeenCalled();
});

it('prepares the matching command only on explicit confirmation', () => {
  const { field, onCommand, onCreate, onClose } = palette();
  fireEvent.change(field, { target: { value: 'no such result' } });
  fireEvent.keyDown(field, { key: 'Enter' });
  expect(onCreate).not.toHaveBeenCalled();
  fireEvent.change(field, { target: { value: ' check ' } });
  expect(screen.getByRole('option', { selected: true })).toHaveTextContent(
    'CHECK',
  );
  fireEvent.keyDown(field, { key: 'Enter', isComposing: true });
  expect(onCommand).not.toHaveBeenCalled();
  fireEvent.keyDown(field, { key: 'Enter' });
  expect(onClose).toHaveBeenCalledOnce();
  expect(onCommand).toHaveBeenCalledWith('CHECK');
});

it('opens the exact ticker from the current Watchlist on Enter', () => {
  const { field, onCompany, onCommand, onClose } = palette();
  fireEvent.change(field, { target: { value: ' hfs ' } });
  expect(screen.getByRole('option', { selected: true })).toHaveTextContent(
    'Halden Freight Systems',
  );
  expect(onCompany).not.toHaveBeenCalled();
  fireEvent.keyDown(field, { key: 'Enter' });
  expect(onCompany).toHaveBeenCalledWith('halden');
  expect(onCommand).not.toHaveBeenCalled();
  expect(onClose).toHaveBeenCalledOnce();
});

it('distinguishes the Reports page from the REPORT command', () => {
  const { field, onNavigate, onCommand } = palette();
  fireEvent.change(field, { target: { value: 'report' } });
  expect(screen.getByRole('option', { selected: true })).toHaveTextContent(
    'REPORT',
  );
  fireEvent.change(field, { target: { value: 'Reports' } });
  fireEvent.keyDown(field, { key: 'Enter' });
  expect(onNavigate).toHaveBeenCalledWith('Reports');
  expect(onCommand).not.toHaveBeenCalled();
});

it('opens the specified Settings tab without running a similarly named command', () => {
  const { field, onNavigate, onCommand, onSettings } = palette();
  fireEvent.change(field, { target: { value: 'Settings sources' } });
  fireEvent.keyDown(field, { key: 'Enter' });
  expect(onSettings).toHaveBeenCalledWith('Sources');
  expect(onNavigate).not.toHaveBeenCalled();
  expect(onCommand).not.toHaveBeenCalled();
});
