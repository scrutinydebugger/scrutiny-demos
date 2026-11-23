//    main.rs
//        Build tasks of the demo: build with Scrutiny post build steps and flash. Invoked with "cargo xtask"
//
//   - License : MIT - See LICENSE file
//   - Project : Scrutiny Debugger (github.com/scrutinydebugger/scrutiny-demos)
//
//    Copyright (c) 2026 Scrutiny Debugger

//! Usage:
//!  - `cargo xtask build` : Builds the firmware in release mode, tags it with its firmware ID and generates the SFD.
//!  - `cargo xtask flash` : Flashes the tagged firmware with probe-rs. Does not build.

use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const FIRMWARE_NAME: &str = "stm32f4_rust_demo";
const TARGET: &str = "thumbv7em-none-eabihf";
const CHIP: &str = "STM32F411VETx";
const SFD_PROJECT_NAME: &str = "STM32F4 Rust Demo";
const SFD_VERSION: &str = "1.0";

/// Paths of every file involved in the build and flash tasks.
struct Paths {
    root: PathBuf,
    elf: PathBuf,
    tagged_elf: PathBuf,
    sfd: PathBuf,
    sfd_workfolder: PathBuf,
    alias_file: PathBuf,
}

impl Paths {
    fn new() -> Self {
        // The xtask crate is one level below the firmware crate.
        let xtask_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = match xtask_dir.parent() {
            Some(parent) => parent.to_path_buf(),
            None => xtask_dir.join(".."),
        };
        let build_dir = root.join("target").join(TARGET).join("release");
        Self {
            elf: build_dir.join(FIRMWARE_NAME),
            tagged_elf: build_dir.join(format!("{FIRMWARE_NAME}_tagged.elf")),
            sfd: build_dir.join(format!("{FIRMWARE_NAME}.sfd")),
            sfd_workfolder: build_dir.join("sfd_workfolder"),
            alias_file: root.join("aliases").join("app.json"),
            root,
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let paths = Paths::new();

    let result = match args.first().map(String::as_str) {
        Some("build") => build(&paths),
        Some("flash") => flash(&paths),
        _ => {
            eprintln!("Usage: cargo xtask <build|flash>");
            eprintln!("  build : Builds the firmware, tags it and generates the Scrutiny SFD");
            eprintln!("  flash : Flashes the tagged firmware with probe-rs");
            return ExitCode::FAILURE;
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("[Error] {message}");
            ExitCode::FAILURE
        }
    }
}

fn build(paths: &Paths) -> Result<(), String> {
    // CARGO is set by cargo when it runs the xtask. Use the same cargo to build the firmware.
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut cargo_build = Command::new(cargo);
    cargo_build.current_dir(&paths.root);
    cargo_build.args(["build", "--release", "--package", FIRMWARE_NAME]);
    run(&mut cargo_build)?;

    postbuild(paths)?;

    println!("[Info] Build completed");
    println!("[Info]   - Tagged firmware: {}", paths.tagged_elf.display());
    println!("[Info]   - SFD file: {}", paths.sfd.display());
    Ok(())
}

/// Scrutiny post build steps. Produces the tagged firmware and the SFD next to the firmware.
fn postbuild(paths: &Paths) -> Result<(), String> {
    let workfolder = &paths.sfd_workfolder;
    if workfolder.exists() {
        fs::remove_dir_all(workfolder).map_err(|e| format!("Cannot delete {}: {e}", workfolder.display()))?;
    }
    fs::create_dir_all(workfolder).map_err(|e| format!("Cannot create {}: {e}", workfolder.display()))?;

    let mut get_firmware_id = Command::new("scrutiny");
    get_firmware_id
        .arg("get-firmware-id")
        .arg(&paths.elf)
        .arg("--output")
        .arg(workfolder);
    run(&mut get_firmware_id)?;

    let mut tag_firmware_id = Command::new("scrutiny");
    tag_firmware_id
        .arg("tag-firmware-id")
        .arg(&paths.elf)
        .arg(&paths.tagged_elf);
    run(&mut tag_firmware_id)?;

    // Some Embassy internals cannot be parsed and are reported as errors. They are skipped and are harmless.
    let mut elf2varmap = Command::new("scrutiny");
    elf2varmap
        .arg("elf2varmap")
        .arg(&paths.elf)
        .arg("--output")
        .arg(workfolder);
    run(&mut elf2varmap)?;

    let mut add_alias = Command::new("scrutiny");
    add_alias
        .arg("add-alias")
        .arg(workfolder)
        .arg("--file")
        .arg(&paths.alias_file);
    run(&mut add_alias)?;

    let mut make_metadata = Command::new("scrutiny");
    make_metadata.args([
        "make-metadata",
        "--project-name",
        SFD_PROJECT_NAME,
        "--version",
        SFD_VERSION,
    ]);
    make_metadata.arg("--output").arg(workfolder);
    run(&mut make_metadata)?;

    let mut make_sfd = Command::new("scrutiny");
    make_sfd.arg("make-sfd").arg(workfolder).arg(&paths.sfd);
    run(&mut make_sfd)?;

    Ok(())
}

fn flash(paths: &Paths) -> Result<(), String> {
    if !paths.tagged_elf.is_file() {
        return Err(format!(
            "{} does not exist. Run \"cargo xtask build\" first",
            paths.tagged_elf.display()
        ));
    }

    let mut download = Command::new("probe-rs");
    download.args(["download", "--chip", CHIP]).arg(&paths.tagged_elf);
    run(&mut download)?;

    let mut reset = Command::new("probe-rs");
    reset.args(["reset", "--chip", CHIP]);
    run(&mut reset)?;

    Ok(())
}

/// Runs a command and fails if it cannot be started or returns a non-zero exit code.
fn run(command: &mut Command) -> Result<(), String> {
    let program = command.get_program().to_string_lossy().into_owned();

    let status = match command.status() {
        Ok(status) => status,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(format!(
                "{program} not found. Make sure it is installed and in the PATH"
            ));
        }
        Err(e) => return Err(format!("Cannot run {program}: {e}")),
    };

    if !status.success() {
        return Err(format!("{program} failed with {status}"));
    }
    Ok(())
}
