# P959 stream 6 web-only tests

Tagged `@web`. Paths are under `apps/kira-space/tests/ui/studio/`.

| File | Test | Why |
|---|---|---|
| approvals-exec-layout | the raw command toggle is sentence case at the value edge | reads `text-transform` |
| approvals-sections | an opened stored row puts its field in the same column | reads `display` |
| autocomplete | the FILTER label lights up, an idle blur is a no-op | `blur`, class colour state |
| autocomplete | Copy document surfaces a rejected clipboard write | replaces the browser clipboard |
| autocomplete | both popups render in the same data font | reads `font-family` |
| consistency-docker-automations | docker origin icons are codicons, not lucide svgs | asserts the web icon library |
| e2e-kept-expiry | the retention setting is sent as the recorded patch | `blur` |
| font-roles | data surfaces render in the data font | reads `font-family` |
| font-roles | chrome renders in the interface font | reads `font-family`, root CSS variable |
| leaks | tab/store symmetry, connection delete purges the tree | reads JS retention hooks of the web app |
| mode-switch | a mode tab's icon renders at its own design size | screenshot pixel read |
| scroll-trace | `__kiraScrollTrace` inert until start | web-only scroll trace hook |
| tab-switch-retention | a gRPC tab keeps its schema after six minutes away | `clock.setFixedTime` |
| tabs | the tab strip scrolls once tabs overflow it | reads `overflow-x` |
| ui-leftovers-docker-automations | ANSI colour renders as styled spans | reads the `style` attribute |
| ui-leftovers-docker-automations | the run log keeps ANSI colour | reads the `style` attribute |
| workbench | inset from the window edge | reads `padding` |
| workbench | scrollbar corner is not opaque white | WebKit pseudo-element |
