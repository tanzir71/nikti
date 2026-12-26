import { useUiStore } from '@/store/ui-store';
import { applyTheme } from './theme';

// Both desktop windows use the same synchronously restored preference.
applyTheme(useUiStore.getState().theme);
