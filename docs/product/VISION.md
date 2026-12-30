# KAAP product vision

## The problem

Daily use of email today rests on an unsatisfying compromise. On one side, the web interfaces of the large providers force users to switch from one tab to another, make multi-account search painful and keep the whole history dependent on a connection and a single provider. On the other, traditional heavy clients or those based on Electron consume a lot of memory, age badly on mobile or introduce intermediate layers that centralize messages on third-party servers to feed notifications or artificial intelligence features.

On top of this fragmentation comes a growing loss of control: advertising trackers embedded in messages, automatic loading of remote resources and AI assistants that read inboxes without fine-grained permission or traceability.

## Target user

KAAP is aimed first at people who manage several mailboxes daily and attach concrete importance to speed, to control of their data and to software frugality:

- developers, system administrators and technical profiles working mainly on Linux, macOS or Windows;
- freelancers, researchers and small organizations that combine professional accounts (Microsoft 365, Google Workspace) and personal or self-hosted ones (IMAP/SMTP);
- privacy-conscious users who want to be able to work offline, use their archives locally and enable AI assistance only under explicit control.

## The promise

KAAP brings several mail providers together in a native, responsive and cross-platform workspace, written entirely in Rust. The messages, the search indexes and the state of the workspace reside on the user's device. The application works offline with the same fluidity as online, synchronizes only what has changed as soon as the network allows it and stays free of any hidden dependency on a third-party cloud service.

## Guiding principles

### 1. Local-first

The operational source of truth on the device is the local database. Browsing conversation threads, sorting, full-text search and writing drafts or replies must never wait for a network round trip. Actions performed offline are recorded in a persistent queue and replayed cleanly as soon as connectivity returns.

### 2. Independence from providers

Gmail, Microsoft Graph, IMAP/SMTP and possible transactional providers are each integrated in a dedicated adapter. The business domain and the local storage only handle concepts normalized by KAAP. No type coming from an external API leaks into the application core, which makes it possible to add or remove a protocol without calling the rest of the client into question.

### 3. Privacy by default

KAAP contains neither telemetry, nor usage tracking, nor a remote mirror of the mailboxes. Remote content (images, tracking pixels, external stylesheets) is blocked by default when a message is opened. Authentication secrets stay in the operating system keyring and are never stored in the SQLite database nor logged.

### 4. Permissioned and optional AI

KAAP is a complete mail client without any artificial intelligence. When a user wants to connect an external assistant or automate tasks, the exposure is done through a local and permissioned services layer (through MCP), with explicit control of the accessible accounts, a clear separation between reading and writing, and local logging of accesses.
