//! A native pending predefined-job instance has an ordinary V8 container,
//! not an opaque application value. Admit only its complete default stream.

use anyhow::{Result, ensure};
use ibcmd_module_blob::v8_container::{V8Element, parse_v8_container};
use ibcmd_restructure::initial::{InitialTableRows, InitialValue};
use ibcmd_restructure::scheduled_jobs::{JobLayout, default_activation_payload};

// An element starts with two persisted 64-bit timestamps. Native and own
// clocks differ; the remaining header and exact logical stream must agree.
const ELEMENT_CLOCKS_SIZE: usize = 2 * size_of::<u64>();

/// The current-node seed is the only measured first row with one rowversion,
/// one generated operation clock, one nonnil reference and one nonnil
/// predefined Binary16 identity. Its reference is a fresh instance, not the
/// stable enumeration reference stored by other seed families.
pub(crate) fn native_generated_identity(group: &InitialTableRows, value: &InitialValue) -> bool {
    use InitialValue as V;
    if matches!(value, V::GeneratedBinary16(_)) {
        return true;
    }
    matches!(value, V::Reference(bytes) if *bytes != [0;16])
        && group.rows().len() == 1
        && group.rows()[0]
            .iter()
            .filter(|v| matches!(v, V::InitialRowVersion))
            .count()
            == 1
        && group.rows()[0]
            .iter()
            .filter(|v| matches!(v, V::DateTime(_)))
            .count()
            == 1
        && group.rows()[0]
            .iter()
            .filter(|v| matches!(v, V::Reference(bytes) if *bytes != [0;16]))
            .count()
            == 1
        && group.rows()[0]
            .iter()
            .filter(|v| matches!(v, V::Binary16(bytes) if *bytes != [0;16]))
            .count()
            == 1
}

fn default_stream(bytes: &[u8]) -> Result<V8Element> {
    let elements = parse_v8_container(bytes)?;
    let [element] = elements.as_slice() else {
        anyhow::bail!("activation condition must contain exactly one stream");
    };
    ensure!(
        element.name == JobLayout::ACTIVATION_STREAM_NAME
            && element.data == default_activation_payload()
            && element.header.len() > ELEMENT_CLOCKS_SIZE,
        "activation condition is not the measured initial default"
    );
    Ok(element.clone())
}

/// Return whether a planned blob is the typed default activation container.
/// This does not classify an arbitrary native blob as a scheduled-job value.
pub(crate) fn is_default_activation(expected: &[u8]) -> bool {
    default_stream(expected).is_ok()
}

/// Allocation padding and the two element timestamps do not establish a
/// different scheduled job. Refuse additional streams, mutations of the
/// default logical schedule, or unrecognized element flags/names.
pub(crate) fn require_default_activation(expected: &[u8], observed: &[u8]) -> Result<()> {
    let expected = default_stream(expected)?;
    let observed = default_stream(observed)?;
    ensure!(
        expected.header[ELEMENT_CLOCKS_SIZE..] == observed.header[ELEMENT_CLOCKS_SIZE..],
        "activation condition element header changed beyond its two timestamps"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_module_blob::v8_container::{build_v8_container, make_v8_element_header};

    #[test]
    fn only_initial_schedule_with_native_element_clocks_is_accepted() {
        let element = V8Element {
            name: JobLayout::ACTIVATION_STREAM_NAME.to_owned(),
            header: make_v8_element_header(JobLayout::ACTIVATION_STREAM_NAME),
            data: default_activation_payload(),
        };
        let expected = build_v8_container(std::slice::from_ref(&element)).unwrap();
        let mut native = element.clone();
        native.header[..ELEMENT_CLOCKS_SIZE].fill(1);
        let observed = build_v8_container(std::slice::from_ref(&native)).unwrap();
        assert!(is_default_activation(&expected));
        assert!(require_default_activation(&expected, &observed).is_ok());
        native.header[ELEMENT_CLOCKS_SIZE] = 1;
        assert!(
            require_default_activation(
                &expected,
                &build_v8_container(std::slice::from_ref(&native)).unwrap()
            )
            .is_err()
        );
        native = element.clone();
        native.data.push(b' ');
        assert!(
            require_default_activation(
                &expected,
                &build_v8_container(std::slice::from_ref(&native)).unwrap()
            )
            .is_err()
        );
        assert!(
            require_default_activation(
                &expected,
                &build_v8_container(&[element.clone(), element]).unwrap()
            )
            .is_err()
        );
        assert!(!is_default_activation(b"unrelated opaque bytes"));
    }
}
