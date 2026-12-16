# Provider integration strategy

Each adapter declares capabilities and maps provider-specific semantics to application operations. Unsupported actions must be visible, not silently emulated.

## Gmail
Official Gmail API, native OAuth with PKCE and system browser, minimal scopes, History API incremental sync, Pub/Sub push only through a backend receiver. Gmail labels remain provider state; KAAP workspaces are local organization.

## Microsoft
Microsoft Graph mail APIs, native/public-client OAuth, Delta Query reconciliation, and change notifications with explicit subscription lifecycle and an externally reachable endpoint.

## IMAP and SMTP
Discover capabilities before selecting auth/sync behavior. Prefer TLS and OAuth2 where supported. Track UIDVALIDITY and mailbox identity. Handle IDLE, folder encodings, server limits and partial MIME availability. Receiving (IMAP) and sending (SMTP) are independent.

## Brevo and Resend
These are transactional services, not automatically general-purpose mailboxes. Inbound parsing requires configured receiving domains/routes and webhook processing. Delivery, bounce, complaint and inbound-message events are distinct.

## Testing
Use synthetic fixtures and provider test accounts. Document API versions, scopes, quotas, event expiry, signature verification, retries and known limitations before release.
