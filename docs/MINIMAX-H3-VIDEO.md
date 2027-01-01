# MiniMax H3 video wire contract

Direct MiniMax H3, H3 Highspeed, H3 Lite and H3 Max use the v2 video API.
The existing MiniMax Hailuo 2.3 path remains on v1, as do existing speech and
image routes. The default MiniMax API prefix is still /v1; the H3-specific
transport derives /v2 from the pinned connection, preserving its origin and
any path prefix preceding /v1. A custom API prefix already mapped to v2 is
used as configured.

- H3 text-to-video uses a text content item, a concrete ratio (16:9 by default),
  a resolution (768p by default), and an integer duration (6 seconds by default).
- Image-to-video uses one existing public HTTPS image as the first frame,
  and the provider derives aspect ratio from the source. An explicit ratio is
  rejected rather than silently ignored. No implicit upload is added.
- Resolution is serialized with the provider's capitalized suffix. The four
  model-specific resolution and duration limits are reflected in catalog controls.
- Optional generate_audio is a Boolean. The legacy prompt_optimizer field is
  not part of this H3 API.
- The creation response contains task_id. New H3 jobs store a v2 handle marker,
  then poll the same pinned connection and require the expected task and model
  before extracting the video URL. Previous jobs without the marker retain
  the old v1 polling path. No additional paid submissions are made.
- This change intentionally does not add reference-to-video, last-frame-only
  or first-and-last-frame workflows, additional H3 variants, or provider cancellation.

Official reference:
[Create Video Generation Task](https://platform.minimax.io/docs/api-reference/video-generation-v2-create);
[Query Task](https://platform.minimax.io/docs/api-reference/video-generation-v2-query).

Validation: deterministic Rust request, URL, handle and response fixtures are
included. Native compilation and test execution are hosted CI only, per
CONTRIBUTING.md. No live paid generation was submitted.
