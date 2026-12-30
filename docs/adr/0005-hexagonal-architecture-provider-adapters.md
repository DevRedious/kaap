# 0005: Hexagonal architecture and separate provider adapters

- **Status**: Accepted
- **Date**: 2026-12-20

## Context and problem

KAAP must successively support IMAP/SMTP (v0.1), Gmail API (v0.2) and Microsoft Graph (v0.3) while sharing the same core between desktop and mobile and allowing an MCP server to be added later. Coupling the core directly to IMAP or REST structures would make each new provider fragile and costly.

## Decision

Structure KAAP as a **hexagonal architecture** (Ports and Adapters): a pure domain (`kaap-domain`), an application layer defining traits (`kaap-app`) and one independent adapter crate per provider and per infrastructure technology.

## Alternatives considered

### Classic layered architecture centered on IMAP
- **Pros**: faster start for v0.1, fewer indirections and type conversions at the beginning.
- **Cons**: IMAP-specific concepts (`UID`, rigid hierarchical folders, MIME flags) contaminate the local database and the UI, forcing a massive refactor when Gmail (labels, `historyId`) and Microsoft Graph (`deltaLink`) arrive.

### Modular monolith without a strict crate boundary
- **Pros**: fewer `Cargo.toml` files and less trait boilerplate.
- **Cons**: architectural boundaries easy to bypass as fixes accumulate, domain tests coupled to network or SQLite dependencies, incremental compile times less well isolated.

## Consequences

- Unit tests of the domain and of the use cases run fast, with no network and no real SQLite database.
- Each provider adapter carries its own translation logic to the normalized KAAP model and its HTTP/protocol dependencies.
- In return, the team accepts a more demanding initial modeling phase and a mapping cost between domain types and external types.
