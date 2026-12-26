import { useEffect, useRef, useState } from 'react';
import { desktop } from '@/lib/ipc';
import { Button, Dialog } from '@/ui';
import type { NetworkSource } from './data';
import { sourceRequest } from './source-refresh';

type Props = {
  source: NetworkSource;
  busy: boolean;
  disabled: boolean;
  error: string;
  submit: (fields: FormData, requestId: string) => Promise<void>;
  close: () => void;
};
const cancelRequest = (requestId: string) =>
  desktop<boolean>('cancel_source_refresh', { requestId });
export function SourceDialog({
  source,
  busy,
  disabled,
  error,
  submit,
  close,
}: Props) {
  const active = useRef<string | null>(null);
  const [stopping, setStopping] = useState(false);
  const [stopError, setStopError] = useState('');
  useEffect(
    () => () => {
      if (active.current) void cancelRequest(active.current).catch(() => {});
    },
    [],
  );
  function dismiss() {
    const id = active.current;
    if (!id) {
      if (!busy) close();
      return;
    }
    if (stopping) return;
    setStopping(true);
    setStopError('');
    void cancelRequest(id)
      .then(stopped => {
        if (!stopped && active.current === id) {
          setStopping(false);
          setStopError('Could not stop this request yet. Try again.');
        }
      })
      .catch(() => {
        if (active.current === id) {
          setStopping(false);
          setStopError('Could not reach the refresh. Try again.');
        }
      });
  }
  const [history, chooseHistory] = useState(false);
  const { mode, label, sends, maxLength, help } = sourceRequest(source.id);
  const series = mode === 'series';
  const range = series || mode === 'views' || (mode === 'rates' && history);
  const latest = new Date().getFullYear() - 1;
  return (
    <Dialog title={source.name} onClose={dismiss}>
      <form
        className="source-query"
        onSubmit={event => {
          event.preventDefault();
          if (busy || disabled || active.current) return;
          const id = crypto.randomUUID();
          active.current = id;
          setStopError('');
          void submit(new FormData(event.currentTarget), id).finally(() => {
            active.current = null;
            setStopping(false);
            setStopError('');
          });
        }}
      >
        <p>
          {sends}
          <br />
          <small>{source.hosts.join(' · ')}</small>
        </p>
        <fieldset disabled={busy}>
          {mode === 'rates' && (
            <label className="source-history">
              <input
                type="checkbox"
                name="history"
                checked={history}
                onChange={event => chooseHistory(event.currentTarget.checked)}
              />
              Historical rates
            </label>
          )}
          {mode === 'views' && (
            <label>
              Article language
              <select name="language">
                <option value="en">English</option>
                <option value="ar">Arabic</option>
              </select>
            </label>
          )}
          {label && (mode !== 'rates' || history) && (
            <label>
              {label}
              <input
                name="entity"
                required
                maxLength={maxLength}
                autoComplete="off"
                spellCheck={false}
                placeholder={
                  series ? 'USA' : mode === 'rates' ? 'USD, GBP' : undefined
                }
              />
            </label>
          )}
          {series && (
            <label>
              Indicator
              <select name="metric">
                <option value="gdp_growth_real">Real GDP growth</option>
                <option value="gdp_current_usd">
                  GDP in current US dollars
                </option>
                <option value="inflation_cpi">Consumer price inflation</option>
              </select>
            </label>
          )}
          {range && (
            <div className="source-range">
              <label>
                {series ? 'Start year' : 'Start date'}
                <input
                  name="start"
                  type={series ? 'number' : 'date'}
                  min={series ? 1000 : undefined}
                  max={series ? 9999 : undefined}
                  required
                  defaultValue={series ? latest - 5 : undefined}
                />
              </label>
              <label>
                {series ? 'End year' : 'End date'}
                <input
                  name="end"
                  type={series ? 'number' : 'date'}
                  min={series ? 1000 : undefined}
                  max={series ? 9999 : undefined}
                  required
                  defaultValue={series ? latest : undefined}
                />
              </label>
            </div>
          )}
          {help && (mode !== 'rates' || history) && <small>{help}</small>}
          {mode === 'rates' && !history && (
            <small>
              Fetch the latest daily reference rates against the euro.
            </small>
          )}
          {mode === 'pack' && (
            <small>
              Refresh the public files and queries in this collection. This can
              make several requests.
            </small>
          )}
        </fieldset>
        {(stopError || error) && <p role="alert">{stopError || error}</p>}
        <footer>
          <Button type="button" disabled={stopping} onClick={dismiss}>
            {stopping ? 'Stopping…' : busy ? 'Stop refresh' : 'Cancel'}
          </Button>
          <Button variant="primary" type="submit" disabled={busy || disabled}>
            {busy ? 'Fetching…' : 'Fetch now'}
          </Button>
        </footer>
      </form>
    </Dialog>
  );
}
