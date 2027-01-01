# Runway video wire contract regression

Scope: the existing single-source Runway video adapter, not full Runway feature parity.

Official references:
- [Runway API reference](https://docs.dev.runwayml.com/api/) — character performance requires a typed `reference` video object.
- [Runway generated Python SDK, character performance parameters](https://github.com/runwayml/sdk-python/blob/main/src/runwayml/types/character_performance_create_params.py) — confirms the request shape.
- [Runway generated Python SDK, video-to-video parameters](https://github.com/runwayml/sdk-python/blob/main/src/runwayml/types/video_to_video_create_params.py) — distinguishes `videoUri` and `promptVideo` by model.
- [Runway model guide, PixVerse V7](https://docs.dev.runwayml.com/guides/models/#pixverse-v7-references-and-endpoints) — identifies `promptVideo` for video-to-video.

The fixture checks the eight video-to-video rows advertised at the audited revision. It also ensures one image/video source is forwarded intact and an extra reference fails before provider dispatch. Multi-source/reference features must be implemented with model-specific contracts rather than silently dropping media. This work does not claim those additional capabilities.

The regression exercises request preparation with synthetic HTTPS URLs and no network, credentials, or billable provider requests. Rust tests and lint run in hosted CI per CONTRIBUTING.md; source inspection is not runtime verification.
