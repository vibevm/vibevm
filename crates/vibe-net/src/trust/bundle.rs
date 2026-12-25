#![deny(unsafe_code)]
//! The CA bundle a child `git` reads, and the system certificates that go
//! into it (`PROP-068#proxy`).
//!
//! A child `git` cannot be handed a verifier; it is handed a file. On
//! Windows that file *replaces* the Windows certificate store rather than
//! adding to it — Git's own documentation says so of
//! `http.schannelUseSSLCAInfo`: "the Secure Channel backend can use the
//! certificate bundle provided via `http.sslCAInfo`, but that would
//! override the Windows Certificate Store". So when vibe hands a bundle
//! over at all, the bundle has to carry the whole store, not just the
//! extra certificates — and the whole store means the intermediate `CA`
//! stores too, which is exactly where a corporate subordinate authority
//! is deployed and exactly what the earlier bundle was missing.
//!
//! The bundle is named after its own content and kept in
//! `<settings-dir>/tls`, so a child reads a file that outlives the call
//! that wrote it and two runs with the same trust set write one file.

use super::{TrustError, TrustSet};
use base64::Engine;
use std::path::PathBuf;

/// The Windows certificate stores a bundle is exported from: the trusted
/// roots and the intermediate authorities, of the machine and of the
/// logged-in user. `rustls-native-certs` reads only the first of the four,
/// which is why a corporate chain that ends at a subordinate authority
/// deployed to `CA` could not be completed from its bundle.
pub const SYSTEM_STORE_NAMES: [&str; 2] = ["ROOT", "CA"];

/// Certificates in DER, as one PEM bundle.
pub(crate) fn to_pem<'a>(certificates: impl Iterator<Item = &'a [u8]>) -> Vec<u8> {
    let mut out = Vec::new();
    for der in certificates {
        out.extend_from_slice(b"-----BEGIN CERTIFICATE-----\n");
        let encoded = base64::engine::general_purpose::STANDARD.encode(der);
        for line in encoded.as_bytes().chunks(64) {
            out.extend_from_slice(line);
            out.push(b'\n');
        }
        out.extend_from_slice(b"-----END CERTIFICATE-----\n");
    }
    out
}

fn canonicalize_der(mut certificates: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    certificates.sort();
    certificates.dedup();
    certificates
}

/// Every certificate this operating system's stores hold, in DER.
///
/// On Windows that is `ROOT` and `CA` of both `CurrentUser` and
/// `LocalMachine`; elsewhere it is the platform bundle
/// `rustls-native-certs` reads (which honours `SSL_CERT_FILE` and
/// `SSL_CERT_DIR`).
#[cfg(windows)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-068#proxy-git")]
pub fn system_certificates() -> (Vec<Vec<u8>>, Vec<String>) {
    let mut certificates: Vec<Vec<u8>> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut push =
        |store: Result<schannel::cert_store::CertStore, std::io::Error>, name: &str| match store {
            Ok(store) => {
                for certificate in store.certs() {
                    certificates.push(certificate.to_der().to_vec());
                }
            }
            Err(error) => errors.push(format!("{name}: {error}")),
        };
    for name in SYSTEM_STORE_NAMES {
        push(
            schannel::cert_store::CertStore::open_current_user(name),
            &format!("CurrentUser\\{name}"),
        );
        push(
            schannel::cert_store::CertStore::open_local_machine(name),
            &format!("LocalMachine\\{name}"),
        );
    }
    (canonicalize_der(certificates), errors)
}

/// Every certificate this operating system's stores hold, in DER.
#[cfg(not(windows))]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-068#proxy-git")]
pub fn system_certificates() -> (Vec<Vec<u8>>, Vec<String>) {
    let native = rustls_native_certs::load_native_certs();
    let errors = native.errors.iter().map(ToString::to_string).collect();
    let certificates = native
        .certs
        .into_iter()
        .map(|certificate| certificate.as_ref().to_vec())
        .collect();
    (canonicalize_der(certificates), errors)
}

/// The system's certificates followed by the configured extra ones, as one
/// PEM bundle. Naming an extra certificate never takes the system's away.
pub(crate) fn combined(set: &TrustSet) -> Result<Vec<u8>, TrustError> {
    let (system, errors) = system_certificates();
    for error in &errors {
        tracing::debug!("operating-system certificate store: {error}");
    }
    let extra = set.pem();
    let mut out = to_pem(system.iter().map(Vec::as_slice));
    out.extend_from_slice(&extra);
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }
    Ok(out)
}

/// `<settings-dir>/tls/<sha256>.pem`, written once.
///
/// Content addressing is what makes the file safe to leave behind: the
/// name *is* the bytes, so a stale file is never read as a current trust
/// set, and a concurrent run writing the same bundle writes the same
/// bytes. The write goes through a temporary file in the same directory
/// so a reader never sees a half-written bundle.
pub(crate) fn cached(bytes: &[u8]) -> Result<PathBuf, TrustError> {
    let dir = vibe_core::settings::tls_cache_dir().ok_or_else(|| TrustError::Unusable {
        reason: "this account has no settings directory for the CA bundle".to_owned(),
    })?;
    cached_in(&dir, bytes)
}

