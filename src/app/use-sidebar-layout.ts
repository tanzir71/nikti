import { useLayoutEffect, useState } from 'react';

const narrowWindow = '(max-width: 1120px)';

// A temporary expansion at minimum window size belongs to this visit to
// the narrow layout. Only wide-window changes update the saved preference.
export function useSidebarLayout(
  saved: boolean,
  save: (value: boolean) => void,
) {
  const [media] = useState(() =>
    typeof window === 'undefined'
      ? undefined
      : window.matchMedia?.(narrowWindow),
  );
  const [narrow, setNarrow] = useState(() => Boolean(media?.matches));
  const [expanded, setExpanded] = useState(false);

  useLayoutEffect(() => {
    if (!media) return;
    const sync = () => {
      setNarrow(media.matches);
      setExpanded(false);
    };
    sync();
    media.addEventListener?.('change', sync);
    return () => media.removeEventListener?.('change', sync);
  }, [media]);

  return {
    collapsed: narrow ? !expanded : saved,
    onCollapse: () => {
      if (narrow) setExpanded(value => !value);
      else save(!saved);
    },
  };
}
