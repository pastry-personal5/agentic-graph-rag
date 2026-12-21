# P2-M2 — Relaxed AI Qualification Architecture

Status: Active

Use an opt-in policy on the shared alt-ai client for capability inspection and one-shot dispatch. Keep the exact backend and model in saved preferences and frozen job profiles.

## Design

- Pin the alt-ai dependency revision exposing the opt-in policy. Enable it in the shared `Host::client` constructor for Settings and execution. Map the connector's explicit unqualified admission result to task readiness.
- alt-ai continues returning scoped verification when evidence exists. Its opt-in policy admits missing evidence for implemented one-shot image and schema paths. Explicit restrictions and negative evidence, capability declarations, tool isolation, local routing, request and response validation continue to apply.
- Keep the existing task shape and format selection. Video descriptions use oMLX frame requests, and Claude Code has no image path. Stopped jobs retry using their existing frozen assignments or resolve waiting categories using current preferences.
- Verify both capability inspection and dispatch against scripted providers, including the oMLX preset ID, changed Ollama digest, and Codex effort combinations. Run the applicable project validation.
