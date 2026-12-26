import { RefreshCw, RotateCcw, Settings2, X } from 'lucide-react';
import { useEffect, useState } from 'react';

import {
  getIdeaSettings,
  resetIdeaHistoryInfluence,
  restoreHiddenIdeaCompany,
  setIdeaPreference,
  startIdeaTrendRefresh,
  type IdeaSettings,
} from '@/lib/ipc';

interface IdeasSettingsDialogProps {
  onClose: () => void;
  onChanged: () => void;
}

type PreferenceKey = 'enabled' | 'use_history' | 'use_trends' | 'refresh_on_launch';

export function IdeasSettingsDialog({ onClose, onChanged }: IdeasSettingsDialogProps) {
  const [settings, setSettings] = useState<IdeaSettings | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void getIdeaSettings().then((next) => {
      if (active) setSettings(next);
    }).catch((loadError: unknown) => {
      if (active) setError(errorText(loadError));
    });
    return () => { active = false; };
  }, []);

  async function reload() {
    const next = await getIdeaSettings();
    setSettings(next);
    onChanged();
  }

  async function update(key: PreferenceKey, enabled: boolean) {
    setBusy(key);
    setError(null);
    setNotice(null);
    try {
      await setIdeaPreference(key, enabled);
      await reload();
    } catch (updateError) {
      setError(errorText(updateError));
    } finally {
      setBusy(null);
    }
  }

  async function resetHistory() {
    setBusy('history');
    setError(null);
    try {
      await resetIdeaHistoryInfluence();
      await reload();
      setNotice('Earlier history is still stored locally, but no longer affects ideas.');
    } catch (resetError) {
      setError(errorText(resetError));
    } finally {
      setBusy(null);
    }
  }

  async function restore(entityId: string) {
    setBusy(entityId);
    setError(null);
    try {
      await restoreHiddenIdeaCompany(entityId);
      await reload();
    } catch (restoreError) {
      setError(errorText(restoreError));
    } finally {
      setBusy(null);
    }
  }

  async function refreshTrends() {
    setBusy('refresh');
    setError(null);
    try {
      const started = await startIdeaTrendRefresh(true);
      setNotice(started ? 'Trend refresh started in the background.' : 'A trend refresh is already running.');
    } catch (refreshError) {
      setError(errorText(refreshError));
    } finally {
      setBusy(null);
    }
  }

  return <div className="dialog-backdrop" role="presentation" onMouseDown={(event) => {
    if (!busy && event.target === event.currentTarget) onClose();
  }}>
    <section className="dialog ideas-settings-dialog" role="dialog" aria-modal="true" aria-labelledby="ideas-settings-title">
      <button className="dialog-close" type="button" onClick={onClose} aria-label="Close Ideas settings" disabled={busy !== null}><X /></button>
      <span className="dialog-mark"><Settings2 /></span>
      <h2 id="ideas-settings-title">Settings</h2>
      <p>Ideas</p>
      {settings ? <div className="ideas-settings-list">
        <SettingRow label="Show ideas on the start screen" detail="Collapse the company suggestions without deleting history." checked={settings.enabled} disabled={busy !== null} onChange={(checked) => void update('enabled', checked)} />
        <SettingRow label="Use my work to suggest companies" detail="Your work history stays on this device." checked={settings.useHistory} disabled={busy !== null} onChange={(checked) => void update('use_history', checked)} />
        <SettingRow label="Use public trend data" detail="Requests cover the whole Tadawul universe in a fixed order." checked={settings.useTrends} disabled={busy !== null} onChange={(checked) => void update('use_trends', checked)} />
        <SettingRow label="Refresh trends on launch" detail="Turn this off to refresh only when you ask." checked={settings.refreshOnLaunch} disabled={busy !== null} onChange={(checked) => void update('refresh_on_launch', checked)} />
        <button className="ideas-settings-action" type="button" disabled={busy !== null || !settings.useTrends} onClick={() => void refreshTrends()}><RefreshCw />Refresh trends now</button>
        <button className="ideas-settings-action" type="button" disabled={busy !== null} onClick={() => void resetHistory()}><RotateCcw />Reset my history influence</button>
        <section className="ideas-hidden-companies" aria-labelledby="hidden-companies-title"><header><strong id="hidden-companies-title">Hidden companies</strong><small>“Not interested” lasts 30 days.</small></header>{settings.hiddenCompanies.length > 0 ? <ul>{settings.hiddenCompanies.map((company) => <li key={company.entityId}><span><strong>{company.name}</strong><small>Hidden {new Date(company.dismissedAt * 1000).toLocaleDateString()}</small></span><button type="button" disabled={busy !== null} onClick={() => void restore(company.entityId)}>Restore</button></li>)}</ul> : <p>No hidden companies.</p>}</section>
      </div> : !error ? <p role="status">Loading Ideas settings…</p> : null}
      {notice ? <p className="ideas-settings-notice" role="status">{notice}</p> : null}
      {error ? <p className="dialog-error" role="alert">{error}</p> : null}
    </section>
  </div>;
}

function SettingRow({ label, detail, checked, disabled, onChange }: { label: string; detail: string; checked: boolean; disabled: boolean; onChange: (checked: boolean) => void }) {
  return <label className="ideas-setting-row"><span><strong>{label}</strong><small>{detail}</small></span><input type="checkbox" checked={checked} disabled={disabled} onChange={(event) => onChange(event.target.checked)} /></label>;
}

function errorText(value: unknown) {
  return value instanceof Error ? value.message : String(value);
}
