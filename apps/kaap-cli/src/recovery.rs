//! Interactive flows for the offline recovery code (`recovery create`, `recovery restore`).
//!
//! The terminal is reached through [`RecoveryTerminal`] so that the flows can be tested
//! without a real terminal, a real keyring, or the default profile.

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use kaap_core::{ExposeSecret, SecretStore, SecretString};
use kaap_store::{
    RecoveryCode, RecoveryError, check_recovery_creation, check_recovery_restore,
    create_recovery_file, pick_confirmation_groups, recovery_file_path, restore_master_key,
};

const MAX_GROUP_ATTEMPTS: usize = 3;

/// Terminal operations needed by the recovery flows.
pub(crate) trait RecoveryTerminal {
    /// Tells whether both standard input and standard output are terminals.
    fn is_interactive(&self) -> bool;
    /// Prints a line on standard output.
    fn show(&mut self, text: &str) -> Result<()>;
    /// Prompts and reads a line with echo.
    fn ask_visible(&mut self, prompt: &str) -> Result<SecretString>;
    /// Prompts and reads a line without echo.
    fn ask_hidden(&mut self, prompt: &str) -> Result<SecretString>;
}

/// Real terminal backed by standard input and output.
pub(crate) struct StdTerminal;

impl RecoveryTerminal for StdTerminal {
    fn is_interactive(&self) -> bool {
        std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
    }

    fn show(&mut self, text: &str) -> Result<()> {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{text}").context("failed to write to the terminal")
    }

    fn ask_visible(&mut self, prompt: &str) -> Result<SecretString> {
        let mut out = std::io::stdout().lock();
        write!(out, "{prompt}").context("failed to write to the terminal")?;
        out.flush().context("failed to write to the terminal")?;
        drop(out);
        let mut line = String::new();
        std::io::stdin()
            .read_line(&mut line)
            .context("failed to read from the terminal")?;
        Ok(SecretString::from(line))
    }

    fn ask_hidden(&mut self, prompt: &str) -> Result<SecretString> {
        rpassword::prompt_password(prompt)
            .map(SecretString::from)
            .context("failed to read hidden input from the terminal")
    }
}

/// Result of the creation flow.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CreationOutcome {
    /// The code was confirmed and the recovery file was written at this path.
    Created(PathBuf),
    /// The user did not confirm the code. Nothing was written.
    Abandoned,
}

/// Shows a new recovery code once, asks the user to retype two random groups, and
/// writes `recovery.key` only after that confirmation.
pub(crate) async fn run_recovery_creation(
    db_path: &Path,
    secrets: &dyn SecretStore,
    replace: bool,
    terminal: &mut dyn RecoveryTerminal,
) -> Result<CreationOutcome> {
    if !terminal.is_interactive() {
        bail!(
            "refusing to display a recovery code: standard input and output must be a terminal \
             (no pipe, no redirection)"
        );
    }
    check_recovery_creation(db_path, secrets, replace)
        .await
        .map_err(|err| anyhow!(format_recovery_error(&err)))?;

    let code = RecoveryCode::generate();
    terminal.show("")?;
    terminal.show("Your offline recovery code (shown only once, never stored by KAAP):")?;
    terminal.show("")?;
    terminal.show(&format!("    {}", code.to_display().as_str()))?;
    terminal.show("")?;
    terminal.show(
        "Write it down and keep it away from this device. With this code and the file \
         'recovery.key', the local database can be decrypted.",
    )?;
    terminal.show("To confirm that you wrote it down, retype two of its groups.")?;

    for index in pick_confirmation_groups() {
        if !confirm_group(&code, index, terminal)? {
            terminal.show("The code was not confirmed. No recovery file was written.")?;
            return Ok(CreationOutcome::Abandoned);
        }
    }

    let written = create_recovery_file(db_path, secrets, &code, replace)
        .await
        .map_err(|err| anyhow!(format_recovery_error(&err)))?;
    terminal.show(&format!("Recovery file written: {}", written.display()))?;
    terminal.show(
        "The code is still visible above: clear the screen and the terminal scrollback \
         (and any session log) once it is written down.",
    )?;
    if replace {
        terminal.show(
            "Note: an older copy of 'recovery.key' still opens the database with the old code. \
             Delete such copies (backups included).",
        )?;
    }
    Ok(CreationOutcome::Created(written))
}

