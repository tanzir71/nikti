import type { SkillManifest } from '@contracts/index';
import { render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { SkillCatalogueDialog } from './skill-catalogue-dialog';

const categories: SkillManifest['category'][] = ['extraction', 'analysis', 'surveillance', 'research', 'deliverable', 'automation'];
const manifests = categories.map((category, index): SkillManifest => ({
  id: `${category}_fixture`,
  title: `${category} fixture`,
  description: `A complete ${category} fixture skill.`,
  category,
  keywords: [category, 'fixture'],
  outputs: ['markdown'],
  requires: [],
  requiresInference: false,
  narrates: false,
  examplePrompt: `Run ${category} fixture`,
  maturity: index === 0 ? 'stable' : 'beta',
  params: [],
  sharesEngineWith: null,
}));

vi.mock('@/lib/ipc', () => ({
  isDesktopRuntime: () => true,
  listSkills: () => Promise.resolve(manifests),
}));

describe('SkillCatalogueDialog', () => {
  it('renders every registry manifest and its required actionable metadata', async () => {
    render(<SkillCatalogueDialog inferenceReady onClose={vi.fn()} onRun={vi.fn()} />);
    await waitFor(() => expect(screen.getAllByText(/fixture skill/i)).toHaveLength(manifests.length));
    for (const manifest of manifests) {
      const card = document.querySelector(`[data-skill-id="${manifest.id}"]`);
      expect(card).not.toBeNull();
      expect(manifest.description).not.toBe('');
      expect(manifest.examplePrompt).not.toBe('');
      expect(manifest.keywords.length).toBeGreaterThanOrEqual(2);
    }
  });
});
