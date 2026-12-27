//! Regression for #1391: an adopted catalog, its form + module and a
//! spreadsheet template with the EDT default templateType omitted.
use super::{
    Project, ReaderLimits, SourceEntry, SourcePath, SourceTree, chart_options, edt_to_xml,
};
use ibcmd_edt::{Disposition, read_directory_source};
use ibcmd_xml::source_tree::publish_new_with_limits;

fn catalog_project(adopted: bool, form: &str, template: &str) -> Project {
    let root =
        include_str!("../fixtures/extension-adoption/edt/src/Configuration/Configuration.mdo");
    let (header, _) = root.split_once("<styleItems>").unwrap();
    let configuration = header.replace("8.5.1", "8.3.27")
        + "<catalogs>Catalog.ProbeCatalog</catalogs></mdclass:Configuration>";
    let catalog = include_str!(
        "../fixtures/extension-adoption/adopted-compound/Catalogs/ProbeCatalog/ProbeCatalog.mdo"
    );
    let (catalog, _) = catalog.split_once("<forms ").unwrap();
    let children = if adopted {
        r#"<forms uuid="d1000000-0000-4000-8000-000000000109" extendedConfigurationObject="b1000000-0000-4000-8000-000000000109">
          <name>ФормаСписка</name>
          <objectBelonging>Adopted</objectBelonging>
          <extension xsi:type="mdclassExtension:BasicFormExtension">
            <extendedConfigurationObject>Checked</extendedConfigurationObject>
            <form>Extended</form>
          </extension>
        </forms>
        <templates uuid="d1000000-0000-4000-8000-000000000110" extendedConfigurationObject="b1000000-0000-4000-8000-000000000110">
          <name>Параметры</name>
          <objectBelonging>Adopted</objectBelonging>
          <extension xsi:type="mdclassExtension:BasicTemplateExtension">
            <extendedConfigurationObject>Checked</extendedConfigurationObject>
            <template>Extended</template>
          </extension>
        </templates>"#
    } else {
        r#"<forms uuid="d1000000-0000-4000-8000-000000000109"><name>ФормаСписка</name></forms>
        <templates uuid="d1000000-0000-4000-8000-000000000110"><name>Параметры</name></templates>"#
    };
    let catalog = format!("{catalog}{children}</mdclass:Catalog>");
    let files: [(&str, &str); 7] = [
        (
            ".project",
            include_str!("../fixtures/extension-adoption/edt/.project"),
        ),
        (
            "DT-INF/PROJECT.PMF",
            "Manifest-Version: 1.0\r\nRuntime-Version: 8.3.27\r\nBase-Project: ExtensionBase\r\n",
        ),
        ("src/Configuration/Configuration.mdo", &configuration),
        ("src/Catalogs/ProbeCatalog/ProbeCatalog.mdo", &catalog),
        (
            &format!("src/Catalogs/ProbeCatalog/Forms/{form}/Form.form"),
            include_str!(
                "../fixtures/extension-adoption/adopted-compound/Catalogs/ProbeCatalog/Forms/PurposeProbe/Form.form"
            ),
        ),
        (
            &format!("src/Catalogs/ProbeCatalog/Forms/{form}/Module.bsl"),
            "// CatalogFormBody\r\n",
        ),
        (
            &format!("src/Catalogs/ProbeCatalog/Templates/{template}/Template.mxlx"),
            r#"<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet"><height>1</height></document>"#,
        ),
    ];
    let entries = files.into_iter().map(|(path, text)| {
        SourceEntry::from_bytes(SourcePath::new(path).unwrap(), text.as_bytes().to_vec()).unwrap()
    });
    Project::from_tree(SourceTree::new(entries.collect()).unwrap()).unwrap()
}

fn check_catalog_bodies(project: Project) {
    let stage = tempfile::tempdir().unwrap();
    let input = stage.path().join("edt");
    publish_new_with_limits(project.tree(), &input, ReaderLimits::default()).unwrap();
    let disk = read_directory_source(&input)
        .unwrap()
        .edt_to_xml(&chart_options())
        .unwrap();
    let memory = edt_to_xml(&project, &chart_options()).unwrap();
    for entry in project.tree().entries().iter().filter(|entry| {
        let path = entry.path().as_str();
        path.ends_with("Form.form")
            || path.ends_with("Module.bsl")
            || path.ends_with("Template.mxlx")
    }) {
        let path = entry.path().as_str();
        assert_eq!(
            std::fs::read(input.join(path)).unwrap(),
            entry.bytes(),
            "{path}"
        );
        assert!(
            disk.accounting
                .iter()
                .any(|a| a.path == path && a.disposition == Disposition::Converted),
            "{path}"
        );
        assert!(
            memory
                .accounting
                .iter()
                .any(|a| a.path.as_str() == path && a.disposition == Disposition::Converted),
            "{path}"
        );
    }
    for (file, marker) in [
        ("Forms/ФормаСписка/Ext/Form.xml", "FormCommandBar"),
        ("Forms/ФормаСписка/Ext/Form/Module.bsl", "CatalogFormBody"),
        ("Templates/Параметры/Ext/Template.xml", "<height>1</height>"),
    ] {
        let path = format!("Catalogs/ProbeCatalog/{file}");
        let item = memory
            .tree
            .entries()
            .iter()
            .find(|entry| entry.path().as_str() == path)
            .unwrap_or_else(|| panic!("missing {path}"));
        assert!(
            std::str::from_utf8(item.bytes()).unwrap().contains(marker),
            "{path}"
        );
        assert_eq!(
            std::fs::read(disk.stage_root().join(&path)).unwrap(),
            item.bytes(),
            "{path}"
        );
    }
}

