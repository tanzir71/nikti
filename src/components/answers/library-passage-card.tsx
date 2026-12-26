import type { LibraryPassage } from '@contracts/index';

export function LibraryPassageCard({ passage }: { passage: LibraryPassage }) {
  return <blockquote className="library-passage-card" dir={passage.language === 'ar' ? 'rtl' : 'auto'}><header><strong>{passage.anchor ?? passage.title}</strong><span>p. {passage.page}</span></header><p>{passage.text}</p><footer>{passage.issuer}{passage.versionDate ? ` · ${passage.versionDate}` : ''}</footer></blockquote>;
}
