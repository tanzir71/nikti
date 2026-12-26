import type { HostState } from '@contracts/index';
import type { Meta, StoryObj } from '@storybook/react-vite';
import { HostStateBanner } from './host-state-banner';

const meta = { title: 'Saudi data/Host state banner', component: HostStateBanner, args: { host: 'open.data.gov.sa', state: 'reachable', evidence: 'Official catalogue responded successfully.', checkedAt: '2026-10-05' } } satisfies Meta<typeof HostStateBanner>;
export default meta; type Story = StoryObj<typeof meta>;
export const English: Story = {};
export const Arabic: Story = { args: { language: 'ar' } };
export const AllStates: Story = { render: () => <div className="host-state-story-grid">{(['reachable','geo_fenced','challenge','waf_403','robots_blocked','rate_limited','dns_fail','tls_fail','unknown'] satisfies HostState[]).flatMap(state => [<HostStateBanner key={`en-${state}`} host="official.gov.sa" state={state} evidence="Recorded network evidence." checkedAt="2026-10-05" />, <HostStateBanner key={`ar-${state}`} host="official.gov.sa" state={state} evidence="دليل الشبكة المسجل." checkedAt="2026-10-05" language="ar" />])}</div> };
