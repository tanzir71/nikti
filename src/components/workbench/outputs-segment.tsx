import type { Artifact, ArtifactKind, ArtifactSummary, CellValue, DocumentChange, DocumentOptions, DocumentTemplateId, ThreadMessage } from '@contracts/index';
import { Archive, ChevronRight, Copy, Download, ExternalLink, FileOutput, RefreshCw, RotateCcw } from 'lucide-react';
import { lazy, Suspense, useEffect, useState } from 'react';

import { ChartSparkline } from '@/components/charts/chart-sparkline';
import { ImageArtifactViewer } from '@/components/workbench/viewers/image-viewer';
import { MarkdownArtifactViewer } from '@/components/workbench/viewers/markdown-viewer';
import { XlsxArtifactViewer } from '@/components/workbench/viewers/xlsx-viewer';
import {
  cancelDocumentJob,
  deleteArtifact,
  createDocumentReport,
  getArtifact,
  getDocumentJob,
  getDocumentParagraphDiff,
  getDocumentInfo,
  openArtifact,
  onDocumentProgress,
  onDocumentProgressError,
  planDocument,
  refreshDocument,
  regenerateArtifact,
  reviseDocument,
  saveArtifactAs,
  type DocumentArtifactInfo,
  type DocumentPlanInfo,
  type DocumentJobInfo,
  type DocumentProgress,
  type DocumentParagraphDiff,
  type DocumentRequestInput,
} from '@/lib/ipc';
import type { WorkbenchSelection } from '@/store/ui-store';

const PdfArtifactViewer = lazy(() => import('@/components/workbench/viewers/pdf-viewer').then((module) => ({
  default: module.PdfArtifactViewer,
})));

interface OutputsSegmentProps {
  charts: Array<{ chart: NonNullable<ThreadMessage['grounding']>['charts'][number]; messageId: string }>;
  artifacts: ArtifactSummary[];
  selection: WorkbenchSelection | null;
  onSelect: (selection: WorkbenchSelection | null) => void;
  onArtifactsChanged: () => void;
  onBrowseSkills?: () => void;
  onJump: (messageId: string, chartId: string) => void;
}

export function OutputsSegment({ charts, artifacts, selection, onSelect, onArtifactsChanged, onBrowseSkills, onJump }: OutputsSegmentProps) {
  if (charts.length === 0 && artifacts.length === 0) {
    return (
      <div className="evidence-empty">
        <FileOutput />
        <h3>No outputs yet</h3>
        <p>Run a skill to generate documents, workbooks, and charts.</p>
        {onBrowseSkills && <button type="button" className="quiet-button" onClick={onBrowseSkills}>Browse skills</button>}
      </div>
    );
  }
  const selectedId = selection?.kind === 'artifact' ? selection.artifactId : null;
  return (
    <div className="workbench-outputs">
      <div className="workbench-output-list">
        {artifacts.map((artifact) => (
          <button
            type="button"
            key={artifact.id}
            className={artifact.id === selectedId ? 'active' : undefined}
            onClick={() => onSelect({ kind: 'artifact', artifactId: artifact.id, view: 'preview' })}
          >
            <span className="artifact-kind-mark">{artifact.kind}</span>
            <span><strong>{artifact.title}</strong><small>{formatArtifactBytes(artifact.byteLen)} · {new Date(artifact.createdAt).toLocaleString()}</small></span>
            <ChevronRight />
          </button>
        ))}
        {charts.map(({ chart, messageId }, index) => (
          <button type="button" key={chart.id} onClick={() => onJump(messageId, chart.id)}>
            <ChartSparkline spec={chart} />
            <span><strong>{chart.title}</strong><small>{chart.kind.replaceAll('_', ' ')} · turn {index + 1}</small></span>
            <ChevronRight />
          </button>
        ))}
      </div>
      {selectedId && (
        <ArtifactViewer
          artifactId={selectedId}
          artifacts={artifacts}
          view={selection?.kind === 'artifact' ? selection.view : 'preview'}
          onSelect={onSelect}
          onArtifactsChanged={onArtifactsChanged}
        />
      )}
    </div>
  );
}

