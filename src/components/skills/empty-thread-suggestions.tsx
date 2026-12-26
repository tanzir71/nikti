import { ArrowRight } from 'lucide-react';
import { useEffect, useState } from 'react';
import type { SkillManifest, ThreadKind } from '@contracts/index';

import { isDesktopRuntime, listSkills } from '@/lib/ipc';

const SUGGESTED_SKILLS: Record<ThreadKind, string[]> = {
  surveillance: ['red_flag_checklist', 'coverage_report', 'anomaly_timeline', 'concentration_analysis', 'related_party_map', 'blind_spot_report'],
  review: ['extract_matrix', 'summarize_filing', 'filing_diff', 'extract_financials', 'citation_audit', 'document_qa'],
  terminal: ['peer_comparison', 'ratio_analysis', 'trend_analysis', 'common_size', 'export_workbook', 'generate_chart'],
  view: ['portfolio_one_pager', 'company_profile', 'saved_view', 'watchlist_monitor', 'batch_apply', 'generate_chart'],
};

export function EmptyThreadSuggestions({ kind, onRun }: { kind: ThreadKind; onRun: (skill: SkillManifest) => void }) {
  const [skills, setSkills] = useState<SkillManifest[]>([]);
  useEffect(() => {
    if (!isDesktopRuntime()) return;
    void listSkills().then(setSkills).catch(() => setSkills([]));
  }, []);
  const byId = new Map(skills.map((skill) => [skill.id, skill]));
  const suggestions = SUGGESTED_SKILLS[kind].map((id) => byId.get(id)).filter((skill): skill is SkillManifest => Boolean(skill));
  if (suggestions.length === 0) return null;
  return (
    <section className="empty-thread-skills" aria-label="Suggested skills">
      <span>Start with a skill</span>
      <div>{suggestions.map((skill) => (
        <button type="button" key={skill.id} onClick={() => onRun(skill)}>
          <span><strong>{skill.title}</strong><small>{skill.description}</small></span><ArrowRight />
        </button>
      ))}</div>
    </section>
  );
}