fn confirm_group(
    code: &RecoveryCode,
    index: usize,
    terminal: &mut dyn RecoveryTerminal,
) -> Result<bool> {
    for attempt in 1..=MAX_GROUP_ATTEMPTS {
        let answer = terminal.ask_visible(&format!(
            "Group {} of {}: ",
            index + 1,
            RecoveryCode::GROUP_COUNT
        ))?;
        if code.group_matches(index, answer.expose_secret()) {
            return Ok(true);
        }
        if attempt < MAX_GROUP_ATTEMPTS {
            terminal.show("That does not match. Try again.")?;
        }
    }
    Ok(false)
}

/// Asks for the recovery code without echo and restores the master key in `secrets`.
pub(crate) async fn run_recovery_restore(
    db_path: &Path,
    secrets: &dyn SecretStore,
    terminal: &mut dyn RecoveryTerminal,
) -> Result<()> {
    check_recovery_restore(db_path, secrets)
        .await
        .map_err(|err| anyhow!(format_recovery_error(&err)))?;

    let typed = terminal.ask_hidden("Recovery code (input hidden): ")?;
    let code = RecoveryCode::parse(typed.expose_secret())
        .map_err(|err| anyhow!(format_recovery_error(&err)))?;
    restore_master_key(db_path, secrets, &code)
        .await
        .map_err(|err| anyhow!(format_recovery_error(&err)))?;
    terminal.show("Master key restored in the OS keyring. The local database is unlocked.")
}

/// Offers the creation flow after a first account was added. Never fails the caller:
/// any refusal, abandon, or error ends with a warning and the profile stays usable.
pub(crate) async fn offer_recovery_after_first_account(
    db_path: &Path,
    secrets: &dyn SecretStore,
    terminal: &mut dyn RecoveryTerminal,
) -> Result<()> {
    let existing = recovery_file_path(db_path);
    if existing.try_exists().unwrap_or(false) {
        return terminal.show(&stale_recovery_file_warning(&existing));
    }
    if !terminal.is_interactive() {
        return terminal.show(&no_recovery_warning("this session is not a terminal"));
    }
    let answer = terminal.ask_visible("Create an offline recovery code now? [Y/n] ")?;
    let refused = matches!(
        answer.expose_secret().trim().to_ascii_lowercase().as_str(),
        "n" | "no" | "non"
    );
    if refused {
        return terminal.show(&no_recovery_warning("you declined"));
    }
    match run_recovery_creation(db_path, secrets, false, terminal).await {
        Ok(CreationOutcome::Created(_)) => Ok(()),
        Ok(CreationOutcome::Abandoned) => {
            terminal.show(&no_recovery_warning("the code was not confirmed"))
        }
        Err(err) => terminal.show(&no_recovery_warning(&err.to_string())),
    }
}

/// Warning shown when a recovery file is already present next to a profile that just
/// received its first account. Nothing is deleted or replaced automatically.
fn stale_recovery_file_warning(path: &Path) -> String {
    format!(
        "WARNING: a recovery file already exists at '{}'. It may belong to a previous \
         database and may not open this one. No recovery code was created and the file was \
         left untouched. Move it next to the database it belongs to (keep them together), \
         then run `kaap-cli recovery create` for this profile.",
        path.display()
    )
}

fn no_recovery_warning(reason: &str) -> String {
    format!(
        "WARNING: no recovery code was created ({reason}). The profile is usable, but if the \
         OS keyring entry is lost the local database cannot be decrypted. Run \
         `kaap-cli recovery create` to create one."
    )
}

