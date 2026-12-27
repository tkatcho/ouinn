//! The key that signs releases. The app only installs an update that was signed with it.
//!
//!     release-key new key.pem          makes one, unless there is one already
//!     release-key public key.pem dir   writes the half that goes into the app: release-key.der, and its own signature
//!     release-key sign key.pem file    writes file.sig. "-" takes the key from RELEASE_KEY instead of a file
//!     release-key check key.der file   fails unless file.sig was made with that key
use ml_dsa::{MlDsa87, Signature, Signer, SigningKey, Verifier, VerifyingKey};
use pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey, LineEnding};
use std::io::Write;

type Res<T> = Result<T, String>;
fn say<E: std::fmt::Display>(what: &str) -> impl Fn(E) -> String { move |e| format!("{what}: {e}") }

fn secret(from: &str) -> Res<SigningKey<MlDsa87>> {
    let pem = if from == "-" { std::env::var("RELEASE_KEY").map_err(|_| "RELEASE_KEY is not set")? } else { std::fs::read_to_string(from).map_err(say(from))? };
    // Pasting may have changed the ends of lines or left space around it.
    let pem = pem.trim().lines().map(str::trim).collect::<Vec<_>>().join("\n") + "\n";
    SigningKey::from_pkcs8_pem(&pem).map_err(|_| "That is not a release key".into())
}
fn sign(k: &SigningKey<MlDsa87>, what: &[u8]) -> Vec<u8> { let s: Signature<MlDsa87> = k.sign(what); s.encode().to_vec() }
fn check(public: &[u8], what: &[u8], seal: &[u8]) -> bool { let (Ok(k), Ok(s)) = (VerifyingKey::<MlDsa87>::from_public_key_der(public), Signature::<MlDsa87>::try_from(seal)) else { return false }; k.verify(what, &s).is_ok() }

fn run(a: &[&str]) -> Res<()> {
    match a {
        ["new", file] => {
            if std::path::Path::new(file).exists() { secret(file)?; println!("Using the key that is already there."); return Ok(()) }
            let mut seed = [0u8; 32];
            getrandom::fill(&mut seed).map_err(say("no randomness"))?;
            let pem = SigningKey::<MlDsa87>::from_seed(&seed.into()).to_pkcs8_pem(LineEnding::LF).map_err(say("key"))?;
            let mut o = std::fs::OpenOptions::new();
            o.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
            o.open(file).and_then(|mut f| f.write_all(pem.as_bytes())).map_err(say(file))?;
            println!("Made a new key.");
        }
        ["public", file, dir] => {
            let k = secret(file)?;
            let der = k.expanded_key().verifying_key().to_public_key_der().map_err(say("key"))?;
            let at = std::path::Path::new(dir);
            std::fs::write(at.join("release-key.der"), der.as_bytes()).and_then(|()| std::fs::write(at.join("release-key.sig"), sign(&k, der.as_bytes()))).map_err(say(dir))?;
        }
        ["sign", key, file] => { let b = std::fs::read(file).map_err(say(file))?; std::fs::write(format!("{file}.sig"), sign(&secret(key)?, &b)).map_err(say(file))? }
        ["check", key, file] => { let r = |f: &str| std::fs::read(f).map_err(say(f)); if !check(&r(key)?, &r(file)?, &r(&format!("{file}.sig"))?) { return Err("The signature does not belong to this key".into()) } }
        _ => return Err("release-key new | public | sign | check".into()),
    }
    Ok(())
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&a.iter().map(String::as_str).collect::<Vec<_>>()) { eprintln!("{e}"); std::process::exit(1) }
}
