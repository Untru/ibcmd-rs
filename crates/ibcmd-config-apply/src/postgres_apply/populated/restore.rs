//! Resident originals are restored by identity-preserving namespace moves.
use super::super::{physical, shape};
use super::layout::models;
use super::{Postimage, Recovery, index_types, read_postimage};
use crate::{
    snapshot::{ConfigurationSnapshot, postgres::RelationName},
    sql::postgres::PgConnection,
};
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::postgres::Renderer;
use std::{collections::BTreeSet, path::Path};

impl Recovery {
    pub(in crate::postgres_apply) fn require_restored(&self, c: &mut PgConnection) -> Result<()> {
        for state in &self.unchanged {
            state.require_current(c)?;
        }
        for image in &self.before {
            image.state.require_current(c)?;
        }
        Ok(())
    }
    pub(in crate::postgres_apply) fn validate(
        &self,
        source: &ConfigurationSnapshot,
        output: &[u8],
        fingerprint: [u8; 32],
        context: &str,
    ) -> Result<()> {
        self.require_binding(source, context)?;
        ensure!(
            self.output == fingerprint,
            "retained recovery output binding differs"
        );
        let old = models(&source.published_schema)?;
        let new = models(output)?;
        let names = self.names().into_iter().collect::<BTreeSet<_>>();
        let touched = self.touched.iter().cloned().collect::<BTreeSet<_>>();
        let created = self.created.iter().cloned().collect::<BTreeSet<_>>();
        ensure!(
            self.before.len() == 1
                && self.created.is_empty()
                && names.len() == self.before.len()
                && self.before.iter().any(|i| i.state.rows > 0),
            "retained recovery has no unique populated originals"
        );
        ensure!(
            old.keys().eq(new.keys())
                && old
                    .iter()
                    .all(|(name, model)| names.contains(name) || new.get(name) == Some(model)),
            "unrepresented resident structural schema change"
        );
        for name in &names {
            super::layout::require_additive(
                old.get(name).context("resident old model missing")?,
                new.get(name).context("resident new model missing")?,
            )?;
        }
        ensure!(
            touched.len() == self.touched.len()
                && created.len() == self.created.len()
                && names.is_disjoint(&created)
                && touched == names.union(&created).cloned().collect(),
            "retained recovery operations differ"
        );
        ensure!(
            self.before
                .iter()
                .map(|i| i.state.table_oid)
                .collect::<BTreeSet<_>>()
                .len()
                == self.before.len(),
            "retained original identity repeated"
        );
        let mut renames = Vec::new();
        for image in &self.before {
            ensure!(
                old.contains_key(&image.model)
                    && new.contains_key(&image.model)
                    && image.facts.name == image.model
                    && image.state.relation == RelationName::public(&image.model)?,
                "retained recovery original is not in the typed schema transition"
            );
            ensure!(
                image.facts.index_identities() == image.index_types,
                "retained original index-type evidence differs"
            );
            renames.extend(index_types::derive(
                &image.index_types,
                old.get(&image.model)
                    .context("retained original model absent")?,
                uuid::Uuid::from_bytes(self.lease.generation),
            )?);
        }
        ensure!(
            renames == self.index_renames,
            "retained index lease is not the typed deterministic plan"
        );
        ensure!(
            created
                .iter()
                .all(|n| !old.contains_key(n) && new.contains_key(n)),
            "retained recovery created model differs"
        );
        Ok(())
    }
    pub(in crate::postgres_apply) fn private_relations(&self) -> Result<Vec<(RelationName, u32)>> {
        self.before
            .iter()
            .map(|i| {
                Ok((
                    RelationName::new(&self.lease.name(), &i.model)?,
                    u32::try_from(i.state.table_oid)?,
                ))
            })
            .collect()
    }
    pub(in crate::postgres_apply) fn postimage(
        &self,
        c: &mut PgConnection,
        dir: &Path,
        source: &ConfigurationSnapshot,
        output: &[u8],
    ) -> Result<Postimage> {
        self.checked_postimage(c, dir, source, output, PublicImage::Exact)
    }

    pub(in crate::postgres_apply) fn finalization_image(
        &self,
        c: &mut PgConnection,
        dir: &Path,
        source: &ConfigurationSnapshot,
        output: &[u8],
    ) -> Result<Postimage> {
        self.checked_postimage(c, dir, source, output, PublicImage::Finalization)
    }

