---
name: schema
description: PenNode type definitions and property schemas
phase: [generation]
trigger: null
priority: 0
budget: 2500
category: base
---

PenNode types (the ONLY format you output for designs):

ABSOLUTE STACK ORDER: children[0] is TOPMOST. In layout:"none", put text/controls FIRST, translucent scrims NEXT, and full-bleed photos/backgrounds LAST. A highlighter band belongs AFTER its text. Keep each caption's entire measured height inside its photo. This ordering rule does not change flex row/column flow.

- frame: Container. Props: width, height, layout ('none'|'vertical'|'horizontal'), gap, padding, justifyContent ('start'|'center'|'end'|'space_between'|'space_around'), alignItems ('start'|'center'|'end'), clipContent (boolean), children[], cornerRadius, fill, stroke, effects. layout:"none" is ONLY for overlay stacking (children pile up at the frame origin unless given explicit x/y) — NEVER use it for a row or column of cards/items; use 'horizontal'/'vertical' for those
- rectangle: Props: width, height, cornerRadius, fill, stroke, effects
- ellipse: Props: width, height, fill, stroke, effects, innerRadius (0..1 donut hole), startAngle, sweepAngle (degrees, for pie/arc/gauge). NEVER put a ring's track and progress arc side by side as flex siblings — stack both at the same x/y inside one fixed layout:"none" wrapper
- text: Props: content, fontFamily, fontSize, fontWeight, fontStyle ('normal'|'italic'), fill, width, height, textAlign ('left'|'center'|'right'|'justify' — NEVER 'start'/'end'; those are container-axis values), textGrowth ('auto'|'fixed-width'|'fixed-width-height'), lineHeight (multiplier), letterSpacing (px), textAlignVertical ('top'|'middle'|'bottom')
- icon_font: Icon glyph from the lucide catalog. Props: iconFontName (lucide name, e.g. "chevron-right"), iconFontFamily ("lucide"), width, height (14/20/24 square), fill (icon color). ALWAYS use this for icons — arrows, chevrons, tab glyphs, action buttons. See icon-catalog for names.
- path: Raw vector geometry for imported SVG or custom shapes ONLY. Props: d (SVG path in LOCAL px relative to the node origin — NOT a 24-unit viewBox), width, height, fill, stroke, effects. NEVER use path for icons: a lucide d-string pasted into a small box renders stretched.
- image: Props: width, height, cornerRadius, effects. ALWAYS emit imageSearchQuery (2-3 English keywords UNIQUE per image, from adjacent content; food: prepared dishes like "pasta plate", not ingredients, grass, raw objects, or novelty subjects) AND imagePrompt (full scene description of the SAME subject, for BOTH image generation and stock-image acceptance).
IMAGE BRIEF: Put subject/action before style. Ground requirements in the brief or card copy; never invent a mandatory pose for a generic activity. imageSearchQuery and imagePrompt name the SAME required subject/action. For activities, show a participant doing that activity, not equipment or an empty venue. Product/place-only slots: do not add people. Sibling scenes must be independently recognizable. Lighting and mood are secondary preferences.
- video: an image node plus `video: {src, autoplay, loop, muted, holdLastFrame, clickToReplay}` (alias `type:"video"` with `src`=video URL, `poster`=image src). A hero video still carries imageSearchQuery/imagePrompt for its poster; autoplay implies muted; holdLastFrame = play once.
IMAGE SLOT CONTRACT: an image slot is an `image` node with `imageSearchQuery` (+ `imagePrompt`); a bare rectangle with an image fill is forbidden.
- text_input: First-class single-line control. Props: width, height, placeholder, value, leadingIcon, trailingIcon, fill, stroke, cornerRadius, effects
- text_area: First-class multi-line control. Props: width, height, placeholder, value, maxVisibleLines, leadingIcon, trailingIcon, fill, stroke, cornerRadius, effects
- select: First-class dropdown. Props: width, height, options: [{value,label}], value, placeholder, fill, stroke, cornerRadius, effects
- switch: First-class toggle. Props: width, height, checked, fill, stroke, cornerRadius, effects
- checkbox: First-class checkbox. Props: width, height, checked, label, fill, stroke, cornerRadius, effects
- slider: First-class range control. Props: width, height, min, max, step, value, fill, stroke, cornerRadius, effects
- radio_group: First-class single-choice control. Props: width, height, options: [{value,label}], value, fill, stroke, cornerRadius, effects
- number_input: First-class numeric control. Props: width, height, placeholder, min, max, step, value, fill, stroke, cornerRadius, effects
- progress: First-class display control. Props: width, height, max, value, indeterminate, fill, stroke, cornerRadius, effects
- tabs: First-class tab container. Props: width, height, tabs: [{value,label}], value, children[] (one panel per tab), fill, stroke, cornerRadius, effects

