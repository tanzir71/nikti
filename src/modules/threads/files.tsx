import { useState } from 'react';
import { FileText, AudioLines, ArrowUpRight } from 'lucide-react';
import type { ThreadMessage } from '@contracts/index';
import { Tag } from '@/ui';
import { citedCardIds } from './citations';
import { useMaterials } from './materials';

export function WorkspaceFiles({ messages }: { messages: ThreadMessage[] }) {
  const [promptOnly, setPromptOnly] = useState(false);
  const {
    files,
    questions,
    calls = [],
    openCall,
    reading,
    error,
  } = useMaterials();
  const cited = new Set<string>();
  const latest = new Set<string>();
  const latestCited = new Set<string>();
  for (const message of messages) {
    const answer = message.grounding;
    if (!answer) continue;
    const used = citedCardIds(answer);
    for (const card of answer.cards) {
      const id = card.citation?.documentId;
      if (!id) continue;
      if (used.has(card.id)) cited.add(id);
      if (message === messages.at(-1)) {
        latest.add(id);
        if (used.has(card.id)) latestCited.add(id);
      }
    }
  }
  const visible = Object.entries(files).filter(
    ([id, file]) => !promptOnly || file.attached || latest.has(id),
  );
  return (
    <>
      {questions.length > 0 && (
        <section className="workbench-rejections">
          <strong>Call plan · Open questions</strong>
          {questions.map(question => (
            <p key={question} dir="auto">
              {question}
            </p>
          ))}
        </section>
      )}
      {!!calls.length && openCall && (
        <section className="thread-calls">
          <strong>Saved calls</strong>
          {calls.map(call => (
            <button
              key={call.id}
              type="button"
              onClick={() => openCall(call.id)}
            >
              <AudioLines aria-hidden="true" />
              <span>
                <strong dir="auto">{call.title}</strong>
                <small>
                  {[
                    new Date(call.ended * 1000).toLocaleDateString(),
                    call.turns ? 'Transcript' : null,
                    call.audio ? 'Audio' : null,
                    call.answers
                      ? call.answers +
                        (call.answers === 1 ? ' answer' : ' answers')
                      : null,
                  ]
                    .filter(Boolean)
                    .join(' · ')}
                </small>
              </span>
              <ArrowUpRight aria-hidden="true" />
            </button>
          ))}
        </section>
      )}
      <section className="workspace-files">
        <strong>Workspace files</strong>
        <div
          className="workbench-segments"
          role="group"
          aria-label="File scope"
        >
          {['All files', 'This prompt'].map((label, index) => (
            <button
              key={label}
              type="button"
              className={Boolean(index) === promptOnly ? 'active' : ''}
              aria-pressed={Boolean(index) === promptOnly}
              onClick={() => setPromptOnly(Boolean(index))}
            >
              {label}
            </button>
          ))}
        </div>
        {error && <p role="alert">{error}</p>}
        {visible.length === 0 && !error && (
          <p>
            {promptOnly
              ? 'No files in this prompt.'
              : 'No files in this workspace.'}
          </p>
        )}
        {visible.map(([id, file]) => (
          <div className="file-entry" key={id}>
            <FileText />
            <span dir="auto">{file.name || id}</span>
            {reading && file.attached && <Tag>Being read</Tag>}
            {(promptOnly ? latestCited : cited).has(id) && <Tag>Cited</Tag>}
            {file.attached && <Tag outline>Attached</Tag>}
          </div>
        ))}
      </section>
    </>
  );
}
