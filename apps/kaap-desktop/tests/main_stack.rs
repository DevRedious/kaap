//! Checks that the desktop executable built for Windows reserves the stack
//! the limits of `kaap-render` are measured against.
//!
//! Linux and macOS give the main thread 8 MiB by default. Windows reads the
//! size in the header of the executable, where `build.rs` asks the linker to
//! write it: this test reads that header. It never starts the application.

#![cfg(windows)]

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Stack the limits are measured against (ADR 0015).
const MAIN_STACK_BYTES: u64 = 8 * 1024 * 1024;

fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn u64_at(bytes: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_le_bytes(
        bytes.get(offset..offset + 8)?.try_into().ok()?,
    ))
}

/// `SizeOfStackReserve` of a PE executable.
fn stack_reserve(executable: &[u8]) -> Option<u64> {
    // The DOS header points to the PE signature, followed by a COFF header
    // of 20 bytes, then the optional header.
    let signature = usize::try_from(u32_at(executable, 0x3c)?).ok()?;
    if executable.get(signature..signature + 4)? != b"PE\0\0" {
        return None;
    }
    let optional = signature + 4 + 20;
    match u16_at(executable, optional)? {
        // PE32+: the reserve is a 64-bit field at offset 72.
        0x20b => u64_at(executable, optional + 72),
        // PE32: a 32-bit field at the same offset.
        0x10b => u32_at(executable, optional + 72).map(u64::from),
        _ => None,
    }
}

#[test]
fn the_main_thread_gets_the_stack_the_limits_count_on() -> TestResult {
    let executable = std::fs::read(env!("CARGO_BIN_EXE_kaap-desktop"))?;
    let reserve = stack_reserve(&executable).ok_or("not a PE executable")?;
    assert!(
        reserve >= MAIN_STACK_BYTES,
        "the main thread only gets {reserve} bytes of stack"
    );
    Ok(())
}
