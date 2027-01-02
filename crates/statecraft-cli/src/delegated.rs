//! An attempt of a run started under a delegation (spec 154 sections 3.1 to
//! 3.3): which run it belongs to, and the Execution block asked of the cell
//! last of all before its intent.
//!
//! What was sent and what came back is kept in `executions/` of the product
//! home, outside the directories a launch creates: a number a mint was sent
//! under is not used again, and a host the cell has tied to a delegation
//! presents no person's token for it again.

use crate::application::Response;
use crate::decision::refused;
use crate::execution_block::{self, Block, MISMATCH};
use crate::host_key;
use crate::lease::Lease;
use serde_json::{Value, json};
use statecraft_hosted::SystemClock;
use statecraft_hosted::declaration::{Declaration, PATH};
use statecraft_hosted::executions::{self, Attempt, Mint, NoChain, Refusal};
use statecraft_hosted::http::Http;
use statecraft_run::record::Chain;
use statecraft_run::spec_return;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The directory of the product home this keeps its file in.
const DIR: &str = "executions";
const FILE: &str = "blocks.jsonl";

/// The delegations, and the attempts of one, that the cell said are over, in
/// the same place: nothing more is asked under them (section 3.10).
pub(crate) const ENDED: &str = "ended.jsonl";

/// The chain's file, beside the attempt's launch records.
pub const CHAIN_FILE: &str = "delegation-chain";

/// The word for a host the cell has not tied to the delegation.
const UNBOUND: &str = "delegation-host-unbound";
pub(crate) const EXPIRED: &str = "delegation-expired";
pub(crate) const REVOKED: &str = "delegation-revoked";

/// What an attempt does at the cell, in the words of the platform's closed
/// list: it registers its revision and submits its records (section 3.7).
const OPERATIONS: [&str; 2] = ["evidence.submit", "repository.revision.register"];

/// The account reference sent for spec 101's single token.
const SINGLE_TOKEN: &str = "default";

