import { useEffect, useState } from 'react';
import type { ReferenceLink } from '@contracts/index';
import { desktop, linkReferenceEntity, listReferenceLinks } from '@/lib/ipc';
import { Button, Dialog, SegmentedControl, Tag } from '@/ui';

type Holding = {
  id: string;
  name: string;
  cik?: string | null;
  lei?: string | null;
};
type Source = 'sec_edgar' | 'gleif';
type RecordInfo = {
  publicId: string;
  name: string;
  fetched: number;
  document: string;
};
const providers = {
  sec_edgar: { label: 'SEC', field: 'CIK', host: 'data.sec.gov' },
  gleif: { label: 'GLEIF', field: 'LEI', host: 'api.gleif.org' },
};
export function HoldingSources({
  holding,
  initialSource,
  initialCode,
  close,
  linked,
}: {
  holding: Holding;
  initialSource?: Source;
  initialCode?: string;
  close: () => void;
  linked: () => void;
}) {
  const [links, setLinks] = useState<ReferenceLink[]>();
  const [source, select] = useState<Source>(
    initialSource ?? (holding.lei && !holding.cik ? 'gleif' : 'sec_edgar'),
  );
  const [input, setInput] = useState<string>(initialCode);
  const [record, show] = useState<RecordInfo>();
  const [reason, write] = useState('');
  const [message, notify] = useState('');
  const [busy, wait] = useState(false);
  const current =
    links?.filter(l => l.entityId === holding.id && l.sourceId === source) ??
    [];
  const value =
    input ??
    current[0]?.publicId.split(':')[1] ??
    (source === 'gleif' ? holding.lei : holding.cik) ??
    '';
  const assigned = record && links?.find(l => l.publicId === record.publicId);
  const { field, host } = providers[source];
  useEffect(() => {
    let active = true;
    void listReferenceLinks()
      .then(rows => {
        if (active) setLinks(rows);
      })
      .catch(e => {
        if (active) notify(String(e));
      });
    return () => {
      active = false;
    };
  }, []);
  function clear() {
    notify('');
    show(undefined);
    write('');
  }
  async function lookup(refresh: boolean) {
    if (busy || !value.trim()) return;
    clear();
    wait(true);
    try {
      show(
        await desktop<RecordInfo>('watchlist_lookup', {
          source,
          identifier: value.trim(),
          refresh,
        }),
      );
    } catch (e) {
      notify(String(e));
    } finally {
      wait(false);
    }
  }
  async function save() {
    if (!record || !links || !reason.trim() || assigned || busy) return;
    wait(true);
    notify('');
    try {
      await linkReferenceEntity({
        entityId: holding.id,
        publicId: record.publicId,
        reason: reason.trim(),
      });
      linked();
    } catch (e) {
      notify(String(e));
    } finally {
      wait(false);
    }
  }
  return (
    <Dialog title="Public records" onClose={close} busy={busy}>
      <div className="holding-sources">
        <h3>{holding.name}</h3>
        <SegmentedControl<Source>
          label="Source"
          value={source}
          options={[
            { value: 'sec_edgar', label: 'SEC filings' },
            { value: 'gleif', label: 'GLEIF ownership' },
          ]}
          onChange={next => {
            if (!busy) {
              clear();
              select(next);
              setInput(next === initialSource ? initialCode : undefined);
            }
          }}
        />
        {current.map(link => (
          <article key={link.id}>
            <Tag>Linked</Tag> <strong>{link.publicName}</strong>
            <code>{link.publicId}</code>
            <small>{link.reason}</small>
          </article>
        ))}
        <label>
          Public {field}
          <input
            disabled={busy || !links}
            autoCapitalize="characters"
            autoComplete="off"
            value={value}
            maxLength={24}
            onChange={event => {
              clear();
              setInput(event.target.value);
            }}
          />
        </label>
        <p>
          Look in saved records first. Refresh sends only the public {field} to{' '}
          <code>{host}</code>. Your holding name and weight stay on this device.
        </p>
        <footer>
          <Button
            disabled={busy || !links || !value.trim()}
            onClick={() => void lookup(false)}
          >
            Find saved record
          </Button>
          <Button
            disabled={busy || !links || !value.trim()}
            onClick={() => void lookup(true)}
          >
            Refresh from {providers[source].label}
          </Button>
        </footer>
        {record && (
          <article>
            <strong>{record.name}</strong>
            <code>{record.publicId}</code>
            <small title={record.document}>
              Fetched {new Date(record.fetched * 1000).toLocaleString()} ·{' '}
              {record.document.slice(0, 20)}
            </small>
            {assigned ? (
              <p>
                {assigned.entityId === holding.id
                  ? 'Already linked to this holding.'
                  : 'This record is linked to another holding. Review the identity in Reconciliation.'}
              </p>
            ) : (
              <>
                <label>
                  Why is this the same company?
                  <textarea
                    disabled={busy}
                    maxLength={2000}
                    rows={2}
                    value={reason}
                    onChange={e => write(e.target.value)}
                  />
                </label>
                <p>
                  Linking saves your decision and copies cited public records
                  into this portfolio. Run a new sweep to update the checks.
                </p>
                <Button
                  variant="primary"
                  disabled={busy || !reason.trim()}
                  onClick={() => void save()}
                >
                  Link to this holding
                </Button>
              </>
            )}
          </article>
        )}
        {(busy || message) && (
          <p role="status">{busy ? 'Working…' : message}</p>
        )}
      </div>
    </Dialog>
  );
}