#[test]
fn sparse_children_on_adopted_catalog() {
    for adopted in [false, true] {
        check_catalog_bodies(catalog_project(adopted, "ФормаСписка", "Параметры"));
    }
}

#[test]
fn case_only_child_folder_rename_keeps_the_declared_names() {
    for adopted in [false, true] {
        check_catalog_bodies(catalog_project(adopted, "формасписка", "параметры"));
    }
}

#[test]
fn ambiguous_or_unrelated_child_names_still_fail_preflight() {
    let project = catalog_project(false, "формасписка", "параметры");
    let path = "src/Catalogs/ProbeCatalog/ProbeCatalog.mdo";
    let descriptor = project
        .tree()
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == path)
        .unwrap();
    let xml = std::str::from_utf8(descriptor.bytes()).unwrap().replace(
        "</mdclass:Catalog>",
        r#"<forms uuid="d1000000-0000-4000-8000-000000000111"><name>ФОРМАСПИСКА</name></forms></mdclass:Catalog>"#,
    );
    let ambiguous = super::replace_fixture_source(project.tree(), path, xml.as_bytes());
    let unrelated = catalog_project(false, "ДругаяФорма", "параметры");
    for (project, expected) in [
        (ambiguous, "ambiguous child declarations"),
        (unrelated, "complete body accounting"),
    ] {
        let stage = tempfile::tempdir().unwrap();
        let input = stage.path().join("edt");
        publish_new_with_limits(project.tree(), &input, ReaderLimits::default()).unwrap();
        let disk = read_directory_source(&input)
            .unwrap()
            .edt_to_xml(&chart_options())
            .unwrap_err();
        let memory = edt_to_xml(&project, &chart_options()).unwrap_err();
        for error in [disk, memory] {
            assert!(error.to_string().contains(expected), "{error}");
        }
    }
}

#[test]
fn adopted_catalog_distinguishes_missing_and_explicit_code_length() {
    const PATH: &str = "src/Catalogs/ProbeCatalog/ProbeCatalog.mdo";
    for (input, opts) in [
        (
            catalog_project(false, "ФормаСписка", "Параметры"),
            super::ConversionOptions {
                edt_version: "2025.2".into(),
                ..chart_options()
            },
        ),
        (super::compound_adoption_input(), super::options()),
    ] {
        let source = input
            .tree()
            .entries()
            .iter()
            .find(|e| e.path().as_str() == PATH)
            .unwrap();
        let descriptor = std::str::from_utf8(source.bytes()).unwrap();
        let checked = descriptor.replacen("<codeLength>8</codeLength>", "", 1);
        let inherited = checked.replacen("<codeLength>Checked</codeLength>", "", 1);
        for (text, expected) in [
            (inherited.as_str(), None),
            (checked.as_str(), Some("0")),
            (
                &descriptor.replacen("<codeLength>8", "<codeLength>0", 1),
                Some("0"),
            ),
            (descriptor, Some("8")),
        ] {
            let project = super::replace_fixture_source(input.tree(), PATH, text.as_bytes());
            let xml = super::convert_adoption_both_routes(&project, &opts);
            let catalog = xml
                .entries()
                .iter()
                .find(|e| e.path().as_str() == "Catalogs/ProbeCatalog.xml")
                .unwrap();
            let body = std::str::from_utf8(catalog.bytes()).unwrap();
            assert!(body.contains("<ExtendedConfigurationObject>b1000000-0000-4000-8000-0000000000dc</ExtendedConfigurationObject>"));
            assert_eq!(
                body.matches("<CodeLength").count(),
                usize::from(expected.is_some())
            );
            if let Some(value) = expected {
                assert!(body.contains(&format!("<CodeLength>{value}</CodeLength>")));
            }
        }
    }
}

#[test]
fn own_catalog_resets_code_length_to_the_edt_default() {
    const PATH: &str = "src/Catalogs/ProbeCatalog/ProbeCatalog.mdo";
    let input = catalog_project(false, "ФормаСписка", "Параметры");
    let source = input
        .tree()
        .entries()
        .iter()
        .find(|e| e.path().as_str() == PATH)
        .unwrap();
    let descriptor = std::str::from_utf8(source.bytes()).unwrap();
    let (owner, children) = descriptor.split_once("<forms ").unwrap();
    let uuid = owner
        .split_once(" uuid=\"")
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0;
    // Reuse the fixture's own forms and templates, but give their owner no adoption header.
    for (property, expected) in [
        ("<codeLength>8</codeLength>", "8"),
        ("<codeLength>0</codeLength>", "0"),
        ("", "0"),
    ] {
        let own = format!(
            r#"<mdclass:Catalog xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="{uuid}"><name>ProbeCatalog</name>{property}<descriptionLength>25</descriptionLength><forms {children}"#
        );
        let project = super::replace_fixture_source(input.tree(), PATH, own.as_bytes());
        let xml = super::convert_adoption_both_routes(&project, &chart_options());
        let catalog = xml
            .entries()
            .iter()
            .find(|e| e.path().as_str() == "Catalogs/ProbeCatalog.xml")
            .unwrap();
        let body = std::str::from_utf8(catalog.bytes()).unwrap();
        assert!(body.contains(&format!(r#"<Catalog uuid="{uuid}""#)));
        assert!(!body.contains("<ExtendedConfigurationObject"));
        assert_eq!(body.matches("<CodeLength").count(), 1);
        assert!(
            body.contains(&format!("<CodeLength>{expected}</CodeLength>")),
            "{property}: {body}"
        );
    }
}
