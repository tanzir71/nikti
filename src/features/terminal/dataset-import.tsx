import { FileSpreadsheet, LoaderCircle } from 'lucide-react';
import { type ChangeEvent, useEffect, useRef, useState } from 'react';
import type { ThreadSummary } from '@contracts/index';
import type { CommandPreview } from '@/lib/commands';
import { importAnalystCsv, parseTerminalCommand } from '@/lib/ipc';
import { errorMessage } from '@/features/shared/utils';

const MAX_DATASET_BYTES = 128 * 1024;

interface DatasetImportProps {
  thread: ThreadSummary;
  onEntry: (
    input: string,
    preview: CommandPreview,
    enteredAt: number,
  ) => Promise<void>;
}

export function DatasetImport({ thread, onEntry }: DatasetImportProps) {
  const [importing, setImporting] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const currentThreadId = useRef(thread.id);

  useEffect(() => {
    currentThreadId.current = thread.id;
    setImporting(false);
    setNotice(null);
    setError(null);
  }, [thread.id]);

  async function selectFile(event: ChangeEvent<HTMLInputElement>) {
    const input = event.currentTarget;
    const file = input.files?.[0];
    input.value = '';
    if (!file || importing) return;
    const destinationThreadId = thread.id;
    setNotice(null);
    setError(null);
    if (!file.name.toLocaleLowerCase().endsWith('.csv')) {
      setError('Choose a CSV file.');
      return;
    }
    if (file.size < 1 || file.size > MAX_DATASET_BYTES) {
      setError('Analyst CSVs must contain 1 byte to 128 KiB.');
      return;
    }
    setImporting(true);
    try {
      const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      if (currentThreadId.current !== destinationThreadId) return;
      const imported = await importAnalystCsv(destinationThreadId, file.name, bytes);
      if (currentThreadId.current !== destinationThreadId) return;
      const parsed = await parseTerminalCommand(imported.command);
      if (currentThreadId.current !== destinationThreadId) return;
      const preview: CommandPreview = {
        command: parsed.canonicalText,
        translated: false,
        mode: 'command',
      };
      await onEntry(imported.command, preview, performance.now());
      if (currentThreadId.current === destinationThreadId) {
        setNotice(`${imported.fileName} · ${imported.rows} records · ${imported.columns} columns`);
      }
    } catch (importError) {
      if (currentThreadId.current === destinationThreadId) {
        setError(errorMessage(importError));
      }
    } finally {
      if (currentThreadId.current === destinationThreadId) setImporting(false);
    }
  }

  return (
    <div className="dataset-import">
      <label className={importing ? 'quiet-button disabled' : 'quiet-button'}>
        {importing ? <LoaderCircle aria-hidden="true" /> : <FileSpreadsheet aria-hidden="true" />}
        <span>{importing ? 'Importing CSV…' : 'Import analyst CSV'}</span>
        <input
          type="file"
          accept=".csv,text/csv"
          aria-label="Import analyst CSV"
          disabled={importing}
          onChange={(event) => void selectFile(event)}
        />
      </label>
      <small>Exact source values · 128 KiB · 1,000 rows · 50 columns</small>
      {notice ? <span role="status">{notice}</span> : null}
      {error ? <span className="dataset-import-error" role="alert">{error}</span> : null}
    </div>
  );
}
