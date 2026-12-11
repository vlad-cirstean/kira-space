import type { AppMode } from '@shared/domain/mode';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import type { ModeRegistry } from '@workbench/modes';
import { defineAsyncComponent } from 'vue';
import AdeView from '../ade/AdeView.vue';

export const CONNECTION_PANEL_MODES: ReadonlySet<AppMode> = new Set(['studio', 'api', 'docker']);

export const MODE_ORDER: AppMode[] = ['ade', 'automations', 'studio', 'api', 'docker', 'git'];

export const MODES: ModeRegistry<AppMode> = {
  git: {
    get label() {
      return t('common.module.git.label');
    },
    icon: 'source-control',
    panel: defineAsyncComponent(() => import('../repo/GitPanel.vue')),
    start: defineAsyncComponent(() => import('../repo/GitStart.vue')),
    newTab: defineAsyncComponent(() => import('../repo/GitNewTab.vue')),
  },
  // A full-area view: no left panel, no tab strip, no tabs.
  ade: {
    get label() {
      return t('common.module.agents.label');
    },
    icon: 'robot',
    layout: 'full',
    view: AdeView,
  },
  automations: {
    get label() {
      return t('common.module.automations.label');
    },
    icon: ICON.runs,
    panel: defineAsyncComponent(() => import('@workbench/automations/AutomationsPanel.vue')),
    start: defineAsyncComponent(() => import('@workbench/automations/AutomationsStart.vue')),
    newTab: defineAsyncComponent(() => import('@workbench/automations/AutomationsNewTab.vue')),
  },
  studio: {
    get label() {
      return t('studio.mode.studio.label');
    },
    icon: 'database',
    panel: defineAsyncComponent(() => import('../studio/workbench/panels/ProjectPanel.vue')),
    start: defineAsyncComponent(() => import('../studio/workbench/panels/StudioStart.vue')),
  },
  api: {
    get label() {
      return t('studio.mode.api.label');
    },
    icon: 'globe',
    panel: defineAsyncComponent(() => import('../studio/api/CollectionsPanel.vue')),
    start: defineAsyncComponent(() => import('../studio/api/ApiStart.vue')),
    newTab: defineAsyncComponent(() => import('../studio/api/ApiNewTab.vue')),
  },
  docker: {
    get label() {
      return t('common.product.docker.label');
    },
    icon: 'vm',
    tabStrip: false,
    panel: defineAsyncComponent(() => import('../studio/docker/DockerPanel.vue')),
    start: defineAsyncComponent(() => import('../studio/docker/DockerView.vue')),
  },
};
