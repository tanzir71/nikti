export function DefaultChip({ label, options, onSelect }: { label: string; options: string[]; onSelect?: (option: string) => void }) {
  return <details className="default-chip"><summary>{label}</summary><ul>{options.slice(0, 5).map(option => <li key={option}><button type="button" onClick={() => onSelect?.(option)}>{option}</button></li>)}</ul></details>;
}