/// A delegation id is 64 lowercase hexadecimal digits.
#[must_use]
pub fn is_delegation_id(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Section 5 item 9: the run a new attempt under `delegation` joins, its
/// latest run of `spec` while no pull request of that run has ended.
#[must_use]
pub fn open_run(
    chain: &Chain,
    delegation: &str,
    spec: &str,
    return_id: Option<&str>,
) -> Option<String> {
    use statecraft_review::account::Delivery;
    let run = spec_return::latest_delegated(chain, delegation, spec, return_id)?;
    let fold = statecraft_run::review::fold(chain, &run);
    let ended = statecraft_run::session::runs(chain)
        .iter()
        .find(|r| r.id == run)?
        .attempts
        .iter()
        .any(|a| matches!(fold.delivery(a.number), Delivery::Merged | Delivery::Closed));
    (!ended).then_some(run)
}

/// A new run's id (section 3.11): the spec's id and 128 random bits.
///
/// # Errors
///
/// The operating system gave no random bits.
pub fn new_run_id(spec: &str) -> Result<String, String> {
    let mut bits = [0u8; 16];
    getrandom::getrandom(&mut bits)
        .map_err(|e| format!("the operating system's random source is unavailable: {e}"))?;
    Ok(format!("{spec}.{}", hex::encode(bits)))
}

/// What every mint of one launch has in common.
pub struct Delegated {
    home: PathBuf,
    host: PathBuf,
    declared: Declaration,
    delegation: String,
    run: String,
    spec: String,
    sent: u32,
    lease: std::cell::RefCell<Option<Lease>>,
}

/// The reason when the product could not keep what it has to: a failure, and
/// no refusal of the cell's.
pub(crate) const NOT_KEPT: &str = "execution-block-not-kept";

/// The answer of an attempt that got no block.
#[must_use]
pub fn no_block_answer(word: &str, detail: &str) -> Response {
    if word == NOT_KEPT {
        crate::application::failed(&format!("{word}: {detail}"))
    } else {
        refused(word, detail)
    }
}

/// A refusal's word, and what was met.
pub(crate) type NoBlock = (String, String);

/// What a renewal needs, apart from the launch that minted the block.
#[derive(Clone)]
pub struct Renewer {
    host: PathBuf,
    cell: statecraft_hosted::Origin,
    asked: Mint,
}

impl Renewer {
    /// A renewal of what `asked` was minted, from the cell that minted it.
    pub(crate) fn new(host: &Path, cell: &statecraft_hosted::Origin, asked: &Mint) -> Self {
        Self {
            host: host.to_path_buf(),
            cell: cell.clone(),
            asked: asked.clone(),
        }
    }

    /// Ask once for a renewal (section 3.2), signed with the key this host has
    /// now. The block is the one the attempt was minted, under a new lease.
    ///
    /// # Errors
    ///
    /// The refusal's word and what was met.
    pub(crate) fn renew(&self) -> Result<Block, NoBlock> {
        let sign =
            |method: &str, path: &str, body: &[u8]| sign(&self.host, method, path, body, None);
        let chain =
            executions::renew(&Http::new(), &self.cell, &sign, &self.asked.of).map_err(no_chain)?;
        checked(&self.host, &chain, &self.asked)
    }

    /// `no` as the verb that met it reports it, once [`told`] has seen it.
    pub(crate) fn told(&self, home: &Path, no: NoBlock) -> NoBlock {
        told(home, &self.cell, &self.asked.of.delegation, no)
    }
}

/// Spec 217 section 3.2: `delegation-revoked` is kept for the delegation,
/// whatever was asked for when the cell said it. Where it cannot be kept, the
/// word stays what the verb answers, and its detail says so.
pub(crate) fn told(
    home: &Path,
    cell: &statecraft_hosted::Origin,
    delegation: &str,
    (word, mut detail): NoBlock,
) -> NoBlock {
    if word == REVOKED && !kept_revoked(home, delegation).unwrap_or(false) {
        let line = json!({
            "cell": cell.as_str(),
            "delegation": delegation,
            "of": null,
            "word": REVOKED,
        });
        if let Err((not, why)) = append_line(home, ENDED, &line) {
            detail = format!("{detail}; that word is not kept on this host, {not}: {why}");
        }
    }
    (word, detail)
}

/// Whether this host has the cell's word that `delegation` is revoked.
pub(crate) fn kept_revoked(home: &Path, delegation: &str) -> Result<bool, NoBlock> {
    let said = |l: &Value| l["delegation"] == delegation && l["word"] == REVOKED;
    Ok(kept_lines(home, ENDED)?.iter().any(said))
}

pub(crate) fn sign(
    host: &Path,
    method: &str,
    path: &str,
    body: &[u8],
    chain_digest: Option<[u8; 32]>,
) -> Result<String, String> {
    host_key::sign_request_in(host, method, path, body, chain_digest)?
        .map(|signed| signed.header())
        .ok_or_else(|| "this host has no current key".to_string())
}

/// The block in `chain`, if it is the one `asked` for, given to this host
/// under the key it has now.
fn checked(host: &Path, chain: &str, asked: &Mint) -> Result<Block, NoBlock> {
    let (host_id, key) = identity(host)?;
    let mismatch = |why: String| (MISMATCH.to_string(), why);
    let block = execution_block::read(chain).map_err(mismatch)?;
    block.is_for(asked, &host_id, &key).map_err(mismatch)?;
    Ok(block)
}

pub(crate) fn identity(host: &Path) -> Result<(String, [u8; 32]), NoBlock> {
    host_key::current_identity_in(host).map_err(|why| ("host-key-unusable".into(), why))
}

fn no_chain(no: NoChain) -> NoBlock {
    match no {
        NoChain::Unsigned(why) => ("request-not-sent".to_string(), why),
        NoChain::Refused(r) => (r.word.to_string(), r.to_string()),
    }
}

/// What was kept in the product home `home`. No file is nothing kept; one that
/// is there and does not read is never taken for that. A line that does not
/// read, which a crash in the middle of a write leaves, says nothing.
fn kept(home: &Path) -> Result<Vec<Value>, NoBlock> {
    kept_lines(home, FILE)
}

/// Where a file of `executions/` is.
pub(crate) fn kept_at(home: &Path, file: &str) -> PathBuf {
    home.join(DIR).join(file)
}

/// The lines of one file of `executions/`, as [`kept`] reads its own.
pub(crate) fn kept_lines(home: &Path, file: &str) -> Result<Vec<Value>, NoBlock> {
    let path = kept_at(home, file);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(not_kept(&path, &e)),
    };
    Ok(bytes
        .split(|b| *b == b'\n')
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect())
}

