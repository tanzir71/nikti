import type { MouseEvent } from 'react';
import { Check, Hand, Sheet } from 'lucide-react';
import { Button } from '@/ui';

export type ExcelSelection = {
  title: string;
  sheet: string;
  range: string;
  image?: boolean;
  scroll?: boolean;
};

export function SheetRequest({
  busy,
  plan,
}: {
  busy: boolean;
  plan: (selection: ExcelSelection) => void;
}) {
  return (
    <form
      autoComplete="off"
      onSubmit={event => {
        event.preventDefault();
        const data = new FormData(event.currentTarget);
        const get = (key: string) => String(data.get(key) ?? '').trim();
        plan({
          title: get('title'),
          sheet: get('sheet'),
          range: get('range'),
          ...(data.has('scroll') ? { scroll: true } : {}),
          ...(data.has('image') ? { image: true } : {}),
        });
      }}
    >
      <h2>
        <Sheet />
        Read an open Excel range
      </h2>
      <p>
        Keep the worksheet visible. Choose up to 100 unmerged cells. Leave out
        passwords, payment details and one-time codes.
      </p>
      <label>
        Exact Excel window title
        <input
          name="title"
          maxLength={180}
          required
          spellCheck={false}
          placeholder="Holdings.xlsx - Excel"
        />
      </label>
      <label>
        Worksheet
        <input
          name="sheet"
          maxLength={31}
          required
          spellCheck={false}
          placeholder="Holdings"
        />
      </label>
      <label>
        Cell range
        <input
          name="range"
          dir="ltr"
          maxLength={21}
          required
          spellCheck={false}
          placeholder="A1:D5"
        />
      </label>
      <label className="pilot-range-image">
        <input type="checkbox" name="scroll" disabled={busy} />
        Scroll to these cells if needed
      </label>
      <label className="pilot-range-image">
        <input type="checkbox" name="image" disabled={busy} />
        Save an image of these cells
      </label>
      <small>Pilot waits for your approval before accessing Excel.</small>
      <Button type="submit" variant="primary" disabled={busy}>
        Show plan
      </Button>
    </form>
  );
}

export function SheetApproval({
  selection,
  approve,
}: {
  selection: ExcelSelection;
  approve: (
    event: MouseEvent<HTMLButtonElement>,
    decision: 'once' | 'deny',
  ) => void;
}) {
  return (
    <article className="pilot-approval" aria-live="polite">
      <h2>
        <Hand />
        {selection.scroll
          ? 'Scroll to and read these cells?'
          : 'Read these Excel cells?'}
      </h2>
      <dl>
        <dt>Window</dt>
        <dd>
          <bdi>{selection.title}</bdi>
        </dd>
        <dt>Sheet</dt>
        <dd>
          <bdi>{selection.sheet}</bdi>
        </dd>
        <dt>Range</dt>
        <dd>
          <code dir="ltr">{selection.range}</code>
        </dd>
        <dt>View</dt>
        <dd>
          {selection.scroll
            ? 'Scroll to range if needed'
            : 'Visible cells only'}
        </dd>
        <dt>Save</dt>
        <dd>{selection.image ? 'Values and range image' : 'Values only'}</dd>
        <dt>Goes to</dt>
        <dd>Your Library on this device</dd>
      </dl>
      {selection.scroll && (
        <p className="pilot-local-note">
          Excel may scroll to the last and first cells. The view can stay there
          even if you stop the import.
        </p>
      )}
      <p className="pilot-local-note">
        {selection.image
          ? 'Pilot compares the range image with the cell values using Windows OCR. A mismatch stops the import. The image stays in your workspace.'
          : 'Pilot reads accessible values with Windows UI Automation. Pilot leaves cells unchanged and takes no image.'}
      </p>
      <footer>
        <Button variant="primary" onClick={e => approve(e, 'once')}>
          <Check />
          {selection.scroll
            ? selection.image
              ? 'Scroll, read and save image once'
              : 'Scroll and read once'
            : selection.image
              ? 'Read and save image once'
              : 'Allow once'}
        </Button>
        <Button variant="ghost" onClick={e => approve(e, 'deny')}>
          No
        </Button>
      </footer>
    </article>
  );
}

export type RangeImage = {
  width: number;
  height: number;
  png: string;
  hash: string;
};

export function SheetPreview({
  image,
  label,
}: {
  image: RangeImage;
  label: string;
}) {
  return (
    <details className="pilot-browser-preview">
      <summary>Saved Excel range image</summary>
      <p>
        Compare the original display with the imported values. The workbook may
        have changed since import.
      </p>
      <bdi>{label}</bdi>
      <img
        src={'data:image/png;base64,' + image.png}
        width={image.width}
        height={image.height}
        alt={'Excel cells at import · ' + label}
        loading="lazy"
      />
      <small>Image SHA-256</small>
      <code>{image.hash}</code>
    </details>
  );
}
