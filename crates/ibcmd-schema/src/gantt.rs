//! Gantt wrappers in spreadsheet drawings and form attributes. Native
//! 8.3.27.2214 and 8.5.1.1621 write revision 19, where only the position
//! of intervalTextRepresentation (member 32) is confirmed. XML 2.22
//! import/export probes on 8.5.4.2145 measured its text codes and the
//! intervalEditStep codes in both hosts for revision 20.
//! Patching just the wrapper to revision 20 preserved the nested chart.

pub const EDIT_STEP_ELEMENT: &str = "intervalEditStep";
pub const FORM_EDIT_STEP_ELEMENT: &str = "d4p1:intervalEditStep";

pub fn template_supports_edit_step(root: &str, version: Option<&str>) -> bool {
    root == "MetaDataObject" && version == Some("2.22")
}

pub fn profile_supports_edit_step(profile: &str) -> bool {
    profile == "xml-2.22"
}

pub const TEXT: &[(&str, &str)] = &[("Auto", "0"), ("Show", "1"), ("DontShow", "2")];
pub const STEP: &[(&str, &str)] = &[
    ("Auto", "0"),
    ("Second", "1"),
    ("Minute", "2"),
    ("Hour", "3"),
    ("Day", "4"),
    ("Week", "5"),
    ("Month", "6"),
    ("Quarter", "7"),
    ("Year", "8"),
];
pub const PLACEMENT: &[(&str, &str)] = &[("Auto", "0"), ("Cut", "1")];

pub fn expand_revision_17(fields: &mut Vec<&str>, marker: &'static str) {
    if fields.len() == 27 && fields[0].trim() == "17" {
        fields[0] = "18";
        fields.extend(["{0,0,0}", "0", "0", marker]);
    }
}

#[derive(Debug)]
pub struct GanttTail {
    pub placement: &'static str,
    pub text: &'static str,
    pub step: &'static str,
}

impl GanttTail {
    /// Both readers already expand revision 17 to 18. Native 8.5.4.2145
    /// exports Auto for revisions 18 and 19 in XML 2.22. Members 33 and
    /// 34 were zero in every revision 20 probe, their meaning is unknown.
    pub fn read(fields: &[&str]) -> Result<Self, String> {
        let revision = fields.first().copied().unwrap_or_default().trim();
        let member = |index: usize| fields[index].trim();
        let (placement, text, step) = match (revision, fields.len()) {
            ("18", 31) => ("0", "0", "0"),
            ("19", 33) => (member(31), member(32), "0"),
            ("20", 36) => {
                // Keep the revision 19 readers' marker range. The 8.3.27.2214
                // multiple-level drawing has 0, the 8.5.4.2145 probes have 1.
                if !matches!(member(30), "0" | "1") {
                    return Err(format!("Gantt member 30 contains {}", member(30)));
                }
                for index in [33, 34] {
                    if member(index) != "0" {
                        return Err(format!("Gantt member {index} contains {}", member(index)));
                    }
                }
                (member(31), member(32), member(35))
            }
            _ => {
                return Err(format!(
                    "Gantt revision {revision} has {} members",
                    fields.len()
                ));
            }
        };
        fn decode(
            name: &str,
            code: &str,
            table: &[(&'static str, &str)],
        ) -> Result<&'static str, String> {
            table
                .iter()
                .find_map(|&(label, value)| (value == code).then_some(label))
                .ok_or_else(|| format!("unknown Gantt {name} code {code}"))
        }
        Ok(Self {
            placement: decode("textPlacement", placement, PLACEMENT)?,
            text: decode("intervalTextRepresentation", text, TEXT)?,
            step: decode("intervalEditStep", step, STEP)?,
        })
    }

    pub fn encode(text: &str, step: &str) -> (&'static str, String) {
        if step == "0" {
            ("19", text.to_owned())
        } else {
            ("20", format!("{text},0,0,{step}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gantt_tail_checks_width_codes_and_reserved_members() {
        let mut fields = vec!["0"; 31];
        fields[0] = "18";
        assert_eq!(GanttTail::read(&fields).unwrap().step, "Auto");
        fields[0] = "19";
        fields.extend(["1", "2"]);
        assert_eq!(GanttTail::read(&fields).unwrap().text, "DontShow");
        fields[0] = "20";
        assert!(GanttTail::read(&fields).is_err());
        fields.extend(["0", "0", "3"]);
        assert_eq!(GanttTail::read(&fields).unwrap().step, "Hour");
        let mut marked = fields.clone();
        marked[30] = "1";
        assert_eq!(GanttTail::read(&marked).unwrap().step, "Hour");
        for index in [30, 31, 32, 33, 34, 35] {
            let mut invalid = fields.clone();
            invalid[index] = "99";
            assert!(GanttTail::read(&invalid).unwrap_err().contains("99"));
        }
        fields.push("0");
        assert!(GanttTail::read(&fields).is_err());
    }
}
