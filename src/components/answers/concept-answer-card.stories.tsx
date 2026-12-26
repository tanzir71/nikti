import type { EvidenceCard } from '@contracts/index';
import type { Meta, StoryObj } from '@storybook/react-vite';
import { ConceptAnswerCard } from './concept-answer-card';

const point = (overrides: Record<string,string> = {}, arabic = false): EvidenceCard => ({
  id: `pack:inflation:${overrides.period ?? '2026-08'}`, kind: 'public_observation', label: arabic ? 'تضخم أسعار المستهلك' : 'CPI inflation', summary: 'Official observation',
  values: { exact:'1.8166657998834435',display:'1.82',unitLabel:'% y/y',period:'2026-08',previousYear:'1.60',direction:'up',sourceLine:arabic?'الهيئة العامة للإحصاء عبر منصة بيانات السعودية':'GASTAT via DataSaudi',publisherAsOf:'2026-08',checkedAt:'1791158400',stale:'false',reconciliation:'match',...overrides },
  seriesKey:{entityId:'SAU',entityName:'Saudi Arabia',metric:'inflation_cpi',period:overrides.period ?? '2026-08',periodOrdinal:Number((overrides.period ?? '2026-08').replace('-','')),unit:'% y/y'},
  citation:{documentId:'datasaudi:hash',backendRecordId:'/data/0/Inflation rate',page:0,bbox:{x1:0,y1:0,x2:0,y2:0},recordAsOf:'2026-08-01T00:00:00Z'},sourceKind:'public_dataset',asOf:'2026-08-01T00:00:00Z',confidence:1,usedBy:[],
});
const cards=[point({period:'2026-08'}),point({period:'2026-07',exact:'1.74',display:'1.74'}),point({period:'2026-06',exact:'1.68',display:'1.68'})];
const meta={title:'Saudi data/Concept answer card',component:ConceptAnswerCard,args:{cards}} satisfies Meta<typeof ConceptAnswerCard>;
export default meta; type Story=StoryObj<typeof meta>;
export const Ready:Story={};
export const Stale:Story={args:{cards:[point({stale:'true',publisherAsOf:'2026-05'}),...cards.slice(1)]}};
export const Revised:Story={args:{cards:[point({revisedFrom:'1.79'}),...cards.slice(1)]}};
export const Reconciled:Story={args:{cards:[point({reconciliation:'match'}),...cards.slice(1)]}};
export const Mismatch:Story={args:{cards:[point({reconciliation:'mismatch'}),...cards.slice(1)]}};
export const TierBOnly:Story={args:{cards:[point({reconciliation:''}),...cards.slice(1)]}};
export const Arabic:Story={args:{cards:[point({},true),point({period:'2026-07',exact:'1.74',display:'1.74'},true)]},decorators:[StoryComponent=><div dir="rtl"><StoryComponent /></div>]};
