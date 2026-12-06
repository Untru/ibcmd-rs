//! Small public, independently measured first InformationRegister controls.
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Plain,
    Periodic,
    Recorders,
    Types,
    Complete,
}

pub fn append(
    source: &Path,
    coverage: &Path,
    modern: bool,
    config: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    case: Case,
) {
    let platform = if modern { "8.5.1.1529" } else { "8.3.27.2214" };
    let native = coverage.join(platform).join("combined/native");
    if case == Case::Complete {
        for case in [Case::Plain, Case::Periodic, Case::Recorders, Case::Types] {
            append(source, coverage, modern, config, files, case);
        }
    }
    let mut children = String::new();
    let mut add = |kind: &str, folder: &str, name: &str, bytes: Vec<u8>| {
        children.push_str(&format!("<{kind}>{name}</{kind}>"));
        files.push((source.join(format!("{folder}/{name}.xml")), Arc::new(bytes)));
    };
    let names: &[&str] = match case {
        Case::Plain => &["CovTemplate"],
        Case::Periodic => &[
            "CovInformationRegisterPeriodicity_Day",
            "CovInformationRegisterPeriodicity_Second",
            "CovEnableTotalsSliceFirst_true",
            "CovEnableTotalsSliceLast_true",
            "CovMainFilterOnPeriod_true",
        ],
        Case::Recorders => &[
            "CovRsAlpha",
            "CovRsBeta",
            "CovRsDelta",
            "CovRsEpsilon",
            "CovRsGamma",
        ],
        Case::Types => &[
            "CovDefinedResourceTemplate",
            "CovResourceStorageTemplate",
            "CovNetworkOptions",
        ],
        Case::Complete => &[
            "CovListPresentation_Cov",
            "CovExtendedListPresentation_Cov",
            "CovRecordPresentation_Cov",
            "CovExtendedRecordPresentation_Cov",
            "CovExplanation_Cov",
        ],
    };
    for name in names {
        let bytes = std::fs::read(native.join(format!("InformationRegisters/{name}.xml"))).unwrap();
        // Use the measured Boolean resource/dimension model without the
        // separate owned-command cohort.
        let bytes = if *name == "CovNetworkOptions" {
            let mut xml = String::from_utf8(bytes).unwrap();
            let start = xml.find("<Command uuid=").unwrap();
            let end = start + xml[start..].find("</Command>").unwrap() + "</Command>".len();
            xml.replace_range(start..end, "");
            xml.into_bytes()
        } else {
            bytes
        };
        add("InformationRegister", "InformationRegisters", name, bytes);
    }
    if case == Case::Periodic {
        // Reproduce the historical independently measured 4 additional
        // period and both-totals variants from the ordinary template.
        let bytes = std::fs::read(native.join("InformationRegisters/CovTemplate.xml")).unwrap();
        let model = MetadataXml::parse(&bytes).unwrap();
        let object = model.object().unwrap();
        let mut identities = vec![object.attr("uuid").unwrap()];
        for generated in &object.child("InternalInfo").unwrap().children {
            identities.extend([
                generated.child_text("TypeId").unwrap(),
                generated.child_text("ValueId").unwrap(),
            ]);
        }
        for member in &object.child("ChildObjects").unwrap().children {
            identities.push(member.attr("uuid").unwrap());
        }
        let template = String::from_utf8(bytes.clone()).unwrap();
        for (i, period) in ["Month", "Quarter", "Year", "Day"].into_iter().enumerate() {
            let name = format!("CovPeriodic{period}");
            let mut xml = template
                .replace("CovTemplate", &name)
                .replace(
                    "<InformationRegisterPeriodicity>Nonperiodical",
                    &format!("<InformationRegisterPeriodicity>{period}"),
                )
                .replace("<MainFilterOnPeriod>false", "<MainFilterOnPeriod>true")
                .replace(
                    "<EnableTotalsSliceFirst>false",
                    "<EnableTotalsSliceFirst>true",
                )
                .replace(
                    "<EnableTotalsSliceLast>false",
                    "<EnableTotalsSliceLast>true",
                );
            for (n, id) in identities.iter().enumerate() {
                xml = xml.replace(
                    id,
                    &Uuid::from_u128(0x817b000 + i as u128 * 32 + n as u128).to_string(),
                );
            }
            add(
                "InformationRegister",
                "InformationRegisters",
                &name,
                xml.into_bytes(),
            );
        }
    }
    if case == Case::Recorders {
        add(
            "Document",
            "Documents",
            "CovRsRecorder",
            std::fs::read(native.join("Documents/CovRsRecorder.xml")).unwrap(),
        );
    }
    if case == Case::Types {
        add(
            "DefinedType",
            "DefinedTypes",
            "CovResourceType",
            std::fs::read(native.join("DefinedTypes/CovResourceType.xml")).unwrap(),
        );
    }
    let xml = String::from_utf8(std::mem::take(config)).unwrap();
    *config = xml
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}
