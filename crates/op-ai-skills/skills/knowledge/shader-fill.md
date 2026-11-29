---
name: shader-fill
description: Native WGSL shader fills — generative noise / aurora / glow backgrounds via the shader fill type
phase: [generation]
trigger:
  keywords: [shader, wgsl, glsl, sksl, generative, noise, grain, turbulence, feTurbulence, aurora]
priority: 28
budget: 800
category: knowledge
---

SHADER FILL (advanced — render-only):

A node fill can be a native WGSL shader or a built-in preset. Use it only
for genuinely procedural surfaces (generative noise, aurora, animated glow)
where `linear_gradient` / `radial_gradient` / `mesh_gradient` can't get
the look. For ordinary multi-hue panels PREFER `mesh_gradient` — simpler,
safer, renders everywhere. WHEN UNSURE, fall back to `linear_gradient` or
`mesh_gradient`. A shader that fails validation/compilation degrades to a
flat solid (first colour uniform, else gray). Do NOT hand-author exotic
shaders for routine UI; reach for one only on explicit
"generative/noise/aurora/shader" intent.

SHAPE (one fill entry):

```
fill: [{ type: "shader", wgsl: "<WGSL source>", uniforms: { name: value, ... } }]
```

- `wgsl` — canonical RAW WGSL fragment shader source for all new documents
  (Program I `wgpu` pipeline). Entrypoint MUST be
  `@fragment fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32>`
  returning premultiplied sRGB `vec4<f32>` (`uv` is normalized `0..1` inside
  the node box).
- `preset` — built-in procedural preset (wins over raw source when set),
  e.g. `preset: "turbulence"` (natively implemented in WGSL).
- `sksl` — legacy-compat field ONLY (deprecated; retained so old documents
  round-trip without data loss, renders as `fallback` solid on `wgpu`).
  NEVER emit `sksl` in new designs; always emit `wgsl` or `preset`.
- `uniforms` — OPTIONAL map of named uniforms: number → `f32`; number array
  `[a,b]`/`[a,b,c]`/`[a,b,c,d]` → `vec2`/`vec3`/`vec4<f32>`; hex string
  `"#rrggbb"` → `vec4<f32>` colour — the first colour uniform doubles as
  the visible fallback if compilation fails, so always include one.
- Optional `opacity` (0..1) folds into the fill alpha.
- Reserved uniforms bound by the renderer: `size: vec2<f32>` (node px) and
  `time: f32` (seconds — animates live canvas / motion export; static = 0).

KNOWN-GOOD SNIPPETS (copy verbatim, tweak colours via uniforms):

1) Vertical fade (top → bottom):

```
fill: [{ type: "shader",
  wgsl: "@fragment fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> { return mix(u.top, u.bottom, clamp(uv.y, 0.0, 1.0)); }",
  uniforms: { top: "#1e1b4b", bottom: "#0b0614" } }]
```

2) Radial glow (bright centre → dark edges):

```
fill: [{ type: "shader",
  wgsl: "@fragment fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> { let d = clamp(length(uv - vec2<f32>(0.5)) * 1.6, 0.0, 1.0); return mix(u.core, u.edge, d); }",
  uniforms: { core: "#7c3aed", edge: "#0b0614" } }]
```

3) Turbulence preset (film grain / FBM value noise):

```
fill: [{ type: "shader", preset: "turbulence",
  uniforms: { baseFrequency: [0.08, 0.08], seed: 0, numOctaves: 3 } }]
```

The loader expands this preset natively; `baseFrequency` accepts a number
or `[x,y]`, `seed` is numeric, and integer `numOctaves` is clamped to 1..6.

RULES:

- Always author `wgsl` (or `preset: "turbulence"`) for new shader fills;
  treat `sksl` as read-only legacy compatibility.
- Keep shaders simple and bounded (no unbounded loops or external textures;
  colours + math only).