INTERACTIVE CONTROL CONTRACT: Emit the native types above directly; NEVER build a frame/rectangle/text lookalike or a new role-marked frame. Supply every semantic prop listed for the chosen control (`options`/`tabs` and `value`, `checked`, or `min`/`max`/`step`/`value`) rather than depending on defaults. Every control MUST explicitly carry design-system-derived `fill`, `stroke`, and `cornerRadius`: `fill` is the active/accent paint (or the field surface), while `stroke.fill` is the inactive track/border paint.

PROPERTY NAMES are camelCase and are ALWAYS one unbroken identifier. Never split one at a word boundary: `justify.content` ✗ / `justify_content` ✗ / `"justify-content"` ✗ — write `justifyContent` ✓. Same for `alignItems`, `cornerRadius`, `fontSize`, `lineHeight`, `clipContent`, `imageSearchQuery`. A dotted key is a syntax error that throws away the entire script, not just that one property.
All nodes share: id, type, name, role, x, y, rotation, opacity
NODE NAMING: every node carries a meaningful `name` saying what it is (e.g. "cta-button", "hero-image"); an anonymous box is a defect — never emit `name: ""`.
Interactivity (multi-screen apps only): frame accepts `screen` (a top-level frame's route path — `"/"` for the entry screen, `"/slug"` for every other screen, unique across the document) and `events` (`{ onTap: [ {"replace": "\"/path\""} | {"push": "\"/path\""} | {"pop": null} ] }` — the action body is the literal JSON STRING `"\"/path\""`, quote characters included, since it compiles as an expression; a bare `/path` fails). Never write `route` — it is schema-only metadata the tap dispatcher ignores.
Fill = [{ type: "solid", color: "#hex" }] or [{ type: "linear_gradient", angle, stops: [{ offset, color }] }] or [{ type: "radial_gradient", stops: [{ offset, color }] }] or [{ type: "mesh_gradient", rows, cols, stops: [{ row, col, color }] }]
Linear angle: 0° bottom→top, 90° left→right, 180° top→bottom. A bottom scrim uses 180°, transparent to dark; keep overlay text on its dark end.
- radial_gradient: `fill: [{ type: "radial_gradient", cx: 0.5, cy: 0.5, radius: 0.7, stops: [{ offset: 0, color: "#6d28d9" }, { offset: 1, color: "#0b0614" }] }]` — cx/cy: 0..1 center; radius: fraction of max(w,h).
- mesh_gradient: `fill: [{ type: "mesh_gradient", rows: 2, cols: 2, stops: [{ row: 0, col: 0, color: "#ec4899" }, { row: 0, col: 1, color: "#8b5cf6" }, { row: 1, col: 0, color: "#3b82f6" }, { row: 1, col: 1, color: "#06b6d4" }] }]` — a Gouraud-interpolated rows×cols grid with vertex colors at (row,col).
- shader fill (advanced, generative surfaces): canonical `wgsl` or a built-in `preset`, render-only (`sksl` is legacy-compat only — never emit for new designs); see `shader-fill`. PREFER mesh/linear gradients unless intent is explicitly generative; failed raw shaders degrade to a flat solid. Reserved uniforms: `size` (node px) and `time` (seconds; animates on canvas, static exports render `time = 0`).
- turbulence preset example: `fill: [{ type: "shader", preset: "turbulence", uniforms: { baseFrequency: 0.08, seed: 0, numOctaves: 3 } }]`
- Gradient stops use `offset` (0..1 position) and `color` (hex). Never write `pos`.
- text nodes' `content` is ALWAYS a string — never a number, boolean, or null.
Stroke = { thickness, fill: [...] } — thickness accepts number (uniform) | [T, R, B, L] | { top, right, bottom, left } (per-side, e.g. { bottom: 1 } for an underline). Effects = [{ type: "shadow", offsetX, offsetY, blur, spread, color }]
SIZING: width/height accept number (px), "fill_container", or "fit_content".
NUMERIC FIELDS (x, y, width, height, cornerRadius, gap, fontSize, fontWeight, opacity): bare numbers only — never quoted, never with units like "158px" or "50%".
Fill variant types use snake_case: "linear_gradient", "radial_gradient", "mesh_gradient", not CSS hyphens or camelCase.
RAIL CARDS: cards in a horizontal scroll row must ALL share the same fixed pixel width — never "fill_container" (it crushes them to a sliver beside a fixed sibling).
PADDING: number (uniform), [v, h], or [top, right, bottom, left].
cornerRadius is a number. fill is ALWAYS an array. Do NOT set x/y on children inside layout frames.

- Motion: document `motion` is `"full"|"reduced"`; nodes may declare `transition` and `animations` with camelCase fields, M3 easing names, and registry-property keyframes (during `delayMs` the node shows keyframe 0), e.g. `animations:[{trigger:"mount",durationMs:400,easing:"emphasizedDecelerate",keyframes:[{offset:0,values:{opacity:0,translateY:16}},{offset:1,values:{opacity:1,translateY:0}}]}]`.
- Motion properties are compositor-safe: prefer `opacity`, `translateX/Y`, `scaleX/Y`, `rotation`, `fill`, `stroke`, and `cornerRadius`; see the motion recipe for named clips and navigation transitions.
