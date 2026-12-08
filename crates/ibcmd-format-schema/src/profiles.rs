//! Declarative platform profile metadata (`8.3.27`, `8.5.1`, `8.5.4`).

use crate::ProfileId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfileDescriptor {
    pub id: ProfileId,
    pub series: &'static str,
    pub xml_version: &'static str,
    pub edt_profile: &'static str,
    pub packed_version: u32,
}

pub const PROFILES: &[ProfileDescriptor] = &[
    ProfileDescriptor {
        id: ProfileId::V8_3_27,
        series: "8.3.27",
        xml_version: "2.20",
        edt_profile: "edt-2025.2.3-xml-2.20",
        packed_version: 80_327,
    },
    ProfileDescriptor {
        id: ProfileId::V8_5_1,
        series: "8.5.1",
        xml_version: "2.21",
        edt_profile: "edt-2025.2.3-xml-2.21",
        packed_version: 80_501,
    },
    ProfileDescriptor {
        id: ProfileId::V8_5_4,
        series: "8.5.4",
        xml_version: "2.22",
        edt_profile: "edt-2025.2.3-xml-2.22",
        packed_version: 80_504,
    },
];

pub fn descriptor(profile: ProfileId) -> &'static ProfileDescriptor {
    PROFILES
        .iter()
        .find(|p| p.id == profile)
        .expect("every ProfileId has a ProfileDescriptor")
}
