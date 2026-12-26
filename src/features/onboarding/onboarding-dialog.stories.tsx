import type { Meta, StoryObj } from '@storybook/react-vite';

import type { InferenceStatus, Readiness } from '@contracts/index';

import { OnboardingDialog } from './onboarding-dialog';

const readyInference: InferenceStatus = {
  state: 'ready',
  message: 'Local inference is ready.',
  providerLabel: 'LM Studio',
  providerTier: 'local',
  model: 'qwen/qwen3.5-9b',
  egressActive: false,
  deterministicFeaturesAvailable: true,
  unavailableFeatures: [],
  contextLength: 32_768,
  plainChatAvailable: true,
  jsonSchemaAvailable: true,
  toolCallingAvailable: true,
  toolCallShape: 'openai',
  checkedAt: 1,
};

const readiness: Readiness = {
  referenceHttpError: null,
  portfolioDatabase: { healthy: true, reason: null },
  referenceDatabase: { healthy: true, reason: null },
  entityCount: 0,
  factCount: 0,
  unmappedFactCount: 0,
  indexedDocumentCount: 0,
  lastSuccessfulSyncAsOf: null,
  lastCompletedDetectionRun: null,
  inference: readyInference,
};

const meta = {
  title: 'Workbench/Onboarding',
  component: OnboardingDialog,
  args: {
    readiness,
    inference: readyInference,
    checking: false,
    quickChecksEnabled: true,
    onQuickChecksChange: () => undefined,
    onConfigureModel: () => undefined,
    onOpenSources: () => undefined,
    onRecheck: () => undefined,
    onDone: () => undefined,
    onSkip: () => undefined,
  },
  parameters: { layout: 'fullscreen' },
} satisfies Meta<typeof OnboardingDialog>;

export default meta;
type Story = StoryObj<typeof meta>;

export const FreshStart: Story = {
  args: {
    inference: {
      ...readyInference,
      state: 'disabled',
      message: 'No language model is configured.',
      providerLabel: null,
      model: null,
      contextLength: null,
      plainChatAvailable: false,
      jsonSchemaAvailable: false,
      toolCallingAvailable: false,
      toolCallShape: 'broken',
      checkedAt: null,
    },
  },
};

export const LmStudioOffline: Story = {
  args: {
    inference: {
      ...readyInference,
      state: 'unreachable',
      message: 'The configured model is not reachable.',
      plainChatAvailable: false,
      jsonSchemaAvailable: false,
      toolCallingAvailable: false,
      toolCallShape: 'broken',
    },
  },
};

export const Ready: Story = {
  args: {
    readiness: { ...readiness, entityCount: 12, factCount: 420, indexedDocumentCount: 18 },
  },
};
