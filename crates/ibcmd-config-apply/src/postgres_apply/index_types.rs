//! One catalog reader for PostgreSQL index-owned row and automatic array types.
//! Raw identities are retained; semantic witnesses replace only proven own OIDs.
use super::physical::query_on;
use crate::sql::{SqlParam, postgres::PgConnection};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct TypeIdentity {
    pub catalog: Value,
    pub schema: String,
    pub comment: Option<String>,
    pub labels: Value,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct IndexIdentity {
    pub oid: i64,
    pub name: String,
    pub namespace: i64,
    pub schema: String,
    pub primary: bool,
    pub reltype: i64,
    pub linked_types: i64,
    pub canonical_array: String,
    pub row: Option<TypeIdentity>,
    pub array: Option<TypeIdentity>,
}
fn number(t: &TypeIdentity, key: &str) -> Result<i64> {
    t.catalog
        .get(key)
        .and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_str().and_then(|v| v.parse().ok()))
        })
        .with_context(|| format!("missing PostgreSQL type integer {key}"))
}
fn text<'a>(t: &'a TypeIdentity, key: &str) -> Result<&'a str> {
    t.catalog
        .get(key)
        .and_then(Value::as_str)
        .with_context(|| format!("missing PostgreSQL type text {key}"))
}

pub(super) fn read(c: &mut PgConnection, qualified: &str) -> Result<Vec<IndexIdentity>> {
    let mut values = Vec::new();
    query_on(
        c,
        r#"SELECT json_build_object('oid',k.oid::bigint,'name',k.relname,'namespace',k.relnamespace::bigint,'schema',kn.nspname,'primary',i.indisprimary,'reltype',k.reltype::bigint,'linked_types',(SELECT count(*) FROM pg_type x WHERE x.typrelid=k.oid),'canonical_array',('_'||k.relname)::name::text,
    'row',CASE WHEN r.oid IS NULL THEN NULL ELSE json_build_object('catalog',to_jsonb(r)||jsonb_build_object('typsubscript',r.typsubscript::oid::bigint,'typinput',r.typinput::oid::bigint,'typoutput',r.typoutput::oid::bigint,'typreceive',r.typreceive::oid::bigint,'typsend',r.typsend::oid::bigint,'typmodin',r.typmodin::oid::bigint,'typmodout',r.typmodout::oid::bigint,'typanalyze',r.typanalyze::oid::bigint),'schema',rn.nspname,'comment',obj_description(r.oid,'pg_type'),'labels',(SELECT json_agg(json_build_object('provider',s.provider,'label',s.label) ORDER BY s.provider) FROM pg_seclabel s WHERE s.classoid='pg_type'::regclass AND s.objoid=r.oid)) END,
    'array',CASE WHEN a.oid IS NULL THEN NULL ELSE json_build_object('catalog',to_jsonb(a)||jsonb_build_object('typsubscript',a.typsubscript::oid::bigint,'typinput',a.typinput::oid::bigint,'typoutput',a.typoutput::oid::bigint,'typreceive',a.typreceive::oid::bigint,'typsend',a.typsend::oid::bigint,'typmodin',a.typmodin::oid::bigint,'typmodout',a.typmodout::oid::bigint,'typanalyze',a.typanalyze::oid::bigint),'schema',an.nspname,'comment',obj_description(a.oid,'pg_type'),'labels',(SELECT json_agg(json_build_object('provider',s.provider,'label',s.label) ORDER BY s.provider) FROM pg_seclabel s WHERE s.classoid='pg_type'::regclass AND s.objoid=a.oid)) END)::text
    FROM pg_index i JOIN pg_class k ON k.oid=i.indexrelid JOIN pg_namespace kn ON kn.oid=k.relnamespace LEFT JOIN pg_type r ON r.oid=k.reltype LEFT JOIN pg_namespace rn ON rn.oid=r.typnamespace LEFT JOIN pg_type a ON a.oid=r.typarray LEFT JOIN pg_namespace an ON an.oid=a.typnamespace WHERE i.indrelid=to_regclass($1) ORDER BY k.oid"#,
        &[SqlParam::Text(qualified)],
        &mut |mut r| {
            values.push(serde_json::from_str::<IndexIdentity>(&r.take_text(0)?)?);
            Ok(())
        },
    )?;
    for value in &values {
        value.require_linkage()?;
    }
    Ok(values)
}

