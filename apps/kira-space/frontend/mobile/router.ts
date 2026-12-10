import type { MessageKey } from '@theme/i18n';
import { createRouter, createWebHistory } from 'vue-router';
import AppShell from './AppShell.vue';
import ActivityScreen from './screens/ActivityScreen.vue';
import LaterScreen from './screens/LaterScreen.vue';
import NeedsScreen from './screens/NeedsScreen.vue';
import PairScreen from './screens/PairScreen.vue';
import PlanScreen from './screens/PlanScreen.vue';
import TaskScreen from './screens/TaskScreen.vue';
import TerminalScreen from './screens/TerminalScreen.vue';
import { useAuthStore } from './state/auth';

declare module 'vue-router' {
  interface RouteMeta {
    /** Header title of the screen: the tab it belongs to. */
    titleKey?: MessageKey;
  }
}

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/pair', name: 'pair', component: PairScreen },
    { path: '/terminal/:sessionId', name: 'terminal', component: TerminalScreen, props: true },
    {
      path: '/',
      name: 'home',
      component: AppShell,
      redirect: '/needs',
      children: [
        { path: 'needs', component: NeedsScreen, meta: { titleKey: 'space.common.needYou.label' } },
        { path: 'plan', component: PlanScreen, meta: { titleKey: 'space.common.plan.label' } },
        { path: 'later', component: LaterScreen, meta: { titleKey: 'common.later.label' } },
        {
          path: 'activity',
          component: ActivityScreen,
          meta: { titleKey: 'mobile.tabs.activity.label' },
        },
        {
          path: 'task/:taskId',
          name: 'task',
          component: TaskScreen,
          meta: { titleKey: 'space.common.plan.label' },
        },
      ],
    },
  ],
});

// Every route but /pair needs a paired device; the first navigation waits for `/api/me`.
router.beforeEach(async (to) => {
  const auth = useAuthStore();
  if (auth.phase === 'checking') await auth.check();
  if (to.name !== 'pair' && auth.phase !== 'paired') return { name: 'pair' };
  if (to.name === 'pair' && auth.phase === 'paired') return { name: 'home' };
  return true;
});
