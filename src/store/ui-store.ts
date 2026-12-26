import { UI_STORAGE_KEY } from '@/brand';
import { create } from 'zustand';
import { createJSONStorage, persist } from 'zustand/middleware';

export type WorkbenchSelection =
  | { kind: 'card'; cardId: string; compact?: boolean }
  | { kind: 'finding'; fingerprint: string; rowId: string | null }
  | { kind: 'artifact'; artifactId: string; view: 'preview' | 'data' };

export type EvidenceSelection = WorkbenchSelection;

export type WorkbenchSegment = 'evidence' | 'outputs' | 'coverage';

interface ThreadWorkbenchState {
  open: boolean;
  segment: WorkbenchSegment;
}

export const SETUP_VERSION = 2;
export type Theme = 'light' | 'dark' | 'system';

interface UiState {
  theme: Theme;
  setTheme: (theme: Theme) => void;
  onboardingVersion: number;
  quickChecksEnabled: boolean;
  selectedThreadId: string | null;
  evidenceSelection: EvidenceSelection | null;
  sidebarCollapsed: boolean;
  evidenceOpen: boolean;
  workbenchSegment: WorkbenchSegment;
  threadWorkbench: Record<string, ThreadWorkbenchState>;
  workbenchWidth: number;
  paletteOpen: boolean;
  completeOnboarding: () => void;
  setQuickChecksEnabled: (enabled: boolean) => void;
  setSelectedThreadId: (id: string | null) => void;
  setEvidenceSelection: (selection: EvidenceSelection | null) => void;
  setSidebarCollapsed: (collapsed: boolean) => void;
  setEvidenceOpen: (open: boolean) => void;
  setWorkbenchSegment: (segment: WorkbenchSegment) => void;
  setWorkbenchWidth: (width: number) => void;
  setPaletteOpen: (open: boolean) => void;
}

export const useUiStore = create<UiState>()(
  persist(
    (set) => ({
      theme: 'light',
      setTheme: (theme) => set({ theme }),
      onboardingVersion: 0,
      quickChecksEnabled: false,
      selectedThreadId: null,
      evidenceSelection: null,
      sidebarCollapsed: false,
      evidenceOpen: false,
      workbenchSegment: 'evidence',
      threadWorkbench: {},
      workbenchWidth: 468,
      paletteOpen: false,
      completeOnboarding: () => set({ onboardingVersion: SETUP_VERSION }),
      setQuickChecksEnabled: (quickChecksEnabled) => set({ quickChecksEnabled }),
      setSelectedThreadId: (selectedThreadId) =>
        set((state) => {
          const workbench = selectedThreadId ? state.threadWorkbench[selectedThreadId] : undefined;
          return {
            selectedThreadId,
            evidenceOpen: workbench?.open ?? Boolean(selectedThreadId),
            workbenchSegment: workbench?.segment ?? 'evidence',
            evidenceSelection: null,
          };
        }),
      setEvidenceSelection: (evidenceSelection) =>
        set((state) => {
          const open = evidenceSelection !== null || state.evidenceOpen;
          const segment = evidenceSelection?.kind === 'artifact'
            ? 'outputs'
            : evidenceSelection?.kind === 'card' || evidenceSelection?.kind === 'finding'
              ? 'evidence'
              : state.workbenchSegment;
          const threadWorkbench = state.selectedThreadId
            ? {
                ...state.threadWorkbench,
                [state.selectedThreadId]: { open, segment },
              }
            : state.threadWorkbench;
          return {
            evidenceSelection,
            evidenceOpen: open,
            workbenchSegment: segment,
            threadWorkbench,
          };
        }),
      setSidebarCollapsed: (sidebarCollapsed) => set({ sidebarCollapsed }),
      setEvidenceOpen: (evidenceOpen) =>
        set((state) => ({
          evidenceOpen,
          threadWorkbench: state.selectedThreadId
            ? {
                ...state.threadWorkbench,
                [state.selectedThreadId]: {
                  open: evidenceOpen,
                  segment: state.workbenchSegment,
                },
              }
            : state.threadWorkbench,
        })),
      setWorkbenchSegment: (workbenchSegment) =>
        set((state) => ({
          workbenchSegment,
          threadWorkbench: state.selectedThreadId
            ? {
                ...state.threadWorkbench,
                [state.selectedThreadId]: {
                  open: state.evidenceOpen,
                  segment: workbenchSegment,
                },
              }
            : state.threadWorkbench,
        })),
      setWorkbenchWidth: (workbenchWidth) => set({ workbenchWidth: Math.max(320, Math.min(620, Math.round(workbenchWidth))) }),
      setPaletteOpen: (paletteOpen) => set({ paletteOpen }),
    }),
    {
      name: UI_STORAGE_KEY,
      storage: createJSONStorage(() => localStorage),
      partialize: (state) => ({
        theme: state.theme,
        onboardingVersion: state.onboardingVersion,
        quickChecksEnabled: state.quickChecksEnabled,
        sidebarCollapsed: state.sidebarCollapsed,
        threadWorkbench: state.threadWorkbench,
        workbenchWidth: state.workbenchWidth,
      }),
    },
  ),
);
