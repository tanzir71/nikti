import { X } from 'lucide-react';
import { useId, useState } from 'react';
import type {
  EntityCandidate,
  SubjectState,
  ThreadContextView,
} from '@contracts/index';
import { Button, IconButton } from '@/ui';
import { sourceLabel } from '@/ui/source-badge';

interface ClarifySurfaceProps {
  context: ThreadContextView | null;
  suggestion?: string | null;
  candidates?: EntityCandidate[];
  hasDraft?: boolean;
  onUse: (question: string) => void;
  onClose: () => void;
}

function onlyChoice(values: string[]) {
  const unique = [...new Set(values.filter(Boolean))];
  return unique.length === 1 ? unique[0] : '';
}

export function ClarifySurface({
  context,
  suggestion,
  candidates,
  hasDraft,
  onUse,
  onClose,
}: ClarifySurfaceProps) {
  const subject = context?.state.subject ?? emptySubject();
  const pins = context?.state.pins ?? emptySubject();
  const resolved = context?.latestResolution?.frame;
  const entityValues = [
    ...subject.entities.map(slot => slot.value.name),
    ...(resolved?.entities ?? []),
  ];
  const metricValues = [
    ...subject.metrics.map(slot => slot.value),
    ...(resolved?.metrics ?? []),
  ];
  const periodValues = [
    ...subject.periods.map(slot => slot.value),
    ...(resolved?.periods ?? []),
  ];
  const [entity, setEntity] = useState(
    candidates
      ? ''
      : onlyChoice(pins.entities.map(slot => slot.value.name)) ||
          onlyChoice(entityValues),
  );
  const [metric, setMetric] = useState(
    onlyChoice(pins.metrics.map(slot => slot.value)) ||
      onlyChoice(metricValues),
  );
  const [period, setPeriod] = useState(
    onlyChoice(pins.periods.map(slot => slot.value)) ||
      onlyChoice(periodValues),
  );
  const [picked, setPicked] = useState('');
  const company = candidates?.length
    ? (candidates.find((_, i) => String(i) === picked)?.name ?? '')
    : entity.trim();
  const needsCompany = Boolean(candidates || new Set(entityValues).size > 1);
  const question =
    needsCompany && !company
      ? ''
      : standaloneQuestion(
          company,
          metric.trim().replaceAll('_', ' '),
          period.trim(),
        );

  return (
    <section
      className="clarify-surface"
      aria-label="Clarify this request"
      onKeyDown={event => {
        if (event.key === 'Escape' && !event.nativeEvent.isComposing) {
          event.preventDefault();
          onClose();
        }
      }}
    >
      <header>
        <div>
          <strong>Clarify this request</strong>
          <small>
            {suggestion ||
              'Review the question before adding it to your draft.'}
          </small>
        </div>
        <IconButton label="Close clarification" onClick={onClose}>
          <X />
        </IconButton>
      </header>
      {candidates?.length ? (
        <label className="clarify-row">
          <span>Company</span>
          <select
            value={picked}
            onChange={event => setPicked(event.target.value)}
          >
            <option value="">Choose a company</option>
            {candidates.map((item, index) => (
              <option
                key={item.source + '/' + item.id + '/' + index}
                value={String(index)}
              >
                {item.name} · {sourceLabel(item.source)} · {item.id}
              </option>
            ))}
          </select>
        </label>
      ) : (
        <ClarifyRow
          label="Company"
          values={entityValues}
          selected={entity}
          onSelect={setEntity}
          placeholder="Registered name or ticker"
        />
      )}
      <ClarifyRow
        label="Metric"
        values={metricValues}
        selected={metric}
        onSelect={setMetric}
        placeholder="Metric or topic"
      />
      <ClarifyRow
        label="Period"
        values={periodValues}
        selected={period}
        onSelect={setPeriod}
        placeholder="Quarter or fiscal year"
      />
      <div className="clarify-question" aria-live="polite">
        <span>Question</span>
        <strong dir="auto">
          {question ||
            (needsCompany
              ? 'Choose the company you mean.'
              : 'Add a company, metric or period.')}
        </strong>
      </div>
      <Button
        className="clarify-use"
        variant="primary"
        disabled={!question}
        onClick={() => onUse(question)}
      >
        {hasDraft ? 'Replace draft' : 'Use complete question'}
      </Button>
    </section>
  );
}

function ClarifyRow({
  label,
  values,
  selected,
  placeholder,
  onSelect,
}: {
  label: string;
  values: string[];
  selected: string;
  placeholder: string;
  onSelect: (value: string) => void;
}) {
  const id = useId();
  const unique = [...new Set(values.filter(Boolean))];
  return (
    <div className="clarify-row">
      <label htmlFor={id}>{label}</label>
      <div>
        <input
          id={id}
          type="text"
          dir="auto"
          value={selected}
          maxLength={300}
          placeholder={placeholder}
          autoComplete="off"
          onChange={event => onSelect(event.target.value)}
        />
        {unique.map(value => (
          <button
            type="button"
            key={value}
            aria-pressed={selected === value}
            dir="auto"
            onClick={() => onSelect(selected === value ? '' : value)}
          >
            {value.replaceAll('_', ' ')}
          </button>
        ))}
      </div>
    </div>
  );
}

function standaloneQuestion(entity: string, metric: string, period: string) {
  if (!entity && !metric && !period) return '';
  const topic = metric || 'available evidence';
  const company = entity ? ` for ${entity}` : '';
  const when = period ? ` for ${period}` : '';
  return `Show ${topic}${company}${when}.`;
}

export function emptySubject(): SubjectState {
  return {
    entities: [],
    metrics: [],
    periods: [],
    countries: [],
    concepts: [],
  };
}
