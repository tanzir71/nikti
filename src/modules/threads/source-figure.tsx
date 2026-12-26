import { useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import type { EvidenceCard } from '@contracts/index';
import { exactEvidenceValue } from '@/components/threads/evidence-data';
import { ExplainDialog } from '@/modules/claims/explain';
import { useCitations } from './citations';
import { useMaterials } from './materials';

export function SourceFigure({
  card,
  children,
  onEvidence,
  className = 'source-figure',
}: {
  card: EvidenceCard;
  children: ReactNode;
  onEvidence?: (identity: string) => void;
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const citations = useCitations();
  const { openDocument } = useMaterials();
  const row = citations?.index.references.get(card);
  const assertion =
    card.kind === 'chunk'
      ? /^ledger:statement:[^:]+:(assertion\/.+)$/.exec(card.id)?.[1]
      : undefined;
  // A bridge may cite one filing for several derived contributions. Only
  // explain the original amount as reported, otherwise show its witness.
  const reported =
    card.kind === 'fact' &&
    typeof children === 'string' &&
    children === exactEvidenceValue(card);
  const citation =
    (reported || assertion) && card.sourceKind === 'local_document'
      ? card.citation
      : null;
  if (!citation && !onEvidence) return <span>{children}</span>;
  const mark = (active: boolean) => {
    if (row) citations?.highlight(active ? row.identity : null);
  };
  return (
    <>
      <button
        className={className}
        type="button"
        title={citation ? 'Explain this number' : 'Show cited source'}
        aria-haspopup={citation ? 'dialog' : undefined}
        onMouseEnter={() => mark(true)}
        onMouseLeave={() => mark(false)}
        onFocus={() => mark(true)}
        onBlur={() => mark(false)}
        onClick={() => {
          mark(false);
          if (citation) setOpen(true);
          else onEvidence?.(row?.identity ?? card.id);
        }}
      >
        {children}
      </button>
      {open &&
        citation &&
        createPortal(
          <ExplainDialog
            id={assertion ?? 'record/' + citation.backendRecordId}
            citation={citation}
            openDocument={openDocument}
            onClose={() => setOpen(false)}
          />,
          document.body,
        )}
    </>
  );
}
