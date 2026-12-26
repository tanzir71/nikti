import type { Meta, StoryObj } from '@storybook/react-vite';
import { useState, type CSSProperties } from 'react';
import { Plus, Search } from 'lucide-react';
import * as UI from './index';

export default { title: 'Nikti/Controls' } satisfies Meta;
type Story = StoryObj;
const tones = [
  'supported',
  'disputed',
  'contradicted',
  'unverified',
  'live',
  'accent',
] as const;

const dark = (story: Story): Story => ({
  ...story,
  globals: { theme: 'dark' },
});

export const BrandMark: Story = { render: () => <UI.BrandMark /> };
export const BrandWordmark: Story = { render: () => <UI.BrandWordmark /> };

const row: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: 'var(--space-32)',
};

// Foundations, node 4:2. Keep the three rows at their design width.
export const ComponentsBase: Story = {
  parameters: { appFrame: true },
  render: function Foundations() {
    const [segment, choose] = useState(0);
    const [toggles, setToggles] = useState([true, false]);
    const [checks, setChecks] = useState([true, false]);
    return (
      <div style={{ minHeight: '100%', background: 'var(--bg-canvas)' }}>
        <div
          style={{
            display: 'grid',
            gap: 'var(--space-32)',
            width: 1100,
            padding: 'var(--space-32)',
            background: 'var(--bg-surface)',
            borderRadius: 'var(--radius-lg)',
          }}
        >
          <div style={row}>
            <UI.BrandMark />
            <UI.BrandWordmark />
            {(
              ['primary', 'secondary', 'ghost', 'danger', 'accent'] as const
            ).map(variant => (
              <UI.Button key={variant} variant={variant}>
                Button
              </UI.Button>
            ))}
            {tones.slice(0, 4).map(tone => (
              <UI.VerdictChip key={tone} tone={tone} />
            ))}
          </div>
          <div style={row}>
            <UI.VerdictChip tone="live" />
            <UI.VerdictChip tone="accent">Running</UI.VerdictChip>
            <UI.Tag>Tag</UI.Tag>
            <UI.Tag outline>Tag</UI.Tag>
            <UI.CitationChip id="1" />
            <UI.Kbd>K</UI.Kbd>
            {[0, 1].map(i => (
              <UI.Segment
                key={i}
                selected={i === segment}
                onClick={() => choose(i)}
              >
                Segment
              </UI.Segment>
            ))}
            <div style={{ width: 280 }}>
              <UI.SearchInput />
            </div>
            {toggles.map((value, i) => (
              <UI.Toggle
                key={i}
                label={'Toggle ' + (i + 1)}
                hideLabel
                checked={value}
                onChange={checked =>
                  setToggles(previous =>
                    previous.map((v, index) => (index === i ? checked : v)),
                  )
                }
              />
            ))}
          </div>
          <div style={row}>
            {checks.map((value, i) => (
              <UI.Checkbox
                key={i}
                label={'Checkbox ' + (i + 1)}
                hideLabel
                checked={value}
                onChange={checked =>
                  setChecks(previous =>
                    previous.map((v, index) => (index === i ? checked : v)),
                  )
                }
              />
            ))}
          </div>
        </div>
      </div>
    );
  },
};