impl IndexIdentity {
    pub(super) fn require_linkage(&self) -> Result<()> {
        ensure!(
            u32::try_from(self.oid).is_ok_and(|v| v > 0)
                && u32::try_from(self.namespace).is_ok_and(|v| v > 0)
                && !self.name.is_empty()
                && !self.name.contains('\0')
                && !self.schema.is_empty()
                && !self.schema.contains('\0'),
            "invalid PostgreSQL index identity"
        );
        if self.reltype == 0 {
            ensure!(
                self.row.is_none() && self.array.is_none() && self.linked_types == 0,
                "type-less PostgreSQL index has unexpected row/array linkage"
            );
        } else {
            let row = self.row.as_ref().context("index row type missing")?;
            let array = self
                .array
                .as_ref()
                .context("index automatic array type missing")?;
            ensure!(
                self.linked_types == 1
                    && number(row, "oid")? == self.reltype
                    && number(row, "typrelid")? == self.oid
                    && number(row, "typarray")? == number(array, "oid")?
                    && number(array, "typelem")? == self.reltype
                    && number(array, "typrelid")? == 0,
                "PostgreSQL index row/array OID linkage differs"
            );
            ensure!(
                u32::try_from(self.reltype).is_ok_and(|v| v > 0)
                    && u32::try_from(number(array, "oid")?).is_ok_and(|v| v > 0),
                "invalid PostgreSQL index type OID"
            );
        }
        Ok(())
    }
    pub(super) fn semantic(&self, role: &str) -> Result<Value> {
        self.require_linkage()?;
        let types = if let (Some(row), Some(array)) = (&self.row, &self.array) {
            ensure!(
                text(row, "typname")? == self.name
                    && text(array, "typname")? == self.canonical_array,
                "unrepresented PostgreSQL index type persistent name"
            );
            ensure!(
                number(row, "typnamespace")? == self.namespace
                    && number(array, "typnamespace")? == self.namespace
                    && row.schema == self.schema
                    && array.schema == self.schema,
                "unrepresented PostgreSQL index type namespace"
            );
            let mut row = row.clone();
            let mut array = array.clone();
            let r = row
                .catalog
                .as_object_mut()
                .context("invalid row type catalog")?;
            r.remove("oid");
            r.insert("typrelid".into(), "owned-index".into());
            r.insert("typarray".into(), "owned-array".into());
            r.insert("typname".into(), "owned-row".into());
            let a = array
                .catalog
                .as_object_mut()
                .context("invalid array type catalog")?;
            a.remove("oid");
            a.insert("typelem".into(), "owned-row".into());
            a.insert("typname".into(), "owned-array".into());
            serde_json::json!({"row":row,"array":array})
        } else {
            Value::Null
        };
        Ok(
            serde_json::json!({"role":role,"namespace":self.namespace,"schema":self.schema,"primary":self.primary,"types":types}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn index() -> IndexIdentity {
        IndexIdentity {
            oid: 9,
            name: "owned".into(),
            namespace: 2200,
            schema: "public".into(),
            primary: false,
            reltype: 10,
            linked_types: 1,
            canonical_array: "_owned".into(),
            row: Some(TypeIdentity {
                catalog: serde_json::json!({"oid":10,"typname":"owned","typrelid":9,"typarray":11,"typnamespace":2200,"typowner":2,"typacl":null}),
                schema: "public".into(),
                comment: None,
                labels: Value::Null,
            }),
            array: Some(TypeIdentity {
                catalog: serde_json::json!({"oid":11,"typname":"_owned","typelem":10,"typrelid":0,"typnamespace":2200,"typowner":2}),
                schema: "public".into(),
                comment: None,
                labels: Value::Null,
            }),
        }
    }
    #[test]
    fn missing_or_broken_index_type_links_never_look_like_no_type() -> Result<()> {
        let original = index();
        original.require_linkage()?;
        for broken in [
            IndexIdentity {
                row: None,
                ..original.clone()
            },
            IndexIdentity {
                array: None,
                ..original.clone()
            },
            IndexIdentity {
                reltype: 0,
                ..original.clone()
            },
            IndexIdentity {
                linked_types: 2,
                ..original.clone()
            },
        ] {
            assert!(broken.require_linkage().is_err());
        }
        let mut broken = original;
        broken.array.as_mut().unwrap().catalog["typelem"] = 999.into();
        assert!(broken.require_linkage().is_err());
        Ok(())
    }
    #[test]
    fn own_oid_normalization_retains_names_namespaces_and_annotations() -> Result<()> {
        let original = index();
        let expected = original.semantic("declared0")?;
        let mut regenerated = index();
        regenerated.oid = 19;
        regenerated.reltype = 20;
        let row = regenerated.row.as_mut().unwrap();
        row.catalog["oid"] = 20.into();
        row.catalog["typrelid"] = 19.into();
        row.catalog["typarray"] = 21.into();
        let array = regenerated.array.as_mut().unwrap();
        array.catalog["oid"] = 21.into();
        array.catalog["typelem"] = 20.into();
        assert_eq!(regenerated.semantic("declared0")?, expected);
        let mut displaced = index();
        displaced.array.as_mut().unwrap().catalog["typname"] = "__owned".into();
        assert!(displaced.semantic("declared0").is_err());
        let mut foreign = index();
        foreign.row.as_mut().unwrap().catalog["typnamespace"] = 2201.into();
        assert!(foreign.semantic("declared0").is_err());
        let mut annotated = index();
        annotated.array.as_mut().unwrap().comment = Some("retained annotation".into());
        assert_ne!(annotated.semantic("declared0")?, expected);
        let mut acl = index();
        acl.row.as_mut().unwrap().catalog["typacl"] = serde_json::json!(["foreign=U/owner"]);
        assert_ne!(acl.semantic("declared0")?, expected);
        Ok(())
    }
}
