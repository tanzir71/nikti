import { PRODUCT_NAME } from '@/brand';
import { BookOpenCheck, FileSpreadsheet, Search, X } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import type { SkillManifest } from '@contracts/index';

import { isDesktopRuntime, listSkills } from '@/lib/ipc';

interface SkillCatalogueDialogProps {
  inferenceReady: boolean;
  onClose: () => void;
  onRun: (skill: SkillManifest) => void;
}

const CATEGORIES: SkillManifest['category'][] = [
  'extraction', 'analysis', 'surveillance', 'research', 'deliverable', 'automation',
];

export function SkillCatalogueDialog({ inferenceReady, onClose, onRun }: SkillCatalogueDialogProps) {
  const [skills, setSkills] = useState<SkillManifest[]>([]);
  const [query, setQuery] = useState('');
  const [loadError, setLoadError] = useState<string | null>(null);

  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let active = true;
    listSkills()
      .then((items) => { if (active) setSkills(items); })
      .catch((reason: unknown) => { if (active) setLoadError(errorText(reason)); });
    return () => { active = false; };
  }, []);

  const visible = useMemo(() => {
    const terms = query.trim().toLocaleLowerCase().split(/\s+/u).filter(Boolean);
    return skills.filter((skill) => {
      const haystack = `${skill.title} ${skill.description} ${skill.keywords.join(' ')}`.toLocaleLowerCase();
      return terms.every((term) => haystack.includes(term));
    });
  }, [query, skills]);

  return (
    <div className="dialog-backdrop" role="presentation" onMouseDown={(event) => { if (event.target === event.currentTarget) onClose(); }}>
      <section className="dialog guide-dialog" role="dialog" aria-modal="true" aria-labelledby="guide-dialog-title">
        <button className="dialog-close" type="button" onClick={onClose} aria-label={`Close ${PRODUCT_NAME} guide`}><X /></button>
        <span className="dialog-mark"><BookOpenCheck /></span>
        <h2 id="guide-dialog-title">What {PRODUCT_NAME} can do</h2>
        <p>Browse deterministic and model-assisted local skills. Every figure is resolved and rendered by Rust from local evidence.</p>
        <label className="guide-search"><Search /><input value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Search skills and outputs" autoFocus /></label>
        {loadError && <p className="dialog-error" role="alert">{loadError}</p>}
        <div className="skill-catalogue">
          {CATEGORIES.map((category) => {
            const categorySkills = visible.filter((skill) => skill.category === category);
            if (categorySkills.length === 0) return null;
            return (
              <details key={category} open>
                <summary><strong>{category}</strong><span>{categorySkills.length}</span></summary>
                <div>
                  {categorySkills.map((skill) => {
                    const planned = skill.maturity === 'experimental';
                    const disabled = planned || (skill.requiresInference && !inferenceReady);
                    return (
                      <article key={skill.id} data-skill-id={skill.id} className={disabled ? 'disabled' : undefined}>
                        <FileSpreadsheet />
                        <div><strong>{skill.title}</strong><p>{skill.description}</p><footer>{skill.outputs.map((output) => <span key={output}>{output}</span>)}{skill.requires.slice(0, 2).map((requirement) => <em key={JSON.stringify(requirement)}>{requirementLabel(requirement)}</em>)}{!skill.requiresInference && <em>Offline</em>}{skill.maturity !== 'stable' && <em>{skill.maturity}</em>}</footer></div>
                        <button type="button" disabled={disabled} onClick={() => onRun(skill)}>{planned ? 'Planned' : disabled ? 'Model off' : 'Run'}</button>
                      </article>
                    );
                  })}
                </div>
              </details>
            );
          })}
        </div>
        <dl className="guide-glossary">
          <div><dt>Preflight</dt><dd>Measures what is indexed and what cannot be checked before detection.</dd></div>
          <div><dt>Deterministic</dt><dd>Search, calculations, facts, evidence tables, and detectors that do not depend on an LLM.</dd></div>
          <div><dt>Model-assisted</dt><dd>Narration and extraction powered by the compatible model required during setup.</dd></div>
          <div><dt>Receipt</dt><dd>A reproducible record of inputs, coverage, citations, and the exact run that produced a report.</dd></div>
        </dl>
      </section>
    </div>
  );
}

function errorText(value: unknown) {
  return value instanceof Error ? value.message : String(value);
}

function requirementLabel(requirement: SkillManifest['requires'][number]) {
  switch (requirement.kind) {
    case 'entity_facts': return `Needs ${requirement.minPeriods} period${requirement.minPeriods === 1 ? '' : 's'}`;
    case 'peers': return `Needs ${requirement.min} peers`;
    case 'documents': return `Needs ${requirement.min} document${requirement.min === 1 ? '' : 's'}`;
    case 'workbook': return 'Needs a workbook';
    case 'edges': return 'Needs relationships';
    case 'findings': return 'Needs findings';
    case 'verified_cards': return `Needs ${requirement.min} verified cards`;
    case 'model': return 'Needs a model';
    case 'online': return 'Needs internet';
  }
}
