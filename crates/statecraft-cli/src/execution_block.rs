//! The Execution block a cell answers a mint or a renewal with, as the host
//! that asked reads it (spec 154 section 3.1, "The answer").
//!
//! This reads the block's payload and compares it with what was asked. It
//! verifies no signature: the check is advisory and never replaces the cell's.

use statecraft_envelope::hash::Hash;
use statecraft_envelope::{cbor, value::Value};
use statecraft_hosted::executions::{Attempt, Mint, block_payload, chain_line_fits, root_payload};

/// The refusal for an answer that is not the block that was asked for.
pub const MISMATCH: &str = "execution-block-mismatch";

/// What the host needs of a block, and the chain it came in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// The chain's text, as a request presents it.
    pub chain: String,
    /// BLAKE3-256 of the chain's text, lowercase hexadecimal.
    pub chain_digest: String,
    /// The repository.
    pub repository: String,
    /// The spec.
    pub spec: String,
    /// The run.
    pub run: String,
    /// The attempt's number.
    pub attempt: u32,
    /// What every branch the attempt pushes starts with.
    pub branch_prefix: String,
    /// The host.
    pub host: String,
    /// The id of the host's key.
    pub host_key: [u8; 32],
    /// The provider.
    pub provider: String,
    /// The account's reference.
    pub provider_account: String,
    /// The operations.
    pub operations: Vec<String>,
    /// When it was signed, milliseconds since the Unix epoch.
    pub issued_at: u64,
    /// When the lease ends, the same.
    pub not_after: u64,
    /// When the Root ends, the same, if the Root reads. No renewal passes it.
    pub root_not_after: Option<u64>,
}

/// Read the block in `chain`.
pub fn read(chain: &str) -> Result<Block, String> {
    if !chain_line_fits(chain) {
        return Err("the chain is longer than a request may carry".into());
    }
    let bytes = block_payload(chain).ok_or("the answer is not a Root and one block")?;
    let value = cbor::decode(&bytes).map_err(|e| format!("the block is unreadable: {e}"))?;
    let members = value.as_map().ok_or("the block is not a map")?;
    let missing = |name: &str| format!("the block has no readable `{name}`");
    let text = |name: &str| {
        members
            .get(name)
            .and_then(Value::as_text)
            .map(str::to_string)
            .ok_or_else(|| missing(name))
    };
    let number = |name: &str| match members.get(name) {
        Some(Value::Int(n)) => u64::try_from(*n).map_err(|_| missing(name)),
        _ => Err(missing(name)),
    };
    if text("kind")? != "delegation.execution" || number("v")? != 1 {
        return Err("it is no Execution block of version 1".into());
    }
    let host_key = match members.get("hostKey") {
        Some(Value::Bytes(b)) => b.as_slice().try_into().ok(),
        _ => None,
    };
    let operations = members.get("operations").and_then(Value::as_array);
    let operations: Option<Vec<String>> = operations.and_then(|all| {
        all.iter()
            .map(|o| o.as_text().map(str::to_string))
            .collect()
    });
    Ok(Block {
        chain: chain.to_string(),
        chain_digest: Hash::of(chain.as_bytes()).to_hex(),
        repository: text("repository")?,
        spec: text("spec")?,
        run: text("run")?,
        attempt: u32::try_from(number("attempt")?).map_err(|_| missing("attempt"))?,
        branch_prefix: text("branchPrefix")?,
        host: text("host")?,
        host_key: host_key.ok_or_else(|| missing("hostKey"))?,
        provider: text("provider")?,
        provider_account: text("providerAccount")?,
        operations: operations.ok_or_else(|| missing("operations"))?,
        issued_at: number("issuedAt")?,
        not_after: number("notAfter")?,
        root_not_after: root_not_after(chain),
    })
}

fn root_not_after(chain: &str) -> Option<u64> {
    let root = cbor::decode(&root_payload(chain)?).ok()?;
    match root.as_map()?.get("notAfter")? {
        Value::Int(n) => u64::try_from(*n).ok(),
        _ => None,
    }
}

impl Block {
    /// The block is the one `asked` for, given to this host under its current
    /// key. Otherwise the members that differ.
    pub fn is_for(&self, asked: &Mint, host: &str, key: &[u8; 32]) -> Result<(), String> {
        let sorted = |words: &[String]| {
            let mut words = words.to_vec();
            words.sort();
            words
        };
        let Attempt {
            repository,
            run,
            attempt,
            delegation: _,
        } = &asked.of;
        let differ: Vec<&str> = [
            ("host", self.host == host),
            ("hostKey", self.host_key == *key),
            ("repository", self.repository == *repository),
            ("spec", self.spec == asked.spec),
            ("run", self.run == *run),
            ("attempt", self.attempt == *attempt),
            ("provider", self.provider == asked.provider),
            (
                "providerAccount",
                self.provider_account == asked.provider_account,
            ),
            (
                "operations",
                sorted(&self.operations) == sorted(&asked.operations),
            ),
        ]
        .into_iter()
        .filter_map(|(name, same)| (!same).then_some(name))
        .collect();
        if differ.is_empty() {
            Ok(())
        } else {
            Err(format!("it differs in {}", differ.join(", ")))
        }
    }
}
