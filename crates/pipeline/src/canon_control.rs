//! The pipeline's one constructor for canonicalization controls.

/// A control under `policy` that charges RDFC working storage (label issuers,
/// position paths and the related-hash inventory) to the search account, so the
/// policy ceiling bounds canonicalization scratch.
///
/// Admission may refuse at a tighter workspace limit than an unadmitted run; it
/// never changes a digest.
#[must_use]
pub(crate) const fn admitted<'a>(
    policy: purrdf::SearchPolicy,
    stop: Option<&'a dyn purrdf::StopSignal>,
) -> purrdf::CanonicalizationControl<'a> {
    purrdf::CanonicalizationControl::new(policy, stop)
        .with_rdfc_issuer_admission()
        .with_rdfc_position_path_admission()
        .with_rdfc_related_inventory_admission()
}