/// Renders a recovery error for the user. Never includes any secret.
pub(crate) fn format_recovery_error(err: &RecoveryError) -> String {
    match err {
        RecoveryError::DatabaseMissing { db_path } => format!(
            "no KAAP profile found at '{}': add an account first with `kaap-cli account add`",
            db_path.display()
        ),
        RecoveryError::RecoveryFileMissing { path } => format!(
            "no recovery file found at '{}': without it the recovery code cannot be used",
            path.display()
        ),
        RecoveryError::RecoveryFileExists { path } => format!(
            "a recovery file already exists at '{}': pass --replace to issue a new code \
             (the previous code will stop working with the new file). Careful: if that file \
             belongs to a previous database, replacing it makes that database unrecoverable. \
             In that case move the file next to its database first, then run \
             `kaap-cli recovery create` without --replace",
            path.display()
        ),
        RecoveryError::MasterKeyMissing => "the master key is missing from the OS keyring: run \
             `kaap-cli recovery restore` with your recovery code first"
            .to_string(),
        RecoveryError::MasterKeyPresent => "a master key is already present in the OS keyring: \
             nothing to restore, and it is never overwritten"
            .to_string(),
        RecoveryError::InvalidCodeFormat => "the recovery code must contain 32 letters and \
             digits (8 groups of 4); spaces, dashes, and case are ignored"
            .to_string(),
        RecoveryError::InvalidCodeOrFile => "wrong recovery code or altered recovery file: \
             nothing was changed"
            .to_string(),
        RecoveryError::KeyDoesNotOpenDatabase => "the master key does not open this database \
             (the recovery file or the keyring entry belongs to another profile): nothing was \
             changed"
            .to_string(),
        other => format!("recovery failed: {other}"),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, VecDeque};
    use std::sync::Mutex;

    use kaap_core::{CoreError, CoreFuture};
    use kaap_domain::AccountId;
    use kaap_store::open_or_init_profile_store_at;

    use super::*;

    /// In-memory secret store. Tests never reach the OS keyring.
    #[derive(Default)]
    struct MemorySecrets {
        entries: Mutex<HashMap<(AccountId, String), String>>,
    }

    impl MemorySecrets {
        fn len(&self) -> usize {
            self.entries.lock().map_or(0, |entries| entries.len())
        }
    }

    impl SecretStore for MemorySecrets {
        fn get_secret<'a>(
            &'a self,
            account_id: AccountId,
            kind: &'a str,
        ) -> CoreFuture<'a, Option<SecretString>> {
            Box::pin(async move {
                Ok(self
                    .entries
                    .lock()
                    .map_err(|err| CoreError::SecretStore(err.to_string()))?
                    .get(&(account_id, kind.to_string()))
                    .map(|value| SecretString::from(value.as_str())))
            })
        }

        fn set_secret<'a>(
            &'a self,
            account_id: AccountId,
            kind: &'a str,
            value: &'a SecretString,
        ) -> CoreFuture<'a, ()> {
            Box::pin(async move {
                self.entries
                    .lock()
                    .map_err(|err| CoreError::SecretStore(err.to_string()))?
                    .insert(
                        (account_id, kind.to_string()),
                        value.expose_secret().to_string(),
                    );
                Ok(())
            })
        }

        fn delete_secret<'a>(&'a self, account_id: AccountId, kind: &'a str) -> CoreFuture<'a, ()> {
            Box::pin(async move {
                self.entries
                    .lock()
                    .map_err(|err| CoreError::SecretStore(err.to_string()))?
                    .remove(&(account_id, kind.to_string()));
                Ok(())
            })
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Groups {
        Correct,
        Wrong,
    }

    /// Terminal double: records what is shown and answers prompts from the code it saw.
    struct ScriptedTerminal {
        interactive: bool,
        groups: Groups,
        offer_answer: &'static str,
        hidden_answers: VecDeque<String>,
        shown: Vec<String>,
        visible_prompts: Vec<String>,
    }

    impl ScriptedTerminal {
        fn new(interactive: bool, groups: Groups) -> Self {
            Self {
                interactive,
                groups,
                offer_answer: "",
                hidden_answers: VecDeque::new(),
                shown: Vec::new(),
                visible_prompts: Vec::new(),
            }
        }

        /// Returns the code exactly as it was displayed, if it was.
        fn displayed_code(&self) -> Option<String> {
            self.shown
                .iter()
                .map(|line| line.trim())
                .find(|line| line.len() == 39 && line.split('-').count() == 8)
                .map(str::to_string)
        }

        fn code_display_count(&self) -> usize {
            self.shown
                .iter()
                .map(|line| line.trim())
                .filter(|line| line.len() == 39 && line.split('-').count() == 8)
                .count()
        }

        fn output(&self) -> String {
            self.shown.join("\n")
        }
    }

    impl RecoveryTerminal for ScriptedTerminal {
        fn is_interactive(&self) -> bool {
            self.interactive
        }

        fn show(&mut self, text: &str) -> Result<()> {
            self.shown.push(text.to_string());
            Ok(())
        }

        fn ask_visible(&mut self, prompt: &str) -> Result<SecretString> {
            self.visible_prompts.push(prompt.to_string());
            let Some(rest) = prompt.strip_prefix("Group ") else {
                return Ok(SecretString::from(self.offer_answer));
            };
            let number: usize = rest
                .split_whitespace()
                .next()
                .context("group prompt without a number")?
                .parse()?;
            let code = self.displayed_code().context("no code was displayed")?;
            let group = code
                .split('-')
                .nth(number - 1)
                .context("group number out of range")?;
            Ok(SecretString::from(match self.groups {
                Groups::Correct => format!(" {} \n", group.to_lowercase()),
                Groups::Wrong => "UUUU\n".to_string(),
            }))
        }

        fn ask_hidden(&mut self, _prompt: &str) -> Result<SecretString> {
            self.hidden_answers
                .pop_front()
                .map(SecretString::from)
                .context("no hidden answer scripted")
        }
    }

    struct TempProfile {
        dir: PathBuf,
        db_path: PathBuf,
    }

    impl TempProfile {
        fn new() -> Self {
            let dir =
                std::env::temp_dir().join(format!("kaap-cli-recovery-test-{}", AccountId::new()));
            let db_path = dir.join("kaap.db");
            Self { dir, db_path }
        }

        async fn init(&self, secrets: &MemorySecrets) -> Result<()> {
            drop(open_or_init_profile_store_at(&self.db_path, secrets).await?);
            Ok(())
        }

        fn recovery_file(&self) -> PathBuf {
            recovery_file_path(&self.db_path)
        }
    }

    impl Drop for TempProfile {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[tokio::test]
    async fn creation_shows_the_code_once_and_writes_after_confirmation() -> Result<()> {
        let profile = TempProfile::new();
        let secrets = MemorySecrets::default();
        profile.init(&secrets).await?;
        let mut terminal = ScriptedTerminal::new(true, Groups::Correct);

        let outcome =
            run_recovery_creation(&profile.db_path, &secrets, false, &mut terminal).await?;

        assert_eq!(outcome, CreationOutcome::Created(profile.recovery_file()));
        assert!(profile.recovery_file().try_exists()?);
        assert_eq!(terminal.code_display_count(), 1);
        assert_eq!(terminal.visible_prompts.len(), 2);
        assert_ne!(terminal.visible_prompts[0], terminal.visible_prompts[1]);

        // The displayed code really restores the key into an empty secret store.
        let code = terminal.displayed_code().context("no code was displayed")?;
        let emptied = MemorySecrets::default();
        let mut restore_terminal = ScriptedTerminal::new(true, Groups::Correct);
        restore_terminal.hidden_answers.push_back(code);
        run_recovery_restore(&profile.db_path, &emptied, &mut restore_terminal).await?;
        assert_eq!(emptied.len(), 1);
        drop(open_or_init_profile_store_at(&profile.db_path, &emptied).await?);
        Ok(())
    }

    #[tokio::test]
    async fn creation_advises_to_clear_the_screen_after_confirmation() -> Result<()> {
        let profile = TempProfile::new();
        let secrets = MemorySecrets::default();
        profile.init(&secrets).await?;

        let mut confirmed = ScriptedTerminal::new(true, Groups::Correct);
        run_recovery_creation(&profile.db_path, &secrets, false, &mut confirmed).await?;
        let advice = confirmed
            .shown
            .iter()
            .position(|line| line.contains("clear the screen") && line.contains("scrollback"))
            .context("no advice to clear the screen")?;
        let written = confirmed
            .shown
            .iter()
            .position(|line| line.starts_with("Recovery file written"))
            .context("no confirmation of the written file")?;
        assert!(advice > written);

        std::fs::remove_file(profile.recovery_file())?;
        let mut abandoned = ScriptedTerminal::new(true, Groups::Wrong);
        run_recovery_creation(&profile.db_path, &secrets, false, &mut abandoned).await?;
        assert!(!abandoned.output().contains("Recovery file written"));
        Ok(())
    }

    #[tokio::test]
    async fn creation_without_confirmation_writes_nothing() -> Result<()> {
        let profile = TempProfile::new();
        let secrets = MemorySecrets::default();
        profile.init(&secrets).await?;
        let mut terminal = ScriptedTerminal::new(true, Groups::Wrong);

        let outcome =
            run_recovery_creation(&profile.db_path, &secrets, false, &mut terminal).await?;

        assert_eq!(outcome, CreationOutcome::Abandoned);
        assert!(!profile.recovery_file().try_exists()?);
        assert_eq!(terminal.visible_prompts.len(), MAX_GROUP_ATTEMPTS);
        Ok(())
    }

    #[tokio::test]
    async fn creation_refuses_to_display_the_code_outside_a_terminal() -> Result<()> {
        let profile = TempProfile::new();
        let secrets = MemorySecrets::default();
        profile.init(&secrets).await?;
        let mut terminal = ScriptedTerminal::new(false, Groups::Correct);

        let err = run_recovery_creation(&profile.db_path, &secrets, false, &mut terminal)
            .await
            .err()
            .context("expected a refusal")?;

        assert!(err.to_string().contains("terminal"));
        assert_eq!(terminal.shown, Vec::<String>::new());
        assert!(!profile.recovery_file().try_exists()?);
        Ok(())
    }

    #[tokio::test]
    async fn creation_requires_replace_before_showing_a_new_code() -> Result<()> {
        let profile = TempProfile::new();
        let secrets = MemorySecrets::default();
        profile.init(&secrets).await?;
        let mut first = ScriptedTerminal::new(true, Groups::Correct);
        run_recovery_creation(&profile.db_path, &secrets, false, &mut first).await?;
        let original = std::fs::read(profile.recovery_file())?;

        let mut refused = ScriptedTerminal::new(true, Groups::Correct);
        let err = run_recovery_creation(&profile.db_path, &secrets, false, &mut refused)
            .await
            .err()
            .context("expected a refusal without --replace")?;
        assert!(err.to_string().contains("--replace"));
        assert_eq!(refused.code_display_count(), 0);
        assert_eq!(std::fs::read(profile.recovery_file())?, original);

        let mut replaced = ScriptedTerminal::new(true, Groups::Correct);
        let outcome =
            run_recovery_creation(&profile.db_path, &secrets, true, &mut replaced).await?;
        assert_eq!(outcome, CreationOutcome::Created(profile.recovery_file()));
        assert_ne!(std::fs::read(profile.recovery_file())?, original);
        assert!(replaced.output().contains("older copy"));
        Ok(())
    }

    #[tokio::test]
    async fn creation_never_creates_a_missing_profile() -> Result<()> {
        let profile = TempProfile::new();
        let secrets = MemorySecrets::default();
        let mut terminal = ScriptedTerminal::new(true, Groups::Correct);

        let err = run_recovery_creation(&profile.db_path, &secrets, false, &mut terminal)
            .await
            .err()
            .context("expected a missing profile error")?;

        assert!(err.to_string().contains("account add"));
        assert_eq!(terminal.code_display_count(), 0);
        assert!(!profile.dir.try_exists()?);
        assert_eq!(secrets.len(), 0);
        Ok(())
    }

    #[tokio::test]
    async fn restore_reports_a_wrong_code_and_keeps_the_keyring_empty() -> Result<()> {
        let profile = TempProfile::new();
        let secrets = MemorySecrets::default();
        profile.init(&secrets).await?;
        let mut terminal = ScriptedTerminal::new(true, Groups::Correct);
        run_recovery_creation(&profile.db_path, &secrets, false, &mut terminal).await?;

        let emptied = MemorySecrets::default();
        let mut wrong = ScriptedTerminal::new(true, Groups::Correct);
        wrong
            .hidden_answers
            .push_back(RecoveryCode::generate().to_display().to_string());
        let err = run_recovery_restore(&profile.db_path, &emptied, &mut wrong)
            .await
            .err()
            .context("expected a wrong code error")?;
        assert!(err.to_string().contains("wrong recovery code"));
        assert_eq!(emptied.len(), 0);

        let mut malformed = ScriptedTerminal::new(true, Groups::Correct);
        malformed.hidden_answers.push_back("ABCD-EFGH".to_string());
        let err = run_recovery_restore(&profile.db_path, &emptied, &mut malformed)
            .await
            .err()
            .context("expected a format error")?;
        assert!(err.to_string().contains("8 groups of 4"));
        assert_eq!(emptied.len(), 0);
        Ok(())
    }

    #[tokio::test]
    async fn restore_stops_before_asking_when_the_key_is_present() -> Result<()> {
        let profile = TempProfile::new();
        let secrets = MemorySecrets::default();
        profile.init(&secrets).await?;
        let mut terminal = ScriptedTerminal::new(true, Groups::Correct);
        run_recovery_creation(&profile.db_path, &secrets, false, &mut terminal).await?;

        // No hidden answer is scripted: asking for the code would fail the test.
        let mut restore_terminal = ScriptedTerminal::new(true, Groups::Correct);
        let err = run_recovery_restore(&profile.db_path, &secrets, &mut restore_terminal)
            .await
            .err()
            .context("expected a present key error")?;
        assert!(err.to_string().contains("never overwritten"));
        assert_eq!(secrets.len(), 1);
        Ok(())
    }

    #[tokio::test]
    async fn offer_after_first_account_creates_the_file_when_accepted() -> Result<()> {
        let profile = TempProfile::new();
        let secrets = MemorySecrets::default();
        profile.init(&secrets).await?;
        let mut terminal = ScriptedTerminal::new(true, Groups::Correct);

        offer_recovery_after_first_account(&profile.db_path, &secrets, &mut terminal).await?;

        assert!(profile.recovery_file().try_exists()?);
        assert!(!terminal.output().contains("WARNING"));
        Ok(())
    }

    #[tokio::test]
    async fn offer_after_first_account_warns_and_keeps_the_profile_when_abandoned() -> Result<()> {
        let profile = TempProfile::new();
        let secrets = MemorySecrets::default();
        profile.init(&secrets).await?;

        let mut declined = ScriptedTerminal::new(true, Groups::Correct);
        declined.offer_answer = "n\n";
        offer_recovery_after_first_account(&profile.db_path, &secrets, &mut declined).await?;
        assert!(declined.output().contains("WARNING"));
        assert!(declined.output().contains("recovery create"));
        assert_eq!(declined.code_display_count(), 0);

        let mut unconfirmed = ScriptedTerminal::new(true, Groups::Wrong);
        offer_recovery_after_first_account(&profile.db_path, &secrets, &mut unconfirmed).await?;
        assert!(unconfirmed.output().contains("WARNING"));

        let mut piped = ScriptedTerminal::new(false, Groups::Correct);
        offer_recovery_after_first_account(&profile.db_path, &secrets, &mut piped).await?;
        assert!(piped.output().contains("WARNING"));
        assert_eq!(piped.code_display_count(), 0);

        assert!(!profile.recovery_file().try_exists()?);
        drop(open_or_init_profile_store_at(&profile.db_path, &secrets).await?);
        Ok(())
    }

    #[tokio::test]
    async fn offer_warns_and_leaves_an_existing_recovery_file_untouched() -> Result<()> {
        let profile = TempProfile::new();
        let secrets = MemorySecrets::default();
        profile.init(&secrets).await?;
        let mut first = ScriptedTerminal::new(true, Groups::Correct);
        run_recovery_creation(&profile.db_path, &secrets, false, &mut first).await?;
        let original = std::fs::read(profile.recovery_file())?;

        let mut terminal = ScriptedTerminal::new(true, Groups::Correct);
        offer_recovery_after_first_account(&profile.db_path, &secrets, &mut terminal).await?;

        let output = terminal.output();
        assert!(output.contains("WARNING"));
        assert!(output.contains("previous database"));
        assert!(output.contains("kaap-cli recovery create"));
        assert_eq!(terminal.code_display_count(), 0);
        assert_eq!(terminal.visible_prompts, Vec::<String>::new());
        assert_eq!(std::fs::read(profile.recovery_file())?, original);
        Ok(())
    }

    #[tokio::test]
    async fn stale_recovery_file_survives_a_new_profile_at_the_same_place() -> Result<()> {
        // An old profile with its recovery file.
        let profile = TempProfile::new();
        let old_secrets = MemorySecrets::default();
        profile.init(&old_secrets).await?;
        let mut old_terminal = ScriptedTerminal::new(true, Groups::Correct);
        run_recovery_creation(&profile.db_path, &old_secrets, false, &mut old_terminal).await?;
        let old_code = old_terminal
            .displayed_code()
            .context("no code was displayed")?;
        let old_file = std::fs::read(profile.recovery_file())?;

        // The keyring is lost and the user moves the database away to start fresh,
        // leaving recovery.key behind.
        let archive = TempProfile::new();
        std::fs::create_dir_all(&archive.dir)?;
        std::fs::rename(&profile.db_path, &archive.db_path)?;

        // A new profile is created at the same place, with a new master key.
        let new_secrets = MemorySecrets::default();
        profile.init(&new_secrets).await?;

        // After the first account, the stale file triggers a warning and stays intact.
        let mut offer = ScriptedTerminal::new(true, Groups::Correct);
        offer_recovery_after_first_account(&profile.db_path, &new_secrets, &mut offer).await?;
        assert!(offer.output().contains("WARNING"));
        assert!(offer.output().contains("previous database"));
        assert_eq!(offer.code_display_count(), 0);
        assert_eq!(std::fs::read(profile.recovery_file())?, old_file);

        // Creating without --replace is refused, with a warning about the old database.
        let mut refused = ScriptedTerminal::new(true, Groups::Correct);
        let err = run_recovery_creation(&profile.db_path, &new_secrets, false, &mut refused)
            .await
            .err()
            .context("expected a refusal without --replace")?;
        assert!(err.to_string().contains("--replace"));
        assert!(err.to_string().contains("unrecoverable"));
        assert_eq!(refused.code_display_count(), 0);
        assert_eq!(std::fs::read(profile.recovery_file())?, old_file);

        // The stale file does not open the new database, and nothing changes.
        let lost = MemorySecrets::default();
        let mut wrong_base = ScriptedTerminal::new(true, Groups::Correct);
        wrong_base.hidden_answers.push_back(old_code.clone());
        let err = run_recovery_restore(&profile.db_path, &lost, &mut wrong_base)
            .await
            .err()
            .context("expected the stale file to be rejected")?;
        assert!(err.to_string().contains("does not open this database"));
        assert_eq!(lost.len(), 0);
        assert_eq!(std::fs::read(profile.recovery_file())?, old_file);

        // Moved next to the old database, the untouched file still recovers it.
        std::fs::rename(profile.recovery_file(), archive.recovery_file())?;
        let recovered = MemorySecrets::default();
        let mut restore = ScriptedTerminal::new(true, Groups::Correct);
        restore.hidden_answers.push_back(old_code);
        run_recovery_restore(&archive.db_path, &recovered, &mut restore).await?;
        assert_eq!(recovered.len(), 1);
        drop(open_or_init_profile_store_at(&archive.db_path, &recovered).await?);

        // The new profile can now get its own recovery file.
        let mut created = ScriptedTerminal::new(true, Groups::Correct);
        let outcome =
            run_recovery_creation(&profile.db_path, &new_secrets, false, &mut created).await?;
        assert_eq!(outcome, CreationOutcome::Created(profile.recovery_file()));
        Ok(())
    }

    #[test]
    fn recovery_file_exists_message_warns_about_the_previous_database() {
        let rendered = format_recovery_error(&RecoveryError::RecoveryFileExists {
            path: PathBuf::from("/tmp/kaap-profile/recovery.key"),
        });
        assert!(rendered.contains("/tmp/kaap-profile/recovery.key"));
        assert!(rendered.contains("--replace"));
        assert!(rendered.contains("unrecoverable"));
        assert!(rendered.contains("move the file next to its database"));
    }
}
