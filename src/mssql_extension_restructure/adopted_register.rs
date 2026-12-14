//! Identity-only updates borrow existing fields. A type extension can require
//! an X table even when all dimensions have base UUIDs.
use super::adopted_fields::Borrowed;
use super::*;

pub(super) struct CheckedRegister {
    owner: Borrowed,
    dimensions: Vec<Borrowed>,
}

impl CheckedRegister {
    pub(super) fn classify(object: &Object) -> Result<Self> {
        let owner = Borrowed::new(&object.element, object.label(), None)?;
        anyhow::ensure!(
            !object.children().is_empty()
                && object.element.child("InternalInfo").is_none_or(|info| info
                    .children
                    .iter()
                    .all(|child| child.name == "GeneratedType"))
                && owner.controls.iter().all(|p| matches!(
                    p.name.as_str(),
                    "InformationRegisterPeriodicity" | "WriteMode"
                )),
            "{} is outside the checked register layout",
            object.label()
        );
        let mut dimensions = Vec::new();
        for child in object.children() {
            let name = child
                .child("Properties")
                .and_then(|p| p.child_text("Name"))
                .context("register member lacks a name")?;
            let member = Borrowed::new(child, name.to_owned(), None)?;
            anyhow::ensure!(
                child.name == "Dimension"
                    && child
                        .child("ChildObjects")
                        .is_none_or(|c| c.children.is_empty())
                    && child
                        .child("InternalInfo")
                        .is_none_or(|i| i.children.is_empty())
                    && matches!(member.controls.as_slice(), [t] if t.name == "Type"),
                "{} has an unmeasured member or type override: {name}",
                object.label()
            );
            dimensions.push(member);
        }
        Ok(Self { owner, dimensions })
    }

    pub(super) fn verify(&self, xml: &[u8]) -> Result<()> {
        let metadata = MetadataXml::parse(xml)?;
        let original = metadata.object()?;
        anyhow::ensure!(
            original.name == "InformationRegister"
                && Uuid::parse_str(&id(original)?)? == self.owner.base,
            "active register identity does not match the adoption"
        );
        self.owner.verify_properties(original)?;
        let children = original
            .child("ChildObjects")
            .context("active register has no dimensions")?;
        for member in &self.dimensions {
            let counterpart = children
                .children_named("Dimension")
                .find(|candidate| {
                    candidate.attr("uuid").and_then(|x| Uuid::parse_str(x).ok())
                        == Some(member.base)
                })
                .with_context(|| {
                    format!(
                        "dimension {} is not a member of the active register",
                        member.name
                    )
                })?;
            anyhow::ensure!(
                counterpart
                    .child("Properties")
                    .and_then(|p| p.child_text("Name"))
                    == Some(member.name.as_str()),
                "active dimension {} has a different name",
                member.base
            );
            member.verify_properties(counterpart)?;
        }
        Ok(())
    }

    pub(super) fn add_dimensions(
        &self,
        names: &DbNames,
        identities: &mut IdentityMap,
    ) -> Result<()> {
        for member in &self.dimensions {
            allocated_base_table(names, member.base, "Fld", &member.name)?;
            identities
                .add_adoption(member.adopted, member.base)
                .with_context(|| format!("ambiguous dimension identity for {}", member.name))?;
        }
        Ok(())
    }
}
