# Mermaid renderer choice

`merman` =0.13.1 (MIT OR Apache-2.0), default features; `layout-elk` off. Compared with `mermaid-rs-renderer` 0.3.1 on 19
diagrams against mermaid 12.4.1 (rasterised with resvg 0.45.1, not confirmed to be GPUI's version). mmdr failed to parse
sequence (`->>+S`) and class (`<<interface>>`), broke a subgraph flowchart, and ignored `maxEdges` (60 s on a dense graph
under 20 KB). Only the dark theme was tested.

Required host work:

1. Set `themeVariables.background`; else edges outside subgraphs draw black.
2. Set `noteTextColor`, `noteBkgColor`, `noteBorderColor`, `compositeBackground`; else notes are unreadable.
3. Strip SVG `<style>` selectors containing `[...]`; usvg drops the whole rule and hollow class markers render filled.
4. Set usvg sans-serif to the app font; journey labels hard-code a font and vanish otherwise.
5. `@{ img: "/path" }` emits `<image href>` and resvg loads local files. Strip `<image>` and `<a>`, or resolve no image
   hrefs. `apps/kira-space/internal/proof/mermaid.go` does not reject `img:`.
6. Pass the app's `secure` key list (`%%{init}%%` otherwise overrides the theme). Do not set `layout: "dagre"`.

Theme values: site config, same `themeVariables`, `fontFamily`, `fontSize` as `diagramRender.ts`. Render errors show the
message and source, as today. Layout differs from mermaid.js (orthogonal edges); acceptable under the look rule.
