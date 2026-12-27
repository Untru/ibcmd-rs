"""Static controls use public Git objects or the matching C1 source spelling."""
from unittest import TestCase

import descriptor_consumers as dc


class DescriptorConsumers(TestCase):
    def test_schema_and_ir_consumers(self):
        rev = dc.git("rev-parse", "HEAD").strip()
        design = dc.git("show", rev + ":" + dc.C1)
        snapshot = dc.inventory(rev, design)
        self.assertEqual(len(snapshot["value_kinds"]), 36)
        self.assertEqual(snapshot["ir_object"].keys(), dc.CONSUMERS)
        self.assertEqual(tuple(snapshot["counts"]), dc.ROLES)
        schema = dc.git("show", rev + ":crates/ibcmd-format-schema/src/lib.rs")
        with self.assertRaisesRegex(ValueError, "CommandGroup"):
            dc.check_kinds(schema, design.replace("| CommandGroup |", "| Picture |"))

    def test_optional_name_index_and_wrapped_call(self):
        source = """    pub(crate) fn project(&self, names: Option<&dyn RefResolver>) -> Result<PictureIr> {
        if let Some(resolver) = names {
            resolver
                .picture_name_of(&uuid)
        }
    }"""
        row, = dc.parameters(dc.IR + "command_storage.rs", source, ["picture_name_of"])
        self.assertEqual((row["function"], row["role"]), ("project", "projection"))
        self.assertEqual(row["calls"], [[4, "picture_name_of"]])

    def test_qualified_forwarder(self):
        source = """fn decode_constant_row_for_export(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn ibcmd_ir::RefResolver,
) -> Result<IrObject> {
    ibcmd_ir::brace_codec::decode_constant_row_with_revision(row, profile, resolver)
}"""
        row, = dc.parameters(dc.MODEL + "ir_codec.rs", source, ["name_of"])
        self.assertEqual((row["role"], row["line"], row["calls"]), ("adapter", 4, []))
        with self.assertRaisesRegex(ValueError, "unclassified"):
            dc.parameters(dc.MODEL + "other.rs", source, ["name_of"])

    def test_mixed_bindings_only_include_observed_paths(self):
        storage = [f"rev:{dc.IR}brace_codec.rs:684:Some(crate::service_storage::package_uuid(name, resolver))",
                   f"rev:{dc.IR}brace_codec.rs:1212:StoredPicture::from_picture(picture, resolver)?"]
        projection = [f"rev:{dc.IR}command_storage.rs:372:let picture = StoredPicture::from_picture(value, resolver)?;",
                      f"rev:{dc.IR}service_storage.rs:74:*item = XdtoPackageRef::Uuid(package_uuid(name, resolver)?);"]
        for sites, roles in [(projection, ["projection"]), (storage + projection, ["storage", "projection"])]:
            result = dc.classify(sites, None, [])
            bindings = {(s["target"], s["role"]) for s in result["identity_bindings"]}
            self.assertEqual(bindings, {(name, role) for name in dc.BINDINGS for role in roles})

    def test_factory_and_local_are_not_signature_parameters(self):
        path = dc.MODEL + "ir_codec.rs"
        factory = f"rev:{path}:539:pub(super) fn indexed_resolver() -> impl RefResolver {{"
        call = f"rev:{dc.MODEL}external_data_source.rs:251:    &ir_codec::indexed_resolver()"
        before = dc.classify([factory, call], None, [])
        self.assertEqual(before["factories"][0]["role"], "adapter")
        self.assertEqual(before["factory_calls"][0]["line"], 251)
        self.assertEqual(before["parameters"], [])
        after = dc.classify([f"rev:{path}:874:    let resolver: &dyn RefResolver = match codec {{"], None, [])
        self.assertEqual(len(after["local_bindings"]), 1)
        self.assertEqual(after["parameters"], [])
        with self.assertRaisesRegex(ValueError, "unclassified"):
            dc.classify([factory.replace("indexed_resolver", "other")], None, [])

    def test_base_accessors_have_their_own_roles(self):
        path = dc.IR + "typed_value.rs"
        text = """fn decode_design_time_ref(
    resolver: &dyn RefResolver,
) {
    let base = resolver.base_projection();
}
fn resolve_design_time_ref(
    resolver: &dyn RefResolver,
) {
    resolver
        .base_validation()
}"""
        sites = [f"rev:{path}:2:resolver: &dyn RefResolver,"]
        result = dc.classify(sites, lambda _: text, ["base_validation", "base_projection"])
        self.assertEqual(result["counts"]["storage"], dict(parameters=2, direct_sites=0))
        self.assertEqual([(s["line"], s["role"]) for s in result["base_context"]],
                         [(4, "projection"), (10, "validation")])

    def test_owner_fields_project_once_selected(self):
        fields = dc.IR + "db_object_codec/fields.rs"
        self.assertEqual(dc.role(fields, "read", ""), "storage")
        for path in (fields, dc.IR + "typed_value.rs"):
            self.assertEqual(dc.role(path, "project_fields", ""), "projection")
            with self.assertRaisesRegex(ValueError, "unclassified"):
                dc.role(path, "project_other", "")
        self.assertEqual(dc.role(dc.IR + "typed_value.rs", "validate_field_input", ""), "validation")
        self.assertEqual(dc.role(dc.IR + "list_storage.rs", "child_names", ""), "projection")
