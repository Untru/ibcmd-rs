//! The restructure check of track rcheck (#338) as the structural gate.
//!
//! [`crate::apply_check::check_staged`] reads the `ConfigSave` of a database
//! and its active `Config` (with the online-update overlay folded in) and says
//! whether applying the stage changes tables, columns, indexes or data the
//! platform derives from the configuration. It fails closed: a change no rule
//! lists as harmless, a row it cannot read and a row it does not know are
//! reasons of class `unknown`, and any reason makes the stage a restructuring.
//! This gate refuses on exactly that, with the check's own message
//! («требуется штатный config apply: <причины>»).
//!
//! It judges what the platform's own apply would do to the database. What is
//! specific to this apply -- which new rows it can register, how it places
//! their records -- stays in [`super::objects`] and is merged into the verdict
//! by the plan, whichever gate runs.

use std::collections::HashSet;

use anyhow::{Result, ensure};

use crate::apply_check::{Reason, ReasonClass, RuleId, Verdict, check_staged};
use crate::snapshot::ConfigurationSnapshot;
use crate::sql::SqlExec;

use super::gate::{
    GateBlocker, GateInput, GateVerdict, MAX_LISTED_BLOCKERS, RestructureCheckStats, StructuralGate,
};

/// The default gate of the own apply.
pub struct ApplyCheckGate<'a> {
    sql: &'a SqlExec,
    xml_version: Option<&'static str>,
}

impl<'a> ApplyCheckGate<'a> {
    /// `xml_version` is the XML dialect the descriptors are decoded with
    /// (`2.20` for 8.3, `2.21` for 8.5); `None` lets the check infer it from
    /// the shape of the Configuration row.
    pub fn new(sql: &'a SqlExec, xml_version: Option<&'static str>) -> Self {
        Self { sql, xml_version }
    }
}

impl StructuralGate for ApplyCheckGate<'_> {
    fn name(&self) -> &'static str {
        "apply-check"
    }

    fn check(&self, input: &GateInput<'_>) -> Result<GateVerdict> {
        let mut verdict = check_staged(self.sql, input.database, self.xml_version)?;
        if input.accepted_palette_version {
            verdict.reasons.retain(|reason| {
                reason.rule != crate::apply_check::RuleId::VersionRowChanged
                    || !reason.file_name.eq_ignore_ascii_case(
                        ibcmd_restructure::service_cache::configuration_rows::VERSION,
                    )
            });
            verdict.needs_restructuring = !verdict.reasons.is_empty();
        }
        if let Some(root) = input.accepted_default_role_root {
            verdict.reasons.retain(|reason| {
                !reason.file_name.eq_ignore_ascii_case(root)
                    || !crate::portable::default_role_reason(reason)
            });
            verdict.needs_restructuring = !verdict.reasons.is_empty();
        }
        resolve_registry_reasons(&mut verdict, input.accepted_registry_reasons)?;
        Ok(gate_verdict(verdict, input.consumed_rows))
    }
}

/// Sealed source-bound proof of the exact typed descriptor reasons already
/// resolved by a complete registry/runtime/structural plan. Each producing
/// route supplies its own independently checked eligibility predicate.
/// Only the internal typed planners can construct it.
#[derive(Clone, Debug)]
pub struct RegistryReasonProof {
    source: [u8; 32],
    reasons: Vec<Reason>,
}

fn typed_descriptor_reason(reason: &Reason) -> bool {
    reason.class != ReasonClass::Unknown
        && reason.rule != RuleId::Unspecified
        && !reason.kind.is_empty()
        && (!reason.path.is_empty() || crate::portable::scheduled_jobs::membership_reason(reason))
        && reason.op.is_some()
        && uuid::Uuid::parse_str(&reason.file_name).is_ok_and(|id| !id.is_nil())
}

fn same_reason(expected: &Reason, observed: &Reason) -> bool {
    typed_descriptor_reason(expected)
        && typed_descriptor_reason(observed)
        && expected.class == observed.class
        && expected.rule == observed.rule
        && expected.kind == observed.kind
        && expected.file_name.eq_ignore_ascii_case(&observed.file_name)
        && expected.path == observed.path
        && expected.op == observed.op
}

impl RegistryReasonProof {
    pub(crate) fn verified(
        source: &ConfigurationSnapshot,
        proof_source: [u8; 32],
        reasons: Vec<Reason>,
        eligible: impl Fn(&Reason) -> bool,
    ) -> Result<Self> {
        ensure!(
            source.fingerprint()? == proof_source,
            "registry reason proof belongs to a different source snapshot"
        );
        Self::from_fingerprint(proof_source, reasons, eligible)
    }

