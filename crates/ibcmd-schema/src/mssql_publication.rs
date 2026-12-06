//! Measured SQL Server first-publication lock options (8.3.27.2214 and
//! 8.5.1.1529). Core storage roles are distinct from application metadata.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FirstCoreLockRole {
    pub table: &'static str,
    pub disable_escalation: bool,
    pub primary: Option<FirstCorePrimaryRole>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FirstCorePrimaryRole {
    /// Explicit name for core stores; None denotes a system-assigned name
    /// that must be discovered and bound in the actual database catalog.
    pub name: Option<&'static str>,
    /// Measured clustered primary key, in exact key-column order.
    pub columns: &'static str,
}

pub const FILE_PART_PRIMARY_COLUMNS: &str = "FileName,PartNo";
pub const IB_VERSION_TABLE: &str = "IBVersion";

/// Values returned by SQL Server's lock-escalation catalog and accepted by
/// ALTER TABLE. This is a backend vocabulary, not an application-name rule.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LockEscalation {
    Table,
    Disable,
    Auto,
}

impl LockEscalation {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "TABLE" => Some(Self::Table),
            "DISABLE" => Some(Self::Disable),
            "AUTO" => Some(Self::Auto),
            _ => None,
        }
    }

    pub const fn sql(self) -> &'static str {
        match self {
            Self::Table => "TABLE",
            Self::Disable => "DISABLE",
            Self::Auto => "AUTO",
        }
    }
}

/// The core option transition belongs to a new physical relation
/// generation, not to descriptor-only publication. An empty root and
/// WebSocket-only roots (including a retained core row seed and a logical
/// Consts reservation) leave the pre-existing core lock options untouched.
pub const fn first_core_lock_transition_required(created_relation_count: usize) -> bool {
    created_relation_count != 0
}

/// Native create and staging leave these core tables/options as created;
/// first physical application disables escalation on ten core tables and
/// page locks on fourteen retained clustered primary indexes (seven named
/// FileName/PartNo stores and seven system-named core primary keys).
/// No other retained core relation is changed.
pub const FIRST_CORE_LOCK_ROLES: &[FirstCoreLockRole] = &[
    table_only("_YearOffset"),
    named_store("Config", "ByNameNo_Config"),
    named_store("ConfigCAS", "ByNameNo_ConfigCAS"),
    named_store("ConfigCASSave", "ByNameNo_ConfigCASSave"),
    named_store("ConfigSave", "ByNameNo_ConfigSave"),
    table_only("DBSchema"),
    named_store("DepotFiles", "ByNameNo_DepotFiles"),
    named_store("Files", "ByNameNo_Files"),
    table_only(IB_VERSION_TABLE),
    named_store("Params", "ByNameNo_Params"),
    system_primary("_STTModels", "_IDRRef"),
    system_primary("_STTModelsDesc", "_IDRRef"),
    system_primary("_ExtensionsInfo", "_IDRRef"),
    system_primary("_ExtensionsInfoNGS", "_IDRRef"),
    system_primary("SchemaStorage", "SchemaID"),
    system_primary("V8CMSDPWDS", "PwdHash"),
    system_primary("v8users", "ID"),
];

const fn table_only(table: &'static str) -> FirstCoreLockRole {
    FirstCoreLockRole {
        table,
        disable_escalation: true,
        primary: None,
    }
}

const fn named_store(table: &'static str, name: &'static str) -> FirstCoreLockRole {
    FirstCoreLockRole {
        table,
        disable_escalation: true,
        primary: Some(FirstCorePrimaryRole {
            name: Some(name),
            columns: FILE_PART_PRIMARY_COLUMNS,
        }),
    }
}

const fn system_primary(table: &'static str, columns: &'static str) -> FirstCoreLockRole {
    FirstCoreLockRole {
        table,
        disable_escalation: false,
        primary: Some(FirstCorePrimaryRole {
            name: None,
            columns,
        }),
    }
}
