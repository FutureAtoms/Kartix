# Upstream Research Mirrors

This directory is for **research mirrors only**.

Purpose:

- inspect upstream capability surfaces
- compare licenses and architecture boundaries
- track update cadence and release churn
- support strategy docs such as [UPSTREAM_INTEGRATION_STRATEGY.md](/Users/abhilashchadhar/uncloud/taurminal/docs/UPSTREAM_INTEGRATION_STRATEGY.md)

These mirrors are **not** product dependencies.

Rules:

- do not vendor these repos into Kartix runtime source
- do not import application code from these products into Kartix
- use them for clean-room study, adapter design, and capability comparison
- update them with `bash scripts/sync-upstreams.sh`
- see `upstreams.lock.tsv` for the current pinned mirror state
