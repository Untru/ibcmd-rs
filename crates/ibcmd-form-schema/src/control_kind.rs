//! Logical managed-form control identities shared by property schemas and
//! complete control admission. These are platform XML type names, never
//! configuration-defined item names.
use crate::FormEmbeddedControlKind;

macro_rules! control_kinds {
    ($($kind:ident),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, Eq, PartialEq)]
        pub enum FormControlKind { $($kind),+ }
        impl FormControlKind {
            pub fn from_xml_tag(tag: &str) -> Option<Self> {
                match tag { $(stringify!($kind)=>Some(Self::$kind),)+ _=>None }
            }
            pub const fn xml_tag(self) -> &'static str {
                match self { $(Self::$kind=>stringify!($kind),)+ }
            }
        }
    }
}
control_kinds! {
    UsualGroup,Popup,ColumnGroup,Pages,Page,ButtonGroup,ContextMenu,AutoCommandBar,
    Table,LabelDecoration,PictureDecoration,ExtendedTooltip,LabelField,InputField,
    CheckBoxField,PictureField,RadioButtonField,CalendarField,ProgressBarField,
    TrackBarField,ChartField,GanttChartField,DendrogramField,SpreadSheetDocumentField,
    HTMLDocumentField,GraphicalSchemaField,GeographicalSchemaField,FormattedDocumentField,
    TextDocumentField,PeriodField,PlannerField,PDFDocumentField,CommandBar,Button,
    SearchStringAddition,ViewStatusAddition,SearchControlAddition,
}
impl FormControlKind {
    pub fn is_standard_field(self) -> bool {
        use FormControlKind::*;
        matches!(
            self,
            LabelField
                | InputField
                | CheckBoxField
                | PictureField
                | RadioButtonField
                | SpreadSheetDocumentField
                | TextDocumentField
                | CalendarField
                | GraphicalSchemaField
                | HTMLDocumentField
                | FormattedDocumentField
                | PeriodField
                | PDFDocumentField
                | PlannerField
        )
    }
    pub fn is_legacy_standard_field(self) -> bool {
        self.is_standard_field() && !matches!(self, Self::PDFDocumentField | Self::PlannerField)
    }
    pub fn is_special_field(self) -> bool {
        matches!(
            self,
            Self::ProgressBarField
                | Self::TrackBarField
                | Self::ChartField
                | Self::GanttChartField
                | Self::DendrogramField
        )
    }
    pub fn matches_embedded(self, role: FormEmbeddedControlKind) -> bool {
        match role {
            FormEmbeddedControlKind::Navigator => self == Self::UsualGroup,
            FormEmbeddedControlKind::ContextMenu => self == Self::ContextMenu,
            FormEmbeddedControlKind::AutoCommandBar => self == Self::AutoCommandBar,
            FormEmbeddedControlKind::ExtendedTooltip => self == Self::ExtendedTooltip,
            FormEmbeddedControlKind::Addition => matches!(
                self,
                Self::SearchStringAddition | Self::ViewStatusAddition | Self::SearchControlAddition
            ),
            FormEmbeddedControlKind::Table => self == Self::Table,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn platform_control_types_are_distinct_from_configuration_item_names() {
        for tag in [
            "InputField",
            "GraphicalSchemaField",
            "PeriodField",
            "GanttChartField",
            "PDFDocumentField",
            "ContextMenu",
        ] {
            assert_eq!(FormControlKind::from_xml_tag(tag).unwrap().xml_tag(), tag);
        }
        assert!(FormControlKind::from_xml_tag("ConfigurationSpecificItem").is_none());
        assert!(FormControlKind::from_xml_tag("Navigator").is_none());
        assert!(!FormControlKind::Button.matches_embedded(FormEmbeddedControlKind::ContextMenu));
        assert!(
            FormControlKind::ContextMenu.matches_embedded(FormEmbeddedControlKind::ContextMenu)
        );
    }
}