export const Button: Story = {
  render: () => (
    <>
      {(['primary', 'secondary', 'ghost', 'danger', 'accent'] as const).map(
        variant => (
          <UI.Button key={variant} variant={variant}>
            <Plus />
            New thread
          </UI.Button>
        ),
      )}
    </>
  ),
};
export const IconButton: Story = {
  render: () => (
    <UI.IconButton label="Search">
      <Search />
    </UI.IconButton>
  ),
};
export const Chip: Story = { render: () => <UI.Chip>On this device</UI.Chip> };
export const CitationChip: Story = { render: () => <UI.CitationChip id="2" /> };
export const VerdictChip: Story = {
  render: () => (
    <>
      {tones.map(tone => (
        <UI.VerdictChip key={tone} tone={tone} />
      ))}
    </>
  ),
};
export const Tag: Story = {
  render: () => (
    <>
      <UI.Tag>Attached</UI.Tag> <UI.Tag outline>Filed figure</UI.Tag>
    </>
  ),
};
export const Kbd: Story = { render: () => <UI.Kbd>Ctrl K</UI.Kbd> };
export const Toggle: Story = {
  render: function Research() {
    const [active, setActive] = useState(false);
    return (
      <UI.Toggle checked={active} label="Deep research" onChange={setActive} />
    );
  },
};
export const Checkbox: Story = {
  render: function Check() {
    const [active, setActive] = useState(true);
    return (
      <UI.Checkbox
        checked={active}
        label="Stay fully offline"
        onChange={setActive}
      />
    );
  },
};
export const SearchInput: Story = {
  render: () => <UI.SearchInput placeholder="Find anything" />,
};
export const Panel: Story = {
  render: () => (
    <UI.Panel>
      <UI.Panel.Header>Watchlist</UI.Panel.Header>
      <UI.Panel.Body>Follow a company to see updates.</UI.Panel.Body>
      <UI.Panel.Footer>
        <UI.Button>
          <Plus />
          Add company
        </UI.Button>
      </UI.Panel.Footer>
    </UI.Panel>
  ),
};
export const SegmentedControl: Story = {
  render: function Filter() {
    const [value, select] = useState('All');
    return (
      <UI.SegmentedControl
        label="Activity"
        value={value}
        onChange={select}
        options={['All', 'Findings', 'Runs', 'Calls'].map(label => ({
          label,
          value: label,
        }))}
      />
    );
  },
};
export const Dialog: Story = {
  render: function Example() {
    const [open, setOpen] = useState(true);
    return open ? (
      <UI.Dialog title="Cited records" onClose={() => setOpen(false)}>
        <UI.Panel.Body>All records are stored locally.</UI.Panel.Body>
      </UI.Dialog>
    ) : (
      <UI.Button onClick={() => setOpen(true)}>View records</UI.Button>
    );
  },
};
export const EmptyState: Story = {
  render: () => (
    <UI.EmptyState
      title="No files yet"
      detail="Attach a PDF to a thread to get started."
    />
  ),
};
export const ChartFrame: Story = {
  render: () => (
    <UI.ChartFrame title="Gross margin" detail="Quarterly">
      <UI.EmptyState
        title="No observations"
        detail="Import a filing to see the chart."
      />
    </UI.ChartFrame>
  ),
};
export const DataTable: Story = {
  render: () => (
    <UI.DataTable
      columns={['Document', 'Status']}
      rows={[{ Document: 'Quarterly report', Status: <UI.Tag>Cited</UI.Tag> }]}
    />
  ),
};
export const Stepper: Story = {
  render: () => (
    <UI.Stepper
      items={[
        { id: 'prepare', label: 'Preflight', status: 'completed' },
        { id: 'review', label: 'Review', status: 'running' },
        { id: 'export', label: 'Export', status: 'idle' },
      ]}
    />
  ),
};

export const BrandMarkDark: Story = dark(BrandMark);
export const BrandWordmarkDark: Story = dark(BrandWordmark);
export const ComponentsBaseDark: Story = dark(ComponentsBase);
export const ButtonDark: Story = dark(Button);
export const IconButtonDark: Story = dark(IconButton);
export const ChipDark: Story = dark(Chip);
export const CitationChipDark: Story = dark(CitationChip);
export const VerdictChipDark: Story = dark(VerdictChip);
export const TagDark: Story = dark(Tag);
export const KbdDark: Story = dark(Kbd);
export const ToggleDark: Story = dark(Toggle);
export const CheckboxDark: Story = dark(Checkbox);
export const SearchInputDark: Story = dark(SearchInput);
export const PanelDark: Story = dark(Panel);
export const SegmentedControlDark: Story = dark(SegmentedControl);
export const DialogDark: Story = dark(Dialog);
export const EmptyStateDark: Story = dark(EmptyState);
export const ChartFrameDark: Story = dark(ChartFrame);
export const DataTableDark: Story = dark(DataTable);
export const StepperDark: Story = dark(Stepper);