    fn checked_postimage(
        &self,
        c: &mut PgConnection,
        dir: &Path,
        source: &ConfigurationSnapshot,
        output: &[u8],
        public: PublicImage,
    ) -> Result<Postimage> {
        let post = read_postimage(dir)?;
        post.namespace.require_lease(&self.lease)?;
        post.namespace.require_seal(post.digest()?)?;
        post.namespace.require_public_generation(c)?;
        if matches!(public, PublicImage::Exact) {
            for state in &self.unchanged {
                state.require_current(c)?;
            }
        }
        ensure!(
            super::super::physical::relation_identities(c)? == post.public_identities,
            "public PostgreSQL relation identities changed"
        );
        let old = models(&source.published_schema)?;
        let new = models(output)?;
        ensure!(
            post.retained.len() == self.before.len() && post.public.len() == self.touched.len(),
            "retained postimage operation count differs"
        );
        ensure!(
            post.public
                .iter()
                .map(|i| i.model.clone())
                .collect::<BTreeSet<_>>()
                == self.touched.iter().cloned().collect()
                && post
                    .retained
                    .iter()
                    .map(|i| i.model.clone())
                    .collect::<BTreeSet<_>>()
                    == self.names().into_iter().collect(),
            "retained postimage names differ"
        );
        post.namespace.require_inventory(
            c,
            &post
                .retained
                .iter()
                .map(|i| (i.model.clone(), i.state.table_oid))
                .collect::<Vec<_>>(),
        )?;
        for before in &self.before {
            let image = post
                .retained
                .iter()
                .find(|i| i.model == before.model)
                .context("retained original missing")?;
            ensure!(
                image.state.relation == post.namespace.relation(&image.model)?,
                "retained relation namespace differs"
            );
            before.state.require_same_records(&image.state)?;
            let renames = index_types::for_types(&self.index_renames, &before.index_types);
            image.state.require_current(c)?;
            let model = index_types::renamed_model(
                old.get(&image.model).context("old model absent")?,
                &renames,
            );
            let facts = shape::read_retained(
                c,
                &model,
                &image.state.relation,
                &before.facts,
                &index_types::names(&renames),
                shape::NamespaceMove {
                    source_schema: "public",
                    source_oid: self.public_oid,
                    destination_schema: post.namespace.name(),
                    destination_oid: post.namespace.oid(),
                },
            )?;
            ensure!(
                facts == image.facts && facts.index_identities() == image.index_types,
                "retained catalog or public index-type postimage changed"
            );
        }
        for image in &post.public {
            ensure!(
                image.state.relation == RelationName::public(&image.model)?,
                "public postimage namespace differs"
            );
            match public {
                PublicImage::Exact => image.state.require_current(c)?,
                PublicImage::Finalization => image
                    .state
                    .require_generation(&super::rows::State::read(c, &image.state.relation)?)?,
            }
            ensure!(
                shape::read_at(
                    c,
                    new.get(&image.model).context("new model absent")?,
                    &image.state.relation
                )? == image.facts,
                "public catalog postimage changed"
            );
            ensure!(
                index_types::read(c, &image.state.relation)? == image.index_types,
                "public index type changed"
            );
        }
        Ok(post)
    }
    pub(in crate::postgres_apply) fn restore(
        &self,
        c: &mut PgConnection,
        post: &Postimage,
        source: &ConfigurationSnapshot,
        renderer: &Renderer,
    ) -> Result<()> {
        for image in &post.public {
            crate::cancel::check()?;
            image.state.require_current(c)?;
            physical::command(
                c,
                &format!("DROP TABLE {} RESTRICT", image.state.relation.quoted()?),
                "DROP TABLE",
            )?;
        }
        let old = models(&source.published_schema)?;
        for before in &self.before {
            crate::cancel::check()?;
            let image = post
                .retained
                .iter()
                .find(|i| i.model == before.model)
                .context("retained restore original missing")?;
            image.state.require_current(c)?;
            let renames = index_types::for_types(&self.index_renames, &before.index_types);
            index_types::execute(c, &image.state.relation, &renames, true)?;
            physical::command(
                c,
                &format!(
                    "ALTER TABLE {} SET SCHEMA {}",
                    image.state.relation.quoted()?,
                    renderer.identifier("public")?
                ),
                "ALTER TABLE",
            )?;
            before.state.require_current(c)?;
            ensure!(
                index_types::read(c, &before.state.relation)? == before.index_types,
                "restored index type identities differ"
            );
            ensure!(
                shape::read_at(c, old.get(&before.model).unwrap(), &before.state.relation)?
                    == before.facts,
                "restored original physical identity differs"
            );
        }
        post.namespace.require_inventory(c, &[])?;
        index_types::require_removed(c, &self.index_renames)?;
        post.namespace.drop_empty(c, renderer)
    }
    pub(in crate::postgres_apply) fn finalize(
        &self,
        c: &mut PgConnection,
        post: &Postimage,
        renderer: &Renderer,
    ) -> Result<()> {
        for image in &post.retained {
            crate::cancel::check()?;
            image.state.require_current(c)?;
            physical::command(
                c,
                &format!("DROP TABLE {} RESTRICT", image.state.relation.quoted()?),
                "DROP TABLE",
            )?;
        }
        post.namespace.require_inventory(c, &[])?;
        index_types::require_removed(c, &self.index_renames)?;
        post.namespace.drop_empty(c, renderer)
    }
}

#[derive(Clone, Copy)]
enum PublicImage {
    Exact,
    Finalization,
}
