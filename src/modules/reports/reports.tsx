import { useEffect, useRef, useState } from 'react';
import { desktop as invoke } from '@/lib/ipc';
import { listen } from '@tauri-apps/api/event';
import { CheckCircle2, CircleAlert, Download, Plus, X } from 'lucide-react';
import type { ArtifactKind, DocumentChange } from '@contracts/index';
import { TopBar } from '@/app/top-bar';
import { Button, Dialog, EmptyState, IconButton } from '@/ui';
import { EvidencePdfPreview } from '@/components/evidence/evidence-pdf-preview';
import {
  getDocumentInfo,
  getDocumentParagraphDiff,
  reviseDocument,
  saveArtifactAs,
  type DocumentArtifactInfo,
  type DocumentParagraphDiff,
} from '@/lib/ipc';
import { Paper, outline, type Report } from './paper';

type Summary = {
  id: string;
  title: string;
  version: number;
  createdAt: number;
};
type Props = {
  id: string | null;
  select: (id: string | null) => void;
  notices: number;
  onActivity: () => void;
  create: () => void;
  onAsk: (text: string) => void;
  modelReady: boolean;
};
type Loaded = { report: Report; info: DocumentArtifactInfo };
const formats: [ArtifactKind, string][] = [
  ['pdf', 'PDF'],
  ['docx', 'Word'],
  ['xlsx', 'Excel appendix'],
  ['pptx', 'PowerPoint'],
  ['markdown', 'Markdown'],
];
const short = (hash: string) => hash.slice(0, 4) + '…' + hash.slice(-4);
export const verifyBundle = () =>
  invoke<string | null>('verify_evidence_bundle');