/// Add one line to a file of `executions/`, durable before it returns. A torn
/// last line is ended first, so that this one reads.
pub(crate) fn append_line(home: &Path, file: &str, line: &Value) -> Result<(), NoBlock> {
    use std::io::{Read, Seek, SeekFrom};
    use std::os::unix::fs::OpenOptionsExt;
    let path = kept_at(home, file);
    std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .mode(0o600)
        .open(&path)
        .and_then(|mut f| {
            let mut last = *b"\n";
            if f.metadata()?.len() > 0 {
                f.seek(SeekFrom::End(-1))?;
                f.read_exact(&mut last)?;
            }
            let start = if last == *b"\n" { "" } else { "\n" };
            f.write_all(format!("{start}{line}\n").as_bytes())?;
            f.sync_all()
        })
        .map_err(|e| not_kept(&path, &e))
}

/// The cell and repository declared at `base`, which a delegated run is for.
///
/// # Errors
///
/// `no-hosted-declaration`.
pub(crate) fn declared_at(root: &Path, base: &str) -> Result<Declaration, Response> {
    let bytes = statecraft_run::trusted_git::output(root, &["show", &format!("{base}:{PATH}")])
        .ok()
        .filter(|out| out.status.success())
        .map(|out| out.stdout)
        .ok_or_else(|| {
            refused(
                "no-hosted-declaration",
                format!("{PATH} is not committed at {base}; it names the cell and the repository id a delegated run needs"),
            )
        })?;
    Declaration::parse(&bytes).map_err(|e| refused("no-hosted-declaration", e.to_string()))
}

/// The highest number a mint was sent under for `run`, 0 for none. It writes
/// nothing, so a dry run asks it too.
///
/// # Errors
///
/// The answer `run` gives when what was kept does not read.
pub fn highest_sent(home: &Path, run: &str) -> Result<u32, Response> {
    let kept = kept(home).map_err(|(word, detail)| no_block_answer(&word, &detail))?;
    Ok(kept
        .iter()
        .filter(|line| line["asked"]["run"] == run)
        .filter_map(|line| line["asked"]["attempt"].as_u64())
        .filter_map(|n| u32::try_from(n).ok())
        .max()
        .unwrap_or(0))
}

impl Delegated {
    /// What is checked on this host before anything of the attempt is
    /// prepared: the declaration committed at `base` and a host key that
    /// signs.
    ///
    /// # Errors
    ///
    /// The answer `run` gives.
    pub fn admit(
        root: &Path,
        home: &Path,
        base: &str,
        delegation: &str,
        run: &str,
        spec: &str,
    ) -> Result<Self, Response> {
        let declared = declared_at(root, base)?;
        let host = host_key::host_dir().unwrap_or_default();
        host_key::current_identity_in(&host).map_err(|why| refused("host-key-unusable", why))?;
        // Made before the boundary lists what of the home it protects.
        std::fs::create_dir_all(home.join(DIR)).map_err(|e| {
            crate::application::failed(&format!("{}: {e}", home.join(DIR).display()))
        })?;
        Ok(Self {
            sent: highest_sent(home, run)?,
            lease: std::cell::RefCell::default(),
            home: home.to_path_buf(),
            host,
            declared,
            delegation: delegation.to_string(),
            run: run.to_string(),
            spec: spec.to_string(),
        })
    }

    fn keep(&self, event: &str, host: &str, asked: &Mint) -> Result<(), NoBlock> {
        let line = json!({
            "event": event,
            "host": host,
            "asked": serde_json::from_slice::<Value>(&asked.body()).unwrap_or_default(),
        });
        append_line(&self.home, FILE, &line)
    }

    /// The highest number a mint was sent under for this run.
    #[must_use]
    pub fn sent(&self) -> u32 {
        self.sent
    }

    /// Whether the cell gave this host a block under this delegation before.
    fn tied(&self, host: &str) -> Result<bool, NoBlock> {
        Ok(kept(&self.home)?.iter().any(|line| {
            line["event"] == "minted"
                && line["host"] == host
                && line["asked"]["delegation"] == self.delegation.as_str()
        }))
    }

