import { registerScrollbarScenarios } from '@workbench/testing/ui/scenarios/scrollbars';
import { test } from './fixtures';

// Thumbs hidden until the pointer is inside the scroller (base.css). Pure CSS, no IPC.

registerScrollbarScenarios({ test });
