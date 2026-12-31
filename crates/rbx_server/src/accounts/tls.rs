//! The certificate the server's page is shown with, when no web server in
//! front of it has one.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::ServerConfig;

/// Certificates are renewed while the server runs: how often it looks.
const LOOK: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub struct Files {
    certificate: PathBuf,
    key: PathBuf,
}

impl Files {
    pub fn new(certificate: PathBuf, key: PathBuf) -> Files {
        Files { certificate, key }
    }

    /// The error names the file, never what is in it.
    pub fn read(&self) -> Result<Arc<ServerConfig>, String> {
        let open = |path: &Path| {
            std::fs::read(path).map_err(|why| format!("{} can't be read: {why}", path.display()))
        };
        let chain = CertificateDer::pem_slice_iter(&open(&self.certificate)?)
            .collect::<Result<Vec<_>, _>>()
            .ok()
            .filter(|chain| !chain.is_empty())
            .ok_or_else(|| format!("{} isn't a certificate", self.certificate.display()))?;
        let key = PrivateKeyDer::from_pem_slice(&open(&self.key)?)
            .map_err(|_| format!("{} isn't a certificate's key", self.key.display()))?;
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|why| why.to_string())?
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .map_err(|_| {
                format!(
                    "{} and {} don't belong together",
                    self.certificate.display(),
                    self.key.display()
                )
            })?;
        Ok(Arc::new(config))
    }

    fn changed(&self) -> Option<SystemTime> {
        let time = |path: &Path| {
            std::fs::metadata(path)
                .and_then(|file| file.modified())
                .ok()
        };
        time(&self.certificate).max(time(&self.key))
    }
}

/// The certificate as it is now.
#[derive(Debug)]
pub struct Current {
    files: Files,
    now: Mutex<Loaded>,
}

#[derive(Debug)]
struct Loaded {
    config: Arc<ServerConfig>,
    changed: Option<SystemTime>,
    looked: Instant,
}

impl Current {
    pub fn open(files: Files) -> Result<Current, String> {
        let changed = files.changed();
        let config = files.read()?;
        Ok(Current {
            files,
            now: Mutex::new(Loaded {
                config,
                changed,
                looked: Instant::now(),
            }),
        })
    }

    pub fn config(&self) -> Arc<ServerConfig> {
        let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        if now.looked.elapsed() > LOOK {
            now.looked = Instant::now();
            let changed = self.files.changed();
            if changed != now.changed {
                // Half written, or one of the two still to come: the old one
                // is good for a while, and this looks again.
                if let Ok(config) = self.files.read() {
                    now.config = config;
                    now.changed = changed;
                }
            }
        }
        Arc::clone(&now.config)
    }
}
