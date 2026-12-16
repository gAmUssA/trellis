# 0016 — Show recorded Rex rounds alongside beans

Accepted 2026-12-16

## Context

Trellis owns a separate state directory for the teams it starts. The operator also starts rounds from a lead terminal. Those rounds can have short task names unrelated to any bean. The existing usage poll already reads a board snapshot.

## Decision

Use the same background poll for task detail, reading a second board only when both homes have tasks. Match by main checkout and task id, preferring the Trellis record on a collision. Keep independent rounds read only. Bind the R key to a scrollable view that can show tasks with no matching bean. Keep the existing status and detail views for matched beans.

## Consequences

Rex and Beans remain the sources of truth. The view cannot approve a comparison, dispatch a worker or change a release decision. Older boards show only the fields they provide. Unknown versions and failed polls contribute no round detail. The operator can disable the additional board with an empty TRELLIS_ROUND_HOME.
