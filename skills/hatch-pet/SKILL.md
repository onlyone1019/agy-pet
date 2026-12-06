---
name: hatch-pet
description: Create, validate, visually QA, and install custom v2 animated desktop pets for Agy Pet (100% Codex 8x11 spritesheet format compatible) from text prompts, brand cues, or reference images. Use whenever the user asks to hatch, design, draw, or turn a character/image into an Agy Pet desktop companion.
---

# Hatch Pet (Agy Pet v2 Spritesheet Workflow)

Create a polished, Codex-compatible **v2 animated desktop pet** (`1536×2288`, 8 columns × 11 rows, `192×208` per cell, `spriteVersionNumber: 2`) and install it directly into `~/.antigravity/pets/<pet-id>/`.

## 1. Core Principles (Learned from Production Pet Pipelines)

- **Never ask an image model to generate the entire 8×11 atlas in one shot.** Always decompose into a canonical `base` reference first, then generate individual horizontal row strips grounded on `canonical-base.png`.
- **Isolate image generation**: Delegate visual generation to Antigravity's `image-generator` subagent (one focused job per strip) so the main conversation stays clean; inspect only the final contact sheet / key QA frames.
- **Any pet-safe style is welcome**: pixel art, chibi, plush, clay, sticker, flat-vector, 3D toy, ink, or painterly — as long as the silhouette is compact, readable at `192×208`, and consistent across all rows.
- **Strict transparency & chroma discipline**:
  - Generate every base and row strip on a flat, high-contrast chroma-key background (e.g., pure `#00FF00` green or `#FF00FF` magenta — pick a color NOT present in the character!).
  - **Avoid** cast floor shadows, drop shadows, soft outer glows/auras, detached floating stars/sparkles, speed lines, text/labels, visible grid boxes, or checkerboard backgrounds — they break clean chroma-key extraction and cell alignment.
  - Keep every effect (e.g., sweat drop, tool, ribbon) physically attached to or overlapping the character silhouette inside its own `192×208` slot.
  - Reject any accidental transparent holes inside the filled body silhouette.

## 2. Standard v2 Atlas Contract (`1536 × 2288`, `8 × 11`)

Every cell is **`192 × 208` px**, horizontally centered and bottom-anchored (~8–12px above the cell bottom) so the pet stands cleanly on the Agy Pet dock pill. Unused trailing cells in a row must be 100% transparent.

| Row | State | Frames | Visual & Motion Discipline |
| :--- | :--- | :---: | :--- |
| **0** | `idle` | 6 | Calm, low-distraction breathing / gentle bob / subtle blink (visible micro-variation; no waving, walking, or props). |
| **1** | `running-right` | 8 | Directional walk/run facing and traveling **right** with alternating stride cadence. |
| **2** | `running-left` | 8 | Directional walk/run facing and traveling **left** (may mirror approved `running-right` ONLY if character & props are symmetric). |
| **3** | `waving` | 4 | Friendly greeting wave via hand/paw/limb pose only (no floating wave lines). |
| **4** | `jumping` | 5 | Joyful vertical hop for task completion (show height via body position; no floor shadow/dust). |
| **5** | `failed` | 8 | Dizzy / flustered / sweat-drop error reaction (attached effects only; no floating red X). |
| **6** | `waiting` | 6 | Expectant thinking / waiting pose distinct from `idle` and `review`. |
| **7** | `running` | 6 | Focused active task work (coding, processing, tinkering) — **NOT** literal jogging! |
| **8** | `review` | 6 | Focused inspection / reading lean / head tilt (do not invent unrelated props unless part of base identity). |
| **9** | `look-1..8` | 8 | 8 clockwise/counter-clockwise look directions (`0°` up → `22.5°` steps through `157.5°`), synthesized from 4 approved cardinal anchors (`000` up, `090` right, `180` down, `270` left). |
| **10** | `look-9..16` | 8 | Remaining 8 look directions (`180°` → `337.5°`), grounded on approved cardinals + row 9 for scale and continuity. |

## 3. Step-by-Step Hatching Workflow

Use `update_steps` with 4 clear user-facing milestones:
1. **Preparing `<Pet>` concept & run folder**
2. **Generating `<Pet>` canonical base look**
3. **Generating & aligning all 11 animation rows**
4. **Validating, QA-checking, and activating `<Pet>`**

### Step 1: Plan & Ground
- Infer or confirm `id` (lowercase kebab-case, e.g. `cyber-shiba`), `displayName`, `description`, style, and chroma-key background color.
- Create a working scratch folder under `<Artifact Directory Path>/scratch/hatch-<pet-id>/`.

### Step 2: Canonical Base (`base`)
- Invoke the `image-generator` subagent to generate a single centered, full-body front-facing character on a flat solid chroma-key background (passing any user reference image).
- Save as `canonical-base.png`. This image is the **authoritative identity lock** attached to every subsequent row strip.

### Step 3: Generate & Extract Row Strips
- Generate standard rows `0–8` (up to 3 `image-generator` calls in parallel), always attaching `canonical-base.png` and specifying exact frame count, evenly spaced horizontal strip layout, zero borders/grids/labels, and the exact same chroma-key background.
- For rows `9–10` (16 look directions): first generate a 4-pose cardinal anchor strip (`up`, `right`, `down`, `left`) grounded on `canonical-base.png`, then synthesize row 9 (8 poses) and row 10 (8 poses) from those approved cardinals.
- **Deterministic Post-Processing (Python/Pillow or Node)**:
  1. Flood-fill / chroma-key remove the solid background + run edge-local green/magenta despill so zero fringe remains.
  2. Slice each strip into its exact frame count, compute a **shared scale & bottom baseline** across all frames (using bounding-box alignment so the pet never jitters between rows!), and paste into a `1536×2288` transparent RGBA canvas (`192×208` cells).
  3. *(For retro geometric pixel-art mascots)*: You may alternatively write a deterministic Node/Python pixel-art renderer on a `48×52` logical grid upscaled 4× nearest-neighbor to `192×208` for razor-sharp, zero-fringe pixel art.

### Step 4: Package, Validate & Activate
1. Write `~/.antigravity/pets/<pet-id>/pet.json` and `spritesheet.png` (or `spritesheet.webp`):
   ```json
   {
     "id": "<pet-id>",
     "displayName": "<Display Name>",
     "description": "<One-sentence description>",
     "spriteVersionNumber": 2,
     "spritesheetPath": "spritesheet.png"
   }
   ```
2. Run the bundled validator:
   ```bash
   node ~/.gemini/config/plugins/agy-pet/bin/validate-pet.mjs ~/.antigravity/pets/<pet-id>
   ```
3. Visually inspect the assembled atlas (or a quick contact sheet) to confirm clean transparency, zero cut-off limbs, and consistent proportions.
4. Activate immediately on the user's desktop:
   ```bash
   node ~/.gemini/config/plugins/agy-pet/bin/pet-ctl.mjs switch <pet-id>
   ```
