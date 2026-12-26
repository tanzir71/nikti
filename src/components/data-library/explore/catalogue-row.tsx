
import type { CatalogueDataset, HostState } from '@contracts/index';
import { openUrl } from '@tauri-apps/plugin-opener';
import { Download, ExternalLink, FolderOpen, Import, LockKeyhole } from 'lucide-react';
import { browserDownloadRequired, downloadable, officialUrl } from './source-utils';

interface CatalogueRowProps {
  dataset: CatalogueDataset;
  hostState?: HostState;
  localAvailable?: boolean;
  offline?: boolean;
  busy?: boolean;
  onSelect?: () => void;
  onFetch?: () => void;
  onImport?: () => void;
}

export function CatalogueRow({ dataset, hostState, localAvailable = dataset.level === 'l2' || dataset.level === 'l3', offline = false, busy = false, onSelect, onFetch, onImport }: CatalogueRowProps) {
  const title = dataset.titleEn ?? dataset.titleAr ?? dataset.nativeId;
  const publisher = dataset.publisherNameEn ?? dataset.publisherNameAr ?? dataset.sourceId;
  const url = officialUrl(dataset);
  const manual = browserDownloadRequired(dataset, hostState);
  const action = localAvailable ? 'open' : dataset.access === 'paid' ? 'paid' : manual ? 'import' : downloadable(dataset) ? 'fetch' : 'official';
  const state = localAvailable ? 'On this device' : manual ? 'Browser download required' : downloadable(dataset) ? 'Not downloaded' : 'Discovery link';
  return <article className="catalogue-row source-browser-row">
    <div className="catalogue-row-main">
      {onSelect ? <button type="button" className="source-dataset-title" disabled={busy} onClick={onSelect}>{title}</button> : <strong>{title}</strong>}
      <span>{publisher}{dataset.timeCoverage ? ' · ' + dataset.timeCoverage : ''}</span>
    </div>
    <div className={'source-availability ' + (localAvailable ? 'local' : manual ? 'manual' : '')}>{state}</div>
    <div className="catalogue-row-action">
      {action === 'import' && onImport && <button type="button" className="quiet-button" disabled={busy} onClick={onImport}><Import /> Get file and import</button>}
      {action === 'open' && onSelect && <button type="button" className="quiet-button" disabled={busy} onClick={onSelect}><FolderOpen /> Preview</button>}
      {action === 'official' && url && <button type="button" className="quiet-button" disabled={busy} onClick={() => void openUrl(url)}><ExternalLink /> Open official page</button>}
      {action === 'fetch' && onFetch && <button type="button" className="quiet-button" disabled={busy || offline} title={offline ? 'Turn off offline mode to download' : undefined} onClick={onFetch}><Download /> Download and preview</button>}
      {action === 'paid' && <span className="catalogue-paid"><LockKeyhole /> Subscription required</span>}
    </div>
  </article>;
}
