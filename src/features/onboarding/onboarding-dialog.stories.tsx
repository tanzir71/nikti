import type { Meta, StoryObj } from '@storybook/react-vite';
import { setTauriMockHandlers } from '../../../.storybook/tauri-mock';
import { OnboardingDialog } from './onboarding-dialog';
import { initialChoices } from '@/modules/settings/data';

const meta = {
  title: 'Workbench/First run',
  component: OnboardingDialog,
  parameters: { layout: 'fullscreen' },
  args: { onDone: async () => {} },
  decorators: [
    (Story, context) => {
      const {
        configured = false,
        offline = false,
        available = true,
        several = false,
      } = context.parameters.setup ?? {};
      setTauriMockHandlers({
        workspace_info: () => ({ path: 'D:\\Research\\nikti-workspace' }),
        device_network: () => ({
          started: configured,
          offline,
          saudi: false,
          contact: configured ? 'contact@example.org' : null,
          sources: initialChoices.sources.map(id => ({ id, enabled: true })),
        }),
        inference_configuration: () => ({
          managed: false,
          providerLabel: configured && !offline ? 'LM Studio' : null,
          model: configured && !offline && !several ? 'qwen3.5-9b' : null,
        }),
        setup_model: args => {
          const model = (args as { input: { model: string } }).input.model;
          const chooseModel = several && !model;
          return {
            servers: [
              {
                provider: 'LM Studio',
                base: 'http://127.0.0.1:1234/v1',
                found: available,
                models: available
                  ? [
                      { id: 'qwen3.5-9b', context: 32768 },
                      ...(several
                        ? [{ id: 'Small local model', context: 4096 }]
                        : []),
                    ]
                  : [],
              },
              {
                provider: 'Ollama',
                base: 'http://127.0.0.1:11434/v1',
                found: true,
                models: [],
              },
            ],
            chooseModel,
            status:
              available && !chooseModel
                ? {
                    state: 'ready',
                    providerLabel: 'LM Studio',
                    model: model || 'qwen3.5-9b',
                    contextLength: model === 'Small local model' ? 4096 : 32768,
                  }
                : null,
          };
        },
      });
      return <Story />;
    },
  ],
} satisfies Meta<typeof OnboardingDialog>;
export default meta;
type Story = StoryObj<typeof meta>;
export const FreshStart: Story = {};
export const Ready: Story = {
  args: {
    cachedStatus: {
      model: 'qwen3.5-9b',
      providerLabel: 'LM Studio',
      state: 'ready',
      plainChatAvailable: true,
      toolCallingAvailable: true,
      jsonSchemaAvailable: true,
      contextLength: 32768,
    },
  },
  parameters: { setup: { configured: true } },
};
export const ReadyDark: Story = {
  ...Ready,
  globals: { theme: 'dark' },
};

export const SeveralModels: Story = {
  parameters: { setup: { several: true } },
};
export const Offline: Story = {
  parameters: { setup: { configured: true, offline: true } },
};
export const ServerUnavailable: Story = {
  parameters: { setup: { available: false } },
};
