# Kartix Workflow Flow

This document defines the first local orchestration model inside Kartix.

It is intentionally narrower than a full DAG builder or an external orchestration daemon.

## Product Boundary

Kartix remains the controller.

Providers remain sidecar CLIs.

This flow is for registered provider surfaces that Kartix knows how to execute safely. It is not a promise that any arbitrary binary on `PATH` can join a workflow.

Current first-cut boundary:

- local workflow orchestration inside Kartix
- registered CLI providers only
- ordered stages
- parallel read-only fan-out stages
- Kartix-generated handoffs between stages

Deferred from this flow:

- arbitrary user-defined DAGs
- consensus and adjudication engines
- parallel multi-writer editing in one checkout
- OpenFang as the default controller
- Claude Code Mux as the default router

## Supported Modes

### 1. Sequential baton

Use when each step depends on the prior step's result.

Example:

1. Claude inspects the repo and proposes a plan.
2. Gemini critiques the plan and adds edge cases.
3. Codex applies the plan and reports results.

### 2. Parallel read-only fan-out

Use when several providers can inspect the same task independently before a later join step.

Example:

1. Claude and Gemini both review the codebase in parallel.
2. Codex receives Kartix's combined handoff and executes one chosen direction.

## Handoff Contract

Kartix should pass forward a structured handoff, not a raw transcript dump.

The first contract is:

- summary
- decisions
- risks
- files_touched
- commands_run
- test_results
- open_questions

The current backend stores a compact text summary per step and stage. Richer structured artifacts can be layered on next.

## Safety Rules

- Parallel stages are read-only in the first implementation.
- Any step in a parallel stage must run in `review` mode.
- Write-capable parallel stages require worktree isolation before promotion.
- A provider being detectable is not enough; it must also satisfy Kartix's workflow execution contract.

## Verification Expectations

This flow is only considered real when all of the following hold:

- sequential baton execution is proven deterministically
- parallel fan-out plus join is proven deterministically
- workflow run and step history persist to SQLite
- the shared verification path exercises those proofs

The first blocking proof lives in Rust backend tests with fake runners. Native workflow UI proof comes later.
