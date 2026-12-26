import { openUrl } from '@/lib/external';
import type { ComponentPropsWithoutRef, ReactNode } from 'react';
import ReactMarkdown from 'react-markdown';
import rehypeSanitize, { defaultSchema } from 'rehype-sanitize';
import remarkGfm from 'remark-gfm';

interface MarkdownMessageProps {
  content: string;
  streaming?: boolean;
}

const INTERNAL_IMAGE = /^(artifact|evidence):\/\//i;
const SAFE_LINK = /^(https?:|mailto:)/i;
const NUMERIC_CELL =
  /^\s*[-+]?\(?[\p{Sc}]?\s*\d[\d,.]*(?:\s*%|\s*[A-Za-z]{2,5})?\)?\s*$/u;

const sanitizeSchema = {
  ...defaultSchema,
  protocols: {
    ...defaultSchema.protocols,
    href: ['http', 'https', 'mailto'],
    src: ['artifact', 'evidence', 'http', 'https'],
  },
};

export function MarkdownMessage({
  content,
  streaming = false,
}: MarkdownMessageProps) {
  return (
    <div
      className={streaming ? 'markdown-message streaming' : 'markdown-message'}
      data-streaming={streaming || undefined}
      dir="auto"
    >
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        rehypePlugins={[[rehypeSanitize, sanitizeSchema]]}
        skipHtml
        urlTransform={safeUrl}
        components={{
          h1: 'h3',
          h2: 'h3',
          h3: 'h4',
          h4: 'h4',
          h5: 'h5',
          h6: 'h5',
          table: MarkdownTable,
          th: MarkdownHeaderCell,
          td: MarkdownCell,
          a: ExternalLink,
          img: SafeImage,
        }}
      >
        {boundMarkdown(content)}
      </ReactMarkdown>
    </div>
  );
}

function MarkdownTable({ children }: { children?: ReactNode }) {
  return (
    <figure className="markdown-table unverified">
      <figcaption>Model-formatted · unverified</figcaption>
      <div className="terminal-result-scroll">
        <table className="terminal-result-table">{children}</table>
      </div>
    </figure>
  );
}

function MarkdownCell({ children, ...props }: ComponentPropsWithoutRef<'td'>) {
  const text = textContent(children);
  const className = NUMERIC_CELL.test(text) ? 'numeric' : 'textual';
  return (
    <td {...props} className={className} dir="auto">
      {children}
    </td>
  );
}

function MarkdownHeaderCell({
  children,
  ...props
}: ComponentPropsWithoutRef<'th'>) {
  const className = NUMERIC_CELL.test(textContent(children))
    ? 'numeric'
    : 'textual';
  return (
    <th {...props} className={className}>
      {children}
    </th>
  );
}

function ExternalLink({ href = '', children }: ComponentPropsWithoutRef<'a'>) {
  if (!SAFE_LINK.test(href)) return <span>{children}</span>;
  // The browser's link context menu and middle-click must not bypass approval.
  return (
    <button
      type="button"
      role="link"
      className="external-link"
      title={href}
      onClick={() => void openUrl(href)}
    >
      {children}
    </button>
  );
}

function SafeImage({ src = '', alt = '' }: ComponentPropsWithoutRef<'img'>) {
  if (!INTERNAL_IMAGE.test(src)) {
    return SAFE_LINK.test(src) ? (
      <ExternalLink href={src}>{alt || src}</ExternalLink>
    ) : null;
  }
  return <img src={src} alt={alt} loading="lazy" />;
}

function safeUrl(url: string, key: string) {
  if (key === 'src')
    return INTERNAL_IMAGE.test(url) || /^https?:/i.test(url) ? url : '';
  return SAFE_LINK.test(url) ? url : '';
}

function textContent(value: ReactNode): string {
  if (typeof value === 'string' || typeof value === 'number')
    return String(value);
  if (Array.isArray(value)) return value.map(textContent).join('');
  if (value && typeof value === 'object' && 'props' in value) {
    return textContent(
      (value as { props: { children?: ReactNode } }).props.children,
    );
  }
  return '';
}

function boundMarkdown(content: string) {
  return content
    .slice(0, 120_000)
    .split('\n')
    .map(line => {
      const indentation = line.match(/^\s*/)?.[0].length ?? 0;
      return indentation > 24 ? `${' '.repeat(24)}${line.trimStart()}` : line;
    })
    .join('\n');
}
