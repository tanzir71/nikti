import type { ArtifactKind, DocumentDepth, DocumentLanguage, DocumentPaper, DocumentTemplateId, FollowUpAction } from '@contracts/index';
import { FileText, X } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';

import { useCompanyMentions } from '@/components/threads/company-mention-picker';
import type { DocumentPlanInfo, PlannedDocumentNode } from '@/lib/ipc';

export interface StartReportRequest {
  entityId: string | null;
  template: DocumentTemplateId;
  depth: DocumentDepth;
  format: ArtifactKind;
  language: DocumentLanguage;
  paper: DocumentPaper;
  classification: string;
  improveWording: boolean;
  peerIds: string[];
  periodStart: string | null;
  periodEnd: string | null;
}
export function CreateReportDialog({ entityId, modelReady = false, onClose, onConfirm, onPlan }: {
  entityId: string | null;
  modelReady?: boolean;
  onClose: () => void;
  onConfirm: (request: StartReportRequest) => void;
  onPlan?: (request: StartReportRequest) => Promise<DocumentPlanInfo>;
}) {
  const [template, setTemplate] = useState<DocumentTemplateId>('integrity_review');
  const [depth, setDepth] = useState<DocumentDepth>('full');
  const [company, setCompany] = useState(entityId ?? '');
  const [selectedEntityId, setSelectedEntityId] = useState(entityId);
  const [format, setFormat] = useState<ArtifactKind>('pdf');
  const [language, setLanguage] = useState<DocumentLanguage>('en');
  const [paper, setPaper] = useState<DocumentPaper>('a4');
  const [classification, setClassification] = useState('Internal');
  const [improveWording, setImproveWording] = useState(false);
  const [peerInput, setPeerInput] = useState('');
  const [peers, setPeers] = useState<Array<{ id: string; name: string }>>([]);
  const [periodStart, setPeriodStart] = useState('');
  const [periodEnd, setPeriodEnd] = useState('');
  const [plan, setPlan] = useState<DocumentPlanInfo | null>(null);
  const mention = useCompanyMentions(company, entity => {
    setCompany(`@${entity.name}`);
    setSelectedEntityId(entity.id);
  });
  const peerMention = useCompanyMentions(peerInput, entity => {
    setPeers(current => current.some(peer => peer.id === entity.id) ? current : [...current, entity]);
    setPeerInput('');
  });
  useEffect(() => {
    if (!onPlan) { setPlan(null); return; }
    let active = true;
    void onPlan(currentRequest()).then((next) => { if (active) setPlan(next); }).catch(() => { if (active) setPlan(null); });
    return () => { active = false; };
  }, [classification, company, depth, format, improveWording, language, onPlan, paper, peers, periodEnd, periodStart, selectedEntityId, template]);
  const pages = useMemo(() => {
    if (depth === 'brief') return '1–4 pages';
    if (depth === 'standard') return '8–16 pages';
    if (depth === 'full') return '20–40 pages';
    return '35–70 pages';
  }, [depth]);
  const enrichmentMinutes = useMemo(() => {
    const count = plan ? countSlots(plan.nodes) : 15;
    return Math.max(1, Math.ceil((count * 35) / 60));
  }, [plan]);

  return (
    <div className="dialog-backdrop" role="presentation" onMouseDown={(event) => { if (event.target === event.currentTarget) onClose(); }}>
      <section className="dialog create-report-dialog" role="dialog" aria-modal="true" aria-labelledby="create-report-title">
        <button className="dialog-close" type="button" onClick={onClose} aria-label="Close report builder"><X /></button>
        <span className="dialog-mark"><FileText /></span>
        <h2 id="create-report-title">Create report</h2>
        <p>Plan first, then create a deterministic draft from verified evidence.</p>
        <div className="create-report-fields">
          <label className="create-report-company">Company
            <input {...mention.field} value={company} onKeyDown={mention.keyDown}
              onChange={event => {
                mention.track(event);
                setCompany(event.target.value);
                setSelectedEntityId(null);
              }} placeholder="Type @ to choose a company" />
            {mention.picker}
          </label>
          <label>Template<select value={template} onChange={(event) => setTemplate(event.target.value as DocumentTemplateId)}><option value="integrity_review">Integrity review</option><option value="investment_memo">Investment memo</option><option value="credit_memo">Credit memo</option><option value="ic_paper">IC paper</option><option value="company_brief">Company brief</option><option value="portfolio_one_pager">Portfolio one-pager</option><option value="surveillance_report">Surveillance report</option><option value="red_flag_checklist">Red-flag checklist</option><option value="check_report">Check report</option><option value="market_brief">Market brief</option><option value="board_deck">Board deck</option><option value="data_appendix">Data appendix</option></select></label>
          <label>Depth<select value={depth} onChange={(event) => setDepth(event.target.value as DocumentDepth)}><option value="brief">Brief</option><option value="standard">Standard</option><option value="full">Full</option><option value="exhaustive">Exhaustive</option></select></label>
        </div>
        <p className="create-report-summary">{plan ? `${plan.nodes.length} sections · ${plan.stub} not available · about ${plan.estimatedPagesMin}–${plan.estimatedPagesMax} pages` : `11 sections · ${company ? 'scope ready' : 'company not selected'} · about ${pages.replace(' pages', '')} pages`}</p>
        <details className="create-report-options">
          <summary>Options</summary>
          <div className="create-report-fields">
            <label>Format<select value={format} onChange={(event) => setFormat(event.target.value as ArtifactKind)}><option value="pdf">PDF</option><option value="docx">DOCX</option><option value="xlsx">XLSX</option><option value="pptx">PPTX</option><option value="markdown">Markdown</option></select></label>
            <label>Language<select value={language} onChange={(event) => setLanguage(event.target.value as DocumentLanguage)}><option value="en">English</option><option value="ar">Arabic</option><option value="bilingual">Bilingual</option></select></label>
            <label>Paper<select value={paper} onChange={(event) => setPaper(event.target.value as DocumentPaper)}><option value="a4">A4</option><option value="letter">Letter</option></select></label>
            <label>Classification<input value={classification} onChange={(event) => setClassification(event.target.value)} /></label>
            <label className="create-report-company">Peers
              <input {...peerMention.field} value={peerInput} onKeyDown={peerMention.keyDown}
                onChange={event => {
                  peerMention.track(event);
                  setPeerInput(event.target.value);
                }} placeholder="Type @ to add peers" />
              {peerMention.picker}
              {peers.length > 0 && <span className="create-report-peer-list">{peers.map((peer) => <button key={peer.id} type="button" onClick={() => setPeers((current) => current.filter((item) => item.id !== peer.id))}>{peer.name} ×</button>)}</span>}
            </label>
            <fieldset className="create-report-periods"><legend>Period range</legend><label>From<input value={periodStart} onChange={(event) => setPeriodStart(event.target.value)} placeholder="FY2022" /></label><label>To<input value={periodEnd} onChange={(event) => setPeriodEnd(event.target.value)} placeholder="FY2024" /></label></fieldset>
            <label className="create-report-check" title={modelReady ? 'Runs after the deterministic draft; every slot is verified before it is accepted.' : 'Needs a configured, ready model. The deterministic report remains available.'}><input type="checkbox" checked={improveWording} disabled={!modelReady} onChange={(event) => setImproveWording(event.target.checked)} />Improve wording with the model · {modelReady ? `about ${enrichmentMinutes} min` : 'model not ready'}</label>
          </div>
        </details>
        <details className="create-report-outline" open={(plan?.stub ?? 0) > 0 || !company}>
          <summary>Show outline · {plan ? `${plan.estimatedPagesMin}–${plan.estimatedPagesMax} pages` : pages}</summary>
          {plan ? <PlanNodeList nodes={plan.nodes} /> : <ol>
            <li><span>✓</span><span>Scope and key figures</span></li>
            <li><span>◐</span><span>Deterministic analysis and findings</span></li>
            <li><span>○</span><span>Gaps and unlock actions shown before creation</span></li>
            <li><span>✓</span><span>Sources and methodology</span></li>
          </ol>}
        </details>
        <footer className="create-report-actions"><button type="button" onClick={onClose}>Cancel</button><button type="button" onClick={() => onConfirm(currentRequest())}>Create</button></footer>
      </section>
    </div>
  );

  function currentRequest(): StartReportRequest {
    return { entityId: selectedEntityId ?? (company.trim().replace(/^@/u, '') || null), template, depth, format, language, paper, classification, improveWording, peerIds: peers.map((peer) => peer.id), periodStart: periodStart.trim() || null, periodEnd: periodEnd.trim() || null };
  }
}
function countSlots(nodes: PlannedDocumentNode[]): number {
  return nodes.reduce(
    (total, node) => total + (node.state === 'stub' ? 0 : node.slotCount) + countSlots(node.children),
    0,
  );
}

function PlanNodeList({ nodes }: { nodes: PlannedDocumentNode[] }) {
  return <ol>{nodes.map((node) => <li key={node.id}>
    <span>{node.state === 'ready' ? '✓' : node.state === 'partial' ? '◐' : '○'}</span>
    <span>{node.number} {node.title}{node.unlock && <small>{unlockLabel(node.unlock)}</small>}{node.children.length > 0 && <PlanNodeList nodes={node.children} />}</span>
  </li>)}</ol>;
}

function unlockLabel(action: FollowUpAction) {
  if (action.kind === 'ask') return action.text;
  if (action.kind === 'next') {
    if (action.action.action === 'attach_filing') return 'Attach the missing filing';
    if (action.action.action === 'import_workbook') return 'Import a workbook with the missing figures';
    if (action.action.action === 'enable_source') return 'Turn on the required public source';
    if (action.action.action === 'rephrase') return action.action.suggestion;
    return 'Complete the suggested unlock action';
  }
  if (action.kind === 'open') return 'Open the required setup surface';
  if (action.kind === 'run_skill') return action.request;
  return 'Complete the suggested unlock action';
}