    fn from_fingerprint(
        source: [u8; 32],
        reasons: Vec<Reason>,
        eligible: impl Fn(&Reason) -> bool,
    ) -> Result<Self> {
        ensure!(
            !reasons.is_empty()
                && reasons
                    .iter()
                    .all(|reason| typed_descriptor_reason(reason) && eligible(reason))
                && reasons.iter().all(|expected| reasons
                    .iter()
                    .filter(|other| same_reason(expected, other))
                    .count()
                    == 1),
            "registry reason proof includes an unsupported or ambiguous descriptor reason"
        );
        Ok(Self { source, reasons })
    }

    pub(crate) fn require_source(&self, source: &ConfigurationSnapshot) -> Result<()> {
        ensure!(
            source.fingerprint()? == self.source,
            "registry reason proof is stale"
        );
        Ok(())
    }
}

fn resolve_registry_reasons(
    verdict: &mut Verdict,
    proof: Option<&RegistryReasonProof>,
) -> Result<()> {
    let Some(proof) = proof else {
        return Ok(());
    };
    let proven = &proof.reasons;
    ensure!(
        proven.iter().all(typed_descriptor_reason)
            && proven.iter().all(|expected| proven
                .iter()
                .filter(|other| same_reason(expected, other))
                .count()
                == 1
                && verdict
                    .reasons
                    .iter()
                    .filter(|observed| same_reason(expected, observed))
                    .count()
                    == 1),
        "live checker differs from the complete bound registry descriptor transition"
    );
    verdict.reasons.retain(|observed| {
        !proven
            .iter()
            .any(|expected| same_reason(expected, observed))
    });
    verdict.needs_restructuring = !verdict.reasons.is_empty();
    Ok(())
}

