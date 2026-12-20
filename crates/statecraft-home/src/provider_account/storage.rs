//! Owner-only account storage. Links and non-regular files fail closed.
use super::*;
use crate::provider_token::{self, helper};
use serde::de::DeserializeOwned;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;

pub(super) fn directory(path: &Path, create: bool) -> Result<bool, Error> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() && m.permissions().mode() & 0o077 == 0 => Ok(true),
        Ok(_) => Err(Error::Refused("unsafe-account-directory")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && create => {
            match fs::DirBuilder::new().mode(0o700).create(path) {
                Ok(()) => Ok(true),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => directory(path, false),
                Err(e) => Err(e.into()),
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn root(home: &Path, create: bool) -> Result<bool, Error> {
    // The home itself may be shared-readable, but never a link. The two
    // credential directories must be owner-only before any file is opened.
    let meta = fs::symlink_metadata(home)?;
    if !meta.is_dir() {
        return Err(Error::Refused("unsafe-account-directory"));
    }
    for path in [
        home.join("credentials"),
        crate::Layout::new(home).provider_accounts_dir(),
    ] {
        if !directory(&path, create)? {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn dir(home: &Path, label: &str) -> Result<PathBuf, Error> {
    validate_label(label)?;
    root(home, false)?;
    let path = crate::Layout::new(home).provider_account_dir(label);
    directory(&path, false)?;
    Ok(path)
}

pub(super) fn open(path: &Path) -> Result<Option<File>, Error> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) if e.raw_os_error() == Some(libc::ELOOP) => {
            return Err(Error::Refused("unsafe-account-file"));
        }
        Err(e) => return Err(e.into()),
    };
    safe_file(&file)?;
    Ok(Some(file))
}

pub(super) fn safe_file(file: &File) -> Result<(), Error> {
    let meta = file.metadata()?;
    if !meta.is_file() || meta.permissions().mode() & 0o077 != 0 {
        return Err(Error::Refused("unsafe-account-file"));
    }
    Ok(())
}

pub(super) fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, Error> {
    let Some(file) = open(path)? else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    file.take(65537).read_to_end(&mut bytes)?;
    if bytes.len() > 65536 {
        return Err(Error::Refused("invalid-account-document"));
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| Error::Refused("invalid-account-document"))
}

pub(super) fn write<T: Serialize>(path: &Path, value: &T, new: bool) -> Result<(), Error> {
    let bytes =
        serde_json::to_vec(value).map_err(|_| Error::Refused("invalid-account-document"))?;
    write_bytes(path, &bytes, new)
}

fn write_bytes(path: &Path, bytes: &[u8], new: bool) -> Result<(), Error> {
    if open(path)?.is_some() && new {
        return Err(Error::Refused("account-already-exists"));
    }
    let parent = path
        .parent()
        .ok_or(Error::Refused("unsafe-account-directory"))?;
    directory(parent, false)?;
    let mut staged = tempfile::Builder::new()
        .prefix(".account-")
        .permissions(fs::Permissions::from_mode(0o600))
        .tempfile_in(parent)?;
    staged.write_all(bytes)?;
    staged.as_file().sync_all()?;
    if new {
        staged.persist_noclobber(path).map_err(|e| {
            if e.error.kind() == std::io::ErrorKind::AlreadyExists {
                Error::Refused("account-already-exists")
            } else {
                e.error.into()
            }
        })?;
    } else {
        staged.persist(path).map_err(|e| Error::from(e.error))?;
    }
    Ok(())
}

pub(super) fn add(
    home: &Path,
    spec: AccountSpec,
    credential: Credential,
    now: &str,
) -> Result<Account, Error> {
    let (backend, secret, document) = match credential {
        Credential::File(input) => {
            let secret = if spec.provider == Provider::Anthropic {
                provider_token::validate(input.expose().as_bytes())?
            } else {
                validate_document(input.expose().as_bytes())?
            };
            (Backend::File, Some(secret), None)
        }
        Credential::Helper {
            argv,
            timeout,
            cache,
        } => {
            let bytes = helper::encode(&helper::Document {
                argv,
                timeout_seconds: timeout.unwrap_or(helper::DEFAULT_TIMEOUT_SECONDS),
                cache_seconds: cache.unwrap_or(0),
            })?;
            (Backend::Helper, None, Some(bytes))
        }
    };
    let mut random = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut random)?;
    let reference = random.iter().map(|b| format!("{b:02x}")).collect();
    let account = Account {
        label: spec.label,
        reference,
        provider: spec.provider,
        credential_type: spec.credential_type,
        backend,
        window: spec.window,
        allowance_tokens: spec.allowance_tokens,
        window_start: Some(now.to_string()),
    };
    root(home, true)?;
    let path = crate::Layout::new(home).provider_account_dir(&account.label);
    // Reserve the label with create_dir, which never replaces an existing entry.
    match fs::DirBuilder::new().mode(0o700).create(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(Error::Refused("account-already-exists"));
        }
        Err(e) => return Err(e.into()),
    }
    let result = (|| {
        if let Some(secret) = secret {
            write_bytes(&path.join("credential"), secret.expose().as_bytes(), true)?;
        }
        if let Some(document) = document {
            write_bytes(&path.join("helper.json"), &document, true)?;
        }
        write(&path.join("account.json"), &account, true)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&path);
    }
    result?;
    Ok(account)
}

pub(super) fn validate_document(input: &[u8]) -> Result<SecretString, provider_token::TokenError> {
    let text = std::str::from_utf8(input)
        .map_err(|_| provider_token::TokenError::Malformed("not UTF-8"))?;
    if text.len() > 65536
        || !serde_json::from_str::<serde_json::Value>(text).is_ok_and(|v| v.is_object())
    {
        return Err(provider_token::TokenError::Malformed(
            "not an auth document",
        ));
    }
    Ok(SecretString::from(text))
}

fn validate_account(account: &Account) -> Result<(), Error> {
    validate_spec(&AccountSpec {
        label: account.label.clone(),
        provider: account.provider,
        credential_type: account.credential_type,
        window: account.window,
        allowance_tokens: account.allowance_tokens,
    })?;
    if account.label == "default" {
        if account.reference != "default"
            || account.provider != Provider::Anthropic
            || account.window.is_some()
        {
            return Err(Error::Refused("invalid-account-document"));
        }
    } else if account.reference.len() != 32
        || !account
            .reference
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || account.window_start.is_none()
    {
        return Err(Error::Refused("invalid-account-document"));
    }
    if let Some(start) = &account.window_start {
        time::parse(start)?;
    }
    Ok(())
}

pub(super) fn accounts(home: &Path) -> Result<Vec<Account>, Error> {
    let mut result = Vec::new();
    if root(home, false)? {
        for entry in fs::read_dir(crate::Layout::new(home).provider_accounts_dir())? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| Error::Refused("invalid-account-label"))?;
            if ["pool.json", "ledger.jsonl"].contains(&name.as_str())
                || name.starts_with(".account-")
            {
                continue;
            }
            validate_label(&name)?;
            directory(&entry.path(), false)?;
            let account: Account = read(&entry.path().join("account.json"))?
                .ok_or(Error::Refused("invalid-account-document"))?;
            if account.label != name {
                return Err(Error::Refused("invalid-account-document"));
            }
            validate_account(&account)?;
            result.push(account);
        }
    }
    if !result.iter().any(|a| a.label == "default")
        && let Some(backend) = provider_token::configured(home)?
    {
        result.push(Account {
            label: "default".into(),
            reference: "default".into(),
            provider: Provider::Anthropic,
            credential_type: CredentialType::NotRecorded,
            backend: match backend {
                provider_token::Backend::File => Backend::File,
                provider_token::Backend::Helper => Backend::Helper,
            },
            window: None,
            allowance_tokens: None,
            window_start: None,
        });
    }
    result.sort_by(|a, b| a.label.cmp(&b.label));
    Ok(result)
}

