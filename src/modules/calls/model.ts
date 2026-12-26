export type Question = {
  text: string;
  expected: string;
  origin: string;
  questionId: string | null;
};
export type Plan = {
  title: string;
  company: string | null;
  threadId: string | null;
  number: string;
  source: string;
  analyst: string;
  callback: string;
  jurisdiction: string;
  destinationZone?: string;
  questions: Question[];
};
export type Mode = 'listen' | 'copilot' | 'agent';
export type Call = {
  id: string;
  kind: Mode;
  status: string;
  plan: Plan;
  opening: string;
  start: number | null;
  end: number | null;
  recovered?: boolean;
  blocked?: boolean;
  scheduled: number | null;
  recording: boolean;
  hasAudio: boolean;
  timing?: { hearing: number; thinking: number; speaking: number } | null;
  turns: number;
  answered: number;
  claims: number;
  consent: number | null;
  hash: string | null;
};
export type Inbox = {
  line?: { host: string; enabled: boolean } | null;
  speaking?: { count: number; index: number } | null;
  calls: Call[];
  pendingDeletes?: string[];
  questions: (Question & { threadId: string })[];
  voice: boolean;
  windowsLoopback?: boolean;
  screenOnDevice?: boolean;
  engine: boolean;
  notice: boolean;
  rules: {
    jurisdiction: string;
    verified: boolean;
    startHour: number;
    endHour: number;
  }[];
};
export type CallClaim = {
  status: 'supported' | 'contradicted' | 'disputed' | 'unverified' | 'tracked';
  detail: string;
  figureId?: string;
  questionIndex?: number;
  statement?: string;
};
export type Turn = {
  id: string;
  from: number;
  to: number;
  speaker: string;
  text: string;
  marker: string | null;
  question: string | null;
  claim: (CallClaim & { extraClaims?: CallClaim[] }) | null;
};
export const makeQuestion = (text: string): Question => ({
  text,
  expected: 'Free text',
  origin: 'Added by you',
  questionId: null,
});
export const emptyPlan: Plan = {
  title: '',
  company: null,
  threadId: null,
  number: '',
  source: '',
  analyst: '',
  callback: '',
  jurisdiction: 'Other',
  questions: [],
};
export const clock = (ms: number) =>
  String(Math.floor(ms / 60000)).padStart(2, '0') +
  ':' +
  String(Math.floor(ms / 1000) % 60).padStart(2, '0');
