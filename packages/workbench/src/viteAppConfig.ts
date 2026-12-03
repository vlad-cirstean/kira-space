import { fileURLToPath } from 'node:url';
import tailwindcss from '@tailwindcss/vite';
import vue from '@vitejs/plugin-vue';
import { defineConfig, type UserConfigExport } from 'vite';

interface DefineAppViteConfigOptions {
  /** This app's directory under `apps/`: the segment wails3's `-b` generator writes the
   * module's `internal/` bindings tree under. The Go module path stays "kira-studio". */
  app: string;
  /** Default dev port when `WAILS_VITE_PORT` is unset (`wails3 dev` exports it; the Taskfile
   * passes it on the CLI). */
  port: number;
  /** The calling vite.config.ts's `import.meta.url`; every alias resolves relative to it. */
  configUrl: string;
}

// The shared vite config shape, called from the app's vite.config.ts; only the dev-server port and
// the bindings path's app segment vary.
export function defineAppViteConfig({
  app,
  port,
  configUrl,
}: DefineAppViteConfigOptions): UserConfigExport {
  return defineConfig(({ command }) => {
    // `serve` (`wails3 dev`) runs docs/PERF.md's scroll protocol. KIRA_DEBUG_HOOKS adds built
    // bundles needing window.__kira* hooks (build:dev, build:test); production compiles them out.
    const debugHooks = command === 'serve' || process.env.KIRA_DEBUG_HOOKS === '1';
    return {
      base: './',
      plugins: [
        {
          // Bindings import "/wails/runtime.js", resolved by Wails' asset server. `external: true`
          // keeps it literal in dev and build; `rollupOptions.external` covers only build.
          name: 'external-wails-runtime',
          enforce: 'pre',
          resolveId(id) {
            if (id.startsWith('/wails/')) return { id, external: true };
          },
        },
        vue(),
        tailwindcss(),
      ],
      // `wails3 dev` exports WAILS_VITE_PORT and proxies the asset server to it; the Taskfile
      // passes the same port on the CLI. Both are set so neither path picks a different one.
      server: {
        host: '127.0.0.1',
        port: Number(process.env.WAILS_VITE_PORT) || port,
        strictPort: true,
      },
      resolve: {
        alias: {
          // shadcn-vue's generated-component alias, for what `bunx shadcn-vue add` writes; existing
          // source keeps relative imports.
          '@': fileURLToPath(new URL('./src', configUrl)),
          '@shared': fileURLToPath(new URL('../../../packages/shared', configUrl)),
          // Shared theme/shadcn-vue/primitive source, imported rather than copied.
          '@theme': fileURLToPath(new URL('../../../packages/theme/src', configUrl)),
          // Workbench tier shared by both apps, imported not copied. Same alias shape as the theme
          // one: its files import theme and shared specifiers, which only resolve through this table.
          '@workbench': fileURLToPath(new URL('../../../packages/workbench/src', configUrl)),
          '@bindings': fileURLToPath(
            new URL(
              `./bindings/github.com/kirathecat/kira-studio/apps/${app}/internal/bridge`,
              configUrl,
            ),
          ),
          '@bindings-internal': fileURLToPath(
            new URL(`./bindings/github.com/kirathecat/kira-studio/apps/${app}/internal`, configUrl),
          ),
        },
      },
      define: {
        __KIRA_DEBUG_HOOKS__: JSON.stringify(debugHooks),
        __VUE_I18N_FULL_INSTALL__: false,
        __VUE_I18N_LEGACY_API__: false,
        __INTLIFY_PROD_DEVTOOLS__: false,
      },
      build: {
        outDir: 'dist',
        emptyOutDir: true,
      },
    };
  });
}