pub(super) fn save_account(home: &Path, account: &Account) -> Result<(), Error> {
    validate_account(account)?;
    root(home, true)?;
    let path = crate::Layout::new(home).provider_account_dir(&account.label);
    directory(&path, true)?;
    write(&path.join("account.json"), account, false)
}

pub(super) fn resolve(home: &Path, account: &Account) -> Result<SecretString, Error> {
    let stored = accounts(home)?
        .into_iter()
        .find(|a| a.label == account.label && a.reference == account.reference)
        .ok_or(Error::Refused("no-such-account"))?;
    if stored.label == "default" {
        return Ok(provider_token::resolve(home)?.0);
    }
    let path = dir(home, &stored.label)?;
    match stored.backend {
        Backend::File => {
            let file = open(&path.join("credential"))?
                .ok_or(Error::Refused("account-credential-absent"))?;
            let mut bytes = Vec::new();
            file.take(65537).read_to_end(&mut bytes)?;
            let result = if stored.provider == Provider::Anthropic {
                provider_token::validate(&bytes)
            } else {
                validate_document(&bytes)
            };
            bytes.fill(0);
            Ok(result?)
        }
        Backend::Helper => Ok(helper::obtain_account(
            home,
            &path.join("helper.json"),
            if stored.provider == Provider::Openai {
                validate_document
            } else {
                provider_token::validate
            },
        )
        .map_err(provider_token::TokenError::from)?),
    }
}

pub(super) fn remove(home: &Path, label: &str) -> Result<(), Error> {
    validate_label(label)?;
    if !accounts(home)?.iter().any(|a| a.label == label) {
        return Err(Error::Refused("no-such-account"));
    }
    let path = dir(home, label)?;
    if label == "default" {
        provider_token::clear(home)?;
    }
    helper::forget_cached(&path.join("helper.json"));
    if directory(&path, false)? {
        fs::remove_dir_all(path)?;
    }
    Ok(())
}
