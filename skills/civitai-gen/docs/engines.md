# Civitai & Civitai.red Ecosystems

Reference adapted from the official MIT `civitai/civitai-gen-skill` documentation for use with Numera Gen MCP's native Rust `civitai` wire contract.

| Model ID | Ecosystem | Best for | Notes |
| --- | --- | --- | --- |
| `flux2/klein` | Flux.2 | General photoreal & fast drafts | Default engine (`engine: "flux2"`, `model: "klein"`) |
| `flux1/dev` | Flux.1 | Prompt adherence & typography | Higher fidelity open-weight baseline |
| `sdxl/base` | SDXL 1.0 | Large checkpoint & LoRA ecosystem | Standard `1024×1024` |
| `pony/v6` | Pony (SDXL-family) | Stylized & anime characters | Match LoRAs to Pony base |
| `illustrious/v1` | Illustrious (SDXL-family) | Anime illustration & cel shading | Match LoRAs to Illustrious base |

## Compatibility rule

Always match a LoRA's base model to the checkpoint ecosystem (for example, do not mix SDXL LoRAs with Flux checkpoints). Use `CIVITAI_API_KEY` with `Authorization: Bearer` and set `CIVITAI_BASE_URL=https://civitai.red` when targeting Civitai.red.

Upstream documentation: <https://developer.civitai.com/orchestration/recipes>
