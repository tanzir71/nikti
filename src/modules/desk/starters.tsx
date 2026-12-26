import {
  BadgeCheck,
  FileDiff,
  Flag,
  NotebookPen,
  PhoneCall,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import type { SkillManifest } from '@contracts/index';
import { isDesktopRuntime, listSkills } from '@/lib/ipc';

const starters = [
  {
    title: 'Verify a claim',
    icon: BadgeCheck,
    id: 'claim_check',
    prompt: 'Check this claim against the filing: ',
  },
  {
    title: 'Diff two filings',
    icon: FileDiff,
    id: 'filing_diff',
    prompt: 'Compare the two filings for ',
  },
  {
    title: 'Screen for red flags',
    icon: Flag,
    id: 'red_flag_checklist',
    prompt: 'Screen for red flags in ',
  },
  {
    title: 'Draft an investment memo',
    icon: NotebookPen,
    id: 'investment_memo',
    prompt: 'Draft an investment memo for ',
  },
  {
    title: 'Plan a verification call',
    icon: PhoneCall,
    id: 'call_plan',
    prompt: 'Draft questions for a verification call about ',
  },
];

export function Starters({
  onCompose,
  onSkill,
  onDraftCall,
  onVerify,
}: {
  onVerify?: (prompt: string) => void;
  onDraftCall?: () => void;
  onCompose: (prompt: string) => void;
  onSkill?: (skill: SkillManifest) => void;
}) {
  const [skills, setSkills] = useState<SkillManifest[]>([]);
  useEffect(() => {
    if (!isDesktopRuntime() || !onSkill) return;
    let active = true;
    void listSkills()
      .then(rows => {
        if (active) setSkills(rows);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [Boolean(onSkill)]);
  return (
    <div className="desk-starters" aria-label="Start with a skill">
      {starters.map(({ title, icon: Icon, id, prompt }) => {
        const skill = skills.find(item => item.id === id);
        return (
          <button
            key={id}
            type="button"
            title={skill?.description}
            onClick={() => {
              if (id === 'claim_check' && onVerify) onVerify(prompt);
              else if (id === 'call_plan' && onDraftCall) onDraftCall();
              else if (skill && onSkill) onSkill(skill);
              else onCompose(prompt);
            }}
          >
            <Icon />
            {title}
          </button>
        );
      })}
    </div>
  );
}
