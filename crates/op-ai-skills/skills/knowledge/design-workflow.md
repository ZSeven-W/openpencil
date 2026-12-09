---
name: openpencil-design-workflow
description: The official OpenPencil design workflow for external agents — fixed stages with entry conditions, required tools and exit gates, from delivery contract to verified handoff
phase: [planning]
trigger:
  flags: [externalAgentWorkflow]
priority: 10
budget: 2500
category: knowledge
---

# OpenPencil design workflow

Workflow version 1 · for OpenPencil 0.9.1 and later (`op --version`).

This is the single source of truth for how an agent produces or edits a
design with OpenPencil. Host plugins add only how to open the canvas and
which image generator to use; they do not change these stages. Live tool
schemas and `get_guidelines` take precedence over any bundled snapshot.

Work through the stages in order. Do not start a stage before the previous
gate passes. When a gate cannot pass, stop and tell the user why instead of
continuing on a guess.

## Stages

| Stage | Goal | Required actions | Gate to leave |
| --- | --- | --- | --- |
| 0 Contract | Agree what is delivered | Confirm page count (single or multiple), viewport, states (empty / loading / error), language, copy that must be kept, and whether `design.md` is the baseline | You can restate the contract; nothing is a silent default |
| 1 Baseline | Match the project's style | `get_editor_state`; `get_design_md`; read existing variables and components; pick a style guide or UI kit (`list_style_guides`, `list_ui_kits`) | You can name the tokens and components you will reuse |
| 2 Skeleton | Structure before decoration | `get_guidelines` for the design type (`topic: "mobile"` for phone screens); `design_skeleton` or `batch_design` for hierarchy and layout only | The structure matches stage 0's pages and viewport |
| 3 Content | Real content | `design_content` or `batch_design`, at most 25 operations per batch, reusing kit components instead of hand-made controls | Every section has real copy; no placeholder or lorem text |
| 4 Finish | Repair and deduplicate | `finalize_design` on the affected roots; on `complete: false`, fix each advisory and run it again | `finalize_design` returns `complete: true` |
| 5 Images | Fill image slots | `enrich_images` | No unexplained empty slot; every failure is listed |
| 6 Lint | Catch hard errors | `lint_document` on the affected subtree | No error-level finding |
| 7 Visual check | Prove the result | `get_screenshot` (and `snapshot_layout`), then look at the image and check it against stage 0 item by item | Every contract item passes, or each deviation is listed |
| 8 Handoff | Say what changed | Report the changes, what is saved where, remaining limits and suggested next steps | The report matches the stage 0 contract |

### Editing an existing design

For a change to part of a design, stages 0 and 1 still apply, but the target
is the current selection or the nodes the user named. Read those nodes first
and edit them in place with `batch_design` operations. Then run stages 4, 6
and 7 on the edited subtree. Do not rebuild the page.

## Never

- Default to several pages when the user did not ask for them.
- Report a design as finished while `finalize_design` returns
  `complete: false`.
- Silently switch the image generator or stock provider, or silently replace
  a failed generated image with a stock photo.
- Edit nodes outside the selection or the nodes the user named.
- Hand-draw platform chrome the runtime provides, such as the phone status
  bar.
- Automatically retry a write after a timeout; inspect the canvas first,
  because the write may already have applied.

## Self-check before handoff

Copy this list into the conversation and tick each item with its evidence:

- [ ] 0 Contract restated and confirmed
- [ ] 1 Tokens and components to reuse named
- [ ] 2 Skeleton matches the pages and viewport
- [ ] 3 No placeholder copy left
- [ ] 4 `finalize_design` returned `complete: true`
- [ ] 5 Image slots filled, failures listed
- [ ] 6 `lint_document` shows no errors
- [ ] 7 Screenshot viewed and checked against the contract
- [ ] 8 Handoff lists changes, saved files and limits
