//! Main reference-index input captured by the active extension snapshot.
use super::{PostgresMetadataReader, decode_bytea, text};
use crate::mssql_dump::extension::{
    BaseIndexProvider,
    base_snapshot::{BaseCensus, PartHeader},
};
use anyhow::{Context, Result, ensure};

fn header(row: &[Option<Vec<u8>>]) -> Result<(String, u32, PartHeader)> {
    Ok((
        text(row, 0)?,
        text(row, 1)?.parse()?,
        PartHeader {
            total: text(row, 2)?.parse()?,
            attributes: text(row, 3)?.parse()?,
            octets: Some(text(row, 4)?.parse()?),
        },
    ))
}

pub(super) fn capture(reader: &mut PostgresMetadataReader<'_>) -> Result<BaseIndexProvider> {
    let mut count = None;
    reader.select("SELECT count(*) FROM ONLY public.config", &mut |row| {
        ensure!(
            row.len() == 1 && count.is_none(),
            "invalid base Config count receipt"
        );
        count = Some(text(&row, 0)?.parse::<u64>()?);
        Ok(())
    })?;
    let mut census = BaseCensus::new(count.context("missing base Config count receipt")?);
    reader.select("SELECT filename::text,partno::bigint,datasize::bigint,attributes::bigint,octet_length(binarydata)::bigint FROM ONLY public.config",&mut |row|{
        ensure!(row.len()==5,"invalid base Config physical header");
        let (name,part,h)=header(&row)?;
        census.add_header(name,part,h)
    })?;
    let selected = census.admit_headers()?;
    if !selected.is_empty() {
        reader.select("SELECT filename::text,partno::bigint,datasize::bigint,attributes::bigint,octet_length(binarydata)::bigint,encode(binarydata,'hex') FROM ONLY public.config WHERE position('.' IN filename::text)=0",&mut |row|{
            ensure!(row.len()==6,"invalid base Config selected part receipt");
            let (name,part,h)=header(&row)?;
            let bytes=decode_bytea(row[5].as_deref().context("NULL base descriptor payload")?)?;
            census.add_payload(name,part,h,bytes)
        })?;
    }
    census.finish()
}
