//! Generates `src/icon_lucide.rs`: a browsable index of every icon family
//! `iced_lucide` carries.
//!
//! `build_index` is the right call rather than `build_all` because this is a UI
//! builder — the icon pickers walk `ALL_ICONS` and filter by family, and naming
//! eighty thousand icons as Rust functions would help nobody. The app's own
//! chrome icons are hand-written aliases over that index in `src/icon.rs`.
//!
//! One subset `.ttf` per family lands in `fonts/`. Those are build output, not
//! source, and are gitignored.
//!
//! It also hands the code generator the `iced` revision this builder resolved,
//! so generated projects can pin the same one.
use std::fs;

pub fn main() {
    // An empty slice means every family the enabled features provide, which is
    // all of them: `iced_lucide` is asked for with `features = ["all"]`.
    iced_lucide::build_index(&[], "icon_lucide").expect("Build icon index");

    println!("cargo::rerun-if-changed=Cargo.lock");
    let (address, revision) = locked("iced");
    println!("cargo::rustc-env=ICED_SOURCE={address}");
    println!("cargo::rustc-env=ICED_REVISION={revision}");

    let (_, revision) = locked("moonveil");
    println!("cargo::rustc-env=MOONVEIL_REVISION={revision}");
}

/// Where `Cargo.lock` found a package, and the commit it resolved.
///
/// Generated projects pin these rather than tracking `branch = "master"`, which
/// is not reproducible: master moves, and when it does a generated project
/// stops compiling against the same `widgets`, `iced_lucide` and
/// `iced-native-frame` this builder works with. Moving the builder forward
/// moves what it generates forward with it.
fn locked(name: &str) -> (String, String) {
    // The entry looks like:
    //   name = "iced"
    //   version = "0.15.0-dev"
    //   source = "git+https://github.com/iced-rs/iced.git?rev=<sha>#<sha>"
    let find = || {
        let lock = fs::read_to_string("Cargo.lock").ok()?.replace("\r\n", "\n");
        let source = lock
            .split("[[package]]")
            .find(|package| package.contains(&format!("name = \"{name}\"\n")))?
            .lines()
            .find_map(|line| line.strip_prefix("source = \"git+"))?
            .trim_end_matches('"')
            .to_string();
        let (address, revision) = source.rsplit_once('#')?;
        let address = address.split_once('?').map_or(address, |(address, _)| address);

        Some((address.to_string(), revision.to_string()))
    };

    find().unwrap_or_else(|| {
        (
            "https://github.com/iced-rs/iced.git".to_string(),
            "master".to_string(),
        )
    })
}
