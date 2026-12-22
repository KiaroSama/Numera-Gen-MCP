# Numera Gen 2.0 in Pi

This repository packages the optional `numera-gen` workflow skill under
`skills/numera-gen/SKILL.md`. There is no Pi runtime extension to execute from this directory.
Install and register your verified signed `Numera-Gen` binary separately and point Pi at the skill
folder when you want workflow guidance for the 20 MCP/CLI/studio tools.

## Standalone installation

Copy `skills/numera-gen/` into `.pi/skills/numera-gen/` for a trusted project (or configure Pi to
discover `skills/` from a local checkout of this repository). Start a fresh session and confirm
`/skill:numera-gen` appears once.

## Update or remove

Replace or remove only the `numera-gen` skill directory and keep your installed `Numera-Gen`
binary, configuration (`config/router.json`), and output history intact.
