//! Maintainer tool: makes the release key and signs QuarterMaster's update zips. Used by
//! tools/build-release.ps1; never shipped with the launcher or `qm`.
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("key") => cmd_release_key(&args[1..]),
        Some("sign") => cmd_release_sign(&args[1..]),
        _ => Err(
            "Usage: qm-release-sign key <path> | qm-release-sign sign <file> --key <path>".into(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("[ERROR] {e}");
            ExitCode::FAILURE
        }
    }
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `qm-release-sign key <path>`: a new ed25519 key for signing QuarterMaster's update zips.
/// The file holds the 32-byte secret seed; an existing file is never overwritten.
fn cmd_release_key(args: &[String]) -> Result<(), String> {
    let usage = "Usage: qm-release-sign key <path>";
    let [path] = args else {
        return Err(usage.into());
    };
    let pair = ed25519_compact::KeyPair::generate();
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("Could not create {path} (an existing key is never replaced): {e}"))?;
    use std::io::Write;
    if let Err(e) = file
        .write_all(&*pair.sk.seed())
        .and_then(|()| file.sync_all())
    {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(format!("Could not write {path}: {e}"));
    }
    println!("Wrote the secret key to {path}. Keep it out of every repository.");
    println!("Public key (qm_service::net::RELEASE_PUBLIC_KEY):");
    println!("{}", to_hex(&*pair.pk));
    Ok(())
}

/// `qm-release-sign sign <file> --key <path>`: writes `<file>.sig`, the ed25519 signature as 128
/// lowercase hex characters and a newline. The key must be the one the launcher trusts.
fn cmd_release_sign(args: &[String]) -> Result<(), String> {
    let usage = "Usage: qm-release-sign sign <file> --key <path>";
    let [file, flag, key] = args else {
        return Err(usage.into());
    };
    if flag != "--key" {
        return Err(usage.into());
    }
    let seed = std::fs::read(key).map_err(|e| format!("Could not read the key {key}: {e}"))?;
    let pair = ed25519_compact::Seed::from_slice(&seed)
        .and_then(ed25519_compact::KeyPair::try_from_seed)
        .map_err(|_| format!("{key} is not a release key made by `qm-release-sign key`."))?;
    if *pair.pk != qm_service::net::RELEASE_PUBLIC_KEY {
        return Err(format!(
            "{key} is not the key this QuarterMaster trusts (RELEASE_PUBLIC_KEY): launchers would refuse the update."
        ));
    }
    let data = std::fs::read(file).map_err(|e| format!("Could not read {file}: {e}"))?;
    let sig = pair
        .sk
        .sign(&data, Some(ed25519_compact::Noise::generate()));
    let out = format!("{file}.sig");
    std::fs::write(&out, format!("{}\n", to_hex(sig.as_ref())))
        .map_err(|e| format!("Could not write {out}: {e}"))?;
    println!("Signed {file}: {out}");
    Ok(())
}
