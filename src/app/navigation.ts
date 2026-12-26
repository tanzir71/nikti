import {
  Activity,
  Settings,
  BadgeCheck,
  Library,
  MessageSquareText,
  NotebookPen,
  PhoneCall,
  ScanEye,
  Sunrise,
  Waypoints,
  Workflow,
} from 'lucide-react';

export const destinations = {
  Desk: Sunrise,
  Threads: MessageSquareText,
  Watchlist: ScanEye,
  Claims: BadgeCheck,
  Library,
  Reports: NotebookPen,
  Workflows: Workflow,
  Calls: PhoneCall,
  Graph: Waypoints,
};
export const pages = { ...destinations, Activity, Settings };
export type Page = keyof typeof pages;

export const settingsTabs = [
  'This device',
  'Models',
  'Voice',
  'Sources',
  'Network',
  'Pilot',
  'Calls',
  'Workspace and backup',
  'Appearance',
  'About and licences',
] as const;
export type SettingsTab = (typeof settingsTabs)[number];
