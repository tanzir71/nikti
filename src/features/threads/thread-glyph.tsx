import { Activity, Boxes, Command, FileSearch } from 'lucide-react';
import type { ThreadKind } from '@contracts/index';

export function ThreadGlyph({ kind }: { kind: ThreadKind }) {
  const icons = {
    surveillance: <Activity />,
    terminal: <Command />,
    view: <Boxes />,
    review: <FileSearch />,
  };
  return <span className={`thread-glyph ${kind}`}>{icons[kind]}</span>;
}
