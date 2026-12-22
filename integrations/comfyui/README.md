# Numera Gen 2.0 — Optional ComfyUI Node

This optional Python adapter lets ComfyUI call your locally installed `Numera-Gen` executable directly.

## Install

Copy `integrations/comfyui/` into your ComfyUI `custom_nodes/numera_gen/` folder and restart ComfyUI. No extra Python packages or remote model downloads are performed by this adapter.

## Usage

Add the **Numera Gen 2.0** node (`Numera Gen` category):

- Set `executable_path` to the absolute path of your installed `Numera-Gen.exe` (Windows) or `Numera-Gen` (Linux).
- Start with `tool = plan_generation` or `check_route` (free checks, zero generation requests).
- Switch to `generate_image` or `edit_image` only when ready to submit with a stable `request_id`.
- Supply optional `IMAGE` (`[B,H,W,C]`, float `[0,1]`) and `MASK` (`[B,H,W]`) inputs; each batch item is written as its own temporary PNG and cleaned up in a `finally` block.
- Output masks follow ComfyUI's convention (inverted alpha channel).

## Safety Boundaries

- Invokes `Numera-Gen call TOOL` with an argument array (`shell=False`) and JSON on stdin.
- Refuses non-allowlisted tools, non-absolute executable/config paths, oversized stdio payloads (> 8 MiB), and outputs outside the installation's `outputs/` directory.
- Blocks recursive routing from ComfyUI back into a `comfyui` connection or `workflow` model.
- Logs no provider credentials. All provider mapping, cost confirmation, receipts, and artifact validation remain inside the Rust `Numera-Gen` binary.
