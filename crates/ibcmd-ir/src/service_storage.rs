//! Bind text names only at indexed input and output boundaries.
use crate::ir::{IrObject, IrValue, RefResolver, XdtoPackageRef};
use crate::wire::is_uuid;
use anyhow::{Result, bail};
use ibcmd_format_schema::{
    ObjectKind, common_module, event_subscription, scheduled_job, web_service, xdto_package,
};
use ibcmd_restructure::brace::NIL_UUID;

fn target(uuid: &str, kind: &str, resolver: &dyn RefResolver) -> Result<String> {
    let id = uuid.to_ascii_lowercase();
    if let Some(name) = resolver.name_of(&id) {
        if name
            .split_once('.')
            .is_some_and(|(k, n)| k == kind && !n.is_empty() && !n.contains('.'))
        {
            return Ok(name.to_owned());
        }
        bail!("expected {kind} for {uuid}, got {name}");
    }
    if resolver.allow_raw_unresolved_db_refs()
        || (kind == common_module::KIND && resolver.absent_object(&id) == Some(true))
    {
        return Ok(uuid.to_owned());
    }
    bail!("unresolved {kind} reference {uuid}")
}

pub(crate) fn handler_name(
    module: &str,
    method: &str,
    resolver: &dyn RefResolver,
) -> Result<String> {
    if module == NIL_UUID && method.is_empty() {
        return Ok(String::new());
    }
    let name = target(module, common_module::KIND, resolver)?;
    if method.is_empty() {
        Ok(name)
    } else {
        Ok(format!("{name}.{method}"))
    }
}

pub(crate) fn package_uuid(name: &str, resolver: &dyn RefResolver) -> Result<String> {
    let raw = name.strip_prefix("0:").unwrap_or(name);
    if is_uuid(raw) {
        return Ok(raw.to_owned());
    }
    if !name
        .split_once('.')
        .is_some_and(|(k, n)| k == xdto_package::KIND && !n.is_empty() && !n.contains('.'))
    {
        bail!("expected XDTO package, got {name}");
    }
    crate::typed_value::resolve_uuid_or_explicit(name, resolver)
}

pub(crate) fn package_name(uuid: &str, resolver: &dyn RefResolver) -> Result<String> {
    target(uuid, xdto_package::KIND, resolver)
}

pub(crate) fn bind(object: &mut IrObject, resolver: &dyn RefResolver) -> Result<()> {
    if resolver.defer_command_names() {
        return Ok(());
    }
    let field = match object.kind {
        ObjectKind::ScheduledJob => scheduled_job::F_METHOD_NAME,
        ObjectKind::EventSubscription => event_subscription::F_HANDLER,
        ObjectKind::WebService => {
            if let Some(IrValue::XdtoPackages(items)) =
                object.fields.get_mut(&web_service::F_XDTO_PACKAGES)
            {
                for item in items {
                    if let XdtoPackageRef::Reference(name) = item {
                        *item = XdtoPackageRef::Uuid(package_uuid(name, resolver)?);
                    }
                }
            }
            return Ok(());
        }
        _ => return Ok(()),
    };
    if let Some(value) = object.get(field) {
        let (module, method) = crate::brace_codec::handler_pair(Some(value), resolver, field.0)?;
        object.set(
            field,
            IrValue::Handler {
                module,
                method: method.to_owned(),
            },
        );
    }
    Ok(())
}
