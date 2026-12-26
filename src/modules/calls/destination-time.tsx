import { useEffect, useState } from 'react';

// The device supplies the zone rules, including daylight-saving transitions.
// A jurisdiction by itself is insufficient to choose a time zone.
export function destinationTime(zone: string, at: Date, includeDate = false) {
  if (!zone || !Number.isFinite(at.getTime())) return null;
  try {
    const time = new Intl.DateTimeFormat('en-GB', {
      timeZone: zone,
      hour: '2-digit',
      minute: '2-digit',
      hourCycle: 'h23',
      ...(includeDate
        ? ({ weekday: 'short', day: 'numeric', month: 'short' } as const)
        : {}),
    }).format(at);
    const city = zone.split('/').at(-1)?.replaceAll('_', ' ');
    return zone === 'UTC' ? time + ' UTC' : time + ' in ' + city;
  } catch {
    // Older devices may not recognize zones saved on another machine.
    return null;
  }
}

export function localInput(date: Date) {
  return new Date(date.getTime() - date.getTimezoneOffset() * 60000)
    .toISOString()
    .slice(0, 16);
}

export function reminderTime(value: string) {
  const parsed = new Date(value);
  // A datetime-local input can contain a clock time skipped in spring.
  if (!Number.isFinite(parsed.getTime()) || localInput(parsed) !== value)
    return null;
  return parsed;
}

export function DestinationTime({
  zone,
  timestamp,
  fallback,
}: {
  zone?: string;
  timestamp?: number | null;
  fallback: string;
}) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (timestamp != null || !zone) return;
    let timer: number;
    const tick = () => {
      const current = Date.now();
      setNow(current);
      timer = window.setTimeout(tick, 60000 - (current % 60000));
    };
    tick();
    return () => window.clearTimeout(timer);
  }, [timestamp, zone]);
  if (!zone) return <>{fallback}</>;
  const at = new Date(timestamp == null ? now : timestamp * 1000);
  const text = destinationTime(zone, at, timestamp != null);
  return text ? (
    <time dateTime={at.toISOString()} title={zone}>
      {text}
    </time>
  ) : (
    <>{fallback} · time zone unavailable</>
  );
}

export function ZonePicker({
  value,
  change,
}: {
  value?: string;
  change: (value: string | undefined) => void;
}) {
  const [zones] = useState(() => {
    const available = Intl.supportedValuesOf?.('timeZone') ?? [];
    return Array.from(new Set(['UTC', ...available]));
  });
  return (
    <label>
      Destination time zone
      <select
        value={value ?? ''}
        onChange={event => change(event.target.value || undefined)}
      >
        <option value="">Choose a time zone (optional)</option>
        {value && !zones.includes(value) && (
          <option value={value}>{value}</option>
        )}
        {zones.map(zone => (
          <option key={zone} value={zone}>
            {zone.replaceAll('_', ' ')}
          </option>
        ))}
      </select>
    </label>
  );
}
