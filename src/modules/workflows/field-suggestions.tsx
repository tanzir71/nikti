import { useRef, useState } from 'react';
import { desktop } from '@/lib/ipc';
import { Button, Checkbox, Dialog, Tag } from '@/ui';
import type { Draft } from './model';

const labels = {
  company: 'Company',
  lookup: 'Lookup',
  question: 'Call question',
};
type Slot = keyof typeof labels;
type Suggestion = { slot: Slot; value: string; label: string };

export function FieldSuggestions({
  draft,
  save,
  disabled,
}: {
  draft: Draft;
  save: (fields: Partial<Draft>) => void;
  disabled: boolean;
}) {
  const [open, show] = useState(false);
  const [items, setItems] = useState<Suggestion[]>();
  const [selected, choose] = useState<Slot[]>([]);
  const [error, fail] = useState('');
  const request = useRef(0);
  const original = useRef(draft);
  const close = () => {
    request.current += 1;
    show(false);
  };
  async function suggest() {
    const id = ++request.current;
    original.current = draft;
    setItems(undefined);
    choose([]);
    fail('');
    show(true);
    try {
      const rows = await desktop<Suggestion[]>('workflow_suggestions', {
        draft,
      });
      if (request.current === id) setItems(rows);
    } catch (e) {
      if (request.current === id) fail(String(e));
    }
  }
  function apply() {
    if (draft !== original.current) return;
    const fields: Partial<Draft> = {};
    for (const item of items ?? []) {
      if (!selected.includes(item.slot)) continue;
      if (item.slot === 'company' && !draft.entityId)
        fields.entityId = item.value;
      if (item.slot === 'lookup' && !draft.input?.trim())
        fields.input = item.value;
      if (item.slot === 'question')
        fields.questions = [...draft.questions, item.value];
    }
    save(fields);
    close();
  }
  return (
    <>
      <Button variant="ghost" disabled={disabled} onClick={suggest}>
        Suggest fields with local model
      </Button>
      {open && (
        <Dialog title="Review suggested fields" onClose={close}>
          <div className="workflow-fields">
            {error ? (
              <p role="alert">{error}</p>
            ) : draft !== original.current ? (
              <p>The draft changed. Close and request new suggestions.</p>
            ) : !items ? (
              <p role="status">Reading the description on this device…</p>
            ) : !items.length ? (
              <p>No new fields matched your description.</p>
            ) : (
              <>
                <p>
                  Select the details to use in this draft. You can change them
                  before turning it on.
                </p>
                {items.map(item => (
                  <section key={item.slot}>
                    <Tag outline>Assumed</Tag>
                    <Checkbox
                      label={labels[item.slot] + ' · ' + item.label}
                      checked={selected.includes(item.slot)}
                      onChange={checked =>
                        choose(prev =>
                          checked
                            ? [...prev, item.slot]
                            : prev.filter(s => s !== item.slot),
                        )
                      }
                    />
                  </section>
                ))}
                <Button
                  variant="primary"
                  disabled={!selected.length}
                  onClick={apply}
                >
                  Use selected fields
                </Button>
              </>
            )}
            <Button onClick={close}>Close</Button>
          </div>
        </Dialog>
      )}
    </>
  );
}
