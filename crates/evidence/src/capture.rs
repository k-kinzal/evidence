//! Capture claim text and citations using the same resolved versions as Core.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::format::{ObjectId, RefVersion, Selector, SnapshotStorage};
use crate::snapshot::{Resolver, Version};
use crate::{Error, Result};

/// The identity and location of an exact text selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectedText {
    /// Evidence ID of the selected subject.
    pub evidence: String,
    /// Snapshot of the subject containing the selection.
    pub snapshot: ObjectId,
    /// Storage of the snapshot, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storage: Option<SnapshotStorage>,
    /// File selected inside a directory subject.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Range of the file selected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub select: Option<Selector>,
    /// Hash of the exact text selected, including whitespace.
    pub fragment: ObjectId,
}

/// A claim definition and the exact versions of its statement and citations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimVersion {
    /// Claim ID within `statement.evidence`.
    pub claim: String,
    /// Fingerprint of the claim definition used.
    pub definition: ObjectId,
    /// Subject and selected claim text.
    pub statement: SelectedText,
    /// Selected citation text, in claim order.
    pub citations: Vec<SelectedText>,
}

/// A claim and its cited text, captured together.
#[derive(Debug, Clone)]
pub struct CapturedClaim {
    /// Claim and version identifiers.
    pub target: ClaimVersion,
    /// Exact selected claim text.
    pub statement: String,
    /// Exact selected source texts, in citation order.
    pub citations: Vec<String>,
}

impl SelectedText {
    /// The exact input version required by a derived record.
    pub fn version(&self) -> crate::SnapshotRef {
        crate::SnapshotRef {
            snapshot: self.snapshot,
            storage: self.storage,
        }
    }
}

impl crate::RecordTransaction<'_> {
    /// Freezes the exact current statement and cited versions of each requested claim.
    pub fn capture_claims(&self, targets: &[(String, String)]) -> Result<Vec<CapturedClaim>> {
        let ws = self.ws;
        let resolver = Resolver::new(ws);
        let mut versions = HashMap::new();
        let mut version = |evidence: &str, revision: RefVersion| -> Result<Version> {
            let key = (evidence.to_owned(), revision);
            if let Some(saved) = versions.get(&key) {
                return Ok(Version::clone(saved));
            }
            let pair = ws.get(evidence);
            let resolved = match revision {
                RefVersion::Current => {
                    resolver.current(pair.ok_or_else(|| Error::NotFound(evidence.to_owned()))?)
                }
                RefVersion::Revision(id) => resolver.fixed(pair, id),
            }
            .map_err(|e| Error::Invalid(format!("{evidence}: {e}")))?;
            let frozen = resolver.keep(&resolved)?;
            versions.insert(key, frozen.clone());
            Ok(frozen)
        };

        let mut captures = Vec::with_capacity(targets.len());
        for (id, claim_id) in targets {
            let pair = ws.get(id).ok_or_else(|| Error::NotFound(id.clone()))?;
            let (claim, _) = pair
                .file
                .claim(claim_id)
                .ok_or_else(|| Error::NotFound(format!("{id}#{claim_id}")))?;
            let subject = version(id, RefVersion::Current)?;
            let (statement, statement_text) =
                excerpt(&resolver, id, &subject, None, Some(&claim.select))?;
            let mut citations = Vec::with_capacity(claim.evidence.len());
            let mut citation_texts = Vec::with_capacity(claim.evidence.len());
            for reference in &claim.evidence {
                let source = version(reference.id(), reference.version())?;
                let (input, text) = excerpt(
                    &resolver,
                    reference.id(),
                    &source,
                    reference.path(),
                    reference.selector(),
                )?;
                citations.push(input);
                citation_texts.push(text);
            }
            captures.push(CapturedClaim {
                target: ClaimVersion {
                    claim: claim.id.clone(),
                    definition: crate::fingerprint::claim(claim),
                    statement,
                    citations,
                },
                statement: statement_text,
                citations: citation_texts,
            });
        }
        Ok(captures)
    }
}

fn excerpt(
    resolver: &Resolver<'_>,
    evidence: &str,
    version: &Version,
    path: Option<&str>,
    select: Option<&Selector>,
) -> Result<(SelectedText, String)> {
    let text = resolver
        .text(version, path)
        .map_err(|e| Error::Invalid(format!("{evidence}: {e}")))?;
    let text = match select {
        Some(selector) => selector
            .extract(&text)
            .map_err(|e| Error::Invalid(format!("{evidence}: {e}")))?
            .to_owned(),
        None => text,
    };
    Ok((
        SelectedText {
            evidence: evidence.to_owned(),
            snapshot: version.snapshot(),
            storage: version.storage(),
            path: path.map(str::to_owned),
            select: select.cloned(),
            fragment: ObjectId::of(text.as_bytes()),
        },
        text,
    ))
}
