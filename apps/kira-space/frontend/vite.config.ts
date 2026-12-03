import { defineAppViteConfig } from '../../../packages/workbench/src/viteAppConfig.ts';

// Root is this directory (the Wails `frontend/` slot) so `dist` lands where main.go's
// `//go:embed all:frontend/dist` can reach it — Go's embed cannot
// escape its package directory. Config body is workbench's defineAppViteConfig; dev-server port is
// Taskfile.yml's VITE_PORT default (9246).
export default defineAppViteConfig({ app: 'kira-space', port: 9246, configUrl: import.meta.url });
