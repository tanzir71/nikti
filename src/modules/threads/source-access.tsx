import { useEffect, useState } from 'react';
import { appEvent } from '@/brand';
import { errorMessage } from '@/lib/error-message';
import { setPublicSourceEnabled } from '@/lib/ipc';
import { readNetwork, type NetworkSource } from '@/modules/settings/data';
import { sourceRequest } from '@/modules/settings/source-refresh';
import { Button, Dialog } from '@/ui';

type Review = {
  source: NetworkSource;
  offline: boolean;
  needsContact: boolean;
};

export function ThreadSourceAccess({
  threadId,
  sample,
}: {
  threadId: string;
  sample: boolean;
}) {
  const [id, setId] = useState<string>();
  useEffect(() => {
    const review = (event: Event) => {
      const detail = (event as CustomEvent<{ id?: string; threadId?: string }>)
        .detail;
      if (detail?.threadId && detail.threadId !== threadId) return;
      if (
        typeof detail?.id === 'string' &&
        detail.id &&
        !document.querySelector('dialog[open]')
      )
        setId(detail.id);
    };
    window.addEventListener(appEvent('review-source'), review);
    return () => window.removeEventListener(appEvent('review-source'), review);
  }, [threadId]);

  return id ? (
    <SourceAccess
      key={id}
      id={id}
      sample={sample}
      close={() => setId(undefined)}
    />
  ) : null;
}

export function SourceAccess({
  id,
  sample,
  close,
}: {
  id: string;
  sample: boolean;
  close: () => void;
}) {
  const [review, setReview] = useState<Review>();
  const [error, setError] = useState('');
  const [attempt, retry] = useState(0);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  useEffect(() => {
    if (sample) return;
    let active = true;
    setError('');
    void readNetwork()
      .then(data => {
        if (!active) return;
        const source = data.sources.find(item => item.id === id);
        if (!source)
          throw new Error(
            'This source is no longer listed. Review Sources in Settings.',
          );
        setReview({
          source,
          offline: data.offline,
          needsContact: source.id === 'sec_edgar' && !data.contact?.trim(),
        });
      })
      .catch(reason => {
        if (active) setError(errorMessage(reason));
      });
    return () => {
      active = false;
    };
  }, [id, sample, attempt]);

  const source = review?.source;
  const request = sourceRequest(id);
  const noRoute = !source?.hosts.length || request.mode === 'local';
  const canEnable =
    !!review &&
    !review.source.enabled &&
    !review.needsContact &&
    !noRoute &&
    !sample &&
    !saved;
  async function enable() {
    if (!canEnable || saving) return;
    setSaving(true);
    setError('');
    try {
      await setPublicSourceEnabled(id, true);
      setSaved(true);
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      setSaving(false);
    }
  }

  return (
    <Dialog title="Review public source access" onClose={close} busy={saving}>
      <div className="source-access">
        {sample ? (
          <p>
            Public sources are off in the sample. Leave the sample to change
            access.
          </p>
        ) : review && source ? (
          <>
            <h3>{source.name}</h3>
            <dl>
              <dt>Destinations</dt>
              <dd>{source.hosts.join(' · ') || 'None listed'}</dd>
              <dt>What may be sent</dt>
              <dd>{request.sends}</dd>
              {source.license && (
                <>
                  <dt>Licence</dt>
                  <dd>{source.license}</dd>
                </>
              )}
            </dl>
            {request.help && <p>{request.help}</p>}
            {review.offline && (
              <p>
                Offline mode stays on. Requests will stay blocked until you
                change it in Settings.
              </p>
            )}
            {saved ? (
              <p role="status">
                Enabled. No request was sent. Ask again to use the source.
              </p>
            ) : source.enabled ? (
              <p>
                This source is already on. The earlier answer keeps its original
                source record.
              </p>
            ) : review.needsContact ? (
              <p>
                Add a contact for SEC EDGAR in Settings before enabling this
                source.
              </p>
            ) : noRoute ? (
              <p>
                Review this source in Settings. It cannot be enabled from a
                thread.
              </p>
            ) : (
              <p>
                Enabling this source allows future requests on this device. This
                does not rerun your question. You can turn it off in Settings.
              </p>
            )}
          </>
        ) : (
          !error && <p role="status">Reading local permissions…</p>
        )}
        {error && <p role="alert">{error}</p>}
        <footer>
          <Button onClick={close} disabled={saving}>
            {canEnable ? 'Cancel' : 'Done'}
          </Button>
          {!review && error && (
            <Button onClick={() => retry(n => n + 1)}>Try again</Button>
          )}
          {canEnable && (
            <Button
              variant="primary"
              disabled={saving}
              onClick={() => void enable()}
            >
              {saving ? 'Saving…' : 'Enable source'}
            </Button>
          )}
        </footer>
      </div>
    </Dialog>
  );
}
