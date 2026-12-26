export interface BrowserPreview {
  source: string;
  sourceHash: string;
  png: string;
  hash: string;
  commandHash: string;
  mode?: 'page' | 'link' | 'search' | 'extract';
}

export function SavedPreview({ image }: { image: BrowserPreview }) {
  const page =
    image.mode === 'page' || image.mode === 'link' || image.mode === 'search';
  return (
    <details className="pilot-browser-preview">
      <summary>
        {image.mode === 'search'
          ? 'Browser view of the search results'
          : page
            ? 'Browser view of the public page'
            : 'Browser preview of the extract'}
      </summary>
      <p>
        {page
          ? 'Screenshot of the static page. Scripts, form controls, images and external styles are excluded.'
          : 'First visible rows or filing links, reformatted for reading. The original page layout may differ.'}
      </p>
      <bdi>{image.source}</bdi>
      <img
        src={'data:image/png;base64,' + image.png}
        width={1120}
        height={720}
        alt={
          page
            ? 'Isolated browser view of the approved public page'
            : 'Screenshot of the extracted public text in the isolated browser'
        }
        loading="lazy"
      />
      <small>Page SHA-256</small>
      <code>{image.sourceHash}</code>
      <small>Image SHA-256</small>
      <code>{image.hash}</code>
    </details>
  );
}
