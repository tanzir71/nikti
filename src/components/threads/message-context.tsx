import { useEffect, useState } from 'react';
import type { FetchReport, MessageContextDetails } from '@contracts/index';

import { getMessageContext, isDesktopRuntime } from '@/lib/ipc';
import { InterpretationBar, ReceiptList } from '@/ui';

export function CarriedContextLine({ messageId }: { messageId: string }) {
  const details = useMessageContext(messageId);
  const carried = details?.resolution?.carried ?? [];
  if (carried.length === 0) return null;
  return <small className="carried-context-line">+ {carried.map((slot) => slot.value).join(' · ')} · from earlier</small>;
}

export function RequestContextDetails({ messageId, report }: { messageId: string; report?: FetchReport }) {
  const details = useMessageContext(messageId);
  const trace = details?.trace;
  const resolution = details?.resolution;
  if (!report && !trace && !resolution) return null;
  return <details className="response-details request-context-details">
    <summary>Request and source details</summary>
    {resolution && <div className="context-trace-section"><strong>Resolved request</strong><p>{resolution.standalone}</p>{resolution.carried.length > 0 && <small>Carried: {resolution.carried.map((slot) => `${slot.kind} ${slot.value}`).join(' · ')}</small>}</div>}
    {trace && <div className="context-trace-section"><strong>{trace.promptId} · v{trace.promptVersion}</strong><small>{trace.counted} of {trace.budget} estimated tokens</small><ul>{trace.blocks.map((block) => <li key={block.kind}><span>{block.kind.replaceAll('_', ' ')}</span><em>{block.kept} kept{block.dropped > 0 ? ` · ${block.dropped} dropped` : ''} · {block.tokens} tokens</em></li>)}</ul></div>}
    {report && <><InterpretationBar frame={report.frame} /><ReceiptList receipts={report.receipts} /></>}
  </details>;
}

function useMessageContext(messageId: string) {
  const [details, setDetails] = useState<MessageContextDetails | null>(null);
  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let active = true;
    void getMessageContext(messageId).then((value) => { if (active) setDetails(value); }).catch(() => { if (active) setDetails(null); });
    return () => { active = false; };
  }, [messageId]);
  return details;
}