function ArtifactViewer({ artifactId, artifacts, view, onSelect, onArtifactsChanged }: {
  artifactId: string;
  artifacts: ArtifactSummary[];
  view: 'preview' | 'data';
  onSelect: (selection: WorkbenchSelection | null) => void;
  onArtifactsChanged: () => void;
}) {
  const [artifact, setArtifact] = useState<Artifact | null>(null);
  const [documentInfo, setDocumentInfo] = useState<DocumentArtifactInfo | null>(null);
  const [draftOptions, setDraftOptions] = useState<DocumentOptions | null>(null);
  const [documentJob, setDocumentJob] = useState<DocumentJobInfo | null>(null);
  const [documentProgress, setDocumentProgress] = useState<DocumentProgress | null>(null);
  const [busy, setBusy] = useState<'open' | 'save' | 'regenerate' | 'delete' | 'revise' | 'refresh' | 'report' | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    setArtifact(null);
    setDocumentInfo(null);
    setDraftOptions(null);
    setDocumentJob(null);
    setDocumentProgress(null);
    setError(null);
    Promise.all([getArtifact(artifactId), getDocumentInfo(artifactId)])
      .then(([item, info]) => {
        if (active) { setArtifact(item); setDocumentInfo(info); setDraftOptions(info?.options ?? null); }
        if (active && info?.jobId && typeof getDocumentJob === 'function') {
          void getDocumentJob(info.jobId).then((job) => { if (active) setDocumentJob(job); }).catch(() => undefined);
        }
      })
      .catch((reason: unknown) => { if (active) setError(errorText(reason)); });
    return () => { active = false; };
  }, [artifactId]);

  useEffect(() => {
    if (typeof onDocumentProgress !== 'function') return;
    let unlisten: (() => void) | undefined;
    let unlistenError: (() => void) | undefined;
    void onDocumentProgress((progress) => {
      void getDocumentJob(progress.jobId).then((nextJob) => {
        if (!documentJobBelongs(nextJob, artifactId, documentInfo?.jobId)) return;
        setDocumentProgress(progress);
        setDocumentJob(nextJob);
        if (progress.phase === 'completed' || progress.phase === 'stopped') {
          onArtifactsChanged();
          void getDocumentInfo(artifactId).then((info) => { if (info) setDocumentInfo(info); }).catch(() => undefined);
        }
      }).catch(() => undefined);
    }).then((stop) => { unlisten = stop; }).catch(() => undefined);
    void onDocumentProgressError((failure) => {
      void getDocumentJob(failure.jobId).then((failedJob) => {
        if (!documentJobBelongs(failedJob, artifactId, documentInfo?.jobId)) return;
        setDocumentJob(failedJob);
        setError(failure.error);
      }).catch(() => undefined);
    }).then((stop) => { unlistenError = stop; }).catch(() => undefined);
    return () => { unlisten?.(); unlistenError?.(); };
  }, [artifactId, documentInfo?.jobId, onArtifactsChanged]);

  async function perform(kind: NonNullable<typeof busy>, action: () => Promise<void>) {
    setBusy(kind);
    setError(null);
    try {
      await action();
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(null);
    }
  }

  async function createRevision(change: DocumentChange) {
    await perform('revise', async () => {
      const next = await reviseDocument(artifactId, change);
      onArtifactsChanged();
      onSelect({ kind: 'artifact', artifactId: next.id, view: 'preview' });
    });
  }

  if (error && !artifact) return <p className="workbench-artifact-error" role="alert">{error}</p>;
  if (!artifact) return <p className="workbench-artifact-loading">Loading artifact data…</p>;
  const pdfPreviewId = artifact.kind === 'pdf'
    ? artifact.id
    : artifact.kind === 'docx'
      ? artifacts.find((candidate) =>
          candidate.kind === 'pdf'
          && candidate.skillId === artifact.skillId
          && candidate.messageId === artifact.messageId
        )?.id ?? null
      : null;
  return (
    <section className="workbench-artifact-viewer">
      <header>
        <div><span>{artifact.kind}</span><strong>{artifact.title}</strong></div>
        <nav aria-label="Artifact actions">
          <button type="button" title="Open" disabled={busy !== null} onClick={() => void perform('open', () => openArtifact(artifact.id))}><ExternalLink /></button>
          <button type="button" title="Save as" disabled={busy !== null} onClick={() => void perform('save', async () => { await saveArtifactAs(artifact.id); })}><Download /></button>
          <button type="button" title="Copy data" disabled={busy !== null} onClick={() => void perform('open', () => navigator.clipboard.writeText(artifactDatasetTsv(artifact)))}><Copy /></button>
          <button type="button" title="Regenerate" disabled={busy !== null} onClick={() => void perform('regenerate', async () => {
            const next = await regenerateArtifact(artifact.id);
            onArtifactsChanged();
            onSelect({ kind: 'artifact', artifactId: next.id, view: 'data' });
          })}><RotateCcw /></button>
          <button type="button" title="Archive" disabled={busy !== null} onClick={() => void perform('delete', async () => {
            if (!window.confirm(`Archive “${artifact.title}”? The output and its files stay in local history.`)) return;
            await deleteArtifact(artifact.id);
            onSelect(null);
            onArtifactsChanged();
          })}><Archive /></button>
        </nav>
      </header>
      {error && <p className="workbench-artifact-error" role="alert">{error}</p>}
      {documentInfo && draftOptions && (
        <DocumentStudio
          artifact={artifact}
          info={documentInfo}
          options={draftOptions}
          busy={busy !== null}
          job={documentJob}
          progress={documentProgress}
          jobError={error}
          onOptions={setDraftOptions}
          onRevise={(change) => void createRevision(change)}
          onRefresh={() => void perform('refresh', async () => {
            const next = await refreshDocument(artifactId);
            onArtifactsChanged();
            onSelect({ kind: 'artifact', artifactId: next.id, view: 'preview' });
          })}
          onVersion={(versionArtifactId) => onSelect({ kind: 'artifact', artifactId: versionArtifactId, view: 'preview' })}
          onStop={(jobId) => void cancelDocumentJob(jobId).then((stopped) => {
            setDocumentJob(stopped);
            setDocumentProgress((current) => ({
              jobId,
              phase: stopped.state === 'cancelled' ? 'stopped' : 'stopping',
              done: current?.done ?? 0,
              total: current?.total ?? 0,
              nodeId: current?.nodeId ?? null,
              etaSeconds: 0,
            }));
          }).catch((reason: unknown) => setError(errorText(reason)))}
          onCreate={(request) => void perform('report', async () => {
            const result = await createDocumentReport(artifactId, request);
            onArtifactsChanged();
            const next = result.artifacts[0];
            if (next) onSelect({ kind: 'artifact', artifactId: next.id, view: 'preview' });
          })}
        />
      )}
      <nav className="workbench-artifact-tabs" aria-label="Artifact view">
        <button type="button" className={view === 'preview' ? 'active' : undefined} onClick={() => onSelect({ kind: 'artifact', artifactId, view: 'preview' })}>Preview</button>
        <button type="button" className={view === 'data' ? 'active' : undefined} onClick={() => onSelect({ kind: 'artifact', artifactId, view: 'data' })}>Data</button>
      </nav>
      {view === 'preview' && pdfPreviewId && (
        <Suspense fallback={<p className="artifact-preview-empty">Loading PDF preview…</p>}>
          <PdfArtifactViewer artifactId={pdfPreviewId} />
        </Suspense>
      )}
      {view === 'preview' && artifact.kind === 'markdown' && <MarkdownArtifactViewer artifactId={artifact.id} />}
      {view === 'preview' && artifact.kind === 'xlsx' && (
        <XlsxArtifactViewer dataset={artifact.dataset} onEvidence={(cardId) => onSelect({ kind: 'card', cardId })} />
      )}
      {view === 'preview' && (artifact.kind === 'png' || artifact.kind === 'svg') && (
        <ImageArtifactViewer artifactId={artifact.id} kind={artifact.kind} title={artifact.title} />
      )}
      {view === 'preview' && !pdfPreviewId && !['markdown', 'png', 'svg', 'xlsx'].includes(artifact.kind) && (
        <p className="workbench-methodology">A visual preview is not available for this format. Use the Data tab or Open the local file.</p>
      )}
      {view === 'data' && <>
        <p className="workbench-methodology">{artifact.dataset.methodology}</p>
        <div className="workbench-data-table-wrap">
          <table className="workbench-data-table">
            <thead><tr>{artifact.dataset.columns.map((column) => <th key={column.id}>{column.label}</th>)}</tr></thead>
            <tbody>
              {artifact.dataset.rows.map((row, rowIndex) => (
                <tr key={rowIndex}>
                  {row.map((cell, columnIndex) => (
                    <td key={`${rowIndex}-${columnIndex}`} className={cell.kind}>
                      <ArtifactCell value={cell} onSelect={onSelect} />
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        {artifact.dataset.gaps.length > 0 && (
          <section className="workbench-data-gaps"><strong>Data gaps</strong>{artifact.dataset.gaps.map((gap) => <p key={`${gap.key}:${gap.reason}`}><span>{gap.key}</span>{gap.reason}</p>)}</section>
        )}
      </>}
    </section>
  );
}

const documentTemplates: DocumentTemplateId[] = [
  'integrity_review', 'investment_memo', 'credit_memo', 'ic_paper', 'company_brief',
  'portfolio_one_pager', 'surveillance_report', 'red_flag_checklist', 'check_report',
  'market_brief', 'board_deck', 'data_appendix',
];
const documentFormats: ArtifactKind[] = ['pdf', 'docx', 'xlsx', 'pptx', 'markdown'];

function DocumentStudio({ artifact, info, options, busy, job, progress, jobError, onOptions, onRevise, onRefresh, onVersion, onStop, onCreate }: {
  artifact: Artifact;
  info: DocumentArtifactInfo;
  options: DocumentOptions;
  busy: boolean;
  job: DocumentJobInfo | null;
  progress: DocumentProgress | null;
  jobError: string | null;
  onOptions: (options: DocumentOptions) => void;
  onRevise: (change: DocumentChange) => void;
  onRefresh: () => void;
  onVersion: (artifactId: string) => void;
  onStop: (jobId: string) => void;
  onCreate: (request: DocumentRequestInput) => void;
}) {
  const [reportTemplate, setReportTemplate] = useState<DocumentTemplateId>('integrity_review');
  const [reportDepth, setReportDepth] = useState<DocumentOptions['depth']>('full');
  const [reportFormats, setReportFormats] = useState<ArtifactKind[]>(['pdf']);
  const [outline, setOutline] = useState<DocumentPlanInfo | null>(null);
  const [paragraphDiff, setParagraphDiff] = useState<DocumentParagraphDiff | null>(null);
  const [versionsOpen, setVersionsOpen] = useState(false);
  useEffect(() => {
    let active = true;
    setOutline(null);
    planDocument(artifact.id, reportTemplate, reportDepth)
      .then((plan) => { if (active) setOutline(plan); })
      .catch(() => { if (active) setOutline(null); });
    return () => { active = false; };
  }, [artifact.id, reportTemplate, reportDepth]);
  useEffect(() => {
    if (!job?.artifactV2 || info.versions.length < 2) return;
    const ordered = [...info.versions].sort((left, right) => left.version - right.version);
    const first = ordered[0];
    const last = ordered.at(-1);
    if (!first || !last || first.artifactId === last.artifactId) return;
    let active = true;
    void getDocumentParagraphDiff(first.artifactId, last.artifactId).then((diff) => {
      if (!active) return;
      setParagraphDiff(diff);
      setVersionsOpen(true);
    }).catch(() => undefined);
    return () => { active = false; };
  }, [info.versions, job?.artifactV2]);
  return <section className="document-studio" aria-label="Document studio">
    <div className="document-studio-layout">
    <aside className="document-outline-sidebar" aria-label="Document outline">
      <header><strong>Outline</strong><small>{info.sections.length} sections</small></header>
      <ol>{info.sections.map((section) => <li key={section.id} data-state={section.state}><button type="button" disabled={busy} onClick={() => onRevise({ change: 'refresh_section', nodeId: section.id })}><span>{section.number} {section.title}</span><small>{displayLabel(section.origin)} · {displayLabel(section.state)}</small></button>{section.enrichable && <button type="button" disabled={busy || job?.state === 'enriching'} title={`Improve wording in ${section.title}`} onClick={() => onRevise({ change: 'enrich_wording', nodeId: section.id })}>Improve</button>}</li>)}</ol>
    </aside>
    <div className="document-studio-controls">
    <div className="document-studio-row">
      <label>Template<select value={info.template} disabled={busy} onChange={(event) => onRevise({ change: 'switch_template', template: event.target.value as DocumentTemplateId })}>{documentTemplates.map((template) => <option key={template} value={template}>{displayLabel(template)}</option>)}</select></label>
      <div className="document-format-buttons" aria-label="Export format">{documentFormats.map((kind) => <button type="button" key={kind} className={kind === artifact.kind ? 'active' : undefined} disabled={busy || kind === artifact.kind} onClick={() => onRevise({ change: 'export', kind })}>{kind}</button>)}</div>
    </div>
    <details>
      <summary>Document options</summary>
      <div className="document-option-grid">
        <label>Paper<select value={options.paper} onChange={(event) => onOptions({ ...options, paper: event.target.value as DocumentOptions['paper'] })}><option value="a4">A4</option><option value="letter">Letter</option></select></label>
        <label>Language<select value={options.language} onChange={(event) => onOptions({ ...options, language: event.target.value as DocumentOptions['language'] })}><option value="en">English</option><option value="ar">Arabic</option><option value="bilingual">Bilingual</option></select></label>
        <label>Deck theme<select value={options.deckTheme} onChange={(event) => onOptions({ ...options, deckTheme: event.target.value as DocumentOptions['deckTheme'] })}><option value="light">Light</option><option value="dark">Dark</option></select></label>
        <label>Depth<select value={options.depth} onChange={(event) => onOptions({ ...options, depth: event.target.value as DocumentOptions['depth'] })}><option value="brief">Brief</option><option value="standard">Standard</option><option value="full">Full</option><option value="exhaustive">Exhaustive</option></select></label>
        <label className="document-classification">Classification<input value={options.classification} onChange={(event) => onOptions({ ...options, classification: event.target.value })} /></label>
        <label className="document-option-check"><input type="checkbox" checked={options.includeAppendix} onChange={(event) => onOptions({ ...options, includeAppendix: event.target.checked })} /> Include appendix</label>
      </div>
      <div className="document-studio-actions"><button type="button" disabled={busy} onClick={() => onRevise({ change: 'set_options', options })}><RotateCcw />Re-render</button><button type="button" disabled={busy} onClick={onRefresh}><RefreshCw />Refresh data</button>{info.sections.some((section) => section.enrichable) && <button type="button" disabled={busy || job?.state === 'enriching'} title="Requires a configured, ready model" onClick={() => onRevise({ change: 'enrich_wording', nodeId: null })}>Improve all wording</button>}</div>
    </details>
    <div className="document-verification-line">{info.pageCount ?? '—'} pages · {info.citationCount} citations · {info.claimsDropped} dropped · {info.openQuestions} open questions</div>
    {info.versions.length > 1 && <details className="document-versions" open={versionsOpen} onToggle={(event) => setVersionsOpen(event.currentTarget.open)}><summary>Versions · {info.versions.length}</summary><ol>{info.versions.map((version) => <li key={version.artifactId}><button type="button" className={version.artifactId === artifact.id ? 'active' : undefined} onClick={() => onVersion(version.artifactId)}><span>v{version.version} · {displayLabel(version.template)} · {version.kind.toUpperCase()}</span><small>{new Date(version.createdAt).toLocaleString()} · {version.valuesChanged} values changed</small></button></li>)}</ol><button type="button" onClick={() => {
      const ordered = [...info.versions].sort((left, right) => left.version - right.version);
      const first = ordered[0]; const last = ordered.at(-1);
      if (first && last && first.artifactId !== last.artifactId) void getDocumentParagraphDiff(first.artifactId, last.artifactId).then((diff) => { setParagraphDiff(diff); setVersionsOpen(true); });
    }}>Compare deterministic and enriched wording</button>{paragraphDiff && <section className="document-paragraph-diff" aria-label="Document wording changes"><strong>{paragraphDiff.changes.length} changed paragraphs · {paragraphDiff.valuesChanged} values changed</strong>{paragraphDiff.changes.length === 0 ? <p>No verified wording changed.</p> : <ol>{paragraphDiff.changes.map((change) => <li key={change.slotId}><small>{change.section}</small><del>{change.before}</del><ins>{change.after}</ins></li>)}</ol>}</section>}</details>}
    {info.compositionNotes.length > 0 && <details className="document-composition-notes"><summary>Composition notes · {info.compositionNotes.length}</summary><ul>{info.compositionNotes.map((note) => <li key={note}>{note}</li>)}</ul></details>}
    {(job || progress) && <DocumentJobPanel job={job} progress={progress} error={jobError} onStop={onStop} />}
    <details className="document-report-builder">
      <summary>Create detailed report</summary>
      <div className="document-option-grid">
        <label>Template<select value={reportTemplate} onChange={(event) => setReportTemplate(event.target.value as DocumentTemplateId)}>{documentTemplates.map((template) => <option key={template} value={template}>{displayLabel(template)}</option>)}</select></label>
        <label>Depth<select value={reportDepth} onChange={(event) => setReportDepth(event.target.value as DocumentOptions['depth'])}><option value="brief">Brief</option><option value="standard">Standard</option><option value="full">Full</option><option value="exhaustive">Exhaustive</option></select></label>
      </div>
      <fieldset className="document-report-formats"><legend>Formats</legend>{documentFormats.map((kind) => <label key={kind}><input type="checkbox" checked={reportFormats.includes(kind)} onChange={(event) => setReportFormats((current) => event.target.checked ? [...current, kind] : current.filter((item) => item !== kind))} />{kind.toUpperCase()}</label>)}</fieldset>
      {outline && <div className="document-outline-preview"><strong>Outline · {outline.estimatedPagesMin}–{outline.estimatedPagesMax} pages</strong><small>{outline.ready} ready · {outline.partial} partial · {outline.stub} stubs</small><OutlineNodes nodes={outline.nodes} /></div>}
      <button type="button" className="document-create-button" disabled={busy || reportFormats.length === 0 || outline === null} onClick={() => onCreate({ template: reportTemplate, scope: { kind: 'artifact', artifactId: artifact.id }, depth: reportDepth, formats: reportFormats, options: { ...options, depth: reportDepth }, improveWording: false })}>Create deterministic report</button>
    </details>
    </div>
    </div>
  </section>;
}

const documentPhases = ['plan', 'produce', 'interpret', 'realise', 'synthesise', 'assemble', 'qa', 'render'] as const;

export function DocumentJobPanel({ job, progress, error = null, onStop }: { job: DocumentJobInfo | null; progress: DocumentProgress | null; error?: string | null; onStop: (jobId: string) => void }) {
  const done = progress?.done ?? (job?.state === 'completed' ? 8 : 0);
  const total = progress?.total ?? 8;
  const phase = progress?.phase ?? job?.phase ?? job?.state ?? 'planned';
  const enrichmentPhase = phase === 'enrich' || phase === 'stopping' || phase === 'stopped';
  return <section className="document-job-panel" aria-label="Document job">
    <header><div><strong>Document job</strong><small>{displayLabel(phase)} · {done}/{total} {enrichmentPhase ? 'slots' : 'phases'}</small></div><span>{phase === 'stopping' ? 'Stopping' : job?.state ? displayLabel(job.state) : 'Running'}</span>{job?.state === 'enriching' && phase !== 'stopping' && <button type="button" onClick={() => onStop(job.id)}>Stop</button>}</header>
    <div className="document-job-meter"><i style={{ width: `${Math.min(100, (done / Math.max(1, total)) * 100)}%` }} /></div>
    {enrichmentPhase
      ? <div className="document-job-phases"><span data-active={phase === 'enrich' || phase === 'stopping'}>{done}/{total} wording slots verified{progress?.etaSeconds != null && progress.etaSeconds > 0 ? ` · about ${Math.ceil(progress.etaSeconds / 60)} min remaining` : ''}</span></div>
      : <div className="document-job-phases">{documentPhases.map((item, index) => <span key={item} data-complete={index < done} data-active={item === phase}>{index < done ? '✓' : index + 1} {displayLabel(item)}</span>)}</div>}
    {job?.artifactV1 && <small>Deterministic draft delivered · artifact {job.artifactV1.slice(0, 8)}</small>}
    {(error || job?.state === 'failed') && <details className="document-job-log"><summary>View failure log</summary><pre>{error ?? 'The document job failed without a recorded diagnostic.'}</pre></details>}
  </section>;
}

function OutlineNodes({ nodes }: { nodes: DocumentPlanInfo['nodes'] }) {
  return <ol>{nodes.map((node) => <li key={node.id} data-state={node.state}><span>{node.state === 'ready' ? '✓' : node.state === 'partial' ? '◐' : '○'} {node.number} {node.title}</span>{node.state !== 'ready' && <small>{node.wouldContain}</small>}{node.children.length > 0 && <OutlineNodes nodes={node.children} />}</li>)}</ol>;
}

function displayLabel(value: string) {
  return value.replaceAll('_', ' ').replace(/\b\w/g, (character) => character.toUpperCase());
}

function documentJobBelongs(job: DocumentJobInfo, artifactId: string, currentJobId?: string | null) {
  return job.id === currentJobId
    || job.artifactV1 === artifactId
    || (job.scope.kind === 'artifact' && job.scope.artifactId === artifactId);
}

function ArtifactCell({ value, onSelect }: { value: CellValue; onSelect: (selection: WorkbenchSelection | null) => void }) {
  if (value.kind === 'exact') {
    return value.cardId
      ? <button type="button" onClick={() => onSelect({ kind: 'card', cardId: value.cardId! })}>{value.value}</button>
      : <>{value.value}</>;
  }
  if (value.kind === 'derived') return <span title={value.expression}>{value.value}</span>;
  if (value.kind === 'missing') return <span title={value.reason}>Missing · {value.reason}</span>;
  return <>{value.value}</>;
}

function artifactDatasetTsv(artifact: Artifact) {
  const header = artifact.dataset.columns.map((column) => column.label).join('\t');
  const rows = artifact.dataset.rows.map((row) => row.map(artifactCellValue).join('\t'));
  return [header, ...rows].join('\n');
}

function artifactCellValue(value: CellValue) {
  return value.kind === 'missing' ? value.reason : value.value;
}

function formatArtifactBytes(value: number) {
  if (value < 1_024) return `${value} B`;
  if (value < 1_048_576) return `${Math.round(value / 1_024)} KB`;
  return `${(value / 1_048_576).toFixed(1)} MB`;
}

function errorText(reason: unknown) {
  return reason instanceof Error ? reason.message : String(reason);
}
