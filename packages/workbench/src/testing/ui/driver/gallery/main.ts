import { i18n } from '@theme/i18n';
import { createPinia } from 'pinia';
import { type Component, createApp } from 'vue';
import '@workbench/workbench.css';

// Test only: the one page the build picked (`__GALLERY_PAGE__`), mounted with the plugins the app
// installs.
const pages = import.meta.glob<{ default: Component }>('./pages/*Page.vue', { eager: true });
const page = pages[`./pages/${__GALLERY_PAGE__}Page.vue`];
if (!page) throw new Error(`no gallery page ${__GALLERY_PAGE__}`);
createApp(page.default).use(i18n).use(createPinia()).mount('#app');
