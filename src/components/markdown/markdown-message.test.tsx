import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { MarkdownMessage } from './markdown-message';

vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));

describe('MarkdownMessage', () => {
  it('renders GFM pipe tables with an unverified badge', () => {
    const { container } = render(
      <MarkdownMessage content={'| Metric | Value |\n| --- | ---: |\n| Revenue | 10 |'} />,
    );
    expect(container.querySelector('table')).toBeInTheDocument();
    expect(container.querySelectorAll('th, td')).toHaveLength(4);
    expect(screen.getByText('Model-formatted · unverified')).toBeInTheDocument();
  });

  it('renders remote images as links rather than image requests', () => {
    const { container } = render(
      <MarkdownMessage content="![Remote filing](https://example.com/tracker.png)" />,
    );
    expect(container.querySelector('img')).not.toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Remote filing' })).toHaveAttribute(
      'href',
      'https://example.com/tracker.png',
    );
  });

  it('strips raw HTML and unsafe URL schemes', () => {
    const { container } = render(
      <MarkdownMessage content={'<script>alert(1)</script>\n[unsafe](javascript:alert(1))'} />,
    );
    expect(container.querySelector('script')).not.toBeInTheDocument();
    expect(container.querySelector('a')).not.toBeInTheDocument();
  });

  it('renders an incomplete streamed markdown block without raw fence text', () => {
    const { container } = render(
      <MarkdownMessage content={'Interim result\n\n```text\npartial'} streaming />,
    );
    expect(container.querySelector('[data-streaming="true"]')).toBeInTheDocument();
    expect(container.querySelector('code')).toHaveTextContent('partial');
    expect(container).not.toHaveTextContent('```');
  });
});
