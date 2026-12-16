# Mobile application

This directory reserves the future mobile application shell.

The mobile target will share the Rust domain, application, provider, storage, and synchronization crates where platform APIs permit, while using a touch-first navigation and interaction model.

No Android or iOS target is implemented yet. Before choosing the UI framework, validate:
- Android and iOS builds and packaging.
- Secure credential storage.
- Push notifications and background execution constraints.
- Offline database protection and backups.
- Accessibility and touch interaction.
