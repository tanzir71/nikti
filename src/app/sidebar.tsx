import {
  Activity,
  LogOut,
  Sparkles,
  GlobeLock,
  HardDrive,
  PanelLeft,
  Plus,
  Search,
  Settings,
} from 'lucide-react';
import type { InferenceStatus, ThreadSummary } from '@contracts/index';
import { ThreadGroup } from '@/components/threads/thread-list';
import type { DeskData } from '@/modules/desk/data';
import { useState } from 'react';
import { BrandWordmark, Button, Dialog, VerdictChip } from '@/ui';
import { destinations, type Page } from './navigation';
export type { Page } from './navigation';

interface SidebarProps {
  page: Page;
  collapsed: boolean;
  onCollapse: () => void;
  onNavigate: (page: Page) => void;
  onFind: () => void;
  onNew: () => void;
  onModel: () => void;
  onSources: () => void;
  inference: InferenceStatus;
  threads: ThreadSummary[];
  selected: string | null;
  onSelect: (id: string) => void;
  onPin: (thread: ThreadSummary) => Promise<void>;
  onDelete: (thread: ThreadSummary) => Promise<void>;
  data?: DeskData;
  running: number;
  health: string;
  sample?: {
    busy: boolean;
    reset: () => Promise<void>;
    leave: () => Promise<void>;
  };
}
export function Sidebar({
  page,
  collapsed,
  onCollapse,
  onNavigate,
  onFind,
  onNew,
  onModel,
  onSources,
  inference,
  threads,
  selected,
  onSelect,
  onPin,
  onDelete,
  data,
  running,
  health,
  sample,
}: SidebarProps) {
  const counts: Partial<Record<Page, number>> = {
    Threads: threads.length,
    Watchlist: data?.companies.length,
    Claims: data?.claims,
    Workflows: data?.workflows,
    Calls: data?.pendingCalls || undefined,
  };
  const group = {
    onSelect,
    onPin,
    onDelete,
    selectedThreadId: page === 'Threads' ? selected : null,
  };
  return (
    <aside
      className="sidebar"
      aria-label="Workspace"
      data-collapsed={collapsed}
    >
      <div className="sidebar-brand">
        {!collapsed && <BrandWordmark />}
        <button
          type="button"
          className="sidebar-collapse"
          aria-label={collapsed ? 'Expand sidebar' : 'Collapse sidebar'}
          aria-expanded={!collapsed}
          onClick={onCollapse}
        >
          <PanelLeft />
        </button>
      </div>
      <button
        className="sidebar-find"
        aria-label="Find anything"
        title="Find anything (Ctrl K)"
        onClick={onFind}
      >
        <Search />
        {!collapsed && (
          <>
            <span>Find anything</span>
            <kbd>Ctrl K</kbd>
          </>
        )}
      </button>
      <button
        className="sidebar-new"
        aria-label="New thread"
        title="New thread (Ctrl Shift N)"
        onClick={onNew}
      >
        <Plus />
        {!collapsed && 'New thread'}
      </button>
      <nav aria-label="Main">
        {(Object.keys(destinations) as Array<keyof typeof destinations>).map(
          name => {
            const Icon = destinations[name];
            return (
              <button
                key={name}
                className="nav-row"
                title={
                  name === 'Claims' && data
                    ? data.claims + ' claims need review'
                    : name
                }
                aria-label={name}
                aria-current={page === name ? 'page' : undefined}
                onClick={() => onNavigate(name)}
              >
                <Icon />
                {!collapsed && (
                  <>
                    {name}
                    {counts[name] !== undefined && (
                      <span className="nav-count">{counts[name]}</span>
                    )}
                  </>
                )}
              </button>
            );
          },
        )}
      </nav>
      <div className="sidebar-threads">
        {!collapsed && (
          <>
            <ThreadGroup
              {...group}
              label="Pinned"
              threads={threads.filter(t => t.pinned)}
              fixed
            />
            <ThreadGroup
              {...group}
              label="Recent"
              threads={threads.filter(t => !t.pinned)}
            />
          </>
        )}
      </div>
      {sample && <SampleTools {...sample} collapsed={collapsed} />}
      {!collapsed && (
        <div className="sidebar-device">
          <strong title={health}>
            <HardDrive />
            Stays on this device
          </strong>
          <button onClick={onModel}>
            <span
              data-ready={inference.state === 'ready'}
              className="model-dot"
            />
            <span>
              {inference.model
                ? [inference.model, inference.providerLabel]
                    .filter(Boolean)
                    .join(' · ')
                : 'No model connected'}
            </span>
          </button>
          <button onClick={onSources}>
            <GlobeLock />
            {data?.publicRequests == null
              ? 'Public sources'
              : `${data.publicRequests} public request${data.publicRequests === 1 ? '' : 's'} today`}
          </button>
        </div>
      )}
      <button
        className="nav-row"
        aria-label="Activity"
        title="Activity"
        onClick={() => onNavigate('Activity')}
        aria-current={page === 'Activity' ? 'page' : undefined}
      >
        <Activity />
        {!collapsed && (
          <>
            Activity
            {running > 0 && (
              <VerdictChip tone="accent">{running} running</VerdictChip>
            )}
          </>
        )}
      </button>
      <button
        className="nav-row"
        aria-label="Settings"
        title="Settings"
        onClick={() => onNavigate('Settings')}
        aria-current={page === 'Settings' ? 'page' : undefined}
      >
        <Settings />
        {!collapsed && 'Settings'}
      </button>
    </aside>
  );
}

function SampleTools({
  busy,
  reset,
  leave,
  collapsed,
}: NonNullable<SidebarProps['sample']> & { collapsed: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <div className="sidebar-sample">
        <button
          type="button"
          title="Sample workspace · Fictional data"
          aria-label="Sample workspace"
          aria-haspopup="dialog"
          onClick={() => setOpen(true)}
          disabled={busy}
        >
          <Sparkles />
          {!collapsed && 'Sample workspace'}
        </button>
        <button
          type="button"
          onClick={() => void leave()}
          aria-label="Return to my workspace"
          title="Return to my workspace"
          disabled={busy}
        >
          <LogOut />
        </button>
      </div>
      {open && (
        <Dialog
          title="Sample workspace"
          onClose={() => setOpen(false)}
          busy={busy}
        >
          <section className="sample-options">
            <p>
              These companies and filings are fictional. Sample data stays
              separate from your workspace.
            </p>
            <p>Starting again clears changes you made in the sample.</p>
            <div>
              <Button
                disabled={busy}
                onClick={() => void reset().then(() => setOpen(false))}
              >
                Start the sample again
              </Button>
              <Button
                disabled={busy}
                variant="primary"
                onClick={() => void leave().then(() => setOpen(false))}
              >
                Return to my workspace
              </Button>
            </div>
          </section>
        </Dialog>
      )}
    </>
  );
}
