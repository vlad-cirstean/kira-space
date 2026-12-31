import { adeReaderKey } from '@ade/reader';
import { repoNamesKey, taskReviewPrefix } from '@ade/readQueries';
import { installAdeReadSignals } from '@ade/readSignals';
import { agentInfoSchema } from '@shared/domain/agent';
import { i18n } from '@theme/i18n';
import { agentControlKey } from '@workbench/agent/agentInfo';
import { approvalsControlKey } from '@workbench/approvals/approvalsQueries';
import { provideShellServices } from '@workbench/bootstrapShell';
import { createQueryClient } from '@workbench/state/queryClient';
import { createPinia } from 'pinia';
import { createApp } from 'vue';
import App from './App.vue';
import { httpAdeReader } from './api/adeReader';
import { httpApprovalsControl } from './api/approvals';
import { onChannel, sseSignalSource } from './api/events';
import { getJson, setUnauthorizedHandler } from './api/http';
import { router } from './router';
import { useAuthStore } from './state/auth';
import { installPhoneReadSignals } from './state/usePhoneStatus';
import './styles.css';

// Reads are push-invalidated (staleTime Infinity); a reconnect or refocus refetches the rest.
const queryClient = createQueryClient({ remote: true });
installAdeReadSignals(queryClient, sseSignalSource);
installPhoneReadSignals(queryClient);
onChannel('kira:adetask:repos', () => {
  void queryClient.invalidateQueries({ queryKey: repoNamesKey, exact: true });
});
// The push names a git repo and branch, not a task.
onChannel('kira:adetask:review', () => {
  void queryClient.invalidateQueries({ queryKey: taskReviewPrefix });
});

const pinia = createPinia();
const app = createApp(App);
app.use(i18n);
app.use(pinia);
provideShellServices(app, queryClient);
app.provide(adeReaderKey, httpAdeReader);
// No setting stores a conversation's provider: both reads name the active one.
const agentInfo = () => getJson('/api/agent/info').then((r) => agentInfoSchema.parse(r));
app.provide(agentControlKey, {
  agentInfo,
  agentInfoFor: agentInfo,
  agentList: () => Promise.resolve([]),
});
app.provide(approvalsControlKey, httpApprovalsControl);
setUnauthorizedHandler((code) => useAuthStore(pinia).onUnauthorized(code));
app.use(router);
app.mount('#app');
