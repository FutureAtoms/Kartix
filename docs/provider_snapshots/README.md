# Provider Snapshot Baselines

This directory stores hash baselines for the weekly `docs-drift` workflow.

- Use `bash scripts/docs-drift.sh update` to refresh baselines from upstream docs.
- Use `bash scripts/docs-drift.sh` to compare current upstream content to the stored hashes.
- Missing baseline files are treated as an explicit setup gap, not as proof that docs are unchanged.
