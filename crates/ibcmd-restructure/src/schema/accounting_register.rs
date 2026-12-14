//! Account register's movement, account balances, optional correspondence,
//! and options relations. The measured chart has no extra dimensions.
use super::accumulation::{
    accumulation_total_resource, declared_index_with_record_number, register_option_entry, relation,
};
use super::*;
use ibcmd_schema::accounting_register as l;

pub struct AccountingRelations {
    pub main: u64,
    pub totals: u64,
    pub correspondence: Option<u64>,
    pub turnover_dt: u64,
    pub turnover_ct: u64,
    pub turnover: u64,
}

pub fn accounting_register_entries(
    numbers: &AccountingRelations,
    recorder: u64,
    account: u64,
    splitting: bool,
    resource: &FieldEntry,
    shared: Vec<FieldEntry>,
) -> Result<Vec<Brace>> {
    anyhow::ensure!(
        numbers.main > 0 && numbers.totals > 0 && recorder > 0 && account > 0,
        "invalid initial accounting relation numbers"
    );
    let reference = |name, table: &str, num| {
        FieldEntry::new(
            name,
            false,
            vec![TypeEntry::new("R", 0, 0, &format!("{table}{num}"), 3)],
        )
    };
    let field =
        |name, tag, len| FieldEntry::new(name, false, vec![TypeEntry::new(tag, len, 0, "", 0)]);
    let account_field = |name| reference(name, "Acc", account);
    let mut main = vec![
        field("Period", "T", 0),
        reference("Recorder", "Document", recorder),
        field("LineNo", "N", 9),
        field("Active", "L", 0),
    ];
    let mut indexes = vec![
        declared_index_brace("ByPeriod", true, true, &["Period", "Recorder", "LineNo"]),
        declared_index_with_record_number("ByRecorder", true, false, true, &["Recorder", "LineNo"]),
    ];
    if numbers.correspondence.is_some() {
        main.extend([account_field("AccountDt"), account_field("AccountCt")]);
        indexes.extend([
            index_brace(
                "ByAccountDt",
                true,
                &["AccountDt", "Period", "Recorder", "LineNo"],
            ),
            index_brace(
                "ByAccountCt",
                true,
                &["AccountCt", "Period", "Recorder", "LineNo"],
            ),
        ]);
    } else {
        main.extend([field("Correspond", "N", 1), account_field("Account")]);
        indexes.push(index_brace(
            "ByAccount",
            true,
            &["Account", "Period", "Recorder", "LineNo"],
        ));
    }
    main.push(resource.clone());
    main.extend(shared);
    let mut output = vec![relation(
        format!("{}{id}", l::TABLE_KIND, id = numbers.main),
        numbers.main,
        &main,
        indexes,
    )];
    let mut widened = accumulation_total_resource(resource)?;
    // Native account totals keep all four numeric values nullable even
    // when the splitter column is present (both supported profiles).
    widened.nullable = true;
    let mut totals = vec![
        account_field("Account"),
        field("Period", "T", 0),
        widened.clone(),
    ];
    for (kind, num) in [
        (l::TURNOVER_DT, numbers.turnover_dt),
        (l::TURNOVER_CT, numbers.turnover_ct),
        (l::TURNOVER, numbers.turnover),
    ] {
        let mut f = widened.clone();
        f.name = format!("{kind}{num}");
        totals.push(f);
    }
    let mut total_keys = vec!["Account", "Period"];
    if splitting {
        totals.push(field("Splitter", "N", 10));
        total_keys.push("Splitter");
    }
    output.push(relation(
        format!("{}{id}", l::TOTALS_KIND, id = numbers.totals),
        numbers.totals,
        &totals,
        vec![declared_index_brace("ByPeriod", true, true, &total_keys)],
    ));
    if let Some(number) = numbers.correspondence {
        anyhow::ensure!(
            !splitting,
            "unmeasured matching correspondence and totals splitting"
        );
        let fields = [
            field("Period", "T", 0),
            account_field("AccountDt"),
            account_field("AccountCt"),
            widened,
        ];
        output.push(relation(
            format!("{}{number}", l::CORRESPONDENCE_KIND),
            number,
            &fields,
            vec![
                index_brace("ByDt", true, &["Period", "AccountDt", "AccountCt"]),
                index_brace("ByCt", true, &["Period", "AccountCt", "AccountDt"]),
                declared_index_brace("ByPeriod", false, true, &["Period"]),
            ],
        ));
    }
    Ok(output)
}
pub fn accounting_option_entry(number: u64) -> Result<Brace> {
    register_option_entry(number, l::OPTION_KIND)
}