    /// The block of attempt `number`, placed on `account`: what the intent
    /// records of it. The chain's bytes go to `records`.
    ///
    /// # Errors
    ///
    /// The refusal's word and what was met. Nothing was launched.
    pub fn mint(
        &self,
        number: u32,
        account: Option<&str>,
        records: &Path,
    ) -> Result<Value, NoBlock> {
        let asked = Mint {
            of: Attempt {
                delegation: self.delegation.clone(),
                repository: self.declared.repository.clone(),
                run: self.run.clone(),
                attempt: number,
            },
            spec: self.spec.clone(),
            provider: "anthropic".into(),
            provider_account: account.unwrap_or(SINGLE_TOKEN).to_string(),
            operations: OPERATIONS.map(str::to_string).to_vec(),
        };
        let (host_id, _) = identity(&self.host)?;
        let first = !self.tied(&host_id)?;
        self.keep("sent", &host_id, &asked)?;
        let chain = self
            .ask(&asked, first)
            .map_err(|no| told(&self.home, &self.declared.cell, &self.delegation, no))?;
        // The key is read again: it may have been rotated while the cell
        // answered.
        let block = checked(&self.host, &chain, &asked)?;
        self.keep("minted", &host_id, &asked)?;
        let path = records.join(CHAIN_FILE);
        std::fs::create_dir_all(records)
            .and_then(|()| host_key::create_new(&path, block.chain.as_bytes()))
            .map_err(|e| not_kept(&path, &e))?;
        let recorded = recorded(&self.delegation, &block);
        let renewer = Renewer {
            host: self.host.clone(),
            cell: self.declared.cell.clone(),
            asked,
        };
        *self.lease.borrow_mut() = Some(Lease::new(
            renewer,
            block,
            self.home.clone(),
            records.to_path_buf(),
        ));
        Ok(recorded)
    }

    /// The lease of the block [`Delegated::mint`] got, for the supervisor.
    #[must_use]
    pub fn take_lease(&self) -> Option<Lease> {
        self.lease.borrow_mut().take()
    }

    /// Ask the cell, with the person's token when it has not tied this host
    /// to the delegation, or says that it has not.
    fn ask(&self, asked: &Mint, first: bool) -> Result<String, NoBlock> {
        let http = Http::new();
        let cell = &self.declared.cell;
        let sign =
            |method: &str, path: &str, body: &[u8]| sign(&self.host, method, path, body, None);
        let with_person = || -> Result<Result<String, NoChain>, NoBlock> {
            let person = crate::hosted::credential(&self.home, &http, &self.declared, &SystemClock)
                .map_err(|e| (UNBOUND.to_string(), unbound(&e.to_string())))?;
            Ok(executions::mint(&http, cell, Some(&person), &sign, asked))
        };
        let mut with_token = first;
        let mut answer = if first {
            with_person()?
        } else {
            executions::mint(&http, cell, None, &sign, asked)
        };
        if !with_token && says(&answer, UNBOUND) {
            with_token = true;
            answer = with_person()?;
        }
        // The attempt is recorded at the cell and its lease has lapsed.
        if says(&answer, EXPIRED) {
            answer = executions::renew(&http, cell, &sign, &asked.of);
        }
        answer.map_err(|no| match no {
            NoChain::Refused(r) if r.word == UNBOUND && with_token => {
                (UNBOUND.to_string(), unbound(&r.to_string()))
            }
            other => no_chain(other),
        })
    }
}

fn says(answer: &Result<String, NoChain>, word: &str) -> bool {
    matches!(answer, Err(NoChain::Refused(Refusal { word: said, .. })) if *said == word)
}

fn unbound(why: &str) -> String {
    format!(
        "{why}; the person the delegation is of signs in on this host with `hosted login` \
         before its first run under it"
    )
}

pub(crate) fn not_kept(path: &Path, e: &std::io::Error) -> NoBlock {
    (NOT_KEPT.into(), format!("{}: {e}", path.display()))
}

/// The intent's member (section 3.1): the delegation, the chain's digest and
/// the block's members.
fn recorded(delegation: &str, block: &Block) -> Value {
    json!({
        "id": delegation,
        "chainDigest": block.chain_digest,
        "block": {
            "repository": block.repository,
            "spec": block.spec,
            "run": block.run,
            "attempt": block.attempt,
            "branchPrefix": block.branch_prefix,
            "host": block.host,
            "hostKey": hex::encode(block.host_key),
            "provider": block.provider,
            "providerAccount": block.provider_account,
            "operations": block.operations,
            "issuedAt": block.issued_at,
            "notAfter": block.not_after,
        },
    })
}