/// [`cached`] in an explicit directory — the seam a test drives without
/// touching the operator's own settings directory.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-068#proxy-git")]
pub(crate) fn cached_in(dir: &std::path::Path, bytes: &[u8]) -> Result<PathBuf, TrustError> {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let name = format!("{digest:x}.pem");
    let dir = dir.to_path_buf();
    let path = dir.join(&name);
    if path.is_file() {
        return Ok(path);
    }
    std::fs::create_dir_all(&dir).map_err(|source| TrustError::Read {
        path: dir.clone(),
        source,
    })?;
    let scratch = dir.join(format!("{}.{}.tmp", name, std::process::id()));
    std::fs::write(&scratch, bytes).map_err(|source| TrustError::Read {
        path: scratch.clone(),
        source,
    })?;
    match std::fs::rename(&scratch, &path) {
        Ok(()) => Ok(path),
        // Another process wrote the same content first: the bytes are the
        // name, so its file is this file.
        Err(_) if path.is_file() => {
            let _ = std::fs::remove_file(&scratch);
            Ok(path)
        }
        Err(source) => {
            let _ = std::fs::remove_file(&scratch);
            Err(TrustError::Read { path, source })
        }
    }
}

/// How an operator exports the missing issuer of an untrusted chain and
/// hands it to vibe, on this operating system. Generic: it names the
/// stores and commands, never a particular network.
pub(crate) const UNTRUSTED_HELP: &str = if cfg!(windows) {
    // The command is printed through the display language, which strips
    // backtick markup — so it must not need a PowerShell backtick escape
    // of its own. Emitting the three PEM lines as three values rather
    // than joining them with `n keeps it correct as printed.
    "export the issuer and every certificate above it, then name the file with \
     `[tls] extra_ca`. In PowerShell, the whole of both stores: \
     Get-ChildItem Cert:\\CurrentUser\\Root, Cert:\\CurrentUser\\CA, \
     Cert:\\LocalMachine\\Root, Cert:\\LocalMachine\\CA | ForEach-Object { \
     '-----BEGIN CERTIFICATE-----'; \
     [Convert]::ToBase64String($_.RawData, 'InsertLineBreaks'); \
     '-----END CERTIFICATE-----' } | \
     Set-Content -Encoding ascii $HOME\\.vibe\\extra-ca.pem"
} else if cfg!(target_vendor = "apple") {
    "export the issuer and every certificate above it, then name the file with \
     `[tls] extra_ca`. From the system keychain: \
     `security find-certificate -a -p /Library/Keychains/System.keychain > ~/.vibe/extra-ca.pem` \
     (add `-a -p ~/Library/Keychains/login.keychain-db` for your own), or export the \
     certificate from Keychain Access as PEM"
} else {
    "export the issuer and every certificate above it, then name the file with \
     `[tls] extra_ca`; or install it where this distribution keeps certificate \
     authorities (`/usr/local/share/ca-certificates` then `update-ca-certificates`, \
     or `/etc/pki/ca-trust/source/anchors` then `update-ca-trust`)"
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pem_bundle_is_written_in_the_shape_every_tool_reads() {
        let text = String::from_utf8(to_pem([b"abc".as_slice()].into_iter())).unwrap();
        assert!(text.starts_with("-----BEGIN CERTIFICATE-----\n"));
        assert!(text.ends_with("-----END CERTIFICATE-----\n"));
        assert!(text.contains("YWJj"));
    }

    #[test]
    fn the_help_names_this_platform_and_no_particular_network() {
        assert!(UNTRUSTED_HELP.contains("extra_ca"));
        if cfg!(windows) {
            assert!(UNTRUSTED_HELP.contains("CurrentUser\\CA"));
        } else if cfg!(target_vendor = "apple") {
            assert!(UNTRUSTED_HELP.contains("security find-certificate"));
        } else {
            assert!(UNTRUSTED_HELP.contains("update-ca-certificates"));
        }
    }

    #[test]
    fn shuffled_certificate_lists_produce_the_exact_same_bundle_digest() {
        let dir = tempfile::tempdir().unwrap();
        let a = b"cert-alpha-der".to_vec();
        let b = b"cert-bravo-der".to_vec();
        let c = b"cert-charlie-der".to_vec();
        let order_one = canonicalize_der(vec![c.clone(), a.clone(), b.clone(), a.clone()]);
        let order_two = canonicalize_der(vec![b.clone(), c.clone(), a.clone(), c.clone()]);
        assert_eq!(order_one, vec![a, b, c]);
        assert_eq!(order_one, order_two);

        let pem_one = to_pem(order_one.iter().map(Vec::as_slice));
        let pem_two = to_pem(order_two.iter().map(Vec::as_slice));
        assert_eq!(pem_one, pem_two);

        let path_one = cached_in(dir.path(), &pem_one).unwrap();
        let path_two = cached_in(dir.path(), &pem_two).unwrap();
        assert_eq!(path_one, path_two);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