/// The gate's answer for a verdict of the restructure check. The reasons that
/// name a row the caller consumes without moving it (the `deleted` list, when
/// the caller has read it and it asks for nothing) are dropped first: the
/// check does not know that row and calls it `unknown`.
pub(super) fn gate_verdict(mut verdict: Verdict, consumed: &HashSet<String>) -> GateVerdict {
    if !consumed.is_empty() {
        let before = verdict.reasons.len();
        verdict
            .reasons
            .retain(|reason| !consumed.contains(&reason.file_name.to_ascii_lowercase()));
        if verdict.reasons.len() != before {
            verdict.needs_restructuring = !verdict.reasons.is_empty();
        }
    }
    // Refuse on a restructuring, on any reason the check could not place
    // (`unknown`), and on a verdict that left files with data out.
    let unknown = verdict
        .reasons
        .iter()
        .any(|reason| reason.class == ReasonClass::Unknown);
    let required = verdict.needs_restructuring || unknown || !verdict.is_conclusive();
    if required {
        verdict.needs_restructuring = true;
    }
    let refusal = verdict.refusal().or_else(|| {
        required.then(|| {
            "требуется штатный config apply: проверка не смогла исключить реструктуризацию"
                .to_owned()
        })
    });

    let mut gate = GateVerdict {
        restructuring_required: required,
        requires_eds_service_projection: verdict.stats.eds_service_changes != 0,
        gate: "apply-check".to_owned(),
        refusal,
        ..GateVerdict::default()
    };
    for reason in verdict.reasons.iter().take(MAX_LISTED_BLOCKERS) {
        gate.blockers.push(GateBlocker {
            row: reason.file_name.clone(),
            reason: format!("[{}] {}", reason.class.label(), reason.summary()),
        });
    }
    gate.blockers_omitted = verdict.reasons.len().saturating_sub(MAX_LISTED_BLOCKERS);
    gate.stats.bodies_by_role = verdict.stats.body_rows_by_role.clone();
    gate.stats.restructure_check = Some(RestructureCheckStats {
        staged_rows: verdict.stats.staged_rows,
        descriptors_compared: verdict.stats.descriptors_compared,
        body_rows_compared: verdict.stats.body_rows_compared,
        objects_changed: verdict.objects.len(),
        notes: verdict.notes.len() + verdict.stats.notes_dropped,
    });
    gate
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apply_check::Reason;

    fn reason(class: ReasonClass, file_name: &str, change: &str) -> Reason {
        Reason {
            class,
            object: format!("Object {file_name}"),
            file_name: file_name.to_owned(),
            property: "Properties/X".to_owned(),
            change: change.to_owned(),
            ..Reason::default()
        }
    }

    fn none() -> HashSet<String> {
        HashSet::new()
    }

    #[test]
    fn a_stage_with_no_reason_passes_and_keeps_the_figures() {
        let mut verdict = Verdict::new("rows");
        verdict.stats.staged_rows = 30;
        verdict.stats.descriptors_compared = 2;
        verdict
            .stats
            .body_rows_by_role
            .insert("Module".to_owned(), 7);
        let gate = gate_verdict(verdict, &none());
        assert!(!gate.restructuring_required);
        assert!(gate.refusal.is_none());
        assert!(gate.blockers.is_empty());
        assert_eq!(gate.gate, "apply-check");
        assert_eq!(gate.stats.bodies_by_role.get("Module"), Some(&7));
        let check = gate.stats.restructure_check.expect("the check's figures");
        assert_eq!((check.staged_rows, check.descriptors_compared), (30, 2));
        let mut eds = Verdict::new("rows");
        eds.stats.eds_service_changes = 1;
        let gate = gate_verdict(eds, &none());
        assert!(!gate.restructuring_required && gate.requires_eds_service_projection);
    }

    #[test]
    fn a_structural_reason_refuses_in_the_checks_own_words() {
        let mut verdict = Verdict::new("rows");
        verdict.push_reason(reason(ReasonClass::Structure, "aaaa", "9 -> 12"));
        let gate = gate_verdict(verdict, &none());
        assert!(gate.restructuring_required);
        let refusal = gate.refusal.expect("a refusal");
        assert!(
            refusal.starts_with("требуется штатный config apply: "),
            "{refusal}"
        );
        assert!(refusal.contains("9 -> 12"), "{refusal}");
        assert_eq!(gate.blockers.len(), 1);
        assert!(gate.blockers[0].reason.starts_with("[structure] "));
        assert_eq!(gate.blockers[0].row, "aaaa");
    }

    #[test]
    fn an_unknown_reason_refuses_even_when_the_flag_was_not_raised() {
        let mut verdict = Verdict::new("rows");
        // a verdict built by hand: a reason of class unknown without the flag
        verdict.reasons.push(reason(
            ReasonClass::Unknown,
            "bbbb",
            "a row the check does not know",
        ));
        assert!(!verdict.needs_restructuring);
        let gate = gate_verdict(verdict, &none());
        assert!(gate.restructuring_required);
        assert!(gate.refusal.is_some());
    }

    #[test]
    fn a_verdict_that_left_files_out_is_not_a_pass() {
        let mut verdict = Verdict::new("tree-db");
        verdict.incomplete = true;
        let gate = gate_verdict(verdict, &none());
        assert!(gate.restructuring_required);
        assert!(
            gate.refusal
                .expect("a refusal")
                .starts_with("требуется штатный config apply")
        );
    }

    #[test]
    fn the_reason_of_a_consumed_row_is_dropped_and_nothing_else() {
        let mut verdict = Verdict::new("rows");
        verdict.push_reason(reason(
            ReasonClass::Unknown,
            "deleted",
            "ConfigSave holds a row the check does not know",
        ));
        let mut consumed = HashSet::new();
        consumed.insert("deleted".to_owned());
        // alone, the row was the only reason: the stage passes
        let gate = gate_verdict(verdict.clone(), &consumed);
        assert!(!gate.restructuring_required);
        assert!(gate.refusal.is_none());
        // not consumed, it refuses
        assert!(gate_verdict(verdict.clone(), &none()).restructuring_required);
        // next to a real reason, the real one stays
        verdict.push_reason(reason(ReasonClass::Data, "cccc", "content changed"));
        let gate = gate_verdict(verdict, &consumed);
        assert!(gate.restructuring_required);
        assert_eq!(gate.blockers.len(), 1);
        assert_eq!(gate.blockers[0].row, "cccc");
    }

    #[test]
    fn scheduled_jobs_resolve_only_exact_proven_live_checker_reasons() {
        use crate::apply_check::{ChangeOp, RuleId, Seg};
        use crate::portable::scheduled_jobs::runtime_reason;
        let first = uuid::Uuid::from_u128(17).to_string();
        let second = uuid::Uuid::from_u128(18).to_string();
        let make = |owner: &str, property: &str, next: &str| Reason {
            class: ReasonClass::Data,
            rule: RuleId::ScheduledJobStored,
            file_name: owner.into(),
            kind: "ScheduledJob".into(),
            path: vec![
                Seg {
                    name: "Properties".into(),
                    label: None,
                },
                Seg {
                    name: property.into(),
                    label: None,
                },
            ],
            op: Some(ChangeOp::Modified {
                old: "old".into(),
                new: next.into(),
            }),
            ..Reason::default()
        };
        let reason = make(&first, "Description", "new");
        let proof =
            RegistryReasonProof::from_fingerprint([1; 32], vec![reason.clone()], runtime_reason)
                .unwrap();
        assert!(
            RegistryReasonProof::from_fingerprint(
                [1; 32],
                vec![reason.clone(), reason.clone()],
                runtime_reason
            )
            .is_err()
        );
        let mut verdict = Verdict::new("rows");
        verdict.push_reason(reason.clone());
        assert!(gate_verdict(verdict.clone(), &none()).restructuring_required);
        resolve_registry_reasons(&mut verdict, Some(&proof)).unwrap();
        assert!(!gate_verdict(verdict, &none()).restructuring_required);

        for unproved in [
            make(&first, "Use", "new"),
            make(&second, "Description", "new"),
            make(&first, "Description", "other"),
        ] {
            let mut verdict = Verdict::new("rows");
            verdict.push_reason(reason.clone());
            verdict.push_reason(unproved.clone());
            resolve_registry_reasons(&mut verdict, Some(&proof)).unwrap();
            assert_eq!(verdict.reasons, vec![unproved]);
            assert!(gate_verdict(verdict, &none()).restructuring_required);
        }
        let mut stale = Verdict::new("rows");
        stale.push_reason(make(&first, "Description", "different"));
        assert!(resolve_registry_reasons(&mut stale, Some(&proof)).is_err());
        assert!(gate_verdict(stale, &none()).restructuring_required);
        let unknown = make(&first, "Use", "new");
        assert!(
            RegistryReasonProof::from_fingerprint([1; 32], vec![unknown], runtime_reason).is_err()
        );
        let mut disable = make(&first, "Use", "false");
        disable.op = Some(ChangeOp::Modified {
            old: "true".into(),
            new: "false".into(),
        });
        let mut activate = make(&first, "Predefined", "true");
        activate.op = Some(ChangeOp::Modified {
            old: "false".into(),
            new: "true".into(),
        });
        use crate::portable::scheduled_jobs::runtime_reasons;
        assert!(runtime_reasons(std::slice::from_ref(&disable)));
        assert!(runtime_reasons(&[disable.clone(), activate.clone()]));
        activate.file_name = second.clone();
        let mut two_owners = Verdict::new("rows");
        two_owners.push_reason(disable.clone());
        two_owners.push_reason(activate.clone());
        // Once both directional booleans are supported, a different owner
        // is still not covered by an exact proof of the first owner.
        let only_first =
            RegistryReasonProof::from_fingerprint([1; 32], vec![disable], runtime_reason).unwrap();
        resolve_registry_reasons(&mut two_owners, Some(&only_first)).unwrap();
        assert_eq!(two_owners.reasons, vec![activate]);
        let mut typed = make(&first, "Type", "new");
        typed.kind = "SessionParameter".into();
        typed.rule = RuleId::PropertyNotCovered;
        typed.class = ReasonClass::Structure;
        let structural =
            RegistryReasonProof::from_fingerprint([1; 32], vec![typed.clone()], |reason| {
                reason.rule == RuleId::PropertyNotCovered && reason.kind == "SessionParameter"
            })
            .unwrap();
        let mut verdict = Verdict::new("rows");
        verdict.push_reason(typed.clone());
        resolve_registry_reasons(&mut verdict, Some(&structural)).unwrap();
        assert!(verdict.reasons.is_empty());
        typed.class = ReasonClass::Unknown;
        assert!(RegistryReasonProof::from_fingerprint([1; 32], vec![typed], |_| true).is_err());
    }

    #[test]
    fn the_blocker_list_is_capped_and_the_rest_counted() {
        let mut verdict = Verdict::new("rows");
        for index in 0..(MAX_LISTED_BLOCKERS + 7) {
            verdict.push_reason(reason(
                ReasonClass::Structure,
                &format!("row{index}"),
                "added",
            ));
        }
        let gate = gate_verdict(verdict, &none());
        assert_eq!(gate.blockers.len(), MAX_LISTED_BLOCKERS);
        assert_eq!(gate.blockers_omitted, 7);
    }
}