export function Reports({
  id,
  select,
  notices,
  onActivity,
  create,
  onAsk,
  modelReady,
}: Props) {
  const [saved, setSaved] = useState<Summary[] | null>(null);
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const canvas = useRef<HTMLDivElement>(null);
  const targetScroll = useRef<number | null>(null);
  const [highlighted, highlight] = useState<number | null>(null);
  const [section, setSection] = useState('');
  const [source, setSource] = useState<number | null>(null);
  const [showExport, setShowExport] = useState(false);
  const [showReports, setShowReports] = useState(false);
  const [diff, setDiff] = useState<DocumentParagraphDiff | null>(null);
  const [notice, setNotice] = useState('');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    let active = true;
    setError('');
    invoke<Summary[]>('report_list')
      .then(rows => {
        if (!active) return;
        setSaved(rows);
        if (!id && rows.length) select(rows[0].id);
      })
      .catch(e => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [id, select, revision]);
  useEffect(() => {
    if (!id) return;
    let active = true;
    setShowReports(false);
    setShowExport(false);
    setSource(null);
    highlight(null);
    targetScroll.current = null;
    setDiff(null);
    Promise.all([
      invoke<Report>('report_detail', { artifactId: id }),
      getDocumentInfo(id),
    ])
      .then(([report, info]) => {
        if (!active) return;
        if (!info) throw new Error('This version is unavailable.');
        setLoaded({ report, info });
        setSection(report.document.sections[0]?.id ?? '');
      })
      .catch(e => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [id, revision]);
  const report = loaded?.report.id === id ? loaded.report : null;
  useEffect(() => {
    if (!report) return;
    const stop = listen<{ threadId: string; artifactV2: string | null }>(
      'document-artifacts-updated',
      ({ payload }) => {
        if (payload.threadId === report.threadId && payload.artifactV2) {
          setRevision(v => v + 1);
          setNotice('A new version is available in Versions.');
        }
      },
    );
    return () => {
      void stop.then(unlisten => unlisten());
    };
  }, [report]);
  async function run(action: () => Promise<unknown>) {
    if (busy) return;
    setBusy(true);
    setError('');
    setNotice('');
    try {
      await action();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  function verify() {
    void run(async () => setNotice((await verifyBundle()) ?? ''));
  }
  const banner = (error || notice) && (
    <div className="report-notice" role={error ? 'alert' : 'status'}>
      {error || notice}
      <IconButton
        label="Dismiss"
        onClick={() => {
          setError('');
          setNotice('');
        }}
      >
        <X />
      </IconButton>
    </div>
  );
  if (!report || !loaded)
    return (
      <>
        <TopBar
          title="Reports"
          meta="On this device"
          onActivity={onActivity}
          notices={notices}
        >
          <Button onClick={verify} disabled={busy}>
            Verify bundle
          </Button>
          <Button onClick={create} variant="primary">
            <Plus />
            New report
          </Button>
        </TopBar>
        {banner}
        {error ? (
          <Button
            onClick={() => {
              select(null);
              setRevision(v => v + 1);
            }}
          >
            Open latest report
          </Button>
        ) : saved?.length === 0 ? (
          <EmptyState
            title="Your first report"
            detail="Choose a company or use the evidence in a thread."
            action={<Button onClick={create}>Create report</Button>}
          />
        ) : (
          <div className="report-notice" role="status">
            Opening report…
          </div>
        )}
      </>
    );
  const { info } = loaded;
  const { document: doc, trace, receipt } = report;
  const sections = outline(doc.sections);
  const allowed =
    !busy &&
    !trace.issues.length &&
    trace.figures === trace.traced &&
    doc.verification.figuresByModel === 0;
  const previous = info.versions.find(v => v.version < info.version);
  const selected = doc.sources.find(s => s.number === source);
  const card = report.cards.find(c => c.id === selected?.cardId);
  const revise = (change: DocumentChange) =>
    void run(async () => {
      const next = await reviseDocument(report.id, change);
      if (next.id === report.id)
        setNotice('Refining wording. The current version stays available.');
      else select(next.id);
    });
  function save(kind: ArtifactKind) {
    if (!report || !allowed) return;
    const current = report;
    void run(async () => {
      setShowExport(false);
      const target =
        kind === current.kind
          ? current.id
          : (await reviseDocument(current.id, { change: 'export', kind })).id;
      const path = await saveArtifactAs(target);
      if (path) setNotice('Saved to ' + path);
      if (target !== current.id) select(target);
    });
  }
  const bundle = () => {
    if (!allowed) return;
    void run(async () => {
      setShowExport(false);
      const path = await invoke<string | null>('export_evidence_bundle', {
        artifactId: report.id,
        receipt,
      });
      if (path) setNotice('Saved evidence bundle to ' + path);
    });
  };
  const choices = (
    <div className="report-formats">
      {formats.map(([kind, label]) => (
        <button key={kind} disabled={!allowed} onClick={() => save(kind)}>
          {label}
        </button>
      ))}
      <button disabled={!allowed} onClick={bundle}>
        Evidence bundle
      </button>
    </div>
  );
  return (
    <>
      <TopBar
        title={report.title}
        meta={
          doc.template.replaceAll('_', ' ') +
          ' · ' +
          (doc.masthead.status === 'draft_for_analyst_review'
            ? 'Draft'
            : doc.masthead.status)
        }
        notices={notices}
        onActivity={onActivity}
      >
        <select
          className="report-version"
          value={report.id}
          aria-label="Report versions and actions"
          disabled={busy}
          onChange={e => {
            const value = e.target.value;
            if (value === 'all') setShowReports(true);
            else if (value === 'new') create();
            else if (value === 'refresh')
              revise({ change: 'refresh_section', nodeId: section });
            else if (value === 'refine')
              revise({ change: 'enrich_wording', nodeId: null });
            else if (value === 'diff' && previous)
              void run(async () =>
                setDiff(
                  await getDocumentParagraphDiff(
                    previous.artifactId,
                    report.id,
                  ),
                ),
              );
            else if (value === 'verify') verify();
            else select(value);
          }}
        >
          {info.versions.map(v => (
            <option key={v.artifactId} value={v.artifactId}>
              Version {v.version}
              {v.artifactId === report.id ? '' : ' · ' + v.kind.toUpperCase()}
            </option>
          ))}
          <optgroup label="Edit">
            <option value="diff" disabled={!previous}>
              Compare with previous
            </option>
            <option value="refresh">Refresh report</option>
            <option value="refine" disabled={!modelReady}>
              Refine wording{modelReady ? '' : ' · model needed'}
            </option>
          </optgroup>
          <optgroup label="Reports">
            <option value="all">All reports</option>
            <option value="new">New report</option>
            <option value="verify">Verify bundle</option>
          </optgroup>
        </select>
        <Button
          variant="primary"
          onClick={() => setShowExport(true)}
          disabled={busy}
        >
          <Download />
          Export
        </Button>
      </TopBar>
      {banner}
      <div className="report-layout">
        <nav className="report-outline" aria-label="Report outline">
          <div className="type-mono-meta">Outline</div>
          {sections.map(s => (
            <button
              key={s.id}
              aria-current={section === s.id ? 'location' : undefined}
              onClick={() => {
                setSection(s.id);
                const scroller = canvas.current;
                const target = document.getElementById('paper-' + s.id);
                if (!target || !scroller) return;
                // At the bottom of the paper a short section cannot reach
                // the top. Preserve the explicit outline selection there.
                scroller.scrollTop =
                  s.id === sections[0]?.id
                    ? 0
                    : scroller.scrollTop +
                      target.getBoundingClientRect().top -
                      scroller.getBoundingClientRect().top -
                      36;
                targetScroll.current = scroller.scrollTop;
              }}
            >
              <i data-state={s.state} />
              <span>{s.title}</span>
            </button>
          ))}
          <footer>
            <p>
              <i data-state="filled" />
              Ready · every figure traced
            </p>
            <p>
              <i data-state="partial" />
              Partly ready · some sources missing
            </p>
            <p>
              <i data-state="stub" />
              Stub · no evidence yet
            </p>
          </footer>
        </nav>
        <div
          className="report-canvas"
          ref={canvas}
          key={report.id}
          onScroll={e => {
            if (e.currentTarget.scrollTop === targetScroll.current) return;
            targetScroll.current = null;
            const top = e.currentTarget.getBoundingClientRect().top + 110;
            const current = Array.from(
              e.currentTarget.querySelectorAll<HTMLElement>(
                '[data-paper-section]',
              ),
            )
              .filter(s => s.getBoundingClientRect().top <= top)
              .at(-1);
            setSection(current?.dataset.paperSection ?? sections[0]?.id ?? '');
          }}
        >
          <Paper
            report={report}
            onCite={setSource}
            highlighted={highlighted}
            onHighlight={highlight}
            busy={busy}
            onAsk={onAsk}
            onOmit={nodeId =>
              void run(async () =>
                select(
                  await invoke<string>('report_leave_out', {
                    artifactId: report.id,
                    nodeId,
                  }),
                ),
              )
            }
          />
        </div>
        <aside className="report-checks">
          <section>
            <h2>Before you export</h2>
            <div className="report-check">
              {trace.figures === trace.traced ? (
                <CheckCircle2 />
              ) : (
                <CircleAlert />
              )}
              <div>
                {trace.traced} of {trace.figures} figures traced
                <small>Open a citation to see its evidence.</small>
              </div>
            </div>
            {trace.statements.length > 0 && (
              <div className="report-check">
                <CircleAlert />
                <div>
                  {trace.statements.length} statement
                  {trace.statements.length === 1 ? '' : 's'} from a person
                  {trace.statements.map(([n, statement], i) => (
                    <button key={i} onClick={() => setSource(n)}>
                      {statement}
                    </button>
                  ))}
                </div>
              </div>
            )}
            <div className="report-check">
              {doc.verification.figuresByModel ? (
                <CircleAlert />
              ) : (
                <CheckCircle2 />
              )}
              <div>
                {doc.verification.figuresByModel || 'No'} model-written numbers
                <small>Code inserts figures after the text is drafted.</small>
              </div>
            </div>
            {trace.issues.map(issue => (
              <p role="alert" key={issue}>
                {issue}
              </p>
            ))}
          </section>
          <section>
            <h2>Sources</h2>
            {doc.sources.map(s => (
              <button
                className="report-source"
                key={s.number}
                data-highlighted={highlighted === s.number || undefined}
                onMouseEnter={() => highlight(s.number)}
                onMouseLeave={() => highlight(null)}
                onFocus={() => highlight(s.number)}
                onBlur={() => highlight(null)}
                onClick={() => setSource(s.number)}
              >
                <span>{s.number}</span>
                <div>
                  {s.documentTitle || s.label}
                  {s.locator ? ', ' + s.locator : ''}
                  <small>
                    {report.hashes[s.number]
                      ? 'sha256 ' + short(report.hashes[s.number])
                      : 'Record unavailable'}
                  </small>
                </div>
              </button>
            ))}
            {!doc.sources.length && <small>No sources cited.</small>}
          </section>
          <section>
            <h2>Receipt</h2>
            <code title={receipt}>
              sha256 {receipt.slice(0, 4)} {receipt.slice(4, 8)}{' '}
              {receipt.slice(8, 12)} … {receipt.slice(-4)}
            </code>
            <small>
              Binds this {report.kind.toUpperCase()} file to its sources and
              run. Check a bundle with <button onClick={verify}>VERIFY</button>.
            </small>
          </section>
          {choices}
        </aside>
      </div>
      {showExport && (
        <Dialog title="Export report" onClose={() => setShowExport(false)}>
          <p>
            The evidence bundle includes this {report.kind.toUpperCase()} file,
            cited records, run details and a receipt. Review private information
            before sharing.
          </p>
          {!allowed && (
            <section className="report-blockers" role="alert">
              <strong>Resolve these issues before exporting</strong>
              {trace.issues.map(issue => (
                <p key={issue}>{issue}</p>
              ))}
              {!trace.issues.length && (
                <p>
                  Check the source of every figure and remove model-written
                  numbers.
                </p>
              )}
            </section>
          )}
          {choices}
        </Dialog>
      )}
      {showReports && (
        <Dialog title="All reports" onClose={() => setShowReports(false)}>
          {saved?.map(row => (
            <button
              className="report-source"
              key={row.id}
              onClick={() => {
                select(row.id);
                setShowReports(false);
              }}
            >
              {row.title} · v{row.version}
            </button>
          ))}
          <Button
            onClick={() => {
              setShowReports(false);
              create();
            }}
          >
            New report
          </Button>
        </Dialog>
      )}
      {selected && (
        <Dialog
          title={selected.documentTitle || selected.label}
          onClose={() => setSource(null)}
        >
          <p>{selected.locator}</p>
          <p>{card?.summary}</p>
          {card?.citation &&
            card.citation.page > 0 &&
            card.sourceKind === 'local_document' && (
              <EvidencePdfPreview citation={card.citation} width={420} />
            )}
          {card && (
            <dl className="report-values">
              {Object.entries(card.values).map(([k, v]) => (
                <div key={k}>
                  <dt>{k}</dt>
                  <dd>{v}</dd>
                </div>
              ))}
            </dl>
          )}
          <code className="report-hash">{report.hashes[selected.number]}</code>
        </Dialog>
      )}
      {diff && (
        <Dialog
          title="Changes from the previous version"
          onClose={() => setDiff(null)}
        >
          <p>
            {diff.valuesChanged} values changed · {diff.changes.length}{' '}
            paragraphs changed
          </p>
          {diff.changes.map(change => (
            <div key={change.slotId} className="report-diff">
              <strong>{change.section}</strong>
              <del>{change.before}</del>
              <ins>{change.after}</ins>
            </div>
          ))}
        </Dialog>
      )}
    </>
  );
}
