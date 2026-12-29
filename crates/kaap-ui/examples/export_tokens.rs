//! Regenerates the brand token files from the typed palette.
//!
//! Usage, from the repository root: `cargo run -p kaap-ui --example export_tokens`.

use std::path::Path;

use kaap_ui::theme::{brand_tokens_css, brand_tokens_json};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/brand/colors");
    std::fs::write(dir.join("kaap-tokens.css"), brand_tokens_css())?;
    std::fs::write(dir.join("kaap-tokens.json"), brand_tokens_json())?;
    println!(
        "Wrote kaap-tokens.css and kaap-tokens.json in {}",
        dir.display()
    );
    Ok(())
}
