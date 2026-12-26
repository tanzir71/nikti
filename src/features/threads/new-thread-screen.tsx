import { ArrowRight, Check, Command, Download, FileSpreadsheet, FileSearch, ShieldCheck, Upload } from 'lucide-react';
import { type FormEvent, useEffect, useState } from 'react';
import type { ImportedPdf, ImportedWorkbook, NewThreadInput, ThreadKind, WorkbookEntity } from '@contracts/index';
import { importLocalPdf, importManualPortfolioEntities, importPortfolioWorkbook, importAliasTableFile, isDesktopRuntime, onIndexProgress, saveAliasTableFile, type IndexProgress } from '@/lib/ipc';
import { extractPdfText } from '@/lib/pdf';
import { errorMessage } from '@/features/shared/utils';

export function NewThreadScreen({
  onCreate,
  onCancel,
}: {
  onCreate: (input: NewThreadInput) => Promise<void>;
  onCancel: () => void;
}) {
  const [title, setTitle] = useState('');
  const [scope, setScope] = useState('');
  const [period, setPeriod] = useState('');
  const [kind, setKind] = useState<ThreadKind>('surveillance');
  const [submitting, setSubmitting] = useState(false);
  const [importing, setImporting] = useState(false);
  const [imported, setImported] = useState<ImportedWorkbook | null>(null);
  const [manualNames, setManualNames] = useState('');
  const [manualEntities, setManualEntities] = useState<WorkbookEntity[]>([]);
  const [manualImporting, setManualImporting] = useState(false);
  const [pdfCompanyId, setPdfCompanyId] = useState('');
  const [pdfImporting, setPdfImporting] = useState(false);
  const [indexProgress, setIndexProgress] = useState<IndexProgress | null>(null);
  const [importedPdfs, setImportedPdfs] = useState<Array<{ fileName: string; result: ImportedPdf }>>([]);
  const [importError, setImportError] = useState<string | null>(null);
  const [aliasBusy, setAliasBusy] = useState(false);
  const [aliasStatus, setAliasStatus] = useState<string | null>(null);
  const portfolioEntities = imported?.portfolio.entities ?? manualEntities;

  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    onIndexProgress((progress) => { if (active) setIndexProgress(progress); })
      .then((cleanup) => {
        if (active) unlisten = cleanup;
        else cleanup();
      })
      .catch(() => undefined);
    return () => { active = false; unlisten?.(); };
  }, []);

  async function importWorkbook(file: File) {
    setImporting(true);
    setImportError(null);
    try {
      const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      const result = await importPortfolioWorkbook(file.name, bytes);
      setImported(result);
      setManualEntities([]);
      setPdfCompanyId(result.portfolio.entities[0]?.id ?? '');
      setImportedPdfs([]);
      if (!scope.trim()) {
        setScope(file.name.replace(/\.xlsx$/i, ''));
      }
    } catch (error) {
      setImportError(errorMessage(error));
      setImported(null);
    } finally {
      setImporting(false);
    }
  }

  async function importManualEntities() {
    const names = manualNames
      .split(/\r?\n/u)
      .map((name) => name.trim())
      .filter(Boolean);
    if (names.length === 0) {
      setImportError('Enter at least one company name, one per line.');
      return;
    }
    setManualImporting(true);
    setImportError(null);
    try {
      const entities = await importManualPortfolioEntities(names);
      setManualEntities(entities);
      setImported(null);
      setPdfCompanyId(entities[0]?.id ?? '');
      setImportedPdfs([]);
      if (!scope.trim()) setScope('Manual portfolio');
    } catch (error) {
      setImportError(errorMessage(error));
    } finally {
      setManualImporting(false);
    }
  }

  async function importPdf(file: File) {
    if (!pdfCompanyId) {
      setImportError('Choose the company this evidence document belongs to.');
      return;
    }
    setPdfImporting(true);
    setIndexProgress(null);
    setImportError(null);
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      const extraction = /\.docx$/iu.test(file.name)
        ? { pageCount: 0, chunks: [] }
        : await extractPdfText(bytes);
      const result = await importLocalPdf(
        file.name,
        pdfCompanyId,
        Array.from(bytes),
        extraction.pageCount,
        extraction.chunks,
      );
      setImportedPdfs((current) => [...current, { fileName: file.name, result }]);
    } catch (error) {
      setImportError(errorMessage(error));
    } finally {
      setPdfImporting(false);
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    try {
      await onCreate({ title, scope, period: period.trim() || null, kind });
    } finally {
      setSubmitting(false);
    }
  }

  async function importAliases() {
    setAliasBusy(true);
    setImportError(null);
    try {
      const count = await importAliasTableFile();
      if (count !== null) setAliasStatus(`Imported ${count} analyst-confirmed aliases.`);
    } catch (error) {
      setImportError(errorMessage(error));
    } finally {
      setAliasBusy(false);
    }
  }

  async function saveAliases() {
    setAliasBusy(true);
    setImportError(null);
    try {
      const path = await saveAliasTableFile();
      if (path) setAliasStatus(`Saved alias table to ${path}`);
    } catch (error) {
      setImportError(errorMessage(error));
    } finally {
      setAliasBusy(false);
    }
  }

  return (
    <div className="new-thread-screen">
      <div className="new-thread-intro">
        <span className="eyebrow">New thread</span>
        <h1>Start with a scope and a question.</h1>
        <p>
          Threads hold the live view, its run history, findings, evidence, and report receipts. You can change direction without opening another tool.
        </p>
      </div>
      <form className="new-thread-form" onSubmit={submit}>
        <label className="workbook-import">
          Portfolio workbook <span>Optional</span>
          <input
            type="file"
            accept=".xlsx,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
            disabled={importing || !isDesktopRuntime()}
            onChange={(event) => {
              const file = event.target.files?.[0];
              if (file) void importWorkbook(file);
            }}
          />
          <span className="workbook-drop-row">
            <FileSpreadsheet />
            <span>
              <strong>{importing ? 'Importing workbook…' : 'Choose an XLSX exposure book'}</strong>
              <small>Company is required; facts and counterparty exposure columns are optional.</small>
            </span>
          </span>
        </label>
        {imported && (
          <div className="workbook-import-result" role="status">
            <Check />
            <span>
              {imported.portfolio.entities.length} entities · {imported.portfolio.facts.length} facts ·{' '}
              {imported.portfolio.exposures.length} exposures from {imported.portfolio.sheet}
            </span>
          </div>
        )}
        <div className="manual-portfolio-entry">
          <label>
            Manual company list <span>Fallback</span>
            <textarea
              value={manualNames}
              maxLength={20_000}
              onChange={(event) => setManualNames(event.target.value)}
              placeholder={'Alpha Trading\nBeta Industries'}
            />
          </label>
          <button
            className="secondary-button"
            type="button"
            onClick={() => void importManualEntities()}
            disabled={manualImporting || !manualNames.trim() || !isDesktopRuntime()}
          >
            {manualImporting ? 'Adding…' : 'Add entities'}
          </button>
        </div>
        {manualEntities.length > 0 && (
          <div className="workbook-import-result" role="status">
            <Check /> <span>{manualEntities.length} manually entered portfolio entities</span>
          </div>
        )}
        {portfolioEntities.length > 0 && (
          <div className="pdf-import-group">
            <label>
              Evidence document company
              <select value={pdfCompanyId} onChange={(event) => setPdfCompanyId(event.target.value)}>
                {portfolioEntities.map((entity) => (
                  <option key={entity.id} value={entity.id}>{entity.name}</option>
                ))}
              </select>
            </label>
            <label className="workbook-import">
              Local evidence PDFs or DOCX <span>Optional</span>
              <input
                type="file"
                accept=".pdf,.docx,application/pdf,application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                disabled={pdfImporting || !pdfCompanyId || !isDesktopRuntime()}
                onChange={(event) => {
                  const file = event.target.files?.[0];
                  if (file) void importPdf(file);
                  event.currentTarget.value = '';
                }}
              />
              <span className="workbook-drop-row">
                <FileSearch />
                <span>
                  <strong>
                    {pdfImporting
                      ? indexProgress?.message ?? 'Extracting and indexing document…'
                      : 'Choose a source PDF or DOCX'}
                  </strong>
                  <small>Text extraction, storage, and search indexing stay on this device.</small>
                  {pdfImporting && indexProgress && indexProgress.total > 0 && (
                    <small>
                      {indexProgress.current} / {indexProgress.total} text sections indexed locally
                    </small>
                  )}
                </span>
              </span>
            </label>
            {importedPdfs.map(({ fileName, result }, index) => (
              <div className="workbook-import-result" role="status" key={`${result.documentId}:${index}`}>
                <Check />
                <span className="pdf-import-result-copy">
                  <span>{fileName} · {result.pageCount} {result.documentId.startsWith('local-docx:') ? 'text-view pages' : 'pages'} · {result.chunksIndexed} text sections indexed</span>
                  <small>{result.relationshipExtractionMessage}</small>
                </span>
              </div>
            ))}
          </div>
        )}
        <div className="alias-file-actions">
          <div>
            <strong>Entity alias table</strong>
            <span>Portable analyst merges survive reindexing and improve graph recall.</span>
          </div>
          <button type="button" onClick={() => void importAliases()} disabled={aliasBusy || !isDesktopRuntime()}>
            <Upload /> Import JSON
          </button>
          <button type="button" onClick={() => void saveAliases()} disabled={aliasBusy || !isDesktopRuntime()}>
            <Download /> Export JSON
          </button>
        </div>
        {aliasStatus && <div className="alias-file-status" role="status"><Check /> {aliasStatus}</div>}
        {importError && <p className="form-error">{importError}</p>}
        <label>
          Thread name
          <input autoFocus value={title} maxLength={120} onChange={(event) => setTitle(event.target.value)} placeholder="Receivables concentration watch" required />
        </label>
        <label>
          Portfolio or company scope
          <input value={scope} maxLength={160} onChange={(event) => setScope(event.target.value)} placeholder="Northern Portfolio" required />
        </label>
        <div className="form-row">
          <label>
            Starting view
            <select value={kind} onChange={(event) => setKind(event.target.value as ThreadKind)}>
              <option value="surveillance">Surveillance</option>
              <option value="review">Document review</option>
              <option value="terminal">Command analysis</option>
              <option value="view">Exploratory view</option>
            </select>
          </label>
          <label>
            Period <span>Optional</span>
            <input value={period} maxLength={80} onChange={(event) => setPeriod(event.target.value)} placeholder="Q3 2026" />
          </label>
        </div>
        <div className="new-thread-note">
          <ShieldCheck />
          <p><strong>Writes remain gated.</strong> Creating a thread does not call a model, fetch portfolio data, or change a source record.</p>
        </div>
        <div className="form-actions">
          <button className="secondary-button" type="button" onClick={onCancel}>Cancel</button>
          <button className="primary-button" type="submit" disabled={submitting || importing || manualImporting || pdfImporting || !title.trim() || !scope.trim()}>
            {submitting ? 'Creating…' : 'Create thread'} <ArrowRight />
          </button>
        </div>
      </form>
    </div>
  );
}
